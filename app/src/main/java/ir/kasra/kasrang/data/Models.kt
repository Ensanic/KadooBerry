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

enum class ConnMode { TUN, LOCAL_PROXY }
enum class SplitMode { OFF, ONLY_LISTED, SKIP_LISTED }
enum class PingMethod { URL_TEST, REAL_DELAY }
enum class ThemeMode { DEFAULT, LIGHT, DARK }
