package ir.kasra.kasrang.ui

import android.content.Intent
import android.content.pm.ApplicationInfo
import androidx.compose.foundation.background
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Apps
import androidx.compose.material.icons.filled.Search
import androidx.compose.material3.Checkbox
import androidx.compose.material3.CheckboxDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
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

    Column(Modifier.fillMaxSize().padding(top = 28.dp)) {
        ScreenTitle(t("split_title"), t("split_desc"))
        Spacer(Modifier.height(20.dp))
        Row(Modifier.horizontalScroll(rememberScrollState()).padding(horizontal = 16.dp)) {
            Chip(t("split_off"), settings.splitMode == SplitMode.OFF) {
                settings.updateSplitMode(SplitMode.OFF)
            }
            Spacer(Modifier.size(10.dp))
            Chip(t("only_listed"), settings.splitMode == SplitMode.ONLY_LISTED) {
                settings.updateSplitMode(SplitMode.ONLY_LISTED)
            }
            Spacer(Modifier.size(10.dp))
            Chip(t("skip_listed"), settings.splitMode == SplitMode.SKIP_LISTED) {
                settings.updateSplitMode(SplitMode.SKIP_LISTED)
            }
        }
        Spacer(Modifier.height(12.dp))
        Text(
            when (settings.splitMode) {
                SplitMode.OFF -> t("split_off_desc")
                SplitMode.ONLY_LISTED -> t("only_listed_desc")
                SplitMode.SKIP_LISTED -> t("skip_listed_desc")
            },
            color = p.muted, fontSize = 15.sp,
            modifier = Modifier.padding(horizontal = 20.dp)
        )
        Spacer(Modifier.height(16.dp))
        OutlinedTextField(
            value = query, onValueChange = { query = it },
            placeholder = { Text(t("search_apps"), color = p.muted) },
            trailingIcon = { Icon(Icons.Filled.Search, null, tint = p.muted) },
            singleLine = true, shape = RoundedCornerShape(16.dp),
            colors = OutlinedTextFieldDefaults.colors(
                focusedBorderColor = p.accent, unfocusedBorderColor = p.cardBorder,
                focusedTextColor = p.text, unfocusedTextColor = p.text,
                focusedContainerColor = Color.White.copy(alpha = p.glassAlpha),
                unfocusedContainerColor = Color.White.copy(alpha = p.glassAlpha),
                cursorColor = p.accent,
            ),
            modifier = Modifier.padding(horizontal = 16.dp).fillMaxWidth()
        )
        Spacer(Modifier.height(16.dp))
        Text(t("installed_apps"), color = p.muted, fontSize = 15.sp,
            modifier = Modifier.padding(horizontal = 20.dp))
        Spacer(Modifier.height(6.dp))
        LazyColumn(
            Modifier.fillMaxSize().padding(horizontal = 20.dp),
            contentPadding = androidx.compose.foundation.layout.PaddingValues(bottom = 120.dp)
        ) {
            items(visible, key = { it.pkg }) { app ->
                Row(
                    Modifier.fillMaxWidth().padding(vertical = 12.dp),
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    Icon(Icons.Filled.Apps, null, tint = p.muted, modifier = Modifier.size(28.dp))
                    Spacer(Modifier.size(16.dp))
                    Column(Modifier.weight(1f)) {
                        Text(app.label, color = p.text, fontSize = 17.sp,
                            maxLines = 1, overflow = TextOverflow.Ellipsis)
                        Text(app.pkg, color = p.muted, fontSize = 13.sp,
                            maxLines = 1, overflow = TextOverflow.Ellipsis)
                    }
                    if (settings.splitMode != SplitMode.OFF) {
                        Checkbox(
                            checked = app.pkg in settings.splitApps,
                            onCheckedChange = { checked ->
                                val next = settings.splitApps.toMutableSet()
                                if (checked) next += app.pkg else next -= app.pkg
                                settings.updateSplitApps(next)
                            },
                            colors = CheckboxDefaults.colors(
                                checkedColor = p.accent,
                                checkmarkColor = Color(0xFF0B0B0E),
                                uncheckedColor = p.muted,
                            )
                        )
                    }
                }
                Box(Modifier.fillMaxWidth().height(1.dp)
                    .padding(start = 44.dp)
                    .background(p.cardBorder))
            }
        }
    }
}
