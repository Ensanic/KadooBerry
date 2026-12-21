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
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Check
import androidx.compose.material3.Icon
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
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

    val fieldColors = OutlinedTextFieldDefaults.colors(
        focusedBorderColor = p.accent, unfocusedBorderColor = p.cardBorder,
        focusedTextColor = p.text, unfocusedTextColor = p.text,
        focusedContainerColor = Color.White.copy(alpha = p.glassAlpha * 0.7f),
        unfocusedContainerColor = Color.White.copy(alpha = p.glassAlpha * 0.7f),
        cursorColor = p.accent,
    )

    Column(
        Modifier.fillMaxSize().verticalScroll(rememberScrollState())
            .padding(top = 28.dp, bottom = 120.dp)
    ) {
        ScreenTitle(t("settings"))

        SectionLabel(t("language"))
        Card {
            Text(t("choose_language"), color = p.muted, fontSize = 15.sp)
            Spacer(Modifier.height(14.dp))
            Row(Modifier.horizontalScroll(rememberScrollState())) {
                listOf(
                    "default" to t("default"), "en" to "English", "fa" to "فارسی",
                    "zh" to "中文", "ru" to "Русский"
                ).forEach { (code, label) ->
                    Chip(label, s.language == code) { s.updateLanguage(code) }
                    Spacer(Modifier.size(10.dp))
                }
            }
        }

        SectionLabel(t("theme"))
        Card {
            Text(t("choose_theme"), color = p.muted, fontSize = 15.sp)
            Spacer(Modifier.height(14.dp))
            Row {
                Chip(t("default"), s.theme == ThemeMode.DEFAULT) { s.updateTheme(ThemeMode.DEFAULT) }
                Spacer(Modifier.size(10.dp))
                Chip(t("light"), s.theme == ThemeMode.LIGHT) { s.updateTheme(ThemeMode.LIGHT) }
                Spacer(Modifier.size(10.dp))
                Chip(t("dark"), s.theme == ThemeMode.DARK) { s.updateTheme(ThemeMode.DARK) }
            }
        }

        SectionLabel(t("ping_method"))
        Card {
            Row {
                Chip(t("url_test"), s.pingMethod == PingMethod.URL_TEST) {
                    s.updatePingMethod(PingMethod.URL_TEST)
                }
                Spacer(Modifier.size(10.dp))
                Chip(t("real_delay"), s.pingMethod == PingMethod.REAL_DELAY) {
                    s.updatePingMethod(PingMethod.REAL_DELAY)
                }
            }
            Spacer(Modifier.height(14.dp))
            Text(
                if (s.pingMethod == PingMethod.URL_TEST) t("ping_desc") else t("real_delay_desc"),
                color = p.muted, fontSize = 15.sp, lineHeight = 22.sp
            )
            Spacer(Modifier.height(14.dp))
            Row(verticalAlignment = Alignment.CenterVertically) {
                OutlinedTextField(
                    value = pingUrl, onValueChange = { pingUrl = it },
                    singleLine = true, shape = RoundedCornerShape(14.dp), colors = fieldColors,
                    modifier = Modifier.weight(1f)
                )
                Spacer(Modifier.size(12.dp))
                Text(t("save"), color = p.accent, fontSize = 16.sp, fontWeight = FontWeight.SemiBold,
                    modifier = Modifier.clickable { s.updatePingUrl(pingUrl.trim()); onMessage("Saved") }
                        .padding(8.dp))
            }
        }

        SectionLabel("Liquid Glass")
        Card {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text("Glassiness", color = p.text, fontSize = 17.sp, modifier = Modifier.weight(1f))
                Text("${s.glassIntensity}", color = p.accent, fontSize = 17.sp,
                    fontWeight = FontWeight.Bold)
            }
            Spacer(Modifier.height(6.dp))
            Text(
                "Controls blur feel, translucency and specular highlights across the whole app.",
                color = p.muted, fontSize = 15.sp, lineHeight = 22.sp
            )
            Spacer(Modifier.height(10.dp))
            androidx.compose.material3.Slider(
                value = s.glassIntensity.toFloat(),
                onValueChange = { s.updateGlassIntensity(it.toInt()) },
                valueRange = 0f..100f,
                colors = androidx.compose.material3.SliderDefaults.colors(
                    thumbColor = p.accent,
                    activeTrackColor = p.accent,
                    inactiveTrackColor = p.cardBorder,
                )
            )
            Row(Modifier.fillMaxWidth()) {
                Text("Matte", color = p.muted, fontSize = 13.sp, modifier = Modifier.weight(1f))
                Text("Liquid", color = p.muted, fontSize = 13.sp)
            }
        }

        SectionLabel(t("accent_color"))
        Card {
            Text(t("accent_desc"), color = p.muted, fontSize = 15.sp)
            Spacer(Modifier.height(16.dp))
            Row(Modifier.horizontalScroll(rememberScrollState())) {
                AccentColors.forEachIndexed { i, color ->
                    Box(
                        Modifier.size(52.dp).clip(CircleShape).background(color)
                            .border(
                                if (s.accentIndex == i) 3.dp else 0.dp,
                                if (s.accentIndex == i) p.text else Color.Transparent,
                                CircleShape
                            )
                            .clickable { s.updateAccent(i) }
                    )
                    Spacer(Modifier.size(14.dp))
                }
            }
        }

        SectionLabel(t("local_proxy_port"))
        Card {
            Row(verticalAlignment = Alignment.CenterVertically) {
                OutlinedTextField(
                    value = port, onValueChange = { port = it.filter { c -> c.isDigit() } },
                    singleLine = true, shape = RoundedCornerShape(14.dp), colors = fieldColors,
                    modifier = Modifier.weight(1f)
                )
                Spacer(Modifier.size(12.dp))
                Text(t("save"), color = p.accent, fontSize = 16.sp, fontWeight = FontWeight.SemiBold,
                    modifier = Modifier.clickable {
                        val v = port.toIntOrNull()
                        if (v != null && v in 1024..65534) { s.updateProxyPort(v); onMessage("Saved") }
                        else onMessage("Port must be 1024–65534")
                    }.padding(8.dp))
            }
            Spacer(Modifier.height(12.dp))
            Text(t("port_desc"), color = p.muted, fontSize = 15.sp, lineHeight = 22.sp)
        }

        SectionLabel(t("dns_server"))
        Card {
            Text(t("dns_desc"), color = p.muted, fontSize = 15.sp, lineHeight = 22.sp)
            Spacer(Modifier.height(14.dp))
            Row(verticalAlignment = Alignment.CenterVertically) {
                OutlinedTextField(
                    value = dns, onValueChange = { dns = it },
                    singleLine = true, shape = RoundedCornerShape(14.dp), colors = fieldColors,
                    modifier = Modifier.weight(1f)
                )
                Spacer(Modifier.size(12.dp))
                Text(t("save"), color = p.accent, fontSize = 16.sp, fontWeight = FontWeight.SemiBold,
                    modifier = Modifier.clickable { s.updateDns(dns.trim()); onMessage("Saved") }
                        .padding(8.dp))
            }
        }

        Spacer(Modifier.height(22.dp))
        Card {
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
            // QS tile
            Row(
                Modifier.fillMaxWidth().padding(vertical = 14.dp),
                verticalAlignment = Alignment.CenterVertically
            ) {
                Column(Modifier.weight(1f).padding(end = 12.dp)) {
                    Text(t("qs_tile"), color = p.text, fontSize = 18.sp)
                    Spacer(Modifier.height(4.dp))
                    Text(t("qs_tile_desc"), color = p.muted, fontSize = 14.sp, lineHeight = 20.sp)
                }
                Box(
                    Modifier.glass(p, RoundedCornerShape(16.dp))
                        .clickable { requestAddTile(context, onMessage) }
                        .padding(horizontal = 16.dp, vertical = 10.dp)
                ) { Text(t("add_tile"), color = p.text, fontSize = 15.sp) }
            }
            Box(Modifier.fillMaxWidth().height(1.dp).background(p.cardBorder))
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
                Modifier.fillMaxWidth().padding(vertical = 14.dp),
                verticalAlignment = Alignment.CenterVertically
            ) {
                Column(Modifier.weight(1f)) {
                    Text(t("notifications"), color = p.text, fontSize = 18.sp)
                    Spacer(Modifier.height(4.dp))
                    Text(
                        if (notifGranted) t("notif_allowed") else t("notif_denied"),
                        color = p.muted, fontSize = 14.sp
                    )
                }
                if (notifGranted) {
                    Icon(Icons.Filled.Check, null, tint = p.accent, modifier = Modifier.size(26.dp))
                } else {
                    SmallActionButton(t("allow")) {
                        if (Build.VERSION.SDK_INT >= 33) {
                            notifLauncher.launch(Manifest.permission.POST_NOTIFICATIONS)
                        }
                    }
                }
            }
            Box(Modifier.fillMaxWidth().height(1.dp).background(p.cardBorder))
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
            Box(Modifier.fillMaxWidth().height(1.dp).background(p.cardBorder))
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
private fun PermissionRow(title: String, desc: String, button: String, onClick: () -> Unit) {
    val p = LocalPalette.current
    Row(
        Modifier.fillMaxWidth().padding(vertical = 14.dp),
        verticalAlignment = Alignment.CenterVertically
    ) {
        Column(Modifier.weight(1f).padding(end = 12.dp)) {
            Text(title, color = p.text, fontSize = 18.sp)
            Spacer(Modifier.height(4.dp))
            Text(desc, color = p.muted, fontSize = 14.sp, lineHeight = 20.sp)
        }
        SmallActionButton(button, onClick)
    }
}

@Composable
private fun SmallActionButton(label: String, onClick: () -> Unit) {
    val p = LocalPalette.current
    Box(
        Modifier.glass(p, RoundedCornerShape(16.dp))
            .clickable { onClick() }
            .padding(horizontal = 18.dp, vertical = 10.dp)
    ) { Text(label, color = p.text, fontSize = 15.sp) }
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
