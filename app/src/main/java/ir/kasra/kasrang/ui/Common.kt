package ir.kasra.kasrang.ui

import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Search
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

/** iOS-style press physics: gentle scale-down, spring back. */
@Composable
fun Modifier.pressScale(interaction: MutableInteractionSource): Modifier {
    val pressed by interaction.collectIsPressedAsState()
    val scale by animateFloatAsState(
        if (pressed) 0.965f else 1f,
        spring(dampingRatio = 0.55f, stiffness = 500f), label = "press",
    )
    return this.graphicsLayer { scaleX = scale; scaleY = scale }
}

@Composable
fun ScreenTitle(title: String, subtitle: String? = null, eyebrow: String? = null) {
    val p = LocalPalette.current
    Column(Modifier.padding(horizontal = 22.dp)) {
        if (eyebrow != null) {
            Text(
                eyebrow.uppercase(), color = p.accent, fontSize = 11.sp,
                fontWeight = FontWeight.Bold, letterSpacing = 2.2.sp,
            )
            Spacer(Modifier.height(6.dp))
        }
        Text(
            title, color = p.text, fontSize = 33.sp, fontWeight = FontWeight.Bold,
            letterSpacing = (-0.8).sp, lineHeight = 37.sp,
        )
        if (subtitle != null) {
            Spacer(Modifier.height(5.dp))
            Text(subtitle, color = p.muted, fontSize = 14.5.sp, lineHeight = 20.sp)
        }
    }
}

@Composable
fun SectionLabel(text: String) {
    val p = LocalPalette.current
    Text(
        text.uppercase(), color = p.faint, fontSize = 11.5.sp,
        fontWeight = FontWeight.Bold, letterSpacing = 1.6.sp,
        modifier = Modifier.padding(start = 24.dp, top = 26.dp, bottom = 10.dp),
    )
}

@Composable
fun Card(
    modifier: Modifier = Modifier,
    contentPadding: Dp = 20.dp,
    content: @Composable () -> Unit,
) {
    val p = LocalPalette.current
    Box(
        modifier
            .padding(horizontal = 16.dp)
            .fillMaxWidth()
            .glass(p, RoundedCornerShape(28.dp))
            .padding(contentPadding)
    ) { Column { content() } }
}

@Composable
fun Hairline(modifier: Modifier = Modifier) {
    val p = LocalPalette.current
    Box(modifier.fillMaxWidth().height(0.8.dp).background(p.hairline))
}

@Composable
fun Chip(label: String, selected: Boolean, onClick: () -> Unit) {
    val p = LocalPalette.current
    val interaction = remember { MutableInteractionSource() }
    val bg by animateColorAsState(
        if (selected) p.accent.copy(alpha = if (p.dark) 0.24f else 0.30f) else Color.Transparent,
        label = "chipBg",
    )
    Box(
        Modifier
            .pressScale(interaction)
            .glass(p, RoundedCornerShape(50), tint = if (selected) p.accent else null)
            .background(bg, RoundedCornerShape(50))
            .then(
                if (selected) Modifier.border(1.dp, p.accent.copy(alpha = 0.65f), RoundedCornerShape(50))
                else Modifier
            )
            .clickable(interaction, indication = null) { onClick() }
            .padding(horizontal = 16.dp, vertical = 9.dp)
    ) {
        Text(
            label,
            color = if (selected) p.text else p.muted,
            fontSize = 13.5.sp,
            fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Medium,
            maxLines = 1,
        )
    }
}

