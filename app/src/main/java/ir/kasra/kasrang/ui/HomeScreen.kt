package ir.kasra.kasrang.ui

import androidx.compose.runtime.rememberCoroutineScope
import kotlinx.coroutines.launch
import androidx.compose.material.icons.outlined.SwapHoriz
import androidx.compose.material.icons.outlined.Tune
import androidx.compose.material.icons.outlined.VisibilityOff
import androidx.compose.material.icons.outlined.Wifi
import androidx.compose.runtime.saveable.rememberSaveable
import ir.kasra.kasrang.KasraApp
import androidx.compose.foundation.Canvas
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.Layers
import androidx.compose.material.icons.outlined.AccessTime
import androidx.compose.material.icons.outlined.Language
import androidx.compose.material.icons.outlined.Router
import androidx.compose.material.icons.outlined.Shield
import androidx.compose.material.icons.outlined.Terminal
import androidx.compose.material.icons.rounded.Add
import androidx.compose.material.icons.automirrored.rounded.KeyboardArrowRight
import androidx.compose.material.icons.rounded.SignalCellularAlt
import androidx.compose.material.icons.rounded.PowerSettingsNew
import androidx.compose.material.icons.rounded.Pause
import androidx.compose.material.icons.rounded.PlayArrow
import androidx.compose.material.icons.outlined.NotificationsOff
import androidx.compose.material3.Icon
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.graphics.vector.PathParser
import androidx.compose.ui.graphics.drawscope.withTransform
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import ir.kasra.kasrang.core.AppState
import ir.kasra.kasrang.core.ConnectionController
import ir.kasra.kasrang.core.Language
import ir.kasra.kasrang.core.Phase
import ir.kasra.kasrang.service.Notifications
import ir.kasra.kasrang.core.XrayConfig
import ir.kasra.kasrang.data.ConnMode
import ir.kasra.kasrang.data.ServerConfig
import kotlinx.coroutines.delay
import java.util.Locale

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun HomeScreen(
    state: AppState,
    onToggleConnect: () -> Unit,
    onImportClick: () -> Unit,
    onServers: () -> Unit,
    onLog: () -> Unit,
) {
    val p = LocalPalette.current
    val session = ConnectionController.session
    val phase = session.phase
    val server = session.server ?: state.selected()
    val mode = session.mode ?: state.settings.mode
    val context = LocalContext.current
    val running = phase == Phase.Connected
    val paused = phase == Phase.Paused
    val blocked = phase == Phase.Blocked
    val ping = server?.pingMs
    val cards = rememberCards()
    var editingCards by remember { mutableStateOf(false) }
    val snack = remember { androidx.compose.material3.SnackbarHostState() }
    val scope = rememberCoroutineScope()
    Column(Modifier.fillMaxSize()) {
    if (editingCards) CustomizeHome(cards, { editingCards = false }) { undo ->
        scope.launch {
            snack.currentSnackbarData?.dismiss()
            if (snack.showSnackbar(Language.tr("Home updated"), Language.tr("Undo"), duration = androidx.compose.material3.SnackbarDuration.Short)
                == androidx.compose.material3.SnackbarResult.ActionPerformed) undo()
        }
    }
    var profiles by remember { mutableStateOf(false) }
    var pauseDialog by remember { mutableStateOf(false) }
    val sky by animateColorAsState(when (phase) {
        Phase.Paused -> lerp(p.card, p.warning, .12f)
        Phase.Failed, Phase.Blocked -> lerp(p.card, p.danger, .12f)
        Phase.Connected -> p.tonal
        else -> lerp(p.card, p.accent, .08f)
    }, tween(500), label = "Sky")
    if (profiles) ProfilesDialog(state) { profiles = false }
    if (pauseDialog && running) PauseOptions { pauseDialog = false }
    val showNotificationHint = session.active && !notificationsEnabled()

    Box(Modifier.fillMaxSize()) {
        Column(
            Modifier.fillMaxSize().verticalScroll(rememberScrollState())
                .padding(start = 20.dp, end = 20.dp, top = 10.dp, bottom = 20.dp),
        ) {
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                BrandMark(animate = !state.settings.ultraLowUsage)
                Spacer(Modifier.width(10.dp))
                Text("KadooBerry", color = p.text, style = KasraTypography.headlineMedium, fontFamily = Inter,
                    fontSize = when {
                        LocalConfiguration.current.screenWidthDp < 360 -> 16.sp
                        LocalConfiguration.current.screenWidthDp < 400 -> 20.sp
                        else -> KasraTypography.headlineMedium.fontSize
                    },
                    maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
                ToolbarButton(Icons.Outlined.Tune, "Customize home") { editingCards = true }
                ToolbarButton(Icons.Outlined.Layers, "Connection profiles") { profiles = true }
                ToolbarButton(Icons.Outlined.Terminal, "Open log", onClick = onLog)
                ToolbarButton(Icons.Rounded.Add, "Import servers", onClick = onImportClick)
            }
            Spacer(Modifier.height(12.dp))
            val mapInHero = cards.value.firstOrNull()?.let { it.card == HomeCard.Map && it.visible } == true
            Column(
                Modifier.fillMaxWidth().clip(Corners.hero)
                    .background(Brush.verticalGradient(listOf(lerp(sky, p.card, .45f), sky)))
                    .border(1.dp, p.hairline, Corners.hero)
                    .semantics { liveRegion = LiveRegionMode.Polite },
            ) {
                Column(Modifier.padding(start = 21.dp, end = 20.dp, top = 20.dp, bottom = if (mapInHero) 0.dp else 16.dp)) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Text(phase.title, modifier = Modifier.weight(1f), color = p.text, style = KasraTypography.headlineLarge)
                        ToolbarButton(Icons.Outlined.VisibilityOff, "Privacy mode") {
                            Address.revealed = false
                            (context.applicationContext as KasraApp).changePrivacy(true)
                        }
                    }
                    Spacer(Modifier.height(4.dp))
                    Text(
                        when {
                            phase == Phase.Failed -> "Check the log for details."
                            paused -> "Traffic can go directly until you resume."
                            blocked -> "Kill Switch is holding traffic back."
                            phase == Phase.Reconnecting && mode == ConnMode.TUN && state.settings.killSwitch ->
                                "Kill Switch is holding traffic back until the VPN returns."
                            phase == Phase.Reconnecting -> "Trying to restore the connection."
                            session.active -> server?.let { displayName(it.name) }.orEmpty()
                            server == null -> "Add your first server to get started."
                            else -> "Ready to connect"
                        },
                        maxLines = 2, overflow = TextOverflow.Ellipsis,
                        color = p.muted, style = KasraTypography.bodyMedium,
                        // Only the server name stays as the user wrote it.
                        translate = !running && !session.busy,
                    )
                    Spacer(Modifier.height(10.dp))
                    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        ActionButton(
                            when {
                                running || phase == Phase.Reconnecting -> "Disconnect"
                                blocked -> "Connect"
                                paused -> "Resume"
                                session.busy -> phase.title + "…"
                                server == null -> "Import server"
                                phase == Phase.Failed -> "Try again"
                                else -> "Connect"
                            },
                            icon = when {
                                paused -> Icons.Rounded.PlayArrow
                                server == null -> Icons.Rounded.Add
                                else -> Icons.Rounded.PowerSettingsNew
                            },
                            primary = true, enabled = !session.busy,
                            onClick = when {
                                server == null -> onImportClick
                                blocked -> ({ ConnectionController.connect(context, server, mode); Unit })
                                else -> onToggleConnect
                            },
                        )
                        if (running || paused || blocked) {
                            ActionButton(
                                if (running) "Pause" else "Disconnect",
                                icon = if (running) Icons.Rounded.Pause else Icons.Rounded.PowerSettingsNew,
                            ) {
                                if (running) pauseDialog = true else ConnectionController.control(context, ConnectionController.DISCONNECT)
                            }
                        }
                    }
                }
                if (mapInHero) {
                    Spacer(Modifier.height(8.dp))
                    WorldMap(phase, server?.let { flagCode(it.name) }, state.settings.ultraLowUsage)
                }
            }
            session.resumeAtMs?.takeIf { paused }?.let { Countdown(it) }
            if (ir.kasra.kasrang.core.LocalDiagnostics.dnsChanged) {
                Card {
                    Hint("Network DNS changed during this session. This can happen when the network is reconfigured.")
                    ActionButton("Dismiss") { ir.kasra.kasrang.core.LocalDiagnostics.dnsChanged = false }
                }
            }
            SubscriptionWarning(state.subscriptions.toList(), onServers)
            if (phase == Phase.Failed) {
                ActionButton("Open log", Modifier.fillMaxWidth().padding(top = 8.dp), onClick = onLog)
            }
            if (showNotificationHint) {
                ActionButton("Enable notification controls", Modifier.fillMaxWidth().padding(top = 8.dp),
                    Icons.Outlined.NotificationsOff) { Notifications.openSettings(context) }
            }
            for ((card, visible) in cards.value) {
                androidx.compose.runtime.key(card) {
                    when (card) {
                        HomeCard.Map -> if (visible && !mapInHero) {
                            Spacer(Modifier.height(14.dp))
                            Column(Modifier.fillMaxWidth().panel(p, Corners.card)) {
                                WorldMap(phase, server?.let { flagCode(it.name) }, state.settings.ultraLowUsage)
                            }
                        }
                        HomeCard.Tools -> if (visible) {
                            androidx.compose.foundation.lazy.LazyRow(Modifier.padding(vertical = 8.dp),
                                horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                item { ActionButton("Servers", onClick = onServers) }
                                item { ActionButton("Profiles") { profiles = true } }
                                item { ActionButton("Import", onClick = onImportClick) }
                                item { ActionButton("Activity", onClick = onLog) }
                            }
                        }
                        HomeCard.Session -> {
                            if (visible) {
                                Row(
                                    Modifier.fillMaxWidth().padding(top = 12.dp, bottom = 18.dp)
                                        .panel(p, Corners.card).padding(vertical = 14.dp),
                                    verticalAlignment = Alignment.CenterVertically,
                                ) {
                                    Metric(Modifier.weight(1f), Icons.Outlined.AccessTime, "Duration") {
                                        SessionTime(if (running) session.since else 0L)
                                    }
                                    Box(Modifier.width(1.dp).height(36.dp).background(p.hairline))
                                    Metric(Modifier.weight(1f), Icons.Rounded.SignalCellularAlt, "Latency") {
                                        if (state.settings.ultraLowUsage) Reading("Off") else Reading(ping?.let { "$it ms" } ?: if (server?.pingError == true) "Timeout" else "— ms")
                                    }
                                }

                            }
                        }
                        HomeCard.Address -> {
                            AddressCard(state, visible)
                            if (visible) Spacer(Modifier.height(16.dp))
                        }
                        HomeCard.Traffic -> if (visible) Dashboard(state, server, running)
                        HomeCard.Budget -> if (visible) HomeBudget(state, server, running)
                        HomeCard.Connection -> if (visible) {
                            Spacer(Modifier.height(12.dp))
                            Text("Server", style = KasraTypography.titleMedium, color = p.text)
                            Spacer(Modifier.height(10.dp))
                            ServerPicker(server, if (server == null) onImportClick else onServers)
                            if (state.settings.chain.isNotEmpty()) {
                                Spacer(Modifier.height(8.dp))
                                var editChain by remember { mutableStateOf(false) }
                                ActionButton(Language.tr("Chain Tunnel")+" · "+state.settings.chain.size) { editChain=true }
                                if(editChain) ChainDialog(state, { onToggleConnect() }) { editChain=false }
                            }
                        }
                        HomeCard.Mode -> if (visible) {
                            Spacer(Modifier.height(16.dp))
                            SettingTitle("Connection mode")
                            Spacer(Modifier.height(10.dp))
                            SegmentedControl(
                                options = listOf(t("tun_mode"), t("local_proxy")),
                                selectedIndex = if (state.settings.vpnBridge || state.settings.wifiProxy) -1 else mode.ordinal,
                                icons = listOf(Icons.Outlined.Shield, Icons.Outlined.Router),
                                enabled = !session.active,
                            ) {
                                state.settings.updateMode(ConnMode.entries[it])
                                if (state.settings.pinnedNotification) Notifications.pinned(context)
                            }
                            val settings = state.settings
                            Spacer(Modifier.height(8.dp))
                            SegmentedControl(
                                options = listOf("System proxy", "VPN bridge"),
                                selectedIndex = when { settings.wifiProxy -> 0; settings.vpnBridge -> 1; else -> -1 },
                                icons = listOf(Icons.Outlined.Wifi, Icons.Outlined.SwapHoriz),
                                enabled = !session.active,
                            ) {
                                settings.chooseProxy(bridge = it == 1)
                                if (settings.pinnedNotification) Notifications.pinned(context)
                            }
                            if (mode == ConnMode.LOCAL_PROXY && (settings.vpnBridge || settings.wifiProxy)) {
                                val clipboard = androidx.compose.ui.platform.LocalClipboardManager.current
                                Spacer(Modifier.height(8.dp))
                                if (settings.vpnBridge) {
                                    Hint("Connect here first. In a compatible VPN client, choose a manual proxy below. Exclude KadooBerry from that VPN to prevent routing loops. Other apps keep their usual route.")
                                } else {
                                    Hint("Android requires manual Wi-Fi setup. Edit this Wi-Fi network, choose Manual proxy and enter the HTTP address below. Remove it before disconnecting.")
                                    ActionButton("Open Wi-Fi settings") {
                                        runCatching { context.startActivity(android.content.Intent(android.provider.Settings.ACTION_WIFI_SETTINGS)) }
                                    }
                                }
                                val protocols = if (settings.vpnBridge) listOf("SOCKS5", "HTTP") else listOf("HTTP")
                                for (protocol in protocols) {
                                    val endpoint = "127.0.0.1:" + (settings.proxyPort + if (protocol=="HTTP") 1 else 0)
                                    ActionButton("$protocol · $endpoint") {
                                        clipboard.setText(androidx.compose.ui.text.AnnotatedString(endpoint))
                                    }
                                }
                            } else settings.proxyAddress(mode)?.let { host ->
                                val access = if (host == "0.0.0.0") "LAN sharing on" else "This device only"
                                Spacer(Modifier.height(8.dp))
                                Text("$access · SOCKS5 ${settings.proxyPort} · HTTP ${settings.proxyPort + 1}",
                                    color = p.muted, style = KasraTypography.bodySmall)
                            }
                        }
                    }
                }
            }
        }
    androidx.compose.material3.SnackbarHost(snack, Modifier.align(Alignment.BottomCenter))
    }
    }
}

