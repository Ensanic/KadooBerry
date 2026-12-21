package ir.kasra.kasrang.ui

import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.Dns
import androidx.compose.material.icons.filled.PhoneAndroid
import androidx.compose.material.icons.filled.PowerSettingsNew
import androidx.compose.material.icons.filled.SettingsInputComponent
import androidx.compose.material.icons.filled.Shield
import androidx.compose.material.icons.filled.SignalCellularAlt
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import ir.kasra.kasrang.core.AppState
import ir.kasra.kasrang.core.CoreManager
import ir.kasra.kasrang.core.XrayConfig
import ir.kasra.kasrang.data.ConnMode
import kotlinx.coroutines.delay

@Composable
fun HomeScreen(
    state: AppState,
    onToggleConnect: () -> Unit,
    onImportClick: () -> Unit,
) {
    val p = LocalPalette.current
    val running = CoreManager.running
    val server = if (running) CoreManager.connectedServer else state.selected()
    val mode = if (running) (CoreManager.connectedMode ?: state.settings.mode) else state.settings.mode

    var now by remember { mutableLongStateOf(System.currentTimeMillis()) }
    LaunchedEffect(running) {
        while (running) { now = System.currentTimeMillis(); delay(1000) }
    }
    val elapsed = if (running && CoreManager.connectedSince > 0)
        (now - CoreManager.connectedSince) / 1000 else 0
    val timer = "%02d:%02d:%02d".format(elapsed / 3600, (elapsed % 3600) / 60, elapsed % 60)

    Column(
        Modifier.fillMaxSize().verticalScroll(rememberScrollState())
            .padding(top = 28.dp, bottom = 120.dp)
    ) {
        Column(Modifier.padding(horizontal = 20.dp)) {
            Text(
                if (running) t("connected") else t("disconnected"),
                color = p.text, fontSize = 36.sp, fontWeight = FontWeight.Bold
            )
            Spacer(Modifier.height(4.dp))
            Text(
                if (running) "${t("connected_for")} $timer"
                else server?.name ?: t("no_server"),
                color = p.muted, fontSize = 16.sp,
                maxLines = 1, overflow = TextOverflow.Ellipsis
            )
        }
        Spacer(Modifier.height(22.dp))

        // Connection diagram card
        Card {
            Diagram(
                running = running,
                mode = mode,
                serverName = server?.name,
                serverSub = server?.let { "${it.protocol}  ${it.address}" },
                pingMs = if (running) CoreManager.lastPingMs else server?.pingMs,
            )
        }
        Spacer(Modifier.height(36.dp))

        // Power button + mode toggle
        Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.Center) {
            PowerButton(running = running, onClick = onToggleConnect)
            ModeToggle(
                mode = mode,
                enabled = !running,
                onSelect = { state.settings.updateMode(it) },
                modifier = Modifier.align(Alignment.CenterEnd).padding(end = 24.dp)
            )
        }
        Spacer(Modifier.height(16.dp))
        Text(
            if (running) t("disconnect") else t("connect"),
            color = if (running) p.accent else p.muted,
            fontSize = 18.sp, fontWeight = FontWeight.SemiBold,
            modifier = Modifier.align(Alignment.CenterHorizontally)
        )
        Spacer(Modifier.height(28.dp))

        // Security card
        val (secTitle, secBody) = XrayConfig.securityText(server)
        Card {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Icon(Icons.Filled.Shield, null, tint = p.accent, modifier = Modifier.size(26.dp))
                Spacer(Modifier.size(10.dp))
                Text(secTitle, color = p.accent, fontSize = 19.sp, fontWeight = FontWeight.Bold)
            }
            Spacer(Modifier.height(8.dp))
            Text(secBody, color = p.muted, fontSize = 16.sp, lineHeight = 23.sp)
        }
        Spacer(Modifier.height(16.dp))

        // Import button
        Box(
            Modifier.padding(horizontal = 16.dp).fillMaxWidth()
                .glass(p, RoundedCornerShape(22.dp))
                .clickable { onImportClick() }
                .padding(vertical = 18.dp),
            contentAlignment = Alignment.Center
        ) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Icon(Icons.Filled.Add, null, tint = p.text)
                Spacer(Modifier.size(8.dp))
                Text(t("import"), color = p.text, fontSize = 17.sp)
            }
        }
    }
}

