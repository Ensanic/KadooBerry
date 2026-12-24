package ir.kasra.kasrang.ui

// GitHub also allows HTML and tables in release notes. Both become plain Markdown here:
// a table row turns into a list item, which fits a phone, and other tags are dropped.
// windows/web/markdown.js does the same on desktop, so keep the two in step.

private val I = RegexOption.IGNORE_CASE
private val TAG = Regex(
    """</?(?:a|abbr|b|big|blockquote|br|caption|center|cite|code|col|colgroup|dd|del|details|div|dl|dt|em|""" +
        """figcaption|figure|font|g-emoji|h[1-6]|hr|i|img|ins|kbd|li|mark|ol|p|picture|pre|q|s|samp|section|small|""" +
        """source|span|strike|strong|sub|summary|sup|table|tbody|td|tfoot|th|thead|tr|tt|u|ul|var|video)""" +
        """(?=[\s/>])[^<>]*>""", I)
private val FENCE = Regex("""^[ \t]*(`{3,}|~{3,})[^\n]*\n[\s\S]*?(?:^[ \t]*\1[^\n]*$|\z)""", RegexOption.MULTILINE)
private val CODE_SPAN = Regex("""(?<!`)(`+)(?!`)[^\n]*?[^`\n]\1(?!`)""")
private val HTML_COMMENT = Regex("""<!--[\s\S]*?(?:-->|\z)""")
private val CUT_TAG = Regex("""</?(?:[a-z][a-z0-9-]*(?:\s[^<>]*)?)?\z""", I)
private val PRE = Regex("""<pre\b[^<>]*>([\s\S]*?)</pre>""", I)
private val CODE_TAG = Regex("""<(code|kbd|samp|tt)\b[^<>]*>([\s\S]*?)</\1>""", I)
private val BADGE_LINK = Regex("""\[!\[([^\]]*)\]\([^)]*\)\]\(([^)\s]+)[^)]*\)""")
private val IMAGE = Regex("""<img\b[^<>]*>""", I)
private val ANCHOR = Regex("""(<a\s[^<>]*>)([\s\S]*?)</a>""", I)
private val AUTOLINK = Regex("""<(https?://[^\s<>]+)>""", I)
private val EMPHASIS = listOf("b|strong" to "**", "i|em" to "*", "s|del|strike" to "~~").map { (tags, mark) ->
    Regex("""<($tags)(?=[\s>])[^<>]*>(\s*)([\s\S]*?)(\s*)</\1>""", I) to mark
}
private val TABLE = Regex("""<table\b[^<>]*>([\s\S]*?)(?:</table>|\z)""", I)
private val TABLE_ROW = Regex("""<tr\b[^<>]*>""", I)
private val TABLE_CELL = Regex("""<(t[dh])\b([^<>]*)>([\s\S]*?)(?=<t[dh]\b|</t[dhr]\b|\z)""", I)
private val CELL_BREAK = Regex("""<br\b[^<>]*>|</(?:p|li|div)>""", I)
private val HTML_HEADING = Regex("""<h([1-6])\b[^<>]*>([\s\S]*?)</h\1>""", I)
private val SUMMARY = Regex("""<summary\b[^<>]*>([\s\S]*?)</summary>""", I)
private val BLOCK_TAG = Regex(
    """<(/?)(ul|ol|li|p|div|section|center|details|blockquote|figure|dl|dt|dd|br|hr)(?=[\s/>])[^<>]*>\s*""", I)
private val LIST_LINE = Regex("""\s*([-*+]|\d+[.)])\s.*""")
private val SPACES = Regex("""\s+""")
private val PIPE = Regex("""(?<!\\)\|""")
private val PIPE_RULE = Regex(""":?-+:?""")
private val KEPT = Regex("\uE000(\\d+)\uE001")
private val ENTITY = Regex("""&(?:#(\d{1,7})|#[xX]([0-9a-fA-F]{1,6})|([a-z]{2,6}));""")
private val ENTITY_NAMES = mapOf(
    "amp" to "&", "lt" to "<", "gt" to ">", "quot" to "\"", "apos" to "'", "nbsp" to " ", "middot" to "·",
    "bull" to "•", "hellip" to "…", "ndash" to "–", "mdash" to "—", "copy" to "©", "reg" to "®", "trade" to "™",
    "rarr" to "→", "larr" to "←", "times" to "×",
)

