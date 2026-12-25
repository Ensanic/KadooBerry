package ir.kasra.kasrang.core

import android.content.res.AssetManager
import android.util.Base64
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import java.io.BufferedInputStream
import java.io.ByteArrayOutputStream
import java.io.Closeable
import java.io.IOException
import java.io.InputStream
import java.net.HttpURLConnection
import java.net.InetAddress
import java.net.InetSocketAddress
import java.net.Proxy
import java.net.ServerSocket
import java.net.Socket
import java.net.SocketTimeoutException
import java.net.URL
import java.util.UUID
import javax.net.ssl.SSLSocket
import javax.net.ssl.SSLSocketFactory

/*
 * The address others see, and a test for DNS and WebRTC leaks in the user's own browser.
 * Mirrors windows/src/leak.rs.
 */

private const val USER = "kadooberry"
private const val LOOPBACK = "127.0.0.1"

/** Reads up to a blank line, which ends the head of an HTTP message. */
private fun InputStream.head(): List<String> {
    val bytes = ByteArrayOutputStream()
    while (bytes.size() < 16_384) {
        val next = read()
        if (next < 0) break
        bytes.write(next)
        if (next == '\n'.code && bytes.toString("ISO-8859-1").endsWith("\r\n\r\n")) break
    }
    return bytes.toString("ISO-8859-1").split("\r\n").filter { it.isNotEmpty() }
}

private fun List<String>.header(name: String): String? = drop(1)
    .firstOrNull { it.substringBefore(':').equals(name, ignoreCase = true) }?.substringAfter(':')?.trim()

private fun InputStream.text(limit: Int = 200_000): String {
    val bytes = ByteArrayOutputStream()
    val buffer = ByteArray(8192)
    while (bytes.size() < limit) {
        val count = read(buffer)
        if (count < 0) break
        bytes.write(buffer, 0, count)
    }
    return bytes.toString("UTF-8")
}

/**
 * A private way into the running core that always leaves through the VPN server, whatever the
 * split tunneling rules say. Android keeps this app itself outside the VPN, and other apps
 * cannot use this entrance without the password.
 */
