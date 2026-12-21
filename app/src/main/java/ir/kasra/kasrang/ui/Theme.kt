package ir.kasra.kasrang.ui

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Outline
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import ir.kasra.kasrang.R
import ir.kasra.kasrang.data.ThemeMode
import kotlin.math.sin
import kotlin.random.Random

val AccentColors = listOf(
    Color(0xFF2EE6A8), // mint (default)
    Color(0xFF4DA3FF), // blue
    Color(0xFF9B6DFF), // purple
    Color(0xFFFFB02E), // amber
    Color(0xFFFF5A4E), // red
    Color(0xFFFF4E9A), // pink
    Color(0xFF17C3B2), // teal
    Color(0xFF2DD4BF), // Kasra logo teal
)

/** Inter — bundled, SF-like grotesque. No Roboto anywhere. */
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

/**
 * Liquid Glass palette (iOS 26). [glass] 0..1 from the Settings slider drives
 * translucency, specular strength, rim brightness, shadow and aurora depth.
 */
data class Palette(
    val accent: Color,
    val background: Color,
    val card: Color,
    val cardBorder: Color,
    val text: Color,
    val muted: Color,
    val faint: Color,
    val dark: Boolean,
    val glass: Float = 0.7f,
) {
    /** Base white/black wash inside glass. More glass = clearer. */
    val glassAlpha: Float get() = if (dark) 0.16f - 0.10f * glass else 0.62f - 0.30f * glass
    val highlightAlpha: Float get() = 0.10f + 0.55f * glass
    val borderAlpha: Float get() = 0.14f + 0.46f * glass
    val shadowElevation: Dp get() = (4f + 18f * glass).dp
    val onAccent: Color get() = Color(0xFF04110B)
    val hairline: Color get() = if (dark) Color.White.copy(alpha = 0.09f) else Color.Black.copy(alpha = 0.08f)
    val fieldFill: Color get() = if (dark) Color.Black.copy(alpha = 0.28f) else Color.White.copy(alpha = 0.55f)
}

val LocalPalette = staticCompositionLocalOf<Palette> { error("no palette") }

/**
 * True Liquid Glass material, layered like iOS 26:
 *  1. soft ambient shadow tinted by the accent
 *  2. diagonal frosted fill — bright top-left, clear bottom-right, accent sheen
 *  3. specular rim: a gradient stroke, brilliant along the top edge,
 *     fading down the sides, with a faint counter-glow at the bottom
 *  4. inner top highlight band (the "liquid" meniscus)
 * Works on every API level over the pre-blurred aurora backdrop.
 */
fun Modifier.glass(p: Palette, shape: Shape, tint: Color? = null): Modifier {
    val sheen = tint ?: p.accent
    val fill = Brush.linearGradient(
        colors = listOf(
            Color.White.copy(alpha = p.glassAlpha + p.highlightAlpha * 0.30f),
            Color.White.copy(alpha = p.glassAlpha * 0.55f),
            sheen.copy(alpha = p.glassAlpha * 0.45f),
            Color.White.copy(alpha = p.glassAlpha * 0.30f),
        ),
        start = Offset(0f, 0f),
        end = Offset(600f, 900f),
    )
    return this
        .shadow(
            elevation = p.shadowElevation,
            shape = shape,
            ambientColor = Color.Black.copy(alpha = if (p.dark) 0.55f else 0.18f),
            spotColor = sheen.copy(alpha = 0.28f),
        )
        .clip(shape)
        .background(fill)
        .drawWithContent {
            drawContent()
            val outline = shape.createOutline(size, layoutDirection, this)
            // Specular rim, brightest at the top like light catching glass.
            val rim = Brush.verticalGradient(
                colors = listOf(
                    Color.White.copy(alpha = (p.borderAlpha + 0.38f).coerceAtMost(1f)),
                    Color.White.copy(alpha = p.borderAlpha * 0.55f),
                    sheen.copy(alpha = p.borderAlpha * 0.35f),
                    Color.White.copy(alpha = p.borderAlpha * 0.22f),
                )
            )
            when (outline) {
                is Outline.Rounded -> {
                    val rr = outline.roundRect
                    drawRoundRect(
                        brush = rim,
                        topLeft = Offset(0.75f, 0.75f),
                        size = Size(size.width - 1.5f, size.height - 1.5f),
                        cornerRadius = CornerRadius(rr.topLeftCornerRadius.x, rr.topLeftCornerRadius.y),
                        style = Stroke(width = 1.5f),
                    )
                    // Inner meniscus highlight just below the top edge.
                    val inset = 2.5f
                    drawRoundRect(
                        brush = Brush.verticalGradient(
                            colors = listOf(
                                Color.White.copy(alpha = p.highlightAlpha * 0.35f),
                                Color.Transparent,
                            ),
                            startY = 0f, endY = size.height * 0.45f,
                        ),
                        topLeft = Offset(inset, inset),
                        size = Size(size.width - inset * 2, size.height - inset * 2),
                        cornerRadius = CornerRadius(
                            (rr.topLeftCornerRadius.x - inset).coerceAtLeast(0f),
                            (rr.topLeftCornerRadius.y - inset).coerceAtLeast(0f),
                        ),
                        style = Stroke(width = 1.2f),
                    )
                }
                is Outline.Rectangle -> drawRect(brush = rim, style = Stroke(1.5f))
                is Outline.Generic -> drawPath(outline.path, brush = rim, style = Stroke(1.5f))
            }
        }
}

