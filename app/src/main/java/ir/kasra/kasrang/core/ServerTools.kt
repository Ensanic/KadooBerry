package ir.kasra.kasrang.core

import android.util.Base64
import ir.kasra.kasrang.BuildConfig
import android.content.Context
import android.net.ConnectivityManager
import android.net.NetworkCapabilities
import ir.kasra.kasrang.data.ServerConfig
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import java.net.HttpURLConnection
import java.net.Proxy
import java.net.Inet4Address
import java.net.NetworkInterface
import java.net.URL
import java.net.URLEncoder
import java.util.UUID

data class LanInfo(
    val ip: String,
    val socksPort: Int,
    val httpPort: Int,
    val socksUrl: String,
    val httpUrl: String,
)

data class ServerEdit(
    val id: String,
    val name: String,
    val notes: String = "",
    val address: String,
    val port: Int,
    val sni: String? = null,
    val fingerprint: String? = null,
    val username: String? = null,
    val password: String? = null,
    val tags:String = "",
)

data class UpdateInfo(
    val currentVersion: String,
    val latestVersion: String,
    val updateAvailable: Boolean,
    val releaseUrl: String,
    val notes: String,
    val apkDigest: String? = null,
    val deltaDigest: String? = null,
    val apkName: String = ServerTools.APK,
)

object ServerTools {
    fun lanInfo(port: Int): LanInfo {
        val ip = runCatching {
            NetworkInterface.getNetworkInterfaces()?.toList().orEmpty()
                .filter {
                    it.isUp && !it.isLoopback && !it.isPointToPoint &&
                        !it.name.startsWith("tun") && !it.name.startsWith("kasrang") &&
                        !it.name.startsWith("wg")
                }
                .flatMap { it.inetAddresses.toList() }
                .filterIsInstance<Inet4Address>()
                .filter { addr ->
                    val b = addr.address
                    val isTun = (b[0].toInt() and 255) == 172 && (b[1].toInt() and 255) == 19 &&
                        (b[2].toInt() and 255) == 0 && (b[3].toInt() and 255) <= 3
                    !addr.isLoopbackAddress && !addr.isLinkLocalAddress && addr.isSiteLocalAddress && !isTun
                }
                .minByOrNull { addr ->
                    when (addr.address[0].toInt() and 255) {
                        192 -> 0
                        10 -> 1
                        else -> 2
                    }
                }
                ?.hostAddress
        }.getOrNull() ?: "127.0.0.1"
        val httpPort = port + 1
        return LanInfo(
            ip = ip,
            socksPort = port,
            httpPort = httpPort,
            socksUrl = "socks5://$ip:$port",
            httpUrl = "http://$ip:$httpPort",
        )
    }

    fun sniOf(server: ServerConfig): String {
        val ob = runCatching { JSONObject(server.outboundJson) }.getOrNull() ?: return ""
        if (ob.optString("protocol") == "tuic") {
            return ob.optJSONObject("settings")?.optString("sni", "").orEmpty()
        }
        val ss = ob.optJSONObject("streamSettings")
        return ss?.optJSONObject("tlsSettings")?.optString("serverName", "").orEmpty()
            .ifEmpty { ss?.optJSONObject("realitySettings")?.optString("serverName", "").orEmpty() }
    }

    fun fingerprintOf(server: ServerConfig): String {
        val ss = runCatching { JSONObject(server.outboundJson).optJSONObject("streamSettings") }.getOrNull()
        return ss?.optJSONObject("tlsSettings")?.optString("fingerprint", "").orEmpty()
            .ifEmpty { ss?.optJSONObject("realitySettings")?.optString("fingerprint", "").orEmpty() }
    }

    /** HTTP and SOCKS proxies, the only servers with an optional username and password. */
    fun isProxy(server: ServerConfig): Boolean = runCatching {
        JSONObject(server.outboundJson).optString("protocol") in listOf("http", "socks")
    }.getOrDefault(false)

    /** Username and password of an HTTP or SOCKS proxy, empty when it has none. */
    fun accountOf(server: ServerConfig): Pair<String, String> {
        if (!isProxy(server)) return "" to ""
        val settings = JSONObject(server.outboundJson).optJSONObject("settings")
        val servers = settings?.optJSONArray("servers")
        val account = if (servers == null) settings else servers.optJSONObject(0)?.optJSONArray("users")?.optJSONObject(0)
        return account?.optString("user").orEmpty() to account?.optString("pass").orEmpty()
    }

