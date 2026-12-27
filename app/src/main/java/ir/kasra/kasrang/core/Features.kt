package ir.kasra.kasrang.core

import android.content.Context
import android.util.Base64
import ir.kasra.kasrang.data.ConnMode
import ir.kasra.kasrang.data.ServerConfig
import ir.kasra.kasrang.data.Settings
import ir.kasra.kasrang.data.SplitMode
import ir.kasra.kasrang.data.Subscription
import org.json.JSONArray
import org.json.JSONObject
import java.net.Inet4Address
import java.net.Inet6Address
import java.net.InetAddress
import java.security.SecureRandom
import java.util.UUID
import javax.crypto.Cipher
import javax.crypto.SecretKeyFactory
import javax.crypto.spec.GCMParameterSpec
import javax.crypto.spec.PBEKeySpec
import javax.crypto.spec.SecretKeySpec
import kotlin.math.abs
import kotlin.math.roundToInt

// ── 1. Connection Profiles ──────────────────────────────────────────────────

data class ConnectionProfile(
    val id: String = UUID.randomUUID().toString(),
    val name: String,
    val kind: String = "custom",
    val serverId: String? = null,
    val tun: Boolean = true,
    val ultraLowUsage: Boolean = false,
    val blockAds: Boolean = false,
    val blockQuic: Boolean = true,
    val ipv6: Boolean = false,
    val dns: String = "1.1.1.1",
    val timerMinutes: Int = 0,
    val ipRulesEnabled: Boolean = true,
    val domainRulesEnabled: Boolean = true,
    val directCountries: Set<String> = emptySet(),
    val directNetworks: Set<String> = emptySet(),
    val directDomains: Set<String> = emptySet(),
    val blockedDomains: Set<String> = emptySet(),
) {
    fun toJson(): JSONObject = JSONObject().apply {
        put("id", id); put("name", name); put("kind", kind)
        put("serverId", serverId ?: JSONObject.NULL)
        put("tun", tun); put("ultraLowUsage", ultraLowUsage)
        put("blockAds", blockAds); put("blockQuic", blockQuic)
        put("ipv6", ipv6); put("dns", dns); put("timer", timerMinutes)
        put("rules", JSONObject().apply {
            put("ipEnabled", ipRulesEnabled); put("domainsEnabled", domainRulesEnabled)
            put("countries", JSONArray(directCountries.sorted()))
            put("networks", JSONArray(directNetworks.sorted()))
            put("direct", JSONArray(directDomains.sorted()))
            put("blocked", JSONArray(blockedDomains.sorted()))
            put("blockAds", blockAds)
            put("appsEnabled", false)
        })
    }

    companion object {
        fun fromJson(o: JSONObject): ConnectionProfile {
            val rules = o.optJSONObject("rules") ?: o
            fun setOf(key: String): Set<String> {
                val arr = rules.optJSONArray(key) ?: return emptySet()
                return (0 until arr.length()).map { arr.getString(it) }.toSet()
            }
            return ConnectionProfile(
                id = o.optString("id", UUID.randomUUID().toString()),
                name = o.optString("name", "Profile"),
                kind = o.optString("kind", "custom"),
                serverId = o.optString("serverId").takeIf { it.isNotEmpty() && it != "null" },
                tun = o.optBoolean("tun", true),
                ultraLowUsage = o.optBoolean("ultraLowUsage", false),
                blockAds = o.optBoolean("blockAds", false),
                blockQuic = o.optBoolean("blockQuic", true),
                ipv6 = o.optBoolean("ipv6", false),
                dns = o.optString("dns", "1.1.1.1"),
                timerMinutes = o.optInt("timer", 0),
                ipRulesEnabled = rules.optBoolean("ipEnabled", true),
                domainRulesEnabled = rules.optBoolean("domainsEnabled", true),
                directCountries = setOf("countries"),
                directNetworks = setOf("networks"),
                directDomains = setOf("direct"),
                blockedDomains = setOf("blocked"),
            )
        }

        fun fromCurrent(name: String, kind: String, settings: Settings): ConnectionProfile =
            ConnectionProfile(
                name = name,
                kind = kind,
                serverId = settings.selectedServerId,
                tun = settings.mode == ConnMode.TUN,
                ultraLowUsage = settings.ultraLowUsage,
                blockAds = settings.blockAds,
                blockQuic = settings.blockQuic,
                ipv6 = settings.ipv6,
                dns = settings.dnsServer,
                timerMinutes = settings.timerMinutes,
                ipRulesEnabled = settings.ipRulesEnabled,
                domainRulesEnabled = settings.domainRulesEnabled,
                directCountries = settings.directCountries,
                directNetworks = settings.directNetworks,
                directDomains = settings.directDomains,
                blockedDomains = settings.blockedDomains,
            )

        fun builtinPresets(): List<ConnectionProfile> = listOf(
            ConnectionProfile(
                id = "preset-gaming", name = "Gaming", kind = "gaming",
                tun = true, ultraLowUsage = false, blockAds = false, blockQuic = false, ipv6 = false,
            ),
            ConnectionProfile(
                id = "preset-browsing", name = "Browsing", kind = "browsing",
                tun = true, ultraLowUsage = false, blockAds = true, blockQuic = true, ipv6 = true,
            ),
            ConnectionProfile(
                id = "preset-downloading", name = "Downloading", kind = "downloading",
                tun = false, ultraLowUsage = false, blockAds = false, blockQuic = false, ipv6 = true,
            ),
            ConnectionProfile(
                id = "preset-low-data", name = "Low-data", kind = "low-data",
                tun = true, ultraLowUsage = true, blockAds = true, blockQuic = true, ipv6 = false,
            ),
        )
    }
}

