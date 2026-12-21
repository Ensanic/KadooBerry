package ir.kasra.kasrang.ui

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
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material.icons.filled.Check
import androidx.compose.material.icons.filled.SignalCellularAlt
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import ir.kasra.kasrang.core.AppState
import ir.kasra.kasrang.core.CoreManager
import ir.kasra.kasrang.core.LogBus
import ir.kasra.kasrang.data.ServerConfig
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Semaphore
import kotlinx.coroutines.sync.withPermit

@Composable
fun ServersScreen(
    state: AppState,
    onImportClick: () -> Unit,
    onMessage: (String) -> Unit,
) {
    val p = LocalPalette.current
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var query by remember { mutableStateOf("") }
    var filterGroup by remember { mutableStateOf<String?>(null) } // null = All
    val pinging = remember { mutableStateMapOf<String, Boolean>() }
    var busy by remember { mutableStateOf(false) }

    val groups = state.subscriptions.map { it.name } +
        state.servers.map { it.group }.filter { it.isNotEmpty() }.distinct()
            .filter { g -> state.subscriptions.none { it.name == g } }
    val visible = state.servers.filter { s ->
        (filterGroup == null || s.group == filterGroup) &&
            (query.isBlank() || s.name.contains(query, true) ||
                s.address.contains(query, true) || s.protocol.contains(query, true))
    }

    fun pingOne(server: ServerConfig) {
        if (pinging[server.id] == true) return
        pinging[server.id] = true
        scope.launch {
            try {
                val ms = CoreManager.ping(context, server, state.settings)
                server.pingMs = ms; server.pingError = false
                if (CoreManager.connectedServer?.id == server.id) CoreManager.lastPingMs = ms
            } catch (e: Exception) {
                server.pingMs = null; server.pingError = true
                LogBus.add("Ping ${server.name}: ${e.message}")
            } finally {
                pinging[server.id] = false
                // force recomposition of the row
                val idx = state.servers.indexOf(server)
                if (idx >= 0) { state.servers.removeAt(idx); state.servers.add(idx, server) }
            }
        }
    }

    fun testAll() {
        scope.launch {
            val sem = Semaphore(8)
            visible.map { server ->
                async {
                    sem.withPermit {
                        pinging[server.id] = true
                        try {
                            server.pingMs = CoreManager.ping(context, server, state.settings)
                            server.pingError = false
                        } catch (e: Exception) {
                            server.pingMs = null; server.pingError = true
                        } finally { pinging[server.id] = false }
                    }
                }
            }.awaitAll()
            // refresh list
            val copy = state.servers.toList()
            state.servers.clear(); state.servers.addAll(copy)
        }
    }

    Column(Modifier.fillMaxSize().padding(top = 18.dp)) {
        Row(
            Modifier.padding(horizontal = 22.dp).fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Column(Modifier.weight(1f)) {
                Text(
                    t("servers"), color = p.text, fontSize = 33.sp,
                    fontWeight = FontWeight.Bold, letterSpacing = (-0.8).sp,
                )
                Spacer(Modifier.height(4.dp))
                Text(
                    "${state.servers.size} servers",
                    color = p.muted, fontSize = 14.sp,
                )
            }
            GlassIconButton(Icons.Filled.Add, tint = p.accent, size = 46.dp) { onImportClick() }
        }
        Spacer(Modifier.height(20.dp))
        SearchField(query, { query = it }, t("search_servers"))
        Spacer(Modifier.height(14.dp))
        Row(
            Modifier.horizontalScroll(rememberScrollState()).padding(horizontal = 16.dp),
        ) {
            Chip(t("all"), filterGroup == null) { filterGroup = null }
            groups.forEach { g ->
                Spacer(Modifier.size(8.dp))
                Chip(g, filterGroup == g) { filterGroup = g }
            }
        }
        Spacer(Modifier.height(14.dp))
        Row(
            Modifier.padding(horizontal = 16.dp).fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically
        ) {
            GlassButton(t("test_all"), icon = Icons.Filled.SignalCellularAlt) { testAll() }
            Spacer(Modifier.weight(1f))
            val sub = state.subscriptions.firstOrNull { it.name == filterGroup }
            if (sub != null) {
                if (busy) CircularProgressIndicator(color = p.accent, modifier = Modifier.size(24.dp))
                else {
                    GlassIconButton(Icons.Filled.Refresh, tint = p.muted) {
                        busy = true
                        scope.launch {
                            val (count, err) = state.refreshSubscription(sub)
                            busy = false
                            onMessage(err ?: "Updated: $count servers")
                        }
                    }
                    Spacer(Modifier.size(10.dp))
                    GlassIconButton(Icons.Filled.Delete, tint = Color(0xFFFF5A4E)) {
                        state.deleteSubscription(sub)
                        filterGroup = null
                        onMessage("Subscription deleted")
                    }
                }
            }
        }
        Spacer(Modifier.height(16.dp))
        if (visible.isEmpty()) {
            Column(
                Modifier.fillMaxWidth().padding(top = 56.dp, start = 32.dp, end = 32.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
            ) {
                Box(
                    Modifier.size(76.dp).glass(p, CircleShape, tint = p.accent),
                    contentAlignment = Alignment.Center,
                ) {
                    Icon(Icons.Filled.SignalCellularAlt, null, tint = p.faint, modifier = Modifier.size(32.dp))
                }
                Spacer(Modifier.height(18.dp))
                Text("No servers yet", color = p.text, fontSize = 17.sp, fontWeight = FontWeight.SemiBold)
                Spacer(Modifier.height(6.dp))
                Text(
                    "Import a subscription or a config link to get started.",
                    color = p.muted, fontSize = 13.5.sp, lineHeight = 19.sp,
                    textAlign = androidx.compose.ui.text.style.TextAlign.Center,
                )
            }
        }
        LazyColumn(
            Modifier.fillMaxSize().padding(horizontal = 16.dp),
            contentPadding = androidx.compose.foundation.layout.PaddingValues(bottom = 128.dp),
            verticalArrangement = androidx.compose.foundation.layout.Arrangement.spacedBy(10.dp)
        ) {
            items(visible, key = { it.id }) { server ->
                ServerCard(
                    server = server,
                    selected = state.settings.selectedServerId == server.id,
                    pinging = pinging[server.id] == true,
                    onSelect = { state.select(server) },
                    onPing = { pingOne(server) },
                    onDelete = { state.deleteServer(server) },
                )
            }
        }
    }
}

@Composable
private fun ServerCard(
    server: ServerConfig,
    selected: Boolean,
    pinging: Boolean,
    onSelect: () -> Unit,
    onPing: () -> Unit,
    onDelete: () -> Unit,
) {
    val p = LocalPalette.current
    val interaction = remember { androidx.compose.foundation.interaction.MutableInteractionSource() }
    Row(
        Modifier.fillMaxWidth()
            .pressScale(interaction)
            .glass(p, RoundedCornerShape(24.dp), tint = if (selected) p.accent else null)
            .then(
                if (selected) Modifier
                    .background(p.accent.copy(alpha = 0.10f), RoundedCornerShape(24.dp))
                    .border(1.2.dp, p.accent.copy(alpha = 0.75f), RoundedCornerShape(24.dp))
                else Modifier
            )
            .clickable(interaction, indication = null) { onSelect() }
            .padding(start = 16.dp, end = 10.dp, top = 15.dp, bottom = 15.dp),
        verticalAlignment = Alignment.CenterVertically
    ) {
        Box(
            Modifier.background(p.accent.copy(alpha = 0.15f), RoundedCornerShape(10.dp))
                .border(0.8.dp, p.accent.copy(alpha = 0.35f), RoundedCornerShape(10.dp))
                .padding(horizontal = 9.dp, vertical = 6.dp)
        ) {
            Text(
                server.protocol.uppercase(), color = p.accent, fontSize = 10.5.sp,
                fontWeight = FontWeight.Bold, fontFamily = JetBrainsMono, letterSpacing = 0.6.sp,
            )
        }
        Spacer(Modifier.width(13.dp))
        Column(Modifier.weight(1f)) {
            Text(
                server.name, color = p.text, fontSize = 15.5.sp,
                fontWeight = FontWeight.SemiBold,
                maxLines = 1, overflow = TextOverflow.Ellipsis,
            )
            Spacer(Modifier.height(3.dp))
            Text(
                "${server.address}:${server.port}  ${server.summary}",
                color = p.faint, fontSize = 11.5.sp, fontFamily = JetBrainsMono,
                maxLines = 1, overflow = TextOverflow.Ellipsis
            )
        }
        Spacer(Modifier.width(10.dp))
        when {
            pinging -> CircularProgressIndicator(
                color = p.accent, strokeWidth = 2.dp, modifier = Modifier.size(18.dp),
            )
            server.pingMs != null -> {
                val c = when {
                    server.pingMs!! < 200 -> p.accent
                    server.pingMs!! < 450 -> Color(0xFFFFB02E)
                    else -> Color(0xFFFF5A4E)
                }
                Column(horizontalAlignment = Alignment.End) {
                    Text(
                        "${server.pingMs}", color = c, fontSize = 15.sp,
                        fontWeight = FontWeight.Bold, fontFamily = JetBrainsMono,
                    )
                    Text("ms", color = p.faint, fontSize = 10.sp, fontWeight = FontWeight.SemiBold)
                }
            }
            server.pingError -> Text(
                t("timeout"), color = Color(0xFFFF5A4E), fontSize = 12.sp,
                fontWeight = FontWeight.SemiBold,
            )
        }
        Spacer(Modifier.width(6.dp))
        if (selected) {
            Box(
                Modifier.size(24.dp).clip(CircleShape).background(p.accent),
                contentAlignment = Alignment.Center,
            ) {
                Icon(Icons.Filled.Check, null, tint = p.onAccent, modifier = Modifier.size(15.dp))
            }
            Spacer(Modifier.width(2.dp))
        }
        Icon(
            Icons.Filled.SignalCellularAlt, null, tint = p.faint,
            modifier = Modifier.size(38.dp).clip(CircleShape)
                .clickable { onPing() }.padding(8.dp),
        )
        Icon(
            Icons.Filled.Delete, null, tint = p.faint,
            modifier = Modifier.size(38.dp).clip(CircleShape)
                .clickable { onDelete() }.padding(8.dp),
        )
    }
}
