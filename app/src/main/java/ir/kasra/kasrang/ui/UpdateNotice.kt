package ir.kasra.kasrang.ui

import android.os.SystemClock
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.repeatOnLifecycle
import ir.kasra.kasrang.BuildConfig
import ir.kasra.kasrang.MainActivity
import ir.kasra.kasrang.core.ServerTools
import ir.kasra.kasrang.core.UpdateInfo
import kotlinx.coroutines.delay

@Composable
internal fun UpdateNotice(activity: MainActivity, lowUsage: Boolean, busy: Boolean, install: (UpdateInfo) -> Unit) {
    val prefs = remember { activity.getSharedPreferences("updates", 0) }
    var available by remember { mutableStateOf<UpdateInfo?>(null) }
    var nextCheck by remember { mutableLongStateOf(0L) }
    LaunchedEffect(lowUsage) {
        if (lowUsage) return@LaunchedEffect
        activity.lifecycle.repeatOnLifecycle(Lifecycle.State.RESUMED) {
            delay(3000)
            while (true) {
                delay((nextCheck - SystemClock.elapsedRealtime()).coerceAtLeast(0))
                val info = runCatching { ServerTools.checkUpdate(BuildConfig.VERSION_NAME, false) }.getOrNull()
                if (info != null) {
                    available = info.takeIf { it.updateAvailable && it.apkDigest != null &&
                        it.latestVersion != prefs.getString("dismissed", null) }
                }
                nextCheck = SystemClock.elapsedRealtime() + if (info == null) 30 * 60_000L else 12 * 3_600_000L
            }
        }
    }
    val p = LocalPalette.current
    AnimatedVisibility(available != null && !lowUsage) {
        val info = available ?: return@AnimatedVisibility
        Row(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 6.dp)
            .background(p.tonal, RoundedCornerShape(16.dp)).padding(start = 14.dp)
            .semantics { liveRegion = LiveRegionMode.Polite },
            verticalAlignment = Alignment.CenterVertically) {
            Text(if (busy) "Downloading update…" else "Version ${info.latestVersion} available",
                Modifier.weight(1f), style = KasraTypography.labelLarge, color = p.text)
            TextButton(enabled = !busy, onClick = { install(info) }) { Text("Update") }
            if (!busy) ToolbarButton(Icons.Rounded.Close, "Dismiss this version") {
                prefs.edit().putString("dismissed", info.latestVersion).apply()
                available = null
            }
        }
    }
}
