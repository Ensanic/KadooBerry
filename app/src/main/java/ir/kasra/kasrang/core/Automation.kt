package ir.kasra.kasrang.core

import android.content.Context
import android.net.ConnectivityManager
import android.net.NetworkCapabilities
import ir.kasra.kasrang.KasraApp
import kotlinx.coroutines.*
import java.time.LocalDateTime
import java.time.LocalTime

internal object Automation {
    fun valid(time: String) = time.length == 5 && runCatching { LocalTime.parse(time) }.isSuccess
    fun start(app: KasraApp, scope: CoroutineScope) {
        val prefs=app.getSharedPreferences("automation",0)
        val manager=app.getSystemService(ConnectivityManager::class.java)
        // Keep probes independent of the daily timer and never start a second
        // profile alongside a live, paused or protected connection.
        scope.launch(Dispatchers.Main.immediate) {
            var index = 0
            while (isActive) {
                delay(15 * 60_000L)
                val state = app.state
                if (!prefs.getBoolean("probe", false) || LocalDiagnostics.metered(app) || app.privacy || state.settings.appLock ||
                    state.settings.ultraLowUsage || state.settings.favorites.isEmpty() ||
                    ConnectionController.session.phase != Phase.Idle ||
                    state.servers.any { it.pinging }) continue
                val favorites = state.servers.filter { it.id in state.settings.favorites }
                if (favorites.isEmpty()) continue
                val server = favorites[index % favorites.size]
                index = (index + 1) % favorites.size
                server.pinging = true
                try {
                    val delayMs = try {
                        CoreManager.ping(app, server, state.settings).takeIf { it >= 0 }
                    } catch (cancelled: CancellationException) { throw cancelled }
                    catch (_: Exception) { null }
                    if (state.servers.any { it === server }) {
                        server.pingMs = delayMs
                        server.pingError = delayMs == null
                        state.features.recordPing(server.id, delayMs)
                    }
                } finally { server.pinging = false }
            }
        }
        scope.launch(Dispatchers.Main.immediate) {
            var previous = ""
            var minute = ""
            while (isActive) {
                delay(15_000)
                val wifi = prefs.getBoolean("wifi", false)
                val mobile = prefs.getBoolean("mobile", false)
                val daily = prefs.getBoolean("daily",false)
                if ((!wifi && !mobile && !daily) || app.state.settings.appLock) continue
                val now = LocalDateTime.now().withSecond(0).withNano(0)
                val clock = now.toLocalTime().toString()
                val once = now.toString() != minute
                minute=now.toString()
                val network = if (!wifi && !mobile) "" else runCatching {
                    val caps=manager.getNetworkCapabilities(manager.activeNetwork)
                    when {
                        caps==null || !caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_VALIDATED) -> ""
                        caps.hasTransport(NetworkCapabilities.TRANSPORT_WIFI) -> "wifi"
                        caps.hasTransport(NetworkCapabilities.TRANSPORT_CELLULAR) -> "mobile"
                        else -> ""
                    }
                }.getOrDefault("")
                val next = network.isNotEmpty() && network!=previous && prefs.getBoolean(network,false)
                if (!ConnectionController.session.active || network.isNotEmpty()) previous=network
                if (ConnectionController.session.busy) continue
                runCatching {
                    if (daily && once && clock==prefs.getString("end","22:00")) {
                        if (ConnectionController.session.active) ConnectionController.control(app,ConnectionController.DISCONNECT)
                    } else if (next || (daily && once && clock==prefs.getString("start","08:00"))) {
                        if (!ConnectionController.session.active && ConnectionController.connectLast(app)!=null)
                            LogBus.add("Open KadooBerry to allow VPN access",LogLevel.WARNING)
                    }
                }.onFailure { LogBus.add("Automatic connection unavailable", LogLevel.WARNING) }
            }
        }
    }
}
