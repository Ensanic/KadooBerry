package ir.kasra.kasrang.service

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import androidx.core.app.NotificationCompat
import ir.kasra.kasrang.MainActivity
import ir.kasra.kasrang.R

object Notifications {
    const val CHANNEL = "kasrang_connection"
    const val ID_CONNECTED = 1001
    const val ID_PINNED = 1002

    fun ensureChannel(context: Context) {
        val nm = context.getSystemService(NotificationManager::class.java)
        if (nm.getNotificationChannel(CHANNEL) == null) {
            nm.createNotificationChannel(
                NotificationChannel(CHANNEL, "Connection", NotificationManager.IMPORTANCE_LOW).apply {
                    description = "KasraNG connection status"
                    setShowBadge(false)
                }
            )
        }
    }

    private fun openApp(context: Context): PendingIntent = PendingIntent.getActivity(
        context, 0,
        Intent(context, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP),
        PendingIntent.FLAG_IMMUTABLE
    )

    fun connected(context: Context, serverName: String, modeLabel: String): Notification {
        ensureChannel(context)
        val disconnect = PendingIntent.getService(
            context, 1,
            Intent(context, KasraVpnService::class.java).setAction(KasraVpnService.ACTION_DISCONNECT),
            PendingIntent.FLAG_IMMUTABLE
        )
        return NotificationCompat.Builder(context, CHANNEL)
            .setSmallIcon(R.drawable.ic_tile)
            .setContentTitle("KasraNG connected")
            .setContentText("$serverName · $modeLabel")
            .setOngoing(true)
            .setOnlyAlertOnce(true)
            .setContentIntent(openApp(context))
            .addAction(0, "Disconnect", disconnect)
            .build()
    }

    fun pinned(context: Context) {
        ensureChannel(context)
        val connect = PendingIntent.getService(
            context, 2,
            Intent(context, KasraVpnService::class.java).setAction(KasraVpnService.ACTION_CONNECT_LAST),
            PendingIntent.FLAG_IMMUTABLE
        )
        val n = NotificationCompat.Builder(context, CHANNEL)
            .setSmallIcon(R.drawable.ic_tile)
            .setContentTitle("KasraNG")
            .setContentText("Disconnected")
            .setOngoing(true)
            .setOnlyAlertOnce(true)
            .setContentIntent(openApp(context))
            .addAction(0, "Connect", connect)
            .build()
        context.getSystemService(NotificationManager::class.java).notify(ID_PINNED, n)
    }

    fun clearPinned(context: Context) {
        context.getSystemService(NotificationManager::class.java).cancel(ID_PINNED)
    }
}
