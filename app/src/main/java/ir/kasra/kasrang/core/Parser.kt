package ir.kasra.kasrang.core

import android.util.Base64
import ir.kasra.kasrang.data.ServerConfig
import org.json.JSONArray
import org.json.JSONObject
import org.yaml.snakeyaml.Yaml
import java.net.URI
import java.net.URLDecoder
import java.net.URLEncoder

/**
 * Parses anything that contains servers: share links (vless, vmess, trojan,
 * ss, http, socks, hysteria2, wireguard), subscription bodies (plain or base64),
 * Clash YAML, Xray JSON and sing-box JSON. Each result carries a ready-made
 * Xray outbound object.
 */
object Parser {

    data class Result(val servers: List<ServerConfig>, val detected: String)

    fun detectHint(text: String): String? {
        val t = text.trim()
        if (t.isEmpty()) return null
        return when {
            t.lines().any(::isHttpProxy) || PROXY_LINK.matches(t.lines().first().trim()) && !t.startsWith("http") ->
                "That looks like a proxy link."
            t.startsWith("http://") || t.startsWith("https://") -> "That looks like a subscription link."
            LINK_SCHEMES.any { t.startsWith(it) } -> "That looks like a server link."
            t.startsWith("{") -> "That looks like a JSON config."
            t.contains("proxies:") -> "That looks like a Clash config."
            isBase64(t) -> "That looks like a base64 subscription."
            else -> null
        }
    }

    private val LINK_SCHEMES = listOf(
        "vless://", "vmess://", "trojan://", "ss://", "hysteria2://", "hy2://", "tuic://", "wireguard://"
    )

    /** scheme, credentials, host, port, trailing slash or query, name */
    private val PROXY_LINK = Regex(
        "(https?|socks5h?|socks)://(?:([^/?#\\s]*)@)?(\\[[0-9a-f:.]+]|[^:@/?#\\s\\[\\]]+)(?::(\\d+))?(/?(?:\\?[^#]*)?)(?:#(.*))?",
        RegexOption.IGNORE_CASE,
    )

    /**
     * Subscriptions and HTTP proxies share a scheme. An address that is only a host
     * with a port or credentials is a proxy; anything with a path is a subscription.
     */
    fun isHttpProxy(line: String): Boolean {
        val (scheme, user, _, port, tail) = PROXY_LINK.matchEntire(line.trim())?.destructured ?: return false
        val bare = tail.isEmpty() || (tail == "/" && scheme.equals("http", true))
        return scheme.startsWith("http", true) && bare && (port.isNotEmpty() || user.isNotEmpty())
    }

    /**
     * Whether copied text is worth offering to import. An ordinary web address is not,
     * so an HTTPS link must look like a subscription.
     */
    fun isConfigLink(text: String): Boolean {
        val source = text.trim()
        if (source.isEmpty() || source.length > 200_000) return false
        if (Seal.isSealed(source)) return true
        val schemes = LINK_SCHEMES + listOf("socks://", "socks5://", "socks5h://")
        if (source.lineSequence().any { line -> schemes.any { line.trim().startsWith(it, true) } }) return true
        if (source.any(Char::isWhitespace)) return false
        val address = runCatching { java.net.URI(source) }.getOrNull() ?: return false
        if (isHttpProxy(source)) return !address.rawUserInfo.isNullOrEmpty()
        return address.scheme.equals("https", true) && (address.host.orEmpty().startsWith("sub.", true) ||
            address.path.orEmpty().lowercase().split('/').any {
                it.startsWith("sub") || it in setOf("clash", "v2ray", "singbox", "sing-box")
            })
    }

    /** Builds the share link for a proxy entered by hand, so both import paths use one parser. */
    fun proxyLink(scheme: String, name: String, host: String, port: Int, user: String, pass: String): String {
        val address = host.trim().removeSurrounding("[", "]")
        require(address.isNotEmpty() && address.length <= 253 && address.none { it.isWhitespace() || it in "/@?#%[]" }) {
            "Enter a hostname or IP address without http:// or a port."
        }
        require(port in 1..65535) { "Port must be between 1 and 65535." }
        fun enc(text: String) = URLEncoder.encode(text, "UTF-8").replace("+", "%20")
        val auth = if (user.isEmpty() && pass.isEmpty()) "" else "${enc(user)}:${enc(pass)}@"
        val label = if (name.isBlank()) "" else "#${enc(name.trim())}"
        return "$scheme://$auth${if (':' in address) "[$address]" else address}:$port$label"
    }

