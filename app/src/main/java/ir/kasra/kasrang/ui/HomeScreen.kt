package ir.kasra.kasrang.ui

import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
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
import androidx.compose.foundation.layout.width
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
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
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
            .padding(top = 18.dp, bottom = 128.dp)
    ) {
        // Header: eyebrow + status + live timer pill
        Column(Modifier.padding(horizontal = 22.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(
                    "KASRANG", color = p.faint, fontSize = 11.sp,
                    fontWeight = FontWeight.Bold, letterSpacing = 2.6.sp,
                    modifier = Modifier.weight(1f),
                )
                StatusPill(running)
            }
            Spacer(Modifier.height(10.dp))
            Text(
                if (running) t("connected") else t("disconnected"),
                color = p.text, fontSize = 38.sp, fontWeight = FontWeight.Bold,
                letterSpacing = (-1).sp, lineHeight = 42.sp,
            )
            Spacer(Modifier.height(6.dp))
            if (running) {
                Text(
                    "${t("connected_for")}  $timer",
                    color = p.muted, fontSize = 14.5.sp, fontFamily = JetBrainsMono,
                    fontWeight = FontWeight.Medium,
                )
            } else {
                Text(
                    server?.name ?: t("no_server"),
                    color = p.muted, fontSize = 14.5.sp,
                    maxLines = 1, overflow = TextOverflow.Ellipsis,
                )
            }
        }
        Spacer(Modifier.height(24.dp))

        Card(contentPadding = 22.dp) {
            Diagram(
                running = running,
                mode = mode,
                serverName = server?.name,
                serverSub = server?.let { "${it.protocol} · ${it.address}" },
                pingMs = if (running) CoreManager.lastPingMs else server?.pingMs,
            )
        }
        Spacer(Modifier.height(40.dp))

        Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.Center) {
            PowerButton(running = running, onClick = onToggleConnect)
            ModeToggle(
                mode = mode,
                enabled = !running,
                onSelect = { state.settings.updateMode(it) },
                modifier = Modifier.align(Alignment.CenterEnd).padding(end = 22.dp)
            )
        }
        Spacer(Modifier.height(18.dp))
        Text(
            if (running) t("disconnect") else t("connect"),
            color = if (running) p.accent else p.muted,
            fontSize = 15.sp, fontWeight = FontWeight.SemiBold, letterSpacing = 0.4.sp,
            modifier = Modifier.align(Alignment.CenterHorizontally)
        )
        Spacer(Modifier.height(32.dp))

        val (secTitle, secBody) = XrayConfig.securityText(server)
        Card {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Box(
                    Modifier.size(44.dp).glass(p, RoundedCornerShape(14.dp), tint = p.accent)
                        .background(p.accent.copy(alpha = 0.16f), RoundedCornerShape(14.dp)),
                    contentAlignment = Alignment.Center,
                ) {
                    Icon(Icons.Filled.Shield, null, tint = p.accent, modifier = Modifier.size(22.dp))
                }
                Spacer(Modifier.width(14.dp))
                Column(Modifier.weight(1f)) {
                    Text(secTitle, color = p.text, fontSize = 16.sp, fontWeight = FontWeight.SemiBold)
                    Spacer(Modifier.height(3.dp))
                    Text(secBody, color = p.muted, fontSize = 13.5.sp, lineHeight = 19.sp)
                }
            }
        }
        Spacer(Modifier.height(14.dp))

        GlassButton(
            label = t("import"),
            icon = Icons.Filled.Add,
            modifier = Modifier.padding(horizontal = 16.dp).fillMaxWidth(),
        ) { onImportClick() }
    }
}

