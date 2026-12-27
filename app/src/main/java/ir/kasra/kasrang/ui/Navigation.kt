package ir.kasra.kasrang.ui

import androidx.compose.animation.animateColorAsState
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.AccountTree
import androidx.compose.material.icons.outlined.Bolt
import androidx.compose.material.icons.outlined.Dns
import androidx.compose.material.icons.outlined.Home
import androidx.compose.material.icons.outlined.Language
import androidx.compose.material.icons.outlined.Shield
import androidx.compose.material.icons.outlined.Settings
import androidx.compose.material3.Icon
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

enum class Tab(val icon: ImageVector) {
    Home(Icons.Outlined.Home),
    Servers(Icons.Outlined.Dns),
    Free(Icons.Outlined.Bolt),
    Split(Icons.Outlined.AccountTree),
    DNS(Icons.Outlined.Language),
    Tests(Icons.Outlined.Shield),
    Settings(Icons.Outlined.Settings),
}

/** Material's own bar puts gaps between items, which leaves too little room for six labels. */
@Composable
fun BottomNav(selected: Tab, onSelect: (Tab) -> Unit) {
    val p = LocalPalette.current
    val tabs = if (LocalAppearance.current.simple) listOf(Tab.Home, Tab.Servers, Tab.Free, Tab.Settings) else Tab.entries
    Column(Modifier.fillMaxWidth().background(p.card)) {
        Hairline()
        Row(Modifier.fillMaxWidth().heightIn(min = 70.dp).padding(horizontal = 4.dp).selectableGroup(),
            verticalAlignment = Alignment.CenterVertically) {
            tabs.forEach { tab ->
                val active = tab == selected
                val ink by animateColorAsState(if (active) p.accent else p.muted, label = "Tab")
                val fill by animateColorAsState(if (active) p.tonal else p.tonal.copy(alpha = 0f), label = "Tab pill")
                Column(
                    Modifier.weight(1f).clip(Corners.control)
                        .selectable(active, role = Role.Tab) { onSelect(tab) }.padding(vertical = 8.dp),
                    horizontalAlignment = Alignment.CenterHorizontally,
                ) {
                    Box(Modifier.size(50.dp, 30.dp).background(fill, CircleShape), contentAlignment = Alignment.Center) {
                        Icon(tab.icon, null, tint = ink, modifier = Modifier.size(22.dp))
                    }
                    Spacer(Modifier.height(4.dp))
                    Text(tab.name, color = ink, style = KasraTypography.labelMedium, fontSize = 11.5.sp,
                        letterSpacing = 0.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
            }
        }
    }
}