@Composable
private fun Diagram(
    running: Boolean,
    mode: ConnMode,
    serverName: String?,
    serverSub: String?,
    pingMs: Long?,
) {
    val p = LocalPalette.current
    val transition = rememberInfiniteTransition(label = "dash")
    val phase by transition.animateFloat(
        initialValue = 0f, targetValue = 28f,
        animationSpec = infiniteRepeatable(tween(900, easing = LinearEasing), RepeatMode.Restart),
        label = "phase"
    )
    val lineColor = if (running) p.accent else p.cardBorder
    Box(Modifier.fillMaxWidth().height(190.dp)) {
        Canvas(Modifier.fillMaxSize()) {
            val y = 52.dp.toPx()
            val x1 = size.width * 0.18f
            val x2 = size.width * 0.50f
            val x3 = size.width * 0.82f
            // top arc
            val arc = androidx.compose.ui.graphics.Path().apply {
                moveTo(x1, y - 34.dp.toPx())
                lineTo(x1, 14.dp.toPx())
                quadraticBezierTo(x1, 2.dp.toPx(), x1 + 14.dp.toPx(), 2.dp.toPx())
                lineTo(x3 - 14.dp.toPx(), 2.dp.toPx())
                quadraticBezierTo(x3, 2.dp.toPx(), x3, 14.dp.toPx())
                lineTo(x3, y - 34.dp.toPx())
            }
            drawPath(arc, lineColor, style = Stroke(width = 2.5.dp.toPx()))
            // dotted connectors
            val dots = PathEffect.dashPathEffect(floatArrayOf(2f, 12f), -phase)
            drawLine(lineColor, Offset(x1 + 40.dp.toPx(), y), Offset(x2 - 40.dp.toPx(), y),
                strokeWidth = 4.dp.toPx(), pathEffect = dots)
            drawLine(lineColor, Offset(x2 + 40.dp.toPx(), y), Offset(x3 - 40.dp.toPx(), y),
                strokeWidth = 4.dp.toPx(), pathEffect = dots)
            if (running) {
                // glow rings around server node
                drawCircle(p.accent.copy(alpha = 0.25f), 46.dp.toPx(), Offset(x3, y),
                    style = Stroke(1.5.dp.toPx()))
                drawCircle(p.accent.copy(alpha = 0.12f), 56.dp.toPx(), Offset(x3, y),
                    style = Stroke(1.5.dp.toPx()))
            }
        }
        Row(
            Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween
        ) {
            DiagramNode(Icons.Filled.PhoneAndroid, t("this_phone"), null, running, Modifier.weight(1f))
            DiagramNode(
                if (mode == ConnMode.TUN) Icons.Filled.Shield else Icons.Filled.SettingsInputComponent,
                if (mode == ConnMode.TUN) t("tun_mode") else t("local_proxy"),
                null, running, Modifier.weight(1f)
            )
            DiagramNode(Icons.Filled.Dns, serverName ?: "—", serverSub, running, Modifier.weight(1f))
        }
        if (pingMs != null) {
            Row(
                Modifier.align(Alignment.BottomCenter).padding(bottom = 6.dp),
                verticalAlignment = Alignment.CenterVertically
            ) {
                Icon(Icons.Filled.SignalCellularAlt, null, tint = Color(0xFFFFB02E),
                    modifier = Modifier.size(22.dp))
                Spacer(Modifier.size(8.dp))
                Text("$pingMs ms", color = Color(0xFFFFB02E),
                    fontSize = 22.sp, fontWeight = FontWeight.Bold)
            }
        }
    }
}

