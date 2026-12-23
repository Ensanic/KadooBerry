package ir.kasra.kasrang

import android.app.Application
import androidx.compose.runtime.*
import ir.kasra.kasrang.service.KasraWidgetProvider
import android.content.res.Configuration
import ir.kasra.kasrang.core.AppState
import ir.kasra.kasrang.core.Language
import ir.kasra.kasrang.data.AppLanguage
import ir.kasra.kasrang.service.Notifications
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

class KasraApp : Application() {
    lateinit var state: AppState
        private set
    private val appScope = CoroutineScope(SupervisorJob() + Dispatchers.IO)

    var privacy by mutableStateOf(false)
        private set

    fun changePrivacy(enabled: Boolean) {
        ir.kasra.kasrang.core.LogBus.privateSession = enabled
        if (enabled) state.features.trafficHistory.clear()
        privacy = enabled
        getSharedPreferences("dashboard", 0).edit().putBoolean("privacy", enabled).apply()
        Notifications.refreshPrivacy(this)
        KasraWidgetProvider.updateAll(this)
        android.service.quicksettings.TileService.requestListeningState(this,
            android.content.ComponentName(this, ir.kasra.kasrang.service.KasraTileService::class.java))
    }

    override fun onCreate() {
        super.onCreate()
        privacy = getSharedPreferences("dashboard", 0).getBoolean("privacy", false)
        ir.kasra.kasrang.core.LogBus.privateSession = privacy
        ir.kasra.kasrang.core.LogBus.pause(getSharedPreferences("dashboard", 0).getBoolean("noHistory", false))
        state = AppState(this)
        ir.kasra.kasrang.core.LocalDiagnostics.start(this,appScope)
        appScope.launch(Dispatchers.IO) {
            val cutoff = System.currentTimeMillis() - 48 * 3_600_000L
            java.io.File(cacheDir, "updates").listFiles()?.forEach { file ->
                if (file.isFile && file.lastModified() in 1L..cutoff &&
                    (file.name == ir.kasra.kasrang.core.ServerTools.APK ||
                        file.name.matches(Regex("(download-[0-9]+[.]apk|delta-[0-9]+[.]gz)")))) file.delete()
            }
        }
        ir.kasra.kasrang.service.Peer.start(this)
        ir.kasra.kasrang.core.Automation.start(this,appScope)
        Language.load(this, state.settings.language)
        Notifications.ensureChannel(this)
        if (state.settings.pinnedNotification &&
            !ir.kasra.kasrang.core.ConnectionController.session.active
        ) {
            Notifications.pinned(this)
        }
        appScope.launch {
            snapshotFlow { state.selected()?.let { it.id to it.name } }.collect {
                KasraWidgetProvider.updateAll(this@KasraApp)
            }
        }
        appScope.launch {
            while (true) {
                runCatching { if (!ir.kasra.kasrang.core.LocalDiagnostics.metered(this@KasraApp)) state.refreshDueSubscriptions() }
                runCatching { Notifications.subscriptionWarnings(this@KasraApp) }
                delay(3_600_000L)
            }
        }
    }

    override fun onConfigurationChanged(newConfig: Configuration) {
        super.onConfigurationChanged(newConfig)
        applyLanguage(state.settings.language)
    }

    /** Also renames what lives outside the app's own window. */
    fun applyLanguage(choice: AppLanguage) {
        val before = Language.persian
        state.settings.updateLanguage(choice)
        Language.load(this, choice)
        if (before == Language.persian) return
        Notifications.ensureChannel(this)
        Notifications.restoreControls(this)
        KasraWidgetProvider.updateAll(this)
    }
}
