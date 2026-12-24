package ir.kasra.kasrang.core

import android.content.Context
import android.net.ConnectivityManager
import android.net.LinkProperties
import android.net.Network
import android.os.Handler
import android.os.Looper
import androidx.compose.runtime.*
import ir.kasra.kasrang.BuildConfig
import ir.kasra.kasrang.KasraApp
import kotlinx.coroutines.*

internal object LocalDiagnostics {
    var linkMtu by mutableStateOf<Int?>(null)
        private set
    private var costly by mutableStateOf(false)
    var conserve by mutableStateOf(false)
    val savingData get() = costly && conserve
    var dnsChanged by mutableStateOf(false)
    fun metered(context: Context): Boolean =
        context.getSharedPreferences("diagnostics",0).getBoolean("metered", false) &&
            context.getSystemService(ConnectivityManager::class.java).isActiveNetworkMetered

    fun start(app: KasraApp, scope: CoroutineScope) {
        val prefs = app.getSharedPreferences("diagnostics",0)
        val manager = app.getSystemService(ConnectivityManager::class.java)
        conserve = prefs.getBoolean("metered",false)
        costly = manager.isActiveNetworkMetered
        val watcher = object : ConnectivityManager.NetworkCallback() {
            var active: Network? = null
            var previous = emptySet<String>()
            override fun onAvailable(network: Network) {
                if (active != network) {
                    linkMtu = null
                    active = network
                    previous = emptySet()
                    dnsChanged = false
                }
            }
            override fun onCapabilitiesChanged(network: Network, caps: android.net.NetworkCapabilities) {
                if (network == active) costly = !caps.hasCapability(android.net.NetworkCapabilities.NET_CAPABILITY_NOT_METERED)
            }
            override fun onLost(network: Network) {
                if (active == network) {
                    active = null
                    costly = true
                    linkMtu = null
                    dnsChanged = false
                }
            }
            override fun onLinkPropertiesChanged(network: Network, properties: LinkProperties) {
                if (network != active) return
                if (android.os.Build.VERSION.SDK_INT >= 29) {
                    linkMtu = properties.mtu.takeIf { it > 0 }
                }
                val next = properties.dnsServers.mapNotNull { it.hostAddress }.toSet()
                if (next.isEmpty()) return
                if (previous.isNotEmpty() && previous != next && prefs.getBoolean("dns",false) &&
                    !app.privacy && ConnectionController.session.active) dnsChanged = true
                previous = next
            }
        }
        runCatching { manager.registerDefaultNetworkCallback(watcher, Handler(Looper.getMainLooper())) }
        scope.launch {
            while (isActive) {
                delay(3_600_000L)
                if (prefs.getBoolean("hourly",false)) {
                    LogBus.clear()
                    app.state.features.timeline.clear()
                }
            }
        }
        val original = Thread.getDefaultUncaughtExceptionHandler() ?: return
        Thread.setDefaultUncaughtExceptionHandler { thread, error ->
            try {
                if (prefs.getBoolean("crashes",false) && !app.privacy && !LogBus.paused) {
                    val frames = error.stackTrace.asSequence()
                        .filter { it.className.startsWith("ir.kasra.kasrang.") }.take(6)
                        .map { it.className.substringAfterLast('.') + "." + it.methodName + ":" + it.lineNumber }
                    // No exception message, arguments, URLs, stack paths or device identifier.
                    val report = listOf("KadooBerry " + BuildConfig.VERSION_NAME,
                        "Android API " + android.os.Build.VERSION.SDK_INT, error.javaClass.simpleName) + frames.toList()
                    prefs.edit().putString("lastCrash", report.joinToString("\n")).commit()
                }
            } finally { original.uncaughtException(thread,error) }
        }
    }
}
