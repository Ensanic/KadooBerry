package ir.kasra.kasrang.service

import android.content.Context
import android.content.pm.PackageManager
import android.net.Uri
import android.os.SystemClock
import androidx.compose.runtime.*
import com.google.android.gms.wearable.CapabilityClient
import com.google.android.gms.wearable.CapabilityInfo
import com.google.android.gms.wearable.DataClient
import com.google.android.gms.wearable.DataEvent
import com.google.android.gms.wearable.DataEventBuffer
import com.google.android.gms.wearable.DataItem
import com.google.android.gms.wearable.DataMapItem
import com.google.android.gms.wearable.MessageClient
import com.google.android.gms.wearable.MessageEvent
import com.google.android.gms.wearable.Node
import com.google.android.gms.wearable.PutDataMapRequest
import com.google.android.gms.wearable.Wearable
import com.google.android.gms.wearable.WearableListenerService
import ir.kasra.kasrang.KasraApp
import ir.kasra.kasrang.core.ConnectionController
import ir.kasra.kasrang.core.Phase
import kotlinx.coroutines.*

/**
 * Wear OS Data Layer bridge between phone and watch.
 * Play services restricts DataClient, MessageClient, and CapabilityClient to
 * apps sharing the exact same applicationId and signing certificate on paired devices.
 */
object Peer {
    const val CAPABILITY_PHONE = "kadooberry_phone"
    const val CAPABILITY_WATCH = "kadooberry_watch"
    const val PATH_STATE = "/kb3/state"
    private const val PATH_PREFIX = "/kb3/"
    private const val KEY_PHASE = "phase"
    private const val KEY_SERVER = "server"
    private const val KEY_LOCKED = "locked"
    private const val KEY_TS = "ts"

    fun watch(c: Context) = c.packageManager.hasSystemFeature(PackageManager.FEATURE_WATCH)

    var node by mutableStateOf("")
        private set
    var nodeName by mutableStateOf("")
        private set
    var phase by mutableStateOf<Phase?>(null)
        private set
    var serverName by mutableStateOf("")
        private set
    var locked by mutableStateOf(false)
        private set
    var checking by mutableStateOf(false)
        private set
    var last by mutableLongStateOf(0L)
        private set