/** The strokes of the logo on its 64 x 64 grid. The last one has the accent colour. */
private class Mark(val left: Float, val top: Float, val width: Float, val height: Float, vararg strokes: String) {
    val paths = strokes.map { PathParser().parsePathString(it).toPath() }
}

private val LatinMark = Mark(18f, 12f, 28f, 40f, "M21,15 L21,49", "M25,36 L42,15", "M32,33 L43,49")
private val PersianMark = Mark(11f, 10f, 43f, 40f,
    "M14,32 L14,40 Q14,47 21,47 L41,47 Q52,47 45,40", "M30,30 L30,25 L51,13", "M35,30 L45,40")

/** The logo without its background: a K, or a kaf in Persian. */
@Composable
internal fun BrandMark(height: Dp = 28.dp, animate: Boolean = false) {
    var played by rememberSaveable { mutableStateOf(false) }
    val progress = remember { androidx.compose.animation.core.Animatable(if (animate && !played) 0f else 1f) }
    LaunchedEffect(Unit) {
        if (progress.value == 0f) {
            played = true
            progress.animateTo(1f, tween(400))
        }
    }
    val p = LocalPalette.current
    val logo = LocalAppearance.current.logo
    val mark = if (logo == 2 || (logo == 0 && Language.persian)) PersianMark else LatinMark
    Canvas(Modifier.size(height * (mark.width / mark.height), height)) {
        withTransform({
            (size.height / mark.height).let { scale(it, it, Offset.Zero) }
            translate(-mark.left, -mark.top)
        }) {
            mark.paths.forEachIndexed { i, path ->
                val part = (progress.value * 1.7f - i * .35f).coerceIn(0f,1f)
                if (part == 0f) return@forEachIndexed
                val line = if (part == 1f) path else {
                    val measure = androidx.compose.ui.graphics.PathMeasure()
                    measure.setPath(path, false)
                    androidx.compose.ui.graphics.Path().also { measure.getSegment(0f, measure.length * part, it, true) }
                }
                drawPath(line, if (i == mark.paths.lastIndex) p.accent else p.text, style = Stroke(6f, cap = StrokeCap.Round))
            }
        }
    }
}