// ── 2. Smart Data Budgets ───────────────────────────────────────────────────

enum class BudgetEvent { NONE, WARN_80, LIMIT_100 }

data class DataBudget(
    val serverId: String,
    val limitBytes: Long,
    var usedBytes: Long = 0L,
    val enabled: Boolean = false,
    var warned80: Boolean = false,
    var reached100: Boolean = false,
) {
    val percent: Double
        get() = if (limitBytes <= 0L) 0.0 else ((usedBytes.toDouble() / limitBytes) * 100.0).coerceAtMost(100.0)

    fun recordDelta(deltaBytes: Long): BudgetEvent {
        if (!enabled || limitBytes <= 0L || deltaBytes <= 0L) return BudgetEvent.NONE
        usedBytes += deltaBytes
        if (usedBytes >= limitBytes && !reached100) {
            reached100 = true
            warned80 = true
            return BudgetEvent.LIMIT_100
        }
        val thresh80 = (limitBytes * 0.8).toLong()
        if (usedBytes >= thresh80 && !warned80) {
            warned80 = true
            return BudgetEvent.WARN_80
        }
        return BudgetEvent.NONE
    }

    fun toJson(): JSONObject = JSONObject().apply {
        put("serverId", serverId); put("limitBytes", limitBytes); put("usedBytes", usedBytes)
        put("enabled", enabled); put("warned80", warned80); put("reached100", reached100)
    }

    companion object {
        fun fromJson(o: JSONObject) = DataBudget(
            serverId = o.optString("serverId"),
            limitBytes = o.optLong("limitBytes", 0L),
            usedBytes = o.optLong("usedBytes", 0L),
            enabled = o.optBoolean("enabled", false),
            warned80 = o.optBoolean("warned80", false),
            reached100 = o.optBoolean("reached100", false),
        )
    }
}

// ── 3. Interactive Traffic Graphs ───────────────────────────────────────────

data class TrafficPoint(
    val tsMs: Long,
    val upBps: Long,
    val downBps: Long,
    val upBytes: Long,
    val downBytes: Long,
)