class Tunnel(
    private val port: Int = ServerSocket(0, 1, InetAddress.getByName(LOOPBACK)).use { it.localPort },
    private val password: String = UUID.randomUUID().toString(),
) {
    fun addTo(config: String): String {
        val root = JSONObject(config)
        root.getJSONArray("inbounds").put(JSONObject()
            .put("tag", "check-in").put("listen", LOOPBACK).put("port", port).put("protocol", "http")
            .put("settings", JSONObject().put("accounts",
                JSONArray().put(JSONObject().put("user", USER).put("pass", password)))))
        val routing = root.getJSONObject("routing")
        val old = routing.getJSONArray("rules")
        val rules = MutableList(old.length()) { old.getJSONObject(it) }
        // Lookups still go to the VPN's own DNS, as they do for other apps.
        rules.add(rules.indexOfFirst { it.optInt("port") == 53 } + 1, JSONObject()
            .put("type", "field").put("inboundTag", JSONArray().put("check-in")).put("outboundTag", "proxy"))
        routing.put("rules", JSONArray(rules))
        return root.toString()
    }

    fun connect(host: String, port: Int): Socket {
        val socket = Socket(Proxy.NO_PROXY)
        try {
            socket.soTimeout = 10_000
            socket.connect(InetSocketAddress(LOOPBACK, this.port), 2_000)
            val target = if (':' in host) "[$host]:$port" else "$host:$port"
            val login = Base64.encodeToString("$USER:$password".toByteArray(), Base64.NO_WRAP)
            socket.getOutputStream().write(
                "CONNECT $target HTTP/1.1\r\nHost: $target\r\nProxy-Authorization: Basic $login\r\n\r\n".toByteArray())
            val status = socket.getInputStream().head().firstOrNull().orEmpty()
            if (status.split(' ').getOrNull(1) != "200") throw IOException("The VPN refused the request")
            return socket
        } catch (e: Exception) {
            socket.close()
            throw e
        }
    }

    /** Look a name up with the VPN's DNS. Only the resolver that asks for it matters. */
    fun lookUp(name: String) {
        // Any address works here: Xray answers port 53 from its own DNS servers.
        connect("192.0.2.53", 53).use { socket ->
            val packet = Dns.query(1, name)
            socket.getOutputStream().write(byteArrayOf(0, packet.size.toByte()) + packet)
            socket.getInputStream().read()
        }
    }

    private fun <T> request(url: URL, upload: Int = 0, read: (status: Int?, body: InputStream) -> T): T {
        val host = url.host.trim('[', ']')
        val port = if (url.port > 0) url.port else url.defaultPort
        fun ask(socket: Socket): T {
            // HTTP/1.0 keeps the server from splitting its answer into chunks.
            val method = if (upload > 0) "POST" else "GET"
            val header = if (upload > 0) "Content-Length: $upload\r\n" else ""
            socket.getOutputStream().write(("$method ${url.file.ifEmpty { "/" }} HTTP/1.0\r\nHost: ${url.authority}\r\n" +
                header + "User-Agent: KadooBerry\r\nAccept: */*\r\nConnection: close\r\n\r\n").toByteArray())
            if (upload > 0) socket.getOutputStream().write(ByteArray(upload))
            val input = BufferedInputStream(socket.getInputStream())
            return read(input.head().firstOrNull().orEmpty().split(' ').getOrNull(1)?.toIntOrNull(), input)
        }
        return connect(host, port).use { plain ->
            if (url.protocol != "https") return@use ask(plain)
            val factory = SSLSocketFactory.getDefault() as SSLSocketFactory
            (factory.createSocket(plain, host, port, true) as SSLSocket).use { socket ->
                socket.sslParameters = socket.sslParameters.apply { endpointIdentificationAlgorithm = "HTTPS" }
                socket.startHandshake()
                ask(socket)
            }
        }
    }

    fun streamReachable(service: String): Boolean {
        val url = when (service) {
            "YouTube" -> "https://www.youtube.com/generate_204"
            "Telegram" -> "https://web.telegram.org/"
            "X" -> "https://x.com/"
            "Instagram" -> "https://www.instagram.com/"
            else -> return false
        }
        return request(URL(url)) { code, _ ->
            if (service == "YouTube") code == 204 else code in listOf(200,301,302,303,307,308)
        }
    }

    fun pathTest(): List<Long?> {
        val stages = mutableListOf<Long?>()
        val host = "www.cloudflare.com"
        try {
            var start = System.nanoTime()
            connect(host, 443).use { plain ->
                stages.add((System.nanoTime() - start) / 1_000_000)
                val factory = SSLSocketFactory.getDefault() as SSLSocketFactory
                start = System.nanoTime()
                (factory.createSocket(plain, host, 443, true) as SSLSocket).use { socket ->
                    socket.sslParameters = socket.sslParameters.apply { endpointIdentificationAlgorithm = "HTTPS" }
                    socket.startHandshake()
                    stages.add((System.nanoTime() - start) / 1_000_000)
                    start = System.nanoTime()
                    socket.getOutputStream().write(
                        "GET /cdn-cgi/trace HTTP/1.1\r\nHost: $host\r\nConnection: close\r\n\r\n".toByteArray())
                    val status = BufferedInputStream(socket.getInputStream()).head().firstOrNull()
                    check(status?.split(' ')?.getOrNull(1) == "200")
                    stages.add((System.nanoTime() - start) / 1_000_000)
                }
            }
        } catch (_: Exception) {
            if (stages.size < 3) stages.add(null)
        }
        return stages
    }

    fun speedSample(upload: Boolean): Double {
        val size = if (upload) 1_000_000 else 4_000_000
        val url = URL("https://speed.cloudflare.com/" + if (upload) "__up" else "__down?bytes=$size")
        val start = System.nanoTime()
        request(url, if (upload) size else 0) { status, input ->
            check(status in 200..299)
            if (!upload) {
                val buffer = ByteArray(64 * 1024)
                var left = size
                while (left > 0) {
                    check(System.nanoTime() - start < 25_000_000_000L)
                    val n = input.read(buffer, 0, minOf(buffer.size, left))
                    check(n > 0)
                    left -= n
                }
            }
        }
        return size * 8000.0 / (System.nanoTime() - start).coerceAtLeast(1)
    }

    fun get(url: URL): String = request(url) { status, body ->
        if (status != 200) throw IOException("No answer")
        body.text()
    }

    /** Whether the VPN server still passes traffic on. */
    fun works(url: String): Boolean = runCatching {
        request(URL(url)) { status, _ -> status in 200..399 }
    }.getOrDefault(false)
}

