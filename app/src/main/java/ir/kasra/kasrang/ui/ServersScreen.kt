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
import androidx.compose.material.icons.filled.Search
import androidx.compose.material.icons.filled.SignalCellularAlt
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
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

    Column(Modifier.fillMaxSize().padding(top = 28.dp)) {
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.Top) {
            Column(Modifier.weight(1f)) {
                ScreenTitle(t("servers"), "${t("servers")}: ${state.servers.size}")
            }
            Icon(
                Icons.Filled.Add, null, tint = p.accent,
                modifier = Modifier.padding(end = 20.dp, top = 6.dp).size(30.dp)
                    .clickable { onImportClick() }
            )
        }
        Spacer(Modifier.height(18.dp))
        OutlinedTextField(
            value = query, onValueChange = { query = it },
            placeholder = { Text(t("search_servers"), color = p.muted) },
            trailingIcon = { Icon(Icons.Filled.Search, null, tint = p.muted) },
            singleLine = true,
            shape = RoundedCornerShape(16.dp),
            colors = OutlinedTextFieldDefaults.colors(
                focusedBorderColor = p.accent, unfocusedBorderColor = p.cardBorder,
                focusedTextColor = p.text, unfocusedTextColor = p.text,
                focusedContainerColor = Color.White.copy(alpha = p.glassAlpha),
                unfocusedContainerColor = Color.White.copy(alpha = p.glassAlpha),
                cursorColor = p.accent,
            ),
            modifier = Modifier.padding(horizontal = 16.dp).fillMaxWidth()
        )
        Spacer(Modifier.height(14.dp))
        Row(
            Modifier.horizontalScroll(rememberScrollState()).padding(horizontal = 16.dp),
        ) {
            Chip(t("all"), filterGroup == null) { filterGroup = null }
            groups.forEach { g ->
                Spacer(Modifier.size(10.dp))
                Chip(g, filterGroup == g) { filterGroup = g }
            }
        }
        Spacer(Modifier.height(14.dp))
        Row(
            Modifier.padding(horizontal = 16.dp).fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically
        ) {
            Box(
                Modifier.glass(p, RoundedCornerShape(18.dp))
                    .clickable { testAll() }
                    .padding(horizontal = 18.dp, vertical = 12.dp)
            ) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Icon(Icons.Filled.SignalCellularAlt, null, tint = p.text, modifier = Modifier.size(20.dp))
                    Spacer(Modifier.size(8.dp))
                    Text(t("test_all"), color = p.text, fontSize = 16.sp)
                }
            }
            Spacer(Modifier.weight(1f))
            val sub = state.subscriptions.firstOrNull { it.name == filterGroup }
            if (sub != null) {
                if (busy) CircularProgressIndicator(color = p.accent, modifier = Modifier.size(24.dp))
                else {
                    Icon(Icons.Filled.Refresh, null, tint = p.muted,
                        modifier = Modifier.size(26.dp).clickable {
                            busy = true
                            scope.launch {
                                val (count, err) = state.refreshSubscription(sub)
                                busy = false
                                onMessage(err ?: "Updated: $count servers")
                            }
                        })
                    Spacer(Modifier.size(22.dp))
                    Icon(Icons.Filled.Delete, null, tint = Color(0xFFFF5A4E),
                        modifier = Modifier.size(26.dp).clickable {
                            state.deleteSubscription(sub)
                            filterGroup = null
                            onMessage("Subscription deleted")
                        })
                }
            }
        }
        Spacer(Modifier.height(14.dp))
        LazyColumn(
            Modifier.fillMaxSize().padding(horizontal = 16.dp),
            contentPadding = androidx.compose.foundation.layout.PaddingValues(bottom = 120.dp),
            verticalArrangement = androidx.compose.foundation.layout.Arrangement.spacedBy(12.dp)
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
    Row(
        Modifier.fillMaxWidth()
            .glass(p, RoundedCornerShape(24.dp), tint = if (selected) p.accent else null)
            .then(if (selected) Modifier.border(1.4.dp, p.accent.copy(alpha = 0.85f), RoundedCornerShape(24.dp)) else Modifier)
            .clickable { onSelect() }
            .padding(horizontal = 16.dp, vertical = 16.dp),
        verticalAlignment = Alignment.CenterVertically
    ) {
        Box(
            Modifier.glass(p, RoundedCornerShape(12.dp), tint = p.accent)
                .padding(horizontal = 10.dp, vertical = 8.dp)
        ) {
            Text(server.protocol, color = p.accent, fontSize = 13.sp, fontWeight = FontWeight.Bold)
        }
        Spacer(Modifier.size(14.dp))
        Column(Modifier.weight(1f)) {
            Text(server.name, color = p.text, fontSize = 17.sp,
                maxLines = 1, overflow = TextOverflow.Ellipsis)
            Spacer(Modifier.height(3.dp))
            Text(
                "${server.address}:${server.port}  ${server.summary}",
                color = p.muted, fontSize = 13.sp,
                maxLines = 1, overflow = TextOverflow.Ellipsis
            )
            when {
                pinging -> Text("…", color = p.muted, fontSize = 13.sp)
                server.pingMs != null -> Text(
                    "${server.pingMs} ms",
                    color = if (server.pingMs!! < 300) p.accent else Color(0xFFFFB02E),
                    fontSize = 13.sp, fontWeight = FontWeight.SemiBold
                )
                server.pingError -> Text(t("timeout"), color = Color(0xFFFF5A4E), fontSize = 13.sp)
            }
        }
        Icon(Icons.Filled.SignalCellularAlt, null, tint = p.muted,
            modifier = Modifier.size(24.dp).clickable { onPing() })
        Spacer(Modifier.size(18.dp))
        Icon(Icons.Filled.Delete, null, tint = p.muted,
            modifier = Modifier.size(24.dp).clickable { onDelete() })
    }
}
