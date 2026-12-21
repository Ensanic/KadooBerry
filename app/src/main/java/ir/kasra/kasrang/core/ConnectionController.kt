package ir.kasra.kasrang.core

import android.content.Context
import android.content.Intent
import android.net.VpnService
import androidx.core.content.ContextCompat
import ir.kasra.kasrang.KasraApp
import ir.kasra.kasrang.data.ConnMode
import ir.kasra.kasrang.data.ServerConfig
import ir.kasra.kasrang.service.KasraVpnService
import ir.kasra.kasrang.service.Notifications
import ir.kasra.kasrang.service.ProxyService

/** Starts/stops the right foreground service for the chosen mode. */
object ConnectionController {

    /** Returns a VPN-permission intent if the user must grant it first, else null (started). */
    fun connect(context: Context, server: ServerConfig, mode: ConnMode): Intent? {
        val app = context.applicationContext as KasraApp
        app.state.select(server)
        app.state.settings.updateMode(mode)
        return when (mode) {
            ConnMode.TUN -> {
                val prepare = VpnService.prepare(context)
                if (prepare != null) return prepare
                ContextCompat.startForegroundService(
                    context,
                    Intent(context, KasraVpnService::class.java)
                        .setAction(KasraVpnService.ACTION_CONNECT)
                        .putExtra(KasraVpnService.EXTRA_SERVER_ID, server.id)
                )
                null
            }
            ConnMode.LOCAL_PROXY -> {
                ContextCompat.startForegroundService(
                    context,
                    Intent(context, ProxyService::class.java)
                        .setAction(ProxyService.ACTION_CONNECT)
                        .putExtra(ProxyService.EXTRA_SERVER_ID, server.id)
                )
                null
            }
        }
    }

    fun connectLast(context: Context): Intent? {
        val app = context.applicationContext as KasraApp
        val server = app.state.selected() ?: return null
        return connect(context, server, app.state.settings.mode)
    }

    fun disconnect(context: Context) {
        context.startService(
            Intent(context, KasraVpnService::class.java).setAction(KasraVpnService.ACTION_DISCONNECT)
        )
        context.startService(
            Intent(context, ProxyService::class.java).setAction(ProxyService.ACTION_DISCONNECT)
        )
        val app = context.applicationContext as KasraApp
        if (app.state.settings.pinnedNotification) Notifications.pinned(context)
    }
}
