package ir.kasra.kasrang.ui

import android.content.Intent
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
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
import androidx.compose.material.icons.filled.Apps
import androidx.compose.material.icons.filled.Check
import androidx.compose.material3.Icon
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
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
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

@Composable
fun SplitScreen(state: AppState) {
    val p = LocalPalette.current
    val context = LocalContext.current
    var query by remember { mutableStateOf("") }
    val settings = state.settings

    val apps by produceState(initialValue = emptyList<AppEntry>()) {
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
    val visible = apps.filter {
        query.isBlank() || it.label.contains(query, true) || it.pkg.contains(query, true)
    }

    Column(Modifier.fillMaxSize().padding(top = 18.dp)) {
        ScreenTitle(t("split_title"), t("split_desc"))
        Spacer(Modifier.height(20.dp))
        SegmentedControl(
            options = listOf(t("split_off"), t("only_listed"), t("skip_listed")),
            selectedIndex = settings.splitMode.ordinal,
            modifier = Modifier.padding(horizontal = 16.dp),
        ) { settings.updateSplitMode(SplitMode.entries[it]) }
        Spacer(Modifier.height(12.dp))
        Text(
            when (settings.splitMode) {
                SplitMode.OFF -> t("split_off_desc")
                SplitMode.ONLY_LISTED -> t("only_listed_desc")
                SplitMode.SKIP_LISTED -> t("skip_listed_desc")
            },
            color = p.muted, fontSize = 13.5.sp, lineHeight = 19.sp,
            modifier = Modifier.padding(horizontal = 22.dp)
        )
        Spacer(Modifier.height(18.dp))
        SearchField(query, { query = it }, t("search_apps"))
        SectionLabel(t("installed_apps"))
        Box(
            Modifier.padding(horizontal = 16.dp).fillMaxWidth().weight(1f)
                .padding(bottom = 118.dp)
                .glass(p, RoundedCornerShape(28.dp))
                .padding(horizontal = 18.dp, vertical = 6.dp)
        ) {
            LazyColumn(Modifier.fillMaxSize()) {
                items(visible, key = { it.pkg }) { app ->
                    val checked = app.pkg in settings.splitApps
                    Row(
                        Modifier.fillMaxWidth()
                            .clickable(
                                remember { MutableInteractionSource() }, indication = null,
                            ) {
                                if (settings.splitMode != SplitMode.OFF) {
                                    val next = settings.splitApps.toMutableSet()
                                    if (checked) next -= app.pkg else next += app.pkg
                                    settings.updateSplitApps(next)
                                }
                            }
                            .padding(vertical = 12.dp),
                        verticalAlignment = Alignment.CenterVertically
                    ) {
                        Box(
                            Modifier.size(42.dp).glass(p, RoundedCornerShape(13.dp)),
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
                        if (settings.splitMode != SplitMode.OFF) {
                            Spacer(Modifier.width(12.dp))
                            Box(
                                Modifier.size(27.dp)
                                    .then(
                                        if (checked) Modifier
                                            .shadow(6.dp, CircleShape, spotColor = p.accent.copy(alpha = 0.6f))
                                            .clip(CircleShape)
                                            .background(
                                                Brush.verticalGradient(
                                                    listOf(p.accent, p.accent.copy(alpha = 0.8f))
                                                )
                                            )
                                            .border(1.dp, Color.White.copy(alpha = 0.5f), CircleShape)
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
                    Hairline(Modifier.padding(start = 56.dp))
                }
            }
        }
    }
}
