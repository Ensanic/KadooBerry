package ir.kasra.kasrang.ui

import android.content.Intent
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.selection.toggleable
import androidx.compose.ui.semantics.Role
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Route
import androidx.compose.material.icons.filled.Apps
import androidx.compose.material.icons.filled.Check
import androidx.compose.material3.Icon
import androidx.compose.material3.PrimaryTabRow
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Switch
import androidx.compose.material3.Tab as MaterialTab
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import ir.kasra.kasrang.core.AppState
import ir.kasra.kasrang.data.SplitMode
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

private data class AppEntry(val label: String, val pkg: String)

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun SplitScreen(state: AppState) {
    val p = LocalPalette.current
    var tab by rememberSaveable { mutableStateOf(0) }
    Column(Modifier.fillMaxSize().padding(top = 18.dp)) {
        val s = state.settings
        val apps = if (s.mode != ir.kasra.kasrang.data.ConnMode.TUN) 0 else when (s.splitMode) {
            SplitMode.OFF -> 0
            SplitMode.ONLY_LISTED -> s.onlyApps.size
            SplitMode.SKIP_LISTED -> s.bypassApps.size
        }
        val ips = if (s.ipRulesEnabled) s.directCountries.size + s.directNetworks.size else 0
        val direct = if (s.domainRulesEnabled) s.directDomains.size else 0
        val blocked = if (s.domainRulesEnabled) s.blockedDomains.size + (if (s.blockAds) 1 else 0) else 0
        val vpn = if (s.splitMode == SplitMode.ONLY_LISTED) apps else 0
        val counts = listOf(apps, ips, direct + blocked)
        var simulate by remember { mutableStateOf(false) }
        if (simulate) RouteDialog(s) { simulate = false }
        ScreenTitle(t("split_title")) {
            ToolbarButton(Icons.Filled.Route, "Test route") { simulate = true }
        }
        Row(Modifier.fillMaxWidth().padding(horizontal = 20.dp, vertical = 6.dp),
            horizontalArrangement = androidx.compose.foundation.layout.Arrangement.spacedBy(14.dp)) {
            RuleLabel("Direct ${direct + ips + apps - vpn}", p.success)
            RuleLabel("VPN $vpn", p.accent)
            RuleLabel("Blocked $blocked", p.danger)
        }
        Spacer(Modifier.height(12.dp))
        PrimaryTabRow(
            selectedTabIndex = tab,
            containerColor = p.background, contentColor = p.accent,
        ) {
            listOf("Apps", "IP ranges", "Domains").forEachIndexed { index, title ->
                MaterialTab(tab == index, { tab = index }, text = {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Text(title, fontSize = 13.sp)
                        Spacer(Modifier.width(5.dp))
                        Text(counts[index].toString(), color = p.muted, fontSize = 12.sp)
                    }
                })
            }
        }
        when (tab) {
            1 -> DestinationRules(state.settings)
            2 -> DomainRules(state.settings)
            else -> AppRules(state)
        }
    }
}