data class PublicIp(val address: InetAddress, /** ISO code, if the service knows it. */ val country: String?) {
    val text: String get() = address.hostAddress.orEmpty()
}

enum class Verdict {
    /** Nothing outside the VPN was visible. */
    SAFE,
    /** Something differs from the VPN, but it is not known to be the user's own. */
    CHECK,
    LEAK,
    /** The browser gave no answer to judge. */
    UNKNOWN,
}

data class Seen(val ip: String, val country: String?, val network: String, val verdict: Verdict)
data class LeakReport(
    val dns: Verdict, val dnsServers: List<Seen>,
    val webrtc: Verdict, val webrtcAddresses: List<Seen>,
)
internal data class Candidate(val ip: String, val kind: String)
internal data class Browser(val supported: Boolean, val found: List<Candidate>)
internal data class Resolver(val ip: String, val country: String?, val network: String)

object Leak {
    /** Parses literals only, so a name can never cause a lookup. */
    private fun literal(text: String): InetAddress? =
        text.trim().takeIf { '/' !in it && IpRules.network(it) != null }?.let(InetAddress::getByName)

    /** Cloudflare uses XX for unknown and T1 for Tor. */
    private fun country(code: String?): String? =
        code?.trim()?.uppercase(java.util.Locale.ROOT)?.takeIf { it.length == 2 && it != "XX" && it.all { c -> c in 'A'..'Z' } }

    internal fun parseIp(body: String): PublicIp? {
        fun field(name: String) = body.lines().firstOrNull { it.startsWith("$name=") }?.substringAfter('=')
        return literal(field("ip") ?: body)?.let { PublicIp(it, country(field("loc"))) }
    }

    /** Without a tunnel, ask over the regular connection. */
    private fun get(tunnel: Tunnel?, address: String): String {
        val url = URL(address)
        if (tunnel != null) return tunnel.get(url)
        val connection = url.openConnection(Proxy.NO_PROXY) as HttpURLConnection
        connection.useCaches = false
        connection.setRequestProperty("Cache-Control", "no-cache")
        connection.connectTimeout = 8_000
        connection.readTimeout = 8_000
        try {
            if (connection.responseCode != 200) throw IOException("No answer")
            return connection.inputStream.use { it.text() }
        } finally { connection.disconnect() }
    }

    private fun ask(tunnel: Tunnel?, url: String): PublicIp? = runCatching { parseIp(get(tunnel, url)) }.getOrNull()

    // A slow DNS/TLS path should not hold the Home card hostage. Bound all
    // attempts to the caller's lifecycle and keep the exact same tunnel.
    suspend fun quickIp(scope: kotlinx.coroutines.CoroutineScope, tunnel: Tunnel?, originOnly: Boolean = false): PublicIp? {
        val urls = listOf(
            "https://1.1.1.1/cdn-cgi/trace",
            "https://1.0.0.1/cdn-cgi/trace",
            "https://www.cloudflare.com/cdn-cgi/trace",
        )
        val answers = kotlinx.coroutines.channels.Channel<PublicIp?>(urls.size)
        val jobs = urls.mapIndexed { i, url ->
            scope.launch(Dispatchers.IO) {
                if (i > 0) kotlinx.coroutines.delay(650L * i)
                answers.trySend(ask(tunnel, url))
            }
        }
        try {
            repeat(jobs.size) { answers.receive()?.let { return it } }
            return withContext(Dispatchers.IO) { ask(tunnel, "https://checkip.amazonaws.com/") }
        } finally {
            jobs.forEach { it.cancel() }
            answers.close()
        }
    }

    suspend fun publicIp(tunnel: Tunnel?): PublicIp? = withContext(Dispatchers.IO) {
        listOf("https://www.cloudflare.com/cdn-cgi/trace", "https://1.1.1.1/cdn-cgi/trace",
            "https://checkip.amazonaws.com/").firstNotNullOfOrNull { ask(tunnel, it) }
    }

