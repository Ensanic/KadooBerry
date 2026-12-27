package ir.kasra.kasrang.data

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import ir.kasra.kasrang.core.Language
import org.json.JSONObject
import org.json.JSONArray
import java.util.UUID

data class ServerConfig(
    val id: String = UUID.randomUUID().toString(),
    var name: String,
    val protocol: String, // VLESS, VMESS, TROJAN, SS, HTTP, SOCKS, HYSTERIA2, WIREGUARD
    val address: String,
    val port: Int,
    val summary: String, // e.g. "Reality, TCP"
    val outboundJson: String, // complete Xray outbound object (tag set later)
    var group: String = "", // subscription/group name, "" = manual
    val raw: String = "",
    var notes: String = "",
    val tags: String = "",
    val locked: Boolean = false,
    val provider: String = "",
) {
    // Measurements are transient. Updating one row must not replace the server list.
    var pingMs by mutableStateOf<Long?>(null)
    var pingError by mutableStateOf(false)
    var pinging by mutableStateOf(false)

    fun toJson(): JSONObject = JSONObject().apply {
        put("id", id); put("name", name); put("protocol", protocol)
        put("address", address); put("port", port); put("summary", summary)
        put("outbound", outboundJson); put("group", group); put("raw", raw)
        put("notes", notes); put("tags", tags)
        if (locked) put("locked", true)
        if (provider.isNotEmpty()) put("provider", provider)
    }

    companion object {
        fun fromJson(o: JSONObject) = ServerConfig(
            id = o.optString("id", UUID.randomUUID().toString()),
            name = o.optString("name", "Server"),
            protocol = o.optString("protocol", "VLESS"),
            address = o.optString("address"),
            port = o.optInt("port"),
            summary = o.optString("summary"),
            outboundJson = o.optString("outbound"),
            group = o.optString("group"),
            raw = o.optString("raw"),
            notes = o.optString("notes"), tags = o.optString("tags"),
            locked = o.optBoolean("locked", false),
            provider = o.optString("provider", ""),
        )
    }
}

internal const val SUBSCRIPTION_HISTORY_LIMIT = 5

data class SubscriptionRevision(
    val id: String = UUID.randomUUID().toString(),
    val at: Long,
    val restored: Boolean,
    val added: Int,
    val removed: Int,
    val changed: Int,
    val servers: List<ServerConfig>,
    val favorites: Set<String>,
) {
    fun toJson() = JSONObject().apply {
        put("id", id); put("at", at); put("restored", restored)
        put("added", added); put("removed", removed); put("changed", changed)
        put("servers", JSONArray(servers.map(ServerConfig::toJson)))
        put("favorites", JSONArray(favorites.toList()))
    }

    companion object {
        fun fromJson(value: JSONObject): SubscriptionRevision {
            val servers = value.getJSONArray("servers")
            val favorites = value.optJSONArray("favorites") ?: JSONArray()
            return SubscriptionRevision(value.getString("id"), value.getLong("at"),
                value.optBoolean("restored"), value.optInt("added"), value.optInt("removed"), value.optInt("changed"),
                List(servers.length()) { ServerConfig.fromJson(servers.getJSONObject(it)) },
                List(favorites.length()) { favorites.getString(it) }.toSet())
        }
    }
}

data class Subscription(
    var name: String,
    var url: String,
    var updatedAt: Long = 0,
    val usage: SubscriptionUsage? = null,
    val history: List<SubscriptionRevision> = emptyList(),
    // A history restore changes updatedAt but never refreshes the provider snapshot.
    val fetchedAt: Long = updatedAt,
    val locked: Boolean = false,
    val provider: String = "",
) {
    fun refreshDue(now: Long, hours: Int) = hours > 0 &&
        (fetchedAt <= 0 || fetchedAt > now || now - fetchedAt >= hours * 3_600_000L)

    fun toJson(): JSONObject = JSONObject().apply {
        put("name", name); put("url", url); put("updatedAt", updatedAt); put("fetchedAt", fetchedAt)
        usage?.let { put("usage", it.toJson()) }
        if (history.isNotEmpty()) put("history", JSONArray(history.map(SubscriptionRevision::toJson)))
        if (locked) put("locked", true)
        if (provider.isNotEmpty()) put("provider", provider)
    }
    companion object {
        fun fromJson(o: JSONObject) = Subscription(
            o.optString("name"), o.optString("url"), o.optLong("updatedAt"),
            o.optJSONObject("usage")?.let(SubscriptionUsage::fromJson),
            o.optJSONArray("history")?.let { history ->
                (0 until minOf(history.length(), SUBSCRIPTION_HISTORY_LIMIT)).mapNotNull { index ->
                    runCatching { SubscriptionRevision.fromJson(history.getJSONObject(index)) }.getOrNull()
                }
            }.orEmpty(),
            o.optLong("fetchedAt", o.optLong("updatedAt")),
            o.optBoolean("locked", false),
            o.optString("provider", ""),
        )
    }
}

/**
 * Traffic and expiry that a provider reports in the `subscription-userinfo` header.
 * Zero means the provider sets no limit.
 */