    fun parseText(text: String, group: String): Result {
        val t = text.trim()
        if (t.isEmpty()) return Result(emptyList(), "empty")

        if (t.lineSequence().firstOrNull { it.substringBefore('#').isNotBlank() }
                ?.substringBefore('#')?.trim().equals("[Interface]", true)) {
            return Result(listOfNotNull(runCatching { wireGuardFile(t, group) }.getOrNull()), "wireguard")
        }
        // JSON (Xray or sing-box)
        if (t.startsWith("{") || t.startsWith("[")) {
            runCatching { parseJsonConfig(t, group) }.getOrNull()?.let { if (it.isNotEmpty()) return Result(it, "json") }
        }
        // Clash YAML
        if (t.contains("proxies:")) {
            runCatching { parseClash(t, group) }.getOrNull()
                ?.let { if (it.isNotEmpty()) return Result(it, "clash") }
        }
        // Lines of links
        val fromLines = t.lines().mapNotNull { parseLink(it.trim(), group) }
        if (fromLines.isNotEmpty()) return Result(fromLines, "links")
        // Base64 subscription body
        if (isBase64(t)) {
            decodeBase64(t)?.let { decoded ->
                val inner = parseText(decoded, group)
                if (inner.servers.isNotEmpty()) return Result(inner.servers, "base64")
            }
        }
        return Result(emptyList(), "unknown")
    }

    fun parseLink(link: String, group: String): ServerConfig? {
        val t = link.trim()
        return runCatching {
            when {
                t.startsWith("vless://") -> parseVlessTrojan(t, group, vless = true)
                t.startsWith("trojan://") -> parseVlessTrojan(t, group, vless = false)
                t.startsWith("vmess://") -> parseVmess(t, group)
                t.startsWith("ss://") -> parseShadowsocks(t, group)
                t.startsWith("hysteria2://") || t.startsWith("hy2://") -> parseHysteria2(t, group)
                t.startsWith("tuic://") -> parseTuic(t, group)
                t.startsWith("wireguard://") -> parseWireGuard(t, group)
                else -> parseProxy(t, group)
            }
        }.getOrNull()
    }

    // ---------- helpers ----------

    private fun isBase64(t: String): Boolean {
        val s = t.replace("\\s".toRegex(), "")
        return s.length >= 16 && s.all { it.isLetterOrDigit() || it in "+/=_-" }
    }

    fun decodeBase64(t: String): String? {
        val s = t.trim().replace("\\s".toRegex(), "")
            .replace('-', '+').replace('_', '/')
        val padded = s + "=".repeat((4 - s.length % 4) % 4)
        return runCatching { String(Base64.decode(padded, Base64.DEFAULT), Charsets.UTF_8) }.getOrNull()
    }

    private fun dec(s: String?): String =
        if (s == null) "" else runCatching { URLDecoder.decode(s, "UTF-8") }.getOrDefault(s)

    private class LinkParts(val userInfo: String, val host: String, val port: Int,
                            val params: Map<String, String>, val name: String)

    private fun splitLink(link: String): LinkParts? {
        val uri = runCatching { URI(link) }.getOrNull() ?: return null
        val host = uri.host ?: return null
        val port = if (uri.port > 0) uri.port else 443
        val params = mutableMapOf<String, String>()
        uri.rawQuery?.split("&")?.forEach { kv ->
            val i = kv.indexOf('=')
            if (i > 0) params[dec(kv.substring(0, i))] = dec(kv.substring(i + 1))
            else if (kv.isNotEmpty()) params[dec(kv)] = ""
        }
        return LinkParts(dec(uri.rawUserInfo?.replace("+", "%2B")), host, port, params, dec(uri.rawFragment))
    }

