package ir.kasra.kasrang

import ir.kasra.kasrang.core.IpRules
import ir.kasra.kasrang.core.XrayConfig
import ir.kasra.kasrang.data.ConnMode
import ir.kasra.kasrang.data.Settings
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class IpRulesTest {
    @Test fun transfersValidatedDestinationsWithoutCredentials() {
        val app = RuntimeEnvironment.getApplication()
        val s = Settings(app)
        val example = """{"version":1,"countries":["DE"],"networks":["192.0.2.89/24"],"direct":["Docs.Example.org"],"blocked":["ads.example.org"]}"""
        val preset = ir.kasra.kasrang.core.RoutePreset.parse(example, setOf("DE"))
        s.applyPreset(preset)
        assertEquals(preset, ir.kasra.kasrang.core.RoutePreset.from(Settings(app)))
        assertTrue(preset.direct.contains("docs.example.org"))
        assertTrue(preset.networks.contains("192.0.2.0/24"))
        val config = JSONObject(XrayConfig.build(testServer("Server"), s, ConnMode.TUN))
        val rules = config.getJSONObject("routing").getJSONArray("rules")
        assertEquals("block", rules.getJSONObject(2).getString("outboundTag"))
        assertEquals("direct", rules.getJSONObject(3).getString("outboundTag"))
        assertTrue(config.getJSONArray("inbounds").getJSONObject(0).getJSONObject("sniffing").getBoolean("routeOnly"))
        for (invalid in listOf("localhost", "*.net", "0.0.0.0", "https://example.com", ".abc", "x-.net")) {
            assertNull(ir.kasra.kasrang.core.RoutePreset.domain(invalid))
        }
        assertThrows(IllegalArgumentException::class.java) {
            ir.kasra.kasrang.core.RoutePreset.parse(example, setOf("FR"))
        }
    }

    @Test fun literalsAndNetworkMasks() {
        assertEquals("192.0.2.0/24", IpRules.network("192.0.2.79/24"))
        assertEquals("192.0.2.79/32", IpRules.network("192.0.2.79"))
        assertEquals(IpRules.network("2001:db8::/32"), IpRules.network("2001:db8:1::9/32"))
        for (invalid in listOf("localhost", "1.2.3", "300.0.0.1", "127.0.0.1/33", "::/129", "1.2.3.4/0/8")) {
            assertNull(invalid, IpRules.network(invalid))
        }
    }

    @Test fun catalogAndDirectRulesAreLocalAndPersistent() {
        val app = RuntimeEnvironment.getApplication()
        val countries = IpRules.countries(app.assets)
        assertEquals(250, countries.size)
        assertEquals(56159, countries.single { it.code == "DE" }.prefixes)
        val version = app.assets.open("geoip.version").bufferedReader().use { it.readText().trim() }
        val digest = java.security.MessageDigest.getInstance("SHA-256")
        var size = 0L
        app.assets.open("geoip.dat").use { input ->
            val buffer = ByteArray(65536)
            while (true) {
                val n = input.read(buffer)
                if (n < 0) break
                digest.update(buffer, 0, n)
                size += n
            }
        }
        assertEquals(version.substringAfter(' '), digest.digest().joinToString("") { "%02x".format(it) })
        assertEquals(version.substringBefore(' ').toLong(), size)
        val settings = Settings(app)
        settings.updateDirectCountries(setOf("DE"))
        settings.updateDirectNetworks(setOf("192.0.2.0/24", "2001:db8::/32"))
        for (mode in ConnMode.entries) {
            val config = JSONObject(XrayConfig.build(testServer("Offline"), Settings(app), mode))
            val routing = config.getJSONObject("routing")
            assertEquals("IPOnDemand", routing.getString("domainStrategy"))
            val values = routing.getJSONArray("rules")
            val rules = List(values.length()) { values.getJSONObject(it) }
            val index = rules.indexOfFirst { it.optJSONArray("ip")?.toString()?.contains("geoip:de") == true }
            assertTrue(index >= 0)
            assertEquals("direct", rules[index].getString("outboundTag"))
            assertTrue(rules[index].getJSONArray("ip").toString().contains("192.0.2.0"))
            assertTrue(rules[index].getJSONArray("ip").toString().contains("2001:db8"))
            assertTrue(index < rules.indexOfFirst { it.optInt("port") == 443 })
            assertEquals("proxy", rules.last().getString("outboundTag"))
        }
        val test = XrayConfig.build(testServer("Offline"), settings, ConnMode.TUN, forPing = true)
        assertFalse(test.contains("geoip:de"))
    }

    @Test fun tunAvoidsNetlinkAndExposesLanProxiesInAllModes() {
        val app = RuntimeEnvironment.getApplication()
        val settings = Settings(app)
        for (mode in ConnMode.entries) {
            val config = JSONObject(XrayConfig.build(testServer("Home"), settings, mode))
            val inbounds = config.getJSONArray("inbounds")
            val byTag = (0 until inbounds.length()).associate {
                val obj = inbounds.getJSONObject(it)
                obj.getString("tag") to obj
            }
            val socks = requireNotNull(byTag["socks-in"])
            val http = requireNotNull(byTag["http-in"])
            assertEquals("0.0.0.0", socks.getString("listen"))
            assertEquals(settings.proxyPort, socks.getInt("port"))
            assertEquals("0.0.0.0", http.getString("listen"))
            assertEquals(settings.proxyPort + 1, http.getInt("port"))
            if (mode == ConnMode.TUN) {
                val tunSettings = requireNotNull(byTag["tun"]).getJSONObject("settings")
                assertEquals("kasrang0", tunSettings.getString("name"))
                assertFalse(tunSettings.has("autoSystemRoutingTable"))
                assertFalse(tunSettings.has("gateway"))
                assertFalse(tunSettings.has("dns"))
            } else {
                assertNull(byTag["tun"])
            }
        }
        val pingConfig = JSONObject(XrayConfig.build(testServer("Home"), settings, ConnMode.TUN, forPing = true))
        val pingInbound = pingConfig.getJSONArray("inbounds").getJSONObject(0)
        assertEquals("127.0.0.1", pingInbound.getString("listen"))
    }

    @Test fun sectionTogglesAndSeparateAppLists() {
        val app = RuntimeEnvironment.getApplication()
        val s = Settings(app)
        s.updateDirectCountries(setOf("DE"))
        s.updateDirectNetworks(setOf("192.0.2.0/24"))
        s.applyPreset(ir.kasra.kasrang.core.RoutePreset(setOf("DE"), setOf("192.0.2.0/24"), setOf("example.com"), setOf("ads.example.com")))
        s.updateIpRulesEnabled(false)
        s.updateDomainRulesEnabled(false)
        val cfg = XrayConfig.build(testServer("Home"), s, ConnMode.TUN)
        assertFalse(cfg.contains("geoip:de"))
        assertFalse(cfg.contains("192.0.2.0/24"))
        assertFalse(cfg.contains("domain:example.com"))
        assertFalse(cfg.contains("domain:ads.example.com"))
        s.updateBypassApps(setOf("com.bypass.app"))
        s.updateOnlyApps(setOf("com.only.app"))
        assertEquals(setOf("com.bypass.app"), s.bypassApps)
        assertEquals(setOf("com.only.app"), s.onlyApps)
        s.updateSplitMode(ir.kasra.kasrang.data.SplitMode.SKIP_LISTED)
        assertEquals(setOf("com.bypass.app"), s.splitApps)
        s.updateSplitMode(ir.kasra.kasrang.data.SplitMode.ONLY_LISTED)
        assertEquals(setOf("com.only.app"), s.splitApps)
    }
}
