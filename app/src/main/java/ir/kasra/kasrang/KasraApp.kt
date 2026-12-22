package ir.kasra.kasrang

import android.app.Application
import androidx.compose.runtime.snapshotFlow
import ir.kasra.kasrang.service.KasraWidgetProvider
import ir.kasra.kasrang.core.AppState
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

    override fun onCreate() {
        super.onCreate()
        state = AppState(this)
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
                runCatching { state.refreshDueSubscriptions() }
                runCatching { Notifications.subscriptionWarnings(this@KasraApp) }
                delay(3_600_000L)
            }
        }
    }
}