data class TrafficGraphData(
    val range: String,
    val enabled: Boolean,
    val ultraLowUsage: Boolean,
    val points: List<TrafficPoint>,
    val peakUpBps: Long,
    val peakDownBps: Long,
    val totalUpBytes: Long,
    val totalDownBytes: Long,
)

class TrafficHistory {
    private val points = ArrayDeque<TrafficPoint>()
    private val updates = kotlinx.coroutines.flow.MutableStateFlow<TrafficPoint?>(null)
    val samples: kotlinx.coroutines.flow.StateFlow<TrafficPoint?> get() = updates

    @Synchronized
    fun push(point: TrafficPoint) {
        if (LogBus.privateSession) return
        if (points.size >= 3600) points.removeFirst()
        points.addLast(point)
        updates.value = point
    }

    @Synchronized
    fun clear() {
        points.clear()
        updates.value = null
    }

    @Synchronized fun latest(): TrafficPoint? = points.lastOrNull()

    @Synchronized
    fun query(range: String, ultraLowUsage: Boolean): TrafficGraphData {
        if (ultraLowUsage) {
            return TrafficGraphData(range, false, true, emptyList(), 0L, 0L, 0L, 0L)
        }
        val now = System.currentTimeMillis()
        val cutoff = when (range) {
            "1m" -> now - 60_000L
            "5m" -> now - 300_000L
            else -> 0L
        }
        val filtered = points.filter { it.tsMs >= cutoff }
        val last = filtered.lastOrNull()
        return TrafficGraphData(
            range = range,
            enabled = true,
            ultraLowUsage = false,
            points = filtered,
            peakUpBps = filtered.maxOfOrNull { it.upBps } ?: 0L,
            peakDownBps = filtered.maxOfOrNull { it.downBps } ?: 0L,
            totalUpBytes = last?.upBytes ?: 0L,
            totalDownBytes = last?.downBytes ?: 0L,
        )
    }
}

// ── 4. Route Simulator ──────────────────────────────────────────────────────

data class RouteSimulation(
    val target: String,
    val targetType: String, // "ip" | "domain"
    val action: String,     // "proxy" | "direct" | "block"
    val matchedRule: String,
    val reason: String,
)

object RouteSimulator {
    private fun domainMatches(host: String, rule: String): Boolean =
        host == rule || (host.length > rule.length && host.endsWith(".$rule"))

    private fun parseLiteralIp(text: String): InetAddress? {
        if (text.isEmpty() || text.any { it !in "0123456789abcdefABCDEF:.[]" }) return null
        val bare = text.removePrefix("[").removeSuffix("]")
        val hasV4 = bare.count { it == '.' } == 3 && bare.split('.').all { p -> p.toIntOrNull()?.let { it in 0..255 } == true }
        val hasV6 = ':' in bare
        if (!hasV4 && !hasV6) return null
        return runCatching { InetAddress.getByName(bare) }.getOrNull()
    }

    private fun cidrContains(cidr: String, ip: InetAddress): Boolean {
        val parts = cidr.split('/', limit = 2)
        val netIp = parseLiteralIp(parts[0]) ?: return false
        val ipBytes = ip.address
        val netBytes = netIp.address
        if (ipBytes.size != netBytes.size) return false
        val prefix = parts.getOrNull(1)?.toIntOrNull() ?: (ipBytes.size * 8)
        val fullBytes = prefix / 8
        val remBits = prefix % 8
        for (i in 0 until fullBytes) if (ipBytes[i] != netBytes[i]) return false
        if (remBits > 0 && fullBytes < ipBytes.size) {
            val mask = (0xFF shl (8 - remBits)) and 0xFF
            if ((ipBytes[fullBytes].toInt() and mask) != (netBytes[fullBytes].toInt() and mask)) return false
        }
        return true
    }

    private fun isPrivate(ip: InetAddress): Boolean =
        ip.isLoopbackAddress || ip.isSiteLocalAddress || ip.isLinkLocalAddress || ip.isAnyLocalAddress ||
            (ip is Inet6Address && (ip.address[0].toInt() and 0xFE) == 0xFC)

