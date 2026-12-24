package ir.kasra.kasrang.service

import android.app.Service
import android.content.ComponentName
import android.content.Intent
import android.net.ConnectivityManager
import android.net.Network
import android.os.PowerManager
import android.os.SystemClock
import android.service.quicksettings.TileService
import ir.kasra.kasrang.KasraApp
import ir.kasra.kasrang.core.ConnectionController
import ir.kasra.kasrang.core.ConnectionController.session
import ir.kasra.kasrang.core.CoreManager
import ir.kasra.kasrang.core.Health
import ir.kasra.kasrang.core.LogBus
import ir.kasra.kasrang.core.LogLevel
import ir.kasra.kasrang.core.Phase
import ir.kasra.kasrang.core.Session
import ir.kasra.kasrang.data.ConnMode
import ir.kasra.kasrang.data.ServerConfig
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** Both Android services use the same commands and report the same lifecycle. */
internal class SessionService(
    private val service: Service,
    private val mode: ConnMode,
    private val start: (ServerConfig) -> Unit,
    /** Told to hold the tunnel open if traffic must not go around it. */
    private val stop: (hold: Boolean) -> Unit = { CoreManager.stop() },
    private val running: () -> Boolean = CoreManager::isRunning,
    private val responds: suspend (url: String) -> Boolean = CoreManager::responds,
) {
    private val state get() = (service.application as KasraApp).state
    private var health = Health(0)
    private var checkJob: kotlinx.coroutines.Job? = null
    private var retryJob: kotlinx.coroutines.Job? = null
    private var attempts = 0
    /** This session has worked, so losing it is worth acting on. */
    private var established = false
    private var endsAt: Long? = null
    private var network: Network? = null
    private var watchingNetwork = false
    private var timeout: kotlinx.coroutines.Job? = null
    private var monitorJob: kotlinx.coroutines.Job? = null
    private var resumeJob: kotlinx.coroutines.Job? = null
    private var failoverAttempts = 0
    private var generation = 0
    private var ownsSession = false
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)

    fun handle(intent: Intent?): Int {
        when (intent?.action) {
            ConnectionController.DISCONNECT -> disconnect()
            ConnectionController.PAUSE -> {
                if (session.phase == Phase.Connected && ownsSession) {
                    state.features.timeline.record("paused", session.server?.id, session.server?.name.orEmpty(), "Paused by user")
                    transition(session.copy(phase = Phase.Pausing, since = 0L, resumeAtMs = null), Phase.Paused)
                }
            }
            ConnectionController.PAUSE_FOR -> {
                val mins = intent.getIntExtra(ConnectionController.PAUSE_MINUTES, 15)
                if (session.phase == Phase.Connected && ownsSession && mins in listOf(5, 15, 30)) {
                    val resumeAt = System.currentTimeMillis() + mins * 60_000L
                    state.features.timeline.record("paused", session.server?.id, session.server?.name.orEmpty(), "Paused for $mins minutes")
                    transition(session.copy(phase = Phase.Pausing, since = 0L, resumeAtMs = resumeAt), Phase.Paused)
                }
            }
            ConnectionController.SELECT -> {
                if (session.phase == Phase.Paused && ownsSession) {
                    val id = intent.getStringExtra(ConnectionController.SERVER_ID)
                    state.servers.firstOrNull { it.id == id }?.let {
                        state.select(it)
                        publish(session.copy(server = it))
                    }
                }
            }
            ConnectionController.RESUME -> {
                if (session.phase == Phase.Paused && ownsSession) connect(session.server)
            }
            else -> {
                val id = intent?.getStringExtra(ConnectionController.SERVER_ID)
                connect(if (id == null) state.selected() else state.servers.firstOrNull { it.id == id })
            }
        }
        // A killed paused service must never silently resume the tunnel.
        return if (session.phase in listOf(Phase.Pausing, Phase.Paused, Phase.Disconnecting))
            Service.START_NOT_STICKY else Service.START_STICKY
    }

    private fun connect(server: ServerConfig?) {
        if (server == null) {
            LogBus.add("No server selected")
            if (ownsSession) disconnect() else finish(Phase.Failed)
            return
        }
        failoverAttempts = 0
        attempts = 0
        endsAt = null
        val switching = session.wanted || session.phase == Phase.Switching
        ownsSession = true
        watchNetwork()
        Notifications.clearPinned(service)
        val phase = if (switching) Phase.Switching else Phase.Connecting
        transition(Session(phase, server, mode), Phase.Connected)
    }

    fun disconnect() {
        if (!ownsSession) {
            service.stopSelf()
            return
        }
        transition(session.copy(phase = Phase.Disconnecting), Phase.Idle)
    }

    private fun cancelJobs() {
        listOf(timeout, monitorJob, resumeJob, checkJob, retryJob).forEach { it?.cancel() }
    }

    private fun transition(pending: Session, target: Phase) {
        cancelJobs()
        val token = ++generation
        // Someone who was never connected keeps their regular internet access.
        val hold = target == Phase.Connected && established && mode == ConnMode.TUN && state.settings.killSwitch
        if (target != Phase.Connected) {
            established = false
            endsAt = null
        }
        val reconnecting = pending.phase == Phase.Reconnecting
        publish(pending)
        scope.launch {
            val result = withContext(worker) {
                runCatching {
                    stop(hold)
                    if (target == Phase.Connected) start(requireNotNull(pending.server))
                }.onFailure { runCatching { stop(hold) } }
            }
            // A notification action or service destruction may have superseded us.
            if (token != generation) return@launch
            val error = result.exceptionOrNull()
            if (error == null && reconnecting && health.proven && !state.settings.ultraLowUsage) {
                // The core starts even if the server is still out of reach.
                val back = responds(state.settings.pingUrl)
                if (token != generation) return@launch
                if (!back) {
                    if (!retry()) giveUp(pending.server)
                    return@launch
                }
            }
            if (target == Phase.Connected) {
                pending.server?.id?.let { state.features.recordConnect(it, error == null) }
            }
            when {
                error != null -> {
                    LogBus.error("Connection failed: ${error.message}")
                    state.features.timeline.record("error", pending.server?.id, pending.server?.name.orEmpty(), error.message.orEmpty())
                    if (target == Phase.Connected && established && state.settings.autoReconnect && retry()) return@launch
                    if (target == Phase.Connected && tryFailover(pending.server?.id)) return@launch
                    giveUp(pending.server)
                }
                target == Phase.Idle -> {
                    state.features.timeline.record("disconnected", pending.server?.id, pending.server?.name.orEmpty(), "Disconnected")
                    finish(Phase.Idle)
                }
                else -> {
                    if (target == Phase.Connected) {
                        failoverAttempts = 0
                        attempts = 0
                        established = true
                        health = Health(SystemClock.elapsedRealtime(), reconnecting && health.proven)
                        val minutes = state.settings.timerMinutes
                        if (endsAt == null && minutes > 0) endsAt = SystemClock.elapsedRealtime() + minutes * 60_000L
                        state.features.trafficHistory.clear()
                        state.features.timeline.record(
                            if (pending.phase == Phase.Switching) "switched" else "connected",
                            pending.server?.id,
                            pending.server?.name.orEmpty(),
                            if (reconnecting) "Reconnected automatically" else "Session started",
                        )
                    }
                    publish(pending.copy(
                        phase = target,
                        since = if (target == Phase.Connected) System.currentTimeMillis() else 0L,
                    ))
                }
            }
        }
    }

    /** The running session stopped working. */
    private fun lost(reason: String) {
        LogBus.add("Connection lost: $reason")
        state.features.timeline.record("error", session.server?.id, session.server?.name.orEmpty(), "Connection lost. $reason.")
        if (state.settings.autoReconnect && retry()) return
        if (!tryFailover(session.server?.id)) giveUp(session.server)
    }

    /** Waits a little longer before each attempt. Returns false if there is nothing to bring back. */
    private fun retry(): Boolean {
        val current = session.server ?: return false
        if (!established || !state.settings.autoReconnect) return false
        cancelJobs()
        val token = ++generation
        val attempt = attempts++
        // Give the same server two attempts before moving on.
        val next = (if (attempt >= 2) state.nextFailoverServer(current.id) else null)
            ?: state.servers.firstOrNull { it.id == current.id } ?: current
        if (next.id != current.id) {
            state.select(next)
            state.features.timeline.record("failover", next.id, next.name, "Auto-failover switching server")
        }
        val pending = Session(Phase.Reconnecting, next, mode)
        publish(pending)
        retryJob = scope.launch {
            kotlinx.coroutines.delay(Health.retryDelay(attempt))
            if (token != generation || !ownsSession) return@launch
            LogBus.add("Reconnecting to ${next.name}, attempt ${attempt + 1}")
            transition(pending, Phase.Connected)
        }
        return true
    }

    /** Ends a session that cannot be brought back, unless Kill Switch has to keep holding traffic. */
    private fun giveUp(server: ServerConfig?) {
        if (!(established && mode == ConnMode.TUN && state.settings.killSwitch)) {
            scope.launch(worker) { runCatching { stop(false) } }
            finish(Phase.Failed)
            return
        }
        cancelJobs()
        generation++
        LogBus.add("Kill Switch is holding traffic back")
        scope.launch(worker) { runCatching { stop(true) } }
        publish(Session(Phase.Blocked, server, mode))
    }

    private val networkCallback = object : ConnectivityManager.NetworkCallback() {
        override fun onAvailable(network: Network) {
            scope.launch {
                val changed = this@SessionService.network != network
                this@SessionService.network = network
                if (!ownsSession || !changed) return@launch
                if (session.phase == Phase.Connected) health.checkSoon(SystemClock.elapsedRealtime())
                else if (session.phase == Phase.Reconnecting && retryJob?.isActive == true) {
                    // No need to sit out the pause now that there is a network again.
                    attempts = 0
                    retry()
                }
            }
        }

        override fun onLost(network: Network) {
            scope.launch { if (this@SessionService.network == network) this@SessionService.network = null }
        }
    }

    // The app stays outside its own VPN, so this follows the network underneath it.
    private fun watchNetwork() {
        if (watchingNetwork) return
        val manager = service.getSystemService(ConnectivityManager::class.java)
        network = manager.activeNetwork
        watchingNetwork = runCatching { manager.registerDefaultNetworkCallback(networkCallback) }.isSuccess
    }

    private fun stopWatchingNetwork() {
        if (!watchingNetwork) return
        watchingNetwork = false
        runCatching {
            service.getSystemService(ConnectivityManager::class.java).unregisterNetworkCallback(networkCallback)
        }
    }

    private fun tryFailover(failedServerId: String?): Boolean {
        val maxAttempts = (state.servers.size - 1).coerceIn(0, 5)
        if (failoverAttempts >= maxAttempts) return false
        val next = state.nextFailoverServer(failedServerId) ?: return false
        if (next.id == failedServerId) return false
        failoverAttempts++
        LogBus.add("Auto-failover switching to ${next.name}")
        state.features.timeline.record("failover", next.id, next.name, "Auto-failover switching server")
        state.select(next)
        transition(Session(Phase.Switching, next, mode), Phase.Connected)
        return true
    }

    private fun publish(next: Session) {
        session = next
        val token = generation
        endsAt?.takeIf { next.wanted }?.let { end ->
            timeout?.cancel()
            timeout = scope.launch {
                kotlinx.coroutines.delay((end - SystemClock.elapsedRealtime()).coerceAtLeast(0L))
                if (ownsSession && session.wanted) disconnect()
            }
        }
        if (next.phase == Phase.Paused && next.resumeAtMs != null) {
            val waitMs = (next.resumeAtMs - System.currentTimeMillis()).coerceAtLeast(1_000L)
            resumeJob = scope.launch {
                kotlinx.coroutines.delay(waitMs)
                if (ownsSession && token == generation && session.phase == Phase.Paused) {
                    state.features.timeline.record("resumed", session.server?.id, session.server?.name.orEmpty(), "Temporary pause ended")
                    connect(session.server)
                }
            }
        }
        if (next.phase == Phase.Connected) {
            val power = service.getSystemService(PowerManager::class.java)
            monitorJob = scope.launch {
                launch { runCatching { state.refreshDueSubscriptions() } }
                var prevTotal = 0L
                var widgetTicks = 0
                while (ownsSession && token == generation && session.phase == Phase.Connected) {
                    kotlinx.coroutines.delay(1_000L)
                    if (!ownsSession || token != generation) break
                    if (!running()) {
                        lost("The core stopped")
                        break
                    }
                    if (!state.settings.ultraLowUsage) {
                        val stats = withContext(Dispatchers.IO) { CoreManager.queryTraffic(state.settings) }
                        if (token != generation || !ownsSession) break
                        state.features.trafficHistory.push(
                            ir.kasra.kasrang.core.TrafficPoint(
                                System.currentTimeMillis(), stats.upBps, stats.downBps, stats.upBytes, stats.downBytes,
                            )
                        )
                        val total = stats.upBytes + stats.downBytes
                        val delta = (total - prevTotal).coerceAtLeast(0L)
                        prevTotal = total
                        if ((state.settings.autoReconnect || (state.settings.autoFailover && state.settings.chain.isEmpty())) &&
                            health.due(SystemClock.elapsedRealtime(), stats.upBytes, stats.downBytes, power.isInteractive)
                        ) checkJob = scope.launch {
                            val ok = responds(state.settings.pingUrl)
                            if (token != generation || !ownsSession) return@launch
                            if (health.result(SystemClock.elapsedRealtime(), ok)) lost("The server stopped answering")
                        }
                        if (++widgetTicks % 3 == 0) {
                            KasraWidgetProvider.updateAll(service)
                            Notifications.refreshSpeed(service, session, stats.downBps, stats.upBps)
                        }
                        val sid = session.server?.id
                        if (sid != null && delta > 0L) {
                            when (state.features.recordBudgetDelta(sid, delta)) {
                                ir.kasra.kasrang.core.BudgetEvent.WARN_80 -> {
                                    LogBus.add("Data budget warning: 80% reached", LogLevel.WARNING)
                                    state.features.timeline.record("budget_warn", sid, session.server?.name.orEmpty(), "80% of data budget used")
                                }
                                ir.kasra.kasrang.core.BudgetEvent.LIMIT_100 -> {
                                    LogBus.add("Data budget 100% reached — disconnecting", LogLevel.WARNING)
                                    state.features.timeline.record("budget_limit", sid, session.server?.name.orEmpty(), "100% of data budget reached")
                                    disconnect()
                                    break
                                }
                                ir.kasra.kasrang.core.BudgetEvent.NONE -> {}
                            }
                        }
                    }
                }
            }
        }
        Notifications.foreground(service, next)
        updateTile()
        KasraWidgetProvider.updateAll(service)
    }

    private fun finish(phase: Phase) {
        cancelJobs()
        stopWatchingNetwork()
        failoverAttempts = 0
        established = false
        endsAt = null
        ownsSession = false
        session = Session(phase)
        service.stopForeground(Service.STOP_FOREGROUND_REMOVE)
        if (state.settings.pinnedNotification) Notifications.pinned(service)
        updateTile()
        KasraWidgetProvider.updateAll(service)
        service.stopSelf()
    }

    fun destroy() {
        cancelJobs()
        stopWatchingNetwork()
        failoverAttempts = 0
        generation++
        if (!ownsSession) return
        ownsSession = false
        session = Session()
        updateTile()
        scope.launch(worker) { stop(false) }
    }

    private fun updateTile() {
        TileService.requestListeningState(service, ComponentName(service, KasraTileService::class.java))
    }

    internal companion object {
        // Order stop/start across service instances without blocking Android's main thread.
        val worker = Dispatchers.IO.limitedParallelism(1)
    }
}
