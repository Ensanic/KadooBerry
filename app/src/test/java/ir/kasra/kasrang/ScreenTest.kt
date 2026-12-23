package ir.kasra.kasrang

import android.content.ClipData
import android.content.ClipboardManager
import android.graphics.Bitmap
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import ir.kasra.kasrang.core.ConnectionController
import ir.kasra.kasrang.core.Phase
import ir.kasra.kasrang.core.Session
import ir.kasra.kasrang.data.ConnMode
import ir.kasra.kasrang.data.ServerConfig
import ir.kasra.kasrang.data.Subscription
import ir.kasra.kasrang.data.SubscriptionUsage
import ir.kasra.kasrang.data.ThemeMode
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import java.io.File

@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], qualifiers = "w390dp-h844dp-night-xhdpi")
class ScreenTest {
    @get:Rule val compose = createAndroidComposeRule<MainActivity>()

    private fun capture(name: String) {
        val file = File("build/screenshots/$name.png")
        file.parentFile?.mkdirs()
        val bitmap = compose.runOnIdle {
            val view = compose.activity.window.decorView
            Bitmap.createBitmap(view.width, view.height, Bitmap.Config.ARGB_8888).also {
                view.draw(android.graphics.Canvas(it))
            }
        }
        file.outputStream().use { bitmap.compress(Bitmap.CompressFormat.PNG, 100, it) }
    }

    private val state get() = (compose.activity.application as KasraApp).state
    private val first = testServer("Amsterdam")
    private val second = testServer("Frankfurt")

    @After fun reset() {
        ConnectionController.session = Session()
        ir.kasra.kasrang.core.LogBus.privateSession = false
    }

    @Test fun guideCanBeSkippedAndHomeCanBeReset() {
        compose.onNodeWithText("Next").performClick()
        compose.onNodeWithText("Skip").performClick()
        compose.onNodeWithText("Skip").assertDoesNotExist()
        compose.onNodeWithText("Home").performClick()
        compose.onNodeWithContentDescription("Customize home").performClick()
        compose.onNodeWithText("Focus").performClick()
        compose.onNodeWithText("Preview").performScrollTo().performClick()
        compose.onNodeWithText("Back to editor").performClick()
        compose.onNodeWithText("Reset to default").performScrollTo().performClick()
        compose.onNodeWithText("Save").performScrollTo().performClick()
        compose.onNodeWithText("Customize home").assertDoesNotExist()
        compose.waitUntil(5000) { compose.onAllNodesWithText("3D").fetchSemanticsNodes().isNotEmpty() }
    }

    @Test fun globeAndPrivateDashboard() {
        compose.runOnIdle {
            state.servers.add(first)
            state.select(first)
        }
        compose.waitUntil(5000) { compose.onAllNodesWithText("3D").fetchSemanticsNodes().isNotEmpty() }
        compose.onNodeWithText("3D").performClick()
        compose.onNodeWithContentDescription("Rotate globe").performTouchInput { swipeLeft() }
        capture("globe")
        compose.onNodeWithContentDescription("Privacy mode").performClick()
        compose.onNodeWithText("Amsterdam").assertDoesNotExist()
        compose.onNodeWithText("Servers").assertDoesNotExist()
        compose.onNodeWithContentDescription("Rotate globe").assertDoesNotExist()
        compose.onNodeWithText("Exit privacy mode").performClick()
        compose.onNodeWithText("2D").performClick()
        compose.onNodeWithText("Servers").assertExists()
    }

    @Test fun offlineCityIndex() {
        val assets = compose.activity.assets
        fun place(ip: String) = ir.kasra.kasrang.ui.lookupPlace(assets,
            ir.kasra.kasrang.core.PublicIp(java.net.InetAddress.getByName(ip), null))
        assertEquals("South Brisbane", place("1.0.0.1")?.city)
        assertEquals("CN", place("1.0.1.0")?.code)
        assertEquals(null, place("127.0.0.1"))
        org.junit.Assert.assertNotNull(place("2606:4700:4700::1111"))
        // The last address of one range and the first of the next.
        assertEquals("Lyss", place("83.219.114.255")?.city)
        assertEquals("Bern", place("83.219.115.0")?.city)
        assertEquals("Ashburn", place("2600:3aa:d2ff:ffff:ffff:ffff:ffff:ffff")?.city)
        val newark = place("2600:3aa:d300::")
        assertEquals("Newark", newark?.city)
        assertEquals(androidx.compose.ui.geometry.Offset(-74.17f, 40.74f), newark?.point)
    }

