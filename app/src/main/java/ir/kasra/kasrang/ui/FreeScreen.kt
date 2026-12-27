package ir.kasra.kasrang.ui

import android.content.ClipData
import android.content.ClipboardManager
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.Bolt
import androidx.compose.material.icons.outlined.ContentCopy
import androidx.compose.material.icons.outlined.DeleteOutline
import androidx.compose.material.icons.outlined.Lock
import androidx.compose.material.icons.outlined.PlayArrow
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.TextButton
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import ir.kasra.kasrang.core.*
import ir.kasra.kasrang.data.ServerConfig
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

@Composable
internal fun FreeScreen(
    state: AppState,
    onConnect: (ServerConfig) -> Unit,
    onMessage: (String) -> Unit,
) {
    val context = LocalContext.current
    val p = LocalPalette.current
    val scope = rememberCoroutineScope()
    var scanning by remember { mutableStateOf(false) }
    var results by remember { mutableStateOf<List<FreeConfigs.FreeServer>>(emptyList()) }
    var status by remember { mutableStateOf("Low-bandwidth scan: failed hosts are saved locally and skipped on future scans.") }
    var deadCount by remember { mutableIntStateOf(FreeConfigs.deadCount(context)) }
    var showSources by remember { mutableStateOf(false) }
    var sourcesText by remember { mutableStateOf(FreeConfigs.DEFAULT_SOURCES.joinToString("\n")) }

    Column(Modifier.fillMaxSize().padding(horizontal = 16.dp, vertical = 12.dp)) {
        Row(
            Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            ActionButton(if (scanning) "Scanning…" else "Find servers", enabled = !scanning, primary = true) {
                scanning = true
                status = "Fetching and testing with minimal data…"
                scope.launch {
                    try {
                        val custom = sourcesText.lines().map(String::trim).filter { it.startsWith("https://") }
                        val report = FreeConfigs.scan(context, state, custom.ifEmpty { null })
                        results = report.working
                        deadCount = report.totalDead
                        status = "${Language.tr("Working")}: ${report.working.size} · ${Language.tr("Tested")}: ${report.tested} · ${Language.tr("Skipped dead")}: ${report.skippedDead}"
                        if (report.working.isEmpty()) onMessage("No working free servers found in this batch. Try again.")
                    } catch (e: Exception) {
                        status = e.message ?: "Scan failed"
                        onMessage(status)
                    } finally {
                        scanning = false
                    }
                }
            }
            TextButton(
                onClick = {
                    FreeConfigs.clearDeadDb(context)
                    deadCount = 0
                    onMessage("Dead-host list cleared")
                },
                enabled = deadCount > 0 && !scanning,
            ) {
                Icon(Icons.Outlined.DeleteOutline, contentDescription = null, modifier = Modifier.size(16.dp))
                Spacer(Modifier.width(4.dp))
                Text("${Language.tr("Clear dead list")} ($deadCount)", translate = false)
            }
        }
        Spacer(Modifier.height(6.dp))
        Hint(status)
        TextButton(onClick = { showSources = !showSources }) {
            Text(if (showSources) "Hide sources" else "Free config sources")
        }
        if (showSources) {
            InputField(sourcesText, { sourcesText = it }, "HTTPS source URLs (one per line)", singleLine = false)
            Spacer(Modifier.height(6.dp))
        }
        Spacer(Modifier.height(6.dp))
        if (results.isEmpty()) {
            Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                Column(horizontalAlignment = Alignment.CenterHorizontally) {
                    Icon(Icons.Outlined.Bolt, contentDescription = null, tint = p.muted, modifier = Modifier.size(36.dp))
                    Spacer(Modifier.height(8.dp))
                    Hint(if (scanning) "Scanning low-bandwidth sources…" else "Tap Find servers to scan for working free configs")
                }
            }
        } else {
            LazyColumn(
                Modifier.fillMaxSize(),
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                items(results, key = { it.server.id }) { item ->
                    Row(
                        Modifier
                            .fillMaxWidth()
                            .clip(RoundedCornerShape(14.dp))
                            .background(p.card)
                            .padding(horizontal = 12.dp, vertical = 10.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Column(Modifier.weight(1f)) {
                            Text(item.server.name, color = p.text, maxLines = 1, translate = false)
                            Text(
                                "${item.server.protocol} · ${item.pingMs} ms",
                                color = p.muted,
                                fontSize = 12.sp,
                                translate = false,
                            )
                        }
                        TextButton(onClick = {
                            val saved = item.server.copy(group = "Free")
                            scope.launch {
                                state.addServers(listOf(saved))
                                onMessage("Server saved")
                            }
                        }) {
                            Text("Save")
                        }
                        IconButton(onClick = {
                            val saved = item.server.copy(group = "Free")
                            scope.launch {
                                state.addServers(listOf(saved))
                                state.select(saved)
                                onConnect(saved)
                            }
                        }) {
                            Icon(Icons.Outlined.PlayArrow, contentDescription = "Connect", tint = p.accent)
                        }
                    }
                }
            }
        }
    }
}

