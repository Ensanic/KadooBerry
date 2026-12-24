package ir.kasra.kasrang.ui

import android.app.Activity
import android.net.VpnService
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.DeleteOutline
import androidx.compose.material.icons.outlined.Edit
import androidx.compose.material.icons.rounded.Add
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import ir.kasra.kasrang.core.*
import ir.kasra.kasrang.data.ConnMode
import ir.kasra.kasrang.data.DnsServer
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch

/** A DNS that needs the VPN slot, and what the user gives up by using it. */
private data class DnsConflict(val server: DnsServer, val reason: String, val leaveVpn: Boolean)

@Composable
fun DnsScreen(state: AppState, onMessage: (String) -> Unit) {
    val p = LocalPalette.current
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val s = state.settings
    val alone = DnsController.session
    val vpn = DnsController.vpnOwnsDns
    val shared = if (vpn) s.dnsServers.firstOrNull { it.address == s.dnsServer } else null
    var checking by remember { mutableStateOf<String?>(null) }
    var conflict by remember { mutableStateOf<DnsConflict?>(null) }
    var editing by remember { mutableStateOf<DnsServer?>(null) }
    var adding by rememberSaveable { mutableStateOf(false) }
    var deleting by remember { mutableStateOf<DnsServer?>(null) }
    var consentFor by rememberSaveable { mutableStateOf<String?>(null) }

    val consent = rememberLauncherForActivityResult(ActivityResultContracts.StartActivityForResult()) { result ->
        val server = s.dnsServers.firstOrNull { it.id == consentFor }
        consentFor = null
        if (result.resultCode != Activity.RESULT_OK) onMessage("VPN permission denied")
        else if (server != null) DnsController.start(context, server)
    }

    fun useAlone(server: DnsServer) {
        val prepare = VpnService.prepare(context)
        if (prepare == null) DnsController.start(context, server)
        else {
            consentFor = server.id
            consent.launch(prepare)
        }
    }

    fun connect(server: DnsServer) {
        if (!DnsController.vpnOwnsDns) {
            if (DnsController.otherVpnActive(context)) {
                conflict = DnsConflict(server, "Another VPN app is on. Android allows one at a time.", false)
            } else useAlone(server)
            return
        }
        val session = ConnectionController.session
        val target = session.server
        if (session.phase != Phase.Connected || target == null) {
            return onMessage("Resume or disconnect the VPN first")
        }
        checking = server.id
        scope.launch {
            try {
                val activeChain = if (s.chain.isNotEmpty()) {
                    val byId = state.servers.associateBy { it.id }
                    s.chain.mapNotNull { byId[it] }
                } else emptyList()
                val reason = Dns.vpnBlock(server.address, s.ipv6)
                    ?: if (s.chain.isNotEmpty() && (activeChain.size != s.chain.size || activeChain.size < 2))
                        "Check the Chain Tunnel route."
                    else if (CoreManager.dnsWorksThrough(context.applicationContext, target, s, server, activeChain)) null
                    else "It did not answer through your VPN server."
                val now = ConnectionController.session
                when {
                    now.phase != Phase.Connected || now.server?.id != target.id ->
                        onMessage("The connection changed. Try again.")
                    reason != null -> conflict = DnsConflict(server, reason, true)
                    else -> {
                        s.updateDns(server.address)
                        ConnectionController.connect(context, target, ConnMode.TUN)
                        onMessage("${server.name} now works inside the VPN")
                    }
                }
            } finally { checking = null }
        }
    }

    LazyColumn(
        Modifier.fillMaxSize(),
        contentPadding = PaddingValues(top = 18.dp, bottom = 16.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        item {
            ScreenTitle("DNS") {
                ToolbarButton(Icons.Rounded.Add, "Add DNS") { adding = true }
            }
        }
        item {
            Card {
                Text(
                    when {
                        alone != null -> if (alone.connected) "${alone.server.name} is on" else "Checking ${alone.server.name}…"
                        vpn -> "${shared?.name ?: s.dnsServer} inside the VPN"
                        else -> "DNS is off"
                    },
                    color = p.text, style = KasraTypography.titleLarge,
                )
                Spacer(Modifier.height(4.dp))
                Hint(
                    when {
                        alone != null && ConnectionController.session.active -> "Works on its own, next to the local proxy."
                        alone != null -> "Works on its own, without the VPN."
                        vpn -> "Your VPN is on. A DNS you choose is tested through your VPN server first."
                        else -> "The VPN is off, so a DNS you connect works on its own."
                    },
                )
                DnsController.error?.let {
                    Spacer(Modifier.height(6.dp))
                    Hint(it, p.danger)
                }
            }
        }
        items(s.dnsServers, key = { it.id }) { server ->
            val on = server.id == alone?.server?.id || server == shared
            val blocked = Dns.vpnBlock(server.address, s.ipv6) != null
            Column(
                Modifier.padding(horizontal = 16.dp).fillMaxWidth()
                    .panel(p, Corners.card, if (on) p.accent else null)
                    .padding(start = 16.dp, end = 6.dp, top = 12.dp, bottom = 12.dp),
            ) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Column(Modifier.weight(1f)) {
                        Text(server.name, color = p.text, style = KasraTypography.titleMedium,
                            maxLines = 1, overflow = TextOverflow.Ellipsis, translate = false)
                        Text(server.addresses.joinToString(" · "), color = p.muted, style = KasraTypography.bodySmall)
                    }
                    if (!on) {
                        ToolbarButton(Icons.Outlined.Edit, "Edit ${server.name}", p.muted) { editing = server }
                        ToolbarButton(Icons.Outlined.DeleteOutline, "Delete ${server.name}", p.muted) { deleting = server }
                    }
                }
                Spacer(Modifier.height(8.dp))
                Row(Modifier.padding(end = 10.dp), verticalAlignment = Alignment.CenterVertically) {
                    Text(if (blocked) "Without VPN only" else "VPN or on its own", Modifier.weight(1f),
                        color = p.muted, style = KasraTypography.labelMedium)
                    when {
                        server.id == alone?.server?.id ->
                            ActionButton("Disconnect") { DnsController.stop(context) }
                        server == shared -> ActionButton("In use", enabled = false) {}
                        else -> ActionButton(if (checking == server.id) "Checking…" else "Connect", primary = true,
                            enabled = checking == null && alone?.connected != false && !ConnectionController.session.busy,
                        ) { connect(server) }
                    }
                }
            }
        }
        item {
            Text(
                "On its own, a DNS changes only name lookups. Your IP address stays the same and traffic is not encrypted.",
                Modifier.padding(horizontal = 22.dp), color = p.muted, style = KasraTypography.bodySmall,
            )
        }
    }

    if (adding) DnsEditor(state, null) { adding = false }
    editing?.let { server -> DnsEditor(state, server) { editing = null } }
    deleting?.let { server ->
        ToolDialog("Delete DNS?", { deleting = null }) {
            Hint(server.name, translate = false)
            ActionButton("Delete", Modifier.fillMaxWidth()) {
                s.updateDnsServers(s.dnsServers.filter { it.id != server.id })
                deleting = null
            }
        }
    }
    conflict?.let { (server, reason, leaveVpn) ->
        ToolDialog(if (leaveVpn) "Can’t run with the VPN" else "Replace the other VPN?", { conflict = null }) {
            Hint(reason)
            Hint(if (leaveVpn) "Disconnect the VPN to use ${server.name} on its own."
                else "Connecting ${server.name} turns the other one off.")
            ActionButton(if (leaveVpn) "Disconnect VPN and use DNS" else "Use this DNS",
                Modifier.fillMaxWidth(), primary = true) {
                conflict = null
                if (!leaveVpn) useAlone(server)
                else scope.launch {
                    ConnectionController.control(context, ConnectionController.DISCONNECT)
                    snapshotFlow { ConnectionController.session.active }.first { !it }
                    useAlone(server)
                }
            }
        }
    }
}

