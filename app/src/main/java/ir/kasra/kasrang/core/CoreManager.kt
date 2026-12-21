package ir.kasra.kasrang.core

import android.content.Context
import android.os.Process
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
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

/**
 * Owns the Xray core instance (AndroidLibXrayLite). TUN mode passes the
 * VpnService TUN fd to startLoop; Xray's tun inbound reads it from the
 * xray.tun.fd environment variable set by the library.
 */
object CoreManager {
    var running by mutableStateOf(false)
        private set
    var connectedServer by mutableStateOf<ServerConfig?>(null)
        private set
    var connectedMode by mutableStateOf<ConnMode?>(null)
        private set
    var connectedSince by mutableStateOf(0L)
        private set
    var lastPingMs by mutableStateOf<Long?>(null)

    private var controller: CoreController? = null
    private var envReady = false
    private var logcatThread: Thread? = null
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)

    fun coreVersion(): String = runCatching { Libv2ray.checkVersionX() }.getOrDefault("unknown")

    @Synchronized
    private fun ensureEnv(context: Context) {
        if (envReady) return
        // Geo assets ship inside the AAR; extract to filesDir for the core.
        val dir = File(context.filesDir, "xray-assets").apply { mkdirs() }
        for (name in listOf("geoip.dat", "geosite.dat", "geoip-only-cn-private.dat")) {
            val out = File(dir, name)
            if (!out.exists() || out.length() == 0L) {
                runCatching {
                    context.assets.open(name).use { input ->
                        out.outputStream().use { input.copyTo(it) }
                    }
                }
            }
        }
        Libv2ray.initCoreEnv(dir.absolutePath, "")
        envReady = true
    }

    /** Start the core. tunFd = detached VpnService fd, or 0 for local proxy. Blocking; call off-main. */
    @Synchronized
    fun start(context: Context, server: ServerConfig, settings: Settings, mode: ConnMode, tunFd: Int) {
        ensureEnv(context)
        stopInternal()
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
        ctrl.startLoop(config, tunFd)
        controller = ctrl
        running = true
        connectedServer = server
        connectedMode = mode
        connectedSince = System.currentTimeMillis()
        lastPingMs = server.pingMs
        startLogcatPump()
        // Measure a first ping for the Home card
        scope.launch {
            runCatching { measureDelay(settings.pingUrl) }.onSuccess { lastPingMs = it }
        }
    }

    @Synchronized
    fun stop() {
        stopInternal()
        running = false
        connectedServer = null
        connectedMode = null
        connectedSince = 0
        lastPingMs = null
    }

    private fun stopInternal() {
        runCatching { controller?.stopLoop() }
        controller = null
    }

    /** Real delay through the running core to [url]. */
    fun measureDelay(url: String): Long {
        val ctrl = controller ?: throw IllegalStateException("core not running")
        return ctrl.measureDelay(url)
    }

    /**
     * Ping one server without connecting.
     * URL_TEST: spins a throwaway core instance and times a real request
     * through the server (Libv2ray.measureOutboundDelay).
     * REAL_DELAY: plain TCP connect time to the server endpoint.
     */
    suspend fun ping(context: Context, server: ServerConfig, settings: Settings): Long =
        withContext(Dispatchers.IO) {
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