    private fun streamSettings(p: Map<String, String>, defaultSecurity: String): JSONObject {
        val network = when (val n = p["type"]?.lowercase() ?: "tcp") {
            "tcp", "raw" -> "tcp"; "ws" -> "ws"; "grpc" -> "grpc"
            "httpupgrade" -> "httpupgrade"; "xhttp", "splithttp" -> "xhttp"
            "h2", "http" -> "h2"; "kcp" -> "kcp"; else -> n
        }
        val security = (p["security"] ?: defaultSecurity).lowercase()
        val ss = JSONObject().put("network", network).put("security", security)
        when (security) {
            "tls" -> ss.put("tlsSettings", JSONObject().apply {
                put("serverName", p["sni"] ?: p["host"] ?: "")
                p["fp"]?.let { put("fingerprint", it) }
                p["alpn"]?.let { put("alpn", JSONArray(it.split(","))) }
                if (p["allowInsecure"] == "1" || p["insecure"] == "1") put("allowInsecure", true)
            })
            "reality" -> ss.put("realitySettings", JSONObject().apply {
                put("serverName", p["sni"] ?: "")
                put("fingerprint", p["fp"] ?: "chrome")
                put("publicKey", p["pbk"] ?: "")
                put("shortId", p["sid"] ?: "")
                p["spx"]?.let { put("spiderX", it) }
            })
        }
        when (network) {
            "ws" -> ss.put("wsSettings", JSONObject().apply {
                put("path", p["path"] ?: "/")
                p["host"]?.let { put("headers", JSONObject().put("Host", it)) }
            })
            "grpc" -> ss.put("grpcSettings", JSONObject().apply {
                put("serviceName", p["serviceName"] ?: p["path"] ?: "")
                if (p["mode"] == "multi") put("multiMode", true)
            })
            "httpupgrade" -> ss.put("httpupgradeSettings", JSONObject().apply {
                put("path", p["path"] ?: "/")
                p["host"]?.let { put("host", it) }
            })
            "xhttp" -> ss.put("xhttpSettings", JSONObject().apply {
                put("path", p["path"] ?: "/")
                p["host"]?.let { put("host", it) }
                p["mode"]?.let { put("mode", it) }
            })
            "h2" -> ss.put("httpSettings", JSONObject().apply {
                put("path", p["path"] ?: "/")
                p["host"]?.let { put("host", JSONArray(listOf(it))) }
            })
            "tcp" -> if (p["headerType"] == "http") {
                ss.put("tcpSettings", JSONObject().put("header", JSONObject().apply {
                    put("type", "http")
                    put("request", JSONObject().apply {
                        put("path", JSONArray(listOf(p["path"] ?: "/")))
                        put("headers", JSONObject().put("Host", JSONArray(listOf(p["host"] ?: ""))))
                    })
                }))
            }
        }
        return ss
    }

    private fun summaryOf(p: Map<String, String>, defaultSecurity: String): String {
        val sec = (p["security"] ?: defaultSecurity).lowercase()
        val net = (p["type"] ?: "tcp").uppercase()
        val secLabel = when (sec) {
            "reality" -> "Reality"; "tls" -> "TLS"; "none", "" -> "No TLS"; else -> sec
        }
        return "$secLabel, $net"
    }

    // ---------- protocols ----------

    private fun parseVlessTrojan(link: String, group: String, vless: Boolean): ServerConfig? {
        val parts = splitLink(link) ?: return null
        val p = parts.params
        val outbound = JSONObject().apply {
            put("protocol", if (vless) "vless" else "trojan")
            put("settings", JSONObject().put("vnext", JSONArray().put(JSONObject().apply {
                put("address", parts.host); put("port", parts.port)
                put("users", JSONArray().put(JSONObject().apply {
                    if (vless) {
                        put("id", parts.userInfo)
                        put("encryption", p["encryption"] ?: "none")
                        p["flow"]?.takeIf { it.isNotEmpty() }?.let { put("flow", it) }
                    } else put("password", parts.userInfo)
                }))
            })))
            put("streamSettings", streamSettings(p, if (vless) "none" else "tls"))
        }
        return ServerConfig(
            name = parts.name.ifEmpty { parts.host },
            protocol = if (vless) "VLESS" else "TROJAN",
            address = parts.host, port = parts.port,
            summary = summaryOf(p, if (vless) "none" else "tls"),
            outboundJson = outbound.toString(), group = group, raw = link,
        )
    }

    private fun parseVmess(link: String, group: String): ServerConfig? {
        val jsonText = decodeBase64(link.removePrefix("vmess://")) ?: return null
        val j = JSONObject(jsonText)
        val p = mutableMapOf<String, String>()
        p["type"] = j.optString("net", "tcp")
        p["security"] = if (j.optString("tls") == "tls") "tls" else "none"
        j.optString("sni").takeIf { it.isNotEmpty() }?.let { p["sni"] = it }
        j.optString("host").takeIf { it.isNotEmpty() }?.let { p["host"] = it }
        j.optString("path").takeIf { it.isNotEmpty() }?.let { p["path"] = it }
        j.optString("fp").takeIf { it.isNotEmpty() }?.let { p["fp"] = it }
        if (j.optString("type") == "http") p["headerType"] = "http"
        val address = j.optString("add"); val port = j.optString("port").toIntOrNull() ?: 443
        val outbound = JSONObject().apply {
            put("protocol", "vmess")
            put("settings", JSONObject().put("vnext", JSONArray().put(JSONObject().apply {
                put("address", address); put("port", port)
                put("users", JSONArray().put(JSONObject().apply {
                    put("id", j.optString("id"))
                    put("alterId", j.optString("aid").toIntOrNull() ?: 0)
                    put("security", j.optString("scy", "auto"))
                }))
            })))
            put("streamSettings", streamSettings(p, "none"))
        }
        return ServerConfig(
            name = j.optString("ps", address), protocol = "VMESS",
            address = address, port = port, summary = summaryOf(p, "none"),
            outboundJson = outbound.toString(), group = group, raw = link,
        )
    }

