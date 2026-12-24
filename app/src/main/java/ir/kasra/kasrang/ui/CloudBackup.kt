package ir.kasra.kasrang.ui

import android.os.SystemClock
import androidx.compose.runtime.*
import ir.kasra.kasrang.core.AppState
import ir.kasra.kasrang.core.ConnectionController
import kotlinx.coroutines.*
import androidx.lifecycle.repeatOnLifecycle
import ir.kasra.kasrang.core.PortableBackup
import java.net.URL
import javax.net.ssl.HttpsURLConnection

private const val MAX_BACKUP = 16 * 1024 * 1024

private class SyncConflict : Exception()
private class Transfer(val data:String, val tag:String?)
private fun transferFile(url: URL, login: String, secret: String, encrypted: String?,
                         expected:String?=null): Transfer {
    val connection = url.openConnection() as HttpsURLConnection
    try {
        connection.instanceFollowRedirects = false
        connection.useCaches = false
        if (expected != null) {
            connection.setRequestProperty("If-Match",expected)
            if (encrypted == null) connection.requestMethod = "HEAD"
        }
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
        if (connection.responseCode == 412) throw SyncConflict()
        check(connection.responseCode in 200..299)
        val tag=connection.getHeaderField("ETag")?.takeIf { validTag(it) }
        if (encrypted != null || expected != null) return Transfer("",tag)
        return connection.inputStream.use { input ->
            val out = java.io.ByteArrayOutputStream()
            val buffer = ByteArray(16384)
            while (true) {
                val n = input.read(buffer)
                if (n < 0) break
                require(out.size() + n <= MAX_BACKUP)
                out.write(buffer,0,n)
            }
            Transfer(out.toString("UTF-8"),tag)
        }
    } finally { connection.disconnect() }
}

private fun validTag(s:String) = s.length>=2 && s.first()=='"' && s.last()=='"' &&
    s.substring(1,s.lastIndex).none { it=='"' || it.code<33 }
private fun fingerprint(snapshot:org.json.JSONObject) =
    java.security.MessageDigest.getInstance("SHA-256").digest(snapshot.toString().toByteArray())

// Credentials exist only during an explicitly enabled app session.
private class Mirror(val url:URL,val login:String,val secret:String,val password:String,
                     var tag:String,var previous:ByteArray) {
    // Keep the deadline across lifecycle pauses, including activity recreation.
    var nextCheck = SystemClock.elapsedRealtime() + SYNC_INTERVAL
}
private const val SYNC_INTERVAL = 300_000L
private var mirror by mutableStateOf<Mirror?>(null)
private var syncStatus by mutableStateOf("")

@Composable
internal fun WatchBackup(state:AppState) {
    val account=mirror ?: return
    val owner=androidx.lifecycle.compose.LocalLifecycleOwner.current
    LaunchedEffect(account,owner) {
        owner.lifecycle.repeatOnLifecycle(androidx.lifecycle.Lifecycle.State.RESUMED) {
            while(isActive && mirror===account) {
                delay((account.nextCheck - SystemClock.elapsedRealtime()).coerceAtLeast(0L))
                if (mirror !== account) break
                account.nextCheck = SystemClock.elapsedRealtime() + SYNC_INTERVAL
                if(ConnectionController.session.active || state.settings.ultraLowUsage ||
                    ir.kasra.kasrang.core.LocalDiagnostics.savingData || ir.kasra.kasrang.core.LogBus.privateSession) continue
                try {
                    val snapshot = PortableBackup.snapshot(state)
                    val (digest,tag)=withContext(Dispatchers.IO) {
                        val digest=fingerprint(snapshot)
                        val changed=!digest.contentEquals(account.previous)
                        val body=if(changed) PortableBackup.seal(account.password,snapshot) else null
                        ensureActive()
                        check(!ConnectionController.session.active && !ir.kasra.kasrang.core.LogBus.privateSession)
                        val response=transferFile(account.url,account.login,account.secret,body,account.tag)
                        if(response.tag==null || (!changed && response.tag!=account.tag)) throw SyncConflict()
                        digest to response.tag
                    }
                    account.previous=digest
                    account.tag=tag
                    syncStatus="Session sync enabled"
                } catch(e:CancellationException){throw e}
                catch(_:SyncConflict){
                    mirror=null
                    syncStatus="Remote backup changed. Sync stopped."
                    break
                } catch(_:Exception){syncStatus="Sync paused"}
            }
        }
    }
}

@Composable
internal fun CloudBackup(state: AppState, message: (String) -> Unit) {
    var open by remember { mutableStateOf(false) }
    if(syncStatus.isNotEmpty()) {
        Hint(syncStatus)
        if (syncStatus == "Remote backup changed. Sync stopped.") {
            Hint("Back up local edits first, then use Encrypted cloud backup to restore remote changes or re-upload.")
            ActionButton("Dismiss") { syncStatus = "" }
        }
    }
    if(mirror!=null) {
        ActionButton("Stop sync"){mirror=null;syncStatus=""}
        return
    }
    ActionButton("Encrypted cloud backup") { open = true }
    if (!open) return
    val scope = rememberCoroutineScope()
    var busy by remember { mutableStateOf(false) }
    ToolDialog("Encrypted cloud backup", { if (!busy) open = false }) {
        var auto by remember { mutableStateOf(false) }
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
            ToggleRow("Sync changes this session","After transfer, keep passwords in memory. Every five minutes while open and disconnected, upload changes or stop if the remote file changed. Requires WebDAV with strong ETags.",auto) {auto=it}
            if (error.isNotBlank()) Hint(error,LocalPalette.current.danger)
            ActionButton("Upload backup") {
                if (password.codePointCount(0, password.length) < 12) error = "Use at least 12 characters."
                else if (password != repeat) error = "Passwords don’t match."
                else confirm = true
            }
            ActionButton("Restore and replace") {
                if (ConnectionController.session.active) error = "Disconnect before restoring."
                else if (password.isEmpty()) error = "Enter the backup password."
                else confirm = false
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
                            val uploadSnapshot = if (upload) PortableBackup.snapshot(state) else null
                            val (data,previous) = withContext(Dispatchers.IO) {
                                val digest=uploadSnapshot?.let(::fingerprint)
                                transferFile(url,user,secret,uploadSnapshot?.let { PortableBackup.seal(password,it) }) to digest
                            }
                            if (!upload) {
                                check(!ConnectionController.session.active)
                                try {
                                    state.importPortableBackup(password,data.data)
                                } catch (e: CancellationException) {
                                    throw e
                                } catch (e: Exception) {
                                    error = e.message?.takeIf { it.isNotBlank() } ?: "Wrong password or corrupted backup."
                                    confirm = null
                                    return@launch
                                }
                            }
                            syncStatus=""
                            if(auto) {
                                if(data.tag!=null && password.codePointCount(0,password.length)>=12) {
                                    val digest = if (previous != null) previous else {
                                        val snap = PortableBackup.snapshot(state)
                                        withContext(Dispatchers.Default) { fingerprint(snap) }
                                    }
                                    mirror=Mirror(url,user,secret,password,data.tag,digest)
                                    syncStatus="Session sync enabled"
                                } else syncStatus="Sync needs a strong ETag and a 12-character password."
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
