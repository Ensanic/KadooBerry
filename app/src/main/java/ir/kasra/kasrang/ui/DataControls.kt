package ir.kasra.kasrang.ui

import android.appwidget.AppWidgetManager
import android.content.ComponentName
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.*
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.unit.dp
import ir.kasra.kasrang.core.*
import ir.kasra.kasrang.service.KasraWidgetProvider
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

@Composable
internal fun DataControls(state: AppState, message: (String) -> Unit) {
    val context = LocalContext.current
    val settings = state.settings
    val p = LocalPalette.current
    val session = ConnectionController.session
    var profiles by remember { mutableStateOf(false) }
    if (profiles) ProfilesDialog(state) { profiles = false }
    ToggleRow("Ultra Low Usage",
        "Pauses traffic stats, budgets, latency tests, failover and scheduled refresh. Restarts an active connection.",
        settings.ultraLowUsage) { low ->
        if (session.busy) message("Wait for the connection to finish")
        else {
            settings.updateUltraLowUsage(low)
            if (session.phase == Phase.Connected) session.server?.let { ConnectionController.connect(context, it, settings.mode) }
        }
    }
    if (!settings.ultraLowUsage) {
        ToggleRow("Automatic failover", "Switch servers if the connection drops.", settings.autoFailover) {
            settings.updateAutoFailover(it)
        }
        Spacer(Modifier.height(14.dp))
        Text("Refresh subscriptions", style = KasraTypography.titleMedium, color = p.text)
        Spacer(Modifier.height(10.dp))
        val hours = listOf(0, 6, 12, 24)
        SegmentedControl(listOf("Off", "6 h", "12 h", "24 h"), hours.indexOf(settings.subAutoRefreshHours)) {
            settings.updateSubAutoRefreshHours(hours[it])
        }
    }
    Spacer(Modifier.height(12.dp))
    ActionButton("Connection profiles", Modifier.fillMaxWidth()) { profiles = true }
}

@Composable
internal fun LanButton(state: AppState, message: (String) -> Unit) {
    var lan by remember { mutableStateOf(false) }
    if (lan) LanPanel(state, message) { lan = false }
    Spacer(Modifier.height(12.dp))
    ActionButton("LAN proxy addresses", Modifier.fillMaxWidth()) { lan = true }
}

@Composable
internal fun WidgetButton(message: (String) -> Unit) {
    val context = LocalContext.current
    val manager = AppWidgetManager.getInstance(context)
    if (manager.isRequestPinAppWidgetSupported) {
        Spacer(Modifier.height(8.dp))
        ActionButton("Add home screen widget", Modifier.fillMaxWidth()) {
            if (!manager.requestPinAppWidget(ComponentName(context, KasraWidgetProvider::class.java), null, null))
                message("Add KadooBerry from the home screen widget picker")
        }
    }
}

@Composable
private fun LanPanel(state: AppState, message: (String) -> Unit, close: () -> Unit) {
    val clipboard = LocalClipboardManager.current
    val port = state.settings.proxyPort
    var info by remember { mutableStateOf<LanInfo?>(null) }
    LaunchedEffect(port) { info = withContext(Dispatchers.IO) { ServerTools.lanInfo(port) } }
    ToolDialog("LAN proxy", close) {
        Hint(if (ConnectionController.session.phase == Phase.Connected) "Use these addresses on your local network."
            else "Connect first to use these addresses.")
        info?.let { data ->
            for ((type, url) in listOf("SOCKS5" to data.socksUrl, "HTTP" to data.httpUrl)) {
                Hint(url)
                ActionButton("Copy $type", Modifier.fillMaxWidth()) {
                    clipboard.setText(AnnotatedString(url)); close(); message("Address copied")
                }
            }
        }
    }
}

@Composable
internal fun BackupControls(state: AppState, message: (String) -> Unit) {
    val context = LocalContext.current
    val resolver = context.contentResolver
    val scope = rememberCoroutineScope()
    var task by remember { mutableStateOf("") }
    var password by remember { mutableStateOf("") }
    var confirmation by remember { mutableStateOf("") }
    var error by remember { mutableStateOf("") }
    var busy by remember { mutableStateOf(false) }
    fun close() { task = ""; password = ""; confirmation = ""; error = "" }
    val create = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("application/json")) { uri ->
        if (uri == null) return@rememberLauncherForActivityResult
        busy = true
        scope.launch {
            try {
                withContext(Dispatchers.IO) {
                    val json = state.exportPortableBackup(password)
                    checkNotNull(resolver.openOutputStream(uri, "wt")).bufferedWriter().use { it.write(json) }
                }
                close(); message("Encrypted backup saved")
            } catch (_: Exception) { error = "Could not write backup. Choose another location." }
            finally { busy = false }
        }
    }
    val open = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri == null) return@rememberLauncherForActivityResult
        busy = true
        scope.launch {
            try {
                val json = withContext(Dispatchers.IO) {
                    checkNotNull(resolver.openInputStream(uri)).bufferedReader().use { it.readText() }
                }
                check(!ConnectionController.session.active)
                state.importPortableBackup(password, json)
                close(); message("Backup restored")
            } catch (_: Exception) { error = "Could not restore. Check the file and password, and disconnect first." }
            finally { busy = false }
        }
    }
    Spacer(Modifier.height(14.dp))
    Text("Encrypted backup", style = KasraTypography.titleMedium, color = LocalPalette.current.text)
    Spacer(Modifier.height(6.dp))
    Hint("Move servers, subscriptions, profiles, budgets and destination rules between Android, Windows and Linux.")
    Spacer(Modifier.height(12.dp))
    Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
        ActionButton("Save backup", Modifier.weight(1f)) { task = "Save" }
        ActionButton("Restore", Modifier.weight(1f)) {
            if (ConnectionController.session.active) message("Disconnect before restoring") else task = "Restore"
        }
    }
    if (task.isNotBlank()) ToolDialog("$task backup", { if (!busy) close() }) {
        val restore = task == "Restore"
        Hint(if (restore) "Restoring replaces your saved setup and turns off TUN proxy and LAN sharing."
            else "Keep this password safe. You’ll need it to open the file on either device.")
        OutlinedTextField(password, { password = it }, label = { Text("Password") },
            modifier = Modifier.fillMaxWidth(), singleLine = true, visualTransformation = PasswordVisualTransformation(), enabled = !busy)
        if (!restore) OutlinedTextField(confirmation, { confirmation = it }, label = { Text("Confirm password") },
            modifier = Modifier.fillMaxWidth(), singleLine = true, visualTransformation = PasswordVisualTransformation(), enabled = !busy)
        if (error.isNotEmpty()) Hint(error, LocalPalette.current.danger)
        ActionButton(if (busy) "Working…" else if (restore) "Select file and replace" else "Choose save location",
            Modifier.fillMaxWidth(), primary = true, enabled = !busy) {
            error = when {
                password.length < 4 -> "Enter at least 4 characters."
                !restore && password != confirmation -> "Passwords don’t match."
                else -> ""
            }
            if (error.isEmpty()) {
                if (restore) open.launch(arrayOf("*/*")) else create.launch("KadooBerry-backup.json")
            }
        }
    }
}
