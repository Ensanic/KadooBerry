package ir.kasra.kasrang.core

import android.content.Context
import android.os.ParcelFileDescriptor
import android.os.Process
import ir.kasra.kasrang.data.ConnMode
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

/**
 * Owns the Xray core instance (AndroidLibXrayLite). TUN mode passes the
 * VpnService TUN fd to startLoop; Xray's tun inbound reads it from the
 * xray.tun.fd environment variable set by the library.
 */
object CoreManager {
    @Volatile private var controller: CoreController? = null
    @Volatile private var lastSampleMs: Long = 0L
    @Volatile private var lastUpBytes: Long = 0L
    @Volatile private var lastDownBytes: Long = 0L
    private var envReady = false
    private var logcatThread: Thread? = null
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)

    fun coreVersion(): String = runCatching { Libv2ray.checkVersionX() }.getOrDefault("unknown")

    fun isRunning(): Boolean = runCatching { controller?.isRunning == true }.getOrDefault(false)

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
        val config = XrayConfig.build(server, settings, mode)
        LogBus.add("Starting core (${if (mode == ConnMode.TUN) "TUN" else "local proxy"}) -> ${server.name} [${server.protocol} ${server.address}:${server.port}]")
        val ctrl = Libv2ray.newCoreController(object : CoreCallbackHandler {
            override fun startup(): Long { LogBus.add("Core started"); return 0 }
            override fun shutdown(): Long { LogBus.add("Core stopped"); return 0 }
            override fun onEmitStatus(code: Long, message: String?): Long {
                if (!message.isNullOrBlank()) LogBus.add(message)
                return 0
            }
        })
        controller = ctrl
        lastSampleMs = 0L
        lastUpBytes = 0L
        lastDownBytes = 0L
        ctrl.startLoop(config, tun?.fd ?: 0)
        startLogcatPump()
        // Measure a first ping for the Home card unless Ultra Low Usage mode is enabled.
        if (!settings.ultraLowUsage) {
            scope.launch {
                runCatching { ctrl.measureDelay(settings.pingUrl) }.onSuccess {
                    if (controller === ctrl) {
                        server.pingMs = it
                        server.pingError = false
                    }
                }
            }
        }
    }

    @Synchronized
    fun stop() {
        val old = controller
        controller = null
        lastSampleMs = 0L
        lastUpBytes = 0L
        lastDownBytes = 0L
        runCatching { old?.stopLoop() }
    }

    /**
     * Query live uplink/downlink bytes and rates from Xray's in-memory stats.
     * Uses 0 network bytes. Returns disabled/zero immediately in Ultra Low Usage mode.
     */
    fun queryTraffic(settings: Settings): TrafficStats {
        if (settings.ultraLowUsage) {
            return TrafficStats(enabled = false, ultraLowUsage = true, 0L, 0L, 0L, 0L)
        }
        val ctrl = controller ?: return TrafficStats(enabled = true, ultraLowUsage = false, 0L, 0L, 0L, 0L)
        val raw = runCatching { ctrl.queryAllOutboundTrafficStats() }.getOrDefault("")
        var upDelta = 0L
        var downDelta = 0L
        runCatching {
            if (raw.isNotBlank()) {
                val root = org.json.JSONObject(raw)
                val proxy = root.optJSONObject("proxy")
                if (proxy != null) {
                    upDelta = proxy.optLong("uplink", 0L).coerceAtLeast(0L)
                    downDelta = proxy.optLong("downlink", 0L).coerceAtLeast(0L)
                } else {
                    val stats = root.optJSONArray("stat")
                    if (stats != null) {
                        for (i in 0 until stats.length()) {
                            val item = stats.optJSONObject(i) ?: continue
                            val name = item.optString("name")
                            val value = item.optLong("value", 0L).coerceAtLeast(0L)
                            if (name.contains("proxy") && name.endsWith("uplink")) upDelta += value
                            else if (name.contains("proxy") && name.endsWith("downlink")) downDelta += value
                        }
                    }
                }
            }
        }
        val now = System.currentTimeMillis()
        val totalUp = lastUpBytes + upDelta
        val totalDown = lastDownBytes + downDelta
        val dtSec = if (lastSampleMs > 0L) ((now - lastSampleMs).coerceAtLeast(100L) / 1000.0) else 1.0
        val upBps = if (lastSampleMs > 0L) (upDelta / dtSec).toLong() else 0L
        val downBps = if (lastSampleMs > 0L) (downDelta / dtSec).toLong() else 0L
        lastSampleMs = now
        lastUpBytes = totalUp
        lastDownBytes = totalDown
        return TrafficStats(
            enabled = true,
            ultraLowUsage = false,
            upBytes = totalUp,
            downBytes = totalDown,
            upBps = upBps,
            downBps = downBps,
        )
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
            when (settings.pingMethod) {
                PingMethod.URL_TEST -> {
                    ensureEnv(context)
                    val config = XrayConfig.build(server, settings, ConnMode.LOCAL_PROXY, forPing = true)
                    Libv2ray.measureOutboundDelay(config, settings.pingUrl)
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
                        line.contains("proxy/") || line.contains("app/proxyman")
                    ) {
                        // strip logcat prefix "I/GoLog( 1234): "
                        LogBus.add(line.substringAfter("): ", line))
                    }
                }
            }
        }.apply { isDaemon = true; name = "kasrang-logcat"; start() }
    }
}
