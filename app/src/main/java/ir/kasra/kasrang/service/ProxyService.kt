package ir.kasra.kasrang.service

import android.app.Service
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.Build
import android.os.IBinder
import ir.kasra.kasrang.KasraApp
import ir.kasra.kasrang.core.CoreManager
import ir.kasra.kasrang.core.LogBus
import ir.kasra.kasrang.data.ConnMode
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.launch

/** Foreground service for Local proxy mode (SOCKS5 + HTTP on 127.0.0.1, no VPN). */
class ProxyService : Service() {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        when (intent?.action) {
            ACTION_DISCONNECT -> disconnect()
            else -> connect(intent?.getStringExtra(EXTRA_SERVER_ID))
        }
        return START_STICKY
    }

    private fun connect(serverId: String?) {
        val app = application as KasraApp
        val server = app.state.servers.firstOrNull { it.id == serverId } ?: app.state.selected()
        if (server == null) { LogBus.add("No server selected"); stopSelf(); return }
        Notifications.clearPinned(this)
        val settings = app.state.settings
        val notif = Notifications.connected(
            this, server.name,
            "Local proxy 127.0.0.1:${settings.proxyPort}"
        )
        if (Build.VERSION.SDK_INT >= 34) {
            startForeground(Notifications.ID_CONNECTED, notif, ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE)
        } else startForeground(Notifications.ID_CONNECTED, notif)

        scope.launch {
            try {
                CoreManager.start(this@ProxyService, server, settings, ConnMode.LOCAL_PROXY, 0)
                LogBus.add("Local proxy: SOCKS5 127.0.0.1:${settings.proxyPort}, HTTP 127.0.0.1:${settings.proxyPort + 1}")
            } catch (e: Exception) {
                LogBus.add("Connect failed: ${e.message}")
                disconnect()
            }
        }
    }

    private fun disconnect() {
        scope.launch {
            CoreManager.stop()
            stopForeground(STOP_FOREGROUND_REMOVE)
            val app = application as KasraApp
            if (app.state.settings.pinnedNotification) Notifications.pinned(this@ProxyService)
            stopSelf()
        }
    }

    override fun onDestroy() {
        CoreManager.stop()
        super.onDestroy()
    }

    companion object {
        const val ACTION_CONNECT = "ir.kasra.kasrang.PROXY_CONNECT"
        const val ACTION_DISCONNECT = "ir.kasra.kasrang.PROXY_DISCONNECT"
        const val EXTRA_SERVER_ID = "server_id"
    }
}
