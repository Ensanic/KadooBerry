package ir.kasra.kasrang

import android.graphics.Bitmap
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import ir.kasra.kasrang.core.Book
import ir.kasra.kasrang.core.ConnectionController
import ir.kasra.kasrang.core.Language
import ir.kasra.kasrang.core.Phase
import ir.kasra.kasrang.core.Session
import ir.kasra.kasrang.core.TrafficPoint
import ir.kasra.kasrang.data.AppLanguage
import ir.kasra.kasrang.data.ConnMode
import ir.kasra.kasrang.data.Subscription
import ir.kasra.kasrang.data.SubscriptionUsage
import ir.kasra.kasrang.data.ThemeMode
import org.json.JSONObject
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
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
class LanguageTest {
    @get:Rule val compose = createAndroidComposeRule<MainActivity>()

    private val app get() = compose.activity.application as KasraApp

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

    @After fun reset() {
        ConnectionController.session = Session()
        compose.runOnUiThread { app.applyLanguage(AppLanguage.EN) }
    }

    @Test fun wordingRules() {
        val book = Book(JSONObject(mapOf(
            "Connect" to "اتصال", "Paused" to "توقف", "{n} servers" to "{n} سرور",
            "{x} of {y}" to "{x} از {y}", "{n} of {m} connections" to "{n} از {m} اتصال",
            "Help: {t}" to "راهنما: {t}", "Latency {x}" to "پینگ {x}",
        )))
        assertEquals("اتصال", book.translate(" Connect\n"))
        assertEquals("۱۲ سرور", book.translate("12 servers"))
        assertEquals("راهنما: اتصال", book.translate("Help: Connect"))
        assertEquals("توقف · ۳ سرور · Berlin", book.translate("Paused · 3 servers · Berlin"))
        assertEquals("the specific wording wins", "۳ از ۴ اتصال", book.translate("3 of 4 connections"))
        assertEquals("readings stay left to right", "پینگ \u206648 ms\u2069", book.translate("Latency 48 ms"))
        assertEquals("a \$1 name", book.translate("a \$1 name"))
    }

    @Test fun switchesToPersianAndBack() {
        compose.onNodeWithText("Settings").performClick()
        compose.onNodeWithText("فارسی").performClick()
        compose.onNodeWithText("ظاهر برنامه").assertIsDisplayed()
        capture("fa-settings")
        compose.onNodeWithText("شروع و پایان اتصال").performClick()
        capture("fa-settings-open")
        val label = "راهنما: " + Language.tr("Connect on launch")
        compose.onNodeWithContentDescription(label).performClick()
        compose.onNodeWithText(Language.help("Connect on launch")!!).assertExists()
        compose.runOnIdle { assertEquals(AppLanguage.FA, app.state.settings.language) }
        compose.runOnIdle { app.applyLanguage(AppLanguage.EN) }
        compose.onNodeWithText("Appearance").assertExists()
    }

    @Test fun persianScreens() {
        val servers = listOf(
            testServer("🇩🇪 Germany · Frankfurt 01").apply { pingMs = 48 },
            testServer("Connect").apply { pingMs = 260 },
            testServer("سرور خونه").apply { pingError = true },
        )
        compose.runOnIdle {
            app.applyLanguage(AppLanguage.FA)
            app.state.servers.addAll(servers)
            app.state.select(servers[0])
        }
        capture("fa-home")
        compose.onNodeWithText("سرورها").performClick()
        // A name from the user is never translated.
        compose.onNodeWithText("Connect").assertIsDisplayed()
        capture("fa-servers")
        compose.onNodeWithText("مسیریابی").performClick()
        capture("fa-split")
        compose.onNodeWithText("DNS").performClick()
        capture("fa-dns")
        compose.runOnIdle {
            app.state.settings.updateTheme(ThemeMode.LIGHT)
            val now = System.currentTimeMillis()
            repeat(31) { i ->
                app.state.features.trafficHistory.push(TrafficPoint(now - (30 - i) * 2000L,
                    4000L + (i % 5) * 2000L, 42000L + (i * 13 % 31) * 2800L, i * 12000L, i * 180000L))
            }
            ConnectionController.session = Session(Phase.Connected, servers[0], ConnMode.TUN, now)
        }
        capture("fa-dns-light")
        compose.onNodeWithText("خانه").performClick()
        compose.onNodeWithText("متصل").assertIsDisplayed()
        capture("fa-connected-light")
    }

