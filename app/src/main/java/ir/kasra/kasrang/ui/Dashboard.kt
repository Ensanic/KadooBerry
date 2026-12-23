package ir.kasra.kasrang.ui

import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.graphics.Brush
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.ui.semantics.Role
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.outlined.Delete
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import ir.kasra.kasrang.core.*
import ir.kasra.kasrang.data.*
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.collect
import java.util.Locale

@Composable
internal fun ToolDialog(title: String, close: () -> Unit, translate: Boolean = true, content: @Composable ColumnScope.() -> Unit) {
    val p = LocalPalette.current
    Dialog(onDismissRequest = close, properties = DialogProperties(usePlatformDefaultWidth = false)) {
        Column(Modifier.widthIn(max = 480.dp).fillMaxWidth().padding(16.dp)
            .background(p.card, Corners.hero)
            .padding(horizontal = 20.dp, vertical = 14.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(title, Modifier.weight(1f), color = p.text, style = KasraTypography.titleLarge,
                    overflow = TextOverflow.Ellipsis, maxLines = 2, translate = translate)
                ToolbarButton(Icons.Rounded.Close, "Close", onClick = close)
            }
            Column(Modifier.verticalScroll(rememberScrollState()).padding(vertical = 6.dp),
                verticalArrangement = Arrangement.spacedBy(12.dp), content = content)
        }
    }
}

@Composable
internal fun Hint(text: String, color: Color = LocalPalette.current.muted, translate: Boolean = true, modifier: Modifier = Modifier) {
    Text(text, modifier, color = color, style = KasraTypography.bodyMedium, translate = translate)
}

internal fun formatBytes(bytes: Long): String {
    var n = bytes.toDouble()
    val units = listOf("B", "KB", "MB", "GB", "TB")
    var index = 0
    while (n >= 1024 && index < units.lastIndex) { n /= 1024; index++ }
    return if (index == 0) "$bytes B" else String.format(Locale.US, "%.1f %s", n, units[index])
}

@Composable
internal fun PauseOptions(close: () -> Unit) {
    val context = LocalContext.current
    ToolDialog("Pause connection", close) {
        Hint("Traffic can go directly while paused. Choose when to resume.")
        for (minutes in listOf(5, 15, 30)) {
            ActionButton("$minutes minutes", Modifier.fillMaxWidth()) {
                ConnectionController.pauseFor(context, minutes)
                close()
            }
        }
        ActionButton("Until I resume", Modifier.fillMaxWidth()) {
            ConnectionController.control(context, ConnectionController.PAUSE)
            close()
        }
    }
}

@Composable
internal fun Countdown(until: Long) {
    var left by remember(until) { mutableLongStateOf(0L) }
    LaunchedEffect(until) {
        while (true) {
            left = ((until - System.currentTimeMillis() + 999) / 1000).coerceAtLeast(0)
            if (left == 0L) break
            delay(1000)
        }
    }
    Hint(String.format(Locale.US, "Resuming in %d:%02d", left / 60, left % 60), LocalPalette.current.accent)
}

