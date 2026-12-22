package ir.kasra.kasrang.ui

import android.content.Intent
import android.net.Uri
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.Public
import androidx.compose.material.icons.outlined.Shield
import androidx.compose.material.icons.outlined.Visibility
import androidx.compose.material.icons.outlined.VisibilityOff
import androidx.lifecycle.compose.LifecycleResumeEffect
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material3.Icon
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.unit.dp
import ir.kasra.kasrang.core.*
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** Kept outside the screen, so changing tabs does not ask again. */
internal object Address {
    var home by mutableStateOf<Place?>(null)
    var exit by mutableStateOf<Place?>(null)
    var revealed by mutableStateOf(false)
    var key: Any? = null
    var found by mutableStateOf<PublicIp?>(null)
    var status by mutableStateOf("Checking…")
}

@Composable
internal fun countryNames(): Map<String, String> {
    val assets = LocalContext.current.assets
    val names by produceState(emptyMap<String, String>()) {
        value = withContext(Dispatchers.IO) { IpRules.countries(assets).associate { it.code to it.name } }
    }
    return names
}

/** The address others see. Looked up once for each connection, never in Ultra Low Usage. */
@Composable
internal fun AddressCard(state: AppState, visible: Boolean = true) {
    val assets = LocalContext.current.assets
    val p = LocalPalette.current
    val session = ConnectionController.session
    val connected = session.phase == Phase.Connected
    val low = state.settings.ultraLowUsage
    val names = countryNames()
    var again by remember { mutableIntStateOf(0) }
    var answered by remember { mutableIntStateOf(0) }
    var testing by remember { mutableStateOf(false) }
    val key = if (connected) session.since else "regular"
    if (testing) LeakDialog(names) { testing = false }
    LaunchedEffect(key, session.busy, session.wanted, again, low) {
        val asked = again != answered
        answered = again
        if (session.busy || (key == Address.key && !asked && connected == session.wanted)) return@LaunchedEffect
        Address.key = null
        Address.found = null
        Address.revealed = false
        if (connected) Address.exit = null else if (session.phase == Phase.Idle) {
            Address.home = null
            Address.exit = null
        }
        if (low && !asked) {
            Address.status = "Not checked"
            return@LaunchedEffect
        }
        if (session.wanted && !connected) {
            // The regular address would only be confusing here, and Kill Switch may be holding traffic back.
            Address.status = "Not connected"
            return@LaunchedEffect
        }
        Address.status = "Checking…"
        val tunnel = CoreManager.tunnel
        val found = if (connected && tunnel == null) null else Leak.publicIp(tunnel.takeIf { connected })
        val place = found?.let { withContext(Dispatchers.IO) { lookupPlace(assets, it) } }
        if (connected) Address.exit = place else Address.home = place
        Address.found = found?.copy(country = place?.code ?: found.country)
        Address.status = "Unavailable"
        if (found != null) Address.key = key
    }
    val found = Address.found.takeIf { key == Address.key && !session.busy }
    var revealed by Address::revealed
    LifecycleResumeEffect(key) {
        onPauseOrDispose { revealed = false }
    }
    if (!visible) return
    Column(
        Modifier.fillMaxWidth().panel(p, Corners.card).padding(start = 16.dp, end = 8.dp, top = 12.dp, bottom = 12.dp),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Box(Modifier.size(30.dp), contentAlignment = Alignment.Center) {
                Flag(found?.country, Modifier.size(28.dp)) {
                    Icon(Icons.Outlined.Public, null, tint = p.accent, modifier = Modifier.size(24.dp))
                }
            }
            Spacer(Modifier.width(13.dp))
            Column(Modifier.weight(1f).semantics { liveRegion = LiveRegionMode.Polite }) {
                Text(if (connected) "VPN IP address" else "Your IP address", color = p.muted, style = KasraTypography.bodySmall)
                if (found != null && revealed) {
                    SelectionContainer {
                        Text(found.text, color = p.text, style = KasraTypography.titleMedium, fontFamily = JetBrainsMono)
                    }
                } else {
                    if (found == null && Address.status == "Checking…") {
                        Box(Modifier.padding(vertical = 5.dp).size(110.dp, 14.dp).background(p.fieldFill, Corners.control))
                    } else Text(if (found != null) "••••••••" else Address.status,
                        color = p.text, style = KasraTypography.titleMedium, fontFamily = JetBrainsMono)
                }
                found?.country?.let { Text(Language.country(it, names[it] ?: it), color = p.muted, style = KasraTypography.bodySmall) }
            }
            if (found != null) {
                ToolbarButton(
                    if (revealed) Icons.Outlined.VisibilityOff else Icons.Outlined.Visibility,
                    if (revealed) "Hide IP address" else "Show IP address",
                    tint = p.muted,
                ) { revealed = !revealed }
            }
            ToolbarButton(Icons.Rounded.Refresh, "Look up IP address", tint = p.muted) { again++ }
        }
        if (connected) {
            Spacer(Modifier.height(10.dp))
            var speed by remember { mutableStateOf(false) }
            if (speed && !low) SpeedDialog { speed = false }
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                ActionButton("Leak test", Modifier.weight(1f), Icons.Outlined.Shield) { testing = true }
                if (!low) ActionButton("Speed test", Modifier.weight(1f)) { speed = true }
            }
        }
    }
}

