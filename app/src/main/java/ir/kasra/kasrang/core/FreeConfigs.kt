package ir.kasra.kasrang.core

import android.content.Context
import ir.kasra.kasrang.data.ServerConfig
import kotlinx.coroutines.*
import kotlinx.coroutines.sync.Semaphore
import kotlinx.coroutines.sync.withPermit
import org.json.JSONObject
import java.io.File
import java.net.HttpURLConnection
import java.net.InetSocketAddress
import java.net.Socket
import java.net.URL
import java.util.Collections

/**
 * Low-bandwidth Free Config finder with a lightweight local dead-host database.
 * Only runs when the user explicitly taps Find servers in the Free tab.
 */
object FreeConfigs {
    private const val DEAD_DB_FILE = "free_dead_hosts.json"
    private const val DEAD_TTL_SECS = 7L * 24L * 3600L
    private const val DEAD_MAX_ENTRIES = 5_000
    private const val SOURCE_MAX_BYTES = 128 * 1024
    private const val MAX_CANDIDATES_PER_SCAN = 24
    private const val TARGET_WORKING = 12

    val DEFAULT_SOURCES = listOf(
        "https://raw.githubusercontent.com/barry-far/V2ray-Config/main/Sub1.txt",
        "https://raw.githubusercontent.com/Epodonios/v2ray-configs/main/Sub1.txt",
        "https://raw.githubusercontent.com/yebekhe/TVC/main/subscriptions/xray/normal/mix",
        "https://raw.githubusercontent.com/mahdibland/V2RayAggregator/master/sub/sub_merge.txt",
    )

    data class FreeServer(
        val server: ServerConfig,
        val pingMs: Long,
    )

    data class ScanReport(
        val working: List<FreeServer>,
        val tested: Int,
        val skippedDead: Int,
        val newlyDead: Int,
        val totalDead: Int,
        val sourcesOk: Int,
    )

    private fun nowSecs() = System.currentTimeMillis() / 1000L
    private fun dbFile(context: Context) = File(context.filesDir, DEAD_DB_FILE)
    private fun hostKey(host: String, port: Int) = "${host.trim().lowercase()}:$port"

    fun loadDeadDb(context: Context): MutableMap<String, Long> {
        val file = dbFile(context)
        if (!file.isFile) return mutableMapOf()
        val map = mutableMapOf<String, Long>()
        val cutoff = nowSecs() - DEAD_TTL_SECS
        runCatching {
            val obj = JSONObject(file.readText(Charsets.UTF_8))
            val keys = obj.keys()
            while (keys.hasNext()) {
                val k = keys.next()
                val ts = obj.optLong(k, 0L)
                if (ts >= cutoff) map[k] = ts
            }
        }
        return map
    }

    fun saveDeadDb(context: Context, map: Map<String, Long>) {
        val cutoff = nowSecs() - DEAD_TTL_SECS
        val entries = map.entries.filter { it.value >= cutoff }
            .sortedByDescending { it.value }
            .take(DEAD_MAX_ENTRIES)
        val obj = JSONObject()
        entries.forEach { (k, v) -> obj.put(k, v) }
        runCatching { dbFile(context).writeText(obj.toString(), Charsets.UTF_8) }
    }

    fun deadCount(context: Context): Int = loadDeadDb(context).size

    fun clearDeadDb(context: Context) {
        runCatching { dbFile(context).delete() }
    }

    private fun fetchSource(url: String): String? = runCatching {
        val conn = (URL(url).openConnection() as HttpURLConnection).apply {
            connectTimeout = 10_000
            readTimeout = 10_000
            setRequestProperty("User-Agent", "KadooBerry")
            setRequestProperty("Range", "bytes=0-${SOURCE_MAX_BYTES - 1}")
        }
        try {
            val code = conn.responseCode
            if (code !in 200..299) return@runCatching null
            conn.inputStream.use { input ->
                val buf = ByteArray(SOURCE_MAX_BYTES)
                var total = 0
                while (total < buf.size) {
                    val n = input.read(buf, total, buf.size - total)
                    if (n <= 0) break
                    total += n
                }
                String(buf, 0, total, Charsets.UTF_8).takeIf { it.isNotBlank() }
            }
        } finally {
            conn.disconnect()
        }
    }.getOrNull()

    private fun tcpReachable(host: String, port: Int): Boolean = runCatching {
        Socket().use { it.connect(InetSocketAddress(host, port), 1_600) }
        true
    }.getOrDefault(false)

    suspend fun scan(
        context: Context,
        state: AppState,
        customSources: List<String>? = null,
    ): ScanReport = withContext(Dispatchers.IO) {
        val sources = customSources
            ?.map(String::trim)
            ?.filter { it.startsWith("https://") }
            ?.take(8)
            ?.ifEmpty { null }
            ?: DEFAULT_SOURCES

        val dead = loadDeadDb(context)
        val seen = HashSet<String>()
        val candidates = mutableListOf<ServerConfig>()
        var skippedDead = 0
        var sourcesOk = 0

        for (src in sources) {
            val body = fetchSource(src) ?: continue
            sourcesOk++
            val parsed = runCatching { Parser.parseText(body, "Free") }.getOrNull() ?: continue
            for (srv in parsed.servers) {
                val key = hostKey(srv.address, srv.port)
                if (!seen.add(key)) continue
                if (dead.containsKey(key)) {
                    skippedDead++
                    continue
                }
                candidates.add(srv)
                if (candidates.size >= MAX_CANDIDATES_PER_SCAN) break
            }
            if (candidates.size >= MAX_CANDIDATES_PER_SCAN) break
        }

        if (sourcesOk == 0) {
            error("Could not reach free config sources. Check your connection.")
        }

        val working = Collections.synchronizedList(mutableListOf<FreeServer>())
        val newlyDeadKeys = Collections.synchronizedList(mutableListOf<String>())
        var testedCount = 0
        val countLock = Any()
        val sem = Semaphore(4)

        coroutineScope {
            candidates.map { srv ->
                async(Dispatchers.IO) {
                    sem.withPermit {
                        if (working.size >= TARGET_WORKING) return@withPermit
                        synchronized(countLock) { testedCount++ }
                        val key = hostKey(srv.address, srv.port)
                        if (!tcpReachable(srv.address, srv.port)) {
                            newlyDeadKeys.add(key)
                            return@withPermit
                        }
                        val ms = runCatching { CoreManager.ping(context, srv, state.settings) }.getOrDefault(-1L)
                        if (ms > 0) {
                            working.add(FreeServer(srv, ms))
                        } else {
                            newlyDeadKeys.add(key)
                        }
                    }
                }
            }.awaitAll()
        }

        val now = nowSecs()
        for (key in newlyDeadKeys) dead[key] = now
        if (newlyDeadKeys.isNotEmpty()) saveDeadDb(context, dead)

        ScanReport(
            working = working.sortedBy { it.pingMs },
            tested = testedCount,
            skippedDead = skippedDead,
            newlyDead = newlyDeadKeys.size,
            totalDead = dead.size,
            sourcesOk = sourcesOk,
        )
    }
}
