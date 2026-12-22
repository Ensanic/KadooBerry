package ir.kasra.kasrang

import android.content.Context
import ir.kasra.kasrang.core.*
import ir.kasra.kasrang.data.ConnMode
import ir.kasra.kasrang.data.Settings
import kotlinx.coroutines.async
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.runBlocking
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import java.net.HttpURLConnection
import java.net.Proxy
import java.net.URL

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class LeakTest {
    private fun at(ip: String, country: String) = Leak.parseIp("ip=$ip\nloc=$country")!!
    private val vpn = listOf(at("198.51.100.7", "NL"))
    private val home = listOf(at("203.0.113.8", "IR"), at("2001:db8:1:2::9", "IR"))

    @Test fun readsBothAddressServices() {
        assertEquals("NL", at("198.51.100.7", "NL").country)
        assertEquals("198.51.100.7", Leak.parseIp("198.51.100.7\n")?.text)
        assertNull(at("198.51.100.7", "T1").country)
        assertNull(Leak.parseIp("<html>blocked</html>"))
    }

    @Test fun webRtcIsJudgedByWhoseAddressItShows() {
        fun run(vararg found: Pair<String, String>) =
            Leak.judgeWebRtc(Browser(true, found.map { Candidate(it.first, it.second) }), vpn, home)
        val local = "1c5a.local" to "host"
        assertEquals(Verdict.SAFE to emptyList<Seen>(), run(local, "192.168.1.4" to "host"))
        assertEquals(Verdict.SAFE, run(local, "198.51.100.7" to "srflx").first)
        assertEquals(Verdict.CHECK, run("203.0.113.5" to "srflx").first)
        assertEquals(Verdict.LEAK, run("203.0.113.5" to "host").first)
        val (verdict, seen) = run("198.51.100.7" to "srflx", "2001:db8:1:2::1" to "srflx")
        assertEquals(Verdict.LEAK to "IR", verdict to seen[1].country)
        assertEquals(Verdict.UNKNOWN, Leak.judgeWebRtc(Browser(false, emptyList()), vpn, home).first)
    }

    @Test fun dnsIsComparedWithTheVpnsOwnResolvers() {
        fun seen(country: String, asn: String) = Leak.parseResolvers("""[{"type":"ip","ip":"198.51.100.7","country":"NL"},
            {"type":"dns","ip":"192.0.2.1","country":"$country","asn":"$asn"},{"type":"conclusion","ip":"Fine."}]""")
        val own = seen("NL", "AS13335 Cloudflare")
        assertEquals(1, own.size)
        fun run(country: String, asn: String) = Leak.judgeDns(seen(country, asn), own, vpn, home).first
        assertEquals(Verdict.SAFE, run("NL", "AS13335 Cloudflare"))
        assertEquals(Verdict.LEAK, run("IR", "AS13335 Cloudflare"))
        assertEquals(Verdict.CHECK, run("DE", "AS15169 Google"))
        assertEquals(Verdict.UNKNOWN, Leak.judgeDns(emptyList(), own, vpn, home).first)
        assertTrue(Leak.parseResolvers("blocked").isEmpty())
    }

    @Test fun pageIsServedOnlyAtItsPrivatePath() = runBlocking {
        LeakPage("<p>abc123</p>").use { page ->
            val result = async(Dispatchers.IO) { page.await(20_000) }
            fun ask(url: String, body: String? = null): Pair<Int, String> {
                val http = URL(url).openConnection(Proxy.NO_PROXY) as HttpURLConnection
                if (body != null) { http.doOutput = true; http.outputStream.use { it.write(body.toByteArray()) } }
                val code = http.responseCode
                return code to if (code == 200) http.inputStream.bufferedReader().readText() else ""
            }
            val replies = async(Dispatchers.IO) {
                listOf(ask(page.url + "x"), ask(page.url), ask(page.url, "nonsense"),
                    ask(page.url, """{"supported":true,"found":[{"ip":"198.51.100.7","kind":"srflx"}]}"""))
            }.await()
            assertEquals(listOf(404, 200, 400, 200), replies.map { it.first })
            assertEquals("<p>abc123</p>", replies[1].second)
            assertEquals("198.51.100.7", result.await()?.found?.single()?.ip)
        }
    }

    @Test fun ownChecksUseTheVpnDespiteBypassRules() {
        val settings = Settings(RuntimeEnvironment.getApplication())
        settings.updateDirectNetworks(setOf("203.0.113.0/24"))
        for (mode in ConnMode.entries) {
            val root = JSONObject(Tunnel(18081, "secret").addTo(XrayConfig.build(testServer("Home"), settings, mode)))
            val inbounds = root.getJSONArray("inbounds")
            val own = inbounds.getJSONObject(inbounds.length() - 1)
            assertEquals("127.0.0.1", own.getString("listen"))
            assertEquals("secret", own.getJSONObject("settings").getJSONArray("accounts").getJSONObject(0).getString("pass"))
            val list = root.getJSONObject("routing").getJSONArray("rules")
            val rules = List(list.length()) { list.getJSONObject(it) }
            val index = rules.indexOfFirst { it.optJSONArray("inboundTag")?.optString(0) == "check-in" }
            assertEquals(53, rules[index - 1].getInt("port"))
            assertTrue(index < rules.indexOfFirst { it.optString("outboundTag") == "direct" })
        }
    }

    @Test fun logKeepsAndMigratesLevels() {
        LogBus.clear()
        LogBus.coreLevel = LogLevel.WARNING
        LogBus.core("[Info] [12] proxy: about [Error] pages")
        LogBus.core("2026/12/22 11:33:01.123456 [Warning] core: Xray started")
        LogBus.core("Failed to start: bad config")
        LogBus.add("Started")
        assertEquals(listOf(LogLevel.WARNING, LogLevel.ERROR, LogLevel.INFO), LogBus.snapshot().map { it.level })
        assertEquals("core: Xray started", LogBus.snapshot()[0].text)
        assertEquals(LogLevel.INFO to "[12] proxy: about [Error] pages", LogBus.parse("[Info] [12] proxy: about [Error] pages"))
        LogBus.clear()

        val app = RuntimeEnvironment.getApplication()
        val prefs = app.getSharedPreferences("kasrang_settings", Context.MODE_PRIVATE)
        assertEquals(LogLevel.WARNING, Settings(app).logLevel)
        prefs.edit().putBoolean("verboseLog", true).commit()
        assertEquals(LogLevel.DEBUG, Settings(app).logLevel)
        Settings(app).updateLogLevel(LogLevel.ERROR)
        assertEquals(LogLevel.ERROR, Settings(app).logLevel)
        assertTrue(XrayConfig.build(testServer("Home"), Settings(app), ConnMode.TUN).contains("\"loglevel\":\"error\""))
    }
}