    fun simulate(rawTarget: String, settings: Settings): RouteSimulation {
        val trimmed = rawTarget.trim().lowercase()
        require(trimmed.isNotEmpty()) { "Enter an IP address or domain name." }
        val cleaned = trimmed.removePrefix("https://").removePrefix("http://")
            .substringBefore('/').trimEnd('.')

        val ip = parseLiteralIp(cleaned)
        if (ip != null) {
            if (isPrivate(ip)) {
                return RouteSimulation(cleaned, "ip", "direct", "geoip:private",
                    "Private or local network address connects directly.")
            }
            if (settings.ipRulesEnabled) {
                for (cidr in settings.directNetworks) {
                    if (cidrContains(cidr, ip)) {
                        return RouteSimulation(cleaned, "ip", "direct", cidr,
                            "Matches custom direct IP range $cidr.")
                    }
                }
            }
            if (!settings.ipv6 && ip is Inet6Address) {
                return RouteSimulation(cleaned, "ip", "block", "::/0",
                    "IPv6 is disabled in settings.")
            }
            val reason = if (settings.ipRulesEnabled && settings.directCountries.isNotEmpty())
                "No custom IP range matched; routes via VPN unless resolved to a bypassed country in geoip.dat."
            else "No bypass or block rule matched; routes through the VPN tunnel."
            return RouteSimulation(cleaned, "ip", "proxy", "default", reason)
        }

        if (settings.domainRulesEnabled) {
            settings.blockedDomains.firstOrNull { domainMatches(cleaned, it) }?.let {
                return RouteSimulation(cleaned, "domain", "block", "domain:$it",
                    "Matches blocked domain rule '$it'.")
            }
            settings.directDomains.firstOrNull { domainMatches(cleaned, it) }?.let {
                return RouteSimulation(cleaned, "domain", "direct", "domain:$it",
                    "Matches direct domain rule '$it'.")
            }
        }
        val reason = if (settings.domainRulesEnabled && settings.blockAds)
            "No custom domain matched; routes via VPN unless matched by geosite:category-ads-all."
        else "No domain bypass or block rule matched; routes through the VPN tunnel."
        return RouteSimulation(cleaned, "domain", "proxy", "default", reason)
    }
}

// ── 6. Connection Timeline ──────────────────────────────────────────────────

data class TimelineEvent(
    val id: String = UUID.randomUUID().toString(),
    val tsMs: Long = System.currentTimeMillis(),
    val kind: String,
    val serverId: String?,
    val serverName: String,
    val detail: String,
)

class Timeline {
    private val events = ArrayDeque<TimelineEvent>()

    @Synchronized
    fun record(kind: String, serverId: String?, serverName: String, detail: String) {
        if (LogBus.paused) return
        if (events.size >= 200) events.removeFirst()
        events.addLast(TimelineEvent(kind = kind, serverId = serverId, serverName = serverName, detail = detail))
    }

    @Synchronized
    fun list(limit: Int = 50): List<TimelineEvent> = events.reversed().take(limit)

    @Synchronized
    fun clear() = events.clear()
}

// ── 8. Server Health Dashboard ──────────────────────────────────────────────

data class HealthSample(val tsMs: Long, val ms: Long?, val ok: Boolean)

data class ServerHealthSummary(
    val serverId: String,
    val serverName: String,
    val samples: List<HealthSample>,
    val avgMs: Long?,
    val minMs: Long?,
    val maxMs: Long?,
    val jitterMs: Long?,
    val attempts: Int,
    val successes: Int,
    val successRate: Int,
    val reliabilityScore: Int,
)