    private fun parseShadowsocks(link: String, group: String): ServerConfig? {
        var rest = link.removePrefix("ss://")
        var name = ""
        val hash = rest.indexOf('#')
        if (hash >= 0) { name = dec(rest.substring(hash + 1)); rest = rest.substring(0, hash) }
        val q = rest.indexOf('?'); if (q >= 0) rest = rest.substring(0, q)
        val method: String; val password: String; val host: String; val port: Int
        if (rest.contains('@')) {
            val creds = decodeBase64(rest.substringBefore('@')) ?: dec(rest.substringBefore('@'))
            method = creds.substringBefore(':'); password = creds.substringAfter(':', "")
            val hp = rest.substringAfter('@')
            host = hp.substringBeforeLast(':').trim('[', ']')
            port = hp.substringAfterLast(':').toIntOrNull() ?: return null
        } else {
            val decoded = decodeBase64(rest) ?: return null
            // method:password@host:port
            val creds = decoded.substringBefore('@')
            method = creds.substringBefore(':'); password = creds.substringAfter(':', "")
            val hp = decoded.substringAfter('@')
            host = hp.substringBeforeLast(':').trim('[', ']')
            port = hp.substringAfterLast(':').toIntOrNull() ?: return null
        }
        val outbound = JSONObject().apply {
            put("protocol", "shadowsocks")
            put("settings", JSONObject().put("servers", JSONArray().put(JSONObject().apply {
                put("address", host); put("port", port)
                put("method", method); put("password", password)
            })))
        }
        return ServerConfig(
            name = name.ifEmpty { host }, protocol = "SS",
            address = host, port = port, summary = method,
            outboundJson = outbound.toString(), group = group, raw = link,
        )
    }

    private fun parseProxy(link: String, group: String): ServerConfig? {
        val (scheme, account, rawHost, rawPort, _, label) = PROXY_LINK.matchEntire(link)?.destructured ?: return null
        val http = scheme.startsWith("http", true)
        if (http && !isHttpProxy(link)) return null
        val tls = scheme.equals("https", true)
        val host = rawHost.removeSurrounding("[", "]")
        val port = if (rawPort.isEmpty()) { if (tls) 443 else if (http) 80 else 1080 } else rawPort.toInt()
        if (port !in 1..65535) return null
        // URLDecoder reads "+" as a space, which would corrupt passwords.
        fun part(text: String) = dec(text.replace("+", "%2B"))
        // Some clients share socks://base64(user:password)@host:port.
        val packed = if (http || ':' in account) null else decodeBase64(part(account))?.takeIf { ':' in it && '\uFFFD' !in it }
        val user = packed?.substringBefore(':') ?: part(account.substringBefore(':'))
        val pass = packed?.substringAfter(':') ?: part(account.substringAfter(':', ""))
        return ServerConfig(
            name = part(label).ifBlank { host }, protocol = if (http) "HTTP" else "SOCKS",
            address = host, port = port,
            summary = if (tls) "HTTPS" else if (http) "HTTP" else "SOCKS5",
            outboundJson = proxyOutbound(if (http) "http" else "socks", host, port, user, pass,
                if (tls) host else null).toString(),
            group = group, raw = link,
        )
    }

    private fun proxyOutbound(protocol: String, host: String, port: Int, user: String, pass: String,
                              tlsName: String? = null) = JSONObject().apply {
        put("protocol", protocol)
        put("settings", JSONObject().put("servers", JSONArray().put(JSONObject().apply {
            put("address", host); put("port", port)
            if (user.isNotEmpty() || pass.isNotEmpty()) {
                put("users", JSONArray().put(JSONObject().put("user", user).put("pass", pass)))
            }
        })))
        if (tlsName != null) put("streamSettings",
            streamSettings(mapOf("security" to "tls", "sni" to tlsName), "tls"))
    }

