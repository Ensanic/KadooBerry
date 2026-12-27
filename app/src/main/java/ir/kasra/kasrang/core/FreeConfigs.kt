package ir.kasra.kasrang.core

import android.content.Context
import ir.kasra.kasrang.data.ServerConfig
import kotlinx.coroutines.*
import kotlinx.coroutines.sync.Semaphore
import kotlinx.coroutines.sync.withPermit
import java.io.DataInputStream
import java.io.DataOutputStream
import java.io.File
import java.net.HttpURLConnection
import java.net.InetSocketAddress
import java.net.Socket
import java.net.URL
import java.nio.ByteBuffer
import java.security.MessageDigest
import java.util.Collections
import java.util.zip.GZIPInputStream
import java.util.zip.GZIPOutputStream

/**
 * Low-bandwidth Free Config finder with a compact gzip-compressed binary dead-host DB.
 * Each dead entry is stored as 12 bytes (8-byte SHA-256 hash + 4-byte epoch minutes).
 */
object FreeConfigs {
    private const val DEAD_DB_FILE = "free_dead.bin.gz"
    private const val DEAD_MAGIC = 0x4B424431 // "KBD1"
    private const val DEAD_TTL_MINS = 7 * 24 * 60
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

    private fun nowMins(): Int = (System.currentTimeMillis() / 60_000L).toInt()
    private fun dbFile(context: Context) = File(context.filesDir, DEAD_DB_FILE)

    private fun hostHash(host: String, port: Int): Long {
        val md = MessageDigest.getInstance("SHA-256")
        md.update(host.trim().lowercase().toByteArray(Charsets.UTF_8))
        md.update(':'.code.toByte())
        md.update(((port shr 8) and 0xFF).toByte())
        md.update((port and 0xFF).toByte())
        return ByteBuffer.wrap(md.digest(), 0, 8).long
    }

    fun loadDeadDb(context: Context): MutableMap<Long, Int> {
        val file = dbFile(context)
        if (!file.isFile) return mutableMapOf()
        val map = mutableMapOf<Long, Int>()
        val cutoff = nowMins() - DEAD_TTL_MINS
        runCatching {
            DataInputStream(GZIPInputStream(file.inputStream().buffered())).use { input ->
                if (input.readInt() != DEAD_MAGIC) return@use
                while (true) {
                    val key = try { input.readLong() } catch (_: java.io.EOFException) { break }
                    val ts = input.readInt()
                    if (ts >= cutoff) map[key] = ts
                }
            }
        }
        return map
    }

    fun saveDeadDb(context: Context, map: Map<Long, Int>) {
        val cutoff = nowMins() - DEAD_TTL_MINS
        val entries = map.entries.filter { it.value >= cutoff }
            .sortedByDescending { it.value }
            .take(DEAD_MAX_ENTRIES)
        runCatching {
            DataOutputStream(GZIPOutputStream(dbFile(context).outputStream().buffered())).use { out ->
                out.writeInt(DEAD_MAGIC)
                for ((key, ts) in entries) {
                    out.writeLong(key)
                    out.writeInt(ts)
                }
            }
        }
    }

    fun deadCount(context: Context): Int = loadDeadDb(context).size

    fun clearDeadDb(context: Context) {
        runCatching { dbFile(context).delete() }
        runCatching { File(context.filesDir, "free_dead_hosts.json").delete() }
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
        val seen = HashSet<Long>()
        val candidates = mutableListOf<ServerConfig>()
        var skippedDead = 0
        var sourcesOk = 0

        for (src in sources) {
            val body = fetchSource(src) ?: continue
            sourcesOk++
            val parsed = runCatching { Parser.parseText(body, "Free") }.getOrNull() ?: continue
            for (srv in parsed.servers) {
                val key = hostHash(srv.address, srv.port)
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
        val newlyDeadKeys = Collections.synchronizedList(mutableListOf<Long>())
        var testedCount = 0
        val countLock = Any()
        val sem = Semaphore(4)

        coroutineScope {
            candidates.map { srv ->
                async(Dispatchers.IO) {
                    sem.withPermit {
                        if (working.size >= TARGET_WORKING) return@withPermit
                        synchronized(countLock) { testedCount++ }
                        val key = hostHash(srv.address, srv.port)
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

        val now = nowMins()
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