class ServerHealthRecord(
    val samples: MutableList<HealthSample> = mutableListOf(),
    var attempts: Int = 0,
    var successes: Int = 0,
) {
    fun recordPing(ms: Long?) {
        if (samples.size >= 30) samples.removeAt(0)
        samples.add(HealthSample(System.currentTimeMillis(), ms, ms != null))
    }

    fun recordConnect(ok: Boolean) {
        attempts++
        if (ok) successes++
    }

    fun summary(serverId: String, serverName: String): ServerHealthSummary {
        val lat = samples.mapNotNull { it.ms }
        val avg = if (lat.isEmpty()) null else lat.sum() / lat.size
        val min = lat.minOrNull()
        val max = lat.maxOrNull()
        val jitter = if (lat.size >= 2) {
            lat.zipWithNext { a, b -> abs(a - b) }.sum() / (lat.size - 1)
        } else null
        val successRate = when {
            attempts > 0 -> ((successes.toDouble() / attempts) * 100.0).roundToInt()
            samples.isNotEmpty() -> ((samples.count { it.ok }.toDouble() / samples.size) * 100.0).roundToInt()
            else -> 100
        }
        val latPenalty = ((avg ?: 0L) / 20L).coerceAtMost(40L).toInt()
        val jitterPenalty = ((jitter ?: 0L) / 10L).coerceAtMost(20L).toInt()
        val score = (successRate - latPenalty / 2 - jitterPenalty / 2).coerceIn(0, 100)
        return ServerHealthSummary(serverId, serverName, samples.toList(), avg, min, max, jitter, attempts, successes, successRate, score)
    }
}

// ── 9. Encrypted Portable Backups (PBKDF2-HMAC-SHA256 + AES-256-GCM) ────────

object PortableBackup {
    private const val ITERATIONS = 100_000

    private fun deriveKey(password: String, salt: ByteArray, iterations: Int): SecretKeySpec {
        val factory = SecretKeyFactory.getInstance("PBKDF2WithHmacSHA256")
        val spec = PBEKeySpec(password.toCharArray(), salt, iterations, 256)
        return SecretKeySpec(factory.generateSecret(spec).encoded, "AES")
    }

    fun export(password: String, state: AppState): String = seal(password, snapshot(state))

    internal fun snapshot(state: AppState): JSONObject {
        val s = state.settings
        val subsObj = JSONObject()
        state.subscriptions.filterNot { it.locked }.forEach { subsObj.put(it.name, it.url) }
        val serversArr = JSONArray()
        state.servers.filterNot { it.locked }.forEach { srv ->
            serversArr.put(JSONObject().apply {
                put("id", srv.id); put("name", srv.name); put("host", srv.address)
                put("port", srv.port); put("outbound", JSONObject(srv.outboundJson))
                put("group", srv.group); put("favorite", srv.id in s.favorites)
                put("notes", srv.notes); put("tags", srv.tags)
            })
        }
        val rulesObj = JSONObject().apply {
            put("ipEnabled", s.ipRulesEnabled)
            put("domainsEnabled", s.domainRulesEnabled)
            // Android package IDs are not Windows executable names.
            put("appsEnabled", false)
            put("androidSplitMode", s.splitMode.name)
            put("androidBypassApps", JSONArray(s.bypassApps.sorted()))
            put("androidOnlyApps", JSONArray(s.onlyApps.sorted()))
            put("blockAds", s.blockAds)
            put("countries", JSONArray(s.directCountries.sorted()))
            put("networks", JSONArray(s.directNetworks.sorted()))
            put("direct", JSONArray(s.directDomains.sorted()))
            put("blocked", JSONArray(s.blockedDomains.sorted()))
            put("onlyListed", false)
        }
        val prefsObj = JSONObject().apply {
            put("dnsServers", JSONArray().also { a -> s.dnsServers.forEach { a.put(it.toJson()) } })
            put("dns", s.dnsServer); put("ipv6", s.ipv6); put("blockQuic", s.blockQuic)
            put("logLevel", s.logLevel.id); put("autoConnect", s.connectAutomatically)
            put("timer", s.timerMinutes); put("pingUrl", s.pingUrl)
            put("tun", s.mode == ConnMode.TUN); put("port", s.proxyPort)
            put("ultraLowUsage", s.ultraLowUsage); put("autoFailover", s.autoFailover)
            put("autoReconnect", s.autoReconnect); put("killSwitch", s.killSwitch)
            put("subAutoRefreshHours", s.subAutoRefreshHours)
            put("rules", rulesObj)
        }
        val profilesArr = JSONArray().apply { state.features.customProfiles().forEach { put(it.toJson()) } }
        val budgetsObj = JSONObject().apply { state.features.budgets().forEach { (k, v) -> put(k, v.toJson()) } }
        return JSONObject().apply {
            put("version", 1)
            put("selected", s.selectedServerId)
            put("subscriptions", subsObj); put("servers", serversArr)
            put("preferences", prefsObj); put("profiles", profilesArr); put("budgets", budgetsObj)
        }
    }

