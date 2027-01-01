package ir.kasra.kasrang

import ir.kasra.kasrang.core.DeepLink
import org.junit.Assert.assertEquals
import org.junit.Test
import java.net.URLEncoder

class DeepLinkTest {
    @Test fun unwrapsSubscription() {
        val sub = "https://example.com/sub/abc?x=1"
        assertEquals(sub, DeepLink.unwrap("kadooberry://add?url=" + URLEncoder.encode(sub, "UTF-8")))
        assertEquals(sub, DeepLink.unwrap("kadooberry://install-sub?url=" + URLEncoder.encode(sub, "UTF-8")))
    }
    @Test fun leavesSealedAndConfigs() {
        assertEquals("kadooberry://v1/xyz", DeepLink.unwrap("kadooberry://v1/xyz"))
        assertEquals("vless://a@b:443", DeepLink.unwrap("vless://a@b:443"))
    }
}
