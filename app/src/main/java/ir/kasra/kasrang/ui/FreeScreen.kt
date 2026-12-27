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

private data class DetectedSealItem(
    val kind: String,
    val protocol: String,
    val name: String,
    val payload: String,
)

private data class SealedEntry(
    val index: Int,
    val name: String,
    val protocol: String,
    val link: String,
)

private val sealConfigScheme = Regex("^(vless|vmess|trojan|ss|ssr|hy2|hysteria2|tuic|wireguard|wg|socks|socks5)://", RegexOption.IGNORE_CASE)

private fun parseSealItems(rawText: String, mode: String): List<DetectedSealItem> {
    val trimmed = rawText.trim()
    if (trimmed.isEmpty()) return emptyList()
    if (trimmed.startsWith("{") && trimmed.endsWith("}")) {
        val obj = runCatching { org.json.JSONObject(trimmed) }.getOrNull()
        if (obj != null) {
            val proto = obj.optString("protocol", "JSON").uppercase(java.util.Locale.ROOT)
            val tag = obj.optString("tag", "Config #1").ifBlank { "Config #1" }
            return listOf(DetectedSealItem(if (mode == "subscription") "subscription" else "config", proto, tag, trimmed))
        }
    }
    val lines = trimmed.lines().map(String::trim).filter { it.isNotEmpty() && !it.startsWith("#") && !it.startsWith("//") }
    return lines.mapIndexed { idx, line ->
        val m = sealConfigScheme.find(line)
        when {
            m != null -> {
                var proto = m.groupValues[1].uppercase(java.util.Locale.ROOT)
                if (proto == "HY2") proto = "HYSTERIA2"
                if (proto == "WG") proto = "WIREGUARD"
                var itemName = ""
                if (proto == "VMESS") {
                    itemName = runCatching {
                        val b64 = line.substring(8).trim().replace('-', '+').replace('_', '/')
                        val padded = b64 + "=".repeat((4 - b64.length % 4) % 4)
                        val json = org.json.JSONObject(String(android.util.Base64.decode(padded, android.util.Base64.DEFAULT)))
                        json.optString("ps").ifBlank { json.optString("add") }
                    }.getOrDefault("")
                } else {
                    val hash = line.indexOf('#')
                    if (hash >= 0) itemName = runCatching { java.net.URLDecoder.decode(line.substring(hash + 1).replace("+", "%2B"), "UTF-8") }.getOrDefault("").trim()
                    if (itemName.isEmpty()) itemName = runCatching { java.net.URI(line).host.orEmpty() }.getOrDefault("")
                }
                DetectedSealItem(
                    kind = if (mode == "subscription") "subscription" else "config",
                    protocol = proto,
                    name = itemName.ifBlank { "$proto #${idx + 1}" },
                    payload = line,
                )
            }
            line.startsWith("http://", true) || line.startsWith("https://", true) -> {
                val uri = runCatching { java.net.URI(line) }.getOrNull()
                val kind = when {
                    mode != "auto" -> mode
                    !uri?.rawUserInfo.isNullOrEmpty() -> "config"
                    else -> "subscription"
                }
                val frag = uri?.rawFragment?.let { runCatching { java.net.URLDecoder.decode(it.replace("+", "%2B"), "UTF-8") }.getOrDefault("") }.orEmpty().trim()
                val host = uri?.host.orEmpty()
                val seg = uri?.path?.split('/')?.lastOrNull { it.isNotBlank() }.orEmpty().take(18)
                val itemName = frag.ifBlank { if (host.isNotEmpty() && seg.isNotEmpty()) "$host / $seg" else host.ifBlank { "Subscription #${idx + 1}" } }
                DetectedSealItem(kind, if (kind == "subscription") "SUB" else "HTTP", itemName, line)
            }
            else -> DetectedSealItem(if (mode == "subscription") "subscription" else "config", "RAW", "Item #${idx + 1}", line)
        }
    }
}

