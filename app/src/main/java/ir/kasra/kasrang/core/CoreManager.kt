package ir.kasra.kasrang.core

import android.content.Context
import android.os.ParcelFileDescriptor
import android.os.Process
import ir.kasra.kasrang.data.ConnMode
import ir.kasra.kasrang.data.DnsServer
import ir.kasra.kasrang.data.PingMethod
import ir.kasra.kasrang.data.ServerConfig
import ir.kasra.kasrang.data.Settings
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import libv2ray.CoreCallbackHandler
import libv2ray.CoreController
import libv2ray.Libv2ray
import java.io.File
import java.net.InetSocketAddress
import java.net.Socket

data class TrafficStats(
    val enabled: Boolean,
    val ultraLowUsage: Boolean,
    val upBytes: Long,
    val downBytes: Long,
    val upBps: Long,
    val downBps: Long,
)

// AndroidLibXrayLite resets the counters on read. Only the proxy outbound
// counts toward the server budget. Direct and DNS traffic stay separate.
internal class OutboundMeter {
    private var sampledAt = 0L
    private var up = 0L
    private var down = 0L

    fun reset(nowMs: Long) {
        sampledAt = nowMs
        up = 0
        down = 0
    }

    fun sample(raw: String, nowMs: Long): TrafficStats {
        var sent = 0L
        var received = 0L
        for (row in raw.splitToSequence(';')) {
            val fields = row.split(',', limit = 3)
            if (fields.size != 3 || fields[0] != "proxy") continue
            val bytes = fields[2].toLongOrNull()?.takeIf { it > 0 } ?: continue
            when (fields[1]) {
                "uplink" -> sent += bytes
                "downlink" -> received += bytes
            }
        }
        val elapsed = (nowMs - sampledAt).coerceAtLeast(1L)
        sampledAt = nowMs
        up += sent
        down += received
        return TrafficStats(true, false, up, down,
            (sent * 1000.0 / elapsed).toLong(), (received * 1000.0 / elapsed).toLong())
    }
}

/**
 * Owns the Xray core instance (AndroidLibXrayLite). TUN mode passes the
 * VpnService TUN fd to startLoop; Xray's tun inbound reads it from the
 * xray.tun.fd environment variable set by the library.
 */
