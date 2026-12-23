package ir.kasra.kasrang.core

import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.asStateFlow
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale

/** From the most to the least severe. */
enum class LogLevel {
    ERROR, WARNING, INFO, DEBUG;

    /** The name Xray and backups use. */
    val id get() = name.lowercase(Locale.ROOT)

    companion object {
        fun of(id: String?) = entries.firstOrNull { it.id == id } ?: WARNING
    }
}

data class LogEntry(val time: String, val level: LogLevel, val fromCore: Boolean, val text: String) {
    override fun toString() = "$time [${level.id}] $text"
}

/** Bounded log. Writers never shift the list or invalidate individual Compose rows. */
object LogBus {
    @Volatile private var historyOff = false
    @Volatile var privateSession = false
    val paused: Boolean get() = historyOff || privateSession
    @Synchronized fun pause(value: Boolean) {
        historyOff = value
        if (value) clear()
    }
    private const val MAX = 2000
    private val fmt = SimpleDateFormat("HH:mm:ss", Locale.US)
    private val entries = ArrayDeque<LogEntry>(MAX)
    private val revision = MutableStateFlow(0L)
    val changes = revision.asStateFlow()

    /** The least severe core message to keep. The app's own few entries are always kept. */
    @Volatile var coreLevel = LogLevel.WARNING

    fun add(message: String, level: LogLevel = LogLevel.INFO) = push(message, level, false)

    fun error(message: String) = add(message, LogLevel.ERROR)

    /** Takes one line as Xray wrote it. */
    fun core(line: String) {
        val (level, text) = parse(line)
        if (level <= coreLevel && text.isNotEmpty()) push(text.take(1000), level, true)
    }

    private val tag = Regex("""^[\d/:. ]*\[(Error|Warning|Info|Debug)] """)

    internal fun parse(line: String): Pair<LogLevel, String> {
        val text = line.trim()
        val match = tag.find(text)
            ?: return (if (text.startsWith("Failed")) LogLevel.ERROR else LogLevel.INFO) to text
        return LogLevel.of(match.groupValues[1].lowercase(Locale.ROOT)) to text.substring(match.range.last + 1)
    }

    @Synchronized
    private fun push(text: String, level: LogLevel, fromCore: Boolean) {
        if (paused) return
        if (entries.size == MAX) entries.removeFirst()
        entries.addLast(LogEntry(fmt.format(Date()), level, fromCore, text))
        revision.value++
    }

    @Synchronized
    fun clear() {
        entries.clear()
        revision.value++
    }

    @Synchronized
    fun snapshot(): List<LogEntry> = entries.toList()
}
