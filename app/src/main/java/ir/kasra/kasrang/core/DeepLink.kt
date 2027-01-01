package ir.kasra.kasrang.core

import java.net.URLDecoder

/** Unwraps kadooberry://add?url=<subscription-or-config> deep links. */
internal object DeepLink {
    fun unwrap(data: String): String {
        val trimmed = data.trim()
        if (!trimmed.startsWith("kadooberry://", ignoreCase = true)) return trimmed
        val rest = trimmed.substringAfter("://")
        val host = rest.substringBefore('/').substringBefore('?').lowercase()
        if (host !in setOf("add", "import", "subscribe", "install-sub", "subscription")) return trimmed
        val query = rest.substringAfter('?', "")
        if (query.isBlank()) return trimmed
        val params = query.split('&').mapNotNull {
            val i = it.indexOf('=')
            if (i <= 0) null else it.substring(0, i).lowercase() to
                runCatching { URLDecoder.decode(it.substring(i + 1), "UTF-8") }.getOrDefault(it.substring(i + 1))
        }.toMap()
        return params["url"]?.takeIf { it.isNotBlank() } ?: trimmed
    }
}
