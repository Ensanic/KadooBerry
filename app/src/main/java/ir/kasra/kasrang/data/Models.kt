package ir.kasra.kasrang.data

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import org.json.JSONObject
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
) {
    // Measurements are transient. Updating one row must not replace the server list.
    var pingMs by mutableStateOf<Long?>(null)
    var pingError by mutableStateOf(false)
    var pinging by mutableStateOf(false)

    fun toJson(): JSONObject = JSONObject().apply {
        put("id", id); put("name", name); put("protocol", protocol)
        put("address", address); put("port", port); put("summary", summary)
        put("outbound", outboundJson); put("group", group); put("raw", raw)
        put("notes", notes)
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
            notes = o.optString("notes"),
        )
    }
}

data class Subscription(
    var name: String,
    var url: String,
    var updatedAt: Long = 0,
) {
    fun toJson(): JSONObject = JSONObject().apply {
        put("name", name); put("url", url); put("updatedAt", updatedAt)
    }
    companion object {
        fun fromJson(o: JSONObject) = Subscription(
            o.optString("name"), o.optString("url"), o.optLong("updatedAt")
        )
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
