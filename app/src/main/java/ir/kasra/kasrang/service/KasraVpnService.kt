package ir.kasra.kasrang.service

import android.content.Intent
import android.content.pm.PackageManager
import android.net.VpnService
import android.os.Build
import android.os.ParcelFileDescriptor
import android.system.OsConstants
import ir.kasra.kasrang.KasraApp
import ir.kasra.kasrang.core.CoreManager
import ir.kasra.kasrang.core.Dns
import ir.kasra.kasrang.core.DnsController
import ir.kasra.kasrang.core.LogBus
import ir.kasra.kasrang.data.ConnMode
import ir.kasra.kasrang.data.DnsServer
import ir.kasra.kasrang.data.ServerConfig
import ir.kasra.kasrang.data.SplitMode

class KasraVpnService : VpnService() {
    companion object {
        @Volatile private var running: KasraVpnService? = null

        internal fun systemProtection(): Pair<Boolean, Boolean>? {
            if (Build.VERSION.SDK_INT < 29) return null
            val vpn = running?.takeIf { it.vpnInterface != null } ?: return null
            return runCatching { vpn.isAlwaysOn to vpn.isLockdownEnabled }.getOrNull()
        }
    }

    override fun onCreate() {
        super.onCreate()
        running = this
    }

    @Volatile private var vpnInterface: ParcelFileDescriptor? = null
    private val session = SessionService(this, ConnMode.TUN, ::startTunnel, ::stopTunnel)

    @Volatile private var dnsInterface: ParcelFileDescriptor? = null
    private val dns = DnsRunner(this, ::openDns, ::closeDns)

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        when (intent?.action) {
            DnsController.START -> dns.start(intent.getStringExtra(DnsController.DNS_ID))
            DnsController.STOP -> dns.stop()
            else -> {
                // Inside the VPN, its own DNS setting takes over.
                dns.release()
                return session.handle(intent)
            }
        }
        // Restarting without an intent would open the VPN instead.
        return START_NOT_STICKY
    }

    private fun openDns(server: DnsServer) {
        val builder = Builder()
            .setSession("KadooBerry DNS")
            .setMtu(1500)
            .addAddress(Dns.INTERFACE, Dns.PREFIX)
            .addDisallowedApplication(packageName)
            // Everything except DNS keeps using the regular network, on both IP versions.
            .allowFamily(OsConstants.AF_INET)
            .allowFamily(OsConstants.AF_INET6)
            .setBlocking(false)
        Dns.RESOLVERS.take(server.addresses.size).forEach { builder.addDnsServer(it).addRoute(it, 32) }
        if (Build.VERSION.SDK_INT >= 29) builder.setMetered(false)
        val pfd = builder.establish() ?: error("VPN permission not granted")
        dnsInterface = pfd
        CoreManager.startDns(this, server, pfd)
    }

    private fun closeDns() {
        // Only the instance that opened the DNS may stop its core.
        val pfd = dnsInterface ?: return
        dnsInterface = null
        CoreManager.stopDns()
        runCatching { pfd.close() }
    }

    private fun startTunnel(server: ServerConfig) {
        val settings = (application as KasraApp).state.settings
        val builder = Builder()
            .setSession("KadooBerry")
            .setMtu(1500)
            .addAddress("172.19.0.1", 30)
            .addRoute("0.0.0.0", 0)
            .setBlocking(false)
        settings.vpnDns.forEach { builder.addDnsServer(it) }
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

    /** While held, the open interface still takes in all traffic, but nothing forwards it. */
    private fun stopTunnel(hold: Boolean) {
        CoreManager.stop()
        if (hold) return
        val pfd = vpnInterface
        vpnInterface = null
        runCatching { pfd?.close() }
    }

    override fun onRevoke() {
        LogBus.add("VPN permission revoked")
        // VpnService may deliver revocation on a binder thread.
        android.os.Handler(mainLooper).post {
            dns.stop()
            session.disconnect()
        }
    }

    override fun onDestroy() {
        if (running === this) running = null
        dns.release()
        session.destroy()
        super.onDestroy()
    }
}