/** Deep aurora backdrop with grain + vignette so glass has something to refract. */
@Composable
fun AuroraBackground(modifier: Modifier = Modifier) {
    val p = LocalPalette.current
    Box(modifier.fillMaxSize().background(p.background)) {
        Canvas(Modifier.fillMaxSize()) {
            val g = 0.30f + 0.70f * p.glass
            fun blob(x: Float, y: Float, r: Float, color: Color, alpha: Float) {
                val c = Offset(size.width * x, size.height * y)
                val rad = size.width * r
                drawCircle(
                    brush = Brush.radialGradient(
                        colors = listOf(
                            color.copy(alpha = alpha * g),
                            color.copy(alpha = alpha * g * 0.35f),
                            Color.Transparent,
                        ),
                        center = c, radius = rad,
                    ),
                    radius = rad, center = c,
                )
            }
            if (p.dark) {
                blob(-0.10f, -0.02f, 0.95f, p.accent, 0.30f)
                blob(1.05f, 0.18f, 0.85f, Color(0xFF1D4ED8), 0.26f)
                blob(0.85f, 0.88f, 1.00f, Color(0xFF6D28D9), 0.20f)
                blob(-0.05f, 0.98f, 0.80f, Color(0xFF0F766E), 0.18f)
                blob(0.45f, 0.42f, 0.65f, p.accent, 0.08f)
            } else {
                blob(-0.10f, -0.02f, 0.95f, p.accent, 0.34f)
                blob(1.05f, 0.18f, 0.85f, Color(0xFF60A5FA), 0.36f)
                blob(0.85f, 0.88f, 1.00f, Color(0xFFC4B5FD), 0.42f)
                blob(-0.05f, 0.98f, 0.80f, Color(0xFF5EEAD4), 0.34f)
                blob(0.45f, 0.42f, 0.65f, Color(0xFFFBCFE8), 0.30f)
            }
            // Fine grain — kills gradient banding, sells the frosted look.
            val rnd = Random(42)
            val grainAlpha = if (p.dark) 0.035f else 0.03f
            repeat(1400) {
                val x = rnd.nextFloat() * size.width
                val y = rnd.nextFloat() * size.height
                val a = grainAlpha * (0.4f + 0.6f * kotlin.math.abs(sin(x * 12.9898f + y * 78.233f)))
                drawCircle(Color.White.copy(alpha = a), radius = 0.8f, center = Offset(x, y))
            }
            // Vignette for depth.
            drawRect(
                brush = Brush.radialGradient(
                    colors = listOf(Color.Transparent, Color.Black.copy(alpha = if (p.dark) 0.38f else 0.10f)),
                    center = Offset(size.width / 2, size.height * 0.42f),
                    radius = size.height * 0.85f,
                )
            )
        }
    }
}

@Composable
fun KasraTheme(
    themeMode: ThemeMode,
    accentIndex: Int,
    glassIntensity: Int = 70,
    content: @Composable () -> Unit,
) {
    val dark = when (themeMode) {
        ThemeMode.DEFAULT -> isSystemInDarkTheme()
        ThemeMode.LIGHT -> false
        ThemeMode.DARK -> true
    }
    val accent = AccentColors.getOrElse(accentIndex) { AccentColors[0] }
    val glass = glassIntensity.coerceIn(0, 100) / 100f
    val palette = if (dark) Palette(
        accent = accent,
        background = Color(0xFF05070A),
        card = Color(0xFF12161C),
        cardBorder = Color.White.copy(alpha = 0.14f),
        text = Color(0xFFF7F9FA),
        muted = Color(0xFFA7B0BA),
        faint = Color(0xFF6B7683),
        dark = true,
        glass = glass,
    ) else Palette(
        accent = accent,
        background = Color(0xFFEDF0F5),
        card = Color(0xFFFFFFFF),
        cardBorder = Color.White.copy(alpha = 0.6f),
        text = Color(0xFF0C1116),
        muted = Color(0xFF5B6672),
        faint = Color(0xFF8A94A0),
        dark = false,
        glass = glass,
    )
    val scheme = if (dark) darkColorScheme(
        primary = accent, background = palette.background, surface = palette.card,
        onBackground = palette.text, onSurface = palette.text,
        onPrimary = palette.onAccent, outline = palette.hairline,
    ) else lightColorScheme(
        primary = accent, background = palette.background, surface = palette.card,
        onBackground = palette.text, onSurface = palette.text,
        onPrimary = palette.onAccent, outline = palette.hairline,
    )
    CompositionLocalProvider(LocalPalette provides palette) {
        MaterialTheme(colorScheme = scheme, typography = KasraTypography, content = content)
    }
}