/** iOS segmented control with a sliding glass thumb. */
@Composable
fun SegmentedControl(
    options: List<String>,
    selectedIndex: Int,
    modifier: Modifier = Modifier,
    onSelect: (Int) -> Unit,
) {
    val p = LocalPalette.current
    BoxWithConstraints(
        modifier.fillMaxWidth()
            .glass(p, RoundedCornerShape(50))
            .padding(4.dp)
    ) {
        val segW = maxWidth / options.size
        val thumbX by animateDpAsState(
            segW * selectedIndex,
            spring(dampingRatio = 0.8f, stiffness = 420f), label = "segThumb",
        )
        Box(
            Modifier.offset(x = thumbX).width(segW).height(38.dp)
                .shadow(6.dp, RoundedCornerShape(50), spotColor = p.accent.copy(alpha = 0.4f))
                .clip(RoundedCornerShape(50))
                .background(
                    Brush.verticalGradient(
                        listOf(
                            p.accent.copy(alpha = 0.95f),
                            p.accent.copy(alpha = 0.78f),
                        )
                    )
                )
                .border(1.dp, Color.White.copy(alpha = 0.45f), RoundedCornerShape(50))
        )
        Row(Modifier.fillMaxWidth()) {
            options.forEachIndexed { i, label ->
                Box(
                    Modifier.weight(1f).height(38.dp)
                        .clip(RoundedCornerShape(50))
                        .clickable(
                            remember { MutableInteractionSource() }, indication = null,
                        ) { onSelect(i) },
                    contentAlignment = Alignment.Center,
                ) {
                    Text(
                        label,
                        color = if (i == selectedIndex) p.onAccent else p.muted,
                        fontSize = 13.5.sp,
                        fontWeight = FontWeight.SemiBold,
                        maxLines = 1,
                    )
                }
            }
        }
    }
}

/** Custom iOS switch: glass track, glossy thumb, spring travel. */
@Composable
fun GlassSwitch(checked: Boolean, onChange: (Boolean) -> Unit) {
    val p = LocalPalette.current
    val interaction = remember { MutableInteractionSource() }
    val track by animateColorAsState(
        if (checked) p.accent else if (p.dark) Color.White.copy(alpha = 0.14f)
        else Color.Black.copy(alpha = 0.12f),
        label = "switchTrack",
    )
    val thumbX by animateDpAsState(
        if (checked) 22.dp else 2.dp,
        spring(dampingRatio = 0.72f, stiffness = 520f), label = "switchThumb",
    )
    Box(
        Modifier.size(width = 52.dp, height = 32.dp)
            .pressScale(interaction)
            .shadow(4.dp, RoundedCornerShape(50), spotColor = Color.Black.copy(alpha = 0.3f))
            .clip(RoundedCornerShape(50))
            .background(
                Brush.verticalGradient(
                    listOf(track.copy(alpha = 0.92f), track)
                )
            )
            .border(1.dp, Color.White.copy(alpha = p.borderAlpha * 0.7f), RoundedCornerShape(50))
            .clickable(interaction, indication = null) { onChange(!checked) }
    ) {
        Box(
            Modifier.offset(x = thumbX, y = 2.dp).size(28.dp)
                .shadow(5.dp, CircleShape, spotColor = Color.Black.copy(alpha = 0.35f))
                .clip(CircleShape)
                .background(
                    Brush.verticalGradient(listOf(Color.White, Color(0xFFE8ECEF)))
                )
                .border(0.8.dp, Color.White.copy(alpha = 0.9f), CircleShape)
        )
    }
}

@Composable
fun ToggleRow(
    title: String,
    desc: String,
    checked: Boolean,
    showDivider: Boolean = true,
    onChange: (Boolean) -> Unit,
) {
    val p = LocalPalette.current
    Row(
        Modifier.fillMaxWidth().padding(vertical = 13.dp),
        verticalAlignment = Alignment.CenterVertically
    ) {
        Column(Modifier.weight(1f).padding(end = 16.dp)) {
            Text(title, color = p.text, fontSize = 15.5.sp, fontWeight = FontWeight.Medium)
            Spacer(Modifier.height(3.dp))
            Text(desc, color = p.muted, fontSize = 13.sp, lineHeight = 18.sp)
        }
        GlassSwitch(checked, onChange)
    }
    if (showDivider) Hairline()
}