data class SubscriptionUsage(
    val usedBytes: Long = 0,
    val totalBytes: Long = 0,
    val expiresAtMs: Long = 0,
) {
    enum class Level { OK, WARN, ENDED }

    val leftBytes get() = (totalBytes - usedBytes).coerceAtLeast(0)
    val fraction get() = if (totalBytes > 0) (usedBytes.toDouble() / totalBytes).coerceIn(0.0, 1.0).toFloat() else null

    fun trafficLevel(): Level = when {
        totalBytes <= 0 -> Level.OK
        usedBytes >= totalBytes -> Level.ENDED
        usedBytes >= totalBytes * 0.9 -> Level.WARN
        else -> Level.OK
    }

    fun expiryLevel(now: Long): Level = when {
        expiresAtMs <= 0 -> Level.OK
        expiresAtMs <= now -> Level.ENDED
        expiresAtMs - now <= 3 * DAY_MS -> Level.WARN
        else -> Level.OK
    }

    fun level(now: Long): Level = maxOf(trafficLevel(), expiryLevel(now))

    fun trafficText(): String = when {
        totalBytes <= 0 -> "${size(usedBytes)} used · No traffic limit"
        leftBytes == 0L -> "No traffic left"
        else -> "${size(leftBytes)} left of ${size(totalBytes)}"
    }

    fun expiryText(now: Long): String {
        if (expiresAtMs <= 0) return "No expiry date"
        val left = expiresAtMs - now
        val minutes = left / 60_000
        return when {
            left <= 0 -> "Expired on ${Language.date(expiresAtMs)}"
            left >= DAY_MS -> "${left / DAY_MS}d ${minutes / 60 % 24}h left"
            minutes >= 60 -> "${minutes / 60}h ${minutes % 60}m left"
            minutes > 0 -> "${minutes}m left"
            else -> "Less than a minute left"
        }
    }

    /** Only the parts that need attention, or null when nothing does. */
    fun warning(now: Long): String? = listOfNotNull(
        expiryText(now).takeIf { expiryLevel(now) != Level.OK },
        trafficText().takeIf { trafficLevel() != Level.OK },
    ).joinToString(" · ").ifEmpty { null }

    fun toJson(): JSONObject = JSONObject().put("used", usedBytes).put("total", totalBytes).put("expiresAt", expiresAtMs)

    companion object {
        private const val DAY_MS = 86_400_000L

        fun fromJson(o: JSONObject) = SubscriptionUsage(o.optLong("used"), o.optLong("total"), o.optLong("expiresAt"))

        fun parse(header: String?): SubscriptionUsage? {
            val values = header.orEmpty().split(';').mapNotNull { part ->
                // Some panels write decimals or exponents. Negative values mean unlimited.
                val number = part.substringAfter('=', "").trim().toDoubleOrNull()?.takeIf { it.isFinite() }
                    ?: return@mapNotNull null
                part.substringBefore('=').trim().lowercase() to number.toLong().coerceAtLeast(0)
            }.toMap()
            if (values.keys.none { it in setOf("upload", "download", "total", "expire") }) return null
            val expire = values["expire"] ?: 0
            return SubscriptionUsage(
                (values["upload"] ?: 0) + (values["download"] ?: 0), values["total"] ?: 0,
                // The convention is seconds, but a few panels send milliseconds.
                if (expire > 100_000_000_000L) expire else expire * 1000,
            )
        }

        private fun size(bytes: Long): String {
            var value = bytes.toDouble()
            var unit = 0
            while (value >= 1024 && unit < 4) { value /= 1024; unit++ }
            return String.format(java.util.Locale.ROOT, if (unit == 0) "%.0f %s" else "%.1f %s",
                value, listOf("B", "KB", "MB", "GB", "TB")[unit])
        }
    }
}

data class DnsServer(
    val id: String = UUID.randomUUID().toString(),
    val name: String,
    val address: String,
    val secondary: String = "",
) {
    val addresses get() = listOf(address, secondary).filter { it.isNotEmpty() }

    fun toJson(): JSONObject = JSONObject().put("id", id).put("name", name)
        .put("address", address).put("secondary", secondary)

    companion object {
        val defaults = listOf(
            DnsServer("cloudflare", "Cloudflare", "1.1.1.1", "1.0.0.1"),
            DnsServer("google", "Google", "8.8.8.8", "8.8.4.4"),
            DnsServer("quad9", "Quad9", "9.9.9.9", "149.112.112.112"),
        )

        fun list(array: org.json.JSONArray): List<DnsServer> = (0 until array.length()).mapNotNull { index ->
            val o = array.optJSONObject(index) ?: return@mapNotNull null
            runCatching {
                of(o.optString("name"), o.optString("address"), o.optString("secondary"),
                    o.optString("id").ifEmpty { UUID.randomUUID().toString() })
            }.getOrNull()
        }.distinctBy { it.id }.take(100)

        /** Validates user input. The message of a failure can be shown as is. */
        fun of(name: String, address: String, secondary: String, id: String = UUID.randomUUID().toString()): DnsServer {
            require(name.trim().length in 1..64) { "Give this DNS a name of 1 to 64 characters." }
            val first = requireNotNull(ir.kasra.kasrang.core.Dns.address(address)) {
                "Enter an IPv4 or IPv6 DNS address, such as 1.1.1.1."
            }
            val second = if (secondary.isBlank()) "" else
                requireNotNull(ir.kasra.kasrang.core.Dns.address(secondary)) { "Check the secondary address." }
            return DnsServer(id, name.trim(), first, if (second == first) "" else second)
        }
    }
}

enum class ConnMode { TUN, LOCAL_PROXY }
enum class SplitMode { OFF, ONLY_LISTED, SKIP_LISTED }
enum class PingMethod { URL_TEST, REAL_DELAY }
enum class ThemeMode { DEFAULT, LIGHT, DARK }
enum class AppLanguage { SYSTEM, EN, FA }
