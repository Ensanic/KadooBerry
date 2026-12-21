package ir.kasra.kasrang.ui

import android.Manifest
import android.app.StatusBarManager
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.os.PowerManager
import android.provider.Settings as AndroidSettings
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Check
import androidx.compose.material3.Icon
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.content.ContextCompat
import ir.kasra.kasrang.core.AppState
import ir.kasra.kasrang.data.PingMethod
import ir.kasra.kasrang.data.ThemeMode
import ir.kasra.kasrang.service.KasraTileService
import ir.kasra.kasrang.service.Notifications

@Composable
fun SettingsScreen(state: AppState, onMessage: (String) -> Unit) {
    val p = LocalPalette.current
    val context = LocalContext.current
    val s = state.settings

    var pingUrl by remember(s.pingUrl) { mutableStateOf(s.pingUrl) }
    var port by remember(s.proxyPort) { mutableStateOf(s.proxyPort.toString()) }
    var dns by remember(s.dnsServer) { mutableStateOf(s.dnsServer) }
    var notifGranted by remember {
        mutableStateOf(
            Build.VERSION.SDK_INT < 33 ||
                ContextCompat.checkSelfPermission(context, Manifest.permission.POST_NOTIFICATIONS) ==
                PackageManager.PERMISSION_GRANTED
        )
    }
    val notifLauncher = rememberLauncherForActivityResult(
        ActivityResultContracts.RequestPermission()
    ) { granted -> notifGranted = granted }

    Column(
        Modifier.fillMaxSize().verticalScroll(rememberScrollState())
            .padding(top = 18.dp, bottom = 128.dp)
    ) {
        ScreenTitle(t("settings"))

        SectionLabel("Appearance")
        Card {
            Text(t("theme"), color = p.text, fontSize = 15.5.sp, fontWeight = FontWeight.Medium)
            Spacer(Modifier.height(4.dp))
            Text(t("choose_theme"), color = p.muted, fontSize = 13.sp, lineHeight = 18.sp)
            Spacer(Modifier.height(16.dp))
            SegmentedControl(
                options = listOf(t("default"), t("light"), t("dark")),
                selectedIndex = s.theme.ordinal,
            ) { s.updateTheme(ThemeMode.entries[it]) }

            Spacer(Modifier.height(22.dp))
            Hairline()
            Spacer(Modifier.height(18.dp))
            Row(verticalAlignment = Alignment.CenterVertically) {
                Column(Modifier.weight(1f)) {
                    Text("Liquid Glass", color = p.text, fontSize = 15.5.sp, fontWeight = FontWeight.Medium)
                    Spacer(Modifier.height(3.dp))
                    Text(
                        "Translucency, specular highlights and depth across the whole app.",
                        color = p.muted, fontSize = 13.sp, lineHeight = 18.sp,
                    )
                }
                Spacer(Modifier.width(14.dp))
                Box(
                    Modifier.background(p.accent.copy(alpha = 0.16f), RoundedCornerShape(50))
                        .border(0.8.dp, p.accent.copy(alpha = 0.4f), RoundedCornerShape(50))
                        .padding(horizontal = 12.dp, vertical = 6.dp)
                ) {
                    Text(
                        "${s.glassIntensity}", color = p.accent, fontSize = 14.sp,
                        fontWeight = FontWeight.Bold, fontFamily = JetBrainsMono,
                    )
                }
            }
            Spacer(Modifier.height(8.dp))
            Slider(
                value = s.glassIntensity.toFloat(),
                onValueChange = { s.updateGlassIntensity(it.toInt()) },
                valueRange = 0f..100f,
                colors = SliderDefaults.colors(
                    thumbColor = Color.White,
                    activeTrackColor = p.accent,
                    inactiveTrackColor = if (p.dark) Color.White.copy(alpha = 0.14f)
                    else Color.Black.copy(alpha = 0.12f),
                ),
            )
            Row(Modifier.fillMaxWidth()) {
                Text("Matte", color = p.faint, fontSize = 12.sp, fontWeight = FontWeight.SemiBold,
                    modifier = Modifier.weight(1f))
                Text("Liquid", color = p.faint, fontSize = 12.sp, fontWeight = FontWeight.SemiBold)
            }

            Spacer(Modifier.height(22.dp))
            Hairline()
            Spacer(Modifier.height(18.dp))
            Text(t("accent_color"), color = p.text, fontSize = 15.5.sp, fontWeight = FontWeight.Medium)
            Spacer(Modifier.height(3.dp))
            Text(t("accent_desc"), color = p.muted, fontSize = 13.sp, lineHeight = 18.sp)
            Spacer(Modifier.height(16.dp))
            Row(Modifier.fillMaxWidth(), horizontalArrangement = androidx.compose.foundation.layout.Arrangement.SpaceBetween) {
                AccentColors.forEachIndexed { i, color ->
                    val selected = s.accentIndex == i
                    Box(
                        Modifier.size(38.dp)
                            .pressScale(remember { MutableInteractionSource() })
                            .shadow(
                                if (selected) 10.dp else 3.dp, CircleShape,
                                spotColor = color.copy(alpha = 0.7f),
                            )
                            .clip(CircleShape)
                            .background(
                                Brush.verticalGradient(
                                    listOf(color, color.copy(alpha = 0.72f))
                                )
                            )
                            .border(
                                if (selected) 2.dp else 1.dp,
                                if (selected) Color.White.copy(alpha = 0.9f)
                                else Color.White.copy(alpha = 0.25f),
                                CircleShape,
                            )
                            .clickable(
                                remember { MutableInteractionSource() }, indication = null,
                            ) { s.updateAccent(i) },
                        contentAlignment = Alignment.Center,
                    ) {
                        if (selected) {
                            Icon(Icons.Filled.Check, null, tint = p.onAccent, modifier = Modifier.size(19.dp))
                        }
                    }
                }
            }
        }

        SectionLabel(t("ping_method"))
        Card {
            SegmentedControl(
                options = listOf(t("url_test"), t("real_delay")),
                selectedIndex = if (s.pingMethod == PingMethod.URL_TEST) 0 else 1,
            ) { s.updatePingMethod(if (it == 0) PingMethod.URL_TEST else PingMethod.REAL_DELAY) }
            Spacer(Modifier.height(14.dp))
            Text(
                if (s.pingMethod == PingMethod.URL_TEST) t("ping_desc") else t("real_delay_desc"),
                color = p.muted, fontSize = 13.sp, lineHeight = 19.sp
            )
            Spacer(Modifier.height(16.dp))
            Row(verticalAlignment = Alignment.CenterVertically) {
                GlassField(
                    pingUrl, { pingUrl = it }, "https://…",
                    modifier = Modifier.weight(1f), mono = true,
                )
                Spacer(Modifier.width(10.dp))
                SaveButton { s.updatePingUrl(pingUrl.trim()); onMessage("Saved") }
            }
        }

        SectionLabel("Network")
        Card {
            Text(t("local_proxy_port"), color = p.text, fontSize = 15.5.sp, fontWeight = FontWeight.Medium)
            Spacer(Modifier.height(14.dp))
            Row(verticalAlignment = Alignment.CenterVertically) {
                GlassField(
                    port, { port = it.filter { c -> c.isDigit() } }, "10808",
                    modifier = Modifier.weight(1f), mono = true,
                )
                Spacer(Modifier.width(10.dp))
                SaveButton {
                    val v = port.toIntOrNull()
                    if (v != null && v in 1024..65534) { s.updateProxyPort(v); onMessage("Saved") }
                    else onMessage("Port must be 1024–65534")
                }
            }
            Spacer(Modifier.height(12.dp))
            Text(t("port_desc"), color = p.muted, fontSize = 13.sp, lineHeight = 19.sp)
            Spacer(Modifier.height(20.dp))
            Hairline()
            Spacer(Modifier.height(18.dp))
            Text(t("dns_server"), color = p.text, fontSize = 15.5.sp, fontWeight = FontWeight.Medium)
            Spacer(Modifier.height(3.dp))
            Text(t("dns_desc"), color = p.muted, fontSize = 13.sp, lineHeight = 18.sp)
            Spacer(Modifier.height(14.dp))
            Row(verticalAlignment = Alignment.CenterVertically) {
                GlassField(
                    dns, { dns = it }, "1.1.1.1",
                    modifier = Modifier.weight(1f), mono = true,
                )
                Spacer(Modifier.width(10.dp))
                SaveButton { s.updateDns(dns.trim()); onMessage("Saved") }
            }
        }

        SectionLabel("Behavior")
        Card(contentPadding = 20.dp) {
            ToggleRow(t("connect_auto"), t("connect_auto_desc"), s.connectAutomatically) {
                s.updateConnectAutomatically(it)
            }
            ToggleRow(t("start_on_boot"), t("start_on_boot_desc"), s.startOnBoot) {
                s.updateStartOnBoot(it)
            }
            ToggleRow(t("pinned_notif"), t("pinned_notif_desc"), s.pinnedNotification) { v ->
                s.updatePinnedNotification(v)
                if (v) Notifications.pinned(context) else Notifications.clearPinned(context)
            }
            Row(
                Modifier.fillMaxWidth().padding(vertical = 13.dp),
                verticalAlignment = Alignment.CenterVertically
            ) {
                Column(Modifier.weight(1f).padding(end = 16.dp)) {
                    Text(t("qs_tile"), color = p.text, fontSize = 15.5.sp, fontWeight = FontWeight.Medium)
                    Spacer(Modifier.height(3.dp))
                    Text(t("qs_tile_desc"), color = p.muted, fontSize = 13.sp, lineHeight = 18.sp)
                }
                GlassButton(t("add_tile")) { requestAddTile(context, onMessage) }
            }
            Hairline()
            ToggleRow(t("encrypt"), t("encrypt_desc"), s.encryptServers) { v ->
                s.updateEncryptServers(v)
                state.persist()
            }
            ToggleRow(t("block_quic"), t("block_quic_desc"), s.blockQuic) { s.updateBlockQuic(it) }
            ToggleRow(t("ipv6"), t("ipv6_desc"), s.ipv6) { s.updateIpv6(it) }
            ToggleRow(t("verbose_log"), t("verbose_log_desc"), s.verboseLog, showDivider = false) {
                s.updateVerboseLog(it)
            }
        }

        SectionLabel(t("permissions"))
        Card {
            Row(
                Modifier.fillMaxWidth().padding(vertical = 6.dp),
                verticalAlignment = Alignment.CenterVertically
            ) {
                Column(Modifier.weight(1f).padding(end = 16.dp)) {
                    Text(t("notifications"), color = p.text, fontSize = 15.5.sp, fontWeight = FontWeight.Medium)
                    Spacer(Modifier.height(3.dp))
                    Text(
                        if (notifGranted) t("notif_allowed") else t("notif_denied"),
                        color = p.muted, fontSize = 13.sp
                    )
                }
                if (notifGranted) {
                    Box(
                        Modifier.size(28.dp).clip(CircleShape).background(p.accent),
                        contentAlignment = Alignment.Center,
                    ) {
                        Icon(Icons.Filled.Check, null, tint = p.onAccent, modifier = Modifier.size(17.dp))
                    }
                } else {
                    GlassButton(t("allow")) {
                        if (Build.VERSION.SDK_INT >= 33) {
                            notifLauncher.launch(Manifest.permission.POST_NOTIFICATIONS)
                        }
                    }
                }
            }
            Spacer(Modifier.height(8.dp))
            Hairline()
            PermissionRow(t("battery"), t("battery_desc"), t("allow")) {
                val pm = context.getSystemService(PowerManager::class.java)
                if (!pm.isIgnoringBatteryOptimizations(context.packageName)) {
                    runCatching {
                        context.startActivity(
                            Intent(
                                AndroidSettings.ACTION_REQUEST_IGNORE_BATTERY_OPTIMIZATIONS,
                                Uri.parse("package:${context.packageName}")
                            )
                        )
                    }.onFailure {
                        context.startActivity(Intent(AndroidSettings.ACTION_IGNORE_BATTERY_OPTIMIZATION_SETTINGS))
                    }
                } else onMessage("Already exempt")
            }
            Hairline()
            PermissionRow(t("always_on"), t("always_on_desc"), t("open")) {
                runCatching {
                    context.startActivity(Intent("android.settings.VPN_SETTINGS"))
                }.onFailure {
                    context.startActivity(Intent(AndroidSettings.ACTION_SETTINGS))
                }
            }
        }
    }
}

