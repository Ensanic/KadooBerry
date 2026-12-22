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
    ActionButton("Data & diagnostics") { show = true }
    if (!show) return
    ToolDialog("Data & diagnostics", { show = false }) {
        Hint("Server settings and activity stay on this device. Updates contact GitHub. Public IP checks use Cloudflare or Amazon. Subscriptions and tests contact their configured endpoints.")
        Hint("This report excludes addresses, server names, credentials and logs. It is copied locally.")
        val report = listOf(
            "KadooBerry ${BuildConfig.VERSION_NAME} / Android API ${android.os.Build.VERSION.SDK_INT}",
            "Mode = ${state.settings.mode}",
            "Phase = ${ConnectionController.session.phase}",
            "Servers = ${state.servers.size}",
            "Subscriptions = ${state.subscriptions.size}",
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