    fun editServer(server: ServerConfig, edit: ServerEdit): ServerConfig {
        val name = edit.name.trim()
        val host = edit.address.trim()
        require(name.isNotEmpty() && name.length <= 128) { "Server name must be 1 to 128 characters." }
        require(host.isNotEmpty() && host.length <= 253) { "Enter a valid server host." }
        require(edit.port in 1..65535) { "Port must be between 1 and 65535." }
        require(edit.notes.length <= 500) { "Notes must be under 500 characters." }

        val ob = JSONObject(server.outboundJson)
        val proto = ob.optString("protocol")
        val settings = ob.optJSONObject("settings")
        if (settings?.has("port") == true && settings.has("address")) {
            settings.put("address", host); settings.put("port", edit.port)
        }
        when (proto) {
            "vless", "vmess" -> settings?.optJSONArray("vnext")?.optJSONObject(0)?.apply {
                put("address", host)
                put("port", edit.port)
            }
            "trojan", "shadowsocks", "socks", "http", "hysteria" -> settings?.optJSONArray("servers")?.optJSONObject(0)?.apply {
                put("address", host)
                put("port", edit.port)
            }
            "wireguard" -> settings?.optJSONArray("peers")?.optJSONObject(0)?.apply {
                val ep = if (':' in host) "[$host]:${edit.port}" else "$host:${edit.port}"
                put("endpoint", ep)
            }
        }
        if (isProxy(server) && (edit.username != null || edit.password != null)) {
            val old = accountOf(server)
            val user = edit.username ?: old.first
            val pass = edit.password ?: old.second
            val nested = settings?.optJSONArray("servers")?.optJSONObject(0)
            (nested ?: settings)?.apply {
                listOf("users", "user", "pass").forEach(::remove)
                if (user.isNotEmpty() || pass.isNotEmpty()) {
                    if (nested != null) put("users", JSONArray().put(JSONObject().put("user", user).put("pass", pass)))
                    else { put("user", user); put("pass", pass) }
                }
            }
        }
        val ss = ob.optJSONObject("streamSettings")
        edit.sni?.trim()?.let { sni ->
            if (ob.optString("protocol") == "tuic") {
                ob.optJSONObject("settings")?.let { settings ->
                    if (sni.isEmpty()) settings.put("sni", host) else settings.put("sni", sni)
                }
            } else {
                ss?.optJSONObject("tlsSettings")?.let { tls ->
                    if (sni.isEmpty()) tls.remove("serverName") else tls.put("serverName", sni)
                }
                ss?.optJSONObject("realitySettings")?.let { reality ->
                    if (sni.isNotEmpty()) reality.put("serverName", sni)
                }
            }
        }
        edit.fingerprint?.trim()?.let { fp ->
            for (key in listOf("tlsSettings", "realitySettings")) {
                ss?.optJSONObject(key)?.let { obj ->
                    if (fp.isEmpty()) obj.remove("fingerprint") else obj.put("fingerprint", fp)
                }
            }
        }
        return server.copy(
            name = name,
            address = host,
            port = edit.port,
            outboundJson = ob.toString(),
            raw = "",
            notes = edit.notes.trim(),
            tags = edit.tags.split(Regex("""[\s,،]+""")).map { it.trimStart('#').lowercase(java.util.Locale.ROOT) }
                .filter(String::isNotBlank).distinct().joinToString(" ").also {
                    require(it.length<=256){ "Tags must fit in 256 characters." }
                },
        )
    }

    fun duplicateServer(server: ServerConfig): ServerConfig =
        server.copy(
            id = UUID.randomUUID().toString(),
            name = "${server.name} (Copy)",
            group = "",
        )