/** Offline kadooberry:// Protected Link Creator & Creator Inspector dialog. */
@Composable
internal fun SealDialog(onDismiss: () -> Unit, onMessage: (String) -> Unit) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var inspectTab by remember { mutableStateOf(false) }
    var isSub by remember { mutableStateOf(false) }
    var provider by remember { mutableStateOf("") }
    var name by remember { mutableStateOf("") }
    var payload by remember { mutableStateOf("") }
    var userPass by remember { mutableStateOf("") }
    var creatorPass by remember { mutableStateOf("") }
    var output by remember { mutableStateOf("") }
    var busy by remember { mutableStateOf(false) }

    ToolDialog("Protected link (kadooberry://)", onDismiss) {
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            ActionButton("Create", primary = !inspectTab) { inspectTab = false; output = "" }
            ActionButton("Decrypt / Inspect", primary = inspectTab) { inspectTab = true; output = "" }
        }
        Spacer(Modifier.height(8.dp))
        if (!inspectTab) {
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                ActionButton("Config", primary = !isSub) { isSub = false }
                ActionButton("Subscription", primary = isSub) { isSub = true }
            }
            InputField(provider, { provider = it }, "Provider brand (optional)")
            InputField(name, { name = it }, "Group / Subscription name (optional)")
            InputField(payload, { payload = it }, if (isSub) "https://panel.example/sub/..." else "vless://...", singleLine = false)
            InputField(userPass, { userPass = it }, "User password (optional — empty = 1-click)", secret = true)
            InputField(creatorPass, { creatorPass = it }, "Creator password (optional — inspect later)", secret = true)
            ActionButton("Generate kadooberry:// link", enabled = !busy && payload.isNotBlank(), primary = true) {
                busy = true
                scope.launch {
                    try {
                        output = withContext(Dispatchers.Default) {
                            Seal.create(
                                kind = if (isSub) "subscription" else "config",
                                payload = payload,
                                name = name,
                                provider = provider,
                                userPassword = userPass.ifBlank { null },
                                creatorPassword = creatorPass.ifBlank { null },
                            )
                        }
                        onMessage("Protected link created")
                    } catch (e: Exception) {
                        onMessage(e.message ?: "Failed")
                    } finally {
                        busy = false
                    }
                }
            }
            if (output.isNotBlank()) {
                Hint(output.take(96) + if (output.length > 96) "…" else "")
                ActionButton("Copy kadooberry:// link") {
                    val cm = context.getSystemService(ClipboardManager::class.java)
                    cm?.setPrimaryClip(ClipData.newPlainText("kadooberry", output))
                    onMessage("Copied")
                }
            }
        } else {
            InputField(payload, { payload = it }, "kadooberry://v1/...", singleLine = false)
            InputField(creatorPass, { creatorPass = it }, "Creator password", secret = true)
            ActionButton("Decrypt offline", enabled = !busy && payload.isNotBlank() && creatorPass.isNotBlank(), primary = true) {
                busy = true
                scope.launch {
                    try {
                        val res = withContext(Dispatchers.Default) { Seal.inspect(payload, creatorPass) }
                        output = "${res.kind} · ${res.provider}\n${res.payload}"
                    } catch (e: Exception) {
                        onMessage(e.message ?: "Wrong password")
                    } finally {
                        busy = false
                    }
                }
            }
            if (output.isNotBlank()) {
                Hint(output)
            }
        }
    }
}