    @Test fun home() {
        compose.onNodeWithText("Disconnected").assertIsDisplayed()
        capture("home")
        compose.runOnIdle { state.settings.updateTheme(ThemeMode.LIGHT) }
        capture("light")
        compose.onNodeWithText("Import server").performClick()
        compose.onNodeWithText("Import servers").assertIsDisplayed()
        compose.onNodeWithContentDescription("Close").performClick()
        compose.onNodeWithText("Servers").performClick()
        compose.onNodeWithText("No servers yet").assertIsDisplayed()
        compose.onNodeWithText("Split").performClick()
        compose.onNodeWithText("Split tunneling").assertIsDisplayed()
        capture("split")
        compose.onNodeWithText("IP ranges").performClick()
        compose.waitUntil(5000) {
            compose.onAllNodesWithText("Loading countries…").fetchSemanticsNodes().isEmpty()
        }
        compose.onAllNodes(hasSetTextAction())[1].performTextInput("Germany")
        compose.onAllNodesWithText("Germany")[1].performScrollTo().performClick().assertIsOn()
        compose.runOnIdle { assertEquals(setOf("DE"), state.settings.directCountries) }
        capture("ip-ranges")
        compose.onNodeWithText("Settings").performClick()
        compose.onNodeWithText("Appearance").assertIsDisplayed()
        capture("settings")
        compose.onNodeWithContentDescription("Open log").performClick()
        compose.onNodeWithText("Log").assertIsDisplayed()
        compose.onNodeWithContentDescription("Back").performClick()
        compose.onNodeWithText("Appearance").assertIsDisplayed()
    }

    @Test fun addsProxyByHand() {
        // Robolectric has no Android Keystore.
        compose.runOnIdle { state.settings.updateEncryptServers(false) }
        compose.onNodeWithText("Import server").performClick()
        compose.onNodeWithText("Manual proxy").performClick()
        compose.onNodeWithText("HTTP").performClick()
        val fields = compose.onAllNodes(hasSetTextAction())
        listOf("Office", "192.0.2.1", "8080", "user", "p@ss:+w").forEachIndexed { index, text ->
            fields[index].performScrollTo().performTextInput(text)
        }
        capture("manual-proxy")
        compose.onNodeWithText("Import").performScrollTo().performClick()
        // The screen closes only after the import has finished and reported its result.
        compose.waitUntil(5000) { compose.onAllNodesWithText("Import servers").fetchSemanticsNodes().isEmpty() }
        compose.runOnIdle {
            val server = state.servers.single()
            assertEquals(listOf("Office", "HTTP", "192.0.2.1", 8080),
                listOf(server.name, server.protocol, server.address, server.port))
            assertEquals("user" to "p@ss:+w", ir.kasra.kasrang.core.ServerTools.accountOf(server))
        }
    }

    @Test fun subscriptionsShowUsageAndSortByPing() {
        val day = 86_400_000L
        val gb = 1L shl 30
        val now = System.currentTimeMillis()
        compose.runOnIdle {
            state.servers.addAll(listOf(first, second, testServer("Helsinki")))
            first.pingError = true
            second.pingMs = 80
            state.subscriptions.add(Subscription("Pro", "https://example.com/sub/a", now,
                SubscriptionUsage(46 * gb, 50 * gb, now + 2 * day + 120_000)))
            state.subscriptions.add(Subscription("Family", "https://example.com/sub/b", now,
                SubscriptionUsage(12 * gb, 100 * gb, now + 23 * day + 1000)))
        }
        compose.onNodeWithText("2d 0h left · 4.0 GB left of 50.0 GB").assertIsDisplayed()
        capture("subscription-warning")
        compose.onNodeWithText("Pro").performClick()
        compose.onNodeWithText("88.0 GB left of 100.0 GB").assertIsDisplayed()
        compose.onNodeWithText("Sort by ping").performScrollTo().performClick()
        fun top(name: String) = compose.onNodeWithText(name).fetchSemanticsNode().positionInRoot.y
        assertTrue(top("Frankfurt") < top("Helsinki"))
        assertTrue(top("Helsinki") < top("Amsterdam"))
        capture("subscriptions")
    }