@Composable
private fun Metric(
    modifier: Modifier,
    icon: ImageVector,
    label: String,
    value: @Composable () -> Unit,
) {
    val p = LocalPalette.current
    Column(modifier, horizontalAlignment = Alignment.CenterHorizontally) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Icon(icon, null, tint = p.muted, modifier = Modifier.size(16.dp))
            Spacer(Modifier.width(6.dp))
            Text(label, color = p.muted, fontSize = 13.sp, fontWeight = FontWeight.Medium)
        }
        Spacer(Modifier.height(6.dp))
        value()
    }
}

@Composable
private fun Reading(value: String) {
    Text(
        value, color = LocalPalette.current.text, style = KasraTypography.titleLarge,
        fontFamily = JetBrainsMono, fontWeight = FontWeight.Medium,
    )
}

// Keep the clock read in its own restart scope. No timer runs when disconnected.
@Composable
private fun SessionTime(start: Long) {
    var seconds by remember(start) { mutableLongStateOf(0L) }
    LaunchedEffect(start) {
        if (start > 0) while (true) {
            val elapsed = (System.currentTimeMillis() - start).coerceAtLeast(0)
            seconds = elapsed / 1000
            delay(1000 - elapsed % 1000)
        }
    }
    Reading(String.format(Locale.ROOT, "%02d:%02d:%02d", seconds / 3600, seconds / 60 % 60, seconds % 60))
}

