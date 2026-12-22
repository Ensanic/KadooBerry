package ir.kasra.kasrang.service

import android.app.Service
import ir.kasra.kasrang.KasraApp
import ir.kasra.kasrang.core.Dns
import ir.kasra.kasrang.core.DnsController
import ir.kasra.kasrang.core.DnsSession
import ir.kasra.kasrang.core.LogBus
import ir.kasra.kasrang.data.DnsServer
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** Runs one DNS server without a VPN, inside the app's only VpnService. */
internal class DnsRunner(
    private val service: Service,
    private val open: (DnsServer) -> Unit,
    private val close: () -> Unit,
    private val responds: (String) -> Boolean = Dns::responds,
) {
    private val state get() = (service.application as KasraApp).state
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    @Volatile private var generation = 0
    private var active = false

    fun start(id: String?) {
        if (DnsController.vpnOwnsDns) {
            DnsController.error = "Disconnect the VPN to use this DNS on its own."
            return
        }
        val server = state.settings.dnsServers.firstOrNull { it.id == id }
        val token = ++generation
        active = true
        DnsController.session = server?.let { DnsSession(it) }
        // Android requires this for every startForegroundService call, even a failing one.
        Notifications.dnsForeground(service, server?.name.orEmpty())
        if (server == null) return finish("This DNS no longer exists.")
        scope.launch {
            val result = withContext(SessionService.worker) {
                runCatching {
                    close()
                    check(server.addresses.any(responds)) { "${server.name} did not answer on this network." }
                    // The user may have stopped it, or started the VPN, during the check.
                    if (token == generation) open(server)
                }.onFailure { runCatching(close) }
            }
            if (token != generation) return@launch
            val failure = result.exceptionOrNull()
            if (failure != null) finish(failure.message ?: "Could not start ${server.name}")
            else {
                DnsController.session = DnsSession(server, connected = true)
                state.features.timeline.record("dns", null, server.name, "Used without the VPN")
            }
        }
    }

    /** Stop the DNS but leave the service running, for a VPN session that takes over. */
    fun release() {
        if (!active) return
        generation++
        active = false
        DnsController.session = null
        scope.launch(SessionService.worker) { close() }
    }

    fun stop() {
        if (active) finish(null)
    }

    private fun finish(error: String?) {
        release()
        if (error != null) {
            LogBus.error("DNS: $error")
            DnsController.error = error
        }
        service.stopForeground(Service.STOP_FOREGROUND_REMOVE)
        service.stopSelf()
    }
}