private fun decodeEntities(text: String) = ENTITY.replace(text) { m ->
    val (dec, hex, name) = m.destructured
    if (name.isNotEmpty()) ENTITY_NAMES[name] ?: m.value
    else {
        val code = if (dec.isNotEmpty()) dec.toInt() else hex.toInt(16)
        if (code in 1..0x10FFFF && code !in 0xD800..0xDFFF) String(Character.toChars(code)) else m.value
    }
}

private fun attribute(tag: String, name: String): String {
    val m = Regex("""\s$name\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s"'>]+))""", I).find(tag) ?: return ""
    return decodeEntities(m.groupValues.drop(1).firstOrNull { it.isNotEmpty() }.orEmpty()).trim()
}

private fun oneLine(text: String) = text.replace(SPACES, " ").trim()
private fun withoutTags(text: String) = oneLine(text.replace(TAG, " "))

private class TableRow(val cells: List<String>, val header: Boolean, val rowspan: Int = 1)

private fun tableItems(rows: List<TableRow>): String {
    val out = mutableListOf<String>()
    var span = 0
    for (row in rows) {
        val cells = row.cells.map { it.trim() }.filter { it.isNotEmpty() }
        when {
            cells.isEmpty() -> Unit
            row.header -> {
                out += "**" + cells.joinToString(" · ").replace("**", "") + "**"
                out += ""
            }
            span > 0 && out.isNotEmpty() -> {
                span--
                out[out.lastIndex] = out.last() + " · " + cells.joinToString(" · ")
            }
            else -> {
                span = row.rowspan - 1
                val first = cells.first()
                val label = if ("**" in first || "](" in first) first else "**$first**"
                out += "- " + if (cells.size > 1) label + ": " + cells.drop(1).joinToString(" · ") else first
            }
        }
    }
    return "\n\n" + out.joinToString("\n") + "\n\n"
}

private fun htmlTable(table: String) = tableItems(table.split(TABLE_ROW).drop(1).mapIndexed { index, row ->
    val cells = TABLE_CELL.findAll(row).toList()
    TableRow(
        cells.map { cell ->
            cell.groupValues[3].replace(SPACES, " ").replace(CELL_BREAK, "\n").replace(TAG, "")
                .split("\n").map { it.trim() }.filter { it.isNotEmpty() }.joinToString(" · ")
        },
        header = index == 0 && cells.all { it.groupValues[1].equals("th", true) },
        rowspan = cells.firstOrNull()?.let { attribute(it.groupValues[2], "rowspan").toIntOrNull() }
            ?.coerceIn(1, 1000) ?: 1,
    )
})

private fun pipeTables(text: String): String {
    fun split(line: String): List<String> {
        val body = line.trim().removePrefix("|")
        val end = if (body.endsWith("|") && !body.endsWith("\\|")) body.dropLast(1) else body
        return end.split(PIPE).map { it.replace("\\|", "|") }
    }
    val lines = text.split("\n")
    val out = mutableListOf<String>()
    var i = 0
    while (i < lines.size) {
        val rule = lines.getOrNull(i + 1).orEmpty()
        if ("|" !in lines[i] || "|" !in rule || !split(rule).all { PIPE_RULE.matches(it.trim()) }) {
            out += lines[i++]
            continue
        }
        val rows = mutableListOf(TableRow(split(lines[i]), header = true))
        i += 2
        while (i < lines.size && "|" in lines[i]) rows += TableRow(split(lines[i++]), header = false)
        out += tableItems(rows)
    }
    return out.joinToString("\n")
}