    /** The IPv4 and the IPv6 address, as far as the connection has them. */
    private suspend fun publicIps(tunnel: Tunnel?): List<PublicIp> = coroutineScope {
        val found = listOf("1.1.1.1", "[2606:4700:4700::1111]").map { host ->
            async(Dispatchers.IO) { ask(tunnel, "https://$host/cdn-cgi/trace") }
        }.awaitAll().filterNotNull()
        found.ifEmpty { listOfNotNull(publicIp(tunnel)) }
    }

    private fun isPublic(ip: InetAddress): Boolean {
        val bytes = ip.address.map { it.toInt() and 255 }
        if (bytes.size == 16) return bytes[0] and 0xe0 == 0x20
        return !(ip.isSiteLocalAddress || ip.isLoopbackAddress || ip.isLinkLocalAddress || ip.isAnyLocalAddress ||
            (bytes[0] == 100 && bytes[1] in 64..127))
    }

    /** A device changes the second half of its IPv6 address, but not the first. */
    private fun samePlace(a: InetAddress, b: InetAddress): Boolean =
        if (a.address.size == 16 && b.address.size == 16) a.address.take(8) == b.address.take(8) else a == b

    // UNKNOWN never appears on a single entry, so the highest ordinal is the worst.
    private fun List<Seen>.worst(): Verdict? = maxOfOrNull { it.verdict }

    internal fun judgeWebRtc(browser: Browser, vpn: List<PublicIp>, regular: List<PublicIp>): Pair<Verdict, List<Seen>> {
        // Browsers hide local addresses behind .local names, which reveal nothing.
        val seen = browser.found.mapNotNull { item -> literal(item.ip)?.let { it to item.kind } }
            .filter { (ip, _) -> isPublic(ip) }.distinctBy { it.first }.map { (ip, kind) ->
                val own = regular.firstOrNull { samePlace(it.address, ip) }
                val expected = vpn.firstOrNull { samePlace(it.address, ip) }
                val verdict = when {
                    expected != null -> Verdict.SAFE
                    // A public address on the device itself never belongs to the VPN server.
                    own != null || kind == "host" -> Verdict.LEAK
                    else -> Verdict.CHECK
                }
                Seen(ip.hostAddress.orEmpty(), (expected ?: own)?.country, "", verdict)
            }
        return (seen.worst() ?: if (browser.supported && browser.found.isNotEmpty()) Verdict.SAFE else Verdict.UNKNOWN) to seen
    }

    internal fun parseResolvers(body: String): List<Resolver> = runCatching {
        val items = JSONArray(body)
        List(items.length()) { items.getJSONObject(it) }.filter { it.optString("type") == "dns" }.mapNotNull {
            val ip = literal(it.optString("ip")) ?: return@mapNotNull null
            Resolver(ip.hostAddress.orEmpty(), country(it.optString("country")), it.optString("asn").trim().take(80))
        }
    }.getOrDefault(emptyList())

    /** The browser should use the resolvers that the VPN itself uses. */
    internal fun judgeDns(browser: List<Resolver>, throughVpn: List<Resolver>,
                          vpn: List<PublicIp>, regular: List<PublicIp>): Pair<Verdict, List<Seen>> {
        val expected = throughVpn.map { it.country to it.network }.toSet()
        val home = regular.firstNotNullOfOrNull { it.country }
            ?.takeIf { it != vpn.firstNotNullOfOrNull { a -> a.country } }
        val seen = browser.map {
            Seen(it.ip, it.country, it.network, when {
                it.country to it.network in expected -> Verdict.SAFE
                home != null && home == it.country -> Verdict.LEAK
                else -> Verdict.CHECK
            })
        }
        return (seen.worst() ?: Verdict.UNKNOWN) to seen
    }

    private fun probeId(tunnel: Tunnel): String {
        val id = get(tunnel, "https://bash.ws/id").trim()
        // The value ends up in a page and in host names.
        require(id.length in 1..63 && id.all { it in 'a'..'z' || it in 'A'..'Z' || it in '0'..'9' })
        return id
    }

    private fun resolvers(tunnel: Tunnel, id: String): List<Resolver> =
        runCatching { parseResolvers(get(tunnel, "https://bash.ws/dnsleak/test/$id?json")) }.getOrDefault(emptyList())

