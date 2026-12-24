package ir.kasra.kasrang.service

import android.content.Context
import android.content.pm.PackageManager
import androidx.compose.runtime.*
import com.google.android.gms.wearable.MessageEvent
import com.google.android.gms.wearable.Wearable
import com.google.android.gms.wearable.WearableListenerService
import ir.kasra.kasrang.KasraApp
import ir.kasra.kasrang.core.ConnectionController
import ir.kasra.kasrang.core.Phase
import kotlinx.coroutines.*

/** Transport is restricted by Play services to the same package and signer.
 * Require an explicit nearby peer on each device. Never broadcast credentials.
 */
object Peer {
    fun watch(c: Context) = c.packageManager.hasSystemFeature(PackageManager.FEATURE_WATCH)
    private fun prefs(c: Context) = c.getSharedPreferences("peer", Context.MODE_PRIVATE)
    var node by mutableStateOf("")
        private set
    var phase by mutableStateOf<Phase?>(null)
        private set
    var last by mutableLongStateOf(0L)
        private set
    var pending by mutableStateOf<String?>(null)
    private val main = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)

    fun refreshTile(app: KasraApp) {
        if (watch(app)) runCatching {
            androidx.wear.tiles.TileService.getUpdater(app).requestUpdate(WatchTile::class.java)
        }
    }
    fun start(app: KasraApp) {
        node = prefs(app).getString("id", "").orEmpty()
        main.launch {
            snapshotFlow { ConnectionController.session.phase to node }.collect {
                refreshTile(app)
                if (node.isNotEmpty() && !app.privacy && !app.state.settings.appLock) send(app,"status",it.first.name)
            }
        }
    }
    fun pair(c: Context, done: (String) -> Unit) {
        runCatching {
            Wearable.getNodeClient(c).connectedNodes.addOnSuccessListener { nodes ->
                val peer = nodes.filter { it.isNearby }.singleOrNull()
                if (peer == null) done("Connect exactly one nearby paired device.")
                else {
                    node = peer.id
                    prefs(c).edit().putString("id", node).apply()
                    send(c,"query")
                    done("Enable the link on both devices.")
                }
            }.addOnFailureListener { done("Device unavailable") }
        }.onFailure { done("Device unavailable") }
    }
    fun forget(c: Context) {
        node = ""; phase = null; pending = null; last = 0L
        prefs(c).edit().clear().apply()
        KasraWidgetProvider.updateAll(c)
    }
    fun send(c: Context, action: String, value: String = "", done: (Boolean) -> Unit = {}) {
        val target = node
        val data = value.toByteArray()
        val app = c.applicationContext as KasraApp
        if (app.privacy || app.state.settings.appLock || target.isEmpty() || data.size > 90_000) { done(false); return }
        runCatching {
            Wearable.getNodeClient(c).connectedNodes.addOnSuccessListener { nodes ->
                if (node != target || nodes.none { it.id == target && it.isNearby }) done(false)
                else Wearable.getMessageClient(c).sendMessage(target,"/kb3/$action",data)
                    .addOnCompleteListener { done(it.isSuccessful) }
            }.addOnFailureListener { done(false) }
        }.onFailure { done(false) }
    }
    fun receive(app: KasraApp, source: String, action: String, body: ByteArray) {
        if (source.isEmpty() || source != node) return
        Wearable.getNodeClient(app).connectedNodes.addOnSuccessListener { nodes ->
            if (nodes.any { it.id == source && it.isNearby }) handle(app,source,action,body)
        }
    }
    private fun handle(app: KasraApp,source:String,action:String,body:ByteArray) {
        main.launch {
            if (source.isBlank() || source != node || body.size > 90_000 || app.privacy || app.state.settings.appLock) return@launch
            val session = ConnectionController.session
            when(action) {
                "query" -> send(app,"status",session.phase.name)
                "status" -> {
                    phase = Phase.entries.firstOrNull { it.name == body.decodeToString() }
                    last = android.os.SystemClock.elapsedRealtime()
                    refreshTile(app)
                    KasraWidgetProvider.updateAll(app)
                }
                "sync" -> pending = body.decodeToString()
                "start", "stop" -> {
                    val t = body.decodeToString().toLongOrNull() ?: return@launch
                    if (t !in (System.currentTimeMillis()-30_000)..(System.currentTimeMillis()+30_000) || session.busy) return@launch
                    runCatching {
                        if (action == "stop" && session.active) ConnectionController.control(app, ConnectionController.DISCONNECT)
                        if (action == "start" && !session.active) ConnectionController.connectLast(app)
                    }
                    send(app,"status",ConnectionController.session.phase.name)
                }
            }
        }
    }
    fun toggle(c: Context, done: (Boolean) -> Unit = {}) {
        if (phase == null || android.os.SystemClock.elapsedRealtime()-last>60000L) { send(c,"query","",done); return }
        val on = phase in listOf(Phase.Connected,Phase.Paused,Phase.Blocked,Phase.Reconnecting)
        send(c, if (on) "stop" else "start", System.currentTimeMillis().toString(),done)
    }
}

class CompanionService : WearableListenerService() {
    override fun onMessageReceived(event: MessageEvent) {
        if (event.path.startsWith("/kb3/"))
            Peer.receive(application as KasraApp,event.sourceNodeId,event.path.removePrefix("/kb3/"),event.data)
    }
}