    private fun parseTuic(link: String, group: String): ServerConfig? {
        val part = splitLink(link) ?: return null
        val uuid = part.userInfo.substringBefore(':')
        val password = part.userInfo.substringAfter(':',"")
        require(java.util.UUID.fromString(uuid).toString().equals(uuid,true) && password.isNotEmpty())
        val host = part.host.removeSurrounding("[","]")
        val params = part.params
        val congestion = params["congestion_control"] ?: params["congestion"] ?: "cubic"
        val relay = params["udp_relay_mode"] ?: "native"
        require(congestion in listOf("cubic","new_reno","bbr") && relay in listOf("native","quic"))
        require(part.port in 1..65535)
        val settings = JSONObject().put("address",host).put("port",part.port)
            .put("uuid",uuid).put("password",password)
            .put("sni",params["sni"] ?: params["server_name"] ?: host)
            .put("congestion",congestion).put("relay",relay)
            .put("alpn",JSONArray((params["alpn"] ?: "h3").split(',').map { it.trim() }.filter { it.isNotEmpty() }.ifEmpty { listOf("h3") }))
        val out = JSONObject().put("protocol","tuic").put("settings",settings)
        return ServerConfig(name=part.name.ifBlank { host }, protocol="TUIC", address=host,
            port=part.port, summary="TUIC v5 · QUIC", outboundJson=out.toString(), group=group, raw=link)
    }

    private fun parseHysteria2(link: String, group: String): ServerConfig? {
        val normalized = link.replaceFirst("hy2://", "hysteria2://")
        val parts = splitLink(normalized) ?: return null
        val p = parts.params
        // Xray-core >= 25.x supports the hysteria outbound (version 2).
        val outbound = JSONObject().apply {
            put("protocol", "hysteria")
            put("settings", JSONObject().apply {
                put("version", 2)
                put("address", parts.host); put("port", parts.port)
            })
            put("streamSettings", JSONObject().apply {
                put("network", "hysteria")
                put("security", "tls")
                put("tlsSettings", JSONObject().apply {
                    put("serverName", p["sni"] ?: parts.host)
                    put("alpn", JSONArray(listOf("h3")))
                    if (p["insecure"] == "1") put("allowInsecure", true)
                })
                put("hysteriaSettings", JSONObject().apply {
                    put("version", 2)
                    put("auth", parts.userInfo)
                    p["obfs"]?.let { put("obfs", it) }
                    p["obfs-password"]?.let { put("obfsPassword", it) }
                })
            })
        }
        return ServerConfig(
            name = parts.name.ifEmpty { parts.host }, protocol = "HYSTERIA2",
            address = parts.host, port = parts.port, summary = "Hysteria2, UDP",
            outboundJson = outbound.toString(), group = group, raw = link,
        )
    }

    // Preserve each peer and its allowed routes. Never run wg-quick hooks or apply OS routing instructions.
    private fun wireGuardFile(text: String, group: String): ServerConfig {
        var section = 0
        val iface = mutableMapOf<String,String>()
        val peerFields = mutableListOf<MutableMap<String,String>>()
        var values = iface
        for (raw in text.lineSequence()) {
            val line = raw.substringBefore('#').trim()
            if (line.isEmpty()) continue
            when (line.lowercase()) {
                "[interface]" -> { require(section == 0); section = 1 }
                "[peer]" -> {
                    require(section >= 1 && peerFields.size < 128)
                    section = 2
                    values = mutableMapOf()
                    peerFields.add(values)
                }
                else -> {
                    require('=' in line)
                    val key = line.substringBefore('=').trim().lowercase()
                    val value = line.substringAfter('=').trim()
                    if (key in listOf("dns","table","saveconfig","preup","postup","predown","postdown","listenport","fwmark")) continue
                    require(if (section == 1) key in listOf("address","privatekey","mtu")
                        else key in listOf("publickey","endpoint","allowedips","persistentkeepalive","presharedkey"))
                    if (key in values) {
                        require(key == "address" || key == "allowedips")
                        values[key] = values.getValue(key) + "," + value
                    } else values[key] = value
                }
            }
        }
        fun key(name: String) = values.getValue(name).also {
            require(java.util.Base64.getDecoder().decode(it).size == 32)
        }
        fun ranges(name: String) = JSONArray(values.getValue(name).split(',').map {
            val ip = it.trim().substringBefore('/')
            val bits = it.trim().substringAfter('/', "").toInt()
            require(android.util.Patterns.IP_ADDRESS.matcher(ip).matches() ||
                (':' in ip && ip.all { c -> c in "0123456789abcdefABCDEF:." } &&
                    java.net.InetAddress.getByName(ip) is java.net.Inet6Address))
            require(bits in 0..(if (':' in ip) 128 else 32))
            "$ip/$bits"
        })
        val peers = JSONArray()
        val keys = mutableSetOf<String>()
        var firstHost = ""
        var firstPort = 0
        require(peerFields.isNotEmpty())
        for (fields in peerFields) {
            values = fields
            val endpoint = values.getValue("endpoint")
            val uri = java.net.URI("udp://$endpoint")
            val host = requireNotNull(uri.host).removeSurrounding("[", "]")
            require(uri.port in 1..65535 && uri.userInfo == null && uri.path.isNullOrEmpty() &&
                uri.query == null && uri.fragment == null)
            val peer = JSONObject().put("endpoint", endpoint).put("publicKey", key("publickey"))
                .put("allowedIPs", ranges("allowedips"))
            if ("presharedkey" in values) peer.put("preSharedKey", key("presharedkey"))
            values["persistentkeepalive"]?.let {
                peer.put("keepAlive", if (it.equals("off", true)) 0 else it.toInt().also { n -> require(n in 0..65535) })
            }
            require(keys.add(peer.getString("publicKey")))
            if (peers.length() == 0) { firstHost = host; firstPort = uri.port }
            peers.put(peer)
        }
        values = iface
        val settings = JSONObject().put("secretKey", key("privatekey")).put("address", ranges("address"))
            .put("peers", peers)
        iface["mtu"]?.let { settings.put("mtu", it.toInt().also { n -> require(n in 576..65535) }) }
        val config = JSONObject().put("protocol", "wireguard").put("settings", settings).toString()
        return ServerConfig(name = firstHost, protocol = "WIREGUARD", address = firstHost, port = firstPort,
            summary = "WireGuard, UDP", outboundJson = config, group = group, raw = config)
    }