@Composable
private fun SpeedDialog(close: () -> Unit) {
    val scope = rememberCoroutineScope()
    var result by remember { mutableStateOf("") }
    var busy by remember { mutableStateOf(false) }
    ToolDialog("Speed test", close) {
        Hint("Uses about 5 MB through the current tunnel. Measures a 4 MB download and a 1 MB upload to Cloudflare, including connection time.")
        if (result.isNotEmpty()) Hint(result)
        ActionButton(if (busy) "Testing…" else "Start test", enabled = !busy, primary = true) {
            busy = true
            result = "Testing…"
            scope.launch {
                try {
                    val tunnel = requireNotNull(CoreManager.tunnel)
                    val down = withContext(Dispatchers.IO) { tunnel.speedSample(false) }
                    result = "↓ %.1f Mbps".format(java.util.Locale.US,down)
                    check(tunnel === CoreManager.tunnel)
                    val up = withContext(Dispatchers.IO) { tunnel.speedSample(true) }
                    result += "    ↑ %.1f Mbps".format(java.util.Locale.US,up)
                } catch (cancel: CancellationException) { throw cancel }
                catch (_: Exception) { result = "Speed test failed" }
                finally { busy = false }
            }
        }
    }
}

private fun advice(webrtc: Boolean, verdict: Verdict): String = if (webrtc) when (verdict) {
    Verdict.SAFE -> "Sites cannot get your real address through WebRTC."
    Verdict.CHECK -> "WebRTC shows an address that is neither the VPN’s nor one known to be yours."
    Verdict.LEAK -> "Sites can see your real address through WebRTC. Check that split tunneling does not leave the browser out, or turn WebRTC off in the browser."
    Verdict.UNKNOWN -> "WebRTC is off or blocked in this browser, so it cannot reveal your address."
} else when (verdict) {
    Verdict.SAFE -> "Your browser uses the same DNS servers as the VPN."
    Verdict.CHECK -> "Your browser uses DNS servers that the VPN does not. A secure DNS setting in the browser can cause this."
    Verdict.LEAK -> "DNS servers in your own country handle your browser’s lookups, so they can see which sites you open."
    Verdict.UNKNOWN -> "The test service saw no lookups from your browser."
}

@Composable
internal fun LeakResult(title: String, webrtc: Boolean, verdict: Verdict, seen: List<Seen>, names: Map<String, String>) {
    val p = LocalPalette.current
    fun tint(v: Verdict) = when (v) { Verdict.SAFE -> p.success; Verdict.LEAK -> p.danger; else -> p.warning }
    Column(Modifier.fillMaxWidth().background(p.fieldFill, RoundedCornerShape(16.dp)).padding(14.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text(title, Modifier.weight(1f), color = p.text, style = KasraTypography.titleMedium)
            when {
                verdict == Verdict.SAFE || (webrtc && verdict == Verdict.UNKNOWN) -> RuleLabel("No leak found", p.success)
                verdict == Verdict.LEAK -> RuleLabel("Leak found", p.danger)
                verdict == Verdict.CHECK -> RuleLabel("Worth a look", p.warning)
                else -> RuleLabel("No answer", p.warning)
            }
        }
        Hint(advice(webrtc, verdict))
        for (item in seen) Column {
            Text(item.ip, color = tint(item.verdict), style = KasraTypography.bodyMedium, fontFamily = JetBrainsMono)
            val place = listOfNotNull(item.country?.let { Language.country(it, names[it] ?: it) }, item.network.ifEmpty { null }).joinToString(" · ")
            if (place.isNotEmpty()) Text(place, color = p.muted, style = KasraTypography.bodySmall, translate = false)
        }
    }
}

@Composable
private fun LeakDialog(names: Map<String, String>, close: () -> Unit) {
    val context = LocalContext.current
    val clipboard = LocalClipboardManager.current
    val scope = rememberCoroutineScope()
    val p = LocalPalette.current
    var running by remember { mutableStateOf(false) }
    var link by remember { mutableStateOf<String?>(null) }
    var report by remember { mutableStateOf<LeakReport?>(null) }
    var error by remember { mutableStateOf<String?>(null) }
    ToolDialog("Leak test", close) {
        Hint("Checks whether your default browser reveals your real address or DNS servers while the VPN is on. A test page opens in the browser for about ten seconds.")
        report?.let {
            LeakResult("DNS", false, it.dns, it.dnsServers, names)
            LeakResult("WebRTC", true, it.webrtc, it.webrtcAddresses, names)
        }
        Hint("The test contacts bash.ws, Cloudflare and Google. It works best without other VPN or proxy extensions.")
        error?.let { Hint(it, p.danger) }
        ActionButton(
            when { !running -> if (report == null) "Start test" else "Test again"
                link == null -> "Preparing the test…"
                else -> "Testing in your browser…" },
            Modifier.fillMaxWidth(), primary = true, enabled = !running,
        ) {
            val tunnel = CoreManager.tunnel
            if (tunnel == null) error = "Connect to a server first." else {
                running = true; error = null; link = null
                scope.launch {
                    try {
                        report = Leak.test(context.assets, tunnel) { url ->
                            withContext(Dispatchers.Main) {
                                link = url
                                runCatching { context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(url))) }
                            }
                        }
                    } catch (e: CancellationException) {
                        throw e
                    } catch (e: Exception) {
                        error = e.message ?: "The test failed. Try again."
                    } finally { running = false }
                }
            }
        }
        link?.takeIf { running }?.let {
            ActionButton("Copy test link", Modifier.fillMaxWidth()) { clipboard.setText(AnnotatedString(it)) }
        }
    }
}
