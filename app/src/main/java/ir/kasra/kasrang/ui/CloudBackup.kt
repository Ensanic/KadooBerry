package ir.kasra.kasrang.ui

import androidx.compose.runtime.*
import ir.kasra.kasrang.core.AppState
import ir.kasra.kasrang.core.ConnectionController
import kotlinx.coroutines.*
import java.net.URL
import javax.net.ssl.HttpsURLConnection

private const val MAX_BACKUP = 16 * 1024 * 1024

private fun transferFile(url: URL, login: String, secret: String, encrypted: String?): String {
    val connection = url.openConnection() as HttpsURLConnection
    try {
        connection.instanceFollowRedirects = false
        connection.useCaches = false
        connection.connectTimeout = 12_000
        connection.readTimeout = 30_000
        if (login.isNotEmpty()) {
            val value = android.util.Base64.encodeToString("$login:$secret".toByteArray(), android.util.Base64.NO_WRAP)
            connection.setRequestProperty("Authorization", "Basic $value")
        }
        if (encrypted != null) {
            val bytes = encrypted.toByteArray()
            require(bytes.size <= MAX_BACKUP)
            connection.requestMethod = "PUT"
            connection.doOutput = true
            connection.setRequestProperty("Content-Type", "application/json")
            connection.setFixedLengthStreamingMode(bytes.size)
            connection.outputStream.use { it.write(bytes) }
        }
        check(connection.responseCode in 200..299)
        if (encrypted != null) return ""
        return connection.inputStream.use { input ->
            val out = java.io.ByteArrayOutputStream()
            val buffer = ByteArray(16384)
            while (true) {
                val n = input.read(buffer)
                if (n < 0) break
                require(out.size() + n <= MAX_BACKUP)
                out.write(buffer,0,n)
            }
            out.toString("UTF-8")
        }
    } finally { connection.disconnect() }
}

@Composable
internal fun CloudBackup(state: AppState, message: (String) -> Unit) {
    var open by remember { mutableStateOf(false) }
    ActionButton("Encrypted cloud backup") { open = true }
    if (!open) return
    val scope = rememberCoroutineScope()
    var busy by remember { mutableStateOf(false) }
    ToolDialog("Encrypted cloud backup", { if (!busy) open = false }) {
        var address by remember { mutableStateOf("") }
        var user by remember { mutableStateOf("") }
        var secret by remember { mutableStateOf("") }
        var password by remember { mutableStateOf("") }
        var repeat by remember { mutableStateOf("") }
        var confirm by remember { mutableStateOf<Boolean?>(null) }
        var error by remember { mutableStateOf("") }
        if (confirm == null) {
            Hint("Use a trusted HTTPS WebDAV file URL. The account and backup passwords are separate and are not saved.")
            Hint("WebDAV may use your normal internet connection outside the VPN.")
            InputField(address,{address=it},"WebDAV file URL")
            InputField(user,{user=it},"Username")
            InputField(secret,{secret=it},"App password",secret=true)
            InputField(password,{password=it},"Backup password",secret=true)
            InputField(repeat,{repeat=it},"Confirm password",secret=true)
            if (error.isNotBlank()) Hint(error,LocalPalette.current.danger)
            ActionButton("Upload backup") {
                if (password.codePointCount(0, password.length) < 12) error = "Use at least 12 characters."
                else if (password != repeat) error = "Passwords don’t match."
                else confirm = true
            }
            ActionButton("Restore and replace") {
                if (ConnectionController.session.active) error = "Disconnect before restoring."
                else if (password.isNotEmpty()) confirm = false
            }
        } else {
            val upload = confirm == true
            Hint(if (upload) "Replace the encrypted file on this server?" else "Replace current data with this backup?")
            ActionButton(if (busy) "Working…" else "Replace",enabled=!busy) {
                val url = runCatching { URL(address.trim()) }.getOrNull()
                if (url == null || url.protocol != "https" || url.host.isBlank() || url.userInfo != null ||
                    url.ref != null || url.path.isBlank() || url.path.endsWith('/')) {
                    error = "Invalid HTTPS file URL"
                    confirm = null
                } else {
                    busy = true
                    scope.launch {
                        try {
                            val data = withContext(Dispatchers.IO) {
                                transferFile(url,user,secret,if (upload) state.exportPortableBackup(password) else null)
                            }
                            if (!upload) {
                                check(!ConnectionController.session.active)
                                state.importPortableBackup(password,data)
                            }
                            open = false
                            message(if (upload) "Backup uploaded" else "Backup restored")
                        } catch (e: CancellationException) { throw e }
                        catch (_: Exception) {
                            error = "WebDAV transfer failed. Check the URL and account."
                            confirm = null
                        } finally { busy = false }
                    }
                }
            }
            ActionButton("Cancel",enabled=!busy) { confirm = null }
        }
    }
}