    fun exportShareLink(server: ServerConfig): String {
        if (server.raw.isNotBlank()) return server.raw
        val ob = runCatching { JSONObject(server.outboundJson) }.getOrNull() ?: return server.outboundJson
        val proto = ob.optString("protocol")
        // Fall back to an importable outbound when a URI would drop credentials or transport settings.
        val stream = ob.optJSONObject("streamSettings")
        val settings = ob.optJSONObject("settings")
        val tls = stream?.optString("security") == "tls"
        if (stream?.optString("network", "tcp")?.let { it != "tcp" && it != "raw" } == true ||
            stream?.optJSONObject("tlsSettings")?.has("alpn") == true ||
            settings?.has("port") == true || (proto == "socks" && tls) ||
            (proto == "http" && (settings?.has("headers") == true || fingerprintOf(server).isNotEmpty() ||
                sniOf(server).let { it.isNotEmpty() && it != server.address })) ||
            (proto == "trojan" && (stream?.optString("security") == "reality" || fingerprintOf(server).isNotBlank())) ||
            (proto == "vless" && settings?.optJSONArray("vnext")?.optJSONObject(0)?.optJSONArray("users")?.optJSONObject(0)?.optString("encryption", "none") != "none")
        ) return ob.put("tag", server.name).toString()
        val hostFmt = if (':' in server.address) "[${server.address}]" else server.address
        val label = URLEncoder.encode(server.name, "UTF-8").replace("+", "%20")
        return when (proto) {
            "vless" -> {
                val user = ob.optJSONObject("settings")?.optJSONArray("vnext")?.optJSONObject(0)
                    ?.optJSONArray("users")?.optJSONObject(0)
                val id = user?.optString("id", "").orEmpty()
                val flow = user?.optString("flow", "").orEmpty()
                val ss = ob.optJSONObject("streamSettings")
                val net = ss?.optString("network", "tcp") ?: "tcp"
                val sec = ss?.optString("security", "none") ?: "none"
                val params = mutableListOf("type=$net", "security=$sec", "encryption=none")
                if (flow.isNotEmpty()) params += "flow=$flow"
                sniOf(server).takeIf { it.isNotEmpty() }?.let { params += "sni=$it" }
                fingerprintOf(server).takeIf { it.isNotEmpty() }?.let { params += "fp=$it" }
                ss?.optJSONObject("realitySettings")?.optString("publicKey", "")?.takeIf { it.isNotEmpty() }
                    ?.let { params += "pbk=$it" }
                ss?.optJSONObject("realitySettings")?.optString("shortId", "")?.takeIf { it.isNotEmpty() }
                    ?.let { params += "sid=$it" }
                "vless://$id@$hostFmt:${server.port}?${params.joinToString("&")}#$label"
            }
            "trojan" -> {
                val pw = ob.optJSONObject("settings")?.optJSONArray("servers")?.optJSONObject(0)
                    ?.optString("password", "").orEmpty()
                val ss = ob.optJSONObject("streamSettings")
                val net = ss?.optString("network", "tcp") ?: "tcp"
                val sec = ss?.optString("security", "tls") ?: "tls"
                val params = mutableListOf("type=$net", "security=$sec")
                sniOf(server).takeIf { it.isNotEmpty() }?.let { params += "sni=$it" }
                "trojan://${URLEncoder.encode(pw, "UTF-8").replace("+", "%20")}@$hostFmt:${server.port}?${params.joinToString("&")}#$label"
            }
            "shadowsocks" -> {
                val s = ob.optJSONObject("settings")?.optJSONArray("servers")?.optJSONObject(0)
                val method = s?.optString("method", "aes-256-gcm") ?: "aes-256-gcm"
                val pw = s?.optString("password", "").orEmpty()
                val creds = Base64.encodeToString("$method:$pw".toByteArray(), Base64.URL_SAFE or Base64.NO_PADDING or Base64.NO_WRAP)
                "ss://$creds@$hostFmt:${server.port}#$label"
            }
            "socks", "http" -> {
                val (user, pass) = accountOf(server)
                Parser.proxyLink(if (proto == "socks") "socks5" else if (tls) "https" else "http",
                    server.name, server.address, server.port, user, pass)
            }
            else -> ob.put("tag", server.name).toString()
        }
    }

    private fun parseSemver(v: String): Triple<Int, Int, Int> {
        val clean = v.trim().removePrefix("v").substringBefore('-')
        val parts = clean.split('.')
        return Triple(
            parts.getOrNull(0)?.toIntOrNull() ?: 0,
            parts.getOrNull(1)?.toIntOrNull() ?: 0,
            parts.getOrNull(2)?.toIntOrNull() ?: 0,
        )
    }

    internal fun isNewer(latest: String, current: String): Boolean {
        val (lMaj, lMin, lPat) = parseSemver(latest)
        val (cMaj, cMin, cPat) = parseSemver(current)
        return when {
            lMaj != cMaj -> lMaj > cMaj
            lMin != cMin -> lMin > cMin
            lPat != cPat -> lPat > cPat
            "-beta." !in current -> false
            "-" !in latest -> true
            else -> (latest.substringAfter("-beta.").toIntOrNull() ?: 0) >
                (current.substringAfter("-beta.").toIntOrNull() ?: 0)
        }
    }

