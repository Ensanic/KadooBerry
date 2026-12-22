package ir.kasra.kasrang

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.LinkAnnotation
import androidx.compose.ui.text.font.FontWeight
import ir.kasra.kasrang.ui.NoteBlock
import ir.kasra.kasrang.ui.NoteKind.*
import ir.kasra.kasrang.ui.inlineNotes
import ir.kasra.kasrang.ui.parseNotes
import org.junit.Assert.assertEquals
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
}
