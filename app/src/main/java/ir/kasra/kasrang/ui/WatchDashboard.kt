package ir.kasra.kasrang.ui

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.TextButton
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import ir.kasra.kasrang.core.*
import ir.kasra.kasrang.data.ConnMode
import ir.kasra.kasrang.data.ServerConfig
import ir.kasra.kasrang.service.Peer
import kotlinx.coroutines.*

@Composable
internal fun PeerControls(state: AppState, message: (String) -> Unit) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var sync by remember { mutableStateOf(false) }
    val watch = Peer.watch(context)
    val peer = if (watch) "Phone" else "Watch"
    if (state.settings.appLock) { Hint("Device link is off while app lock is enabled."); return }
    if (Peer.node.isBlank()) {
        Hint("Link a nearby paired watch and phone to share status and allow remote connection controls.")
        ActionButton(if (watch) "Link phone" else "Link watch") { Peer.pair(context, message) }
        return
    }
    var now by remember { mutableLongStateOf(android.os.SystemClock.elapsedRealtime()) }
    LaunchedEffect(Peer.node) {
        while (isActive) {
            Peer.send(context,"query")
            now = android.os.SystemClock.elapsedRealtime()
            delay(20_000L)
        }
    }
    val valid = Peer.phase != null && now - Peer.last < 60_000L
    val phase = Peer.phase.takeIf { valid }
    Hint(Language.tr(peer) + " · " + Language.tr(phase?.title ?: "Not checked"))
    ActionButton(when(phase) {
        null -> "Refresh"
        Phase.Idle, Phase.Failed -> if (watch) "Connect phone" else "Connect watch"
        else -> if (watch) "Disconnect phone" else "Disconnect watch"
    }) {
        Peer.toggle(context) { if (!it) message("Device unavailable") }
    }
    ActionButton(if (Peer.pending == null) "Send encrypted backup" else "Review incoming backup") { sync = true }
    TextButton(onClick = { Peer.forget(context) }) { Text("Unlink") }
    if (sync) ToolDialog("Device sync", { sync = false }) {
        var password by remember { mutableStateOf("") }
        val incoming = Peer.pending
        var busy by remember { mutableStateOf(false) }
        Hint(if (incoming == null) "Enter the same password on both devices. The password is not sent." else
            "Restoring replaces servers, subscriptions, profiles, budgets and network settings.")
        InputField(password, { password=it }, "Backup password",secret=true)
        ActionButton(if (incoming == null) "Send encrypted backup" else "Restore", enabled = !busy && password.length >= 8) {
            busy = true
            scope.launch {
                try {
                    if (incoming != null) {
                        state.importPortableBackup(password, incoming)
                        if (watch) state.settings.updateMode(ConnMode.TUN)
                        Peer.pending = null
                        message("Restored")
                    } else {
                        val data = withContext(Dispatchers.Default) { state.exportPortableBackup(password) }
                        require(data.toByteArray().size <= 90_000)
                        Peer.send(context,"sync",data) { message(if (it) "Sent" else "Device unavailable") }
                    }
                    sync = false
                } catch (cancelled: CancellationException) {throw cancelled}
                catch (_: Exception) { message("Sync failed. Check the password, size and connection.") }
                finally { busy = false }
            }
        }
        if (incoming != null) ActionButton("Discard") { Peer.pending = null; sync = false }
    }
}

@Composable
internal fun WatchDashboard(state: AppState, toggle: () -> Unit, connect: (ServerConfig) -> Unit,
                            message: (String) -> Unit, add: () -> Unit) {
    val session = ConnectionController.session
    val p = LocalPalette.current
    LazyColumn(Modifier.fillMaxSize(), horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(6.dp),
        contentPadding = PaddingValues(horizontal=24.dp,vertical=36.dp)) {
        item {
            BrandMark(22.dp)
            Text(session.phase.title,color = p.text)
            Text(state.selected()?.name ?: "No server", color=p.muted,maxLines=1,translate=false)
            ActionButton(if (session.phase == Phase.Paused) "Resume" else if (session.active) "Disconnect" else "Connect",enabled = !session.busy && state.selected()!=null,primary=true) {
                if (!session.active) state.settings.updateMode(ConnMode.TUN)
                toggle()
            }
        }
        item { Column(horizontalAlignment = Alignment.CenterHorizontally) { PeerControls(state,message) } }
        item { ActionButton("Import", onClick=add) }
        items(state.servers,key={it.id}) { server ->
            TextButton(onClick={
                if (session.active) connect(server)
                else if (state.settings.chain.isNotEmpty() && state.settings.chain.last() != server.id) {
                    message("Turn off Chain Tunnel before switching servers.")
                } else state.select(server)
            }, enabled=!session.busy) {
                Text(server.name, color=if (server.id==state.selected()?.id) p.accent else p.text, translate=false)
            }
        }
    }
}