    @Test fun persianSubscriptions() {
        val day = 86_400_000L
        val gb = 1L shl 30
        val now = System.currentTimeMillis()
        compose.runOnIdle {
            app.applyLanguage(AppLanguage.FA)
            app.state.servers.add(testServer("Berlin"))
            app.state.subscriptions.addAll(listOf(
                Subscription("Home", "https://example.com/sub/a", now, SubscriptionUsage(46 * gb, 50 * gb, now + 2 * day + 120_000)),
                Subscription("Family", "https://example.com/sub/b", now, SubscriptionUsage(12 * gb, 0, now + 30 * day))))
        }
        compose.onNodeWithText("۲ روز و ۰ ساعت مانده · \u20664.0 GB\u2069 از \u206650.0 GB\u2069 باقی مانده").assertIsDisplayed()
        capture("fa-subscription-warning")
        // The subscription is called "Home", like a screen, and keeps its name.
        compose.onNodeWithText("Home").performClick()
        compose.onNodeWithText("\u206612.0 GB\u2069 مصرف شده · حجم نامحدود").assertIsDisplayed()
        capture("fa-subscriptions")
        assertEquals("۱۱ دی ۱۴۰۵", Language.date(1_798_804_800_000))
    }

    @Test fun persianScanner() {
        compose.runOnIdle { app.applyLanguage(AppLanguage.FA) }
        compose.onNodeWithText(Language.tr("Import server")).performClick()
        capture("fa-import")
        compose.onNodeWithText("اسکن کد QR").performClick()
        compose.onNodeWithText("انتخاب عکس").assertIsDisplayed()
        capture("fa-scanner")
    }

    @Test fun persianProtection() {
        val server = testServer("Berlin")
        compose.runOnIdle {
            app.applyLanguage(AppLanguage.FA)
            app.state.servers.add(server)
            app.state.select(server)
        }
        compose.onNodeWithText("تنظیمات").performClick()
        compose.onNodeWithText(Language.tr("Connection protection")).performScrollTo().performClick()
        compose.onNodeWithText("Kill Switch").performScrollTo().performClick().assertIsOn()
        capture("fa-protection")
        compose.onNodeWithText("خانه").performClick()
        compose.runOnIdle { ConnectionController.session = Session(Phase.Reconnecting, server, ConnMode.TUN) }
        compose.onNodeWithText("در حال اتصال دوباره").assertIsDisplayed()
        capture("fa-reconnecting")
        compose.runOnIdle { ConnectionController.session = Session(Phase.Blocked, server, ConnMode.TUN) }
        compose.onNodeWithText("اینترنت بسته است").assertIsDisplayed()
        capture("fa-blocked")
    }

    @Test fun everySettingHasHelp() {
        for (label in listOf("Appearance", "Language", "Connection mode", "Connect on launch", "Connect after restart",
            "Disconnect timer", "Ultra Low Usage", "Automatic failover", "Refresh subscriptions",
            "Keep a shortcut when offline", "Quick Settings", "Notifications", "Battery optimization",
            "Always-on VPN", "Proxy in TUN mode", "Share TUN proxy on LAN", "Share in Local proxy mode",
            "SOCKS5 port", "DNS server", "Block QUIC (UDP 443)", "IPv6", "Log level", "Latency tests",
            "Encrypt saved servers", "Encrypted backup", "App routing", "Bypass the VPN", "Domain routing",
            "Block ads and trackers", "Enforce budget", "Kill Switch", "Auto Reconnect", "App lock")) {
            assertNotNull(label, Language.help(label))
        }
    }
}
