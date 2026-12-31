package ir.kasra.kasrang.core

import ir.kasra.kasrang.data.ConnMode
import ir.kasra.kasrang.data.ServerConfig
import ir.kasra.kasrang.data.Settings
import org.json.JSONArray
import org.json.JSONObject

object XrayConfig {

    // Convert the runtime copy only. Saved share links and backups stay portable.
    internal fun runtimeOutbound(raw: String): JSONObject {
        val outbound = JSONObject(raw).put("tag", "proxy")
        val key = when (outbound.optString("protocol")) {
            "vless", "vmess" -> "vnext"
            "socks", "http", "trojan", "shadowsocks" -> "servers"
            else -> return outbound
        }
        val settings = outbound.optJSONObject("settings") ?: return outbound
        for (field in listOf(key, "users")) {
            val rows = settings.remove(field) as? JSONArray ?: continue
            val row = rows.optJSONObject(0) ?: continue
            row.keys().forEach { settings.put(it, row.get(it)) }
        }
        return outbound
    }

    internal fun withDoq(raw:String,forward:Int,local:Int):String {
        val config=JSONObject(raw)
        config.getJSONObject("dns").put("servers",JSONArray().put("tcp+local://127.0.0.1:$local"))
        config.getJSONArray("inbounds").put(JSONObject().apply {
            put("tag","encrypted-dns")
            put("listen","127.0.0.1")
            put("port",forward)
            put("protocol","dokodemo-door")
            put("settings",JSONObject().put("network","udp").put("address","94.140.14.14").put("port",853))
        })
        val routing=config.getJSONObject("routing")
        val rules=routing.getJSONArray("rules")
        val updated=JSONArray().put(JSONObject().put("type","field")
            .put("inboundTag",JSONArray().put("encrypted-dns")).put("outboundTag","proxy"))
        for(i in 0 until rules.length()) updated.put(rules.get(i))
        routing.put("rules",updated)
        return config.toString()
    }

    fun chainCompatible(server: ServerConfig): Boolean = runCatching {
        val out=JSONObject(server.outboundJson)
        val stream=out.optJSONObject("streamSettings")
        val network=stream?.optString("network")?.lowercase(java.util.Locale.ROOT)
        val alpn=stream?.optJSONObject("tlsSettings")?.optJSONArray("alpn")
        val hasH3=alpn!=null && (0 until alpn.length()).any { alpn.optString(it).equals("h3", ignoreCase = true) }
        out.optString("protocol") in setOf("vmess","vless","trojan","shadowsocks","http","socks") &&
            network !in setOf("kcp","mkcp","quic","hysteria") && !hasH3 &&
            !out.has("proxySettings") && stream?.optJSONObject("sockopt")?.has("dialerProxy") != true
    }.getOrDefault(false)