    private fun parseWireGuard(link: String, group: String): ServerConfig? {
        val parts = splitLink(link) ?: return null
        val p = parts.params
        val outbound = JSONObject().apply {
            put("protocol", "wireguard")
            put("settings", JSONObject().apply {
                put("secretKey", dec(parts.userInfo))
                put("address", JSONArray((p["address"] ?: "172.16.0.2/32").split(",")))
                p["mtu"]?.toIntOrNull()?.let { put("mtu", it) }
                put("peers", JSONArray().put(JSONObject().apply {
                    put("publicKey", p["publickey"] ?: p["publicKey"] ?: "")
                    p["presharedkey"]?.let { put("preSharedKey", it) }
                    val host = parts.host.removeSurrounding("[", "]")
                    put("endpoint", if (':' in host) "[$host]:${parts.port}" else "$host:${parts.port}")
                    put("allowedIPs", JSONArray(listOf("0.0.0.0/0", "::/0")))
                    (p["keepalive"] ?: p["persistentkeepalive"])?.let {
                        put("keepAlive", it.toInt().also { n -> require(n in 0..65535) })
                    }
                }))
                p["reserved"]?.let { r ->
                    val bytes = r.split(",").map { it.trim().toInt() }
                    require(bytes.size == 3 && bytes.all { it in 0..255 })
                    put("reserved", JSONArray(bytes))
                }
            })
        }
        return ServerConfig(
            name = parts.name.ifEmpty { parts.host }, protocol = "WIREGUARD",
            address = parts.host, port = parts.port, summary = "WireGuard, UDP",
            outboundJson = outbound.toString(), group = group, raw = link,
        )
    }

    // ---------- JSON configs ----------

    private fun parseJsonConfig(text: String, group: String): List<ServerConfig>? {
        val outbounds = if (text.startsWith("[")) JSONArray(text) else {
            val root = JSONObject(text)
            root.optJSONArray("outbounds") ?: JSONArray().put(root)
        }
        val result = mutableListOf<ServerConfig>()
        for (i in 0 until outbounds.length()) {
            val ob = outbounds.optJSONObject(i) ?: continue
            val type = (ob.optString("protocol").ifEmpty { ob.optString("type") }).lowercase()
            if (type in listOf("freedom", "blackhole", "dns", "direct", "block", "selector", "urltest", "")) continue
            val converted = if (ob.has("protocol")) ob else singBoxToXray(ob) ?: continue
            val (addr, port) = outboundAddress(converted)
            if (addr.isBlank() || port !in 1..65535) continue
            result += ServerConfig(
                name = ob.optString("tag").ifEmpty { addr.ifEmpty { type.uppercase() } },
                protocol = type.uppercase().replace("SHADOWSOCKS", "SS"),
                address = addr, port = port,
                summary = outboundSummary(converted),
                outboundJson = converted.toString(), group = group, raw = "",
            )
        }
        return result
    }