    internal fun seal(password: String, snapshot: JSONObject): String {
        require(password.length >= 4) { "Use a backup password of at least 4 characters." }
        val payload = snapshot.put("exportedAtMs",System.currentTimeMillis()).toString().toByteArray(Charsets.UTF_8)
        val rng = SecureRandom()
        val salt = ByteArray(16).also(rng::nextBytes)
        val nonce = ByteArray(12).also(rng::nextBytes)
        val key = deriveKey(password, salt, ITERATIONS)
        val cipher = Cipher.getInstance("AES/GCM/NoPadding")
        cipher.init(Cipher.ENCRYPT_MODE, key, GCMParameterSpec(128, nonce))
        val ciphertext = cipher.doFinal(payload)
        return JSONObject().apply {
            put("format", "kasrang-backup")
            put("version", 1)
            put("iterations", ITERATIONS)
            put("salt", Base64.encodeToString(salt, Base64.NO_WRAP))
            put("nonce", Base64.encodeToString(nonce, Base64.NO_WRAP))
            put("ciphertext", Base64.encodeToString(ciphertext, Base64.NO_WRAP))
        }.toString(2)
    }

    fun decrypt(password: String, envelopeJson: String): JSONObject {
        val env = JSONObject(envelopeJson)
        require(env.optString("format") == "kasrang-backup" && env.optInt("version") == 1) {
            "Unsupported backup format."
        }
        val iterations = env.optInt("iterations", ITERATIONS)
        require(iterations in 10_000..1_000_000) { "Invalid backup parameters." }
        val salt = Base64.decode(env.getString("salt"), Base64.DEFAULT)
        val nonce = Base64.decode(env.getString("nonce"), Base64.DEFAULT)
        val ciphertext = Base64.decode(env.getString("ciphertext"), Base64.DEFAULT)
        val key = deriveKey(password, salt, iterations)
        val cipher = Cipher.getInstance("AES/GCM/NoPadding")
        cipher.init(Cipher.DECRYPT_MODE, key, GCMParameterSpec(128, nonce))
        val plain = runCatching { cipher.doFinal(ciphertext) }
            .getOrElse { throw IllegalArgumentException("Wrong password or corrupted backup.") }
        return JSONObject(String(plain, Charsets.UTF_8))
    }
}

// ── Feature Store (persists profiles, budgets, health, timeline, history) ───

data class WidgetSnapshot(
    val phase: Phase,
    val serverName: String,
    val elapsedSec: Long,
    val upBps: Long,
    val downBps: Long,
    val resumeAtMs: Long?,
    val ultraLowUsage: Boolean,
    val budgetPercent: Double?,
)

class FeatureStore(context: Context) {
    private val prefs = context.getSharedPreferences("kasrang_features", Context.MODE_PRIVATE)
    val trafficHistory = TrafficHistory()
    val timeline = Timeline()
    private val profiles = mutableListOf<ConnectionProfile>()
    private val budgetsMap = mutableMapOf<String, DataBudget>()
    private val healthMap = mutableMapOf<String, ServerHealthRecord>()