@Composable
private fun AppRules(state: AppState) {
    val p = LocalPalette.current
    val context = LocalContext.current
    var query by rememberSaveable { mutableStateOf("") }
    val settings = state.settings
    var activeMode by rememberSaveable {
        mutableStateOf(if (settings.splitMode == SplitMode.ONLY_LISTED) SplitMode.ONLY_LISTED else SplitMode.SKIP_LISTED)
    }
    if (settings.splitMode != SplitMode.OFF && settings.splitMode != activeMode) {
        activeMode = settings.splitMode
    }
    val enabled = settings.splitMode != SplitMode.OFF
    val activeList = if (activeMode == SplitMode.ONLY_LISTED) settings.onlyApps else settings.bypassApps

    val apps by produceState<List<AppEntry>?>(initialValue = null) {
        value = withContext(Dispatchers.IO) {
            val pm = context.packageManager
            val intent = Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_LAUNCHER)
            pm.queryIntentActivities(intent, 0)
                .map { it.activityInfo.applicationInfo }
                .filter { it.packageName != context.packageName }
                .distinctBy { it.packageName }
                .map { AppEntry(pm.getApplicationLabel(it).toString(), it.packageName) }
                .sortedBy { it.label.lowercase() }
        }
    }
    val visible = remember(apps, query) {
        val all = apps.orEmpty()
        if (query.isBlank()) all else all.filter {
            it.label.contains(query, true) || it.pkg.contains(query, true)
        }
    }

    LazyColumn(
        Modifier.fillMaxSize(),
        contentPadding = androidx.compose.foundation.layout.PaddingValues(top = 18.dp, bottom = 16.dp),
    ) {
        item {
            Row(
                Modifier.fillMaxWidth().padding(horizontal = 20.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Column(Modifier.weight(1f)) {
                    Text("App routing", style = KasraTypography.titleLarge, color = p.text)
                    Spacer(Modifier.height(3.dp))
                    Text(
                        if (enabled) "Applies in TUN mode after reconnecting." else "Disabled. All apps use the VPN.",
                        color = p.muted, style = KasraTypography.bodyMedium,
                    )
                }
                Spacer(Modifier.width(12.dp))
                Switch(
                    checked = enabled,
                    onCheckedChange = { on ->
                        settings.updateSplitMode(if (on) activeMode else SplitMode.OFF)
                    },
                )
            }
            Spacer(Modifier.height(14.dp))
            SegmentedControl(
                options = listOf(t("skip_listed"), t("only_listed")),
                selectedIndex = if (activeMode == SplitMode.ONLY_LISTED) 1 else 0,
                modifier = Modifier.padding(horizontal = 16.dp),
            ) {
                val chosen = if (it == 1) SplitMode.ONLY_LISTED else SplitMode.SKIP_LISTED
                activeMode = chosen
                if (enabled) settings.updateSplitMode(chosen)
            }
            Spacer(Modifier.height(10.dp))
            Text(
                when {
                    !enabled -> t("split_off_desc")
                    activeMode == SplitMode.ONLY_LISTED -> t("only_listed_desc")
                    else -> t("skip_listed_desc")
                },
                color = p.muted, fontSize = 13.5.sp, lineHeight = 19.sp,
                modifier = Modifier.padding(horizontal = 22.dp)
            )
            Spacer(Modifier.height(18.dp))
            SearchField(query, { query = it }, t("search_apps"))
            SectionLabel("${t("installed_apps")} (${activeList.size} selected)")
        }
        if (visible.isEmpty()) item {
            Card {
                Text(
                    when {
                        apps == null -> "Loading apps…"
                        query.isBlank() -> "No other apps found"
                        else -> "No apps match your search"
                    },
                    color = p.muted, style = KasraTypography.bodyMedium,
                )
            }
        }
        items(visible, key = { it.pkg }) { app ->
            val checked = app.pkg in activeList
            Row(
                Modifier.fillMaxWidth().background(p.card)
                    .toggleable(checked, enabled = enabled, role = Role.Checkbox) {
                        val next = activeList.toMutableSet()
                        if (it) next += app.pkg else next -= app.pkg
                        if (activeMode == SplitMode.ONLY_LISTED) settings.updateOnlyApps(next)
                        else settings.updateBypassApps(next)
                    }
                    .padding(horizontal = 16.dp, vertical = 12.dp),
                verticalAlignment = Alignment.CenterVertically
            ) {
                Box(
                    Modifier.size(42.dp).background(p.tonal, RoundedCornerShape(13.dp)),
                    contentAlignment = Alignment.Center,
                ) {
                    Icon(Icons.Filled.Apps, null, tint = p.muted, modifier = Modifier.size(21.dp))
                }
                Spacer(Modifier.width(14.dp))
                Column(Modifier.weight(1f)) {
                    Text(
                        app.label, color = p.text, fontSize = 15.sp,
                        fontWeight = FontWeight.Medium,
                        maxLines = 1, overflow = TextOverflow.Ellipsis,
                    )
                    Spacer(Modifier.height(2.dp))
                    Text(
                        app.pkg, color = p.faint, fontSize = 11.5.sp,
                        fontFamily = JetBrainsMono,
                        maxLines = 1, overflow = TextOverflow.Ellipsis,
                    )
                }
                if (enabled) {
                    Spacer(Modifier.width(12.dp))
                    Box(
                        Modifier.size(27.dp)
                            .then(
                                if (checked) Modifier
                                    .background(p.accent, CircleShape)
                                else Modifier
                                    .clip(CircleShape)
                                    .border(1.5.dp, p.faint.copy(alpha = 0.55f), CircleShape)
                            ),
                        contentAlignment = Alignment.Center,
                    ) {
                        if (checked) {
                            Icon(Icons.Filled.Check, null, tint = p.onAccent, modifier = Modifier.size(16.dp))
                        }
                    }
                }
            }
            Hairline(Modifier.padding(start = 72.dp))
        }
    }
}