@Composable
private fun ServerPicker(server: ServerConfig?, onClick: () -> Unit) {
    val p = LocalPalette.current
    Column(
        Modifier.fillMaxWidth().panel(p, Corners.card)
            .clickable(role = Role.Button, onClick = onClick)
            .padding(horizontal = 16.dp, vertical = 17.dp),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Box(
                Modifier.size(38.dp),
                contentAlignment = Alignment.Center,
            ) {
                Flag(server?.let { flagCode(it.name) }, Modifier.size(34.dp)) {
                    Icon(Icons.Outlined.Language, null, tint = p.accent, modifier = Modifier.size(26.dp))
                }
            }
            Spacer(Modifier.width(13.dp))
            Column(Modifier.weight(1f)) {
                Text(
                    server?.let { displayName(it.name) } ?: "No server selected", style = KasraTypography.titleMedium,
                    maxLines = 1, overflow = TextOverflow.Ellipsis, color = p.text, translate = server == null,
                )
                Spacer(Modifier.height(3.dp))
                Text(
                    if (server == null) "Choose a configuration" else
                        "${server.protocol}  ·  ${server.address}",
                    maxLines = 1, overflow = TextOverflow.Ellipsis,
                    fontSize = 13.sp, color = p.muted, translate = server == null,
                )
            }
            Icon(Icons.AutoMirrored.Rounded.KeyboardArrowRight, null, tint = p.muted, modifier = Modifier.size(22.dp))
        }
        if (server != null) {
            val (title, body) = remember(server.outboundJson, server.protocol) {
                XrayConfig.securityText(server)
            }
            Spacer(Modifier.height(12.dp))
            Hairline()
            Spacer(Modifier.height(10.dp))
            Text("${Language.tr(title)}. ${Language.tr(body)}", translate = false, color = p.muted, style = KasraTypography.bodySmall)
        }
    }
}

