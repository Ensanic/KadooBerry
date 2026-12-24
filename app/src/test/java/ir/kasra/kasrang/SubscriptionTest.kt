package ir.kasra.kasrang

import android.graphics.Bitmap
import android.graphics.Color
import com.google.zxing.BarcodeFormat
import com.google.zxing.qrcode.QRCodeWriter
import ir.kasra.kasrang.core.Parser
import ir.kasra.kasrang.core.QrCodes
import ir.kasra.kasrang.data.Subscription
import ir.kasra.kasrang.data.SubscriptionUsage
import ir.kasra.kasrang.data.SubscriptionUsage.Level
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34])
class SubscriptionTest {
    private val day = 86_400_000L

    @Test fun subscriptionHistorySurvivesStorageAndOldSubscriptionsLoad() {
        val context = org.robolectric.RuntimeEnvironment.getApplication()
        val server = ir.kasra.kasrang.data.ServerConfig(
            name = "Saved server", protocol = "SOCKS", address = "example.invalid",
            port = 1080, summary = "SOCKS", outboundJson = "{}", group = "Feed",
        )
        val revision = ir.kasra.kasrang.data.SubscriptionRevision(
            at = 1234, restored = false, added = 1, removed = 0, changed = 1,
            servers = listOf(server), favorites = setOf(server.id),
        )
        val sub = ir.kasra.kasrang.data.Subscription("Feed", "https://example.invalid", history = listOf(revision))
        val store = ir.kasra.kasrang.data.Store(context)
        store.save(emptyList(), listOf(sub), encrypt = false)
        assertEquals(listOf(revision), store.load().second.single().history)
        val withoutHistory = sub.toJson().apply { remove("history") }
        assertTrue(ir.kasra.kasrang.data.Subscription.fromJson(withoutHistory).history.isEmpty())
    }

    @Test fun readsProviderUsage() {
        assertEquals(SubscriptionUsage(30, 100, 1_798_761_600_000),
            SubscriptionUsage.parse("upload=10; download=20;total=100; expire=1798761600"))
        assertEquals(SubscriptionUsage(1001, 0, 1_798_761_600_000),
            SubscriptionUsage.parse("upload=1.5;download=1e3;total=-1;expire=1798761600000"))
        assertEquals(SubscriptionUsage(), SubscriptionUsage.parse("upload=0;expire="))
        assertNull(SubscriptionUsage.parse(null))
        assertNull(SubscriptionUsage.parse("hello; expire="))
        val saved = Subscription("a", "https://example.com", 1, SubscriptionUsage(1, 2, 3))
        assertEquals(saved, Subscription.fromJson(saved.toJson()))
        assertNull(Subscription.fromJson(Subscription("a", "b").toJson()).usage)
    }

    @Test fun warnsBeforeTheEnd() {
        val now = 1_000 * day
        fun until(ms: Long) = SubscriptionUsage(expiresAtMs = now + ms)
        assertEquals(listOf(Level.OK, Level.WARN, Level.ENDED),
            listOf(4 * day, 3 * day, 0L).map { until(it).level(now) })
        assertEquals("2d 0h left", until(2 * day + 1).warning(now))
        assertEquals("1d 0h left", until(day).warning(now))
        assertEquals("23h 59m left", until(day - 1).warning(now))
        assertEquals("1m left", until(60_000).warning(now))
        assertEquals("Less than a minute left", until(59_999).warning(now))
        val restored = Subscription("test", "https://example.com", now - day).copy(updatedAt = now)
        assertTrue(Subscription.fromJson(restored.toJson()).refreshDue(now, 6))
        assertFalse(restored.refreshDue(now, 0))
        assertFalse(restored.copy(fetchedAt = now).refreshDue(now, 6))
        assertNull(SubscriptionUsage().warning(now))
        val gb = 1L shl 30
        assertEquals("5.0 GB left of 50.0 GB", SubscriptionUsage(45 * gb, 50 * gb).warning(now))
        assertEquals("No traffic left", SubscriptionUsage(51 * gb, 50 * gb).warning(now))
        assertNull(SubscriptionUsage(44 * gb, 50 * gb).warning(now))
    }

    @Test fun offersOnlyConfigurationLinks() {
        for (link in listOf("vless://id@example.com:443#a", " VMESS://abc ", "note\ntrojan://p@example.com:443",
            "socks5://192.0.2.1:1080", "http://user:pass@192.0.2.1:8080", "https://panel.example.com/sub/abc",
            "https://sub.example.com/x?token=1", "https://example.com/api/v1/client/subscribe?token=1"))
            assertTrue(link, Parser.isConfigLink(link))
        for (other in listOf("", "hello", "https://example.com/news", "http://localhost:3000",
            "http://example.com/sub/abc", "see https://example.com/sub/abc", "my password"))
            assertFalse(other, Parser.isConfigLink(other))
    }

    @Test fun readsQrCodes() {
        val link = "vless://11111111-2222-3333-4444-555555555555@example.com:443?type=ws&security=tls&sni=example.com&path=%2Fabc#Test"
        val matrix = QRCodeWriter().encode(link, BarcodeFormat.QR_CODE, 600, 600)
        for (inverted in listOf(false, true)) {
            val pixels = IntArray(600 * 600) {
                if (matrix[it % 600, it / 600] != inverted) Color.BLACK else Color.WHITE
            }
            assertEquals(link, QrCodes.decode(Bitmap.createBitmap(pixels, 600, 600, Bitmap.Config.ARGB_8888)))
        }
        // A camera frame with padded rows.
        val stride = 640
        val luma = ByteArray(stride * 600) { i ->
            val x = i % stride
            if (x < 600 && matrix[x, i / stride]) 0 else -1
        }
        assertEquals(link, QrCodes.decode(luma, stride, 600, 600))
        assertNull(QrCodes.decode(ByteArray(stride * 600), stride, 600, 600))
    }
}
