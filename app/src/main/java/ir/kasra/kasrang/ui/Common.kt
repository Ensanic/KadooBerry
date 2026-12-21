package ir.kasra.kasrang.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

@Composable
fun ScreenTitle(title: String, subtitle: String? = null) {
    val p = LocalPalette.current
    Column(Modifier.padding(horizontal = 20.dp)) {
        Text(title, color = p.text, fontSize = 34.sp, fontWeight = FontWeight.Bold)
        if (subtitle != null) {
            Spacer(Modifier.height(4.dp))
            Text(subtitle, color = p.muted, fontSize = 15.sp)
        }
    }
}

@Composable
fun SectionLabel(text: String) {
    val p = LocalPalette.current
    Text(
        text, color = p.muted, fontSize = 15.sp, fontWeight = FontWeight.SemiBold,
        modifier = Modifier.padding(start = 20.dp, top = 22.dp, bottom = 10.dp)
    )
}

@Composable
fun Card(modifier: Modifier = Modifier, content: @Composable () -> Unit) {
    val p = LocalPalette.current
    Box(
        modifier
            .padding(horizontal = 16.dp)
            .fillMaxWidth()
            .glass(p, RoundedCornerShape(26.dp))
            .padding(18.dp)
    ) { Column { content() } }
}

@Composable
fun Chip(label: String, selected: Boolean, onClick: () -> Unit) {
    val p = LocalPalette.current
    Box(
        Modifier
            .glass(p, RoundedCornerShape(50), tint = if (selected) p.accent else null)
            .then(if (selected) Modifier.border(1.2.dp, p.accent.copy(alpha = 0.75f), RoundedCornerShape(50)) else Modifier)
            .clickable { onClick() }
            .padding(horizontal = 20.dp, vertical = 12.dp)
    ) {
        Text(label, color = if (selected) p.accent else p.muted, fontSize = 16.sp)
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
        Modifier.fillMaxWidth().padding(vertical = 14.dp),
        verticalAlignment = Alignment.CenterVertically
    ) {
        Column(Modifier.weight(1f).padding(end = 12.dp)) {
            Text(title, color = p.text, fontSize = 18.sp)
            Spacer(Modifier.height(4.dp))
            Text(desc, color = p.muted, fontSize = 14.sp, lineHeight = 20.sp)
        }
        Switch(
            checked = checked, onCheckedChange = onChange,
            colors = SwitchDefaults.colors(
                checkedTrackColor = p.accent.copy(alpha = 0.75f),
                checkedThumbColor = Color(0xFF0B0B0E),
                uncheckedTrackColor = Color.White.copy(alpha = p.glassAlpha),
                uncheckedThumbColor = p.muted,
                uncheckedBorderColor = Color.White.copy(alpha = p.borderAlpha),
                checkedBorderColor = Color.Transparent,
            )
        )
    }
    if (showDivider) Box(Modifier.fillMaxWidth().height(1.dp).background(p.cardBorder))
}