@Composable
private fun StatusPill(running: Boolean) {
    val p = LocalPalette.current
    val dot by animateColorAsState(if (running) p.accent else p.faint, label = "dot")
    Row(
        Modifier.glass(p, RoundedCornerShape(50), tint = if (running) p.accent else null)
            .padding(horizontal = 12.dp, vertical = 7.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(Modifier.size(7.dp).clip(CircleShape).background(dot))
        Spacer(Modifier.width(7.dp))
        Text(
            if (running) "Protected" else "Not protected",
            color = if (running) p.text else p.muted,
            fontSize = 12.sp, fontWeight = FontWeight.SemiBold,
        )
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
        initialValue = 0f, targetValue = 24f,
        animationSpec = infiniteRepeatable(tween(800, easing = LinearEasing), RepeatMode.Restart),
        label = "phase"
    )
    val pulse by transition.animateFloat(
        initialValue = 0f, targetValue = 1f,
        animationSpec = infiniteRepeatable(tween(1600, easing = LinearEasing), RepeatMode.Restart),
        label = "pulse"
    )
    val lineColor = if (running) p.accent else p.faint.copy(alpha = 0.5f)
    Box(Modifier.fillMaxWidth().height(168.dp)) {
        Canvas(Modifier.fillMaxSize()) {
            val y = 34.dp.toPx()
            val x1 = size.width * 0.17f
            val x2 = size.width * 0.50f
            val x3 = size.width * 0.83f
            val dots = PathEffect.dashPathEffect(floatArrayOf(1.5f, 10f), -phase)
            drawLine(lineColor.copy(alpha = 0.85f), Offset(x1 + 38.dp.toPx(), y),
                Offset(x2 - 38.dp.toPx(), y), strokeWidth = 3.dp.toPx(), pathEffect = dots,
                cap = androidx.compose.ui.graphics.StrokeCap.Round)
            drawLine(lineColor.copy(alpha = 0.85f), Offset(x2 + 38.dp.toPx(), y),
                Offset(x3 - 38.dp.toPx(), y), strokeWidth = 3.dp.toPx(), pathEffect = dots,
                cap = androidx.compose.ui.graphics.StrokeCap.Round)
            if (running) {
                // travelling light packet phone -> server
                val t = pulse
                val x = if (t < 0.5f) x1 + 38.dp.toPx() + (x2 - x1 - 76.dp.toPx()) * (t * 2)
                        else x2 + 38.dp.toPx() + (x3 - x2 - 76.dp.toPx()) * ((t - 0.5f) * 2)
                drawCircle(p.accent.copy(alpha = 0.25f), 11.dp.toPx(), Offset(x, y))
                drawCircle(Color.White, 3.5.dp.toPx(), Offset(x, y))
                drawCircle(p.accent.copy(alpha = 0.30f), 44.dp.toPx(), Offset(x3, y),
                    style = Stroke(1.2.dp.toPx()))
            }
        }
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
            DiagramNode(Icons.Filled.PhoneAndroid, t("this_phone"), null, running, Modifier.weight(1f))
            DiagramNode(
                if (mode == ConnMode.TUN) Icons.Filled.Shield else Icons.Filled.SettingsInputComponent,
                if (mode == ConnMode.TUN) t("tun_mode") else t("local_proxy"),
                null, running, Modifier.weight(1f)
            )
            DiagramNode(Icons.Filled.Dns, serverName ?: "—", serverSub, running, Modifier.weight(1f))
        }
        if (pingMs != null) {
            val pingColor = when {
                pingMs < 200 -> p.accent
                pingMs < 450 -> Color(0xFFFFB02E)
                else -> Color(0xFFFF5A4E)
            }
            Row(
                Modifier.align(Alignment.BottomCenter)
                    .glass(p, RoundedCornerShape(50), tint = pingColor)
                    .padding(horizontal = 14.dp, vertical = 7.dp),
                verticalAlignment = Alignment.CenterVertically
            ) {
                Box(Modifier.size(7.dp).clip(CircleShape).background(pingColor))
                Spacer(Modifier.width(8.dp))
                Text(
                    "$pingMs ms", color = p.text, fontSize = 13.5.sp,
                    fontWeight = FontWeight.SemiBold, fontFamily = JetBrainsMono,
                )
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
            Modifier.size(68.dp)
                .glass(p, CircleShape, tint = if (active) p.accent else null)
                .then(
                    if (active) Modifier.background(p.accent.copy(alpha = 0.14f), CircleShape)
                    else Modifier
                )
                .border(
                    1.dp,
                    if (active) p.accent.copy(alpha = 0.7f) else Color.White.copy(alpha = p.borderAlpha * 0.6f),
                    CircleShape
                ),
            contentAlignment = Alignment.Center
        ) {
            Icon(icon, null, tint = if (active) p.accent else p.muted, modifier = Modifier.size(28.dp))
        }
        Spacer(Modifier.height(10.dp))
        Text(
            label, color = p.text, fontSize = 13.5.sp, fontWeight = FontWeight.SemiBold,
            maxLines = 1, overflow = TextOverflow.Ellipsis,
            modifier = Modifier.padding(horizontal = 4.dp),
        )
        if (sub != null) {
            Spacer(Modifier.height(2.dp))
            Text(
                sub, color = p.faint, fontSize = 11.sp, fontFamily = JetBrainsMono,
                maxLines = 1, overflow = TextOverflow.Ellipsis,
                modifier = Modifier.padding(horizontal = 4.dp),
            )
        }
    }
}

@Composable
private fun PowerButton(running: Boolean, onClick: () -> Unit) {
    val p = LocalPalette.current
    val interaction = remember { MutableInteractionSource() }
    val transition = rememberInfiniteTransition(label = "breath")
    val breath by transition.animateFloat(
        initialValue = 0f, targetValue = 1f,
        animationSpec = infiniteRepeatable(tween(2600, easing = LinearEasing), RepeatMode.Reverse),
        label = "breath"
    )
    val glowAlpha by animateFloatAsState(if (running) 0.42f else 0.10f, tween(600), label = "glow")
    Box(contentAlignment = Alignment.Center) {
        // Ambient glow
        Canvas(Modifier.size(240.dp)) {
            drawCircle(
                brush = Brush.radialGradient(
                    colors = listOf(
                        p.accent.copy(alpha = glowAlpha * (0.75f + 0.25f * breath)),
                        p.accent.copy(alpha = glowAlpha * 0.35f),
                        Color.Transparent,
                    ),
                    center = center, radius = size.minDimension / 2,
                ),
                radius = size.minDimension / 2,
            )
        }
        if (running) {
            Box(
                Modifier.size((188 + breath * 10).dp).clip(CircleShape)
                    .border(1.dp, p.accent.copy(alpha = 0.30f - breath * 0.14f), CircleShape)
            )
        }
        Box(
            Modifier.size(164.dp)
                .pressScale(interaction)
                .glass(p, CircleShape, tint = p.accent)
                .background(
                    Brush.verticalGradient(
                        if (running) listOf(
                            p.accent.copy(alpha = 0.92f),
                            p.accent.copy(alpha = 0.68f),
                        ) else listOf(
                            Color.White.copy(alpha = if (p.dark) 0.10f else 0.35f),
                            Color.White.copy(alpha = if (p.dark) 0.03f else 0.12f),
                        )
                    ),
                    CircleShape,
                )
                .border(
                    1.2.dp,
                    Brush.verticalGradient(
                        listOf(
                            Color.White.copy(alpha = 0.85f),
                            if (running) p.accent.copy(alpha = 0.6f)
                            else Color.White.copy(alpha = p.borderAlpha * 0.5f),
                        )
                    ),
                    CircleShape,
                )
                .clickable(interaction, indication = null) { onClick() },
            contentAlignment = Alignment.Center
        ) {
            Icon(
                Icons.Filled.PowerSettingsNew, null,
                tint = if (running) p.onAccent else p.muted,
                modifier = Modifier.size(62.dp)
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
    val thumbY by animateDpAsState(
        if (mode == ConnMode.TUN) 0.dp else 58.dp,
        spring(dampingRatio = 0.8f, stiffness = 420f), label = "modeThumb",
    )
    Box(
        modifier.glass(p, RoundedCornerShape(50)).padding(5.dp)
    ) {
        Box(
            Modifier.offset(y = thumbY).size(52.dp)
                .shadow(8.dp, CircleShape, spotColor = p.accent.copy(alpha = 0.5f))
                .clip(CircleShape)
                .background(
                    Brush.verticalGradient(
                        listOf(p.accent.copy(alpha = 0.95f), p.accent.copy(alpha = 0.78f))
                    )
                )
                .border(1.dp, Color.White.copy(alpha = 0.5f), CircleShape)
        )
        Column {
            ModeIcon(Icons.Filled.Shield, mode == ConnMode.TUN) {
                if (enabled) onSelect(ConnMode.TUN)
            }
            Spacer(Modifier.height(6.dp))
            ModeIcon(Icons.Filled.SettingsInputComponent, mode == ConnMode.LOCAL_PROXY) {
                if (enabled) onSelect(ConnMode.LOCAL_PROXY)
            }
        }
    }
}

@Composable
private fun ModeIcon(icon: ImageVector, selected: Boolean, onClick: () -> Unit) {
    val p = LocalPalette.current
    Box(
        Modifier.size(52.dp).clip(CircleShape)
            .clickable(remember { MutableInteractionSource() }, indication = null) { onClick() },
        contentAlignment = Alignment.Center
    ) {
        Icon(
            icon, null,
            tint = if (selected) p.onAccent else p.muted,
            modifier = Modifier.size(24.dp)
        )
    }
}