/** Turns the HTML and the tables in release notes into the Markdown that [parseNotes] reads. */
internal fun plainMarkdown(source: String): String {
    // Code keeps its text exactly, so it waits outside while the rest changes.
    val kept = mutableListOf<String>()
    fun keep(text: String): String { kept += text; return "\uE000${kept.lastIndex}\uE001" }
    fun restore(text: String): String =
        KEPT.replace(text) { m -> restore(m.groupValues[1].toIntOrNull()?.let(kept::getOrNull).orEmpty()) }
    fun literal(text: String) = decodeEntities(restore(text).replace(TAG, ""))

    var text = source.replace("\r\n", "\n").replace("\r", "\n").replace("\uE000", "").replace("\uE001", "")
    text = FENCE.replace(text) { keep(it.value) }
    text = CODE_SPAN.replace(text) { keep(it.value) }
    // The app shortens very long notes, which can cut a tag in half.
    text = text.replace(HTML_COMMENT, "").replace(CUT_TAG, "")
    text = PRE.replace(text) {
        "\n\n" + keep("```\n" + literal(it.groupValues[1]).removePrefix("\n").removeSuffix("\n") + "\n```") + "\n\n"
    }
    text = CODE_TAG.replace(text) {
        val inner = literal(it.groupValues[2]).trim()
        if (inner.isEmpty() || "`" in inner) inner else keep("`$inner`")
    }
    text = BADGE_LINK.replace(text) { "[${it.groupValues[1]}](${it.groupValues[2]})" }
    text = IMAGE.replace(text) { m ->
        attribute(m.value, "alt").replace("[", "(").replace("]", ")")
            .replace(Regex("""[\\*_~|]""")) { "\\" + it.value }
    }
    text = ANCHOR.replace(text) {
        val url = attribute(it.groupValues[1], "href").replace("(", "%28").replace(")", "%29").replace(SPACES, "%20")
        val label = withoutTags(it.groupValues[2])
        if (label.isEmpty() || url.isEmpty() || "[" in label || "]" in label) label else "[$label]($url)"
    }
    text = AUTOLINK.replace(text) { it.groupValues[1] }
    for ((pattern, mark) in EMPHASIS) text = pattern.replace(text) {
        val (_, before, inner, after) = it.destructured
        if (inner.isEmpty()) before + after else before + mark + inner + mark + after
    }
    text = TABLE.replace(text) { htmlTable(it.groupValues[1]) }
    text = HTML_HEADING.replace(text) {
        "\n\n" + "#".repeat(it.groupValues[1].toInt()) + " " + withoutTags(it.groupValues[2]) + "\n\n"
    }
    text = SUMMARY.replace(text) { "\n\n**" + withoutTags(it.groupValues[1]).replace("**", "") + "**\n\n" }
    // The next number of each open list, or 0 for bullets.
    val lists = mutableListOf<Int>()
    val all = text
    text = BLOCK_TAG.replace(all) { m ->
        val close = m.groupValues[1].isNotEmpty()
        when (val tag = m.groupValues[2].lowercase()) {
            "ul", "ol" -> {
                if (close) lists.removeLastOrNull() else lists.add(if (tag == "ol") 1 else 0)
                if (lists.isEmpty()) "\n\n" else ""
            }
            "li" -> if (close) "" else {
                val n = lists.lastOrNull() ?: 0
                if (n > 0) lists[lists.lastIndex]++
                "\n" + "   ".repeat((lists.size - 1).coerceAtLeast(0)) + if (n > 0) "$n. " else "- "
            }
            "hr" -> "\n\n---\n\n"
            else -> {
                val line = all.substring(0, m.range.first).substringAfterLast("\n")
                if (lists.isNotEmpty() || tag == "br" && LIST_LINE.matches(line)) " " else "\n\n"
            }
        }
    }
    return restore(pipeTables(decodeEntities(text.replace(TAG, ""))))
}