@Composable
private fun DiagramNode(
    icon: ImageVector,
    label: String,
    sub: String?,
    active: Boolean,
    modifier: Modifier = Modifier,
) {
    val p = LocalPalette.current
    Column(modifier, horizontalAlignment = Alignment.CenterHorizontally) {
        Box(
            Modifier.size(76.dp)
                .glass(p, CircleShape, tint = if (active) p.accent else null)
                .border(1.5.dp, if (active) p.accent.copy(alpha = 0.8f) else p.cardBorder, CircleShape),
            contentAlignment = Alignment.Center
        ) {
            Icon(icon, null, tint = if (active) p.accent else p.muted, modifier = Modifier.size(32.dp))
        }
        Spacer(Modifier.height(10.dp))
        Text(label, color = p.text, fontSize = 15.sp, maxLines = 1,
            overflow = TextOverflow.Ellipsis)
        if (sub != null) {
            Spacer(Modifier.height(2.dp))
            Text(sub, color = p.muted, fontSize = 13.sp, maxLines = 1,
                overflow = TextOverflow.Ellipsis)
        }
    }
}

@Composable
private fun PowerButton(running: Boolean, onClick: () -> Unit) {
    val p = LocalPalette.current
    Box(contentAlignment = Alignment.Center) {
        if (running) {
            Box(Modifier.size(196.dp).clip(CircleShape)
                .border(1.5.dp, p.accent.copy(alpha = 0.35f), CircleShape))
            Box(Modifier.size(176.dp).clip(CircleShape)
                .border(1.5.dp, p.accent.copy(alpha = 0.55f), CircleShape))
        }
        Box(
            Modifier.size(158.dp)
                .glass(p, CircleShape, tint = p.accent)
                .then(if (running) Modifier.background(
                    androidx.compose.ui.graphics.Brush.verticalGradient(
                        listOf(p.accent.copy(alpha = 0.95f), p.accent.copy(alpha = 0.75f))
                    ), CircleShape) else Modifier)
                .border(1.2.dp, if (running) p.accent else Color.White.copy(alpha = p.borderAlpha), CircleShape)
                .clickable { onClick() },
            contentAlignment = Alignment.Center
        ) {
            Icon(
                Icons.Filled.PowerSettingsNew, null,
                tint = if (running) Color(0xFF0B0B0E) else p.muted,
                modifier = Modifier.size(64.dp)
            )
        }
    }
}

@Composable
private fun ModeToggle(
    mode: ConnMode,
    enabled: Boolean,
    onSelect: (ConnMode) -> Unit,
    modifier: Modifier = Modifier,
) {
    val p = LocalPalette.current
    Column(
        modifier.glass(p, RoundedCornerShape(50))
            .padding(6.dp),
        horizontalAlignment = Alignment.CenterHorizontally
    ) {
        ModeIcon(Icons.Filled.Shield, mode == ConnMode.TUN) {
            if (enabled) onSelect(ConnMode.TUN)
        }
        Spacer(Modifier.height(6.dp))
        ModeIcon(Icons.Filled.SettingsInputComponent, mode == ConnMode.LOCAL_PROXY) {
            if (enabled) onSelect(ConnMode.LOCAL_PROXY)
        }
    }
}

@Composable
private fun ModeIcon(icon: ImageVector, selected: Boolean, onClick: () -> Unit) {
    val p = LocalPalette.current
    Box(
        Modifier.size(56.dp)
            .then(if (selected) Modifier.glass(p, CircleShape, tint = p.accent)
                .background(p.accent.copy(alpha = 0.85f), CircleShape)
                else Modifier.clip(CircleShape))
            .clickable { onClick() },
        contentAlignment = Alignment.Center
    ) {
        Icon(icon, null,
            tint = if (selected) Color(0xFF0B0B0E) else p.muted,
            modifier = Modifier.size(26.dp))
    }
}
