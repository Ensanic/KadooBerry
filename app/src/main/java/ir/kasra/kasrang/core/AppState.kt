package ir.kasra.kasrang.core

import android.content.Context
import androidx.compose.runtime.mutableStateListOf
import ir.kasra.kasrang.data.ServerConfig
import ir.kasra.kasrang.data.Settings
import ir.kasra.kasrang.data.Store
import ir.kasra.kasrang.data.Subscription
import ir.kasra.kasrang.data.SubscriptionUsage
import ir.kasra.kasrang.data.SubscriptionRevision
import ir.kasra.kasrang.data.SUBSCRIPTION_HISTORY_LIMIT
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.withContext
import java.net.HttpURLConnection
import java.net.URL

/** Single source of truth for servers/subscriptions; persists via Store. */
class AppState(context: Context) {
    val settings = Settings(context)
    val features = FeatureStore(context)
    private val store = Store(context)
    val servers = mutableStateListOf<ServerConfig>()
    val subscriptions = mutableStateListOf<Subscription>()

    init {
        val (s, u) = store.load()
        servers.addAll(s)
        subscriptions.addAll(u)
    }

    // Serialize writes and finish an accepted change even when its tab goes away.
    private val subscriptionChange = Mutex()
    private val disk = Dispatchers.IO.limitedParallelism(1)

    suspend fun persist() = withContext(disk + NonCancellable) {
        store.save(servers.toList(), subscriptions.toList(), settings.encryptServers)
    }

    fun selected(): ServerConfig? {
        val id = settings.selectedServerId
        val current = servers.toList()
        return current.firstOrNull { it.id == id } ?: current.firstOrNull()
    }

    fun select(server: ServerConfig) {
        settings.selectedServerId = server.id
    }

    internal suspend fun addServers(new: List<ServerConfig>): Int {
        // de-duplicate by raw link / outbound
        val existing = servers.map { it.raw.ifEmpty { it.outboundJson } }.toHashSet()
        val fresh = new.filter { existing.add(it.raw.ifEmpty { it.outboundJson }) }
        servers.addAll(fresh)
        if (settings.selectedServerId == null) fresh.firstOrNull()?.let { select(it) }
        persist()
        return fresh.size
    }

    suspend fun deleteServer(server: ServerConfig) {
        servers.remove(server)
        settings.updateFavorites(settings.favorites - server.id)
        if (settings.selectedServerId == server.id) settings.selectedServerId = servers.firstOrNull()?.id
        persist()
    }

    suspend fun updateServer(edit: ServerEdit) {
        val idx = servers.indexOfFirst { it.id == edit.id }
        require(idx >= 0) { "Unknown server." }
        servers[idx] = ServerTools.editServer(servers[idx], edit)
        persist()
    }

    suspend fun duplicateServer(server: ServerConfig): ServerConfig {
        val copy = ServerTools.duplicateServer(server)
        servers.add(copy)
        persist()
        return copy
    }

    /** Picks the next available server for auto-failover (returns null if disabled or Ultra Low Usage is on). */
    fun nextFailoverServer(currentId: String?): ServerConfig? {
        if (settings.chain.isNotEmpty() || !settings.autoFailover || settings.ultraLowUsage || servers.size < 2) return null
        val list = servers.toList()
        val idx = list.indexOfFirst { it.id == currentId }.coerceAtLeast(0)
        return list[(idx + 1) % list.size]
    }

    /** Refreshes all subscriptions if the configured interval has elapsed (skipped in Ultra Low Usage mode). */
    suspend fun refreshDueSubscriptions(): Int {
        val hours = settings.subAutoRefreshHours
        if (hours <= 0 || settings.ultraLowUsage || subscriptions.isEmpty()) return 0
        val now = System.currentTimeMillis()
        var updated = 0
        for (sub in subscriptions.toList()) {
            if (!sub.refreshDue(now, hours) || settings.ultraLowUsage || settings.subAutoRefreshHours != hours) continue
            val (count, err) = refreshSubscription(sub)
            if (err == null && count > 0) updated++
        }
        return updated
    }

