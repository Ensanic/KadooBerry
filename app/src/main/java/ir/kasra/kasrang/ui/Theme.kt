package ir.kasra.kasrang.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.isSystemInDarkTheme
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
import androidx.compose.ui.unit.sp
import ir.kasra.kasrang.R
import ir.kasra.kasrang.data.ThemeMode

// Preserve the stored indices of the existing eight swatches.
val AccentColors = listOf(
    Color(0xFF087767), Color(0xFF175FBF), Color(0xFF7746C2), Color(0xFF915300),
    Color(0xFFB93236), Color(0xFFA52D71), Color(0xFF006C81), Color(0xFF006C64),
    Color(0xFF5146D6),
)

val Inter = FontFamily(
    Font(R.font.inter_regular, FontWeight.Normal),
    Font(R.font.inter_medium, FontWeight.Medium),
    Font(R.font.inter_semibold, FontWeight.SemiBold),
    Font(R.font.inter_bold, FontWeight.Bold),
)

val JetBrainsMono = FontFamily(
    Font(R.font.jetbrains_mono, FontWeight.Normal),
    Font(R.font.jetbrains_mono_medium, FontWeight.Medium),
)

private fun style(size: Int, weight: FontWeight, line: Int, tracking: Float = 0f) = TextStyle(
    fontFamily = Inter, fontWeight = weight, fontSize = size.sp,
    lineHeight = line.sp, letterSpacing = tracking.sp,
)

val KasraTypography = Typography(
    displayLarge = style(40, FontWeight.Bold, 44, -1.2f),
    displayMedium = style(34, FontWeight.Bold, 38, -0.9f),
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
    val onAccent = if (dark) Color(0xFF14132C) else Color.White
    val hairline = if (dark) Color(0xFF363743) else Color(0xFFE2E3EB)
    val fieldFill = if (dark) Color(0xFF292A35) else Color(0xFFEDEEF5)
    val tonal = lerp(card, accent, if (dark) .20f else .11f)
    val danger = if (dark) Color(0xFFFFA3A3) else Color(0xFFB72839)
    val warning = if (dark) Color(0xFFFFCB91) else Color(0xFF904900)
    val success = if (dark) Color(0xFF63DDB7) else Color(0xFF007551)
}

val LocalPalette = compositionLocalOf<Palette> { error("Missing KasraTheme") }

fun Modifier.panel(p: Palette, shape: Shape, tint: Color? = null) =
    clip(shape).background(if (tint == null) p.card else p.tonal)

@Composable
fun KasraTheme(themeMode: ThemeMode, accentIndex: Int, content: @Composable () -> Unit) {
    val dark = when (themeMode) {
        ThemeMode.DEFAULT -> isSystemInDarkTheme()
        ThemeMode.LIGHT -> false
        ThemeMode.DARK -> true
    }
    val swatch = AccentColors.getOrElse(accentIndex) { AccentColors.last() }
    val accent = if (dark) lerp(swatch, Color.White, .58f) else swatch
    val palette = remember(accent, dark) {
        if (dark) Palette(
            accent, Color(0xFF101116), Color(0xFF1D1E26), Color(0xFFF7F7FC),
            Color(0xFFC0C1CE), Color(0xFFA4A6B8), true,
        ) else Palette(
            accent, Color(0xFFF6F7FB), Color.White, Color(0xFF171827),
            Color(0xFF505264), Color(0xFF62667B), false,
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
            outlineVariant = palette.hairline, error = palette.danger,
        )
    }
    CompositionLocalProvider(LocalPalette provides palette) {
        MaterialTheme(colorScheme = scheme, typography = KasraTypography, content = content)
    }
}
