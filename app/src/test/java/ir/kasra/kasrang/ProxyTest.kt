package ir.kasra.kasrang

import ir.kasra.kasrang.core.Parser
import ir.kasra.kasrang.core.ServerEdit
import ir.kasra.kasrang.core.ServerTools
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
class ProxyTest {
    private fun parse(text: String) = Parser.parseText(text, "").servers

    @Test fun tellsProxiesFromSubscriptions() {
        for (proxy in listOf(
            "http://192.0.2.1:8080", "http://192.0.2.1:80/", "http://user:pass@example.com",
            "https://example.com:443#My proxy", "https://user:p%40ss@example.com:8443", "http://[2001:db8::1]:3128",
        )) {
            assertTrue(proxy, Parser.isHttpProxy(proxy))
            assertEquals(proxy, "HTTP", parse(proxy).single().protocol)
        }
        for (other in listOf(
            "https://example.com", "https://example.com:8443/", "https://example.com:8443/sub?token=1",
            "https://user:pass@example.com/sub", "http://[2001:db8::1]", "socks5://192.0.2.1:1080",
        )) assertFalse(other, Parser.isHttpProxy(other))
    }

    @Test fun credentialsSurviveImportEditAndShare() {
        val servers = parse("""
            http://us%20er:p%40ss%3A+w@192.0.2.1:80#Office
            https://example.com:8443#TLS
            socks5h://[2001:db8::1]
            socks://dXNlcjpwYXNz@192.0.2.2:1081
            socks5://user@192.0.2.3
        """.trimIndent())
        assertEquals(5, servers.size)
        assertEquals("us er" to "p@ss:+w", ServerTools.accountOf(servers[0]))
        assertEquals("Office", servers[0].name)
        assertEquals("example.com", ServerTools.sniOf(servers[1]))
        assertEquals("2001:db8::1" to 1080, servers[2].address to servers[2].port)
        assertEquals("user" to "pass", ServerTools.accountOf(servers[3]))
        assertEquals("user" to "", ServerTools.accountOf(servers[4]))
        for (server in servers) {
            val link = ServerTools.exportShareLink(server.copy(raw = ""))
            assertTrue(link, "://" in link)
            assertEquals(server.outboundJson, parse(link).single().outboundJson)
        }
        val edit = ServerEdit("", "Renamed", "", "192.0.2.9", 3128, username = "new")
        val edited = ServerTools.editServer(servers[0], edit)
        assertEquals("new" to "p@ss:+w", ServerTools.accountOf(edited))
        val open = ServerTools.editServer(edited, edit.copy(username = "", password = ""))
        assertFalse(open.outboundJson.contains("users"))
        assertThrows(IllegalArgumentException::class.java) {
            Parser.proxyLink("http", "", "http://192.0.2.1", 8080, "", "")
        }
    }

    @Test fun readsProxiesFromClashAndSingBox() {
        val clash = parse("proxies:\n  - {name: A, type: http, server: a.example, port: 443, username: 1, password: 2, tls: true}\n" +
            "  - {name: B, type: socks5, server: 192.0.2.1, port: 1080}")
        assertEquals(listOf("HTTP", "SOCKS"), clash.map { it.protocol })
        assertEquals("1" to "2", ServerTools.accountOf(clash[0]))
        assertEquals("a.example", ServerTools.sniOf(clash[0]))
        val box = parse("""{"outbounds":[{"type":"http","tag":"C","server":"192.0.2.1","server_port":8080,"username":"u","password":"p"}]}""")
        assertEquals("u" to "p", ServerTools.accountOf(box.single()))
    }

    @Test fun proxiesResolveNamesWithoutUdp() {
        val settings = Settings(RuntimeEnvironment.getApplication())
        for (link in listOf("http://192.0.2.1:8080", "socks5://192.0.2.1:1080")) for (mode in ConnMode.entries) {
            val dns = JSONObject(XrayConfig.build(parse(link).single(), settings, mode)).getJSONObject("dns")
            assertEquals("tcp://1.1.1.1", dns.getJSONArray("servers").getString(0))
            assertEquals("https://1.1.1.1/dns-query", dns.getJSONArray("servers").getString(1))
            assertTrue(dns.getBoolean("enableParallelQuery"))
        }
        val other = JSONObject(XrayConfig.build(parse("trojan://x@192.0.2.1:443").single(), settings, ConnMode.TUN))
        assertEquals("1.1.1.1", other.getJSONObject("dns").getJSONArray("servers").getString(0))
    }
}
