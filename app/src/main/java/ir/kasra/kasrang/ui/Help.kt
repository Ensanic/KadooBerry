package ir.kasra.kasrang.ui

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.Info
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.unit.dp
import ir.kasra.kasrang.core.Language

/**
 * The name of a setting. When windows/web/i18n/help.json explains [title], an (i) button follows
 * it and opens that text from the bottom of the screen.
 */
@Composable
internal fun SettingTitle(
    title: String,
    modifier: Modifier = Modifier,
    style: TextStyle = KasraTypography.titleMedium,
) {
    Row(modifier, verticalAlignment = Alignment.CenterVertically) {
        Text(title, Modifier.weight(1f, fill = false), color = LocalPalette.current.text, style = style)
        HelpButton(title)
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun HelpButton(title: String) {
    val help = Language.help(title) ?: return
    val p = LocalPalette.current
    var open by rememberSaveable { mutableStateOf(false) }
    Box(
        Modifier.padding(start = 2.dp).size(28.dp).clip(CircleShape)
            .clickable(role = Role.Button) { open = true },
        contentAlignment = Alignment.Center,
    ) {
        Icon(Icons.Outlined.Info, Language.tr("Help: $title"), Modifier.size(17.dp), tint = p.faint)
    }
    if (open) ModalBottomSheet(
        onDismissRequest = { open = false },
        sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true),
        containerColor = p.card, contentColor = p.text,
    ) {
        Column(Modifier.fillMaxWidth().padding(start = 24.dp, end = 24.dp, bottom = 32.dp)) {
            Text(title, color = p.text, style = KasraTypography.titleLarge)
            Spacer(Modifier.height(10.dp))
            Text(help, color = p.muted, style = KasraTypography.bodyLarge, translate = false)
        }
    }
}