    @Test fun offersCopiedConfiguration() {
        compose.runOnIdle {
            state.settings.updateEncryptServers(false)
            compose.activity.getSystemService(ClipboardManager::class.java)
                .setPrimaryClip(ClipData.newPlainText("", "socks5://192.0.2.1:1080#Copied"))
            compose.activity.onWindowFocusChanged(true)
        }
        compose.waitUntil(5000) { compose.onAllNodesWithText("Server link copied").fetchSemanticsNodes().isNotEmpty() }
        capture("copied")
        compose.onNodeWithText("Import now").performClick()
        compose.waitUntil(5000) { compose.onAllNodesWithText("Import now").fetchSemanticsNodes().isEmpty() }
        compose.runOnIdle { assertEquals("Copied", state.servers.single().name) }
    }

    @Test fun scannerWorksWithoutCameraAccess() {
        compose.onNodeWithText("Import server").performClick()
        compose.onNodeWithText("Scan QR code").performClick()
        compose.onNodeWithText("Choose a picture").assertIsDisplayed()
        capture("scanner")
        compose.onNodeWithContentDescription("Close").performClick()
        compose.onNodeWithText("Import servers").assertIsDisplayed()
    }

    @Test fun about() {
        compose.onNodeWithText("Settings").performClick()
        compose.onNodeWithContentDescription("About KadooBerry").performClick()
        compose.onNodeWithText("Developer · Kasra-Borjloo").assertIsDisplayed()
        compose.onNodeWithText("Developer · Sadra-Khosravi").assertIsDisplayed()
        for (garbled in listOf("â", "Â")) {
            compose.onAllNodesWithText(garbled, substring = true).assertCountEquals(0)
        }
        capture("about")
    }

    @Test fun addressAndLogFilters() {
        compose.onNodeWithText("Your IP address").performScrollTo().assertIsDisplayed()
        compose.onNodeWithText("Leak test").assertDoesNotExist()
        compose.runOnIdle {
            ir.kasra.kasrang.core.LogBus.clear()
            ir.kasra.kasrang.core.LogBus.add("Started Amsterdam")
            ir.kasra.kasrang.core.LogBus.core("[Error] transport: connection refused")
        }
        compose.onNodeWithContentDescription("Open log").performClick()
        compose.onNodeWithText("Log").performClick()
        compose.waitUntil(5000) {
            compose.onAllNodesWithText("Started Amsterdam", substring = true).fetchSemanticsNodes().isNotEmpty()
        }
        capture("log")
        compose.onNodeWithText("Errors").performClick()
        compose.onNodeWithText("Started Amsterdam", substring = true).assertDoesNotExist()
        compose.onNodeWithText("connection refused", substring = true).assertIsDisplayed()
        compose.onNodeWithText("Xray").performClick()
        compose.onNodeWithText("No entries match these filters").assertIsDisplayed()
    }

