package ir.kasra.kasrang

import android.app.Application
import ir.kasra.kasrang.core.AppState
import ir.kasra.kasrang.service.Notifications

class KasraApp : Application() {
    lateinit var state: AppState
        private set

    override fun onCreate() {
        super.onCreate()
        state = AppState(this)
        Notifications.ensureChannel(this)
        if (state.settings.pinnedNotification &&
            !ir.kasra.kasrang.core.ConnectionController.session.active
        ) {
            Notifications.pinned(this)
        }
    }
}