    fun applyConnectionProfile(id: String) {
        val p = features.findProfile(id) ?: throw IllegalArgumentException("Unknown profile.")
        p.serverId?.let { sid ->
            if (settings.chain.isEmpty() || settings.chain.last() == sid) {
                servers.firstOrNull { it.id == sid }?.let { select(it) }
            }
        }
        settings.updateMode(if (p.tun) ir.kasra.kasrang.data.ConnMode.TUN else ir.kasra.kasrang.data.ConnMode.LOCAL_PROXY)
        settings.updateUltraLowUsage(p.ultraLowUsage)
        settings.updateBlockAds(p.blockAds)
        settings.updateBlockQuic(p.blockQuic)
        settings.updateUdpPriority(p.id=="preset-gaming")
        settings.updateIpv6(p.ipv6)
        settings.updateDns(p.dns)
        settings.updateVpnDoq(false)
        settings.updateVpnDoh(false)
        settings.updateTimer(p.timerMinutes)
        settings.updateIpRulesEnabled(p.ipRulesEnabled)
        settings.updateDomainRulesEnabled(p.domainRulesEnabled)
        settings.applyPreset(RoutePreset(p.directCountries, p.directNetworks, p.directDomains, p.blockedDomains))
    }

    fun widgetSnapshot(): WidgetSnapshot {
        val s = ConnectionController.session
        val srv = s.server ?: selected()
        val traffic = if (s.phase == Phase.Connected && !settings.ultraLowUsage)
            features.trafficHistory.latest() else null
        val elapsed = if (s.phase == Phase.Connected && s.since > 0L) (System.currentTimeMillis() - s.since) / 1000L else 0L
        val budgetPct = srv?.id?.let { features.budgets()[it] }?.takeIf { it.enabled && it.limitBytes > 0L }?.percent
        return WidgetSnapshot(
            phase = s.phase,
            serverName = srv?.name.orEmpty(),
            elapsedSec = elapsed,
            upBps = traffic?.upBps ?: 0L,
            downBps = traffic?.downBps ?: 0L,
            resumeAtMs = s.resumeAtMs,
            ultraLowUsage = settings.ultraLowUsage,
            budgetPercent = budgetPct,
        )
    }

    fun exportPortableBackup(password: String): String = PortableBackup.export(password, this)

