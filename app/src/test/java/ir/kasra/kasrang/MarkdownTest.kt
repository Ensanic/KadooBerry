package ir.kasra.kasrang

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.LinkAnnotation
import androidx.compose.ui.text.font.FontWeight
import ir.kasra.kasrang.ui.NoteBlock
import ir.kasra.kasrang.ui.NoteKind.*
import ir.kasra.kasrang.ui.inlineNotes
import ir.kasra.kasrang.ui.parseNotes
import ir.kasra.kasrang.ui.plainMarkdown
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Test

class MarkdownTest {
    private fun inline(source: String) = inlineNotes(source, Color.White, Color.Cyan)

    @Test fun splitsReleaseNotesIntoBlocks() {
        val notes = "<!-- generated -->\r\n## What's new\r\n\r\n**Fixes**\r\n- One\r\n  wrapped\r\n  - Nested\r\n* Two\r\n\r\n1. First\r\n```\n**raw**\n```\nEnd"
        assertEquals(listOf(
            NoteBlock(HEADING, "What's new"),
            NoteBlock(TEXT, "**Fixes**"),
            NoteBlock(ITEM, "One wrapped", 0, "•"),
            NoteBlock(ITEM, "Nested", 1, "•"),
            NoteBlock(ITEM, "Two", 0, "•"),
            NoteBlock(ITEM, "First", 0, "1."),
            NoteBlock(CODE, "**raw**"),
            NoteBlock(TEXT, "End"),
        ), parseNotes(notes))
    }

    @Test fun removesInlineMarkers() {
        val text = inline("The **new `DNS` tab** is *here*, ~~gone~~ [docs](https://example.org/a_b) \\*ok\\*")
        assertEquals("The new DNS tab is here, gone docs *ok*", text.text)
        val bold = text.spanStyles.single { it.item.fontWeight == FontWeight.Bold }
        assertEquals("new DNS tab", text.text.substring(bold.start, bold.end))
    }

    @Test fun keepsPlainTextAndLinksIntact() {
        val source = "snake_case_name 2 * 3 * 4 https://example.org/x_y_z/v1.5.0...v1.6.0"
        val text = inline(source)
        assertEquals(source, text.text)
        val link = text.getLinkAnnotations(0, text.length).single().item as LinkAnnotation.Url
        assertEquals("https://example.org/x_y_z/v1.5.0...v1.6.0", link.url)
    }

    @Test fun turnsTheHtmlDownloadTableIntoLinks() {
        fun badge(file: String, alt: String) =
            """<a href="https://example.org/$file"><img src="https://img.shields.io/badge/x?logo=a&logoColor=white" alt="$alt"></a>"""
        val notes = """
            ## Download

            <table>
            <thead>
            <tr><th>System</th><th>Download</th></tr>
            </thead>
            <tbody>
            <tr><td>Android</td><td>${badge("a_1.apk", "APK Universal")}<br>${badge("b.apk", "APK ARMv8")}</td></tr>
            <tr><td rowspan="2">Linux</td><td>${badge("c.AppImage", "AppImage x86_64")}</td></tr>
            <tr><td>${badge("d.deb", "DEB amd64")}</td></tr>
            </tbody>
            </table>
        """.trimIndent()
        val blocks = parseNotes(notes)
        assertEquals(listOf(
            HEADING to "Download",
            TEXT to "System · Download",
            ITEM to "Android: APK Universal · APK ARMv8",
            ITEM to "Linux: AppImage x86_64 · DEB amd64",
        ), blocks.map { it.kind to inline(it.text).text })
        val android = inline(blocks[2].text)
        assertEquals(listOf("https://example.org/a_1.apk", "https://example.org/b.apk"),
            android.getLinkAnnotations(0, android.length).map { (it.item as LinkAnnotation.Url).url })
        // Notes are cut at a fixed length, which can fall anywhere in the table.
        for (end in notes.indices) for (block in parseNotes(notes.take(end)))
            assertFalse("$end: ${block.text}", Regex("<|href").containsMatchIn(inline(block.text).text))
    }

    @Test fun readsMarkdownTablesAndOtherHtml() {
        assertEquals(listOf(
            NoteBlock(TEXT, "**File · Size**"),
            NoteBlock(ITEM, "**`a|b`**: 2 MB", 0, "•"),
            NoteBlock(TEXT, "End"),
        ), parseNotes("| File | Size |\n|---|:-:|\n| `a|b` | 2 MB |\n\nEnd"))
        assertEquals(listOf(
            NoteBlock(HEADING, "Title"),
            NoteBlock(TEXT, "**More**"),
            NoteBlock(ITEM, "One & two", 0, "•"),
            NoteBlock(ITEM, "Deep", 1, "1."),
            NoteBlock(TEXT, "**Bold** `x<y>` [z](https://example.org/%28q%29)"),
        ), parseNotes("<h2 align=center>Title</h2><details><summary><b>More</b></summary><ul><li>One &amp; two<ol><li>Deep</li></ol>" +
            "</li></ul></details><p><b>Bold</b> <code>x&lt;y&gt;</code> <a href='https://example.org/(q)'>z</a></p>"))
    }

    @Test fun leavesCodeAndAngleBracketsAlone() {
        for (text in listOf("`<b>x</b>` stays", "List<String> and 1 < 2", "a | b"))
            assertEquals(text, plainMarkdown(text))
        assertEquals(listOf(NoteBlock(CODE, "<table>")), parseNotes("```html\n<table>\n```"))
        assertEquals("[CI](https://example.org)", plainMarkdown("[![CI](https://example.org/i.svg)](https://example.org)"))
    }
}
