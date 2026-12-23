package ir.kasra.kasrang.ui

import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.ArrowBack
import androidx.compose.material.icons.automirrored.rounded.KeyboardArrowRight
import androidx.compose.material.icons.rounded.Search
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextDirection
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import androidx.lifecycle.compose.LocalLifecycleOwner
import ir.kasra.kasrang.core.Language
import ir.kasra.kasrang.service.Notifications

@Composable
fun notificationsEnabled(): Boolean {
    val context = LocalContext.current
    val owner = LocalLifecycleOwner.current
    var enabled by remember(context) { mutableStateOf(Notifications.enabled(context)) }
    DisposableEffect(owner, context) {
        val observer = LifecycleEventObserver { _, event ->
            if (event == Lifecycle.Event.ON_RESUME) enabled = Notifications.enabled(context)
        }
        owner.lifecycle.addObserver(observer)
        onDispose { owner.lifecycle.removeObserver(observer) }
    }
    return enabled
}

@Composable
fun ScreenTitle(
    title: String,
    subtitle: String? = null,
    onBack: (() -> Unit)? = null,
    actions: @Composable RowScope.() -> Unit = {},
) {
    val p = LocalPalette.current
    Row(Modifier.fillMaxWidth().padding(horizontal = 20.dp), verticalAlignment = Alignment.CenterVertically) {
        if (onBack != null) {
            ToolbarButton(Icons.AutoMirrored.Rounded.ArrowBack, "Back", onClick = onBack)
            Spacer(Modifier.width(12.dp))
        }
        Column(Modifier.weight(1f)) {
            Text(title, color = p.text, style = KasraTypography.displayMedium)
            if (subtitle != null) {
                Spacer(Modifier.height(4.dp))
                Text(subtitle, color = p.muted, style = KasraTypography.bodyMedium)
            }
        }
        actions()
    }
}

@Composable
fun SectionLabel(text: String) {
    Text(
        text, color = LocalPalette.current.muted, style = KasraTypography.titleSmall,
        modifier = Modifier.padding(start = 24.dp, top = 22.dp, bottom = 9.dp),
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
            .panel(p, Corners.card)
            .padding(contentPadding)
    ) { Column { content() } }
}

@Composable
fun Hairline(modifier: Modifier = Modifier) {
    val p = LocalPalette.current
    Box(modifier.fillMaxWidth().height(1.dp).background(p.hairline))
}

@Composable
fun Chip(label: String, selected: Boolean, translate: Boolean = true, onClick: () -> Unit) {
    FilterChip(
        selected, onClick,
        label = { Text(label, style = KasraTypography.labelLarge, fontSize = 13.sp, translate = translate) },
        shape = Corners.control,
    )
}

@Composable
fun SegmentedControl(
    options: List<String>,
    selectedIndex: Int,
    modifier: Modifier = Modifier,
    icons: List<ImageVector> = emptyList(),
    enabled: Boolean = true,
    columns: Int = options.size,
    onSelect: (Int) -> Unit,
) {
    val p = LocalPalette.current
    Column(
        modifier.fillMaxWidth().clip(Corners.control).background(p.fieldFill)
            .padding(4.dp).selectableGroup(),
    ) {
        options.withIndex().chunked(columns).forEach { line -> Row(verticalAlignment = Alignment.CenterVertically) {
        line.forEach { (index, label) ->
            val selected = index == selectedIndex
            val color by animateColorAsState(if (selected) p.accent else p.muted, label = "Segment text")
            val fill by animateColorAsState(if (selected) p.raised else p.raised.copy(alpha = 0f), label = "Segment")
            Row(
                Modifier.weight(1f).clip(RoundedCornerShape(9.dp))
                    .background(fill)
                    .selectable(selected, enabled = enabled, role = Role.RadioButton) { onSelect(index) }
                    .heightIn(min = 40.dp).padding(horizontal = 4.dp, vertical = 6.dp),
                horizontalArrangement = Arrangement.Center,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                icons.getOrNull(index)?.let {
                    Icon(it, null, tint = color, modifier = Modifier.size(17.dp))
                    Spacer(Modifier.width(7.dp))
                }
                Text(label, color = color, style = KasraTypography.labelLarge, fontSize = 13.sp,
                    textAlign = TextAlign.Center)
            }
        }
        } }
    }
}

/** One line of a list that opens a dialog or a page. */
@Composable
fun LinkRow(
    title: String,
    desc: String? = null,
    icon: ImageVector? = null,
    enabled: Boolean = true,
    showDivider: Boolean = true,
    onClick: () -> Unit,
) {
    val p = LocalPalette.current
    Row(
        Modifier.fillMaxWidth().clickable(enabled = enabled, role = Role.Button, onClick = onClick)
            .graphicsLayer { alpha = if (enabled) 1f else .5f }
            .heightIn(min = 52.dp).padding(vertical = 11.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (icon != null) {
            Box(Modifier.size(38.dp).background(p.tonal, Corners.control), contentAlignment = Alignment.Center) {
                Icon(icon, null, tint = p.accent, modifier = Modifier.size(20.dp))
            }
            Spacer(Modifier.width(12.dp))
        }
        Column(Modifier.weight(1f).padding(end = 12.dp)) {
            Text(title, color = p.text, style = KasraTypography.titleSmall.copy(fontSize = 15.sp))
            if (desc != null) {
                Spacer(Modifier.height(2.dp))
                Text(desc, color = p.muted, fontSize = 13.sp, lineHeight = 18.sp)
            }
        }
        Icon(Icons.AutoMirrored.Rounded.KeyboardArrowRight, null, tint = p.muted, modifier = Modifier.size(20.dp))
    }
    if (showDivider) Hairline()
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
        Modifier.fillMaxWidth().toggleable(checked, role = Role.Switch, onValueChange = onChange)
            .padding(vertical = 13.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f).padding(end = 16.dp)) {
            SettingTitle(title, style = KasraTypography.titleSmall.copy(fontSize = 15.sp))
            Spacer(Modifier.height(2.dp))
            Text(desc, color = p.muted, fontSize = 13.sp, lineHeight = 18.sp)
        }
        KasraSwitch(checked, null)
    }
    if (showDivider) Hairline()
}