    private fun outboundAddress(ob: JSONObject): Pair<String, Int> {
        val s = ob.optJSONObject("settings") ?: return "" to 0
        s.optJSONArray("vnext")?.optJSONObject(0)?.let {
            return it.optString("address") to it.optInt("port")
        }
        s.optJSONArray("servers")?.optJSONObject(0)?.let {
            return it.optString("address") to it.optInt("port")
        }
        if (s.has("address") && s.has("port")) return s.optString("address") to s.optInt("port")
        s.optJSONArray("peers")?.optJSONObject(0)?.optString("endpoint")?.let { ep ->
            return ep.substringBeforeLast(':').removeSurrounding("[", "]") to (ep.substringAfterLast(':').toIntOrNull() ?: 0)
        }
        return "" to 0
    }

    private fun outboundSummary(ob: JSONObject): String {
        val ss = ob.optJSONObject("streamSettings") ?: return ob.optString("protocol")
        val sec = ss.optString("security", "none")
        val net = ss.optString("network", "tcp")
        val secLabel = when (sec) { "reality" -> "Reality"; "tls" -> "TLS"; else -> "No TLS" }
        return "$secLabel, ${net.uppercase()}"
    }

    /** Minimal sing-box outbound -> Xray outbound conversion for common types. */
    private fun singBoxToXray(ob: JSONObject): JSONObject? {
        val type = ob.optString("type").lowercase()
        val server = ob.optString("server"); val port = ob.optInt("server_port")
        val tls = ob.optJSONObject("tls")
        val p = mutableMapOf<String, String>()
        p["type"] = ob.optJSONObject("transport")?.optString("type", "tcp") ?: "tcp"
        ob.optJSONObject("transport")?.let { tr ->
            tr.optString("path").takeIf { it.isNotEmpty() }?.let { p["path"] = it }
            tr.optJSONObject("headers")?.optString("Host")?.takeIf { it.isNotEmpty() }?.let { p["host"] = it }
            tr.optString("service_name").takeIf { it.isNotEmpty() }?.let { p["serviceName"] = it }
        }
        if (tls?.optBoolean("enabled") == true) {
            val reality = tls.optJSONObject("reality")
            if (reality?.optBoolean("enabled") == true) {
                p["security"] = "reality"
                p["pbk"] = reality.optString("public_key")
                p["sid"] = reality.optString("short_id")
            } else p["security"] = "tls"
            p["sni"] = tls.optString("server_name")
            tls.optJSONObject("utls")?.optString("fingerprint")?.let { p["fp"] = it }
            if (tls.optBoolean("insecure")) p["allowInsecure"] = "1"
        }
        return when (type) {
            "vless", "vmess", "trojan" -> JSONObject().apply {
                put("protocol", type)
                put("settings", JSONObject().put("vnext", JSONArray().put(JSONObject().apply {
                    put("address", server); put("port", port)
                    put("users", JSONArray().put(JSONObject().apply {
                        when (type) {
                            "vless" -> { put("id", ob.optString("uuid")); put("encryption", "none")
                                ob.optString("flow").takeIf { it.isNotEmpty() }?.let { put("flow", it) } }
                            "vmess" -> { put("id", ob.optString("uuid")); put("alterId", ob.optInt("alter_id"))
                                put("security", ob.optString("security", "auto")) }
                            else -> put("password", ob.optString("password"))
                        }
                    }))
                })))
                put("streamSettings", streamSettings(p, if (type == "trojan") "tls" else "none"))
            }
            "shadowsocks" -> JSONObject().apply {
                put("protocol", "shadowsocks")
                put("settings", JSONObject().put("servers", JSONArray().put(JSONObject().apply {
                    put("address", server); put("port", port)
                    put("method", ob.optString("method")); put("password", ob.optString("password"))
                })))
            }
            "socks", "http" -> proxyOutbound(type, server, port, ob.optString("username"), ob.optString("password"),
                if (tls?.optBoolean("enabled") == true) p["sni"].orEmpty().ifEmpty { server } else null)
            else -> null
        }
    }

    // ---------- Clash YAML ----------

    @Suppress("UNCHECKED_CAST")
    private fun parseClash(text: String, group: String): List<ServerConfig> {
        val root = Yaml(org.yaml.snakeyaml.constructor.SafeConstructor(org.yaml.snakeyaml.LoaderOptions())).load<Map<String, Any?>>(text) ?: return emptyList()
        val proxies = root["proxies"] as? List<Map<String, Any?>> ?: return emptyList()
        return proxies.mapNotNull { px ->
            runCatching { clashProxy(px, group) }.getOrNull()
        }
    }