@Composable
internal fun PrivateDashboard(state: AppState, toggle: () -> Unit, exit: () -> Unit) {
    val session = ConnectionController.session
    val live = session.phase == Phase.Connected
    val paused = session.phase == Phase.Paused
    var pausing by remember { mutableStateOf(false) }
    if (pausing && live) PauseOptions { pausing = false }
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(20.dp),
        verticalArrangement = Arrangement.spacedBy(14.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            BrandMark()
            Spacer(Modifier.width(12.dp))
            Text("Privacy mode", style = KasraTypography.titleLarge, color = LocalPalette.current.text)
        }
        Text(session.phase.title, style = KasraTypography.headlineLarge, color = LocalPalette.current.text)
        if (live) SessionTime(session.since)
        if (session.active || state.selected() != null) {
            val label = when {
                paused -> "Resume"
                session.active -> "Disconnect"
                else -> "Connect"
            }
            ActionButton(label, Modifier.fillMaxWidth(), primary = true, enabled = !session.busy, onClick = toggle)
        }
        if (live) ActionButton("Pause", Modifier.fillMaxWidth()) { pausing = true }
        ActionButton("Exit privacy mode", Modifier.fillMaxWidth(), Icons.Outlined.VisibilityOff) { exit() }
        Dashboard(state, session.server, live)
    }
}