    @Test fun appearanceAndSettingsGroups() {
        compose.onNodeWithText("Settings").performClick()
        compose.onNodeWithText("Accent color").assertDoesNotExist()
        compose.onNodeWithText("Dark").performClick().assertIsSelected()
        capture("settings-dark")
        compose.onAllNodesWithText("System")[0].performClick().assertIsSelected()
        compose.onNodeWithText("Light").performClick().assertIsSelected()
        compose.onNodeWithText("Start & stop").performClick()
        compose.onNodeWithText("15 min").performClick()
        compose.runOnIdle { assertEquals(15, state.settings.timerMinutes) }
        compose.onNodeWithText("Stop after 15 min", substring = true).assertIsDisplayed()
        compose.onNodeWithText("Start & stop").performClick()
        compose.onNodeWithText("Disconnect timer").assertDoesNotExist()
        compose.onNodeWithText("Proxy access").performScrollTo().performClick()
        compose.onNodeWithText("Share TUN proxy on LAN").assertDoesNotExist()
        compose.onNodeWithText("Proxy in TUN mode").performScrollTo().performClick()
        compose.onNodeWithText("Share TUN proxy on LAN").performScrollTo().assertIsOff().performClick()
        compose.onNodeWithText("Share in Local proxy mode").performScrollTo().assertIsOff()
        compose.onNodeWithText("Proxy in TUN mode").performScrollTo().performClick()
        compose.runOnIdle { assertEquals(false, state.settings.tunLan) }
        compose.onNodeWithText("Proxy access").performScrollTo().performClick()
        for ((title, control) in listOf(
            "Data & automation" to "Ultra Low Usage",
            "Android controls" to "Quick Settings",
            "DNS & network" to "DNS server",
            "Latency tests" to "HTTPS request",
            "Backups & security" to "Save backup"
        )) {
            compose.onNodeWithText(title).performScrollTo().performClick()
            compose.onNodeWithText(control).performScrollTo().assertIsDisplayed()
            compose.onNodeWithText(title).performScrollTo().performClick()
        }
    }

    @Test fun dnsServersCanBeAddedAndEdited() {
        compose.onNodeWithText("DNS").performClick()
        compose.onNodeWithText("DNS is off").assertIsDisplayed()
        compose.onNodeWithContentDescription("Add DNS").performClick()
        val fields = { index: Int -> compose.onAllNodes(hasSetTextAction() and hasAnyAncestor(isDialog()))[index] }
        fields(0).performTextInput("Router")
        fields(1).performTextInput("router.lan")
        compose.onNodeWithText("Save DNS").performClick()
        compose.onNodeWithText("Enter an IPv4", substring = true).assertIsDisplayed()
        fields(1).performTextReplacement("192.168.1.1")
        compose.onNodeWithText("Save DNS").performClick()
        compose.runOnIdle { assertEquals("192.168.1.1", state.settings.dnsServers.last().address) }
        compose.onNodeWithText("Without VPN only").performScrollTo().assertIsDisplayed()
        capture("dns")
        compose.onNodeWithContentDescription("Edit Router").performScrollTo().performClick()
        fields(0).performTextReplacement("Office")
        compose.onNodeWithText("Save DNS").performClick()
        compose.runOnIdle {
            assertEquals("Office", state.settings.dnsServers.last().name)
            // A private DNS cannot join a live TUN session, so the app offers to leave the VPN.
            state.servers.add(first)
            ConnectionController.session = Session(Phase.Connected, first, ConnMode.TUN, System.currentTimeMillis())
        }
        compose.onNodeWithText("Cloudflare inside the VPN").performScrollTo().assertIsDisplayed()
        compose.onAllNodesWithText("Connect").onLast().performScrollTo().performClick()
        compose.waitUntil(5000) {
            compose.onAllNodesWithText("Can’t run with the VPN").fetchSemanticsNodes().isNotEmpty()
        }
        compose.onNodeWithText("Disconnect VPN and use DNS").assertIsDisplayed()
    }

    @Test fun profileBudgetAndRoutePreview() {
        compose.runOnIdle {
            state.servers.add(first)
            state.select(first)
            state.settings.updateDirectNetworks(setOf("198.51.100.0/24"))
        }
        compose.onNodeWithContentDescription("Connection profiles").performClick()
        compose.onNodeWithText("Gaming").performClick()
        compose.onNodeWithText("Back to profiles").performClick()
        compose.onNodeWithContentDescription("Close").performClick()
        compose.onNodeWithText("Servers").performClick()
        compose.onNodeWithContentDescription("Manage Amsterdam").performClick()
        compose.onNodeWithText("Data budget").performClick()
        compose.onNodeWithText("Save budget").performScrollTo().performClick()
        compose.runOnIdle { assertEquals(104857600L, state.features.budgets().getValue(first.id).limitBytes) }
        compose.onNodeWithText("Split").performClick()
        compose.onNodeWithContentDescription("Test route").performClick()
        compose.onNode(hasSetTextAction() and hasAnyAncestor(isDialog())).performTextInput("198.51.100.25")
        compose.onNodeWithText("Test route").performClick()
        compose.onNodeWithText("Direct").assertIsDisplayed()
    }

