package ir.kasra.kasrang.service

import android.content.Intent
import android.content.pm.PackageManager
import android.net.VpnService
import android.os.ParcelFileDescriptor
import ir.kasra.kasrang.KasraApp
import ir.kasra.kasrang.core.CoreManager
import ir.kasra.kasrang.core.LogBus
import ir.kasra.kasrang.data.ConnMode
import ir.kasra.kasrang.data.ServerConfig
import ir.kasra.kasrang.data.SplitMode

class KasraVpnService : VpnService() {
    @Volatile private var vpnInterface: ParcelFileDescriptor? = null
    private val session = SessionService(this, ConnMode.TUN, ::startTunnel, ::stopTunnel)

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int) = session.handle(intent)

    private fun startTunnel(server: ServerConfig) {
        val settings = (application as KasraApp).state.settings
        val builder = Builder()
            .setSession("KadooBerry")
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
            builder.addDisallowedApplication(packageName)
        }
        when (settings.splitMode) {
            SplitMode.OFF -> {}
            SplitMode.ONLY_LISTED -> {
                // Android: allowed list = only these apps use the VPN.
                // (Self must not be both allowed and disallowed.)
                val permitted = settings.onlyApps.filter { it != packageName }.count { pkg ->
                    try { builder.addAllowedApplication(pkg); true }
                    catch (_: PackageManager.NameNotFoundException) { false }
                }
                check(permitted > 0) { "Select at least one installed app to tunnel" }
            }
            SplitMode.SKIP_LISTED -> settings.bypassApps.forEach { pkg ->
                runCatching { builder.addDisallowedApplication(pkg) }
            }
        }
        val pfd = builder.establish() ?: error("VPN permission not granted")
        val previous = vpnInterface
        vpnInterface = pfd
        runCatching { previous?.close() }
        CoreManager.start(this, server, settings, ConnMode.TUN, pfd)
    }

    private fun stopTunnel() {
        CoreManager.stop()
        val pfd = vpnInterface
        vpnInterface = null
        runCatching { pfd?.close() }
    }

    override fun onRevoke() {
        LogBus.add("VPN permission revoked")
        // VpnService may deliver revocation on a binder thread.
        android.os.Handler(mainLooper).post { session.disconnect() }
    }

    override fun onDestroy() {
        session.destroy()
        super.onDestroy()
    }
}
