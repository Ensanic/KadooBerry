package ir.kasra.kasrang.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import ir.kasra.kasrang.R
import ir.kasra.kasrang.core.Language
import ir.kasra.kasrang.data.ThemeMode

val Inter = FontFamily(
    Font(R.font.inter_regular, FontWeight.Normal),
    Font(R.font.inter_medium, FontWeight.Medium),
    Font(R.font.inter_semibold, FontWeight.SemiBold),
    Font(R.font.inter_bold, FontWeight.Bold),
)

/** Bundled for Persian, under the SIL Open Font License 1.1. */
val Dastkhat = FontFamily(
    Font(R.font.dastkhat_regular, FontWeight.Normal),
    Font(R.font.dastkhat_medium, FontWeight.Medium),
    Font(R.font.dastkhat_semibold, FontWeight.SemiBold),
    Font(R.font.dastkhat_bold, FontWeight.Bold),
)

val JetBrainsMono = FontFamily(
    Font(R.font.jetbrains_mono, FontWeight.Normal),
    Font(R.font.jetbrains_mono_medium, FontWeight.Medium),
)

private fun style(size: Int, weight: FontWeight, line: Int, tracking: Float = 0f) = TextStyle(
    fontFamily = Inter, fontWeight = weight, fontSize = size.sp,
    lineHeight = line.sp, letterSpacing = tracking.sp,
)

private val LatinTypography = Typography(
    displayLarge = style(40, FontWeight.Bold, 44, -1.2f),
    displayMedium = style(30, FontWeight.Bold, 36, -0.8f),
    headlineLarge = style(28, FontWeight.Bold, 33, -0.6f),
    headlineMedium = style(22, FontWeight.SemiBold, 27, -0.4f),
    titleLarge = style(19, FontWeight.SemiBold, 24, -0.3f),
    titleMedium = style(16, FontWeight.SemiBold, 21, -0.2f),
    titleSmall = style(14, FontWeight.SemiBold, 18, -0.1f),
    bodyLarge = style(16, FontWeight.Normal, 23, -0.1f),
    bodyMedium = style(14, FontWeight.Normal, 20, -0.05f),
    bodySmall = style(12, FontWeight.Normal, 17),
    labelLarge = style(14, FontWeight.SemiBold, 18, -0.1f),
    labelMedium = style(12, FontWeight.SemiBold, 16, 0.2f),
    labelSmall = style(11, FontWeight.SemiBold, 14, 0.6f),
)

/** Persian letters need taller lines, and tracking would break their joins. */
private fun TextStyle.persian() =
    copy(fontFamily = Dastkhat, letterSpacing = 0.sp, lineHeight = lineHeight * 1.25f)

private val PersianTypography = LatinTypography.run {
    Typography(
        displayLarge.persian(), displayMedium.persian(), displaySmall.persian(),
        headlineLarge.persian(), headlineMedium.persian(), headlineSmall.persian(),
        titleLarge.persian(), titleMedium.persian(), titleSmall.persian(),
        bodyLarge.persian(), bodyMedium.persian(), bodySmall.persian(),
        labelLarge.persian(), labelMedium.persian(), labelSmall.persian(),
    )
}

val KasraTypography: Typography get() = if (Language.persian) PersianTypography else LatinTypography

/** One scale for corners, shared by every screen. */
object Corners {
    val control = RoundedCornerShape(12.dp)
    val card = RoundedCornerShape(20.dp)
    val hero = RoundedCornerShape(24.dp)
}

@Immutable
data class Palette(
    val accent: Color,
    val background: Color,
    val card: Color,
    val text: Color,
    val muted: Color,
    val faint: Color,
    val dark: Boolean,
) {
    val onAccent = if (dark) Color(0xFF17143F) else Color.White
    val hairline = if (dark) Color(0xFF2B2B37) else Color(0xFFE4E6F0)
    val fieldFill = if (dark) Color(0xFF20202A) else Color(0xFFEDEFF7)
    /** What stands out from a [fieldFill], such as the chosen segment. */
    val raised = if (dark) Color(0xFF353445) else Color.White
    val tonal = lerp(card, accent, if (dark) .20f else .11f)
    val danger = if (dark) Color(0xFFFF9EAA) else Color(0xFFBC2A4A)
    val warning = if (dark) Color(0xFFFFC46B) else Color(0xFF945800)
    val success = if (dark) Color(0xFF5FE0BF) else Color(0xFF087659)
}

val LocalPalette = compositionLocalOf<Palette> { error("Missing KasraTheme") }

fun Modifier.panel(p: Palette, shape: Shape, tint: Color? = null) =
    clip(shape).background(if (tint == null) p.card else p.tonal)
        .border(1.dp, if (tint == null) p.hairline else tint.copy(alpha = .45f), shape)

@Composable
fun KasraTheme(themeMode: ThemeMode, content: @Composable () -> Unit) {
    val dark = when (themeMode) {
        ThemeMode.DEFAULT -> isSystemInDarkTheme()
        ThemeMode.LIGHT -> false
        ThemeMode.DARK -> true
    }
    val context = androidx.compose.ui.platform.LocalContext.current
    val options = remember(context) { Appearance(context) }
    val density = androidx.compose.ui.platform.LocalDensity.current
    val scaled = androidx.compose.ui.unit.Density(density.density, density.fontScale * options.scale / 100f)
    val accent = options.ink(dark)
    val palette = remember(dark, accent) {
        if (dark) Palette(
            accent, Color(0xFF0E0E13), Color(0xFF17171F), Color(0xFFEEF0FF),
            Color(0xFFB1B5D0), Color(0xFF9498B6), true,
        ) else Palette(
            accent, Color(0xFFF3F4FA), Color.White, Color(0xFF13152E),
            Color(0xFF52567A), Color(0xFF666A88), false,
        )
    }
    val scheme = remember(palette) {
        (if (dark) darkColorScheme() else lightColorScheme()).copy(
            primary = accent, onPrimary = palette.onAccent,
            primaryContainer = palette.tonal, onPrimaryContainer = accent,
            secondaryContainer = palette.tonal, onSecondaryContainer = accent,
            background = palette.background, onBackground = palette.text,
            surface = palette.card, onSurface = palette.text, surfaceContainer = palette.card,
            surfaceContainerHigh = palette.card, onSurfaceVariant = palette.muted,
            outline = lerp(palette.hairline, palette.faint, .35f), outlineVariant = palette.hairline, error = palette.danger,
        )
    }
    CompositionLocalProvider(LocalPalette provides palette, LocalAppearance provides options,
        androidx.compose.ui.platform.LocalDensity provides scaled) {
        MaterialTheme(colorScheme = scheme, typography = KasraTypography, content = content)
    }
}
