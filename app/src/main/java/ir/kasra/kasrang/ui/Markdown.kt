package ir.kasra.kasrang.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.text.*
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp

internal enum class NoteKind { HEADING, ITEM, CODE, TEXT }

/** One block of release notes. [marker] is the bullet or number of a list item. */
internal data class NoteBlock(val kind: NoteKind, val text: String, val depth: Int = 0, val marker: String = "")

private val HEADING = Regex("""#{1,6}\s+(.*?)\s*#*""")
private val ITEM = Regex("""(\s*)([-*+]|\d+[.)])\s+(.*)""")
private val RULE = Regex("""([-*_])(\s*\1){2,}""")
private val COMMENT = Regex("""<!--[\s\S]*?-->""")
private val INLINE = Regex(
    """\\([\\`*_{}\[\]()#+.!~>|-])""" +
        """|(`+)([\s\S]*?[^`])\2(?!`)""" +
        """|!?\[([^\]]*)]\(([^)\s]+)(?:\s+"[^"]*")?\)""" +
        """|\*\*(?=\S)([\s\S]*?\S)\*\*""" +
        """|(?<!\w)__(?=\S)([\s\S]*?\S)__(?!\w)""" +
        """|~~(?=\S)([\s\S]*?\S)~~""" +
        """|\*(?=[^\s*])([\s\S]*?[^\s*])\*(?!\*)""" +
        """|(?<!\w)_(?=[^\s_])([\s\S]*?[^\s_])_(?!\w)""" +
        """|(https?://[^\s<>)]+[^\s<>).,;:!?])"""
)

/** Splits the Markdown used in GitHub release notes into blocks. */
internal fun parseNotes(source: String): List<NoteBlock> {
    val out = mutableListOf<NoteBlock>()
    val indents = mutableListOf<Int>()
    var open = false
    val lines = source.replace("\r\n", "\n").replace(COMMENT, "").split("\n")
    var i = 0
    while (i < lines.size) {
        val line = lines[i++].replace("\t", "    ")
        val body = line.trim()
        val item = ITEM.matchEntire(line)
        when {
            body.isEmpty() -> open = false
            body.startsWith("```") -> {
                val code = mutableListOf<String>()
                while (i < lines.size && !lines[i].trim().startsWith("```")) code += lines[i++]
                i++
                out += NoteBlock(NoteKind.CODE, code.joinToString("\n"))
                open = false
            }
            HEADING.matches(body) -> {
                out += NoteBlock(NoteKind.HEADING, HEADING.matchEntire(body)!!.groupValues[1])
                indents.clear()
                open = false
            }
            RULE.matches(body) -> open = false
            item != null -> {
                val (space, mark, text) = item.destructured
                while (indents.isNotEmpty() && indents.last() > space.length) indents.removeAt(indents.lastIndex)
                if (indents.isEmpty() || space.length >= indents.last() + 2) indents += space.length
                val marker = if (mark[0].isDigit()) mark else "•"
                out += NoteBlock(NoteKind.ITEM, text, indents.lastIndex, marker)
                open = true
            }
            open -> out[out.lastIndex] = out.last().let { it.copy(text = it.text + " " + body) }
            else -> {
                if (!line.startsWith(" ")) indents.clear()
                out += NoteBlock(NoteKind.TEXT, body.removePrefix(">").trim(), indents.size)
                open = true
            }
        }
    }
    return out
}

internal fun inlineNotes(source: String, strong: Color, link: Color): AnnotatedString = buildAnnotatedString {
    fun add(text: String) {
        var from = 0
        for (m in INLINE.findAll(text)) {
            append(text.substring(from, m.range.first))
            from = m.range.last + 1
            val g = m.groups
            fun styled(style: SpanStyle, inner: String) = withStyle(style) { add(inner) }
            fun linked(url: String, content: () -> Unit) {
                val style = TextLinkStyles(SpanStyle(color = link, textDecoration = TextDecoration.Underline))
                if (url.startsWith("https://") || url.startsWith("http://"))
                    withLink(LinkAnnotation.Url(url, style)) { content() }
                else content()
            }
            when {
                g[1] != null -> append(g[1]!!.value)
                g[3] != null -> withStyle(SpanStyle(fontFamily = FontFamily.Monospace, color = strong)) {
                    append(g[3]!!.value.trim())
                }
                g[5] != null -> linked(g[5]!!.value) { add(g[4]!!.value) }
                g[6] != null || g[7] != null ->
                    styled(SpanStyle(fontWeight = FontWeight.Bold, color = strong), (g[6] ?: g[7])!!.value)
                g[8] != null -> styled(SpanStyle(textDecoration = TextDecoration.LineThrough), g[8]!!.value)
                g[9] != null || g[10] != null ->
                    styled(SpanStyle(fontStyle = FontStyle.Italic), (g[9] ?: g[10])!!.value)
                else -> linked(m.value) { append(m.value) }
            }
        }
        append(text.substring(from))
    }
    add(source)
}

@Composable
internal fun ReleaseNotes(source: String) {
    val p = LocalPalette.current
    val blocks = remember(source) { parseNotes(source) }
    // Notes are usually English, so they keep their own direction in the Persian app.
    val direction = if (hasPersian(source)) LayoutDirection.Rtl else LayoutDirection.Ltr
    CompositionLocalProvider(LocalLayoutDirection provides direction) { SelectionContainer {
        Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
            for (block in blocks) {
                val text = remember(block, p) {
                    if (block.kind == NoteKind.CODE) AnnotatedString(block.text)
                    else inlineNotes(block.text, p.text, p.accent)
                }
                when (block.kind) {
                    NoteKind.HEADING -> Text(text, Modifier.padding(top = 6.dp), color = p.text,
                        style = KasraTypography.titleMedium)
                    NoteKind.ITEM -> Row(Modifier.padding(start = (block.depth * 16).dp)) {
                        Text(block.marker, Modifier.widthIn(min = 18.dp), color = p.accent,
                            style = KasraTypography.bodyMedium)
                        Text(text, Modifier.weight(1f), color = p.muted, style = KasraTypography.bodyMedium)
                    }
                    NoteKind.CODE -> Text(text, Modifier.fillMaxWidth()
                        .background(p.tonal, RoundedCornerShape(10.dp)).padding(10.dp), color = p.text,
                        fontFamily = FontFamily.Monospace, style = KasraTypography.bodySmall)
                    NoteKind.TEXT -> Text(text, Modifier.padding(start = (block.depth * 16).dp), color = p.muted,
                        style = KasraTypography.bodyMedium)
                }
            }
        }
    } }
}
