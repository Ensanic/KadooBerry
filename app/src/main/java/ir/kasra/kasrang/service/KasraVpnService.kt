package ir.kasra.kasrang.service

import android.content.Intent
import android.content.pm.PackageManager
import android.content.pm.ServiceInfo
import android.net.VpnService
import android.os.Build
import android.os.ParcelFileDescriptor
import ir.kasra.kasrang.KasraApp
import ir.kasra.kasrang.core.ConnectionController
import ir.kasra.kasrang.core.CoreManager
import ir.kasra.kasrang.core.LogBus
import ir.kasra.kasrang.data.ConnMode
import ir.kasra.kasrang.data.SplitMode
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.launch

class KasraVpnService : VpnService() {
    private var tunInterface: ParcelFileDescriptor? = null
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        when (intent?.action) {
            ACTION_DISCONNECT -> disconnect()
            ACTION_CONNECT_LAST -> {
                val prepare = prepare(this)
                if (prepare != null) {
                    // No VPN permission yet; open the app so the user can grant it.
                    startActivity(Intent(this, ir.kasra.kasrang.MainActivity::class.java)
                        .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
                    stopSelf()
                } else connect(intent.getStringExtra(EXTRA_SERVER_ID))
            }
            else -> connect(intent?.getStringExtra(EXTRA_SERVER_ID))
        }
        return START_STICKY
    }

    private fun connect(serverId: String?) {
        val app = application as KasraApp
        val server = app.state.servers.firstOrNull { it.id == serverId } ?: app.state.selected()
        if (server == null) {
            LogBus.add("No server selected")
            stopSelf(); return
        }
        Notifications.clearPinned(this)
        val notif = Notifications.connected(this, server.name, "TUN mode")
        if (Build.VERSION.SDK_INT >= 34) {
            startForeground(Notifications.ID_CONNECTED, notif, ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE)
        } else startForeground(Notifications.ID_CONNECTED, notif)

        scope.launch {
            try {
                closeTun()
                val settings = app.state.settings
                val builder = Builder()
                    .setSession("KasraNG")
                    .setMtu(1500)
                    .addAddress("172.19.0.1", 30)
                    .addRoute("0.0.0.0", 0)
                    .addDnsServer(settings.dnsServer)
                    .setBlocking(false)
                if (settings.ipv6) {
                    runCatching {
                        builder.addAddress("fdfe:dcba:9876::1", 126)
                        builder.addRoute("::", 0)
                    }
                }
                // Never route our own traffic through the tunnel (avoids loops).
                // In ONLY_LISTED mode self is excluded by not being allowed;
                // Android forbids mixing allowed + disallowed lists.
                if (settings.splitMode != SplitMode.ONLY_LISTED) {
                    runCatching { builder.addDisallowedApplication(packageName) }
                }
                when (settings.splitMode) {
                    SplitMode.OFF -> {}
                    SplitMode.ONLY_LISTED -> {
                        // Android: allowed list = only these apps use the VPN.
                        // (Self must not be both allowed and disallowed.)
                        settings.splitApps.filter { it != packageName }.forEach { pkg ->
                            runCatching { builder.addAllowedApplication(pkg) }
                                .onFailure { if (it !is PackageManager.NameNotFoundException) throw it }
                        }
                    }
                    SplitMode.SKIP_LISTED -> settings.splitApps.forEach { pkg ->
                        runCatching { builder.addDisallowedApplication(pkg) }
                    }
                }
                val pfd = builder.establish()
                    ?: throw IllegalStateException("VPN permission not granted")
                tunInterface = pfd
                CoreManager.start(this@KasraVpnService, server, settings, ConnMode.TUN, pfd.detachFd())
                // fd ownership passed to the core; our ParcelFileDescriptor is now detached
                tunInterface = null
            } catch (e: Exception) {
                LogBus.add("Connect failed: ${e.message}")
                disconnect()
            }
        }
    }

    private fun disconnect() {
        scope.launch {
            CoreManager.stop()
            closeTun()
            stopForeground(STOP_FOREGROUND_REMOVE)
            val app = application as KasraApp
            if (app.state.settings.pinnedNotification) Notifications.pinned(this@KasraVpnService)
            stopSelf()
        }
    }

    private fun closeTun() {
        runCatching { tunInterface?.close() }
        tunInterface = null
    }

    override fun onRevoke() {
        LogBus.add("VPN permission revoked")
        disconnect()
        super.onRevoke()
    }

    override fun onDestroy() {
        CoreManager.stop()
        closeTun()
        super.onDestroy()
    }

    companion object {
        const val ACTION_CONNECT = "ir.kasra.kasrang.CONNECT"
        const val ACTION_CONNECT_LAST = "ir.kasra.kasrang.CONNECT_LAST"
        const val ACTION_DISCONNECT = "ir.kasra.kasrang.DISCONNECT"
        const val EXTRA_SERVER_ID = "server_id"
    }
}
