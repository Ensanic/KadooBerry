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
    private var generation = 0
    private var ownsSession = false
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)

    fun handle(intent: Intent?): Int {
        when (intent?.action) {
            ConnectionController.DISCONNECT -> disconnect()
            ConnectionController.PAUSE -> {
                if (session.phase == Phase.Connected && ownsSession) {
                    transition(session.copy(phase = Phase.Pausing, since = 0L), Phase.Paused)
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
            when {
                error != null -> {
                    LogBus.add("Connection failed: ${error.message}")
                    finish(Phase.Failed)
                }
                target == Phase.Idle -> finish(Phase.Idle)
                else -> publish(pending.copy(
                    phase = target,
                    since = if (target == Phase.Connected) System.currentTimeMillis() else 0L,
                ))
            }
        }
    }

    private fun publish(next: Session) {
        session = next
        val minutes = state.settings.timerMinutes
        if (next.phase == Phase.Connected && minutes > 0) {
            val token = generation
            timeout = scope.launch {
                kotlinx.coroutines.delay(minutes * 60_000L)
                if (ownsSession && token == generation) disconnect()
            }
        }
        Notifications.foreground(service, next)
        updateTile()
    }

    private fun finish(phase: Phase) {
        ownsSession = false
        session = Session(phase)
        service.stopForeground(Service.STOP_FOREGROUND_REMOVE)
        if (state.settings.pinnedNotification) Notifications.pinned(service)
        updateTile()
        service.stopSelf()
    }

    fun destroy() {
        timeout?.cancel()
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

    private companion object {
        // Order stop/start across service instances without blocking Android's main thread.
        val worker = Dispatchers.IO.limitedParallelism(1)
    }
}
