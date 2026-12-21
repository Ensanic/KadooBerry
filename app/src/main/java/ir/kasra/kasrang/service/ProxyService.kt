package ir.kasra.kasrang.service

import android.app.Service
import android.content.Intent
import android.os.IBinder
import ir.kasra.kasrang.KasraApp
import ir.kasra.kasrang.core.CoreManager
import ir.kasra.kasrang.data.ConnMode

class ProxyService : Service() {
    private val session = SessionService(this, ConnMode.LOCAL_PROXY, start = { server ->
        val settings = (application as KasraApp).state.settings
        CoreManager.start(this, server, settings, ConnMode.LOCAL_PROXY)
    })

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int) = session.handle(intent)

    override fun onDestroy() {
        session.destroy()
        super.onDestroy()
    }
}