@Composable
private fun SaveButton(onClick: () -> Unit) {
    val p = LocalPalette.current
    val interaction = remember { MutableInteractionSource() }
    Box(
        Modifier.height(50.dp)
            .pressScale(interaction)
            .shadow(8.dp, RoundedCornerShape(50), spotColor = p.accent.copy(alpha = 0.5f))
            .clip(RoundedCornerShape(50))
            .background(
                Brush.verticalGradient(listOf(p.accent, p.accent.copy(alpha = 0.8f)))
            )
            .border(1.dp, Color.White.copy(alpha = 0.5f), RoundedCornerShape(50))
            .clickable(interaction, indication = null) { onClick() }
            .padding(horizontal = 20.dp),
        contentAlignment = Alignment.Center,
    ) {
        Text(t("save"), color = p.onAccent, fontSize = 14.5.sp, fontWeight = FontWeight.Bold)
    }
}

@Composable
private fun PermissionRow(title: String, desc: String, button: String, onClick: () -> Unit) {
    val p = LocalPalette.current
    Row(
        Modifier.fillMaxWidth().padding(vertical = 13.dp),
        verticalAlignment = Alignment.CenterVertically
    ) {
        Column(Modifier.weight(1f).padding(end = 16.dp)) {
            Text(title, color = p.text, fontSize = 15.5.sp, fontWeight = FontWeight.Medium)
            Spacer(Modifier.height(3.dp))
            Text(desc, color = p.muted, fontSize = 13.sp, lineHeight = 18.sp)
        }
        GlassButton(button, onClick = onClick)
    }
}

private fun requestAddTile(context: Context, onMessage: (String) -> Unit) {
    if (Build.VERSION.SDK_INT >= 33) {
        val sbm = context.getSystemService(StatusBarManager::class.java)
        sbm.requestAddTileService(
            ComponentName(context, KasraTileService::class.java),
            "KasraNG",
            android.graphics.drawable.Icon.createWithResource(context, ir.kasra.kasrang.R.drawable.ic_tile),
            { it.run() },
            { result -> onMessage(if (result == 0) "Tile added" else "Tile request finished ($result)") }
        )
    } else {
        onMessage("Add the KasraNG tile from the Quick Settings edit screen")
    }
}