    fun build(server: ServerConfig, settings: Settings, mode: ConnMode, forPing: Boolean = false,
              dns: List<String> = settings.vpnDns, pingPort: Int = 0, chain: List<ServerConfig> = emptyList()): String {
        val socksPort = if (forPing) pingPort else settings.proxyPort
        val inbounds = JSONArray()
        val bridge = !forPing && mode == ConnMode.LOCAL_PROXY && settings.vpnBridge
        val direct = if (forPing || bridge || !settings.ipRulesEnabled) emptyList() else
            settings.directCountries.sorted().map { "geoip:${it.lowercase()}" } +
                settings.directNetworks.sorted()
        // Preserve the actual destination IP for range matching. Hostnames from
        // local proxy clients are handled by IPOnDemand below.
        val ads = !forPing && settings.domainRulesEnabled && settings.blockAds
        val domains = !forPing && settings.domainRulesEnabled &&
            (settings.directDomains.isNotEmpty() || settings.blockedDomains.isNotEmpty() || ads)
        val sniff = when {
            domains -> sniffing().put("routeOnly", true)
            direct.isEmpty() -> sniffing()
            else -> JSONObject().put("enabled", false)
        }

        if (mode == ConnMode.TUN && !forPing) {
            // Android's VpnService.Builder already configures the TUN address,
            // routes, and DNS. Setting autoSystemRoutingTable/gateway/dns here
            // makes Xray call netlinkrib (permission denied on Android 11+).
            inbounds.put(JSONObject().apply {
                put("tag", "tun")
                put("protocol", "tun")
                put("settings", JSONObject().apply {
                    put("name", "kasrang0")
                    put("mtu", 1500)
                    put("userLevel", 0)
                })
                put("sniffing", sniff)
            })
        }
        val listenAddr = if (forPing) "127.0.0.1" else settings.proxyAddress(mode)
        if (listenAddr != null) {
            inbounds.put(JSONObject().apply {
                put("tag", "socks-in")
                put("listen", listenAddr)
                put("port", socksPort)
                put("protocol", "socks")
                put("settings", JSONObject().put("udp", true).put("auth", "noauth"))
                put("sniffing", sniff)
            })
            if (!forPing) {
                inbounds.put(JSONObject().apply {
                    put("tag", "http-in")
                    put("listen", listenAddr)
                    put("port", settings.proxyPort + 1)
                    put("protocol", "http")
                    put("settings", JSONObject())
                    put("sniffing", sniff)
                })
            }
        }

        val proxyOut = runtimeOutbound(server.outboundJson)
        val outbounds = JSONArray()
            .put(proxyOut)
            .put(JSONObject().put("tag", "direct").put("protocol", "freedom")
                .put("streamSettings", JSONObject().put("sockopt", JSONObject().put("domainStrategy", "UseIP"))))
            .put(JSONObject().put("tag", "block").put("protocol", "freedom")
                .put("settings", JSONObject().put("firewall", JSONArray().put(JSONObject().put("action", "block")))))
            .put(JSONObject().put("tag", "dns-out").put("protocol", "dns")
                .put("settings", JSONObject()))

        chain.forEachIndexed { index, hop ->
            require(chainCompatible(hop)) { "Choose distinct TCP-compatible servers." }
            val out = runtimeOutbound(hop.outboundJson)
            if (index > 0) {
                val stream = out.optJSONObject("streamSettings") ?: JSONObject()
                val socket = stream.optJSONObject("sockopt") ?: JSONObject()
                socket.put("dialerProxy","hop-$index")
                out.put("streamSettings",stream.put("sockopt",socket))
            }
            if (index == chain.lastIndex) outbounds.put(0,out.put("tag","proxy"))
            else outbounds.put(out.put("tag","hop-${index+1}"))
        }

        if (settings.udpPriority && !forPing) {
            // Linux SO_PRIORITY 6 is the highest unprivileged queue priority.
            val physical = if(chain.isEmpty()) proxyOut else outbounds.getJSONObject(4)
            val stream = physical.optJSONObject("streamSettings") ?: JSONObject()
            val sock = stream.optJSONObject("sockopt") ?: JSONObject()
            val options = sock.optJSONArray("customSockopt") ?: JSONArray()
            options.put(JSONObject().put("network","udp").put("level","1").put("opt","12")
                .put("type","int").put("value","6"))
            physical.put("streamSettings",stream.put("sockopt",sock.put("customSockopt",options)))
        }

        val rules = JSONArray()
        if (direct.isNotEmpty() || domains || settings.vpnDoh) {
            // Keep resolver traffic out of recursive hostname lookups. A user
            // bypass also takes precedence over the tunnel's UDP/443 block.
            rules.put(JSONObject().apply {
                put("type", "field")
                put("inboundTag", JSONArray(listOf("dns-in")))
                put("outboundTag", "proxy")
            })
        }
        rules.put(JSONObject().apply {
            put("type", "field"); put("port", 53); put("outboundTag", "dns-out")
        })
        if (ads) {
            rules.put(JSONObject().apply {
                put("type", "field")
                put("domain", JSONArray(listOf("geosite:category-ads-all")))
                put("outboundTag", "block")
            })
        }
        if (domains) {
            for ((names, tag) in listOf(settings.blockedDomains to "block", settings.directDomains to "direct")) {
                if (bridge && tag == "direct") continue
                if (names.isNotEmpty()) rules.put(JSONObject().apply {
                    put("type", "field")
                    put("domain", JSONArray(names.sorted().map { "domain:$it" }))
                    put("outboundTag", tag)
                })
            }
        }
        if (direct.isNotEmpty()) {
            rules.put(JSONObject().apply {
                put("type", "field")
                put("ip", JSONArray(direct))
                put("outboundTag", "direct")
            })
        }
        if (settings.blockQuic) {
            rules.put(JSONObject().apply {
                put("type", "field"); put("network", "udp"); put("port", 443)
                put("outboundTag", "block")
            })
        }
        rules.put(JSONObject().apply {
            put("type", "field")
            put("ip", JSONArray(listOf("geoip:private")))
            put("outboundTag", if (bridge) "block" else "direct")
        })
        rules.put(JSONObject().apply {
            put("type", "field"); put("network", "tcp,udp"); put("outboundTag", "proxy")
        })

        val root = JSONObject().apply {
            put("log", JSONObject().apply {
                put("loglevel", settings.logLevel.id)
                put("access", "none")
            })
            put("dns", JSONObject().apply {
                if (domains) {
                    val blocked = JSONObject()
                    fun sink(pattern: String) {
                        blocked.put(pattern, JSONArray(listOf("0.0.0.0", "::")))
                    }
                    if (ads) sink("geosite:category-ads-all")
                    settings.blockedDomains.forEach { sink("domain:$it") }
                    if (blocked.length() > 0) put("hosts", blocked)
                }
                put("servers", JSONArray(dns))
                put("queryStrategy", if (settings.ipv6) "UseIP" else "UseIPv4")
                put("tag", "dns-in")
            })
            put("inbounds", inbounds)
            put("outbounds", outbounds)
            put("routing", JSONObject().apply {
                put("domainStrategy", if (direct.isEmpty()) "IPIfNonMatch" else "IPOnDemand")
                put("rules", rules)
            })
            if (!forPing && !settings.ultraLowUsage) {
                put("stats", JSONObject())
            }
            put("policy", JSONObject().apply {
                put("levels", JSONObject().put("0", JSONObject().apply {
                    put("connIdle", 300)
                    put("uplinkOnly", 1)
                    put("downlinkOnly", 1)
                }))
                if (!forPing && !settings.ultraLowUsage) {
                    put("system", JSONObject().apply {
                        put("statsOutboundUplink", true)
                        put("statsOutboundDownlink", true)
                    })
                }
            })
        }
        if (settings.vpnDoh) {
            root.getJSONObject("dns").put("servers", JSONArray(dns.map { ip ->
                val host = if (':' in ip) "[$ip]" else ip
                "https://$host/dns-query"
            }))
        } else if ((!server.protocol.equals("TUIC", true) && ServerTools.isProxy(server)) || chain.any { ServerTools.isProxy(it) }) dnsWithoutUdp(root.getJSONObject("dns"))
        return root.toString()
    }

