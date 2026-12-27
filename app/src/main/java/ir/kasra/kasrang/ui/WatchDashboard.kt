package ir.kasra.kasrang.ui

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.material3.TextButton
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import ir.kasra.kasrang.KasraApp
import ir.kasra.kasrang.core.*
import ir.kasra.kasrang.service.Peer
import kotlinx.coroutines.*

/** Phone-side Wear OS companion status inside Settings -> Android controls. */
@Composable
internal fun PeerControls(state: AppState, message: (String) -> Unit) {
    val context = LocalContext.current
    if (state.settings.appLock) {
        Hint("Watch status sharing is off while app lock is enabled.")
        return
    }
    LaunchedEffect(Unit) { Peer.discover(context) }
    val status = if (Peer.node.isNotEmpty()) {
        val label = Peer.nodeName.ifBlank { Language.tr("Watch") }
        "${Language.tr("Watch")} · $label"
    } else {
        Language.tr("No Wear OS watch detected. Install KadooBerry on your paired watch to view and control this phone's VPN.")
    }
    Hint(status)
    ActionButton("Sync watch") {
        val app = context.applicationContext as KasraApp
        Peer.discover(context) { found ->
            Peer.publishState(app, found?.id)
            message(if (found != null) "Synced" else "Device unavailable")
        }
    }
}

/**
 * Wear OS watch UI: phone VPN companion & remote control.
 * Standalone VpnService/TUN is not viable on Wear OS (Samsung One UI Watch lacks an interactive
 * VPN consent flow and restricts TUN tunnels), so the watch acts strictly as a phone companion.
 */
@Composable
internal fun WatchDashboard(message: (String) -> Unit) {
    val context = LocalContext.current
    val p = LocalPalette.current

    DisposableEffect(context) {
        val detach = Peer.registerWatchListeners(context)
        onDispose { detach() }
    }

    LaunchedEffect(context) {
        while (isActive) {
            Peer.syncFromPhone(context)
            delay(20_000L)
        }
    }

    val phase = Peer.phase
    val hasPhone = Peer.node.isNotEmpty() || phase != null
    val statusText = when {
        Peer.locked -> Language.tr("Locked on phone")
        phase != null -> "${Language.tr("Phone")} · ${Language.tr(phase.title)}"
        Peer.checking -> "${Language.tr("Phone")} · …"
        hasPhone -> "${Language.tr("Phone")} · ${Language.tr("Not checked")}"
        else -> Language.tr("Phone unavailable")
    }

    LazyColumn(
        Modifier.fillMaxSize(),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(8.dp),
        contentPadding = PaddingValues(horizontal = 24.dp, vertical = 32.dp),
    ) {
        item {
            BrandMark(22.dp)
            Spacer(Modifier.height(6.dp))
            Text(statusText, color = p.text, textAlign = TextAlign.Center, translate = false)
            if (Peer.serverName.isNotBlank() && !Peer.locked) {
                Text(Peer.serverName, color = p.muted, maxLines = 1, translate = false)
            }
        }
        item {
            val buttonLabel = when {
                Peer.locked || phase == null -> "Refresh"
                phase == Phase.Idle || phase == Phase.Failed -> "Connect phone"
                else -> "Disconnect phone"
            }
            ActionButton(buttonLabel, enabled = !Peer.checking, primary = true) {
                Peer.toggle(context) { ok ->
                    if (!ok) message("Device unavailable")
                }
            }
        }
        item {
            if (!hasPhone && !Peer.checking) {
                Hint("Open KadooBerry on your paired phone (same release build).")
            }
            TextButton(
                onClick = {
                    Peer.syncFromPhone(context) { ok ->
                        if (!ok) message("Device unavailable")
                    }
                },
                enabled = !Peer.checking,
            ) {
                Text("Refresh")
            }
        }
    }
}