    suspend fun importPortableBackup(password: String, envelopeJson: String) {
        val root = withContext(Dispatchers.Default) { PortableBackup.decrypt(password, envelopeJson) }
        require(root.getInt("version") == 1)
        require(!ConnectionController.session.active) { "Disconnect before restoring." }
        val prefs = root.getJSONObject("preferences")
        require(prefs.optInt("port", 10808) in 1024..65534)
        // Validate preferences before mutating any in-memory state.
        val dnsValue = if (prefs.has("dns")) prefs.getString("dns").also {
            require(it.isNotBlank() && it.trim().all { ch -> ch.isDigit() || ch == '.' || ch == ':' || ch in 'a'..'f' || ch in 'A'..'F' }) {
                "Enter a DNS server IP address."
            }
        } else null
        val dnsList = prefs.optJSONArray("dnsServers")?.let { ir.kasra.kasrang.data.DnsServer.list(it) }
        val ipv6Value = if (prefs.has("ipv6")) prefs.getBoolean("ipv6") else null
        val blockQuicValue = if (prefs.has("blockQuic")) prefs.getBoolean("blockQuic") else null
        val timerValue = if (prefs.has("timer")) prefs.getInt("timer").also {
            require(it in listOf(0, 15, 30, 60)) { "Invalid timer duration." }
        } else null
        val pingUrlValue = if (prefs.has("pingUrl")) prefs.getString("pingUrl").also {
            val u = runCatching { java.net.URI(it) }.getOrNull()
            require(u?.scheme == "https" && !u.host.isNullOrBlank()) { "Use an HTTPS test URL." }
        } else null
        val tunValue = if (prefs.has("tun")) prefs.getBoolean("tun") else null
        val portValue = if (prefs.has("port")) prefs.getInt("port") else null
        val ultraLowValue = if (prefs.has("ultraLowUsage")) prefs.getBoolean("ultraLowUsage") else null
        val autoFailoverValue = if (prefs.has("autoFailover")) prefs.getBoolean("autoFailover") else null
        val autoReconnectValue = if (prefs.has("autoReconnect")) prefs.getBoolean("autoReconnect") else null
        val subHoursValue = if (prefs.has("subAutoRefreshHours")) prefs.getInt("subAutoRefreshHours").takeIf { it in listOf(0, 6, 12, 24) } else null
        // Decode every rule before replacing servers or writing any settings.
        val applyRules: (() -> Unit)? = if (!prefs.has("rules")) null else {
            val r = prefs.getJSONObject("rules")
            fun flag(key: String) = if (r.has(key)) r.getBoolean(key) else null
            fun strings(key: String): Set<String> {
                if (!r.has(key)) return emptySet()
                val values = r.getJSONArray(key)
                return List(values.length()) { values.get(it) as? String ?: error("Invalid $key rule.") }.toSet()
            }
            val ip = flag("ipEnabled")
            val domains = flag("domainsEnabled")
            val ads = flag("blockAds")
            val split = if (r.has("androidSplitMode")) {
                ir.kasra.kasrang.data.SplitMode.valueOf(r.getString("androidSplitMode"))
            } else null
            val bypass = strings("androidBypassApps")
            val only = strings("androidOnlyApps")
            val preset = RoutePreset(strings("countries"), strings("networks"), strings("direct"), strings("blocked"))
            fun applyValidatedRules() {
                ip?.let(settings::updateIpRulesEnabled)
                domains?.let(settings::updateDomainRulesEnabled)
                ads?.let(settings::updateBlockAds)
                if (split != null) {
                    settings.updateBypassApps(bypass)
                    settings.updateOnlyApps(only)
                    settings.updateSplitMode(split)
                }
                settings.applyPreset(preset)
            }
            ::applyValidatedRules
        }
        val newProfiles = root.optJSONArray("profiles")?.let { arr ->
            List(arr.length()) { ConnectionProfile.fromJson(arr.getJSONObject(it)) }
        }.orEmpty()
        val budgets = root.optJSONObject("budgets")
        val restored = budgets?.keys()?.asSequence()?.associateWith { key ->
            DataBudget.fromJson(budgets.getJSONObject(key))
        }.orEmpty()
        val newServers = mutableListOf<ServerConfig>()
        val favs = mutableSetOf<String>()
        val sa = root.getJSONArray("servers")
        if (sa.length() > 0) {
            for (i in 0 until sa.length()) {
                val o = sa.getJSONObject(i)
                val ob = o.getJSONObject("outbound")
                val id = o.optString("id", java.util.UUID.randomUUID().toString())
                if (o.optBoolean("favorite", false)) favs += id
                val rawProto = ob.optString("protocol", "VLESS").uppercase(java.util.Locale.ROOT)
                val proto = when (rawProto) {
                    "SHADOWSOCKS" -> "SS"
                    "HYSTERIA" -> "HYSTERIA2"
                    else -> rawProto
                }
                newServers += ServerConfig(
                    id = id,
                    name = o.optString("name", "Server"),
                    protocol = proto,
                    address = o.optString("host", o.optString("address")),
                    port = o.optInt("port", 443),
                    summary = "",
                    outboundJson = ob.toString(),
                    group = o.optString("group"),
                    notes = o.optString("notes"), tags = o.optString("tags"),
                )
            }
        }
        val newSubs = mutableListOf<Subscription>()
        root.optJSONObject("subscriptions")?.let { subsObj ->
            for (name in subsObj.keys()) {
                newSubs += Subscription(name, subsObj.getString(name), updatedAt = 0L, fetchedAt = 0L)
            }
        }
        servers.clear(); servers.addAll(newServers)
        subscriptions.clear(); subscriptions.addAll(newSubs)
        settings.setTunnelRoute(emptyList())
        settings.updateFavorites(favs)
        settings.selectedServerId = newServers.firstOrNull { it.id == root.optString("selected") }?.id ?: newServers.firstOrNull()?.id
        dnsValue?.let { settings.updateDns(it) }
        dnsList?.let { settings.updateDnsServers(it) }
        ipv6Value?.let { settings.updateIpv6(it) }
        blockQuicValue?.let { settings.updateBlockQuic(it) }
        timerValue?.let { settings.updateTimer(it) }
        pingUrlValue?.let { settings.updatePingUrl(it) }
        tunValue?.let { settings.updateMode(if (it) ir.kasra.kasrang.data.ConnMode.TUN else ir.kasra.kasrang.data.ConnMode.LOCAL_PROXY) }
        // Backups must never grant permission to expose a proxy or enable device-local flags.
        settings.updateProxyAccess(false, false, false)
        settings.updateVpnDoq(false)
        settings.updateUdpPriority(false)
        portValue?.let { settings.updateProxyPort(it) }
        ultraLowValue?.let { settings.updateUltraLowUsage(it) }
        autoFailoverValue?.let { settings.updateAutoFailover(it) }
        autoReconnectValue?.let { settings.updateAutoReconnect(it) }
        subHoursValue?.let { settings.updateSubAutoRefreshHours(it) }
        applyRules?.invoke()
        features.restore(newProfiles, restored)
        persist()
    }

