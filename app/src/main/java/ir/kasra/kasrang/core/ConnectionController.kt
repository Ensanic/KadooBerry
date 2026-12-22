package ir.kasra.kasrang.core

import android.content.Context
import android.content.Intent
import android.net.VpnService
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.core.content.ContextCompat
import ir.kasra.kasrang.BuildConfig
import ir.kasra.kasrang.KasraApp
import ir.kasra.kasrang.data.ConnMode
import ir.kasra.kasrang.data.ServerConfig
import ir.kasra.kasrang.service.KasraVpnService
import ir.kasra.kasrang.service.ProxyService

enum class Phase(val title: String) {
    Idle("Disconnected"), Connecting("Connecting"), Switching("Switching server"),
    Connected("Connected"), Pausing("Pausing"), Paused("Paused"),
    Disconnecting("Disconnecting"), Failed("Connection failed"),
    /** The connection was lost and is being brought back. */
    Reconnecting("Reconnecting"),
    /** The connection is gone, and Kill Switch keeps traffic from going around it. */
    Blocked("Traffic blocked"),
}

data class Session(
    val phase: Phase = Phase.Idle,
    val server: ServerConfig? = null,
    val mode: ConnMode? = null,
    val since: Long = 0L,
    val resumeAtMs: Long? = null,
) {
    val busy get() = phase == Phase.Connecting || phase == Phase.Switching ||
        phase == Phase.Disconnecting || phase == Phase.Pausing
    /** The user wants to be connected, whether or not that works at the moment. */
    val wanted get() = phase == Phase.Connected || phase == Phase.Reconnecting || phase == Phase.Blocked
    val active get() = wanted || phase == Phase.Paused || busy
}

object ConnectionController {
    const val CONNECT = "${BuildConfig.APPLICATION_ID}.CONNECT"
    const val PAUSE = "${BuildConfig.APPLICATION_ID}.PAUSE"
    const val PAUSE_FOR = "${BuildConfig.APPLICATION_ID}.PAUSE_FOR"
    const val PAUSE_MINUTES = "pause_minutes"
    const val SELECT = "${BuildConfig.APPLICATION_ID}.SELECT"
    const val RESUME = "${BuildConfig.APPLICATION_ID}.RESUME"
    const val DISCONNECT = "${BuildConfig.APPLICATION_ID}.DISCONNECT"
    const val SERVER_ID = "server_id"

    // Publish a single snapshot, so the status, target and clock always agree.
    var session by mutableStateOf(Session())
        internal set

    fun command(context: Context, mode: ConnMode, action: String) =
        Intent(context, if (mode == ConnMode.TUN) KasraVpnService::class.java else ProxyService::class.java)
            .setAction(action)

    /** Returns the consent intent when Android needs the user to grant VPN access. */
    fun connect(context: Context, server: ServerConfig, mode: ConnMode): Intent? {
        val app = context.applicationContext as KasraApp
        if (session.busy) return null
        if (mode == ConnMode.TUN) VpnService.prepare(context)?.let { return it }
        val phase = if (session.wanted) Phase.Switching else Phase.Connecting
        val before = session
        try {
            ContextCompat.startForegroundService(
                context, command(context, mode, CONNECT).putExtra(SERVER_ID, server.id),
            )
            app.state.select(server)
            if (session === before) session = Session(phase, server, mode)
        } catch (e: RuntimeException) {
            LogBus.error("Start failed: ${e.message}")
            if (!before.active) session = Session(Phase.Failed)
        }
        return null
    }

    fun connectLast(context: Context): Intent? {
        val state = (context.applicationContext as KasraApp).state
        return connect(context, state.selected() ?: return null, state.settings.mode)
    }

    fun selectPaused(context: Context, server: ServerConfig) {
        val mode = session.mode ?: return
        context.startService(command(context, mode, SELECT).putExtra(SERVER_ID, server.id))
    }

    fun control(context: Context, action: String) {
        val mode = session.mode ?: return
        context.startService(command(context, mode, action))
    }

    fun pauseFor(context: Context, minutes: Int) {
        require(minutes in listOf(5, 15, 30)) { "Choose 5, 15, or 30 minutes." }
        val mode = session.mode ?: return
        context.startService(command(context, mode, PAUSE_FOR).putExtra(PAUSE_MINUTES, minutes))
    }
}
