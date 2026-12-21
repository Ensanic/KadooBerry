package ir.kasra.kasrang.service

import android.app.PendingIntent
import android.content.Intent
import android.os.Build
import android.service.quicksettings.Tile
import android.service.quicksettings.TileService
import ir.kasra.kasrang.MainActivity
import ir.kasra.kasrang.core.ConnectionController
import ir.kasra.kasrang.core.CoreManager

class KasraTileService : TileService() {

    override fun onStartListening() {
        super.onStartListening()
        updateTile()
    }

    override fun onClick() {
        super.onClick()
        if (CoreManager.running) {
            ConnectionController.disconnect(this)
        } else {
            val prepare = ConnectionController.connectLast(this)
            if (prepare != null) {
                // VPN permission needed: open the app.
                val intent = Intent(this, MainActivity::class.java)
                    .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                if (Build.VERSION.SDK_INT >= 34) {
                    startActivityAndCollapse(
                        PendingIntent.getActivity(this, 0, intent, PendingIntent.FLAG_IMMUTABLE)
                    )
                } else {
                    @Suppress("DEPRECATION")
                    startActivityAndCollapse(intent)
                }
            }
        }
        updateTile()
    }

    private fun updateTile() {
        val tile = qsTile ?: return
        tile.state = if (CoreManager.running) Tile.STATE_ACTIVE else Tile.STATE_INACTIVE
        tile.label = "KasraNG"
        if (Build.VERSION.SDK_INT >= 29) {
            tile.subtitle = if (CoreManager.running)
                CoreManager.connectedServer?.name ?: "Connected" else "Disconnected"
        }
        tile.updateTile()
    }
}
