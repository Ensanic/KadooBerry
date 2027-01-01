package ir.kasra.kasrang.core

import android.content.Context
import android.os.SystemClock
import android.content.pm.PackageManager
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.DataInputStream
import java.io.File
import java.io.FileOutputStream
import java.io.RandomAccessFile
import java.net.URL
import java.security.MessageDigest
import java.util.zip.GZIPInputStream

internal data class UpdateProgress(
    val received: Long = 0, val length: Long = 0, val bytesPerSecond: Long = 0,
    val verifying: Boolean = false, val delta: Boolean = false,
) {
    val percent: Int? get() = if (length > 0) (received * 100 / length).coerceIn(0, 100).toInt() else null
}

/** Keeps APK downloads alive even if the user leaves the app, and caches verified files on disk. */
internal object UpdateDownloader {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    var progress by mutableStateOf<UpdateProgress?>(null)
        private set
    var readyApk by mutableStateOf<File?>(null)
        private set
    var error by mutableStateOf<String?>(null)
        private set
    val downloading: Boolean get() = progress != null

    fun start(context: Context, info: UpdateInfo) {
        if (downloading) return
        val appContext = context.applicationContext
        error = null
        readyApk = null
        progress = UpdateProgress()
        scope.launch {
            try {
                val file = downloadUpdate(appContext, info) { progress = it }
                readyApk = file
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (_: Exception) {
                error = "Couldn’t download or verify the update. Open the release from About."
            } finally {
                progress = null
            }
        }
    }

    fun consumeReady(): File? = readyApk.also { readyApk = null }
    fun consumeError(): String? = error.also { error = null }
}

@Suppress("DEPRECATION")
private suspend fun verifyApk(context: Context, file: File, info: UpdateInfo, digest: String): Boolean {
    if (!file.isFile || file.length() <= 0L) return false
    if (fileDigest(file).hex() != digest) return false
    val pm = context.packageManager
    val installed = pm.getPackageInfo(context.packageName, PackageManager.GET_SIGNATURES)
    val incoming = pm.getPackageArchiveInfo(file.path, PackageManager.GET_SIGNATURES) ?: return false
    if (incoming.packageName != installed.packageName || incoming.versionCode <= installed.versionCode) return false
    if (incoming.versionName != info.latestVersion) return false
    val signers = installed.signatures ?: return false
    return signers.isNotEmpty() && signers.contentEquals(incoming.signatures)
}

// Use only this project's canonical release asset. No external URL or filename
// from a release description or imported server is passed to the installer.
internal suspend fun downloadUpdate(context: Context, info: UpdateInfo, report: (UpdateProgress) -> Unit = {}): File = withContext(Dispatchers.IO) {
    val digest = requireNotNull(info.apkDigest)
    require(info.updateAvailable)
    val dir = File(context.cacheDir, "updates").apply { mkdirs() }
    val apk = File(dir, ServerTools.APK)
    if (runCatching { verifyApk(context, apk, info, digest) }.getOrDefault(false)) {
        return@withContext apk
    }
    val temp = File(dir, "${info.latestVersion}-${info.apkName}.part")
    val patched = info.deltaDigest?.let { expected ->
        val patch = File(dir, "${info.latestVersion}-delta.part")
        try {
            downloadAsset(context, info, info.apkName + ".from-v" + info.currentVersion + ".kdp.gz", patch, expected, report)
            val rebuilt = File.createTempFile("rebuilt-", ".apk", dir)
            try {
                applyDelta(File(context.applicationInfo.sourceDir), patch, rebuilt)
                check(verifyApk(context, rebuilt, info, digest))
                check(rebuilt.renameTo(apk))
                patch.delete()
                temp.delete()
                true
            } finally {
                rebuilt.delete()
            }
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (_: Exception) {
            false
        }
    } ?: false
    if (patched) return@withContext apk
    downloadAsset(context, info, info.apkName, temp, digest, report)
    if (!verifyApk(context, temp, info, digest)) {
        temp.delete()
        error("Update package verification failed")
    }
    check(temp.renameTo(apk))
    apk
}

private suspend fun downloadAsset(context: Context, info: UpdateInfo, name: String, dest: File, digest: String, report: (UpdateProgress) -> Unit) {
    val delta = name.endsWith(".kdp.gz")
    if (dest.isFile && dest.length() > 0L && fileDigest(dest).hex() == digest) return
    var last: Exception? = null
    for (open in ServerTools.updateConnections(context, URL("${ServerTools.RELEASES}/download/v${info.latestVersion}/$name"))) {
      try {
        downloadAssetOnce(open(), dest, digest, delta, report)
        return
      } catch (cancelled: CancellationException) { throw cancelled }
      catch (e: Exception) { last = e }
    }
    throw last ?: error("Update download failed")
}

private suspend fun downloadAssetOnce(conn: java.net.HttpURLConnection, dest: File, digest: String, delta: Boolean, report: (UpdateProgress) -> Unit) {
    val existing = if (dest.isFile) dest.length().coerceAtLeast(0L) else 0L
    try {
        conn.connectTimeout = 8_000
        conn.readTimeout = 30_000
        if (existing > 0L) conn.setRequestProperty("Range", "bytes=$existing-")
        val code = conn.responseCode
        if (code == 416 && existing > 0L) {
            report(UpdateProgress(existing, existing, verifying = true, delta = delta))
            if (fileDigest(dest).hex() == digest) return
            dest.delete()
            error("Partial update range mismatch")
        }
        val resumed = code == 206 && existing > 0L
        check(code == 200 || resumed)
        val job = currentCoroutineContext()
        var total = if (resumed) existing else 0L
        val contentLen = conn.contentLengthLong.coerceAtLeast(0L)
        val size = if (contentLen > 0L) (if (resumed) existing + contentLen else contentLen) else 0L
        var last = SystemClock.elapsedRealtime()
        var previous = total
        report(UpdateProgress(total, size, delta = delta))
        conn.inputStream.use { input ->
            FileOutputStream(dest, resumed).use { output ->
                val buffer = ByteArray(64 * 1024)
                while (true) {
                    job.ensureActive()
                    val n = input.read(buffer)
                    if (n < 0) break
                    total += n
                    check(total <= MAX_APK)
                    output.write(buffer, 0, n)
                    val now = SystemClock.elapsedRealtime()
                    if (now - last >= 250) {
                        report(UpdateProgress(total, size, (total - previous) * 1000 / (now - last), delta = delta))
                        previous = total
                        last = now
                    }
                }
            }
        }
        report(UpdateProgress(total, size, verifying = true, delta = delta))
        if (total <= 0L || fileDigest(dest).hex() != digest) {
            dest.delete()
            error("Update digest mismatch")
        }
    } finally {
        conn.disconnect()
    }
}

private const val MAX_APK = 256L * 1024 * 1024
private fun ByteArray.hex() = joinToString("") { "%02x".format(it) }

private suspend fun fileDigest(file: File): ByteArray {
    val hash = MessageDigest.getInstance("SHA-256")
    val job = currentCoroutineContext()
    file.inputStream().use { input ->
        val buffer = ByteArray(128 * 1024)
        while (true) {
            job.ensureActive()
            val count = input.read(buffer)
            if (count < 0) break
            hash.update(buffer, 0, count)
        }
    }
    return hash.digest()
}

internal suspend fun applyDelta(base: File, patch: File, target: File) {
    val baseHash = fileDigest(base)
    val job = currentCoroutineContext()
    DataInputStream(GZIPInputStream(patch.inputStream().buffered()).buffered()).use { delta ->
        check(ByteArray(4).also(delta::readFully).decodeToString() == "KDP1")
        check(ByteArray(32).also(delta::readFully).contentEquals(baseHash))
        var remaining = delta.readLong()
        check(remaining in 1..MAX_APK)
        var position = 0L
        val buffer = ByteArray(64 * 1024)
        val old = ByteArray(buffer.size)
        RandomAccessFile(base, "r").use { original ->
            val length = original.length()
            check(length in 1..MAX_APK)
            target.outputStream().buffered().use { output ->
                var records = 0
                while (remaining > 0) {
                    job.ensureActive()
                    check(++records <= 1_000_000)
                    var add = delta.readLong()
                    var copy = delta.readLong()
                    val seek = delta.readLong()
                    check(add in 0..remaining && copy in 0..(remaining - add) && seek in -MAX_APK..MAX_APK)
                    remaining -= add + copy
                    while (add > 0) {
                        job.ensureActive()
                        val count = minOf(add, buffer.size.toLong()).toInt()
                        delta.readFully(buffer, 0, count)
                        val start = maxOf(0L, position)
                        val end = minOf(length, position + count)
                        if (end > start) {
                            val offset = (start - position).toInt()
                            original.seek(start)
                            val n = (end - start).toInt()
                            original.readFully(old, 0, n)
                            for (i in 0 until n) buffer[offset + i] = (buffer[offset + i] + old[i]).toByte()
                        }
                        output.write(buffer, 0, count)
                        position += count
                        add -= count
                    }
                    while (copy > 0) {
                        job.ensureActive()
                        val count = minOf(copy, buffer.size.toLong()).toInt()
                        delta.readFully(buffer, 0, count)
                        output.write(buffer, 0, count)
                        copy -= count
                    }
                    position += seek
                    check(position in -MAX_APK..(2 * MAX_APK))
                }
                check(delta.read() == -1)
            }
        }
    }
}
