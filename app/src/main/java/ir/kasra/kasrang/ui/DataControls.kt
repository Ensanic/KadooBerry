package ir.kasra.kasrang.ui

import android.appwidget.AppWidgetManager
import android.content.ComponentName
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.*
import androidx.compose.material3.OutlinedTextField
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import ir.kasra.kasrang.core.*
import ir.kasra.kasrang.service.KasraWidgetProvider
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

@Composable
internal fun DataControls(state: AppState, message: (String) -> Unit) {
    val context = LocalContext.current
    val settings = state.settings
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
        SettingTitle("Refresh subscriptions", style = KasraTypography.titleSmall.copy(fontSize = 15.sp))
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
    SettingTitle("Encrypted backup", style = KasraTypography.titleSmall.copy(fontSize = 15.sp))
    Spacer(Modifier.height(6.dp))
    Hint("Move servers, subscriptions, profiles, budgets and destination rules between Android, Windows and Linux.")
    CloudBackup(state, message)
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

@Composable
internal fun ScheduleOptions() {
    val prefs=LocalContext.current.getSharedPreferences("automation",0)
    var dialog by remember { mutableStateOf(false) }
    ActionButton("Connection schedule") { dialog=true }
    if (!dialog) return
    ToolDialog("Connection schedule",{dialog=false}) {
        var probe by remember { mutableStateOf(prefs.getBoolean("probe",false)) }
        var wifi by remember { mutableStateOf(prefs.getBoolean("wifi",false)) }
        var mobile by remember { mutableStateOf(prefs.getBoolean("mobile",false)) }
        var daily by remember { mutableStateOf(prefs.getBoolean("daily",false)) }
        var start by remember { mutableStateOf(prefs.getString("start","08:00").orEmpty()) }
        var end by remember { mutableStateOf(prefs.getString("end","22:00").orEmpty()) }
        Hint("Runs while KadooBerry is open. Android may delay it in the background. Grant VPN permission first. App lock pauses automation.")
        ToggleRow("Wi-Fi","Connect when this network becomes active.",wifi){wifi=it}
        ToggleRow("Mobile data","Connect when this network becomes active.",mobile){mobile=it}
        ToggleRow("Check favorite servers","Test one favorite every 15 minutes while disconnected. Paused in Ultra Low Usage.",probe){probe=it}
        ToggleRow("Daily schedule","Uses local time. Traffic may go directly after disconnecting.",daily){daily=it}
        if (daily) {
            Hint("Connect at")
            InputField(start,{start=it},"HH:mm")
            Hint("Disconnect at")
            InputField(end,{end=it},"HH:mm")
        }
        val valid=!daily || (Automation.valid(start) && Automation.valid(end) && start!=end)
        if (!valid) Hint("Use two different times in 24-hour format.",LocalPalette.current.danger)
        ActionButton("Save",enabled=valid,primary=true){
            prefs.edit().putBoolean("probe",probe).putBoolean("wifi",wifi).putBoolean("mobile",mobile).putBoolean("daily",daily)
                .putString("start",start).putString("end",end).apply()
            dialog=false
        }
    }
}