@Composable
fun KasraSwitch(checked: Boolean, onChange: ((Boolean) -> Unit)?) {
    val p = LocalPalette.current
    Switch(
        checked = checked, onCheckedChange = onChange,
        colors = SwitchDefaults.colors(
            checkedTrackColor = p.accent, checkedThumbColor = p.onAccent,
            uncheckedTrackColor = p.hairline, uncheckedBorderColor = p.hairline,
            uncheckedThumbColor = if (p.dark) p.text else p.faint,
        ),
    )
}

@Composable
fun InputField(
    value: String,
    onValueChange: (String) -> Unit,
    placeholder: String,
    modifier: Modifier = Modifier,
    leadingIcon: ImageVector? = null,
    mono: Boolean = false,
    singleLine: Boolean = true,
    minHeight: Dp = 50.dp,
    secret: Boolean = false,
    numeric: Boolean = false,
) {
    val p = LocalPalette.current
    val shape = Corners.control
    BasicTextField(
        value = value, onValueChange = onValueChange, singleLine = singleLine,
        textStyle = TextStyle(
            color = p.text,
            fontSize = if (mono) 13.5.sp else 15.sp,
            fontFamily = if (mono) JetBrainsMono else if (Language.persian) Dastkhat else Inter,
            fontWeight = FontWeight.Medium,
            // Addresses and links stay left to right, and line up with the Persian page.
            textDirection = if (mono) TextDirection.Ltr else TextDirection.Content,
            textAlign = if (Language.persian && singleLine) TextAlign.Right else TextAlign.Start,
        ),
        cursorBrush = SolidColor(p.accent),
        visualTransformation = if (secret) PasswordVisualTransformation() else VisualTransformation.None,
        keyboardOptions = when {
            secret -> KeyboardOptions(keyboardType = KeyboardType.Password)
            numeric -> KeyboardOptions(keyboardType = KeyboardType.Number)
            else -> KeyboardOptions.Default
        },
        modifier = modifier.fillMaxWidth().clip(shape).background(p.fieldFill).border(1.dp, p.hairline, shape)
            .heightIn(min = minHeight),
        decorationBox = { input ->
            Row(
                Modifier.padding(horizontal = 16.dp, vertical = 13.dp),
                verticalAlignment = if (singleLine) Alignment.CenterVertically else Alignment.Top,
            ) {
                if (leadingIcon != null) {
                    Icon(leadingIcon, null, tint = p.faint, modifier = Modifier.size(19.dp))
                    Spacer(Modifier.width(10.dp))
                }
                Box(Modifier.weight(1f)) {
                    if (value.isEmpty()) {
                        Text(placeholder, color = p.faint, fontSize = 14.sp,
                            maxLines = if (singleLine) 1 else 3, overflow = TextOverflow.Ellipsis)
                    }
                    input()
                }
            }
        },
    )
}

@Composable
fun SearchField(value: String, onValueChange: (String) -> Unit, placeholder: String) {
    InputField(
        value, onValueChange, placeholder,
        modifier = Modifier.padding(horizontal = 16.dp),
        leadingIcon = Icons.Rounded.Search,
    )
}

@Composable
fun ToolbarButton(
    icon: ImageVector,
    label: String,
    tint: androidx.compose.ui.graphics.Color = LocalPalette.current.text,
    onClick: () -> Unit,
) {
    IconButton(onClick) { Icon(icon, Language.tr(label), tint = tint, modifier = Modifier.size(21.dp)) }
}

@Composable
fun ActionButton(
    label: String,
    modifier: Modifier = Modifier,
    icon: ImageVector? = null,
    primary: Boolean = false,
    enabled: Boolean = true,
    onClick: () -> Unit,
) {
    val p = LocalPalette.current
    val touch = remember { MutableInteractionSource() }
    val pressed by touch.collectIsPressedAsState()
    val scale by animateFloatAsState(if (pressed) .97f else 1f, label = "Press")
    Button(
        onClick = onClick, enabled = enabled, interactionSource = touch,
        modifier = modifier.graphicsLayer { scaleX = scale; scaleY = scale },
        shape = Corners.control,
        border = if (primary) null else androidx.compose.foundation.BorderStroke(1.dp, p.hairline),
        colors = ButtonDefaults.buttonColors(
            containerColor = if (primary) p.accent else p.card,
            contentColor = if (primary) p.onAccent else p.accent,
            disabledContainerColor = if (primary) p.accent.copy(alpha = .35f) else p.card,
            disabledContentColor = if (primary) p.onAccent.copy(alpha = .7f) else p.faint,
        ),
        contentPadding = PaddingValues(horizontal = 16.dp, vertical = 11.dp),
    ) {
        if (icon != null) {
            Icon(icon, null, modifier = Modifier.size(17.dp))
            Spacer(Modifier.width(7.dp))
        }
        Text(label, style = KasraTypography.labelLarge, fontSize = 14.sp)
    }
}