/** Pill glass search / text field with inset shadow feel. */
@Composable
fun GlassField(
    value: String,
    onValueChange: (String) -> Unit,
    placeholder: String,
    modifier: Modifier = Modifier,
    leadingIcon: ImageVector? = null,
    mono: Boolean = false,
    singleLine: Boolean = true,
    minHeight: Dp = 50.dp,
) {
    val p = LocalPalette.current
    val shape = if (singleLine) RoundedCornerShape(50) else RoundedCornerShape(22.dp)
    Row(
        modifier.fillMaxWidth()
            .glass(p, shape)
            .background(p.fieldFill, shape)
            .padding(horizontal = 18.dp, vertical = if (singleLine) 0.dp else 14.dp)
            .height(if (singleLine) minHeight else Dp.Unspecified),
        verticalAlignment = if (singleLine) Alignment.CenterVertically else Alignment.Top,
    ) {
        if (leadingIcon != null) {
            Icon(leadingIcon, null, tint = p.faint, modifier = Modifier.size(19.dp))
            Spacer(Modifier.width(10.dp))
        }
        Box(Modifier.weight(1f)) {
            if (value.isEmpty()) {
                Text(placeholder, color = p.faint, fontSize = 14.5.sp, maxLines = 1)
            }
            BasicTextField(
                value = value,
                onValueChange = onValueChange,
                singleLine = singleLine,
                textStyle = TextStyle(
                    color = p.text,
                    fontSize = if (mono) 13.5.sp else 15.sp,
                    fontFamily = if (mono) JetBrainsMono else Inter,
                    fontWeight = FontWeight.Medium,
                ),
                cursorBrush = SolidColor(p.accent),
                modifier = Modifier.fillMaxWidth(),
            )
        }
    }
}

@Composable
fun SearchField(value: String, onValueChange: (String) -> Unit, placeholder: String) {
    GlassField(
        value, onValueChange, placeholder,
        modifier = Modifier.padding(horizontal = 16.dp),
        leadingIcon = Icons.Filled.Search,
    )
}

/** Round glass icon button. */
@Composable
fun GlassIconButton(
    icon: ImageVector,
    tint: Color? = null,
    size: Dp = 42.dp,
    onClick: () -> Unit,
) {
    val p = LocalPalette.current
    val interaction = remember { MutableInteractionSource() }
    Box(
        Modifier.size(size)
            .pressScale(interaction)
            .glass(p, CircleShape)
            .clickable(interaction, indication = null) { onClick() },
        contentAlignment = Alignment.Center,
    ) {
        Icon(icon, null, tint = tint ?: p.text, modifier = Modifier.size(size * 0.48f))
    }
}

/** Primary accent glass button with specular top edge. */
@Composable
fun AccentButton(
    label: String,
    modifier: Modifier = Modifier,
    icon: ImageVector? = null,
    enabled: Boolean = true,
    onClick: () -> Unit,
) {
    val p = LocalPalette.current
    val interaction = remember { MutableInteractionSource() }
    Box(
        modifier
            .pressScale(interaction)
            .shadow(14.dp, RoundedCornerShape(50), spotColor = p.accent.copy(alpha = 0.55f))
            .clip(RoundedCornerShape(50))
            .background(
                Brush.verticalGradient(
                    listOf(
                        p.accent.copy(alpha = if (enabled) 1f else 0.5f),
                        p.accent.copy(alpha = if (enabled) 0.80f else 0.4f),
                    )
                )
            )
            .border(1.dp, Color.White.copy(alpha = 0.55f), RoundedCornerShape(50))
            .clickable(interaction, indication = null, enabled = enabled) { onClick() }
            .padding(vertical = 16.dp),
        contentAlignment = Alignment.Center,
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            if (icon != null) {
                Icon(icon, null, tint = p.onAccent, modifier = Modifier.size(20.dp))
                Spacer(Modifier.width(8.dp))
            }
            Text(label, color = p.onAccent, fontSize = 16.sp, fontWeight = FontWeight.Bold)
        }
    }
}

/** Secondary glass pill button. */
@Composable
fun GlassButton(
    label: String,
    modifier: Modifier = Modifier,
    icon: ImageVector? = null,
    onClick: () -> Unit,
) {
    val p = LocalPalette.current
    val interaction = remember { MutableInteractionSource() }
    Box(
        modifier
            .pressScale(interaction)
            .glass(p, RoundedCornerShape(50))
            .clickable(interaction, indication = null) { onClick() }
            .padding(horizontal = 18.dp, vertical = 12.dp),
        contentAlignment = Alignment.Center,
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            if (icon != null) {
                Icon(icon, null, tint = p.text, modifier = Modifier.size(18.dp))
                Spacer(Modifier.width(8.dp))
            }
            Text(label, color = p.text, fontSize = 14.5.sp, fontWeight = FontWeight.SemiBold)
        }
    }
}
