package ir.kasra.kasrang.service

import android.app.Service
import android.content.ComponentName
import android.content.Intent
import android.service.quicksettings.TileService
import ir.kasra.kasrang.KasraApp
import ir.kasra.kasrang.core.ConnectionController
import ir.kasra.kasrang.core.ConnectionController.session
import ir.kasra.kasrang.core.CoreManager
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
    private val stop: () -> Unit = CoreManager::stop,
) {
    private val state get() = (service.application as KasraApp).state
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
        val switching = session.phase == Phase.Connected || session.phase == Phase.Switching
        ownsSession = true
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

    private fun transition(pending: Session, target: Phase) {
        timeout?.cancel()
        monitorJob?.cancel()
        resumeJob?.cancel()
        val token = ++generation
        publish(pending)
        scope.launch {
            val result = withContext(worker) {
                runCatching {
                    stop()
                    if (target == Phase.Connected) start(requireNotNull(pending.server))
                }.onFailure { runCatching { stop() } }
            }
            // A notification action or service destruction may have superseded us.
            if (token != generation) return@launch
            val error = result.exceptionOrNull()
            if (target == Phase.Connected) {
                pending.server?.id?.let { state.features.recordConnect(it, error == null) }
            }
            when {
                error != null -> {
                    LogBus.error("Connection failed: ${error.message}")
                    state.features.timeline.record("error", pending.server?.id, pending.server?.name.orEmpty(), error.message.orEmpty())
                    if (target == Phase.Connected && tryFailover(pending.server?.id)) return@launch
                    finish(Phase.Failed)
                }
                target == Phase.Idle -> {
                    state.features.timeline.record("disconnected", pending.server?.id, pending.server?.name.orEmpty(), "Disconnected")
                    finish(Phase.Idle)
                }
                else -> {
                    if (target == Phase.Connected) {
                        failoverAttempts = 0
                        state.features.trafficHistory.clear()
                        state.features.timeline.record(
                            if (pending.phase == Phase.Switching) "switched" else "connected",
                            pending.server?.id,
                            pending.server?.name.orEmpty(),
                            "Session started",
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
        val minutes = state.settings.timerMinutes
        val token = generation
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
            if (minutes > 0) {
                timeout = scope.launch {
                    kotlinx.coroutines.delay(minutes * 60_000L)
                    if (ownsSession && token == generation) disconnect()
                }
            }
            monitorJob = scope.launch {
                launch { runCatching { state.refreshDueSubscriptions() } }
                var prevTotal = 0L
                var widgetTicks = 0
                while (ownsSession && token == generation && session.phase == Phase.Connected) {
                    kotlinx.coroutines.delay(1_000L)
                    if (!ownsSession || token != generation) break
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
                        if (++widgetTicks % 3 == 0) KasraWidgetProvider.updateAll(service)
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
                    if (state.settings.autoFailover && !state.settings.ultraLowUsage && !CoreManager.isRunning()) {
                        if (!tryFailover(session.server?.id)) finish(Phase.Failed)
                        break
                    }
                }
            }
        }
        Notifications.foreground(service, next)
        updateTile()
        KasraWidgetProvider.updateAll(service)
    }

    private fun finish(phase: Phase) {
        timeout?.cancel()
        monitorJob?.cancel()
        resumeJob?.cancel()
        failoverAttempts = 0
        ownsSession = false
        session = Session(phase)
        service.stopForeground(Service.STOP_FOREGROUND_REMOVE)
        if (state.settings.pinnedNotification) Notifications.pinned(service)
        updateTile()
        KasraWidgetProvider.updateAll(service)
        service.stopSelf()
    }

    fun destroy() {
        timeout?.cancel()
        monitorJob?.cancel()
        resumeJob?.cancel()
        failoverAttempts = 0
        generation++
        if (!ownsSession) return
        ownsSession = false
        session = Session()
        updateTile()
        scope.launch(worker) { stop() }
    }

    private fun updateTile() {
        TileService.requestListeningState(service, ComponentName(service, KasraTileService::class.java))
    }

    internal companion object {
        // Order stop/start across service instances without blocking Android's main thread.
        val worker = Dispatchers.IO.limitedParallelism(1)
    }
}
