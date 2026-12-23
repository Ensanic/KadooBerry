package ir.kasra.kasrang.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.KeyboardArrowRight
import androidx.compose.material.icons.outlined.AccessTime
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material3.Icon
import androidx.compose.material3.TextButton
import androidx.compose.runtime.*
import androidx.lifecycle.repeatOnLifecycle
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import ir.kasra.kasrang.core.AppState
import ir.kasra.kasrang.data.Subscription
import java.text.DateFormat
import java.util.Date
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch
import ir.kasra.kasrang.data.SubscriptionUsage
import ir.kasra.kasrang.data.SubscriptionUsage.Level

private fun Palette.of(level: Level, normal: Color) = when (level) {
    Level.OK -> normal
    Level.WARN -> warning
    Level.ENDED -> danger
}

/** The countdown is local. Resume immediately after sleep without fetching the feed. */
@Composable
private fun subscriptionClock(expiry: Long): Long {
    val owner = androidx.lifecycle.compose.LocalLifecycleOwner.current
    var clock by remember(expiry) { mutableLongStateOf(System.currentTimeMillis()) }
    LaunchedEffect(owner, expiry) {
        if (expiry <= 0) return@LaunchedEffect
        owner.lifecycle.repeatOnLifecycle(androidx.lifecycle.Lifecycle.State.STARTED) {
            while (true) {
                val now = System.currentTimeMillis()
                clock = now
                val remaining = expiry - now
                val wait = if (remaining > 0) minOf(remaining, remaining % 60_000L + 1) else 60_000L
                kotlinx.coroutines.delay(wait.coerceIn(100L, 60_000L))
            }
        }
    }
    return clock
}

private fun localDateTime(ms: Long) = ir.kasra.kasrang.core.Language.date(ms) +
    " " + DateFormat.getTimeInstance(DateFormat.SHORT).format(Date(ms))

/** Remaining traffic and expiry of one subscription. */
@Composable
internal fun SubscriptionCard(name: String, usage: SubscriptionUsage, fetchedAt: Long, onClick: () -> Unit) {
    val p = LocalPalette.current
    val now = subscriptionClock(usage.expiresAtMs)
    Column(
        Modifier.padding(horizontal = 16.dp).fillMaxWidth()
            .panel(p, Corners.card)
            .clickable(role = Role.Button, onClick = onClick)
            .padding(horizontal = 16.dp, vertical = 14.dp),
        verticalArrangement = Arrangement.spacedBy(9.dp),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text(name, Modifier.weight(1f), color = p.text, style = KasraTypography.titleMedium,
                maxLines = 1, overflow = TextOverflow.Ellipsis, translate = false)
            Spacer(Modifier.width(12.dp))
            Text(usage.expiryText(now), color = p.of(usage.expiryLevel(now), p.muted),
                style = KasraTypography.labelMedium)
        }
        usage.fraction?.let { used ->
            Box(Modifier.fillMaxWidth().height(6.dp).background(p.fieldFill, RoundedCornerShape(6.dp))) {
                Box(Modifier.fillMaxHeight().fillMaxWidth(used)
                    .background(p.of(usage.trafficLevel(), p.accent), RoundedCornerShape(6.dp)))
            }
        }
        Text(usage.trafficText(), color = p.of(usage.trafficLevel(), p.muted), style = KasraTypography.bodySmall)
        val details = listOfNotNull(
            if (usage.expiresAtMs > 0) "Expiry · ${localDateTime(usage.expiresAtMs)}" else null,
            if (fetchedAt > 0) "Last sync · ${localDateTime(fetchedAt)}" else null,
        )
        if (details.isNotEmpty()) Text(details.joinToString("   •   ") { ir.kasra.kasrang.core.Language.tr(it) },
            color = p.muted, style = KasraTypography.labelSmall, translate = false)
    }
}

