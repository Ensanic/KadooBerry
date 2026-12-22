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
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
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
import ir.kasra.kasrang.data.Subscription
import ir.kasra.kasrang.data.SubscriptionUsage
import ir.kasra.kasrang.data.SubscriptionUsage.Level

private fun Palette.of(level: Level, normal: Color) = when (level) {
    Level.OK -> normal
    Level.WARN -> warning
    Level.ENDED -> danger
}

/** Remaining traffic and expiry of one subscription. */
@Composable
internal fun SubscriptionCard(name: String, usage: SubscriptionUsage, onClick: () -> Unit) {
    val p = LocalPalette.current
    val now = System.currentTimeMillis()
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
    }
}

/** The most urgent subscription that is ending, shown on the home screen. */
@Composable
internal fun SubscriptionWarning(subscriptions: List<Subscription>, onClick: () -> Unit) {
    val now = System.currentTimeMillis()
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
