package ir.kasra.kasrang.core

import ir.kasra.kasrang.data.Settings
import org.json.JSONArray
import org.json.JSONObject

/** Only portable destinations belong in this format. No credentials or app IDs. */
data class RoutePreset(
    val countries: Set<String>,
    val networks: Set<String>,
    val direct: Set<String>,
    val blocked: Set<String>,
) {
    fun encode(): String = JSONObject()
        .put("version", 1)
        .put("countries", JSONArray(countries.sorted()))
        .put("networks", JSONArray(networks.sorted()))
        .put("direct", JSONArray(direct.sorted()))
        .put("blocked", JSONArray(blocked.sorted())).toString()

    companion object {
        private val label = Regex("[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?")
        fun domain(raw: String): String? {
            val name = raw.trim().lowercase().removeSuffix(".")
            return name.takeIf {
                it.length <= 253 && '.' in it && it.split('.').all(label::matches) &&
                    it.substringAfterLast('.').any { c -> c in 'a'..'z' }
            }
        }

        fun from(s: Settings) = RoutePreset(s.directCountries, s.directNetworks, s.directDomains, s.blockedDomains)

        fun parse(text: String, codes: Set<String>): RoutePreset {
            require(text.length <= 256000)
            val root = JSONObject(text)
            require(root.getInt("version") == 1)
            fun list(key: String, normalize: (String) -> String?): Set<String> {
                val array = root.getJSONArray(key)
                require(array.length() <= 4096)
                return List(array.length()) { requireNotNull(normalize(array.getString(it))) }.toSet()
            }
            val result = RoutePreset(
                list("countries") { it.takeIf(codes::contains) }, list("networks", IpRules::network),
                list("direct", ::domain), list("blocked", ::domain),
            )
            require(result.direct.intersect(result.blocked).isEmpty())
            return result
        }
    }
}
