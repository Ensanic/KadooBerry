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

    private fun await(phase: Phase) {
        val deadline = System.nanoTime() + 3_000_000_000L
        while (session.phase != phase && System.nanoTime() < deadline) {
            shadowOf(Looper.getMainLooper()).idle()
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
}
