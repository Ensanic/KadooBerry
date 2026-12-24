package ir.kasra.kasrang.ui

import androidx.compose.runtime.*
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.text.AnnotatedString
import ir.kasra.kasrang.BuildConfig
import ir.kasra.kasrang.core.AppState
import ir.kasra.kasrang.core.ConnectionController

@Composable
internal fun DataReport(state: AppState, message: (String) -> Unit) {
    var show by remember { mutableStateOf(false) }
    val clipboard = LocalClipboardManager.current
    LinkRow("Data & diagnostics", showDivider = false) { show = true }
    if (!show) return
    ToolDialog("Data & diagnostics", { show = false }) {
        Hint("Server settings and activity stay on this device. Updates contact GitHub. Public IP checks use Cloudflare or Amazon. Subscriptions and tests contact their configured endpoints.")
        Hint("This report excludes addresses, server names, credentials and logs. It is copied locally.")
        val mtu = ir.kasra.kasrang.core.LocalDiagnostics.linkMtu
        var protection by remember { mutableStateOf<Pair<Boolean, Boolean>?>(null) }
        androidx.lifecycle.compose.LifecycleResumeEffect(ConnectionController.session.phase) {
            protection = ir.kasra.kasrang.service.KasraVpnService.systemProtection()
            onPauseOrDispose { protection = null }
        }
        Hint("Android reports the default link MTU and VPN policy. These checks send no traffic.")
        val report = listOf(
            "KadooBerry ${BuildConfig.VERSION_NAME} / Android API ${android.os.Build.VERSION.SDK_INT}",
            "Mode = ${state.settings.mode}",
            "Phase = ${ConnectionController.session.phase}",
            "Servers = ${state.servers.size}",
            "Subscriptions = ${state.subscriptions.size}",
            "Default link MTU = ${mtu ?: "—"}",
            "Android Always-on = ${protection?.first ?: "—"}",
            "Block without VPN = ${protection?.second ?: "—"}",
            "Kill switch = ${state.settings.killSwitch}",
            "Low usage = ${state.settings.ultraLowUsage}",
            "History paused = ${ir.kasra.kasrang.core.LogBus.paused}",
        ).joinToString("\n")
        Hint(report, translate = false)
        ActionButton("Copy diagnostics", primary = true) {
            clipboard.setText(AnnotatedString(report)); message("Copied"); show = false
        }
    }
}

@Composable
internal fun LocalPrivacyOptions() {
    val context = androidx.compose.ui.platform.LocalContext.current
    val prefs = remember { context.getSharedPreferences("diagnostics",0) }
    val clipboard = LocalClipboardManager.current
    var open by remember { mutableStateOf(false) }
    LinkRow("Privacy & data use") { open = true }
    if (!open) return
    ToolDialog("Privacy & data use", {open = false}) {
        var report by remember { mutableStateOf(prefs.getString("lastCrash",null)) }
        @Composable fun PrivacyOption(key: String, title: String, note: String) {
            var enabled by remember(key) { mutableStateOf(prefs.getBoolean(key,false)) }
            ToggleRow(title,note,enabled) { value ->
                enabled = value
                prefs.edit().putBoolean(key,value).apply()
                if (key == "metered") ir.kasra.kasrang.core.LocalDiagnostics.conserve = value
                if (!value && key == "crashes") {
                    prefs.edit().remove("lastCrash").apply()
                    report = null
                }
                if (!value && key == "dns") ir.kasra.kasrang.core.LocalDiagnostics.dnsChanged = false
            }
        }
        PrivacyOption("metered","Save metered data","On metered networks, pause automatic IP, subscription and favorite checks. Check updates once daily.")
        PrivacyOption("dns","DNS change warning","Warn when the same network changes its DNS servers during a session.")
        PrivacyOption("hourly","Clear activity hourly","Clear logs and the connection timeline every hour while the app runs.")
        PrivacyOption("crashes","Keep a local crash report","Save only the latest crash type and app frames. No automatic uploads.")
        report?.let { text ->
            Hint(text,translate=false)
            ActionButton("Copy diagnostics") { clipboard.setText(AnnotatedString(text)) }
            ActionButton("Share crash report") {
                val intent = android.content.Intent(android.content.Intent.ACTION_SEND).apply {
                    type = "text/plain"
                    putExtra(android.content.Intent.EXTRA_TEXT, text)
                }
                context.startActivity(android.content.Intent.createChooser(intent,null))
            }
            ActionButton("Clear report") {
                prefs.edit().remove("lastCrash").apply()
                report = null
            }
        }
    }
}