    init {
        runCatching {
            val arr = JSONArray(prefs.getString("profiles", "[]") ?: "[]")
            for (i in 0 until arr.length()) profiles += ConnectionProfile.fromJson(arr.getJSONObject(i))
        }
        runCatching {
            val obj = JSONObject(prefs.getString("budgets", "{}") ?: "{}")
            for (key in obj.keys()) budgetsMap[key] = DataBudget.fromJson(obj.getJSONObject(key))
        }
    }

    @Synchronized fun presetProfiles(): List<ConnectionProfile> = ConnectionProfile.builtinPresets()
    @Synchronized fun customProfiles(): List<ConnectionProfile> = profiles.toList()

    @Synchronized
    fun saveProfile(profile: ConnectionProfile) {
        profiles.removeAll { it.id == profile.id }
        profiles.add(profile)
        persistProfiles()
    }

    @Synchronized
    fun deleteProfile(id: String) {
        profiles.removeAll { it.id == id }
        persistProfiles()
    }

    @Synchronized
    fun findProfile(id: String): ConnectionProfile? =
        (ConnectionProfile.builtinPresets() + profiles).firstOrNull { it.id == id }

    @Synchronized fun budgets(): Map<String, DataBudget> = budgetsMap.toMap()

    @Synchronized
    fun restore(profiles: List<ConnectionProfile>, budgets: Map<String, DataBudget>) {
        this.profiles.clear()
        this.profiles.addAll(profiles)
        budgetsMap.clear()
        budgetsMap.putAll(budgets)
        healthMap.clear()
        persistProfiles()
        persistBudgets()
    }

    @Synchronized
    fun setBudget(serverId: String, limitMb: Long, enabled: Boolean): DataBudget {
        val limitBytes = limitMb.coerceAtLeast(0L) * 1024L * 1024L
        val existing = budgetsMap[serverId]
        val next = if (existing != null) {
            existing.copy(
                limitBytes = limitBytes,
                enabled = enabled,
                reached100 = if (existing.usedBytes < limitBytes) false else existing.reached100,
            )
        } else {
            DataBudget(serverId = serverId, limitBytes = limitBytes, enabled = enabled)
        }
        budgetsMap[serverId] = next
        persistBudgets()
        return next
    }

    @Synchronized
    fun resetBudget(serverId: String) {
        budgetsMap[serverId]?.let {
            it.usedBytes = 0L; it.warned80 = false; it.reached100 = false
            persistBudgets()
        }
    }

    @Synchronized
    fun recordBudgetDelta(serverId: String, deltaBytes: Long): BudgetEvent {
        val b = budgetsMap[serverId] ?: return BudgetEvent.NONE
        val event = b.recordDelta(deltaBytes)
        if (deltaBytes > 0L) persistBudgets()
        return event
    }

    @Synchronized
    fun recordPing(serverId: String, ms: Long?) {
        if (LogBus.paused) return
        healthMap.getOrPut(serverId) { ServerHealthRecord() }.recordPing(ms)
    }

    @Synchronized
    fun recordConnect(serverId: String, ok: Boolean) {
        if (LogBus.paused) return
        healthMap.getOrPut(serverId) { ServerHealthRecord() }.recordConnect(ok)
    }

    @Synchronized
    fun serverHealth(servers: List<ServerConfig>): List<ServerHealthSummary> =
        servers.map { s -> (healthMap[s.id] ?: ServerHealthRecord()).summary(s.id, s.name) }

    @Synchronized
    fun clearHealth(serverId: String? = null) {
        if (serverId == null) healthMap.clear() else healthMap.remove(serverId)
    }

    private fun persistProfiles() {
        val arr = JSONArray().apply { profiles.forEach { put(it.toJson()) } }
        prefs.edit().putString("profiles", arr.toString()).apply()
    }

    private fun persistBudgets() {
        val obj = JSONObject().apply { budgetsMap.forEach { (k, v) -> put(k, v.toJson()) } }
        prefs.edit().putString("budgets", obj.toString()).apply()
    }
}
