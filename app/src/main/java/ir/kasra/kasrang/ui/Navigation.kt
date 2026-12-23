package ir.kasra.kasrang.ui

import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.height
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.AccountTree
import androidx.compose.material.icons.outlined.Dns
import androidx.compose.material.icons.outlined.Home
import androidx.compose.material.icons.outlined.Language
import androidx.compose.material.icons.outlined.Shield
import androidx.compose.material.icons.outlined.Settings
import androidx.compose.material3.Icon
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp

enum class Tab(val icon: ImageVector) {
    Home(Icons.Outlined.Home),
    Servers(Icons.Outlined.Dns),
    Split(Icons.Outlined.AccountTree),
    DNS(Icons.Outlined.Language),
    Tests(Icons.Outlined.Shield),
    Settings(Icons.Outlined.Settings),
}

@Composable
fun BottomNav(selected: Tab, onSelect: (Tab) -> Unit) {
    NavigationBar(
        modifier = Modifier.height(76.dp), containerColor = LocalPalette.current.card,
        windowInsets = WindowInsets(0, 0, 0, 0),
    ) {
        val tabs = if (LocalAppearance.current.simple) listOf(Tab.Home,Tab.Servers,Tab.Tests,Tab.Settings) else Tab.entries
        tabs.forEach { tab ->
            NavigationBarItem(
                selected = tab == selected, onClick = { onSelect(tab) },
                alwaysShowLabel = true,
                icon = { Icon(tab.icon, ir.kasra.kasrang.core.Language.tr(tab.name)) },
                label = { Text(tab.name, style = KasraTypography.labelMedium, maxLines = 1, overflow = TextOverflow.Ellipsis) },
            )
        }
    }
}