/** Offline kadooberry:// Protected Link Creator & Creator Inspector dialog. */
@Composable
internal fun SealDialog(onDismiss: () -> Unit, onMessage: (String) -> Unit) {
    val context = LocalContext.current
    val p = LocalPalette.current
    val scope = rememberCoroutineScope()
    var inspectTab by remember { mutableStateOf(false) }
    var mode by remember { mutableStateOf("auto") }
    var bundleAll by remember { mutableStateOf(false) }
    var provider by remember { mutableStateOf("") }
    var name by remember { mutableStateOf("") }
    var payload by remember { mutableStateOf("") }
    var userPass by remember { mutableStateOf("") }
    var creatorPass by remember { mutableStateOf("") }
    var entries by remember { mutableStateOf<List<SealedEntry>>(emptyList()) }
    var inspectOutput by remember { mutableStateOf("") }
    var busy by remember { mutableStateOf(false) }
    val detected = remember(payload, mode) { parseSealItems(payload, mode) }
    val cfgCount = detected.count { it.kind == "config" }
    val subCount = detected.count { it.kind == "subscription" }

    fun copyText(value: String) {
        val cm = context.getSystemService(ClipboardManager::class.java)
        cm?.setPrimaryClip(ClipData.newPlainText("kadooberry", value))
        onMessage("Copied")
    }

    ToolDialog("Protected link (kadooberry://)", onDismiss) {
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            ActionButton("Create", Modifier.weight(1f), primary = !inspectTab) { inspectTab = false; inspectOutput = "" }
            ActionButton("Decrypt / Inspect", Modifier.weight(1f), primary = inspectTab) { inspectTab = true; entries = emptyList() }
        }
        Spacer(Modifier.height(8.dp))
        if (!inspectTab) {
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                ActionButton("Auto-detect", Modifier.weight(1f), primary = mode == "auto") { mode = "auto" }
                ActionButton("Config(s)", Modifier.weight(1f), primary = mode == "config") { mode = "config" }
                ActionButton("Subscription(s)", Modifier.weight(1f), primary = mode == "subscription") { mode = "subscription" }
            }
            InputField(provider, { provider = it }, "Provider brand (optional)")
            InputField(name, { name = it }, "Group / Subscription name (optional)")
            InputField(payload, { payload = it }, "vless://...\ntrojan://...\nhttps://panel.example/sub/...", singleLine = false, minHeight = 110.dp)
            if (detected.isNotEmpty()) {
                val summary = buildList {
                    if (cfgCount > 0) add("$cfgCount ${Language.tr("config(s)")}")
                    if (subCount > 0) add("$subCount ${Language.tr("subscription(s)")}")
                }.joinToString(" · ")
                Hint("${Language.tr("Detected")}: ${detected.size} ($summary)", p.accent, translate = false)
            }
            if (cfgCount > 1 && subCount == 0) {
                ToggleRow("Bundle all configs into one link", "", bundleAll) { bundleAll = it }
            } else if (bundleAll) {
                bundleAll = false
            }
            InputField(userPass, { userPass = it }, "User password (optional — empty = 1-click)", secret = true)
            InputField(creatorPass, { creatorPass = it }, "Creator password (optional — inspect later)", secret = true)
            ActionButton("Generate kadooberry:// link(s)", Modifier.fillMaxWidth(), enabled = !busy && detected.isNotEmpty(), primary = true) {
                busy = true
                scope.launch {
                    try {
                        val generated = withContext(Dispatchers.Default) {
                            if (bundleAll && detected.all { it.kind == "config" }) {
                                val link = Seal.create(
                                    kind = "config",
                                    payload = detected.joinToString("\n") { it.payload },
                                    name = name.trim(),
                                    provider = provider.trim(),
                                    userPassword = userPass.ifBlank { null },
                                    creatorPassword = creatorPass.ifBlank { null },
                                )
                                listOf(SealedEntry(1, name.trim().ifBlank { "${detected.size} configs" }, "BUNDLE", link))
                            } else {
                                detected.mapIndexed { idx, item ->
                                    val effName = if (name.isNotBlank()) {
                                        if (detected.size > 1) "${name.trim()} · ${item.name}" else name.trim()
                                    } else item.name
                                    val link = Seal.create(
                                        kind = item.kind,
                                        payload = item.payload,
                                        name = effName,
                                        provider = provider.trim(),
                                        userPassword = userPass.ifBlank { null },
                                        creatorPassword = creatorPass.ifBlank { null },
                                    )
                                    SealedEntry(idx + 1, item.name, item.protocol, link)
                                }
                            }
                        }
                        entries = generated
                        onMessage(if (generated.size > 1) "${generated.size} ${Language.tr("protected links created")}" else "Protected link created")
                    } catch (e: Exception) {
                        onMessage(e.message ?: "Failed")
                    } finally {
                        busy = false
                    }
                }
            }
            if (entries.isNotEmpty()) {
                if (entries.size > 1) {
                    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        ActionButton("Copy all links", Modifier.weight(1f)) {
                            copyText(entries.joinToString("\n") { it.link })
                        }
                        ActionButton("Copy mapped list", Modifier.weight(1f)) {
                            copyText(entries.joinToString("\n\n") { "#${it.index} ${it.name} (${it.protocol})\n${it.link}" })
                        }
                    }
                }
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    entries.forEach { entry ->
                        Column(
                            Modifier.fillMaxWidth().clip(RoundedCornerShape(12.dp)).background(p.fieldFill).padding(10.dp),
                            verticalArrangement = Arrangement.spacedBy(6.dp),
                        ) {
                            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                Text("#${entry.index}", color = p.accent, fontSize = 12.sp, translate = false)
                                Text(entry.name, Modifier.weight(1f), color = p.text, maxLines = 1, translate = false)
                                Text(entry.protocol, color = p.muted, fontSize = 11.sp, translate = false)
                                IconButton(onClick = { copyText(entry.link) }, modifier = Modifier.size(32.dp)) {
                                    Icon(Icons.Outlined.ContentCopy, contentDescription = "Copy", tint = p.accent, modifier = Modifier.size(18.dp))
                                }
                            }
                            Text(
                                entry.link.take(72) + if (entry.link.length > 72) "…" else "",
                                color = p.muted,
                                fontSize = 11.sp,
                                maxLines = 2,
                                translate = false,
                            )
                        }
                    }
                }
            }
        } else {
            InputField(payload, { payload = it }, "kadooberry://v1/...", singleLine = false)
            InputField(creatorPass, { creatorPass = it }, "Creator password", secret = true)
            ActionButton("Decrypt offline", Modifier.fillMaxWidth(), enabled = !busy && payload.isNotBlank() && creatorPass.isNotBlank(), primary = true) {
                busy = true
                scope.launch {
                    try {
                        val res = withContext(Dispatchers.Default) { Seal.inspect(payload, creatorPass) }
                        inspectOutput = "${res.kind} · ${res.provider}\n${res.payload}"
                    } catch (e: Exception) {
                        onMessage(e.message ?: "Wrong password")
                    } finally {
                        busy = false
                    }
                }
            }
            if (inspectOutput.isNotBlank()) {
                Hint(inspectOutput, translate = false)
            }
        }
    }
}
