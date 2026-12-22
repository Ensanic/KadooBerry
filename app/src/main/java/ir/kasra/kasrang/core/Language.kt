package ir.kasra.kasrang.core

import android.content.Context
import android.content.res.Resources
import android.icu.text.SimpleDateFormat
import android.icu.util.ULocale
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import ir.kasra.kasrang.R
import ir.kasra.kasrang.data.AppLanguage
import org.json.JSONArray
import org.json.JSONObject
import java.text.DateFormat
import java.util.Date
import java.util.Locale
import java.util.concurrent.ConcurrentHashMap

/**
 * English text is the translation key, on Android and on the desktop. Code keeps writing plain
 * English and a new feature only needs its line in windows/web/i18n/fa.json, which the build
 * copies into the assets. The rules match windows/web/i18n.js.
 *
 * Placeholders: {n} {m} {k} {j} numbers, {x} {y} text left as it is, {t} text that is translated too.
 */
object Language {
    private var book by mutableStateOf<Book?>(null)
    private var help = emptyMap<String, Pair<String, String>>()

    /** Reads from Compose follow a language change without a restart. */
    val persian: Boolean get() = book != null

    fun load(context: Context, choice: AppLanguage) {
        if (help.isEmpty()) help = readHelp(context)
        val wanted = when (choice) {
            AppLanguage.SYSTEM -> Resources.getSystem().configuration.locales[0].language == "fa"
            else -> choice == AppLanguage.FA
        }
        if (wanted == persian) return
        book = if (wanted) Book(JSONObject(read(context, "i18n/fa.json"))) else null
    }

    /** The logo as a one-colour icon: the Latin K, or the Persian kaf. */
    val icon: Int get() = if (persian) R.drawable.ic_tile_fa else R.drawable.ic_tile

    fun tr(text: String): String = book?.translate(text) ?: text

    /** A count in the app's own text. Ports, addresses and speeds keep Latin digits. */
    fun digits(count: Int): String = if (persian) Book.digits(count.toString()) else count.toString()

    /** A calendar date: Solar Hijri in Persian, the phone's own format otherwise. */
    fun date(ms: Long): String =
        if (persian) SimpleDateFormat("d MMMM y", ULocale("fa_IR@calendar=persian")).format(Date(ms))
        else DateFormat.getDateInstance(DateFormat.MEDIUM).format(Date(ms))

    fun country(code: String, name: String): String =
        if (persian) Locale("", code).getDisplayCountry(Locale("fa")).ifEmpty { name } else name

    /** The explanation behind a setting's (i) button, found by the setting's English label. */
    fun help(label: String): String? = help[label]?.let { (en, fa) -> if (persian) fa else en }

    private fun read(context: Context, path: String) =
        context.assets.open(path).bufferedReader().use { it.readText() }

    private fun readHelp(context: Context) = buildMap {
        val list = JSONArray(read(context, "i18n/help.json"))
        for (i in 0 until list.length()) {
            val entry = list.getJSONObject(i)
            val labels = entry.getJSONArray("for")
            for (j in 0 until labels.length()) put(labels.getString(j), entry.getString("en") to entry.getString("fa"))
        }
    }
}

internal class Book(source: JSONObject) {
    private class Pattern(val regex: Regex, val names: List<Char>, val value: String, val fixed: Int)

    private val exact = HashMap<String, String>()
    private val patterns: List<Pattern>
    private val seen = ConcurrentHashMap<String, String>()

    init {
        val found = ArrayList<Pattern>()
        for (key in source.keys()) {
            val value = source.getString(key)
            val text = squash(key)
            if (!slot.containsMatchIn(text)) { exact[text] = value; continue }
            val names = slot.findAll(text).map { it.groupValues[1][0] }.toList()
            val parts = text.split(slot)
            val regex = buildString {
                parts.forEachIndexed { index, part ->
                    append(Regex.escape(part))
                    if (index < names.size) append(if (names[index] in NUMBERS) "([\\d.,]+)" else "(.+?)")
                }
            }
            found += Pattern(Regex(regex), names, value, parts.sumOf { it.length })
        }
        // The most specific wording wins over a general one such as "{x} of {y}".
        patterns = found.sortedByDescending { it.fixed }
    }

    fun translate(text: String): String {
        val key = squash(text)
        if (key.isEmpty()) return text
        val out = seen[key] ?: isolate(lookup(key)).also {
            if (seen.size > 3000) seen.clear()
            seen[key] = it
        }
        return if (out == key) text else out
    }

    private fun lookup(text: String): String {
        if (text.none { it in 'a'..'z' || it in 'A'..'Z' }) return text
        exact[text]?.let { return it }
        if (" · " in text) return text.split(" · ").joinToString(" · ") { lookup(it) }
        for (pattern in patterns) {
            val match = pattern.regex.matchEntire(text) ?: continue
            val filled = pattern.names.mapIndexed { index, name ->
                val part = match.groupValues[index + 1]
                name to when (name) {
                    in NUMBERS -> digits(part)
                    't' -> lookup(part)
                    else -> part
                }
            }.toMap()
            return slot.replace(pattern.value) { filled[it.groupValues[1][0]] ?: it.value }
        }
        return text
    }

    companion object {
        private const val NUMBERS = "nmkj"
        private val slot = Regex("\\{(\\w)\\}")
        private val space = Regex("\\s+")
        private val reading = Regex("(?:[↓↑] ?)?[\\d.,]+ (?:ms|[KMGT]?B(?:/s)?)(?![A-Za-z])")

        private fun squash(s: String) = s.replace(space, " ").trim()
        fun digits(s: String) = s.map { if (it in '0'..'9') '۰' + (it - '0') else it }.joinToString("")

        /** "3.6 MB/s" and "48 ms" read left to right, also in the middle of a Persian line. */
        private fun isolate(s: String) =
            if (s.none { it in '\u0600'..'\u06ff' }) s else reading.replace(s) { "\u2066${it.value}\u2069" }
    }
}
