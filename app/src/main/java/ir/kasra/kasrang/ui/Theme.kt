package ir.kasra.kasrang.ui

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shape
import ir.kasra.kasrang.data.ThemeMode

val AccentColors = listOf(
    Color(0xFF2EE6A8), // mint (default)
    Color(0xFF3B9EFF), // blue
    Color(0xFF9B6DFF), // purple
    Color(0xFFFFB02E), // amber
    Color(0xFFFF5A4E), // red
    Color(0xFFFF4E9A), // pink
    Color(0xFF17C3B2), // teal
    Color(0xFF2DD4BF), // Kasra logo teal
)

/**
 * Liquid Glass palette (iOS 26 style). [glass] is 0..1 intensity from the
 * Settings slider: it drives surface translucency, specular highlight
 * strength, border brightness, shadow softness and aurora vibrancy.
 */
data class Palette(
    val accent: Color,
    val background: Color,
    val card: Color,
    val cardBorder: Color,
    val text: Color,
    val muted: Color,
    val dark: Boolean,
    val glass: Float = 0.7f,
) {
    /** Translucent glass fill alpha: more glass = more see-through. */
    val glassAlpha: Float get() = if (dark) 0.42f - 0.26f * glass else 0.72f - 0.34f * glass
    val highlightAlpha: Float get() = 0.08f + 0.42f * glass
    val borderAlpha: Float get() = 0.10f + 0.38f * glass
    val shadowElevation: Float get() = 2f + 14f * glass
}

val LocalPalette = staticCompositionLocalOf<Palette> { error("no palette") }

/**
 * Frosted Liquid Glass surface: translucent vertical gradient (brighter at
 * the top edge = specular highlight), accent-tinted sheen, bright rim
 * border that fades toward the bottom (refraction-ish edge), soft shadow.
 * Works on every API level; the aurora behind it is pre-blurred gradients,
 * so no RenderEffect/backdrop blur is required (graceful fallback by design,
 * visually equivalent for static backgrounds).
 */
fun Modifier.glass(p: Palette, shape: Shape, tint: Color? = null): Modifier {
    val base = if (p.dark) Color.White else Color.White
    val fill = Brush.verticalGradient(
        colors = listOf(
            base.copy(alpha = p.glassAlpha + p.highlightAlpha * 0.55f),
            (tint ?: p.accent).copy(alpha = p.glassAlpha * 0.35f),
            base.copy(alpha = p.glassAlpha * 0.55f),
        )
    )
    val rim = Brush.verticalGradient(
        colors = listOf(
            Color.White.copy(alpha = p.borderAlpha + 0.25f),
            (tint ?: p.accent).copy(alpha = p.borderAlpha * 0.8f),
            Color.White.copy(alpha = p.borderAlpha * 0.25f),
        )
    )
    return this
        .shadow(
            elevation = p.shadowElevation.dpCompat(),
            shape = shape,
            ambientColor = Color.Black.copy(alpha = 0.35f),
            spotColor = Color.Black.copy(alpha = 0.35f),
        )
        .clip(shape)
        .background(fill)
        .border(1.dpCompat(), rim, shape)
}

// small helpers to avoid importing dp in every call site of the modifier
private fun Float.dpCompat() = androidx.compose.ui.unit.Dp(this)
private fun Int.dpCompat() = androidx.compose.ui.unit.Dp(this.toFloat())

/** Vibrant aurora gradient backdrop so the glass translucency is visible. */
@Composable
fun AuroraBackground(modifier: Modifier = Modifier) {
    val p = LocalPalette.current
    Box(modifier.fillMaxSize().background(p.background)) {
        Canvas(Modifier.fillMaxSize()) {
            val g = 0.35f + 0.65f * p.glass
            fun blob(x: Float, y: Float, r: Float, color: Color, alpha: Float) {
                drawCircle(
                    brush = Brush.radialGradient(
                        colors = listOf(color.copy(alpha = alpha * g), Color.Transparent),
                        center = Offset(size.width * x, size.height * y),
                        radius = size.width * r,
                    ),
                    radius = size.width * r,
                    center = Offset(size.width * x, size.height * y),
                )
            }
            blob(0.12f, 0.06f, 0.85f, p.accent, if (p.dark) 0.50f else 0.38f)
            blob(0.95f, 0.22f, 0.75f, Color(0xFF3B9EFF), if (p.dark) 0.42f else 0.30f)
            blob(0.75f, 0.78f, 0.90f, Color(0xFF9B6DFF), if (p.dark) 0.40f else 0.28f)
            blob(0.05f, 0.92f, 0.70f, Color(0xFFFF4E9A), if (p.dark) 0.30f else 0.22f)
            blob(0.50f, 0.45f, 0.60f, p.accent, if (p.dark) 0.20f else 0.14f)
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
        background = Color(0xFF07070B),
        card = Color(0xFF17171C),
        cardBorder = Color.White.copy(alpha = 0.14f),
        text = Color(0xFFF4F4F6),
        muted = Color(0xFFB9B9C6),
        dark = true,
        glass = glass,
    ) else Palette(
        accent = accent,
        background = Color(0xFFEDEDF2),
        card = Color(0xFFFFFFFF),
        cardBorder = Color.White.copy(alpha = 0.55f),
        text = Color(0xFF141419),
        muted = Color(0xFF55555F),
        dark = false,
        glass = glass,
    )
    val scheme = if (dark) darkColorScheme(
        primary = accent, background = palette.background, surface = palette.card,
        onBackground = palette.text, onSurface = palette.text,
    ) else lightColorScheme(
        primary = accent, background = palette.background, surface = palette.card,
        onBackground = palette.text, onSurface = palette.text,
    )
    CompositionLocalProvider(LocalPalette provides palette) {
        MaterialTheme(colorScheme = scheme, content = content)
    }
}
