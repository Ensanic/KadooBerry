package ir.kasra.kasrang

import android.app.Service
import android.content.Intent
import android.os.Looper
import ir.kasra.kasrang.core.ConnectionController
import ir.kasra.kasrang.core.ConnectionController.session
import ir.kasra.kasrang.core.DnsController
import ir.kasra.kasrang.core.Phase
import ir.kasra.kasrang.core.Session
import ir.kasra.kasrang.data.ConnMode
import ir.kasra.kasrang.service.KasraVpnService
import ir.kasra.kasrang.service.Notifications
import ir.kasra.kasrang.service.ProxyService
import ir.kasra.kasrang.service.SessionService
import org.junit.After
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class SessionServiceTest {
    @After fun reset() { session = Session() }

    private fun await(phase: Phase, step: Long = 0) {
        val deadline = System.nanoTime() + 5_000_000_000L
        while (session.phase != phase && System.nanoTime() < deadline) {
            shadowOf(Looper.getMainLooper()).idleFor(step, java.util.concurrent.TimeUnit.MILLISECONDS)
            Thread.sleep(5)
        }
        assertEquals(phase, session.phase)
    }

    @Test fun homeWidgetShowsLocalFlagAndSessionActions() {
        val app = org.robolectric.RuntimeEnvironment.getApplication() as KasraApp
        val server = testServer("🇮🇷 Tehran")
        app.state.servers.add(server)
        app.state.select(server)
        fun widget() = ir.kasra.kasrang.service.KasraWidgetProvider.buildViews(app)
            .apply(app, android.widget.FrameLayout(app))
        val idle = widget()
        assertEquals("Tehran", idle.findViewById<android.widget.TextView>(R.id.widget_server).text)
        assertNotNull(idle.findViewById<android.widget.ImageView>(R.id.widget_flag).drawable)
        assertEquals(android.view.View.GONE, idle.findViewById<android.view.View>(R.id.widget_pause).visibility)
        session = Session(Phase.Connected, server, ConnMode.TUN, System.currentTimeMillis())
        val connected = widget()
        assertEquals("Disconnect", connected.findViewById<android.widget.Button>(R.id.widget_toggle).text)
        assertEquals("Pause 15 min", connected.findViewById<android.widget.Button>(R.id.widget_pause).text)
        session = Session(Phase.Paused, server, ConnMode.TUN)
        assertEquals("Resume", widget().findViewById<android.widget.Button>(R.id.widget_pause).text)
    }

    @Test fun widgetRespondsToSizeAndPrivacy() {
        val app = org.robolectric.RuntimeEnvironment.getApplication() as KasraApp
        val server = testServer("🇩🇪 Frankfurt")
        session = Session(Phase.Connected, server, ConnMode.TUN, System.currentTimeMillis())
        fun widget(width: Int, height: Int) =
            ir.kasra.kasrang.service.KasraWidgetProvider.buildViews(app, width, height)
                .apply(app, android.widget.FrameLayout(app))
        val compact = widget(150, 100)
        assertEquals(android.view.View.GONE, compact.findViewById<android.view.View>(R.id.widget_identity).visibility)
        val large = widget(300, 270)
        assertNotNull(large.findViewById<android.widget.ImageView>(R.id.widget_map).drawable)
        assertNotNull(large.findViewById<android.widget.ImageView>(R.id.widget_chart).drawable)
        app.changePrivacy(true)
        try {
            val hidden = widget(300, 270)
            assertEquals(android.view.View.GONE, hidden.findViewById<android.view.View>(R.id.widget_map).visibility)
            assertEquals(android.view.View.GONE, hidden.findViewById<android.view.View>(R.id.widget_flag).visibility)
            assertEquals("Privacy mode", hidden.findViewById<android.widget.TextView>(R.id.widget_server).text)
        } finally {
            app.changePrivacy(false)
        }
    }

    @Test fun vpnNotificationControls() {
        exercise(Robolectric.buildService(KasraVpnService::class.java).create().get(), ConnMode.TUN)
    }

    @Test fun localProxyNotificationControls() {
        exercise(Robolectric.buildService(ProxyService::class.java).create().get(), ConnMode.LOCAL_PROXY)
    }

    // Exercise the real service commands and notification intents without opening a tunnel.
    private fun exercise(service: Service, mode: ConnMode) {
        val app = service.application as KasraApp
        val first = testServer("Amsterdam")
        val second = testServer("Frankfurt")
        app.state.servers.addAll(listOf(first, second))
        var active: String? = null
        val handler = SessionService(service, mode, start = { active = it.id }, stop = { active = null })
        fun command(action: String, id: String) =
            ConnectionController.command(service, mode, action).putExtra(ConnectionController.SERVER_ID, id)
        fun tap(label: String) {
            val current = shadowOf(service).lastForegroundNotification
            val pending = current.actions.single { it.title == label }.actionIntent
            val intent = shadowOf(pending).savedIntent
            assertEquals(service.javaClass.name, intent.component?.className)
            handler.handle(intent)
        }
        handler.handle(command(ConnectionController.CONNECT, first.id))
        await(Phase.Connected)
        assertEquals(first.id, active)
        assertEquals(Notifications.ID_CONNECTED, shadowOf(service).lastForegroundNotificationId)
        handler.handle(command(ConnectionController.CONNECT, second.id))
        await(Phase.Connected)
        assertEquals(second.id, session.server?.id)
        assertEquals(second.id, active)
        tap("Pause")
        await(Phase.Paused)
        assertNull(active)
        handler.handle(command(ConnectionController.SELECT, first.id))
        assertEquals(first.id, session.server?.id)
        assertNull(active)
        tap("Resume")
        await(Phase.Connected)
        assertEquals(first.id, active)
        tap("Disconnect")
        await(Phase.Idle)
        assertNull(active)
        assertNull(session.server)
        assertTrue(shadowOf(service).isStoppedBySelf)
    }

    @Test fun dnsRunsAloneAndYieldsToTheVpn() {
        val service = Robolectric.buildService(KasraVpnService::class.java).create().get()
        val dns = (service.application as KasraApp).state.settings.dnsServers.first()
        var opened: String? = null
        var reachable = true
        val runner = ir.kasra.kasrang.service.DnsRunner(service,
            open = { opened = it.id }, close = { opened = null }, responds = { reachable })
        fun settle(done: () -> Boolean) {
            val deadline = System.nanoTime() + 3_000_000_000L
            while (!done() && System.nanoTime() < deadline) {
                shadowOf(Looper.getMainLooper()).idle()
                Thread.sleep(5)
            }
            assertTrue(done())
        }
        runner.start(dns.id)
        assertEquals("DNS without VPN", shadowOf(shadowOf(service).lastForegroundNotification).contentTitle)
        settle { DnsController.session?.connected == true }
        assertEquals(dns.id, opened)
        // The VPN takes the service over, so it must keep running.
        runner.release()
        settle { opened == null }
        assertNull(DnsController.session)
        assertFalse(shadowOf(service).isStoppedBySelf)

        reachable = false
        runner.start(dns.id)
        settle { DnsController.session == null }
        assertNull(opened)
        assertTrue(DnsController.error!!.contains("did not answer"))
        assertTrue(shadowOf(service).isStoppedBySelf)
    }

    @Test fun failedStartClearsActiveServer() {
        val service = Robolectric.buildService(ProxyService::class.java).create().get()
        val app = service.application as KasraApp
        app.state.servers.add(testServer("Offline"))
        val handler = SessionService(service, ConnMode.LOCAL_PROXY, start = { error("Unavailable") }, stop = {})
        handler.handle(Intent().setAction(ConnectionController.CONNECT))
        await(Phase.Failed)
        assertNull(session.server)
        assertFalse(session.active)
        assertTrue(shadowOf(service).isStoppedBySelf)
    }

    /** A VPN whose core can be made to stop or to refuse starting. */
    private inner class Lab {
        val service: Service = Robolectric.buildService(KasraVpnService::class.java).create().get()
        val state = (service.application as KasraApp).state
        val holds = mutableListOf<Boolean>()
        @Volatile var running = false
        @Volatile var works = true
        val handler = SessionService(service, ConnMode.TUN,
            start = { check(works) { "Unavailable" }; running = true },
            stop = { hold -> synchronized(holds) { holds += hold }; running = false },
            running = { running }, responds = { works })

        fun connect() {
            handler.handle(ConnectionController.command(service, ConnMode.TUN, ConnectionController.CONNECT))
        }
        fun lastHold() = synchronized(holds) { holds.last() }
        fun settle() = kotlinx.coroutines.runBlocking {
            kotlinx.coroutines.withContext(SessionService.worker) {}
        }
    }

    @Test fun lostConnectionHoldsTrafficAndComesBack() {
        val lab = Lab()
        lab.state.servers.add(testServer("Amsterdam"))
        lab.state.settings.updateKillSwitch(true)
        lab.connect()
        await(Phase.Connected)
        lab.works = false
        lab.running = false
        await(Phase.Reconnecting, 200)
        // Several attempts fail first, and none of them may let traffic out.
        synchronized(lab.holds) { lab.holds.clear() }
        val deadline = System.nanoTime() + 5_000_000_000L
        while (synchronized(lab.holds) { lab.holds.size } < 4 && System.nanoTime() < deadline) {
            shadowOf(Looper.getMainLooper()).idleFor(500, java.util.concurrent.TimeUnit.MILLISECONDS)
            Thread.sleep(5)
        }
        synchronized(lab.holds) { assertTrue(lab.holds.size >= 4 && lab.holds.all { it }) }
        lab.works = true
        await(Phase.Connected, 500)
        assertEquals("Amsterdam", session.server?.name)
        lab.handler.disconnect()
        await(Phase.Idle)
        assertFalse(lab.lastHold())
    }

    @Test fun killSwitchBlocksWithoutAutoReconnectUntilDisconnected() {
        val lab = Lab()
        lab.state.servers.add(testServer("Amsterdam"))
        lab.state.settings.updateKillSwitch(true)
        lab.state.settings.updateAutoReconnect(false)
        lab.connect()
        await(Phase.Connected)
        lab.running = false
        await(Phase.Blocked, 200)
        lab.settle()
        assertTrue(lab.lastHold())
        assertFalse(shadowOf(lab.service).isStoppedBySelf)
        lab.handler.disconnect()
        await(Phase.Idle)
        assertFalse(lab.lastHold())
    }

    @Test fun withoutKillSwitchALostConnectionLetsGo() {
        val lab = Lab()
        lab.state.servers.add(testServer("Amsterdam"))
        lab.state.settings.updateKillSwitch(false)
        lab.state.settings.updateAutoReconnect(false)
        lab.connect()
        await(Phase.Connected)
        lab.running = false
        await(Phase.Failed, 200)
        lab.settle()
        assertFalse(lab.lastHold())
        assertTrue(shadowOf(lab.service).isStoppedBySelf)
    }

    @Test fun autoReconnectMovesToAnotherServerWithFailover() {
        val lab = Lab()
        lab.state.servers.addAll(listOf(testServer("Amsterdam"), testServer("Frankfurt")))
        lab.state.select(lab.state.servers.first())
        lab.state.settings.updateAutoFailover(true)
        lab.connect()
        await(Phase.Connected)
        lab.works = false
        lab.running = false
        await(Phase.Reconnecting, 200)
        val deadline = System.nanoTime() + 5_000_000_000L
        while (session.server?.name != "Frankfurt" && System.nanoTime() < deadline) {
            shadowOf(Looper.getMainLooper()).idleFor(500, java.util.concurrent.TimeUnit.MILLISECONDS)
            Thread.sleep(5)
        }
        assertEquals("Frankfurt", session.server?.name)
        lab.works = true
        await(Phase.Connected, 500)
        assertEquals("Frankfurt", session.server?.name)
        lab.handler.disconnect()
        await(Phase.Idle)
    }
}
