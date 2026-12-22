package ir.kasra.kasrang.ui

import androidx.compose.material3.LocalTextStyle
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextDirection
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.TextUnit
import androidx.compose.ui.unit.isSpecified
import androidx.compose.ui.unit.sp
import ir.kasra.kasrang.core.Language

internal fun hasPersian(text: String) = text.any { it in '\u0600'..'\u06ff' }

/**
 * Every text of the app. It shows [text] in the chosen language, so screens keep writing plain
 * English. Files in this package get it without an import; don't import material3's Text here.
 * Pass translate = false for names that come from the user.
 */
@Composable
internal fun Text(
    text: String,
    modifier: Modifier = Modifier,
    color: Color = Color.Unspecified,
    fontSize: TextUnit = TextUnit.Unspecified,
    fontWeight: FontWeight? = null,
    fontFamily: FontFamily? = null,
    letterSpacing: TextUnit = TextUnit.Unspecified,
    textAlign: TextAlign? = null,
    lineHeight: TextUnit = TextUnit.Unspecified,
    overflow: TextOverflow = TextOverflow.Clip,
    maxLines: Int = Int.MAX_VALUE,
    style: TextStyle = LocalTextStyle.current,
    translate: Boolean = true,
) {
    val shown = if (translate) Language.tr(text) else text
    val persian = Language.persian
    val letters = hasPersian(shown)
    // A line without Persian, such as an address or "48 ms", keeps its own direction on a Persian page.
    val own = persian && !letters
    androidx.compose.material3.Text(
        shown, modifier, color, fontSize,
        fontWeight = fontWeight,
        fontFamily = fontFamily ?: if (letters) Dastkhat else null,
        // Tracking breaks the joins between Persian letters.
        letterSpacing = if (letters) 0.sp else letterSpacing,
        textAlign = textAlign ?: if (own) TextAlign.Right else null,
        lineHeight = if (letters && lineHeight.isSpecified) lineHeight * 1.2f else lineHeight,
        overflow = overflow, maxLines = maxLines,
        style = if (own) style.copy(textDirection = TextDirection.Ltr) else style,
    )
}

/** Styled text, such as log lines and release notes. It is shown as it is. */
@Composable
internal fun Text(
    text: AnnotatedString,
    modifier: Modifier = Modifier,
    color: Color = Color.Unspecified,
    fontSize: TextUnit = TextUnit.Unspecified,
    fontFamily: FontFamily? = null,
    textAlign: TextAlign? = null,
    lineHeight: TextUnit = TextUnit.Unspecified,
    style: TextStyle = LocalTextStyle.current,
) = androidx.compose.material3.Text(
    text, modifier, color, fontSize, fontFamily = fontFamily, textAlign = textAlign, lineHeight = lineHeight,
    style = if (Language.persian && !hasPersian(text.text)) style.copy(textDirection = TextDirection.Ltr) else style,
)
