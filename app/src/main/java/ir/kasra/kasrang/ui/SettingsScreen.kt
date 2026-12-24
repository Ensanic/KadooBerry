package ir.kasra.kasrang.ui

import android.app.StatusBarManager
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.os.PowerManager
import android.provider.Settings as AndroidSettings
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.material.icons.outlined.BrightnessAuto
import androidx.compose.material.icons.outlined.DarkMode
import androidx.compose.material.icons.outlined.ExpandMore
import androidx.compose.material.icons.outlined.LightMode
import androidx.compose.material.icons.outlined.Lock
import androidx.compose.material.icons.outlined.NetworkCheck
import androidx.compose.material.icons.outlined.PhoneAndroid
import androidx.compose.material.icons.outlined.PowerSettingsNew
import androidx.compose.material.icons.outlined.Router
import androidx.compose.material.icons.outlined.Shield
import androidx.compose.material.icons.outlined.Sync
import androidx.compose.foundation.background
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
import androidx.compose.ui.semantics.semantics
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material.icons.outlined.Info
import androidx.compose.material.icons.outlined.Terminal
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Check
import androidx.compose.material3.Icon
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.produceState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import kotlinx.coroutines.launch
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import ir.kasra.kasrang.KasraApp
import ir.kasra.kasrang.core.AppState
import ir.kasra.kasrang.core.ConnectionController
import ir.kasra.kasrang.core.Language
import ir.kasra.kasrang.core.LogLevel
import ir.kasra.kasrang.core.Phase
import ir.kasra.kasrang.data.AppLanguage
import ir.kasra.kasrang.data.ConnMode
import androidx.compose.material.icons.outlined.Dns
import ir.kasra.kasrang.data.PingMethod
import ir.kasra.kasrang.data.ThemeMode
import ir.kasra.kasrang.service.KasraTileService
import ir.kasra.kasrang.service.Notifications

