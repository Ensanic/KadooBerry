package ir.kasra.kasrang.ui

import android.os.SystemClock
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Close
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
import kotlinx.coroutines.CancellationException

private const val LOW_USAGE_INTERVAL = 24 * 60 * 60_000L

@Composable
internal fun UpdateNotice(activity: MainActivity, lowUsage: Boolean, progress: ir.kasra.kasrang.core.UpdateProgress?, install: (UpdateInfo) -> Unit) {
    val prefs = remember { activity.getSharedPreferences("updates", 0) }
    var available by remember { mutableStateOf<UpdateInfo?>(null) }
    var lastAttempt by remember { mutableLongStateOf(-60_000L) }
    LaunchedEffect(lowUsage) {
        activity.lifecycle.repeatOnLifecycle(Lifecycle.State.RESUMED) {
            if (!lowUsage) delay((lastAttempt + 60_000L - SystemClock.elapsedRealtime()).coerceAtLeast(0))
            while (true) {
                if (lowUsage) {
                    val now = System.currentTimeMillis()
                    val previous = prefs.getLong("lastLowUsageCheck", 0)
                    val wait = LOW_USAGE_INTERVAL - (now - previous).coerceIn(0L, LOW_USAGE_INTERVAL)
                    if (previous in 1..now && wait > 0) delay(wait)
                    prefs.edit().putLong("lastLowUsageCheck", System.currentTimeMillis()).apply()
                }
                lastAttempt = SystemClock.elapsedRealtime()
                val info = try {
                    ServerTools.checkUpdate(activity, BuildConfig.VERSION_NAME)
                } catch (cancelled: CancellationException) {
                    throw cancelled
                } catch (_: Exception) {
                    null
                }
                if (info != null) {
                    available = info.takeIf { it.updateAvailable && it.apkDigest != null &&
                        it.latestVersion != prefs.getString("dismissed", null) }
                }
                delay(if (lowUsage) LOW_USAGE_INTERVAL else if (info == null) 60_000L else 5 * 60_000L)
            }
        }
    }
    val p = LocalPalette.current
    if (progress != null) {
        val percent = progress.percent
        Column(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 6.dp)
            .background(p.tonal, RoundedCornerShape(16.dp)).padding(12.dp),
            verticalArrangement = Arrangement.spacedBy(6.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(when {
                    progress.verifying -> "Verifying update…"
                    progress.delta -> "Downloading patch…"
                    else -> "Downloading update…"
                }, Modifier.weight(1f), style = KasraTypography.labelLarge, color = p.text)
                if (percent != null) Text("$percent%", color = p.accent)
            }
            if (!progress.verifying && percent != null) {
                androidx.compose.material3.LinearProgressIndicator(progress = { percent / 100f },
                    modifier = Modifier.fillMaxWidth(), color = p.accent, trackColor = p.hairline)
            } else androidx.compose.material3.LinearProgressIndicator(Modifier.fillMaxWidth(), color = p.accent)
            val limit = if (progress.length > 0) " / " + formatBytes(progress.length) else ""
            val rate = if (progress.bytesPerSecond > 0) "  ·  " + formatBytes(progress.bytesPerSecond) + "/s" else ""
            Text(formatBytes(progress.received) + limit + rate, color = p.muted,
                style = KasraTypography.labelMedium, translate = false)
        }
        return
    }
    AnimatedVisibility(available != null) {
        val info = available ?: return@AnimatedVisibility
        Row(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 6.dp)
            .background(p.tonal, RoundedCornerShape(16.dp)).padding(start = 14.dp)
            .semantics { liveRegion = LiveRegionMode.Polite },
            verticalAlignment = Alignment.CenterVertically) {
            Text("Version ${info.latestVersion} available",
                Modifier.weight(1f), style = KasraTypography.labelLarge, color = p.text)
            TextButton(onClick = { install(info) }) { Text("Update") }
            ToolbarButton(Icons.Rounded.Close, "Dismiss this version") {
                prefs.edit().putString("dismissed", info.latestVersion).apply()
                available = null
            }
        }
    }
}