    suspend fun deleteSubscription(sub: Subscription) = withContext(Dispatchers.Main.immediate) {
        subscriptionChange.withLock { deleteSubscriptionLocked(sub) }
    }

    private suspend fun deleteSubscriptionLocked(sub: Subscription) {
        require(!ConnectionController.session.active || (
            ConnectionController.session.server?.group != sub.name &&
            settings.chain.none { id -> servers.any { it.id == id && it.group == sub.name } }
        )) {
            "Disconnect before removing the active subscription"
        }
        servers.removeAll { it.group == sub.name }
        subscriptions.removeAll { it.name == sub.name }
        settings.updateFavorites(settings.favorites.intersect(servers.map { it.id }.toSet()))
        if (servers.none { it.id == settings.selectedServerId }) {
            settings.selectedServerId = servers.firstOrNull()?.id
        }
        persist()
    }

    /**
     * Import text (links / config / subscription body). If [subscriptionUrl]
     * is given, fetch it and register/refresh that subscription.
     * Returns number of servers added, or -1 on failure with message in [error].
     */
    suspend fun import(
        text: String,
        subscriptionUrl: String,
        groupName: String,
        sealPassword: String? = null,
    ): Pair<Int, String?> = withContext(Dispatchers.IO) {
        try {
            if (subscriptionUrl.isNotBlank()) {
                require(subscriptionUrl.startsWith("https://")) { "Use an HTTPS subscription URL." }
                val feed = fetch(subscriptionUrl)
                val name = groupName.ifBlank { hostOf(subscriptionUrl) }
                val parsed = Parser.parseText(feed.body, name)
                if (parsed.servers.isEmpty()) return@withContext 0 to "No servers found in that subscription."
                replaceSubscription(name, subscriptionUrl, parsed.servers, feed.usage)
                return@withContext parsed.servers.size to null
            }
            val t = text.trim()
            if (Seal.isSealed(t)) {
                val sealed = Seal.open(t, sealPassword)
                val effectiveGroup = groupName.ifBlank {
                    sealed.name.ifBlank { sealed.provider.ifBlank { if (sealed.kind == "subscription") "Protected" else "" } }
                }
                if (sealed.kind == "subscription") {
                    require(sealed.payload.startsWith("https://")) { "Sealed subscription must use HTTPS." }
                    val feed = fetch(sealed.payload)
                    val parsed = Parser.parseText(feed.body, effectiveGroup)
                    if (parsed.servers.isEmpty()) return@withContext 0 to "No servers found in that subscription."
                    val lockedServers = parsed.servers.map { it.copy(locked = true, provider = sealed.provider, raw = "") }
                    replaceSubscription(effectiveGroup, sealed.payload, lockedServers, feed.usage, locked = true, provider = sealed.provider)
                    return@withContext lockedServers.size to null
                } else {
                    require(subscriptions.none { it.name == effectiveGroup }) { "This group belongs to a subscription." }
                    val parsed = Parser.parseText(sealed.payload, effectiveGroup)
                    if (parsed.servers.isEmpty()) return@withContext 0 to "Could not find any servers in that protected link."
                    val lockedServers = parsed.servers.map { it.copy(locked = true, provider = sealed.provider, raw = "") }
                    val added = addServers(lockedServers)
                    return@withContext added to null
                }
            }
            if ((t.startsWith("http://") || t.startsWith("https://")) && t.lines().none(Parser::isHttpProxy)) {
                // a bare URL pasted in the main box = subscription
                return@withContext import("", t, groupName)
            }
            require(subscriptions.none { it.name == groupName }) { "This group belongs to a subscription." }
            val parsed = Parser.parseText(t, groupName)
            if (parsed.servers.isEmpty()) return@withContext 0 to "Could not find any servers in that text."
            val added = addServers(parsed.servers)
            added to null
        } catch (e: Exception) {
            LogBus.error("Import failed: ${e.message}")
            0 to (e.message ?: "Import failed")
        }
    }

