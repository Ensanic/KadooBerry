package ir.kasra.kasrang.core

import android.content.Context
import androidx.compose.runtime.mutableStateListOf
import ir.kasra.kasrang.data.ServerConfig
import ir.kasra.kasrang.data.Settings
import ir.kasra.kasrang.data.Store
import ir.kasra.kasrang.data.Subscription
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.withContext
import java.net.HttpURLConnection
import java.net.URL

/** Single source of truth for servers/subscriptions; persists via Store. */
class AppState(context: Context) {
    val settings = Settings(context)
    private val store = Store(context)
    val servers = mutableStateListOf<ServerConfig>()
    val subscriptions = mutableStateListOf<Subscription>()

    init {
        val (s, u) = store.load()
        servers.addAll(s)
        subscriptions.addAll(u)
    }

    // Serialize writes and finish an accepted change even when its tab goes away.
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

    private suspend fun addServers(new: List<ServerConfig>): Int {
        // de-duplicate by raw link / outbound
        val existing = servers.map { it.raw.ifEmpty { it.outboundJson } }.toHashSet()
        val fresh = new.filter { it.raw.ifEmpty { it.outboundJson } !in existing }
        servers.addAll(fresh)
        if (settings.selectedServerId == null) fresh.firstOrNull()?.let { select(it) }
        persist()
        return fresh.size
    }

    suspend fun deleteServer(server: ServerConfig) {
        servers.remove(server)
        if (settings.selectedServerId == server.id) settings.selectedServerId = servers.firstOrNull()?.id
        persist()
    }

    suspend fun deleteSubscription(sub: Subscription) {
        servers.removeAll { it.group == sub.name }
        subscriptions.remove(sub)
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
    ): Pair<Int, String?> = withContext(Dispatchers.IO) {
        try {
            if (subscriptionUrl.isNotBlank()) {
                val body = fetch(subscriptionUrl)
                val name = groupName.ifBlank { hostOf(subscriptionUrl) }
                val parsed = Parser.parseText(body, name)
                if (parsed.servers.isEmpty()) return@withContext 0 to "No servers found in that subscription."
                replaceSubscription(name, subscriptionUrl, parsed.servers)
                return@withContext parsed.servers.size to null
            }
            val t = text.trim()
            if (t.startsWith("http://") || t.startsWith("https://")) {
                // a bare URL pasted in the main box = subscription
                return@withContext import("", t, groupName)
            }
            val parsed = Parser.parseText(t, groupName)
            if (parsed.servers.isEmpty()) return@withContext 0 to "Could not find any servers in that text."
            val added = addServers(parsed.servers)
            added to null
        } catch (e: Exception) {
            LogBus.add("Import failed: ${e.message}")
            0 to (e.message ?: "Import failed")
        }
    }

    suspend fun refreshSubscription(sub: Subscription): Pair<Int, String?> =
        withContext(Dispatchers.IO) {
            try {
                val body = fetch(sub.url)
                val parsed = Parser.parseText(body, sub.name)
                if (parsed.servers.isEmpty()) return@withContext 0 to "No servers found."
                replaceSubscription(sub.name, sub.url, parsed.servers)
                LogBus.add("Subscription ${sub.name} updated: ${parsed.servers.size} servers")
                parsed.servers.size to null
            } catch (e: Exception) {
                LogBus.add("Subscription update failed (${sub.name}): ${e.message}")
                0 to (e.message ?: "Update failed")
            }
        }

    private suspend fun replaceSubscription(name: String, url: String, fresh: List<ServerConfig>) {
        val selectedRaw = selected()?.raw
        servers.removeAll { it.group == name }
        servers.addAll(fresh)
        val existing = subscriptions.firstOrNull { it.name == name }
        if (existing == null) subscriptions.add(Subscription(name, url, System.currentTimeMillis()))
        else { existing.url = url; existing.updatedAt = System.currentTimeMillis() }
        // keep selection if the same server still exists
        val reselected = fresh.firstOrNull { it.raw == selectedRaw && selectedRaw.isNotEmpty() }
        if (reselected != null) settings.selectedServerId = reselected.id
        else if (servers.none { it.id == settings.selectedServerId }) {
            settings.selectedServerId = servers.firstOrNull()?.id
        }
        persist()
    }

    private fun hostOf(url: String): String =
        runCatching { URL(url).host }.getOrDefault(url)

    companion object {
        fun fetch(url: String): String {
            val conn = URL(url).openConnection() as HttpURLConnection
            conn.connectTimeout = 15000
            conn.readTimeout = 20000
            conn.setRequestProperty("User-Agent", "KasraNG/1.0 (Android)")
            conn.instanceFollowRedirects = true
            return conn.inputStream.bufferedReader(Charsets.UTF_8).use { it.readText() }
        }
    }
}
