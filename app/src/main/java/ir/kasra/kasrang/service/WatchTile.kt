package ir.kasra.kasrang.service

import androidx.concurrent.futures.CallbackToFutureAdapter
import androidx.wear.protolayout.ActionBuilders
import androidx.wear.protolayout.LayoutElementBuilders
import androidx.wear.protolayout.ModifiersBuilders
import androidx.wear.protolayout.ResourceBuilders
import androidx.wear.protolayout.TimelineBuilders
import androidx.wear.protolayout.DimensionBuilders.dp
import androidx.wear.tiles.RequestBuilders
import androidx.wear.tiles.TileBuilders
import androidx.wear.tiles.TileService
import com.google.common.util.concurrent.ListenableFuture
import ir.kasra.kasrang.MainActivity
import ir.kasra.kasrang.KasraApp
import ir.kasra.kasrang.core.ConnectionController
import ir.kasra.kasrang.core.Language.tr

class WatchTile : TileService() {
    private fun <T> ready(value: T): ListenableFuture<T> =
        CallbackToFutureAdapter.getFuture { it.set(value); "KadooBerry tile" }

    override fun onTileResourcesRequest(requestParams: RequestBuilders.ResourcesRequest) =
        ready(ResourceBuilders.Resources.Builder().setVersion("1").build())

    override fun onTileRequest(requestParams: RequestBuilders.TileRequest): ListenableFuture<TileBuilders.Tile> {
        val app = application as KasraApp
        val session = ConnectionController.session
        val linked = Peer.node.isNotEmpty() && !app.privacy && !app.state.settings.appLock
        val key = requestParams.currentState.lastClickableId
        // Only act on the currently rendered action once, even when the tile is reloaded.
        val prefs = getSharedPreferences("watchTile", MODE_PRIVATE)
        if (key.isNotEmpty() && (key == prefs.getString("key", "") || key == prefs.getString("peer", "")) && !app.state.settings.appLock && !app.privacy) {
            prefs.edit().remove("key").remove("peer").apply()
            runCatching {
                if (key.startsWith("peer") && linked) Peer.toggle(app)
                if (key.startsWith("stop") && session.active) ConnectionController.control(app,ConnectionController.DISCONNECT)
                if (key.startsWith("start") && !session.active) ConnectionController.connectLast(app)
            }
        }
        val root = LayoutElementBuilders.Column.Builder()
        val launch = ActionBuilders.LaunchAction.Builder().setAndroidActivity(
            ActionBuilders.AndroidActivity.Builder().setPackageName(packageName).setClassName(MainActivity::class.java.name).build()).build()
        val unique = java.util.UUID.randomUUID().toString()
        fun row(text: String, id: String) {
            val click = ModifiersBuilders.Clickable.Builder().setId(id)
            if (id=="open") click.setOnClick(launch) else click.setOnClick(ActionBuilders.LoadAction.Builder().build())
            val mod=ModifiersBuilders.Modifiers.Builder().setClickable(click.build())
                .setPadding(ModifiersBuilders.Padding.Builder().setAll(dp(10f)).build()).build()
            root.addContent(LayoutElementBuilders.Text.Builder().setText(text).setModifiers(mod).build())
        }
        row("KadooBerry", "open")
        val local = (if (session.active) "stop" else "start") + unique
        prefs.edit().putString("key",local).putString("peer","peer"+unique).apply()
        val allow = !app.state.settings.appLock && !app.privacy && app.state.selected()!=null && !session.busy
        row(tr("Watch")+" · "+tr(session.phase.title), if (allow) local else "open")
        if (linked) {
            row(tr("Phone")+" · "+tr(Peer.phase?.title ?: "Refresh"), "peer"+unique)
        }
        return ready(TileBuilders.Tile.Builder().setResourcesVersion("1")
            .setTileTimeline(TimelineBuilders.Timeline.fromLayoutElement(root.build())).build())
    }
}
