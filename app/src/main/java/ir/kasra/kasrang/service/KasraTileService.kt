package ir.kasra.kasrang.service

import androidx.core.service.quicksettings.PendingIntentActivityWrapper
import androidx.core.service.quicksettings.TileServiceCompat
import android.content.Intent
import android.os.Build
import android.service.quicksettings.Tile
import android.service.quicksettings.TileService
import ir.kasra.kasrang.MainActivity
import ir.kasra.kasrang.core.ConnectionController
import ir.kasra.kasrang.core.Language
import ir.kasra.kasrang.core.Phase

class KasraTileService : TileService() {

    override fun onStartListening() {
        super.onStartListening()
        updateTile()
    }

    override fun onClick() {
        super.onClick()
        val session = ConnectionController.session
        if (session.busy) return
        if (session.phase == Phase.Paused) {
            ConnectionController.control(this, ConnectionController.RESUME)
        } else if (session.active) {
            ConnectionController.control(this, ConnectionController.DISCONNECT)
        } else {
            val prepare = ConnectionController.connectLast(this)
            if (prepare != null) {
                // VPN permission needed: open the app.
                val intent = Intent(this, MainActivity::class.java)
                    .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                TileServiceCompat.startActivityAndCollapse(
                    this, PendingIntentActivityWrapper(this, 0, intent, 0, false),
                )
            }
        }
        updateTile()
    }

    private fun updateTile() {
        val tile = qsTile ?: return
        val session = ConnectionController.session
        tile.state = when {
            session.busy -> Tile.STATE_UNAVAILABLE
            session.phase == Phase.Connected -> Tile.STATE_ACTIVE
            else -> Tile.STATE_INACTIVE
        }
        tile.label = Language.tr("KadooBerry")
        tile.icon = android.graphics.drawable.Icon.createWithResource(this, Language.icon)
        if (Build.VERSION.SDK_INT >= 29) {
            tile.subtitle = if (session.phase == Phase.Connected && !(application as ir.kasra.kasrang.KasraApp).privacy)
                session.server?.name else Language.tr(session.phase.title)
        }
        tile.updateTile()
    }
}
