package ir.kasra.kasrang.core

import androidx.compose.runtime.mutableStateListOf
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale

/** In-memory live log shown on the Log tab. */
object LogBus {
    val lines = mutableStateListOf<String>()
    private const val MAX = 2000
    private val fmt = SimpleDateFormat("HH:mm:ss", Locale.US)

    @Synchronized
    fun add(message: String) {
        val line = if (message.startsWith("[")) message
        else "[${fmt.format(Date())}] $message"
        lines.add(line)
        while (lines.size > MAX) lines.removeAt(0)
    }

    @Synchronized
    fun clear() = lines.clear()

    fun dump(): String = lines.joinToString("\n")
}
