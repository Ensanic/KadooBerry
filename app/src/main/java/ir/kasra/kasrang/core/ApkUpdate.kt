package ir.kasra.kasrang.core

import android.content.Context
import android.os.SystemClock
import android.content.pm.PackageManager
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.withContext
import java.io.DataInputStream
import java.io.File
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

// Use only this project's canonical release asset. No external URL or filename
// from a release description or imported server is passed to the installer.
@Suppress("DEPRECATION")
internal suspend fun downloadUpdate(context: Context, info: UpdateInfo, report: (UpdateProgress) -> Unit = {}): File = withContext(Dispatchers.IO) {
    val digest = requireNotNull(info.apkDigest)
    require(info.updateAvailable)
    val dir = File(context.cacheDir, "updates").apply { mkdirs() }
    val temp = File.createTempFile("download-", ".apk", dir)
    val apk = File(dir, ServerTools.APK)
    try {
        val patched = info.deltaDigest?.let { expected ->
            val patch = File.createTempFile("delta-", ".gz", dir)
            try {
                downloadAsset(context, info, ServerTools.APK + ".from-v" + info.currentVersion + ".kdp.gz", patch, expected, report)
                applyDelta(File(context.applicationInfo.sourceDir), patch, temp)
                check(fileDigest(temp).hex() == digest)
                true
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (_: Exception) {
                false
            } finally {
                patch.delete()
            }
        } ?: false
        if (!patched) downloadAsset(context, info, ServerTools.APK, temp, digest, report)
        val pm = context.packageManager
        val installed = pm.getPackageInfo(context.packageName, PackageManager.GET_SIGNATURES)
        val incoming = checkNotNull(pm.getPackageArchiveInfo(temp.path, PackageManager.GET_SIGNATURES))
        check(incoming.packageName == installed.packageName && incoming.versionCode > installed.versionCode)
        check(incoming.versionName == info.latestVersion)
        val signers = checkNotNull(installed.signatures)
        check(signers.isNotEmpty() && signers.contentEquals(incoming.signatures))
        check(temp.renameTo(apk))
        apk
    } finally {
        temp.delete()
    }
}

private suspend fun downloadAsset(context: Context, info: UpdateInfo, name: String, dest: File, digest: String, report: (UpdateProgress) -> Unit) {
    val delta = name.endsWith(".kdp.gz")
    report(UpdateProgress(delta = delta))
    val conn = ServerTools.updateConnection(context, URL("${ServerTools.RELEASES}/download/v${info.latestVersion}/$name"))
    try {
        conn.connectTimeout = 15_000
        conn.readTimeout = 30_000
        check(conn.responseCode == 200)
        val hash = MessageDigest.getInstance("SHA-256")
        val job = currentCoroutineContext()
        var total = 0L
        val size = conn.contentLengthLong.coerceAtLeast(0)
        var last = SystemClock.elapsedRealtime()
        var previous = 0L
        report(UpdateProgress(length = size, delta = delta))
        conn.inputStream.use { input ->
            dest.outputStream().use { output ->
                val buffer = ByteArray(64 * 1024)
                while (true) {
                    job.ensureActive()
                    val n = input.read(buffer)
                    if (n < 0) break
                    total += n
                    check(total <= MAX_APK)
                    hash.update(buffer, 0, n)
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
        check(total > 0 && hash.digest().hex() == digest)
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