@Composable
private fun DnsEditor(state: AppState, server: DnsServer?, close: () -> Unit) {
    val s = state.settings
    var name by rememberSaveable { mutableStateOf(server?.name.orEmpty()) }
    var primary by rememberSaveable { mutableStateOf(server?.address.orEmpty()) }
    var secondary by rememberSaveable { mutableStateOf(server?.secondary.orEmpty()) }
    var error by remember { mutableStateOf("") }
    ToolDialog(if (server == null) "Add DNS" else "Edit DNS", close) {
        InputField(name, { name = it }, "Name")
        InputField(primary, { primary = it }, "Primary server, e.g. 1.1.1.1", mono = true)
        InputField(secondary, { secondary = it }, "Secondary server (optional)", mono = true)
        if (error.isNotEmpty()) Hint(error, LocalPalette.current.danger)
        ActionButton("Save DNS", Modifier.fillMaxWidth(), primary = true) {
            try {
                if (server == null) {
                    require(s.dnsServers.size < 100) { "You can save up to 100 DNS servers." }
                    s.updateDnsServers(s.dnsServers + DnsServer.of(name, primary, secondary))
                } else {
                    val edited = DnsServer.of(name, primary, secondary, server.id)
                    s.updateDnsServers(s.dnsServers.map { if (it.id == server.id) edited else it })
                    // Keep the VPN on the entry it was set to, if the new address allows that.
                    if (s.dnsServer == server.address && Dns.vpnBlock(edited.address, s.ipv6) == null) {
                        s.updateDns(edited.address)
                    }
                }
                close()
            } catch (e: IllegalArgumentException) { error = e.message.orEmpty() }
        }
    }
}
