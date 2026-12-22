package ir.kasra.kasrang.service

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.Build
import android.provider.Settings
import androidx.core.app.NotificationCompat
import ir.kasra.kasrang.KasraApp
import ir.kasra.kasrang.MainActivity
import ir.kasra.kasrang.R
import ir.kasra.kasrang.core.ConnectionController
import ir.kasra.kasrang.core.DnsController
import ir.kasra.kasrang.core.Phase
import ir.kasra.kasrang.core.Session
import ir.kasra.kasrang.data.ConnMode

object Notifications {
    const val CHANNEL = "kasrang_connection"
    const val ID_CONNECTED = 1001
    private const val ID_PINNED = 1002
    private const val ID_DNS = 1003

    private fun manager(context: Context) = context.getSystemService(NotificationManager::class.java)

    fun ensureChannel(context: Context) {
        val nm = manager(context)
        if (nm.getNotificationChannel(CHANNEL) == null) {
            nm.createNotificationChannel(
                NotificationChannel(CHANNEL, "Connection", NotificationManager.IMPORTANCE_LOW).apply {
                    description = "Connection status and controls"
                    setShowBadge(false)
                }
            )
        }
    }

    fun enabled(context: Context): Boolean {
        val nm = manager(context)
        return nm.areNotificationsEnabled() &&
            nm.getNotificationChannel(CHANNEL)?.importance != NotificationManager.IMPORTANCE_NONE
    }

    fun openSettings(context: Context) {
        val intent = if (manager(context).areNotificationsEnabled()) {
            Intent(Settings.ACTION_CHANNEL_NOTIFICATION_SETTINGS)
                .putExtra(Settings.EXTRA_CHANNEL_ID, CHANNEL)
        } else Intent(Settings.ACTION_APP_NOTIFICATION_SETTINGS)
        context.startActivity(intent.putExtra(Settings.EXTRA_APP_PACKAGE, context.packageName))
    }

    private fun base(context: Context): NotificationCompat.Builder {
        val open = PendingIntent.getActivity(
            context, 0, Intent(context, MainActivity::class.java),
            PendingIntent.FLAG_IMMUTABLE,
        )
        return NotificationCompat.Builder(context, CHANNEL)
            .setSmallIcon(R.drawable.ic_tile)
            .setContentIntent(open)
            .setOngoing(true)
            .setOnlyAlertOnce(true)
            .setSilent(true)
            .setCategory(NotificationCompat.CATEGORY_SERVICE)
            .setVisibility(NotificationCompat.VISIBILITY_PRIVATE)
    }

    internal fun connection(context: Context, session: Session): Notification {
        val mode = requireNotNull(session.mode)
        val label = if (mode == ConnMode.TUN) "VPN" else "Local proxy"
        val builder = base(context)
            .setForegroundServiceBehavior(NotificationCompat.FOREGROUND_SERVICE_IMMEDIATE)
            .setContentTitle("$label · ${session.phase.title}")
            .setContentText(if (session.phase == Phase.Blocked) "Kill Switch is holding traffic back." else session.server?.name)
        fun action(title: String, command: String) {
            val intent = ConnectionController.command(context, mode, command)
            builder.addAction(0, title, PendingIntent.getService(context, 1, intent, PendingIntent.FLAG_IMMUTABLE))
        }
        when (session.phase) {
            Phase.Connected -> {
                builder.setWhen(session.since).setUsesChronometer(true)
                action("Pause", ConnectionController.PAUSE)
            }
            Phase.Paused -> action("Resume", ConnectionController.RESUME)
            Phase.Blocked -> action("Connect", ConnectionController.CONNECT)
            else -> Unit
        }
        if (session.phase != Phase.Disconnecting) action("Disconnect", ConnectionController.DISCONNECT)
        return builder.build()
    }

    fun foreground(service: Service, session: Session) {
        val notification = connection(service, session)
        if (Build.VERSION.SDK_INT >= 34) {
            service.startForeground(ID_CONNECTED, notification, ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE)
        } else service.startForeground(ID_CONNECTED, notification)
    }

    fun dnsForeground(service: Service, name: String) {
        val stop = PendingIntent.getService(service, 3,
            DnsController.command(service, DnsController.STOP), PendingIntent.FLAG_IMMUTABLE)
        val notification = base(service)
            .setForegroundServiceBehavior(NotificationCompat.FOREGROUND_SERVICE_IMMEDIATE)
            .setContentTitle("DNS without VPN").setContentText(name)
            .addAction(0, "Disconnect", stop).build()
        if (Build.VERSION.SDK_INT >= 34) {
            service.startForeground(ID_DNS, notification, ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE)
        } else service.startForeground(ID_DNS, notification)
    }

    fun pinned(context: Context) {
        if (ConnectionController.session.active || !enabled(context)) return
        val state = (context.applicationContext as KasraApp).state
        // When Android needs consent, open the activity directly from the action.
        val mode = state.settings.mode
        val needsApp = state.selected() == null ||
            (mode == ConnMode.TUN && android.net.VpnService.prepare(context) != null)
        val connect = if (needsApp) {
            PendingIntent.getActivity(
                context, 2, Intent(context, MainActivity::class.java),
                PendingIntent.FLAG_IMMUTABLE,
            )
        } else PendingIntent.getForegroundService(
            context, 2, ConnectionController.command(context, mode, ConnectionController.CONNECT),
            PendingIntent.FLAG_IMMUTABLE,
        )
        val notification = base(context).setContentTitle("Disconnected")
            .addAction(0, if (needsApp) "Open app" else "Connect", connect).build()
        manager(context).notify(ID_PINNED, notification)
    }

    fun restoreControls(context: Context) {
        if (!enabled(context)) return
        val current = ConnectionController.session
        val state = (context.applicationContext as KasraApp).state
        if (current.active) {
            manager(context).notify(ID_CONNECTED, connection(context, current))
        } else if (state.settings.pinnedNotification) pinned(context)
    }

    fun clearPinned(context: Context) = manager(context).cancel(ID_PINNED)
}
