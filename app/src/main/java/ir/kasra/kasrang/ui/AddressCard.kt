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
import android.net.ConnectivityManager
import android.net.Network
import android.os.SystemClock
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.repeatOnLifecycle
import kotlinx.coroutines.*
import kotlinx.coroutines.withContext
import kotlinx.coroutines.flow.first

/** Kept outside the screen, so changing tabs does not ask again. */
internal object Address {
    var home by mutableStateOf<Place?>(null)
    var exit by mutableStateOf<Place?>(null)
    var revealed by mutableStateOf(false)
    var key by mutableStateOf<Any?>(null)
    var refresh by mutableIntStateOf(0)
    var checkedAt = 0L
    var homeAt = 0L
    var homeNetwork: Network? = null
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

/** Follow the default route, including another VPN. KadooBerry is excluded
 * from its own VpnService, so the default network changes on VPN handoff. */
@Composable
private fun currentNetwork(): Network? {
    val context = LocalContext.current
    val owner = LocalLifecycleOwner.current
    val manager = remember(context) { context.getSystemService(ConnectivityManager::class.java) }
    var network by remember { mutableStateOf(manager.activeNetwork) }
    DisposableEffect(manager, owner) {
        val handler = android.os.Handler(android.os.Looper.getMainLooper())
        val callback = object : ConnectivityManager.NetworkCallback() {
            override fun onAvailable(next: Network) { network = next }
            override fun onLost(lost: Network) { if (network == lost) network = null }
        }
        val registered = runCatching { manager.registerDefaultNetworkCallback(callback, handler) }.isSuccess
        onDispose { if (registered) runCatching { manager.unregisterNetworkCallback(callback) } }
    }
    LifecycleResumeEffect(manager) {
        network = manager.activeNetwork
        onPauseOrDispose { }
    }
    return network
}

private data class AddressKey(val network: Network?, val phase: Phase, val since: Long, val id: String?,
                              val low: Boolean, val origin: Boolean)

@Composable
internal fun WatchAddress(state: AppState, onHome: Boolean) {
    val assets = LocalContext.current.assets
    val active by rememberUpdatedState(onHome)
    val session = ConnectionController.session
    val connected = session.phase == Phase.Connected
    val low = state.settings.ultraLowUsage || ir.kasra.kasrang.core.LocalDiagnostics.savingData

    val again = Address.refresh
    var answered by remember { mutableIntStateOf(again) }

    val network = currentNetwork()
    val owner = LocalLifecycleOwner.current
    val origin = state.settings.originCheck && !state.settings.killSwitch && !low
    val key = AddressKey(network, session.phase, if (connected) session.since else 0L, session.server?.id.takeIf { connected }, low, origin)

    LaunchedEffect(key, again, owner) {
        var manual = again != answered
        answered = again
        if (key != Address.key || manual) {
            Address.revealed = false
            Address.found = null
            Address.exit = null
            Address.key = null
        }
        if (network != Address.homeNetwork || low || (connected && !origin &&
            SystemClock.elapsedRealtime() - Address.homeAt > 300_000)) Address.home = null
        if (session.busy || session.wanted && !connected || network == null || low && !manual) {
            Address.status = if (low) "Not checked" else "Not connected"
            return@LaunchedEffect
        }
        owner.lifecycle.repeatOnLifecycle(Lifecycle.State.RESUMED) {
            while (isActive) {
                // Let an active lookup complete across tab changes. Never start a poll off Home.
                snapshotFlow { active }.first { it }
                val now = SystemClock.elapsedRealtime()
                val ttl = if (Address.found == null) 45_000L else 300_000L
                if (!manual && key == Address.key && now - Address.checkedAt < ttl) {
                    delay(ttl - (now - Address.checkedAt))
                    continue
                }
                val askOrigin = connected && origin &&
                    (manual || Address.home == null || now - Address.homeAt >= 300_000)
                manual = false
                Address.status = "Checking…"
                if (askOrigin) launch {
                    for (attempt in 0..1) {
                        if (attempt > 0) delay(2200)
                        val ip = Leak.quickIp(this, null, originOnly = true) ?: continue
                        val place = withContext(Dispatchers.IO) { lookupPlace(assets, ip) } ?: continue
                        Address.homeNetwork = network
                        Address.homeAt = SystemClock.elapsedRealtime()
                        Address.home = place
                        break
                    }
                }
                val tunnel = CoreManager.tunnel
                val result = if (connected && tunnel == null) null else Leak.quickIp(this, tunnel.takeIf { connected })
                val place = result?.let { withContext(Dispatchers.IO) { lookupPlace(assets, it) } }
                if (connected) Address.exit = place else {
                    Address.homeNetwork = network
                    Address.homeAt = SystemClock.elapsedRealtime()
                    Address.home = place
                }
                if (Address.found?.text != result?.text) Address.revealed = false
                Address.found = result?.copy(country = place?.code ?: result.country)
                Address.status = "Unavailable"
                Address.key = key
                Address.checkedAt = SystemClock.elapsedRealtime()
                if (low) break
                delay(if (result == null) 45_000 else 300_000)
            }
        }
    }
}

@Composable
internal fun AddressCard(state: AppState, visible: Boolean = true) {
    val p = LocalPalette.current
    val session = ConnectionController.session
    val connected = session.phase == Phase.Connected
    val low = state.settings.ultraLowUsage || ir.kasra.kasrang.core.LocalDiagnostics.savingData
    val names = countryNames()
    var testing by remember { mutableStateOf(false) }
    if (testing) LeakDialog(names) { testing = false }
    val found = Address.found.takeIf {
        val key = Address.key as? AddressKey
        key?.phase == session.phase && !session.busy && (!connected || key.since == session.since && key.id == session.server?.id)
    }
    var revealed by Address::revealed
    LifecycleResumeEffect(Address.key) {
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
            ToolbarButton(Icons.Rounded.Refresh, "Look up IP address", tint = p.muted) { Address.refresh++ }
        }
        if (connected) {
            Spacer(Modifier.height(10.dp))
            var speed by remember { mutableStateOf(false) }
            var diagnostics by remember { mutableStateOf(false) }
            if (!low && diagnostics) ToolDialog("Connection test", { diagnostics = false }) {
                Hint("Measures tunnel setup, certificate verification and the first HTTP response from Cloudflare.")
                var results by remember(session.since) { mutableStateOf(emptyList<Long?>()) }
                var busy by remember { mutableStateOf(false) }
                val scope = rememberCoroutineScope()
                results.forEachIndexed { index, value ->
                    Hint(listOf("TCP + CONNECT", "TLS", "HTTP")[index] + " · " +
                        (value?.let { "$it ms" } ?: Language.tr("Failed")), translate = false)
                }
                ActionButton(if (busy) "Testing…" else "Start test", enabled = !busy, primary = true) {
                    busy = true
                    scope.launch {
                        try {
                            results = withContext(Dispatchers.IO) { CoreManager.tunnel?.pathTest() ?: listOf(null) }
                        } finally { busy = false }
                    }
                }
            }
            if (speed && !low) SpeedDialog { speed = false }
            if (!low) ActionButton("Connection test", Modifier.fillMaxWidth()) { diagnostics = true }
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
                verdict == Verdict.SAFE -> RuleLabel("No leak found", p.success)
                verdict == Verdict.LEAK -> RuleLabel("Leak found", p.danger)
                verdict == Verdict.CHECK -> RuleLabel("Worth a look", p.warning)
                else -> RuleLabel("No answer", p.warning)
            }
        }
        if (verdict == Verdict.UNKNOWN) { Hint("Test unavailable"); return@Column }
        Hint(advice(webrtc, verdict))
        var reveal by remember(seen) { mutableStateOf(false) }
        LifecycleResumeEffect(seen) { onPauseOrDispose { reveal = false } }
        if (seen.isNotEmpty()) ActionButton(if (reveal) "Hide IP address" else "Show IP address") { reveal = !reveal }
        if (!reveal) return@Column
        for (item in seen) Column {
            Text(item.ip, color = tint(item.verdict), style = KasraTypography.bodyMedium, fontFamily = JetBrainsMono)
            val place = listOfNotNull(item.country?.let { Language.country(it, names[it] ?: it) }, item.network.ifEmpty { null }).joinToString(" · ")
            if (place.isNotEmpty()) Text(place, color = p.muted, style = KasraTypography.bodySmall, translate = false)
        }
    }
}

@Composable
internal fun LeakDialog(names: Map<String, String>, close: () -> Unit) {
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
                running = true; error = null; link = null; report = null
                scope.launch {
                    try {
                        val checked = Leak.test(context.assets, tunnel) { url ->
                            withContext(Dispatchers.Main) {
                                link = url
                                context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(url)))
                            }
                        }
                        if (CoreManager.tunnel !== tunnel || (checked.dns == Verdict.UNKNOWN && checked.webrtc == Verdict.UNKNOWN))
                            error = "Test unavailable"
                        else report = checked
                    } catch (e: CancellationException) {
                        throw e
                    } catch (e: Exception) {
                        error = "Test unavailable"
                    } finally { running = false }
                }
            }
        }
        link?.takeIf { running }?.let {
            ActionButton("Copy test link", Modifier.fillMaxWidth()) { clipboard.setText(AnnotatedString(it)) }
        }
    }
}