    suspend fun refreshSubscription(sub: Subscription): Pair<Int, String?> =
        withContext(Dispatchers.IO) {
            try {
                val feed = fetch(sub.url)
                val parsed = Parser.parseText(feed.body, sub.name)
                if (parsed.servers.isEmpty()) return@withContext 0 to "No servers found."
                val servers = if (sub.locked) {
                    parsed.servers.map { it.copy(locked = true, provider = sub.provider, raw = "") }
                } else parsed.servers
                replaceSubscription(sub.name, sub.url, servers, feed.usage, sub.updatedAt, sub.locked, sub.provider)
                LogBus.add("Subscription ${sub.name} updated: ${servers.size} servers")
                servers.size to null
            } catch (e: Exception) {
                LogBus.error("Subscription update failed (${sub.name}): ${e.message}")
                0 to (e.message ?: "Update failed")
            }
        }

    private suspend fun replaceSubscription(
        name: String,
        url: String,
        fresh: List<ServerConfig>,
        usage: SubscriptionUsage?,
        expectedTime: Long? = null,
        locked: Boolean = false,
        provider: String = "",
    ) = withContext(Dispatchers.Main.immediate) {
        subscriptionChange.withLock {
            val current = subscriptions.firstOrNull { it.name == name }
            require(expectedTime == null || current?.updatedAt == expectedTime) { "Subscription changed. Refresh again." }
            require(if (current != null) current.url == url else servers.none { it.group == name }) {
                "Use a different group name for this subscription."
            }
            val isLocked = locked || current?.locked == true
            val brand = provider.ifBlank { current?.provider.orEmpty() }
            val old = servers.filter { it.group == name }
            val byConfig = old.associateBy { it.outboundJson }
            val updated = fresh.distinctBy { it.outboundJson }.map { server ->
                val base = if (isLocked) server.copy(locked = true, provider = brand, raw = "") else server
                byConfig[base.outboundJson]?.let { base.copy(id = it.id, notes = it.notes, tags = it.tags) } ?: base
            }
            applySubscription(
                name,
                Subscription(name, url, System.currentTimeMillis(), usage, current?.history.orEmpty(), locked = isLocked, provider = brand),
                old,
                updated,
                restored = false,
            )
        }
    }

    suspend fun restoreSubscription(name: String, revisionId: String) = withContext(Dispatchers.Main.immediate) {
        subscriptionChange.withLock {
            val sub = subscriptions.firstOrNull { it.name == name } ?: error("Unknown subscription.")
            val revision = sub.history.firstOrNull { it.id == revisionId } ?: error("History entry no longer exists.")
            val old = servers.filter { it.group == name }
            val currentIds = old.mapTo(hashSetOf()) { it.id }
            applySubscription(name, sub.copy(updatedAt = System.currentTimeMillis()), old,
                revision.servers.map { it.copy(group = name) }, restored = true,
                returningFavorites = revision.favorites - currentIds)
        }
    }

