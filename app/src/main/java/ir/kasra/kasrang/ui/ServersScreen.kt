package ir.kasra.kasrang.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.combinedClickable
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.Delete
import androidx.compose.material.icons.outlined.Dns
import androidx.compose.material.icons.outlined.History
import androidx.compose.material.icons.outlined.Refresh
import androidx.compose.material.icons.rounded.Star
import androidx.compose.material.icons.outlined.StarBorder
import androidx.compose.material.icons.rounded.Add
import androidx.compose.material.icons.rounded.Check
import androidx.compose.material.icons.rounded.SignalCellularAlt
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.snapshots.Snapshot
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import ir.kasra.kasrang.core.AppState
import ir.kasra.kasrang.core.ConnectionController
import ir.kasra.kasrang.core.CoreManager
import ir.kasra.kasrang.core.LogBus
import ir.kasra.kasrang.core.Phase
import ir.kasra.kasrang.data.ServerConfig
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.launch

@Composable
fun ServersScreen(
    state: AppState,
    onImportClick: () -> Unit,
    onMessage: (String) -> Unit,
    onSwitch: (ServerConfig) -> Unit,
    searchTarget: String? = null, consumed: () -> Unit = {},
) {
    val p = LocalPalette.current
    val context = LocalContext.current
    val cleanup = remember { context.getSharedPreferences("cleanup", 0) }
    var autoClean by remember { mutableStateOf(cleanup.getBoolean("enabled", false)) }
    var confirmCleanup by remember { mutableStateOf(false) }
    val failures = remember { mutableMapOf<String, Int>() }
    if (confirmCleanup) ToolDialog("Clean up failed servers", { confirmCleanup = false }) {
        Hint("Permanently remove manual servers after three failed batches in this session. Each batch needs a successful reply. Favorites, grouped and selected servers are kept.")
        ActionButton("Enable cleanup", primary = true) {
            autoClean = true
            cleanup.edit().putBoolean("enabled", true).apply()
            confirmCleanup = false
        }
    }
    val scope = rememberCoroutineScope()
    var query by rememberSaveable { mutableStateOf("") }
    var group by rememberSaveable { mutableStateOf<String?>(null) }
    var refreshing by remember { mutableStateOf(false) }
    var historyGroup by rememberSaveable { mutableStateOf<String?>(null) }
    var testing by remember { mutableStateOf(false) }
    var worker by remember { mutableStateOf<kotlinx.coroutines.Job?>(null) }
    var done by remember { mutableIntStateOf(0) }
    var count by remember { mutableIntStateOf(0) }
    var country by rememberSaveable { mutableStateOf("") }
    var protocol by rememberSaveable { mutableStateOf("") }
    val names = countryNames()
    var tag by rememberSaveable { mutableStateOf("") }
    var starred by rememberSaveable { mutableStateOf(false) }
    LaunchedEffect(searchTarget) {
        if (searchTarget != null) {
            group = null; starred = false; country = ""; protocol = ""; tag = ""
            query = searchTarget
            consumed()
        }
    }
    val favorites = state.settings.favorites
    val session = ConnectionController.session
    val servers = state.servers.toList()
    val subscriptions = state.subscriptions.toList()
    subscriptions.firstOrNull { it.name == historyGroup }?.let { sub ->
        SubscriptionHistory(state, sub, onMessage) { historyGroup = null }
    }
    val groups = remember(servers, subscriptions) {
        buildSet {
            subscriptions.forEach { add(it.name) }
            servers.forEach { if (it.group.isNotEmpty()) add(it.group) }
        }.toList()
    }
    val filter = group?.takeIf { it in groups }
    val sortByPing = state.settings.sortByPing
    // Bumped when a test finishes. Rows keep their place while a batch is running.
    var measured by remember { mutableIntStateOf(0) }
    val codes = remember(servers) { servers.mapNotNull { flagCode(it.name) }.distinct().sorted() }
    val protocols = remember(servers) { servers.map { it.protocol }.distinct().sorted() }
    val tags = remember(servers) {
        val pattern = Regex("""(?:^|\s)#([\p{L}\p{N}_\u200c-]{1,32})(?=\s|$)""")
        servers.associate { server -> server.id to (pattern.findAll(server.notes).map { it.groupValues[1].lowercase() }.toSet() + server.tags.split(" ").filter { it.isNotBlank() }) }
    }
    val tagChoices = remember(tags) { tags.values.flatten().distinct().sorted() }
    val matching = remember(servers, filter, query, favorites, starred, country, protocol, names, tag) {
        val words = query.trim().split(' ').filter { it.isNotBlank() }
        servers.filter {
            (tag.isEmpty() || tag in tags[it.id].orEmpty()) &&
            (!starred || it.id in favorites) &&
            (filter == null || it.group == filter) &&
            (protocol.isEmpty() || it.protocol == protocol) &&
            (country.isEmpty() || flagCode(it.name) == country) &&
            words.all { word ->
                val code = flagCode(it.name).orEmpty()
                val tagText = it.tags.split(" ").filter(String::isNotBlank).joinToString(" ") { t -> "#$t" }
                listOf(it.name, it.address, it.protocol, it.group, it.notes, it.tags, tagText, code, names[code].orEmpty())
                    .any { field -> field.contains(word, true) }
            }
        }
    }

    val visible = remember(matching, sortByPing, measured) {
        if (!sortByPing) matching else Snapshot.withoutReadObservation { matching.sortedBy(::pingRank) }
    }

    suspend fun ping(server: ServerConfig) {
        if (server.pinging || state.settings.ultraLowUsage) return
        server.pinging = true
        try {
            server.pingMs = CoreManager.ping(context, server, state.settings).also { check(it >= 0) { "Timeout" } }
            server.pingError = false
            failures.remove(server.id)
            state.features.recordPing(server.id, server.pingMs)
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            server.pingMs = null
            server.pingError = true
            state.features.recordPing(server.id, null)
            LogBus.add("Ping ${server.name}: ${e.message}", ir.kasra.kasrang.core.LogLevel.WARNING)
        } finally {
            server.pinging = false
        }
    }

    fun testAll(pick: Boolean = false, quick: Boolean = false, stream: Boolean = false) {
        val destination = country
        val targets = visible.filterNot { it.pinging }
        if (testing || targets.isEmpty() || state.settings.ultraLowUsage) return
        testing = true
        done = 0
        count = targets.size
        worker = scope.launch {
            try {
                // A fixed number of workers, even for thousands of configurations.
                val queue = targets.iterator()
                var winner: ServerConfig? = null
                coroutineScope {
                    val workers = mutableListOf<kotlinx.coroutines.Job>()
                    repeat(minOf(8, targets.size)) {
                        workers += launch {
                            while (queue.hasNext() && winner == null && !state.settings.ultraLowUsage) {
                                val candidate = queue.next()
                                ping(candidate)
                                done++
                                if (quick && candidate.pingMs != null && candidate in state.servers && winner == null) {
                                    winner = candidate
                                    val self = coroutineContext[kotlinx.coroutines.Job]
                                    workers.filter { it !== self }.forEach { it.cancel() }
                                }
                            }
                        }
                    }
                }
                if (state.settings.ultraLowUsage) return@launch
                if (autoClean && !quick && !pick && done == targets.size && targets.any { it.pingMs != null }) {
                    val expired = targets.filter {
                        if (it.group.isNotBlank() || it.id == state.selected()?.id ||
                            it.id == ConnectionController.session.server?.id || it.id in state.settings.chain ||
                            it.id in state.settings.favorites ||
                            !it.pingError || state.servers.none { current -> current === it }) {
                            failures.remove(it.id)
                            false
                        } else {
                            val count = (failures[it.id] ?: 0) + 1
                            failures[it.id] = count
                            count >= 3
                        }
                    }
                    if (expired.isNotEmpty()) {
                        state.servers.removeAll(expired.toSet())
                        expired.forEach { failures.remove(it.id) }
                        state.persist()
                        onMessage("Removed ${expired.size} failed servers")
                    }
                }
                if (quick) {
                    val first = winner
                    when {
                        first == null || first !in state.servers -> onMessage("None of these servers responded")
                        ConnectionController.session.active -> onMessage("Wait for the connection to finish")
                        else -> onSwitch(first)
                    }
                } else if (pick) {
                    val best = targets.filter { it in state.servers && (it.pingMs ?: -1) >= 0 }
                        .minByOrNull { it.pingMs!! }
                    val now = ConnectionController.session
                    when {
                        best == null -> onMessage("None of these servers responded")
                        now.busy -> onMessage("Wait for the connection to finish")
                        stream && (now.active || country != destination || destination.isBlank()) -> return@launch
                        stream -> onSwitch(best)
                        state.settings.chain.isNotEmpty() && state.settings.chain.last() != best.id -> {
                            onMessage("Turn off Chain Tunnel before switching servers.")
                            return@launch
                        }
                        now.phase == Phase.Paused -> ConnectionController.selectPaused(context, best)
                        now.wanted && now.server?.id != best.id -> onSwitch(best)
                        else -> state.select(best)
                    }
                    if (best != null && !now.busy && (state.settings.chain.isEmpty() || state.settings.chain.last() == best.id)) {
                        onMessage("Fastest • ${best.name} • ${best.pingMs} ms")
                    }
                }
            } finally { testing = false; measured++ }
        }
    }

    val selectedId = state.settings.selectedServerId ?: servers.firstOrNull()?.id
    var chainOpen by remember { mutableStateOf(false) }
    if (chainOpen) ChainDialog(state,onSwitch) { chainOpen=false }
    LazyColumn(
        Modifier.fillMaxSize(),
        contentPadding = PaddingValues(top = 18.dp, bottom = 16.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        item {
            ScreenTitle(t("servers"), if (session.active) session.phase.title else null) {
                ToolbarButton(Icons.Rounded.Add, "Import servers", onClick = onImportClick)
            }
        }
        item { ActionButton("Chain Tunnel", Modifier.fillMaxWidth()) { chainOpen=true } }
        if (servers.isNotEmpty() || groups.isNotEmpty()) {
            item { SearchField(query, { query = it }, t("search_servers")) }
            item {
                LazyRow(
                    contentPadding = PaddingValues(horizontal = 16.dp),
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    item { Chip(t("all"), filter == null && !starred && country.isEmpty() && tag.isEmpty() && protocol.isEmpty()) { group = null; starred = false; tag = ""; country = ""; protocol = ""; query = "" } }
                    item { Chip("★ Favorites", starred) { starred = !starred } }
                    if (codes.isNotEmpty() || country.isNotBlank()) item {
                        ServerFilter("All countries", codes, country, { names[it] ?: it }) { country = it }
                    }
                    if (tagChoices.isNotEmpty() || tag.isNotBlank()) item {
                        ServerFilter("All tags", tagChoices, tag, { "#$it" }) { tag = it }
                    }
                    if (country.isNotBlank() && !session.active && !state.settings.ultraLowUsage && visible.isNotEmpty()) item {
                        Chip("Stream in country", false) { testAll(pick = true, stream = true) }
                    }
                    if (protocols.size > 1 || protocol.isNotBlank()) item {
                        ServerFilter("All protocols", protocols, protocol, { it }) { protocol = it }
                    }
                    if (!state.settings.ultraLowUsage && !session.active && visible.isNotEmpty()) item {
                        Chip("Connect to first reply", false) { testAll(quick = true) }
                    }
                    item { Chip("Sort by ping", sortByPing) { state.settings.updateSortByPing(!sortByPing) } }
                    if (!state.settings.ultraLowUsage) item { Chip("Find fastest", false) { if (visible.isNotEmpty()) testAll(true) } }
                    item {
                        Chip("Clean up failed servers", autoClean) {
                            if (!autoClean) confirmCleanup = true else {
                                failures.clear()
                                autoClean = false
                                cleanup.edit().putBoolean("enabled", false).apply()
                            }
                        }
                    }
                    items(groups) { name -> Chip(name, name == filter, translate = false) { group = name } }
                }
            }
            items(subscriptions.filter { it.usage != null && (filter == null || it.name == filter) },
                key = { "usage:${it.name}" }) { sub ->
                sub.usage?.let { SubscriptionCard(sub.name, it, sub.fetchedAt) { group = sub.name; starred = false } }
            }
            item {
                Row(Modifier.fillMaxWidth().padding(horizontal = 16.dp),
                    verticalAlignment = Alignment.CenterVertically) {
                    Text(
                        "${visible.size} " + if (visible.size == 1) "server" else "servers",
                        color = p.muted, style = KasraTypography.labelLarge, modifier = Modifier.weight(1f),
                    )
                    subscriptions.firstOrNull { it.name == filter }?.let { sub ->
                        ToolbarButton(Icons.Outlined.History, "Subscription history") { historyGroup = sub.name }

                        if (refreshing) CircularProgressIndicator(Modifier.size(24.dp)) else {
                            ToolbarButton(Icons.Outlined.Refresh, "Refresh subscription") {
                                refreshing = true
                                scope.launch {
                                    try {
                                        val (count, err) = state.refreshSubscription(sub)
                                        onMessage(err ?: "Updated $count servers")
                                    } finally { refreshing = false }
                                }
                            }
                            ToolbarButton(Icons.Outlined.Delete, "Delete subscription", p.danger) {
                                val usedInChain = session.active && state.settings.chain.any { id -> servers.any { it.id == id && it.group == sub.name } }
                                if ((session.active && session.server?.group == sub.name) || usedInChain) {
                                    onMessage("Disconnect before removing the active subscription")
                                } else scope.launch {
                                    runCatching { state.deleteSubscription(sub) }
                                        .onSuccess { onMessage("Subscription deleted") }
                                        .onFailure { onMessage("Could not save subscription changes") }
                                }
                                group = null
                            }
                        }
                    }
                    ActionButton(
                        if (testing) "Stop" else t("test_all"), icon = Icons.Rounded.SignalCellularAlt,
                        enabled = testing || (!state.settings.ultraLowUsage && visible.isNotEmpty()),
                        onClick = { if (testing) worker?.cancel() else testAll() },
                    )
                }
            }
        }
        if (testing) item {
            Row(Modifier.fillMaxWidth().padding(horizontal = 16.dp), verticalAlignment = Alignment.CenterVertically) {
                androidx.compose.material3.LinearProgressIndicator(progress = { done.toFloat() / count.coerceAtLeast(1) },
                    modifier = Modifier.weight(1f), color = p.accent, trackColor = p.hairline)
                Text("$done / $count", Modifier.padding(start = 12.dp), color = p.muted, translate = false)
            }
        }
        if (visible.isEmpty()) item {
            Column(
                Modifier.fillMaxWidth().padding(horizontal = 24.dp, vertical = 60.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
            ) {
                Icon(Icons.Outlined.Dns, null, tint = p.accent, modifier = Modifier.size(56.dp))
                Spacer(Modifier.height(18.dp))
                Text(if (servers.isEmpty()) "No servers yet" else "No matching servers",
                    color = p.text, style = KasraTypography.titleLarge)
                Spacer(Modifier.height(16.dp))
                if (servers.isEmpty()) ActionButton("Import server", icon = Icons.Rounded.Add,
                    primary = true, onClick = onImportClick)
                else ActionButton("Clear filters") { query = ""; group = null; starred = false; country = ""; protocol = ""; tag = "" }
            }
        }
        items(visible, key = { it.id }) { server ->
            val selected = selectedId == server.id
            val active = session.server?.id == server.id
            ServerRow(
                state, onMessage, server, selected, if (active) session.phase.title else null,
                enabled = !session.busy,
                favorite = server.id in favorites,
                toggleFavorite = {
                    state.settings.updateFavorites(if (server.id in favorites) favorites - server.id else favorites + server.id)
                },
                onSelect = {
                    when {
                        session.wanted && !active -> onSwitch(server)
                        state.settings.chain.isNotEmpty() && state.settings.chain.last() != server.id ->
                            onMessage("Turn off Chain Tunnel before switching servers.")
                        session.phase == Phase.Paused && !active ->
                            ConnectionController.selectPaused(context, server)
                        else -> state.select(server)
                    }
                },
                onPing = { if (!testing) scope.launch { ping(server); if (!testing) measured++ } },
                onDelete = {
                    if (active || (session.active && server.id in state.settings.chain)) onMessage("Disconnect before removing the active server")
                    else scope.launch {
                        runCatching { state.deleteServer(server) }
                            .onFailure { onMessage("Could not save server changes") }
                    }
                },
            )
        }
    }
}

@Composable
private fun ServerFilter(title: String, keys: List<String>, value: String, label: (String) -> String, pick: (String) -> Unit) {
    var menu by remember { mutableStateOf(false) }
    Box {
        Chip(if (value.isEmpty()) title else label(value), value.isNotEmpty()) { menu = true }
        androidx.compose.material3.DropdownMenu(expanded = menu, onDismissRequest = { menu = false }) {
            (listOf("") + keys.sortedBy(label)).forEach { key ->
                androidx.compose.material3.DropdownMenuItem(
                    text = { Text(if (key.isEmpty()) title else label(key)) },
                    onClick = { pick(key); menu = false })
            }
        }
    }
}

/** Measured servers first, then untested ones, then those that did not answer. */
private fun pingRank(server: ServerConfig): Long =
    server.pingMs ?: if (server.pingError) Long.MAX_VALUE else Long.MAX_VALUE - 1

@Composable
@OptIn(androidx.compose.foundation.ExperimentalFoundationApi::class)
private fun ServerRow(
    state: AppState,
    onMessage: (String) -> Unit,
    server: ServerConfig,
    selected: Boolean,
    status: String?,
    enabled: Boolean,
    favorite: Boolean,
    toggleFavorite: () -> Unit,
    onSelect: () -> Unit,
    onPing: () -> Unit,
    onDelete: () -> Unit,
) {
    val p = LocalPalette.current
    var menu by remember(server.id) { mutableStateOf(false) }
    Row(
        Modifier.padding(horizontal = 16.dp).fillMaxWidth()
            .panel(p, Corners.card, if (selected) p.accent else null)
            .semantics { this.selected = selected }
            .combinedClickable(enabled = enabled, role = Role.RadioButton, onLongClick = { menu = true }, onClick = onSelect)
            .padding(start = 14.dp, end = 4.dp, top = 9.dp, bottom = 9.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(Modifier.size(34.dp), contentAlignment = Alignment.Center) {
            Flag(flagCode(server.name), Modifier.size(28.dp)) {
                Icon(
                    if (selected) Icons.Rounded.Check else Icons.Outlined.Dns, null,
                    tint = if (selected) p.onAccent else p.muted,
                    modifier = Modifier.size(34.dp)
                        .background(if (selected) p.accent else p.fieldFill, CircleShape)
                        .padding(8.dp),
                )
            }
        }
        Spacer(Modifier.width(12.dp))
        Column(Modifier.weight(1f)) {
            Text(displayName(server.name), color = p.text, style = KasraTypography.titleMedium,
                maxLines = 1, overflow = TextOverflow.Ellipsis, translate = false)
            Text("${server.protocol} · ${server.address}:${server.port}", color = p.muted,
                style = KasraTypography.bodySmall, maxLines = 1, overflow = TextOverflow.Ellipsis, translate = false)
            val tagLine = server.tags.split(" ").filter(String::isNotBlank).joinToString(" ") { "#$it" }
            if (tagLine.isNotEmpty()) Text(tagLine, color=p.accent,
                style=KasraTypography.bodySmall, maxLines=1,translate=false)
            if (server.notes.isNotBlank()) Text(server.notes, color = p.muted, style = KasraTypography.bodySmall,
                maxLines = 1, overflow = TextOverflow.Ellipsis, translate = false)
            val ms = server.pingMs
            val ping = if (ms != null) "$ms ms" else if (server.pingError) "Timeout" else null
            if (status != null || ping != null) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    if (ms != null) {
                        val bars = when { ms < 100 -> 4; ms < 200 -> 3; ms < 500 -> 2; else -> 1 }
                        androidx.compose.foundation.Canvas(Modifier.size(16.dp, 12.dp)) {
                            repeat(4) { i ->
                                val height = size.height * (i + 1) / 4
                                drawRect(if (i < bars) p.accent else p.faint.copy(alpha = .3f),
                                    androidx.compose.ui.geometry.Offset(i * size.width / 4, size.height - height),
                                    androidx.compose.ui.geometry.Size(size.width / 6, height))
                            }
                        }
                        Spacer(Modifier.width(6.dp))
                    }
                    Text(listOfNotNull(status, ping).joinToString(" · "),
                    color = when {
                        server.pingError -> p.danger
                        ms == null -> p.accent
                        ms < 200 -> p.success
                        ms < 500 -> p.warning
                        else -> p.danger
                    }, style = KasraTypography.labelMedium)
                }
            }
        }
        ToolbarButton(if (favorite) Icons.Rounded.Star else Icons.Outlined.StarBorder,
            if (favorite) "Unfavorite ${server.name}" else "Favorite ${server.name}",
            if (favorite) p.accent else p.muted, toggleFavorite)
        if (server.pinging) {
            CircularProgressIndicator(Modifier.size(48.dp).padding(14.dp), strokeWidth = 2.dp)
        } else if (!state.settings.ultraLowUsage) ToolbarButton(Icons.Rounded.SignalCellularAlt, "Test ${server.name}", p.muted, onPing)
        ServerMenu(state, server, onDelete, onMessage, menu) { menu = it }
    }
}
