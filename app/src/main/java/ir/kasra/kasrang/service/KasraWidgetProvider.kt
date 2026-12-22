package ir.kasra.kasrang.service

import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.widget.RemoteViews
import ir.kasra.kasrang.BuildConfig
import ir.kasra.kasrang.KasraApp
import ir.kasra.kasrang.MainActivity
import ir.kasra.kasrang.R
import ir.kasra.kasrang.core.ConnectionController
import ir.kasra.kasrang.core.Language
import ir.kasra.kasrang.core.Language.tr
import ir.kasra.kasrang.core.Phase
import ir.kasra.kasrang.ui.displayName
import ir.kasra.kasrang.ui.flagCode
import ir.kasra.kasrang.ui.loadFlag

/**
 * Android home screen widget backend. Exposes one-tap Connect / Disconnect
 * and 15-minute temporary pause actions, auto-refreshed on every session state change.
 */
class KasraWidgetProvider : AppWidgetProvider() {
    override fun onUpdate(context: Context, manager: AppWidgetManager, ids: IntArray) {
        for (id in ids) update(context, manager, id)
    }

    override fun onAppWidgetOptionsChanged(context: Context, manager: AppWidgetManager, id: Int, options: android.os.Bundle) {
        update(context, manager, id)
    }

    override fun onReceive(context: Context, intent: Intent) {
        super.onReceive(context, intent)
        when (intent.action) {
            ACTION_PEER -> {
                val app = context.applicationContext as KasraApp
                if (!app.privacy && !app.state.settings.appLock) {
                    val pending = goAsync()
                    Peer.toggle(context) { pending?.finish() }
                }
            }
            ACTION_TOGGLE -> {
                val session = ConnectionController.session
                if (session.wanted || session.phase == Phase.Paused) {
                    ConnectionController.control(context, ConnectionController.DISCONNECT)
                } else {
                    val consent = ConnectionController.connectLast(context)
                    if (consent != null) {
                        val open = Intent(context, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                        context.startActivity(open)
                    }
                }
            }
            ACTION_PAUSE_15 -> {
                if (ConnectionController.session.phase == Phase.Paused) {
                    ConnectionController.control(context, ConnectionController.RESUME)
                } else if (ConnectionController.session.phase == Phase.Connected) {
                    ConnectionController.pauseFor(context, 15)
                }
            }
        }
    }

    companion object {
        const val ACTION_PEER = "${BuildConfig.APPLICATION_ID}.WIDGET_PEER"
        const val ACTION_TOGGLE = "${BuildConfig.APPLICATION_ID}.WIDGET_TOGGLE"
        const val ACTION_PAUSE_15 = "${BuildConfig.APPLICATION_ID}.WIDGET_PAUSE_15"

        fun updateAll(context: Context) {
            runCatching {
                val mgr = AppWidgetManager.getInstance(context) ?: return
                val ids = mgr.getAppWidgetIds(ComponentName(context, KasraWidgetProvider::class.java))
                if (ids.isNotEmpty()) {
                    for (id in ids) update(context, mgr, id)
                }
            }
        }

        private fun update(context: Context, manager: AppWidgetManager, id: Int) {
            val options = manager.getAppWidgetOptions(id)
            val landscape = context.resources.configuration.orientation == android.content.res.Configuration.ORIENTATION_LANDSCAPE
            val width = options.getInt(if (landscape) AppWidgetManager.OPTION_APPWIDGET_MAX_WIDTH
                else AppWidgetManager.OPTION_APPWIDGET_MIN_WIDTH, 240)
            val height = options.getInt(if (landscape) AppWidgetManager.OPTION_APPWIDGET_MIN_HEIGHT
                else AppWidgetManager.OPTION_APPWIDGET_MAX_HEIGHT, 132)
            manager.updateAppWidget(id, buildViews(context, width, height))
        }

        internal fun buildViews(context: Context, width: Int = 240, height: Int = 132): RemoteViews {
            val compact = width < 210 || height < 128
            val large = !compact && height >= 235
            val session = ConnectionController.session
            val app = context.applicationContext as? KasraApp
            val server = session.server ?: app?.state?.selected()
            val privacy = app?.privacy == true
            val serverName = if (privacy) tr("Privacy mode") else server?.name ?: tr("No server")
            val icon = flagCode(serverName)?.let { loadFlag(context.assets, it) }
            val views = RemoteViews(context.packageName, R.layout.widget_kasra)
            views.setInt(R.id.widget_root, "setLayoutDirection",
                if (Language.persian) android.view.View.LAYOUT_DIRECTION_RTL else android.view.View.LAYOUT_DIRECTION_LTR)
            views.setTextViewText(R.id.widget_status, tr(session.phase.title))
            val snap = app?.state?.widgetSnapshot()
            val live = session.phase == Phase.Connected
            val paused = session.phase == Phase.Paused
            fun show(id: Int, visible: Boolean) {
                views.setViewVisibility(id, if (visible) android.view.View.VISIBLE else android.view.View.GONE)
            }
            val linked = large && Peer.node.isNotEmpty() && !privacy && app?.state?.settings?.appLock == false
            show(R.id.widget_peer,linked)
            if (linked) {
                val peer = if (Peer.watch(context)) "Phone" else "Watch"
                views.setTextViewText(R.id.widget_peer,tr(peer)+" · "+tr(Peer.phase?.title ?: "Refresh"))
                views.setOnClickPendingIntent(R.id.widget_peer,PendingIntent.getBroadcast(context,111,
                    Intent(context,KasraWidgetProvider::class.java).setAction(ACTION_PEER),
                    PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT))
            }
            show(R.id.widget_identity, !compact)
            show(R.id.widget_data, !compact)
            show(R.id.widget_map, large && !privacy)
            if (large && !privacy) views.setImageViewBitmap(R.id.widget_map, WidgetArt.map(context, flagCode(serverName)))
            val chart = !compact && live && snap?.ultraLowUsage == false && (large || height >= 166)
            show(R.id.widget_chart, chart)
            if (chart) {
                val points = app.state.features.trafficHistory.query("1m",false).points
                views.setImageViewBitmap(R.id.widget_chart, WidgetArt.traffic(points))
            }
            val countdown = paused && session.resumeAtMs != null
            val now = android.os.SystemClock.elapsedRealtime()
            val base = if (countdown) now + (session.resumeAtMs!! - System.currentTimeMillis())
                else now - (snap?.elapsedSec ?: 0L) * 1000L
            views.setChronometerCountDown(R.id.widget_clock, countdown)
            views.setChronometer(R.id.widget_clock, base, null, live || countdown)
            views.setViewVisibility(R.id.widget_clock, if (!compact && (live || countdown)) android.view.View.VISIBLE else android.view.View.GONE)
            views.setTextColor(R.id.widget_status, if (live) 0xFF5FE0BF.toInt() else 0xFFF4F4FF.toInt())
            views.setViewVisibility(R.id.widget_flag, if (icon == null) android.view.View.GONE else android.view.View.VISIBLE)
            if (icon != null) views.setImageViewBitmap(R.id.widget_flag, icon)
            views.setTextViewText(R.id.widget_server, if (icon != null) displayName(serverName) else serverName)
            views.setTextViewText(R.id.widget_data, when {
                paused -> tr("Traffic can go directly")
                session.phase == Phase.Blocked -> tr("Kill Switch is holding traffic back")
                !live || snap == null -> tr("No active session")
                snap.ultraLowUsage -> tr("Ultra Low Usage")
                else -> "↓ ${ir.kasra.kasrang.ui.formatBytes(snap.downBps)}/s    ↑ ${ir.kasra.kasrang.ui.formatBytes(snap.upBps)}/s" +
                    (snap.budgetPercent?.let { "   ·   ${it.toInt()}%" } ?: "")
            })
            views.setViewVisibility(R.id.widget_pause, if ((!compact || width >= 210) && (live || paused)) android.view.View.VISIBLE else android.view.View.GONE)
            views.setTextViewText(R.id.widget_pause, tr(if (paused) "Resume" else "Pause 15 min"))
            views.setOnClickPendingIntent(R.id.widget_pause, PendingIntent.getBroadcast(context, 103,
                Intent(context, KasraWidgetProvider::class.java).setAction(ACTION_PAUSE_15),
                PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE))
            views.setTextViewText(
                R.id.widget_toggle,
                tr(when {
                    session.wanted || paused -> "Disconnect"
                    session.busy -> session.phase.title
                    server == null -> "Add server"
                    else -> "Connect"
                }),
            )
            val toggleIntent = Intent(context, KasraWidgetProvider::class.java).setAction(ACTION_TOGGLE)
            val togglePi = PendingIntent.getBroadcast(
                context, 101, toggleIntent,
                PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
            )
            val openIntent = Intent(context, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            val openPi = PendingIntent.getActivity(
                context, 102, openIntent,
                PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
            )
            views.setBoolean(R.id.widget_toggle, "setEnabled", !session.busy)
            views.setOnClickPendingIntent(R.id.widget_toggle, if (server == null) openPi else togglePi)
            views.setOnClickPendingIntent(R.id.widget_root, openPi)
            return views
        }
    }
}