@Composable
internal fun ProfilesDialog(state: AppState, close: () -> Unit) {
    val p = LocalPalette.current
    val context = LocalContext.current
    var name by remember { mutableStateOf("") }
    var saved by remember { mutableStateOf(state.features.customProfiles()) }
    var pending by remember { mutableStateOf<ConnectionProfile?>(null) }
    val session = ConnectionController.session
    ToolDialog("Connection profiles", close) {
        val profile = pending
        if (profile != null) {
            val sameMode = profile.tun == (session.mode == ConnMode.TUN)
            val canApply = !session.active || (session.phase == Phase.Connected && sameMode)
            Text(profile.name, color = p.text, style = KasraTypography.titleMedium, translate = profile !in saved)
            Hint("Replaces network settings and destination rules. " + when {
                !canApply -> "Disconnect before changing modes or applying a profile while paused."
                session.active -> "Your session will reconnect."
                else -> "Changes apply to your next connection."
            })
            ActionButton("Apply profile", Modifier.fillMaxWidth(), primary = true, enabled = canApply) {
                state.applyConnectionProfile(profile.id)
                if (session.active) state.selected()?.let { ConnectionController.connect(context, it, state.settings.mode) }
                close()
            }
            ActionButton("Back to profiles", Modifier.fillMaxWidth()) { pending = null }
        } else {
            InputField(name, { name = it.take(64) }, "Profile name")
            ActionButton("Save current setup", Modifier.fillMaxWidth(), primary = true, enabled = name.isNotBlank()) {
                state.features.saveProfile(ConnectionProfile.fromCurrent(name.trim(), "custom", state.settings))
                saved = state.features.customProfiles()
                name = ""
            }
            for (item in saved + state.features.presetProfiles()) {
                Hairline()
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Column(Modifier.weight(1f).clickable { pending = item }.padding(vertical = 5.dp)) {
                        Text(item.name, color = p.text, style = KasraTypography.titleMedium, translate = item !in saved)
                        Hint(listOfNotNull(state.servers.firstOrNull { it.id == item.serverId }?.name,
                            if (item.tun) "TUN" else "Local proxy", if (item.ultraLowUsage) "Low usage" else null,
                            if (item.blockAds) "Ad blocking" else null, item.dns).joinToString(" · "))
                    }
                    if (item in saved) ToolbarButton(Icons.Outlined.Delete, "Delete ${item.name}") {
                        state.features.deleteProfile(item.id)
                        saved = state.features.customProfiles()
                    }
                }
            }
        }
    }
}

@Composable
internal fun BudgetBar(b: DataBudget) {
    val p = LocalPalette.current
    val color = if (b.percent >= 80) p.danger else p.accent
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Text("${formatBytes(b.usedBytes)} of ${formatBytes(b.limitBytes)} · ${b.percent.toInt()}%",
            color = color, style = KasraTypography.labelLarge)
        Box(Modifier.fillMaxWidth().height(6.dp).background(p.fieldFill, RoundedCornerShape(6.dp))) {
            Box(Modifier.fillMaxHeight().fillMaxWidth((b.percent / 100).toFloat().coerceIn(0f,1f))
                .background(color, RoundedCornerShape(6.dp)))
        }
    }
}