    /** Resolvers seen when the VPN looks names up, either itself or at its server. */
    private suspend fun vpnResolvers(tunnel: Tunnel): List<Resolver> = coroutineScope {
        val id = runCatching { probeId(tunnel) }.getOrNull() ?: return@coroutineScope emptyList()
        (1..6).map { n ->
            async(Dispatchers.IO) {
                val name = "$n.$id.bash.ws"
                runCatching { if (n % 2 == 0) tunnel.lookUp(name) else tunnel.connect(name, 443).close() }
            }
        }.awaitAll()
        resolvers(tunnel, id)
    }

    /** Runs the whole test. [open] shows the page in the user's browser. */
    suspend fun test(assets: AssetManager, tunnel: Tunnel, open: suspend (String) -> Unit): LeakReport =
        withContext(Dispatchers.IO) {
            val probe = runCatching { probeId(tunnel) }.getOrNull()
                ?: error("Could not reach the test service through the VPN. Check the connection and try again.")
            val html = assets.open("leak-test.html").bufferedReader().use { it.readText() }
            LeakPage(html.replace("__PROBE__", probe).replace("__LANG__", if (Language.persian) "fa" else "en")).use { page ->
                val expected = async { vpnResolvers(tunnel) }
                val vpn = async { publicIps(tunnel) }
                val regular = async { publicIps(null) }
                open(page.url)
                val browser = page.await(90_000)
                    ?: error("The browser did not finish the test. Keep its page open and try again.")
                val exits = vpn.await()
                check(exits.isNotEmpty()) { "The VPN server did not answer. Check the connection and try again." }
                val (webrtc, addresses) = judgeWebRtc(browser, exits, regular.await())
                val (dns, servers) = judgeDns(resolvers(tunnel, probe), expected.await(), exits, regular.await())
                LeakReport(dns, servers, webrtc, addresses)
            }
        }
}

/** Serves the test page to one browser, at a private address on this device. */
internal class LeakPage(private val html: String) : Closeable {
    private val socket = ServerSocket(0, 8, InetAddress.getByName(LOOPBACK))
    private val path = "/" + UUID.randomUUID().toString()
    val url = "http://$LOOPBACK:${socket.localPort}$path"

    /** Blocks until the page reports what it found. Checks for cancellation between requests. */
    suspend fun await(limitMs: Long): Browser? {
        val deadline = System.nanoTime() + limitMs * 1_000_000
        socket.soTimeout = 500
        while (System.nanoTime() < deadline) {
            kotlinx.coroutines.yield()
            val client = try { socket.accept() } catch (_: SocketTimeoutException) { continue }
            runCatching { client.use(::answer) }.getOrNull()?.let { return it }
        }
        return null
    }

    private fun answer(client: Socket): Browser? {
        client.soTimeout = 2_000
        val input = BufferedInputStream(client.getInputStream())
        val head = input.head()
        val (method, target) = head.firstOrNull().orEmpty().split(' ').let { it[0] to it.getOrNull(1) }
        val length = head.header("Content-Length")?.toIntOrNull() ?: 0
        var found: Browser? = null
        var status = "404 Not Found"
        var body = ""
        if (target == path && method == "GET") {
            status = "200 OK"
            body = html
        } else if (target == path && method == "POST" && length in 1..32_768) {
            val bytes = ByteArray(length)
            java.io.DataInputStream(input).readFully(bytes)
            found = runCatching { parse(String(bytes)) }.getOrNull()
            status = if (found != null) "200 OK" else "400 Bad Request"
        }
        val bytes = body.toByteArray()
        client.getOutputStream().write(("HTTP/1.1 $status\r\nContent-Type: text/html; charset=utf-8\r\n" +
            "Content-Length: ${bytes.size}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n").toByteArray() + bytes)
        return found
    }

    private fun parse(json: String): Browser {
        val root = JSONObject(json)
        val found = root.getJSONArray("found")
        return Browser(root.getBoolean("supported"), List(found.length()) {
            found.getJSONObject(it).let { item -> Candidate(item.getString("ip"), item.getString("kind")) }
        })
    }

    override fun close() = socket.close()
}