@Composable
fun SettingsScreen(
    state: AppState,
    onMessage: (String) -> Unit,
    onLog: () -> Unit,
    onAbout: () -> Unit,
    onAppLock: (Boolean) -> Unit,
    onGuide: () -> Unit = {},
    confirmSettings: (() -> Unit) -> Unit = {},
    searchTarget: String? = null, consumed: () -> Unit = {},
) {
    val p = LocalPalette.current
    val context = LocalContext.current
    val s = state.settings
    val scope = rememberCoroutineScope()
    val protection = remember { context.getSharedPreferences("security", 0) }
    var guard by remember { mutableStateOf(protection.getBoolean("lockSettings", false)) }
    var verified by remember { mutableStateOf(false) }
    androidx.lifecycle.compose.LifecycleEventEffect(androidx.lifecycle.Lifecycle.Event.ON_STOP) { verified = false }
    if (guard && !verified) {
        Column(Modifier.fillMaxSize().padding(24.dp), verticalArrangement = Arrangement.Center) {
            Hint("Confirm your Android screen lock to open settings.")
            ActionButton("Unlock settings", primary = true) { confirmSettings { verified = true } }
        }
        return
    }

    var pingUrl by remember(s.pingUrl) { mutableStateOf(s.pingUrl) }
    var port by remember(s.proxyPort) { mutableStateOf(s.proxyPort.toString()) }
    var dns by remember(s.dnsServer) { mutableStateOf(s.dnsServer) }
    val notifGranted = notificationsEnabled()
    var query by rememberSaveable { mutableStateOf("") }
    var detail by rememberSaveable(Language.persian) { mutableStateOf<String?>(null) }
    androidx.activity.compose.BackHandler(detail != null) { detail = null }
    LaunchedEffect(searchTarget) {
        if (searchTarget != null) {
            detail = searchTarget.takeUnless { it.isEmpty() || it == "Appearance" || it.startsWith("?") }
            query = when {
                searchTarget.startsWith("?") -> searchTarget.drop(1)
                searchTarget == "Appearance" -> "Appearance"
                else -> ""
            }
            consumed()
        }
    }
    val listScroll = rememberScrollState()
    val detailScroll = rememberScrollState()
    val filter = SettingsFilter(query.trim(), detail) { detail = it }
    androidx.compose.runtime.LaunchedEffect(detail) { detailScroll.scrollTo(0) }

    Column(
        Modifier.fillMaxSize().verticalScroll(if (detail == null) listScroll else detailScroll).padding(vertical = 18.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        if (detail == null) {
            ScreenTitle("Settings") {
                ToolbarButton(Icons.Outlined.Terminal, "Open log", onClick = onLog)
                Spacer(Modifier.width(10.dp))
                ToolbarButton(Icons.Outlined.Info, "About KadooBerry", onClick = onAbout)
            }
            SearchField(query, { query = it }, "Search settings")
            if (filter.matches("Appearance", "Language")) Card(Modifier.padding(vertical = 6.dp), contentPadding = 14.dp) {
                SettingTitle("Appearance", Modifier.padding(start = 4.dp, bottom = 10.dp))
                SegmentedControl(
                    options = listOf(t("default"), t("light"), t("dark")),
                    icons = listOf(Icons.Outlined.BrightnessAuto, Icons.Outlined.LightMode, Icons.Outlined.DarkMode),
                    selectedIndex = s.theme.ordinal,
                ) { s.updateTheme(ThemeMode.entries[it]) }
                Spacer(Modifier.height(18.dp))
                SettingTitle("Language", Modifier.padding(start = 4.dp, bottom = 10.dp))
                SegmentedControl(listOf("System", "English", "فارسی"), s.language.ordinal) {
                    (context.applicationContext as KasraApp).applyLanguage(AppLanguage.entries[it])
                }
                StyleOptions()
            }
        } else {
            ScreenTitle("Settings", onBack = { detail = null })
        }
        // The rows cover the background and leave one pixel of it between them as a divider.
        Column(Modifier.padding(horizontal = 16.dp).panel(p, Corners.card).background(p.hairline),
            verticalArrangement = Arrangement.spacedBy(1.dp)) {
        val start = if (s.connectAutomatically) "Connect on launch" else "Manual start"
        val stop = if (s.timerMinutes == 0) "No timer" else "Stop after ${s.timerMinutes} min"
        filter.SettingsGroup(Icons.Outlined.PowerSettingsNew, "Start & stop", "$start · $stop") {
            ToggleRow(t("connect_auto"), t("connect_auto_desc"), s.connectAutomatically) {
                s.updateConnectAutomatically(it)
            }
            ToggleRow(t("start_on_boot"), t("start_on_boot_desc"), s.startOnBoot) {
                s.updateStartOnBoot(it)
            }
            ScheduleOptions()
            Spacer(Modifier.height(16.dp))
            SettingTitle("Disconnect timer", style = KasraTypography.titleSmall.copy(fontSize = 15.sp))
            Spacer(Modifier.height(10.dp))
            val minutes = listOf(0, 15, 30, 60)
            SegmentedControl(
                options = listOf("Off", "15 min", "30 min", "1 hour"),
                selectedIndex = minutes.indexOf(s.timerMinutes).coerceAtLeast(0),
            ) { s.updateTimer(minutes[it]) }
            Spacer(Modifier.height(12.dp))
            Text("The timer resets when you connect or resume. Traffic may go directly when it ends.",
                color = p.muted, fontSize = 13.sp, lineHeight = 18.sp)
        }
        filter.SettingsGroup(Icons.Outlined.Shield, "Connection protection",
            "Kill Switch ${if (s.killSwitch) "on" else "off"} · Auto Reconnect ${if (s.autoReconnect) "on" else "off"}") {
            ToggleRow("Kill Switch",
                "If the VPN drops in TUN mode, holds back traffic until it returns or you disconnect. Apps that skip the VPN stay online.",
                s.killSwitch) {
                s.updateKillSwitch(it)
                if (!it && ConnectionController.session.phase == Phase.Blocked)
                    ConnectionController.control(context, ConnectionController.DISCONNECT)
            }
            ToggleRow("Auto Reconnect",
                "Checks that the server still answers and connects again if it stops. Ultra Low Usage pauses the checks.",
                s.autoReconnect) { s.updateAutoReconnect(it) }
            Spacer(Modifier.height(12.dp))
            Text("To block traffic even when KadooBerry is not running, turn on Always-on VPN under Android controls.",
                color = p.muted, fontSize = 13.sp, lineHeight = 18.sp)
        }
        val refresh = if (s.subAutoRefreshHours == 0) "Manual refresh" else "Refresh every ${s.subAutoRefreshHours} h"
        val failover = if (s.autoFailover) "Failover on" else "Failover off"
        filter.SettingsGroup(Icons.Outlined.Sync, "Data & automation",
            if (s.ultraLowUsage) "Ultra Low Usage · Tracking paused" else "$failover · $refresh") {
            DataControls(state, onMessage)
            LocalPrivacyOptions()
            var paused by remember { mutableStateOf(ir.kasra.kasrang.core.LogBus.paused) }
            ToggleRow("Pause activity history", "Clear the local log, timeline and server tests. Data budgets continue to work.", paused) { enabled ->
                ir.kasra.kasrang.core.LogBus.pause(enabled)
                if (enabled) { state.features.timeline.clear(); state.features.clearHealth() }
                context.getSharedPreferences("dashboard", 0).edit().putBoolean("noHistory", enabled).apply()
                paused = enabled
            }
            DataReport(state, onMessage)
        }
        filter.SettingsGroup(Icons.Outlined.PhoneAndroid, "Android controls",
            "Shortcuts, notifications & permissions") {
            Hint("For Always-on VPN, open Android VPN settings, tap the gear next to KadooBerry and enable Always-on VPN. Use TUN mode.")
            Spacer(Modifier.height(10.dp))
            ActionButton("Open VPN settings", Modifier.fillMaxWidth()) {
                runCatching { context.startActivity(Intent(AndroidSettings.ACTION_VPN_SETTINGS)) }
                    .onFailure { onMessage("Open VPN settings") }
            }
            PeerControls(state, onMessage)
            WidgetButton(onMessage)
            ToggleRow(t("pinned_notif"), t("pinned_notif_desc"), s.pinnedNotification) { v ->
                s.updatePinnedNotification(v)
                if (v) Notifications.pinned(context) else Notifications.clearPinned(context)
            }
            Row(
                Modifier.fillMaxWidth().padding(vertical = 13.dp),
                verticalAlignment = Alignment.CenterVertically
            ) {
                Column(Modifier.weight(1f).padding(end = 16.dp)) {
                    SettingTitle(t("qs_tile"), style = KasraTypography.titleSmall.copy(fontSize = 15.sp))
                    Spacer(Modifier.height(3.dp))
                    Text(t("qs_tile_desc"), color = p.muted, fontSize = 13.sp, lineHeight = 18.sp)
                }
                ActionButton(t("add_tile")) { requestAddTile(context, onMessage) }
            }
            Hairline()
            Row(
                Modifier.fillMaxWidth().padding(vertical = 6.dp),
                verticalAlignment = Alignment.CenterVertically
            ) {
                Column(Modifier.weight(1f).padding(end = 16.dp)) {
                    SettingTitle(t("notifications"), style = KasraTypography.titleSmall.copy(fontSize = 15.sp))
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
                    ActionButton(t("open")) {
                        Notifications.openSettings(context)
                    }
                }
            }
            Spacer(Modifier.height(8.dp))
            Hairline()
            PermissionRow("App battery usage", "Open Battery in Android app info for the system estimate.", t("open")) {
                runCatching {
                    context.startActivity(Intent(AndroidSettings.ACTION_APPLICATION_DETAILS_SETTINGS,
                        Uri.parse("package:${context.packageName}")))
                }.onFailure { onMessage("Device unavailable") }
            }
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
            Hairline()
            LinkRow("Replay guide", showDivider = false, onClick = onGuide)
        }
        val access = when (s.proxyAddress(s.mode)) {
            null -> "TUN · Proxy off"
            "127.0.0.1" -> "This device only · SOCKS5 ${s.proxyPort}"
            else -> "LAN sharing on · SOCKS5 ${s.proxyPort}"
        }
        filter.SettingsGroup(Icons.Outlined.Router, "Proxy access", access) {
            fun applyProxyChange(change: () -> Unit) {
                val session = ConnectionController.session
                if (session.busy) return onMessage("Wait for the connection to finish")
                val mode = session.mode ?: s.mode
                val previous = s.proxyAddress(mode) to s.proxyPort
                change()
                if (session.phase == Phase.Connected && previous != (s.proxyAddress(mode) to s.proxyPort)) {
                    val server = session.server ?: return
                    val consent = ConnectionController.connect(context, server, mode)
                    if (consent != null || ConnectionController.session === session) {
                        ConnectionController.control(context, ConnectionController.DISCONNECT)
                        onMessage("Reconnect to apply proxy settings")
                    }
                }
            }
            Text("LAN sharing has no password and listens on all IPv4 interfaces. Use only on a trusted network.",
                color = p.muted, style = KasraTypography.bodySmall)
            ToggleRow("Proxy in TUN mode", "Run SOCKS5 and HTTP alongside the VPN. Changes reconnect an active tunnel.", s.tunProxy) {
                applyProxyChange { s.updateProxyAccess(it, false, s.localLan) }
            }
            if (s.tunProxy) {
                ToggleRow("Share TUN proxy on LAN", "Let other devices use the proxy while TUN is active.", s.tunLan) {
                    applyProxyChange { s.updateProxyAccess(true, it, s.localLan) }
                }
            }
            if (!s.vpnBridge && !s.wifiProxy) ToggleRow("Share in Local proxy mode", "Allow LAN access when Local proxy is selected on Home.", s.localLan) {
                applyProxyChange { s.updateProxyAccess(s.tunProxy, s.tunLan, it) }
            }
            Spacer(Modifier.height(14.dp))
            SettingTitle(t("local_proxy_port"), style = KasraTypography.titleSmall.copy(fontSize = 15.sp))
            Spacer(Modifier.height(14.dp))
            Row(verticalAlignment = Alignment.CenterVertically) {
                InputField(
                    port, { port = it.filter { c -> c.isDigit() } }, "10808",
                    modifier = Modifier.weight(1f), mono = true,
                )
                Spacer(Modifier.width(10.dp))
                SaveButton {
                    val v = port.toIntOrNull()
                    if (v != null && v in 1024..65534) applyProxyChange { s.updateProxyPort(v) }
                    else onMessage("Port must be 1024–65534")
                }
            }
            Spacer(Modifier.height(12.dp))
            Text(t("port_desc"), color = p.muted, fontSize = 13.sp, lineHeight = 19.sp)
            if (s.proxyAddress(s.mode) == "0.0.0.0") LanButton(state, onMessage)
        }
        val dnsLabel = when {
            s.vpnDoq -> "AdGuard · DoQ"
            s.vpnDoh -> "${s.dnsServer} · DoH"
            else -> s.dnsServer
        }
        filter.SettingsGroup(Icons.Outlined.Dns, "DNS & network", "DNS $dnsLabel · IPv6 ${if (s.ipv6) "on" else "off"}") {
            SettingTitle(t("dns_server"), style = KasraTypography.titleSmall.copy(fontSize = 15.sp))
            Spacer(Modifier.height(3.dp))
            Text(t("dns_desc"), color = p.muted, fontSize = 13.sp, lineHeight = 18.sp)
            Spacer(Modifier.height(14.dp))
            Row(verticalAlignment = Alignment.CenterVertically) {
                InputField(
                    dns, { dns = it }, "1.1.1.1",
                    modifier = Modifier.weight(1f), mono = true,
                )
                Spacer(Modifier.width(10.dp))
                SaveButton {
                    val address = dns.trim()
                    if ('/' in address || ir.kasra.kasrang.core.IpRules.network(address) == null)
                        onMessage("Enter one IPv4 or IPv6 DNS address")
                    else { s.updateDns(address); onMessage("Saved") }
                }
            }
            Spacer(Modifier.height(12.dp))
            ToggleRow("Refresh map origin", "Check your public IP directly with Cloudflare while connected. Disabled with Kill Switch or Ultra Low Usage.", s.originCheck) { s.updateOriginCheck(it) }
            ToggleRow("DNS over QUIC via AdGuard DNS", "Uses AdGuard DNS through your tunnel instead of the selected resolver. Requires UDP support.", s.vpnDoq) { s.updateVpnDoq(it) }
            ToggleRow("DNS over HTTPS", "For tunnel DNS only. Each resolver must support HTTPS at its IP on /dns-query. Reconnect after changing this.", s.vpnDoh) { s.updateVpnDoh(it) }
            ToggleRow("Prioritize UDP traffic","Gaming enables local UDP priority on compatible transports. Reconnect to apply.",s.udpPriority) {
                s.updateUdpPriority(it)
            }
            ToggleRow(t("block_quic"), t("block_quic_desc"), s.blockQuic) { s.updateBlockQuic(it) }
            ToggleRow(t("ipv6"), t("ipv6_desc"), s.ipv6) { s.updateIpv6(it) }
            Spacer(Modifier.height(13.dp))
            SettingTitle("Log level", style = KasraTypography.titleSmall.copy(fontSize = 15.sp))
            Spacer(Modifier.height(3.dp))
            Text("How much Xray writes to the activity log, from your next connection. Info and Debug can include the addresses you visit.",
                color = p.muted, fontSize = 13.sp, lineHeight = 18.sp)
            Spacer(Modifier.height(10.dp))
            SegmentedControl(
                options = listOf("Errors", "Warnings", "Info", "Debug"),
                selectedIndex = s.logLevel.ordinal,
            ) { s.updateLogLevel(LogLevel.entries[it]) }
        }
        filter.SettingsGroup(Icons.Outlined.NetworkCheck, "Latency tests",
            if (s.pingMethod == PingMethod.URL_TEST) "HTTPS through the server" else "TCP handshake") {
            SettingTitle("Latency test", style = KasraTypography.titleSmall.copy(fontSize = 15.sp))
            Spacer(Modifier.height(10.dp))
            SegmentedControl(
                options = listOf(t("url_test"), t("real_delay")),
                selectedIndex = if (s.pingMethod == PingMethod.URL_TEST) 0 else 1,
            ) { s.updatePingMethod(if (it == 0) PingMethod.URL_TEST else PingMethod.REAL_DELAY) }
            Spacer(Modifier.height(14.dp))
            Text(
                if (s.pingMethod == PingMethod.URL_TEST) t("ping_desc") else t("real_delay_desc"),
                color = p.muted, fontSize = 13.sp, lineHeight = 19.sp
            )
            if (s.pingMethod == PingMethod.URL_TEST) {
                Spacer(Modifier.height(16.dp))
                Row(verticalAlignment = Alignment.CenterVertically) {
                    InputField(
                        pingUrl, { pingUrl = it }, "https://…",
                        modifier = Modifier.weight(1f), mono = true,
                    )
                    Spacer(Modifier.width(10.dp))
                    SaveButton {
                        val url = runCatching { java.net.URI(pingUrl.trim()) }.getOrNull()
                        if (url?.scheme != "https" || url.host.isNullOrEmpty()) onMessage("Enter an HTTPS URL")
                        else { s.updatePingUrl(url.toString()); onMessage("Saved") }
                    }
                }
            }
        }
        filter.SettingsGroup(Icons.Outlined.Lock, "Backups & security",
            if (s.encryptServers) "Saved servers are encrypted" else "Saved servers are unencrypted") {
            ToggleRow("Lock settings", "Use your device PIN, screen lock or biometrics before opening Settings.", guard) { value ->
                confirmSettings {
                    verified = true
                    guard = value
                    protection.edit().putBoolean("lockSettings", value).apply()
                }
            }
            ToggleRow("App lock", "Ask for your fingerprint, face or screen lock when you open KadooBerry.",
                s.appLock, onChange = onAppLock)
            if (s.encryptServers) {
                val hardware by produceState<Boolean?>(null) {
                    value = kotlinx.coroutines.withContext(kotlinx.coroutines.Dispatchers.IO) {
                        ir.kasra.kasrang.data.Store(context).hardwareBacked()
                    }
                }
                Hint(when (hardware) {
                    true -> "Hardware-backed Android Keystore"
                    false -> "Software-backed Android Keystore"
                    null -> "Key protection level unavailable"
                })
            }
            ToggleRow(t("encrypt"), t("encrypt_desc"), s.encryptServers) { v ->
                s.updateEncryptServers(v)
                scope.launch {
                    try {
                        state.persist()
                    } catch (e: Exception) {
                        if (e is kotlinx.coroutines.CancellationException) throw e
                        s.updateEncryptServers(!v)
                        onMessage("Could not save the encryption change")
                    }
                }
            }
            BackupControls(state, onMessage)
        }
        }
    }
}

private class SettingsFilter(val query: String, val selected: String?, val select: (String?) -> Unit) {
    fun matches(title: String, summary: String): Boolean {
        val terms = when (title) {
            "Connection protection" -> listOf("Kill Switch", "Auto Reconnect")
            "Start & stop" -> listOf("Disconnect timer", "Connect on launch", "Start on boot")
            "Data & automation" -> listOf("Ultra Low Usage", "Automatic failover", "Subscription refresh")
            "Android controls" -> listOf("Quick Settings", "Notifications", "Always-on VPN", "Widget")
            "DNS & network" -> listOf("IPv6", "Block QUIC", "Log level")
            "Proxy access" -> listOf("Proxy in TUN mode", "Share TUN proxy on LAN", "Port")
            "Latency tests" -> listOf("HTTPS request", "TCP handshake", "Ping")
            "Backups & security" -> listOf("Save backup", "App lock", "Encryption")
            else -> emptyList()
        }
        return (terms + title + summary).any { it.contains(query, true) || Language.tr(it).contains(query, true) }
    }
}

@Composable
private fun SettingsFilter.SettingsGroup(icon: ImageVector, title: String, summary: String, content: @Composable () -> Unit) {
    val p = LocalPalette.current
    val open = selected == title
    if (!open && (selected != null || !matches(title, summary))) return
    val angle by animateFloatAsState(if (open) 180f else 0f, label = "Group indicator")
    Column(Modifier.fillMaxWidth().background(p.card)) {
        Row(
            Modifier.fillMaxWidth().clickable(role = Role.Button) { select(if (open) null else title) }
                .semantics { stateDescription = Language.tr(if (open) "Expanded" else "Collapsed") }
                .padding(horizontal = 16.dp, vertical = 13.dp),
            horizontalArrangement = Arrangement.spacedBy(12.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Box(Modifier.size(38.dp).background(p.tonal, Corners.control), contentAlignment = Alignment.Center) {
                Icon(icon, null, tint = p.accent, modifier = Modifier.size(20.dp))
            }
            Column(Modifier.weight(1f)) {
                Text(title, style = KasraTypography.titleMedium, fontSize = 15.sp, color = p.text)
                Text(summary, style = KasraTypography.bodySmall, color = p.muted)
            }
            Icon(Icons.Outlined.ExpandMore, null, tint = p.muted, modifier = Modifier.size(19.dp).rotate(angle))
        }
        AnimatedVisibility(open, enter = androidx.compose.animation.fadeIn() + androidx.compose.animation.slideInHorizontally { it / 8 }) {
            Column(Modifier.padding(start = 18.dp, end = 18.dp, bottom = 16.dp)) {
                Hairline()
                Spacer(Modifier.height(12.dp))
                content()
            }
        }
    }
}

@Composable
private fun SaveButton(onClick: () -> Unit) {
    ActionButton(t("save"), primary = true, onClick = onClick)
}

@Composable
private fun PermissionRow(title: String, desc: String, button: String, onClick: () -> Unit) {
    val p = LocalPalette.current
    Row(
        Modifier.fillMaxWidth().padding(vertical = 13.dp),
        verticalAlignment = Alignment.CenterVertically
    ) {
        Column(Modifier.weight(1f).padding(end = 16.dp)) {
            SettingTitle(title, style = KasraTypography.titleSmall.copy(fontSize = 15.sp))
            Spacer(Modifier.height(3.dp))
            Text(desc, color = p.muted, fontSize = 13.sp, lineHeight = 18.sp)
        }
        ActionButton(button, onClick = onClick)
    }
}

private fun requestAddTile(context: Context, onMessage: (String) -> Unit) {
    if (Build.VERSION.SDK_INT >= 33) {
        val sbm = context.getSystemService(StatusBarManager::class.java)
        sbm.requestAddTileService(
            ComponentName(context, KasraTileService::class.java),
            Language.tr("KadooBerry"),
            android.graphics.drawable.Icon.createWithResource(context, Language.icon),
            { it.run() },
            { result -> onMessage(if (result == 0) "Tile added" else "Tile request finished ($result)") }
        )
    } else {
        onMessage("Add the KadooBerry tile from the Quick Settings edit screen")
    }
}