    suspend fun checkUpdate(
        context: Context,
        currentVersion: String,
        beta: Boolean = false,
    ): UpdateInfo = withContext(Dispatchers.IO) {
        val suffix = if (beta) "?per_page=20" else "/latest"
        val url = URL("https://api.github.com/repos/Ensanic/KadooBerry/releases$suffix")
        var last: Exception? = null
        for (open in updateConnections(context, url)) {
            val conn = open()
            conn.connectTimeout = 8000
            conn.readTimeout = 10000
            conn.setRequestProperty("User-Agent", "KadooBerry/$currentVersion (Android)")
            try {
                val body = conn.inputStream.bufferedReader(Charsets.UTF_8).use { it.readText() }
                val preferred = if (BuildConfig.BUILD_TYPE == "watch") "KadooBerry-WearOS.apk"
                    else preferredApk(android.os.Build.SUPPORTED_ABIS.toList())
                return@withContext if (beta) parseBetas(JSONArray(body), currentVersion, preferred)
                else parseRelease(JSONObject(body), currentVersion, preferred = preferred)
            } catch (e: Exception) { last = e } finally { conn.disconnect() }
        }
        throw last ?: error("Could not reach GitHub Releases.")
    }

    // Normal route first: when the VPN is connected, GitHub is reached through
    // the tunnel (fast, unfiltered), like other clients. Forcing the direct
    // non-VPN network made updates slow or unreachable on filtered networks.
    // The direct network stays as a fallback if the tunnel cannot reach GitHub.
    internal fun updateConnections(context: Context, url: URL): List<() -> HttpURLConnection> {
        val routes = mutableListOf<() -> HttpURLConnection>({ url.openConnection(Proxy.NO_PROXY) as HttpURLConnection })
        val manager = context.getSystemService(ConnectivityManager::class.java)
        val candidates = (listOfNotNull(manager.activeNetwork) + manager.allNetworks.toList())
            .distinct()
            .mapNotNull { candidate ->
                val caps = manager.getNetworkCapabilities(candidate) ?: return@mapNotNull null
                if (!caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_NOT_VPN) ||
                    !caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET)) return@mapNotNull null
                candidate to caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_VALIDATED)
            }
        val network = (candidates.firstOrNull { it.second } ?: candidates.firstOrNull())?.first
        if (network != null) routes += { network.openConnection(url, Proxy.NO_PROXY) as HttpURLConnection }
        return routes
    }

    const val RELEASES = "https://github.com/Ensanic/KadooBerry/releases"
    const val APK = "KadooBerry-Android-Universal.apk"

    private val abis = setOf("arm64-v8a", "armeabi-v7a", "x86_64")
    internal fun preferredApk(supported: List<String>): String =
        supported.firstOrNull { it in abis }?.let { "KadooBerry-Android-$it.apk" } ?: APK

    internal fun parseBetas(list: JSONArray, current: String, preferred: String = APK): UpdateInfo {
        var newest: UpdateInfo? = null
        for (i in 0 until list.length()) {
            val root = list.optJSONObject(i) ?: continue
            val item = runCatching { parseRelease(root, current, beta = true, preferred = preferred) }.getOrNull() ?: continue
            val previous = newest
            if (item.apkDigest != null && (previous == null || isNewer(item.latestVersion, previous.latestVersion)))
                newest = item
        }
        return requireNotNull(newest)
    }

    internal fun parseRelease(root: JSONObject, current: String, beta: Boolean = false, preferred: String = APK): UpdateInfo {
        val tag = root.getString("tag_name")
        val suffix = if (beta) "-beta[.][1-9][0-9]{0,7}" else ""
        require(tag.matches(Regex("v[0-9]{1,8}[.][0-9]{1,8}[.][0-9]{1,8}$suffix")))
        require(!root.optBoolean("draft") && root.optBoolean("prerelease") == beta)
        val latest = tag.removePrefix("v")
        val assets = root.optJSONArray("assets")
        fun digest(name: String) = (0 until (assets?.length() ?: 0)).firstNotNullOfOrNull { i ->
            val file = assets?.optJSONObject(i) ?: return@firstNotNullOfOrNull null
            if (file.optString("name") != name) return@firstNotNullOfOrNull null
            file.optString("digest").takeIf { it.matches(Regex("sha256:[0-9a-f]{64}")) }?.removePrefix("sha256:")
        }
        val asset = when {
            preferred == "KadooBerry-WearOS.apk" -> preferred
            abis.any { preferred == "KadooBerry-Android-$it.apk" } && digest(preferred) != null -> preferred
            else -> APK
        }
        return UpdateInfo(current, latest, isNewer(latest, current), "$RELEASES/tag/$tag",
            root.optString("body").take(32_768), digest(asset), digest("$asset.from-v$current.kdp.gz"), asset)
    }
}
