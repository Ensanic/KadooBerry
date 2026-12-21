package ir.kasra.kasrang.core

import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.asStateFlow
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale

/** Bounded log. Writers never shift the list or invalidate individual Compose rows. */
object LogBus {
    private const val MAX = 2000
    private val fmt = SimpleDateFormat("HH:mm:ss", Locale.US)
    private val lines = ArrayDeque<String>(MAX)
    private val revision = MutableStateFlow(0L)
    val changes = revision.asStateFlow()

    @Synchronized
    fun add(message: String) {
        if (lines.size == MAX) lines.removeFirst()
        lines.addLast(if (message.startsWith("[")) message else "[${fmt.format(Date())}] $message")
        revision.value++
    }

    @Synchronized
    fun clear() {
        lines.clear()
        revision.value++
    }

    @Synchronized
    fun snapshot(): List<String> = lines.toList()

    fun dump(): String = snapshot().joinToString("\n")
}