    @Test fun selectionAndSessionChangesRenderWithoutLeavingTheScreen() {
        compose.runOnIdle {
            state.settings.updateTheme(ThemeMode.LIGHT)
            state.settings.updateMode(ConnMode.LOCAL_PROXY)
            state.servers.addAll(listOf(first, second))
            state.select(first)
        }
        compose.onNodeWithText("Servers").performClick()
        compose.onNodeWithText("Amsterdam").assertIsSelected()
        compose.onNodeWithText("Frankfurt").performClick().assertIsSelected()
        compose.onNodeWithText("Amsterdam").assertIsNotSelected()
        compose.runOnIdle { second.pingMs = 42 }
        compose.onNodeWithText("42 ms").assertIsDisplayed()
        capture("servers")
        compose.onNodeWithText("Home").performClick()
        compose.onNodeWithText("Frankfurt").assertIsDisplayed()
        compose.onNodeWithText("Connect").performClick()
        compose.onNodeWithText("Connecting").assertIsDisplayed()
        compose.runOnIdle {
            val now = System.currentTimeMillis()
            repeat(31) { i ->
                state.features.trafficHistory.push(ir.kasra.kasrang.core.TrafficPoint(
                    now - (30 - i) * 2000L, 4000L + (i % 5) * 2000L, 42000L + (i * 13 % 31) * 2800L,
                    i * 12000L, i * 180000L
                ))
            }
            ConnectionController.session = Session(Phase.Connected, second, ConnMode.LOCAL_PROXY, now)
        }
        compose.onNodeWithText("Connected").assertIsDisplayed()
        compose.onNodeWithText("Pause").assertIsDisplayed()
        capture("connected")
        // Publish a new sample without leaving the screen or changing connection state.
        compose.runOnIdle {
            state.features.trafficHistory.push(ir.kasra.kasrang.core.TrafficPoint(
                System.currentTimeMillis(), 8192, 262144, 368192, 5662144
            ))
        }
        compose.waitUntil(2000) {
            compose.onAllNodesWithText("256.0 KB/s").fetchSemanticsNodes().isNotEmpty()
        }
        compose.onNodeWithText("256.0 KB/s").performScrollTo().assertIsDisplayed()
        compose.onNodeWithText("8.0 KB/s").performScrollTo().assertIsDisplayed()
        compose.onNodeWithText("Servers").performClick()
        compose.onNodeWithText("Amsterdam").performClick().assertIsSelected()
        compose.runOnIdle {
            assertEquals(Phase.Switching, ConnectionController.session.phase)
            assertEquals(first.id, state.settings.selectedServerId)
        }
        compose.onNodeWithText("Home").performClick()
        compose.onNodeWithText("Switching server").assertIsDisplayed()
        compose.runOnIdle { ConnectionController.session = Session(Phase.Paused, first, ConnMode.LOCAL_PROXY) }
        compose.onNodeWithText("Resume").assertIsDisplayed()
        compose.runOnIdle { ConnectionController.session = Session(Phase.Failed) }
        compose.onNodeWithText("Try again").assertIsDisplayed()
    }

