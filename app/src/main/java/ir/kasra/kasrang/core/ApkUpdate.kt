package ir.kasra.kasrang.core

import android.content.Context
import android.content.pm.PackageManager
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.withContext
import java.io.File
import java.net.HttpURLConnection
import java.net.URL
import java.security.MessageDigest

// Use only this project's canonical release asset. No external URL or filename
// from a release description or imported server is passed to the installer.
@Suppress("DEPRECATION")
internal suspend fun downloadUpdate(context: Context, info: UpdateInfo): File = withContext(Dispatchers.IO) {
    val digest = requireNotNull(info.apkDigest)
    require(info.updateAvailable)
    val dir = File(context.cacheDir, "updates").apply { mkdirs() }
    val temp = File.createTempFile("download-", ".apk", dir)
    val apk = File(dir, ServerTools.APK)
    val conn = URL("${ServerTools.RELEASES}/download/v${info.latestVersion}/${ServerTools.APK}").openConnection() as HttpURLConnection
    try {
        conn.connectTimeout = 15_000
        conn.readTimeout = 30_000
        check(conn.responseCode == 200)
        val hash = MessageDigest.getInstance("SHA-256")
        val job = currentCoroutineContext()
        conn.inputStream.use { input ->
            temp.outputStream().use { output ->
                val buffer = ByteArray(64 * 1024)
                var total = 0L
                while (true) {
                    job.ensureActive()
                    val n = input.read(buffer)
                    if (n < 0) break
                    total += n
                    check(total <= 256L * 1024 * 1024)
                    hash.update(buffer, 0, n)
                    output.write(buffer, 0, n)
                }
            }
        }
        check(hash.digest().joinToString("") { "%02x".format(it) } == digest)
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
        conn.disconnect()
        temp.delete()
    }
}