@Composable
internal fun Dashboard(state: AppState, server: ServerConfig?, running: Boolean) {
    val p = LocalPalette.current
    if (state.settings.ultraLowUsage) {
        Hint("Ultra Low Usage · Tests and data budgets are paused", p.accent)
        Spacer(Modifier.height(18.dp))
        return
    }
    val ranges = listOf("1m", "5m", "session")
    var range by remember { mutableIntStateOf(0) }
    var graph by remember(server?.id, running, range) { mutableStateOf(state.features.trafficHistory.query(ranges[range], false)) }
    LaunchedEffect(server?.id, running, range) {
        if (running) state.features.trafficHistory.samples.collect {
            graph = state.features.trafficHistory.query(ranges[range], false)
        }
    }
    if (running) {
        Column(Modifier.fillMaxWidth().panel(p, Corners.card).padding(16.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp)) {
            val last = graph.points.lastOrNull()
            Row {
                Rate(Modifier.weight(1f), "↓ Download", last?.downBps, p.success)
                Rate(Modifier.weight(1f), "↑ Upload", last?.upBps, p.accent)
            }
            var fraction by remember(range) { mutableStateOf<Float?>(null) }
            val span = when (range) {
                0 -> 60000L
                1 -> 300000L
                else -> if (last == null) 2000L else maxOf(2000L, last.tsMs - graph.points.first().tsMs)
            }
            Canvas(Modifier.fillMaxWidth().height(92.dp).pointerInput(range) {
                detectTapGestures(onPress = {
                    fraction = (it.x / size.width).coerceIn(0f,1f)
                    try { tryAwaitRelease() } finally { fraction = null }
                })
            }) {
                val h = size.height - 4.dp.toPx()
                repeat(4) {
                    val y = 2.dp.toPx() + h * it / 3
                    drawLine(p.hairline, Offset(0f, y), Offset(size.width, y), 1.dp.toPx())
                }
                val end = last?.tsMs ?: return@Canvas
                fraction?.let {
                    drawLine(p.muted, Offset(it*size.width,0f), Offset(it*size.width,size.height), 1.dp.toPx())
                }
                val max = maxOf(1L, graph.peakDownBps, graph.peakUpBps)
                fun series(color: Color, read: (TrafficPoint) -> Long) {
                    val path = Path()
                    var first = 0f
                    var previous = Offset.Zero
                    graph.points.forEachIndexed { index, point ->
                        val x = size.width * (1f - (end - point.tsMs).toFloat() / span)
                        val y = 2.dp.toPx() + h * (1f - read(point).toFloat() / max)
                        if (index == 0) { first = x; path.moveTo(x, y) } else {
                            val mid = (previous.x + x) / 2
                            path.cubicTo(mid, previous.y, mid, y, x, y)
                        }
                        previous = Offset(x,y)
                    }
                    drawPath(path, color, style = Stroke(width = 2.dp.toPx()))
                    val y = 2.dp.toPx() + h * (1f - read(last).toFloat() / max)
                    drawCircle(color, 2.5.dp.toPx(), Offset(size.width - 2.dp.toPx(), y))
                    path.lineTo(size.width, size.height); path.lineTo(first, size.height); path.close()
                    drawPath(path, Brush.verticalGradient(listOf(color.copy(alpha = .23f), Color.Transparent)))
                }
                series(p.success) { it.downBps }
                series(p.accent) { it.upBps }
            }
            fraction?.let { f ->
                val time = (last?.tsMs ?: 0L) - ((1-f) * span).toLong()
                graph.points.minByOrNull { kotlin.math.abs(it.tsMs-time) }?.let { pt ->
                    val stamp = java.text.DateFormat.getTimeInstance().format(java.util.Date(pt.tsMs))
                    Text("$stamp · ↓ ${formatBytes(pt.downBps)}/s ↑ ${formatBytes(pt.upBps)}/s",
                        color = p.accent, style = KasraTypography.labelMedium, translate = false)
                }
            }
            Text(if (last == null) "Waiting for traffic" else
                "Session · ↓ ${formatBytes(last.downBytes)} ↑ ${formatBytes(last.upBytes)}",
                style = KasraTypography.bodySmall, color = p.muted)
            if (last != null) Text("Peak · ↓ ${formatBytes(graph.peakDownBps)}/s ↑ ${formatBytes(graph.peakUpBps)}/s",
                style = KasraTypography.bodySmall, color = p.muted)
            Row(Modifier.fillMaxWidth().selectableGroup(), horizontalArrangement = Arrangement.Center) {
                listOf("1 min", "5 min", "Session").forEachIndexed { index, label ->
                    val active = index == range
                    Box(
                        Modifier.weight(1f).selectable(active, role = Role.Tab) { range = index }
                            .heightIn(min = 48.dp),
                        contentAlignment = Alignment.Center,
                    ) {
                        Text(label, color = if (active) p.accent else p.muted, style = KasraTypography.labelMedium,
                            modifier = Modifier.background(if (active) p.tonal else Color.Transparent, RoundedCornerShape(8.dp))
                                .padding(horizontal = 8.dp, vertical = 6.dp))
                    }
                }
            }
        }
        Spacer(Modifier.height(18.dp))
    }
}

@Composable
internal fun HomeBudget(state: AppState, server: ServerConfig?, running: Boolean) {
    if (state.settings.ultraLowUsage) return
    var editing by remember { mutableStateOf(false) }
    var budget by remember(server?.id, running) { mutableStateOf(state.features.budgets()[server?.id]?.copy()) }
    LaunchedEffect(server?.id, running, editing) {
        budget = state.features.budgets()[server?.id]?.copy()
        if (running) state.features.trafficHistory.samples.collect {
            budget = state.features.budgets()[server?.id]?.copy()
        }
    }
    budget?.takeIf { it.enabled && server != null }?.let {
        Box(Modifier.fillMaxWidth().clickable { editing = true }.padding(bottom = 16.dp)) { BudgetBar(it) }
    }
    if (editing && server != null) BudgetDialog(state, server) { editing = false }
}

@Composable
private fun Rate(modifier: Modifier, title: String, rate: Long?, color: Color) {
    Column(modifier) {
        Text(title, color = color, style = KasraTypography.labelLarge)
        val value by androidx.compose.animation.core.animateFloatAsState((rate ?: 0L).toFloat(),
            androidx.compose.animation.core.tween(300), label = "Rate")
        Text(rate?.let { formatBytes(value.toLong()) + "/s" } ?: "—", color = LocalPalette.current.text, style = KasraTypography.titleLarge)
    }
}