    private val main = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)

    fun refreshTile(app: KasraApp) {
        if (watch(app)) runCatching {
            androidx.wear.tiles.TileService.getUpdater(app).requestUpdate(WatchTile::class.java)
        }
    }

    fun start(app: KasraApp) {
        if (watch(app)) {
            syncFromPhone(app)
        } else {
            discover(app)
            main.launch {
                snapshotFlow {
                    val session = ConnectionController.session
                    val name = session.server?.name ?: app.state.selected()?.name.orEmpty()
                    Triple(session.phase, name, app.privacy || app.state.settings.appLock)
                }.collect {
                    publishState(app)
                }
            }
        }
    }

    private fun pickNode(nodes: Collection<Node>): Node? =
        nodes.firstOrNull { it.isNearby } ?: nodes.firstOrNull()

    fun discover(c: Context, done: (Node?) -> Unit = {}) {
        val capability = if (watch(c)) CAPABILITY_PHONE else CAPABILITY_WATCH
        runCatching {
            Wearable.getCapabilityClient(c)
                .getCapability(capability, CapabilityClient.FILTER_REACHABLE)
                .addOnSuccessListener { info ->
                    val found = pickNode(info.nodes)
                    if (found != null) {
                        updateNode(c, found)
                        done(found)
                    } else {
                        fallbackConnectedNodes(c, done)
                    }
                }
                .addOnFailureListener { fallbackConnectedNodes(c, done) }
        }.onFailure { done(null) }
    }

    private fun fallbackConnectedNodes(c: Context, done: (Node?) -> Unit) {
        runCatching {
            Wearable.getNodeClient(c).connectedNodes
                .addOnSuccessListener { nodes ->
                    val found = pickNode(nodes)
                    updateNode(c, found)
                    done(found)
                }
                .addOnFailureListener { done(null) }
        }.onFailure { done(null) }
    }

    private fun updateNode(c: Context, peer: Node?) {
        node = peer?.id.orEmpty()
        nodeName = peer?.displayName.orEmpty()
        (c.applicationContext as? KasraApp)?.let(::refreshTile)
    }

    /** Phone publishes its current VPN status into the persisted Wear Data Layer + live ping. */
    fun publishState(app: KasraApp, targetNode: String? = null) {
        if (watch(app)) return
        val restricted = app.privacy || app.state.settings.appLock
        val session = ConnectionController.session
        val phaseName = if (restricted) "" else session.phase.name
        val server = if (restricted) "" else (session.server?.name ?: app.state.selected()?.name.orEmpty())
        runCatching {
            val req = PutDataMapRequest.create(PATH_STATE).apply {
                dataMap.putString(KEY_PHASE, phaseName)
                dataMap.putString(KEY_SERVER, server)
                dataMap.putBoolean(KEY_LOCKED, restricted)
                dataMap.putLong(KEY_TS, System.currentTimeMillis())
            }.asPutDataRequest().setUrgent()
            Wearable.getDataClient(app).putDataItem(req)
        }
        val dest = targetNode?.takeIf { it.isNotEmpty() } ?: node.takeIf { it.isNotEmpty() } ?: return
        val payload = if (restricted) "LOCKED" else "$phaseName\n$server"
        runCatching {
            Wearable.getMessageClient(app).sendMessage(dest, "${PATH_PREFIX}status", payload.toByteArray())
        }
    }

    /** Watch pulls the latest persisted DataItem and also asks the phone for a fresh live status. */
    fun syncFromPhone(c: Context, done: (Boolean) -> Unit = {}) {
        checking = true
        readStateDataItem(c)
        discover(c) { peer ->
            if (peer == null) {
                checking = false
                done(false)
            } else {
                runCatching {
                    Wearable.getMessageClient(c)
                        .sendMessage(peer.id, "${PATH_PREFIX}query", ByteArray(0))
                        .addOnCompleteListener {
                            checking = false
                            done(it.isSuccessful)
                        }
                }.onFailure {
                    checking = false
                    done(false)
                }
            }
        }
    }

    fun readStateDataItem(c: Context) {
        runCatching {
            val uri = Uri.parse("wear://*$PATH_STATE")
            Wearable.getDataClient(c).getDataItems(uri)
                .addOnSuccessListener { buffer ->
                    try {
                        var latest: DataItem? = null
                        var latestTs = -1L
                        for (item in buffer) {
                            val ts = runCatching { DataMapItem.fromDataItem(item).dataMap.getLong(KEY_TS, 0L) }
                                .getOrDefault(0L)
                            if (ts >= latestTs) {
                                latestTs = ts
                                latest = item
                            }
                        }
                        if (latest != null) applyDataItem(c, latest)
                    } finally {
                        buffer.release()
                    }
                }
        }
    }

    internal fun applyDataItem(c: Context, item: DataItem) {
        if (item.uri.path != PATH_STATE) return
        val map = runCatching { DataMapItem.fromDataItem(item).dataMap }.getOrNull() ?: return
        val isLocked = map.getBoolean(KEY_LOCKED, false)
        val rawPhase = map.getString(KEY_PHASE).orEmpty()
        val rawServer = map.getString(KEY_SERVER).orEmpty()
        main.launch {
            locked = isLocked
            phase = if (isLocked) null else Phase.entries.firstOrNull { it.name == rawPhase }
            serverName = if (isLocked) "" else rawServer
            last = SystemClock.elapsedRealtime()
            (c.applicationContext as? KasraApp)?.let(::refreshTile)
        }
    }

    internal fun applyCapability(c: Context, info: CapabilityInfo) {
        val expected = if (watch(c)) CAPABILITY_PHONE else CAPABILITY_WATCH
        if (info.name != expected) return
        val found = pickNode(info.nodes)
        main.launch {
            updateNode(c, found)
            if (watch(c) && found != null) syncFromPhone(c)
        }
    }

    fun receive(app: KasraApp, source: String, action: String, body: ByteArray) {
        if (source.isBlank() || body.size > 90_000) return
        main.launch {
            if (node.isEmpty()) node = source
            if (watch(app)) {
                if (action == "status") {
                    val text = body.decodeToString()
                    if (text == "LOCKED") {
                        locked = true
                        phase = null
                        serverName = ""
                    } else {
                        locked = false
                        val lines = text.split('\n', limit = 2)
                        phase = Phase.entries.firstOrNull { it.name == lines[0] }
                        serverName = lines.getOrElse(1) { "" }
                    }
                    last = SystemClock.elapsedRealtime()
                    refreshTile(app)
                }
                return@launch
            }
            // Phone-side handler for watch queries and remote connect/disconnect.
            when (action) {
                "query" -> publishState(app, source)
                "start", "stop" -> {
                    if (app.privacy || app.state.settings.appLock) {
                        publishState(app, source)
                        return@launch
                    }
                    val session = ConnectionController.session
                    val t = body.decodeToString().toLongOrNull() ?: return@launch
                    val now = System.currentTimeMillis()
                    if (t !in (now - 30_000L)..(now + 30_000L) || session.busy) {
                        publishState(app, source)
                        return@launch
                    }
                    runCatching {
                        if (action == "stop" && session.active) {
                            ConnectionController.control(app, ConnectionController.DISCONNECT)
                        } else if (action == "start" && !session.active) {
                            ConnectionController.connectLast(app)
                        }
                    }
                    publishState(app, source)
                }
            }
        }
    }

    fun toggle(c: Context, done: (Boolean) -> Unit = {}) {
        if (!watch(c)) {
            discover(c) { done(it != null) }
            return
        }
        val current = phase
        if (current == null || locked) {
            syncFromPhone(c, done)
            return
        }
        val on = current in listOf(Phase.Connected, Phase.Paused, Phase.Blocked, Phase.Reconnecting)
        val action = if (on) "stop" else "start"
        val payload = System.currentTimeMillis().toString().toByteArray()
        val sendTo: (String) -> Unit = { target ->
            runCatching {
                Wearable.getMessageClient(c)
                    .sendMessage(target, "$PATH_PREFIX$action", payload)
                    .addOnCompleteListener { done(it.isSuccessful) }
            }.onFailure { done(false) }
        }
        val target = node
        if (target.isNotEmpty()) {
            sendTo(target)
        } else {
            discover(c) { peer ->
                if (peer == null) done(false) else sendTo(peer.id)
            }
        }
    }

    /** Registers live foreground listeners on the watch so status updates arrive instantly. */
    fun registerWatchListeners(c: Context): () -> Unit {
        val app = c.applicationContext as? KasraApp
        val dataListener = DataClient.OnDataChangedListener { events ->
            for (event in events) {
                if (event.type == DataEvent.TYPE_CHANGED) applyDataItem(c, event.dataItem)
            }
        }
        val messageListener = MessageClient.OnMessageReceivedListener { event ->
            if (event.path.startsWith(PATH_PREFIX) && app != null) {
                receive(app, event.sourceNodeId, event.path.removePrefix(PATH_PREFIX), event.data)
            }
        }
        val capabilityListener = CapabilityClient.OnCapabilityChangedListener { info ->
            applyCapability(c, info)
        }
        runCatching {
            Wearable.getDataClient(c).addListener(dataListener)
            Wearable.getMessageClient(c).addListener(messageListener)
            Wearable.getCapabilityClient(c).addListener(capabilityListener, CAPABILITY_PHONE)
        }
        return {
            runCatching {
                Wearable.getDataClient(c).removeListener(dataListener)
                Wearable.getMessageClient(c).removeListener(messageListener)
                Wearable.getCapabilityClient(c).removeListener(capabilityListener)
            }
        }
    }
}

class CompanionService : WearableListenerService() {
    override fun onMessageReceived(event: MessageEvent) {
        if (event.path.startsWith("/kb3/")) {
            Peer.receive(
                application as KasraApp,
                event.sourceNodeId,
                event.path.removePrefix("/kb3/"),
                event.data,
            )
        }
    }

    override fun onDataChanged(events: DataEventBuffer) {
        try {
            for (event in events) {
                if (event.type == DataEvent.TYPE_CHANGED) {
                    Peer.applyDataItem(applicationContext, event.dataItem)
                }
            }
        } finally {
            events.release()
        }
    }

    override fun onCapabilityChanged(capabilityInfo: CapabilityInfo) {
        Peer.applyCapability(applicationContext, capabilityInfo)
    }
}