    @Test fun testsAreInOnePlace() {
        compose.onNodeWithText("Skip").performClick()
        compose.onNodeWithText("Tests").performClick()
        compose.onNodeWithText("Leak test").assertIsNotEnabled()
        compose.onNodeWithText("Network path").assertIsEnabled()
        capture("tests-off")
        compose.runOnIdle {
            ConnectionController.session = Session(Phase.Connected, first, ConnMode.TUN, System.currentTimeMillis())
        }
        capture("tests")
        for (name in listOf("Leak test", "Connection test", "Speed test")) {
            compose.onNodeWithText(name).performClick()
            compose.onNodeWithText("Start test").assertIsDisplayed()
            compose.onNodeWithContentDescription("Close").performClick()
        }
        compose.onNodeWithText("Home").performClick()
        compose.onNodeWithText("VPN bridge").performScrollTo()
        capture("mode")
    }

    @Test fun serverMenuKeepsLessCommonActions() {
        compose.runOnIdle { state.servers.addAll(listOf(first, second)); first.pingError = true }
        compose.onNodeWithText("Servers").performClick()
        compose.onNodeWithText("Find fastest").assertIsEnabled()
        compose.onNodeWithContentDescription("Manage Amsterdam").performClick()
        compose.onNodeWithText("Add to favorites").performClick()
        compose.onNodeWithContentDescription("Unfavorite Amsterdam").assertIsDisplayed()
        capture("servers-favorite")
        compose.onNodeWithContentDescription("More actions").performClick()
        compose.onNodeWithText("Connect to first reply").assertIsDisplayed()
        compose.onNodeWithText("Clean up failed servers").assertIsDisplayed()
        compose.onNodeWithText("Chain Tunnel").performClick()
        compose.onNodeWithText("Choose at least two compatible servers.").assertIsDisplayed()
    }

    @Test fun connectionProtectionAndItsStates() {
        compose.runOnIdle {
            state.servers.add(first)
            state.select(first)
        }
        compose.onNodeWithText("Settings").performClick()
        compose.onNodeWithText("Connection protection").performScrollTo().performClick()
        compose.onNodeWithText("Auto Reconnect").performScrollTo().assertIsOn()
        compose.onNodeWithText("Kill Switch").performScrollTo().assertIsOff().performClick().assertIsOn()
        capture("protection")
        compose.onNodeWithText("Home").performClick()
        compose.runOnIdle { ConnectionController.session = Session(Phase.Reconnecting, first, ConnMode.TUN) }
        compose.onNodeWithText("Reconnecting").assertIsDisplayed()
        capture("reconnecting")
        compose.runOnIdle { ConnectionController.session = Session(Phase.Blocked, first, ConnMode.TUN) }
        compose.onNodeWithText("Traffic blocked").assertIsDisplayed()
        compose.onNodeWithText("Disconnect").assertIsDisplayed()
        capture("blocked")
    }

    @Test fun appLockHidesTheAppUntilConfirmed() {
        val keyguard = org.robolectric.Shadows.shadowOf(
            compose.activity.getSystemService(android.app.KeyguardManager::class.java))
        compose.runOnIdle {
            keyguard.setIsDeviceSecure(true)
            state.settings.updateAppLock(true)
            ir.kasra.kasrang.ui.AppLockState.unlocked = false
        }
        compose.activityRule.scenario.recreate()
        compose.onNodeWithText("KadooBerry is locked").assertIsDisplayed()
        compose.onNodeWithText("Settings").assertDoesNotExist()
        capture("locked")
        compose.runOnIdle { ir.kasra.kasrang.ui.AppLockState.unlocked = true }
        compose.onNodeWithText("KadooBerry is locked").assertDoesNotExist()
        compose.onNodeWithText("Settings").assertIsDisplayed()
    }

    @Test
    @Config(qualifiers = "w320dp-h568dp-notnight-xhdpi")
    fun smallScreenScrolls() {
        compose.onNodeWithText("Local proxy").performScrollTo().performClick()
        compose.onNodeWithText("Local proxy").assertIsSelected()
        compose.onNodeWithText("Settings").performClick()
        compose.onNodeWithText("Appearance").assertIsDisplayed()
        capture("compact")
    }
}

internal fun testServer(name: String) = ServerConfig(
    name = name, protocol = "VLESS", address = "example.invalid", port = 443,
    summary = "", outboundJson = "{}",
)