    private suspend fun applySubscription(
        name: String, sub: Subscription, old: List<ServerConfig>, updated: List<ServerConfig>,
        restored: Boolean, returningFavorites: Set<String> = emptySet(),
    ) {
        val session = ConnectionController.session
        val protected = buildSet {
            session.server?.id?.let(::add)
            if (session.active) addAll(settings.chain)
        }
        require(!session.active || protected.none { pid ->
            val oldHop = old.firstOrNull { it.id == pid } ?: return@none false
            updated.none { it.id == pid && it.outboundJson == oldHop.outboundJson }
        }) { "Disconnect before replacing the active server." }
        val before = old.associateBy { it.id }
        val after = updated.associateBy { it.id }
        val dropped = before.keys - after.keys
        val added = after.keys - before.keys
        fun endpoint(server: ServerConfig) = listOf(server.protocol, server.address, server.port, server.name)
        val replaced = dropped.map { endpoint(before.getValue(it)) }.groupingBy { it }.eachCount()
            .let { lost -> added.map { endpoint(after.getValue(it)) }.groupingBy { it }.eachCount()
                .entries.sumOf { (key, count) -> minOf(count, lost[key] ?: 0) } }
        val changed = before.keys.intersect(after.keys).count { before[it] != after[it] } + replaced
        if (old.isNotEmpty() && (added.isNotEmpty() || dropped.isNotEmpty() || changed > 0)) {
            val revision = SubscriptionRevision(at = System.currentTimeMillis(), restored = restored,
                added = added.size - replaced, removed = dropped.size - replaced, changed = changed,
                servers = old.map { it.copy() }, favorites = settings.favorites.intersect(before.keys))
            saveSubscription(name, sub.copy(history = (listOf(revision) + sub.history).take(SUBSCRIPTION_HISTORY_LIMIT)),
                updated, returningFavorites)
        } else {
            saveSubscription(name, sub, updated, returningFavorites)
        }
    }

    private suspend fun saveSubscription(
        name: String, sub: Subscription, updated: List<ServerConfig>, returningFavorites: Set<String>,
    ) {
        servers.removeAll { it.group == name }
        servers.addAll(updated)
        settings.updateFavorites((settings.favorites + returningFavorites).intersect(servers.map { it.id }.toSet()))
        val index = subscriptions.indexOfFirst { it.name == name }
        if (index < 0) subscriptions.add(sub) else subscriptions[index] = sub
        if (servers.none { it.id == settings.selectedServerId }) {
            settings.selectedServerId = servers.firstOrNull()?.id
        }
        persist()
    }

    private fun hostOf(url: String): String =
        runCatching { URL(url).host }.getOrDefault(url)

    /** True when importing this copied text again would change nothing. */
    fun alreadyImported(text: String, current: List<ServerConfig> = servers.toList()): Boolean {
        val source = text.trim()
        if (subscriptions.any { it.url == source }) return true
        val found = runCatching { Parser.parseText(source, "").servers }.getOrDefault(emptyList())
        val known = current.mapTo(HashSet()) { it.outboundJson }
        return found.isNotEmpty() && found.all { it.outboundJson in known }
    }

    class Feed(val body: String, val usage: SubscriptionUsage?)

    companion object {
        fun fetch(url: String): Feed {
            val conn = URL(url).openConnection() as HttpURLConnection
            conn.connectTimeout = 15000
            conn.readTimeout = 20000
            conn.setRequestProperty("User-Agent", "KadooBerry/1.0 (Android)")
            conn.useCaches = false
            conn.setRequestProperty("Cache-Control", "no-cache")
            conn.instanceFollowRedirects = true
            try {
                val body = conn.inputStream.bufferedReader(Charsets.UTF_8).use { reader ->
                    val result = StringBuilder()
                    val buffer = CharArray(8192)
                    while (true) {
                        val count = reader.read(buffer)
                        if (count < 0) break
                        require(result.length + count <= 4_000_000) { "Subscription exceeds 4 MB." }
                        result.append(buffer, 0, count)
                    }
                    result.toString()
                }
                return Feed(body, SubscriptionUsage.parse(conn.getHeaderField("subscription-userinfo")))
            } finally { conn.disconnect() }
        }
    }
}