/** The most urgent subscription that is ending, shown on the home screen. */
@Composable
internal fun SubscriptionWarning(subscriptions: List<Subscription>, onClick: () -> Unit) {
    val now = subscriptionClock(subscriptions.mapNotNull { it.usage?.expiresAtMs }
        .filter { it > System.currentTimeMillis() }.minOrNull() ?: 0L)
    val due = subscriptions.mapNotNull { sub ->
        val usage = sub.usage ?: return@mapNotNull null
        usage.warning(now)?.let { Triple(sub.name, usage.level(now), it) }
    }.sortedByDescending { it.second }
    val (name, level, text) = due.firstOrNull() ?: return
    val p = LocalPalette.current
    val tint = p.of(level, p.accent)
    Row(
        Modifier.fillMaxWidth().padding(top = 12.dp).clip(Corners.card)
            .background(lerp(p.card, tint, .13f)).clickable(role = Role.Button, onClick = onClick)
            .padding(horizontal = 16.dp, vertical = 13.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(Icons.Outlined.AccessTime, null, tint = tint, modifier = Modifier.size(20.dp))
        Spacer(Modifier.width(13.dp))
        Column(Modifier.weight(1f)) {
            Text(name, color = p.text, style = KasraTypography.titleSmall, maxLines = 1,
                overflow = TextOverflow.Ellipsis, translate = false)
            Spacer(Modifier.height(2.dp))
            Text(if (due.size > 1) "$text · ${due.size - 1} more" else text, color = p.muted,
                style = KasraTypography.bodySmall)
        }
        Icon(Icons.AutoMirrored.Rounded.KeyboardArrowRight, null, tint = p.muted, modifier = Modifier.size(22.dp))
    }
}

/** Offers to import a configuration link that was just copied. */
@Composable
internal fun CopiedNotice(text: String, busy: Boolean, onImport: () -> Unit, onDismiss: () -> Unit) {
    val p = LocalPalette.current
    val title = remember(text) {
        when {
            text.trim().startsWith("https://", true) && '@' !in text -> "Subscription link copied"
            text.lines().count { it.isNotBlank() } > 1 -> "Server links copied"
            else -> "Server link copied"
        }
    }
    Row(
        Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 6.dp)
            .background(p.tonal, Corners.card).padding(start = 14.dp)
            .semantics { liveRegion = LiveRegionMode.Polite },
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(if (busy) "Importing…" else title, Modifier.weight(1f),
            style = KasraTypography.labelLarge, color = p.text)
        TextButton(enabled = !busy, onClick = onImport) { Text("Import now") }
        if (!busy) ToolbarButton(Icons.Rounded.Close, "Dismiss", onClick = onDismiss)
    }
}

@Composable
internal fun SubscriptionHistory(state: AppState, sub: Subscription, message: (String) -> Unit, close: () -> Unit) {
    val palette = LocalPalette.current
    val scope = rememberCoroutineScope()
    var selected by remember(sub.name) { mutableStateOf<String?>(null) }
    var working by remember { mutableStateOf(false) }
    val dates = remember { DateFormat.getDateTimeInstance(DateFormat.MEDIUM, DateFormat.SHORT) }
    ToolDialog("Subscription history", { if (!working) close() }) {
        Text(sub.name, color = palette.text, style = KasraTypography.titleMedium, translate = false)
        Hint("The last five changes are saved on this device.")
        if (sub.history.isEmpty()) Hint("No subscription changes recorded yet.")
        for (entry in sub.history) {
            Column(Modifier.fillMaxWidth().background(palette.fieldFill, Corners.card).padding(12.dp),
                verticalArrangement = Arrangement.spacedBy(6.dp)) {
                Text(if (entry.restored) "Restored" else "Refreshed", color = palette.text, style = KasraTypography.titleSmall)
                Text(dates.format(Date(entry.at)), color = palette.muted, style = KasraTypography.bodySmall, translate = false)
                Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                    Text("Added " + entry.added, color = palette.success, style = KasraTypography.bodySmall)
                    Text("Removed " + entry.removed, color = palette.danger, style = KasraTypography.bodySmall)
                    Text("Changed " + entry.changed, color = palette.accent, style = KasraTypography.bodySmall)
                }
                if (selected == entry.id) {
                    Hint("Replace this subscription with the servers it had before this change?")
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        ActionButton("Cancel", enabled = !working) { selected = null }
                        ActionButton("Restore", primary = true, enabled = !working) {
                            working = true
                            scope.launch {
                                try {
                                    state.restoreSubscription(sub.name, entry.id)
                                    selected = null
                                    message("Subscription restored")
                                } catch (cancelled: CancellationException) {
                                    throw cancelled
                                } catch (error: Exception) {
                                    message(error.message ?: "Could not restore subscription.")
                                } finally {
                                    working = false
                                }
                            }
                        }
                    }
                } else {
                    ActionButton("Restore previous servers", enabled = !working) { selected = entry.id }
                }
            }
        }
    }
}