    /**
     * HTTP proxies cannot carry UDP and many SOCKS proxies refuse it, so names are
     * looked up over TCP. DNS over HTTPS covers proxies that only allow port 443.
     */
    private fun dnsWithoutUdp(dns: JSONObject) {
        val servers = dns.getJSONArray("servers")
        val hosts = (0 until servers.length()).map { servers.getString(it) }.map { if (':' in it) "[$it]" else it }
        dns.put("servers", JSONArray(hosts.flatMap { listOf("tcp://$it", "https://$it/dns-query") }))
        dns.put("enableParallelQuery", true)
    }

    private fun sniffing() = JSONObject().apply {
        put("enabled", true)
        put("destOverride", JSONArray(listOf("http", "tls", "quic")))
        put("routeOnly", false)
    }

    /** Human security description for the Home card. */
    fun securityText(server: ServerConfig?): Pair<String, String> {
        if (server == null) return "No server selected" to "Import a server or a subscription to get started."
        val ob = runCatching { JSONObject(server.outboundJson) }.getOrNull()
        val sec = ob?.optJSONObject("streamSettings")?.optString("security", "") ?: ""
        return when {
            sec == "reality" -> "Looks secure" to
                "Reality: encrypted and disguised as a visit to a real website."
            sec == "tls" -> "Looks secure" to
                "TLS: encrypted, looks like normal HTTPS traffic."
            server.protocol == "WIREGUARD" -> "Looks secure" to
                "WireGuard: modern encrypted tunnel over UDP."
            server.protocol == "HYSTERIA2" -> "Looks secure" to
                "Hysteria2: encrypted QUIC-based tunnel, fast on lossy networks."
            server.protocol == "TUIC" -> "Looks secure" to
                "TUIC v5: encrypted QUIC-based tunnel."
            server.protocol == "SS" -> "Encrypted" to
                "Shadowsocks (${server.summary}): encrypted, but no TLS camouflage."
            server.protocol == "HTTP" || server.protocol == "SOCKS" -> "Not encrypted" to
                "This proxy does not encrypt your traffic. Only sites and apps that use HTTPS stay private."
            else -> "Not camouflaged" to
                "This server has no TLS/Reality layer; traffic is proxied but easier to fingerprint."
        }
    }
}