    private fun clashProxy(px: Map<String, Any?>, group: String): ServerConfig? {
        val type = (px["type"] as? String)?.lowercase() ?: return null
        val name = px["name"]?.toString() ?: "Server"
        val server = px["server"]?.toString() ?: return null
        val port = (px["port"] as? Number)?.toInt() ?: 443
        val p = mutableMapOf<String, String>()
        p["type"] = when (px["network"]?.toString()?.lowercase()) {
            "ws" -> "ws"; "grpc" -> "grpc"; "h2" -> "h2"; else -> "tcp"
        }
        val reality = px["reality-opts"] as? Map<*, *>
        when {
            reality != null -> {
                p["security"] = "reality"
                p["pbk"] = reality["public-key"]?.toString() ?: ""
                p["sid"] = reality["short-id"]?.toString() ?: ""
                p["sni"] = px["servername"]?.toString() ?: ""
                p["fp"] = px["client-fingerprint"]?.toString() ?: "chrome"
            }
            px["tls"] == true -> {
                p["security"] = "tls"
                p["sni"] = (px["sni"] ?: px["servername"])?.toString() ?: ""
                if (px["skip-cert-verify"] == true) p["allowInsecure"] = "1"
            }
            else -> p["security"] = "none"
        }
        (px["ws-opts"] as? Map<*, *>)?.let { ws ->
            p["path"] = ws["path"]?.toString() ?: "/"
            (ws["headers"] as? Map<*, *>)?.get("Host")?.let { p["host"] = it.toString() }
        }
        (px["grpc-opts"] as? Map<*, *>)?.let { p["serviceName"] = it["grpc-service-name"]?.toString() ?: "" }

        fun vnext(user: JSONObject) = JSONObject().apply {
            put("settings", JSONObject().put("vnext", JSONArray().put(JSONObject().apply {
                put("address", server); put("port", port)
                put("users", JSONArray().put(user))
            })))
            put("streamSettings", streamSettings(p, "none"))
        }
        val outbound: JSONObject
        val protocol: String
        when (type) {
            "vless" -> { protocol = "VLESS"; outbound = vnext(JSONObject().apply {
                put("id", px["uuid"]?.toString() ?: ""); put("encryption", "none")
                px["flow"]?.toString()?.takeIf { it.isNotEmpty() }?.let { put("flow", it) }
            }).put("protocol", "vless") }
            "vmess" -> { protocol = "VMESS"; outbound = vnext(JSONObject().apply {
                put("id", px["uuid"]?.toString() ?: "")
                put("alterId", (px["alterId"] as? Number)?.toInt() ?: 0)
                put("security", px["cipher"]?.toString() ?: "auto")
            }).put("protocol", "vmess") }
            "trojan" -> { protocol = "TROJAN"; outbound = vnext(JSONObject()
                .put("password", px["password"]?.toString() ?: "")).put("protocol", "trojan") }
            "ss" -> { protocol = "SS"; outbound = JSONObject().apply {
                put("protocol", "shadowsocks")
                put("settings", JSONObject().put("servers", JSONArray().put(JSONObject().apply {
                    put("address", server); put("port", port)
                    put("method", px["cipher"]?.toString() ?: "")
                    put("password", px["password"]?.toString() ?: "")
                })))
            } }
            "socks5", "http" -> {
                protocol = if (type == "http") "HTTP" else "SOCKS"
                outbound = proxyOutbound(if (type == "http") "http" else "socks", server, port,
                    px["username"]?.toString().orEmpty(), px["password"]?.toString().orEmpty(),
                    if (px["tls"] == true) p["sni"].orEmpty().ifEmpty { server } else null)
            }
            "hysteria2" -> {
                val link = "hysteria2://${px["password"]}@$server:$port?sni=${px["sni"] ?: server}" +
                    if (px["skip-cert-verify"] == true) "&insecure=1" else ""
                return parseHysteria2(link, group)?.copy(name = name)
            }
            "wireguard" -> { protocol = "WIREGUARD"; outbound = JSONObject().apply {
                put("protocol", "wireguard")
                put("settings", JSONObject().apply {
                    put("secretKey", px["private-key"]?.toString() ?: "")
                    put("address", JSONArray(listOf(
                        (px["ip"]?.toString() ?: "172.16.0.2") + "/32")))
                    put("peers", JSONArray().put(JSONObject().apply {
                        put("publicKey", px["public-key"]?.toString() ?: "")
                        px["pre-shared-key"]?.let { put("preSharedKey", it.toString()) }
                        put("endpoint", "$server:$port")
                        put("allowedIPs", JSONArray(listOf("0.0.0.0/0", "::/0")))
                    }))
                })
            } }
            else -> return null
        }
        return ServerConfig(
            name = name, protocol = protocol, address = server, port = port,
            summary = if (protocol == "SS") (px["cipher"]?.toString() ?: "") else summaryOf(p, "none"),
            outboundJson = outbound.toString(), group = group, raw = "",
        )
    }
}
