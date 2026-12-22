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
import ir.kasra.kasrang.core.Language.tr
import ir.kasra.kasrang.core.Language
import ir.kasra.kasrang.core.Phase
import ir.kasra.kasrang.core.Session
import ir.kasra.kasrang.data.ConnMode

object Notifications {
    const val CHANNEL = "kasrang_connection"
    const val ID_CONNECTED = 1001
    private const val ID_PINNED = 1002
    private const val ID_DNS = 1003
    private const val ID_SUBSCRIPTION = 1004
    private const val SUBSCRIPTIONS = "kasrang_subscriptions"

    private fun manager(context: Context) = context.getSystemService(NotificationManager::class.java)

    fun ensureChannel(context: Context) {
        // Creating it again only refreshes the name, so it follows the app's language.
        manager(context).createNotificationChannel(
            NotificationChannel(CHANNEL, tr("Connection"), NotificationManager.IMPORTANCE_LOW).apply {
                description = tr("Connection status and controls")
                setShowBadge(false)
            }
        )
    }

    /** Warns once per subscription for each stage: ending soon, then ended. */
    fun subscriptionWarnings(context: Context) {
        val state = (context.applicationContext as KasraApp).state
        val now = System.currentTimeMillis()
        val due = state.subscriptions.toList().mapNotNull { sub ->
            val usage = sub.usage ?: return@mapNotNull null
            val text = usage.warning(now) ?: return@mapNotNull null
            Triple("${sub.name}|${usage.trafficLevel()}|${usage.expiryLevel(now)}|${usage.expiresAtMs}", sub.name, text)
        }
        val nm = manager(context)
        val sent = state.settings.sentWarnings
        if (due.any { it.first !in sent } && !nm.areNotificationsEnabled()) return
        nm.createNotificationChannel(NotificationChannel(SUBSCRIPTIONS, tr("Subscription warnings"),
            NotificationManager.IMPORTANCE_DEFAULT).apply {
            description = tr("When a subscription is about to expire or run out of traffic")
        })
        val open = PendingIntent.getActivity(context, 0, Intent(context, MainActivity::class.java),
            PendingIntent.FLAG_IMMUTABLE)
        for ((key, name, text) in due) if (key !in sent) {
            nm.notify(name, ID_SUBSCRIPTION, NotificationCompat.Builder(context, SUBSCRIPTIONS)
                .setSmallIcon(Language.icon).setContentIntent(open).setAutoCancel(true)
                .setContentTitle(if (hidden(context)) "KadooBerry" else name).setContentText(tr(text))
                .setVisibility(NotificationCompat.VISIBILITY_PRIVATE).build())
        }
        // Forget resolved warnings, so a renewed subscription can warn again.
        val current = due.map { it.first }.toSet()
        if (current != sent) state.settings.sentWarnings = current
    }

    private fun hidden(context: Context) = (context.applicationContext as? KasraApp)?.privacy == true

    fun refreshPrivacy(context: Context) {
        val nm = manager(context)
        if (hidden(context)) {
            for (item in nm.activeNotifications) {
                when (item.id) {
                    ID_SUBSCRIPTION -> nm.cancel(item.tag, item.id)
                    ID_DNS -> nm.notify(ID_DNS, Notification.Builder.recoverBuilder(context, item.notification)
                        .setContentText(null).build())
                }
            }
        }
        restoreControls(context)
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
            .setSmallIcon(Language.icon)
            .setContentIntent(open)
            .setOngoing(true)
            .setOnlyAlertOnce(true)
            .setSilent(true)
            .setCategory(NotificationCompat.CATEGORY_SERVICE)
            .setVisibility(NotificationCompat.VISIBILITY_PRIVATE)
    }

    internal fun connection(context: Context, session: Session, speed: String? = null): Notification {
        val mode = requireNotNull(session.mode)
        val label = if (mode == ConnMode.TUN) "VPN" else "Local proxy"
        val builder = base(context)
            .setForegroundServiceBehavior(NotificationCompat.FOREGROUND_SERVICE_IMMEDIATE)
            .setContentTitle(tr("$label · ${session.phase.title}"))
            .setContentText(if (session.phase == Phase.Blocked) tr("Kill Switch is holding traffic back.") else (speed ?: session.server?.name)?.takeUnless { hidden(context) })
        fun action(title: String, command: String) {
            val intent = ConnectionController.command(context, mode, command)
            builder.addAction(0, tr(title), PendingIntent.getService(context, 1, intent, PendingIntent.FLAG_IMMUTABLE))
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

    fun refreshSpeed(context: Context, session: Session, down: Long, up: Long) {
        if (hidden(context) || session.phase != Phase.Connected || !enabled(context)) return
        val rates = "↓ ${ir.kasra.kasrang.ui.formatBytes(down)}/s    ↑ ${ir.kasra.kasrang.ui.formatBytes(up)}/s"
        runCatching { manager(context).notify(ID_CONNECTED, connection(context, session, rates)) }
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
            .setContentTitle(tr("DNS without VPN")).setContentText(name.takeUnless { hidden(service) })
            .addAction(0, tr("Disconnect"), stop).build()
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
        val notification = base(context).setContentTitle(tr("Disconnected"))
            .addAction(0, tr(if (needsApp) "Open app" else "Connect"), connect).build()
        manager(context).notify(ID_PINNED, notification)
    }

    fun restoreControls(context: Context) {
        if (!enabled(context)) return
        val current = ConnectionController.session
        val state = (context.applicationContext as KasraApp).state
        if (current.active && current.mode != null) {
            manager(context).notify(ID_CONNECTED, connection(context, current))
        } else if (state.settings.pinnedNotification) pinned(context)
    }

    fun clearPinned(context: Context) = manager(context).cancel(ID_PINNED)
}