object CoreManager {
    @Volatile private var controller: CoreController? = null
    /** The way into the running VPN for the app's own checks. */
    @Volatile var tunnel: Tunnel? = null
        private set
    private val meter = OutboundMeter()
    private var envReady = false
    private var logcatThread: Thread? = null
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)

    fun coreVersion(): String = runCatching { Libv2ray.checkVersionX() }.getOrDefault("unknown")

    @Volatile private var doq: Tuic? = null
    @Volatile private var tuic: Tuic? = null
    fun isRunning(): Boolean = runCatching { controller?.isRunning == true && tuic?.alive != false && doq?.alive != false }.getOrDefault(false)

    @Synchronized
    private fun ensureEnv(context: Context) {
        if (envReady) return
        // Use the app's complete country snapshot, including on upgrades from
        // a build that extracted a different geoip.dat into filesDir.
        val dir = File(context.filesDir, "xray-assets").apply { mkdirs() }
        val snapshot = File(dir, "geoip.dat")
        val version = File(dir, "geoip-version")
        val id = context.assets.open("geoip.version").bufferedReader().use { it.readText().trim() }
        val expectedBytes = id.substringBefore(' ').toLong()
        if (snapshot.length() != expectedBytes || !version.exists() || version.readText() != id) {
            val temp = File(dir, "geoip.tmp")
            context.assets.open("geoip.dat").use { input ->
                temp.outputStream().use { input.copyTo(it) }
            }
            check(temp.length() == expectedBytes && temp.renameTo(snapshot)) {
                "Failed to install offline IP ranges"
            }
            version.writeText(id)
        }
        // Preserve the library's domain lists for imported profiles.
        for (name in listOf("geosite.dat", "geoip-only-cn-private.dat")) {
            val file = File(dir, name)
            if (file.length() == 0L) context.assets.open(name).use { input ->
                file.outputStream().use { input.copyTo(it) }
            }
        }
        Libv2ray.initCoreEnv(dir.absolutePath, "")
        envReady = true
    }

    /**
     * Xray's Android TUN duplicates the passed fd (F_DUPFD_CLOEXEC) and never
     * closes the original. Keep ownership in KasraVpnService (pass tun.fd, not
     * detachFd) so stopTunnel() closes the ParcelFileDescriptor and tears down
     * the system VPN interface immediately.
     */
    @Synchronized
    fun start(context: Context, server: ServerConfig, settings: Settings, mode: ConnMode, tun: ParcelFileDescriptor? = null) {
        ensureEnv(context)
        val entrance = Tunnel()
        val ids = settings.chain
        val chain = if (ids.isEmpty()) emptyList() else {
            val all = (context.applicationContext as ir.kasra.kasrang.KasraApp).state.servers.toList().associateBy { it.id }
            require(ids.size >= 2 && ids.distinct().size == ids.size && ids.last() == server.id) { "Check the Chain Tunnel route." }
            ids.map { id -> requireNotNull(all[id]) { "Missing chain server." } }
        }
        val adapter = if (chain.isEmpty()) Tuic.open(context,server) else null
        var dnsAdapter:Tuic?=null
        try {
            var raw=XrayConfig.build(adapter?.server ?: server, settings, mode, chain = chain)
            if(settings.vpnDoq){
                val forward=java.net.DatagramSocket(0,java.net.InetAddress.getByName("127.0.0.1")).use { it.localPort }
                val local=Tuic.dns(context,server,forward)
                dnsAdapter=local
                raw=XrayConfig.withDoq(raw,forward,local.port)
            }
            val config = entrance.addTo(raw)
            LogBus.coreLevel = settings.logLevel
            LogBus.add("Starting core (${if (mode == ConnMode.TUN) "TUN" else "local proxy"}) -> ${server.name} [${server.protocol} ${server.address}:${server.port}]")
            val ctrl = Libv2ray.newCoreController(object : CoreCallbackHandler {
                override fun startup(): Long { LogBus.add("Core started"); return 0 }
                override fun shutdown(): Long { LogBus.add("Core stopped"); return 0 }
                override fun onEmitStatus(code: Long, message: String?): Long {
                    if (!message.isNullOrBlank()) LogBus.core(message)
                    return 0
                }
            })
            controller = ctrl
            ctrl.startLoop(config, tun?.fd ?: 0)
            doq = dnsAdapter
            tuic = adapter
            tunnel = entrance
            meter.reset(android.os.SystemClock.elapsedRealtime())
            startLogcatPump()
            // Measure a first ping for the Home card unless Ultra Low Usage mode is enabled.
            if (!settings.ultraLowUsage) {
                scope.launch {
                    runCatching { ctrl.measureDelay(settings.pingUrl, 12L) }.onSuccess {
                        if (controller === ctrl) {
                            server.pingMs = it
                            server.pingError = false
                        }
                    }
                }
            }
        } catch (error: Throwable) {
            dnsAdapter?.close()
            adapter?.close()
            throw error
        }
    }

    /** Whether the running session's server still answers. */
    suspend fun responds(url: String): Boolean = withContext(Dispatchers.IO) {
        tunnel?.works(url) == true
    }

    @Volatile private var dnsController: CoreController? = null

    /** A separate core, so a DNS on its own can run next to the local proxy. */
    @Synchronized
    fun startDns(context: Context, dns: DnsServer, tun: ParcelFileDescriptor) {
        ensureEnv(context)
        val ctrl = Libv2ray.newCoreController(silent)
        dnsController = ctrl
        ctrl.startLoop(Dns.config(dns), tun.fd)
        LogBus.add("DNS started -> ${dns.name}")
    }

    @Synchronized
    fun stopDns() {
        val old = dnsController ?: return
        dnsController = null
        runCatching { old.stopLoop() }
        LogBus.add("DNS stopped")
    }

    /** Check that a DNS server answers from the VPN server's side, on a disposable core. */
    suspend fun dnsWorksThrough(
        context: Context,
        server: ServerConfig,
        settings: Settings,
        dns: DnsServer,
        chain: List<ServerConfig> = emptyList(),
    ): Boolean =
        withContext(Dispatchers.IO) {
            val usable = dns.addresses.filter { Dns.vpnBlock(it, settings.ipv6) == null }
            val ctrl = Libv2ray.newCoreController(silent)
            try {
                ensureEnv(context)
                val port = java.net.ServerSocket(0).use { it.localPort }
                if (chain.isNotEmpty()) {
                    ctrl.startLoop(XrayConfig.build(server, settings, ConnMode.LOCAL_PROXY, forPing = true,
                        dns = usable, pingPort = port, chain = chain), 0)
                    Dns.respondsThrough(port)
                } else {
                    Tuic.open(context, server).use { adapter ->
                        ctrl.startLoop(XrayConfig.build(adapter?.server ?: server, settings, ConnMode.LOCAL_PROXY, forPing = true,
                            dns = usable, pingPort = port), 0)
                        Dns.respondsThrough(port)
                    }
                }
            } catch (e: Exception) {
                LogBus.error("DNS check failed: ${e.message}")
                false
            } finally {
                runCatching { ctrl.stopLoop() }
            }
        }

    private val silent = object : CoreCallbackHandler {
        override fun startup(): Long = 0
        override fun shutdown(): Long = 0
        override fun onEmitStatus(code: Long, message: String?): Long = 0
    }

    @Synchronized
    fun stop() {
        val old = controller
        controller = null
        tunnel = null
        runCatching { old?.stopLoop() }
        doq?.close()
        doq=null
        tuic?.close()
        tuic = null
    }

    /**
     * Query live uplink/downlink bytes and rates from Xray's in-memory stats.
     * Uses 0 network bytes. Returns disabled/zero immediately in Ultra Low Usage mode.
     */
    @Synchronized
    fun queryTraffic(settings: Settings): TrafficStats {
        if (settings.ultraLowUsage) return TrafficStats(false, true, 0, 0, 0, 0)
        val raw = runCatching { controller?.queryAllOutboundTrafficStats() }.getOrNull()
        return meter.sample(raw.orEmpty(), android.os.SystemClock.elapsedRealtime())
    }

    /**
     * Ping one server without connecting.
     * URL_TEST: spins a throwaway core instance and times a real request
     * through the server (Libv2ray.measureOutboundDelay).
     * REAL_DELAY: plain TCP connect time to the server endpoint.
     */
    suspend fun ping(context: Context, server: ServerConfig, settings: Settings): Long =
        withContext(Dispatchers.IO) {
            check(!settings.ultraLowUsage) { "Disabled in Ultra Low Usage mode" }
            when (if (Tuic.matches(server)) PingMethod.URL_TEST else settings.pingMethod) {
                PingMethod.URL_TEST -> {
                    ensureEnv(context)
                    Tuic.open(context,server).use { adapter ->
                        val config = XrayConfig.build(adapter?.server ?: server, settings, ConnMode.LOCAL_PROXY, forPing = true)
                        Libv2ray.measureOutboundDelay(config, settings.pingUrl, 12L)
                    }
                }
                PingMethod.REAL_DELAY -> {
                    val start = System.nanoTime()
                    Socket().use { it.connect(InetSocketAddress(server.address, server.port), 5000) }
                    (System.nanoTime() - start) / 1_000_000
                }
            }
        }

    /** Xray logs go to logcat (console writer); mirror our own process lines into LogBus. */
    private fun startLogcatPump() {
        if (logcatThread?.isAlive == true) return
        logcatThread = Thread {
            runCatching {
                val proc = Runtime.getRuntime().exec(
                    arrayOf("logcat", "-v", "brief", "--pid=${Process.myPid()}", "-T", "1")
                )
                proc.inputStream.bufferedReader().forEachLine { raw ->
                    val line = raw.trim()
                    if (line.contains("accepted") || line.contains("[tun") ||
                        line.contains("xray") || line.contains("Xray") ||
                        line.contains("[Warning]") || line.contains("[Error]") ||
                        line.contains("[Info]") || line.contains("[Debug]") ||
                        line.contains("proxy/") || line.contains("app/proxyman")
                    ) {
                        // strip logcat prefix "I/GoLog( 1234): "
                        LogBus.core(line.substringAfter("): ", line))
                    }
                }
            }
        }.apply { isDaemon = true; name = "kasrang-logcat"; start() }
    }
}
