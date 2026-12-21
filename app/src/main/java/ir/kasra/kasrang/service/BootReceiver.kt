package ir.kasra.kasrang.service

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import ir.kasra.kasrang.KasraApp
import ir.kasra.kasrang.core.ConnectionController
import ir.kasra.kasrang.core.LogBus

class BootReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        if (intent.action != Intent.ACTION_BOOT_COMPLETED) return
        val app = context.applicationContext as KasraApp
        if (app.state.settings.startOnBoot) {
            LogBus.add("Boot: connecting automatically")
            ConnectionController.connectLast(context)
        } else if (app.state.settings.pinnedNotification) {
            Notifications.pinned(context)
        }
    }
}
