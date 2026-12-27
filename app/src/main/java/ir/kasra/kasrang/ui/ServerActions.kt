package ir.kasra.kasrang.ui

import androidx.compose.material.icons.filled.Check
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.MoreHoriz
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.FilterQuality
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.unit.dp
import com.google.zxing.BarcodeFormat
import com.google.zxing.EncodeHintType
import com.google.zxing.qrcode.QRCodeWriter
import ir.kasra.kasrang.core.*
import ir.kasra.kasrang.data.*
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

private val flagPair = Regex("[\\x{1F1E6}-\\x{1F1FF}]{2}")
private val labelCode = Regex("^\\[([A-Z]{2})]|^([A-Z]{2})\\s*[-|·]")
internal fun displayName(name: String) = name.replace(flagPair, "").trim().ifEmpty { name }
internal fun flagCode(name: String): String? {
    flagPair.find(name)?.value?.let { pair ->
        return listOf(0, 2).joinToString("") { ('A' + (pair.codePointAt(it) - 0x1f1e6)).toString() }
    }
    return labelCode.find(name)?.groupValues?.drop(1)?.firstOrNull { it.isNotBlank() }
}

private val flags = android.util.LruCache<String, Bitmap>(48)
internal fun loadFlag(assets: android.content.res.AssetManager, code: String): Bitmap? =
    flags.get(code) ?: runCatching {
        assets.open("flags/$code.png").use { BitmapFactory.decodeStream(it) }?.also { flags.put(code, it) }
    }.getOrNull()

@Composable
internal fun Flag(code: String?, modifier: Modifier, fallback: @Composable () -> Unit = {}) {
    val assets = LocalContext.current.assets
    var image by remember(code) { mutableStateOf<Bitmap?>(null) }
    LaunchedEffect(code) {
        if (code != null) image = withContext(Dispatchers.IO) {
            loadFlag(assets, code)
        }
    }
    val bmp = image
    if (bmp == null) fallback() else Image(bmp.asImageBitmap(), code, modifier)
}

@Composable
internal fun ServerMenu(state: AppState, server: ServerConfig, favorite: Boolean, toggleFavorite: () -> Unit, onDelete: () -> Unit, onMessage: (String) -> Unit, menu: Boolean, setMenu: (Boolean) -> Unit) {
    val scope = rememberCoroutineScope()
    var selected by remember { mutableStateOf("") }
    val close = { selected = "" }
    Box {
        ToolbarButton(Icons.Rounded.MoreHoriz, "Manage ${server.name}") { setMenu(true) }
        DropdownMenu(expanded = menu, onDismissRequest = { setMenu(false) }) {
            DropdownMenuItem(text = { Text(if (favorite) "Remove from favorites" else "Add to favorites") },
                onClick = { setMenu(false); toggleFavorite() })
            val items = if (server.locked) {
                listOf("Data budget", "Health", "Delete")
            } else {
                listOf("Edit server", "Xray outbound", "Data budget", "Health", "Share", "Duplicate", "Delete")
            }
            items.forEach { title ->
                DropdownMenuItem(text = { Text(title, color = if (title == "Delete") LocalPalette.current.danger else LocalPalette.current.text) },
                    onClick = {
                        setMenu(false)
                        if (title == "Duplicate") scope.launch {
                            runCatching { state.duplicateServer(server) }
                                .onSuccess { onMessage("Created ${it.name}") }
                                .onFailure { onMessage("Could not save copy") }
                        } else selected = title
                    })
            }
        }
    }
    when (selected) {
        "Edit server" -> EditDialog(state, server, close)
        "Xray outbound" -> {
            val original = remember(server.outboundJson) { org.json.JSONObject(server.outboundJson).toString(2) }
            val clipboard = LocalClipboardManager.current
            var raw by remember { mutableStateOf(original) }
            var busy by remember { mutableStateOf(false) }
            val forbidden = remember { listOf("outbounds", "inbounds", "routing", "api", "dns", "policy", "stats") }
            val valid = remember(raw) { runCatching {
                require(raw.length <= 131072)
                val obj = org.json.JSONObject(raw)
                require(obj.has("protocol") && obj.has("settings") && forbidden.none { obj.has(it) })
                Parser.parseText(obj.toString(),server.group).servers.single()
            }.getOrNull() }
            val active = ConnectionController.session.active &&
                (ConnectionController.session.server?.id == server.id || server.id in state.settings.chain)
            ToolDialog("Xray outbound",close) {
                Hint("Contains credentials. Edit only a trusted server. Disconnect it before saving.")
                InputField(raw, { raw=it }, "JSON", mono=true, singleLine=false, minHeight=170.dp)
                if (valid == null) Hint("Invalid outbound",LocalPalette.current.danger)
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    ActionButton("Format JSON", Modifier.weight(1f)) {
                        runCatching { org.json.JSONObject(raw).toString(2) }
                            .onSuccess { raw = it }
                            .onFailure { onMessage("Invalid outbound") }
                    }
                    ActionButton("Reset", Modifier.weight(1f)) { raw = original }
                    ActionButton("Copy", Modifier.weight(1f)) {
                        clipboard.setText(AnnotatedString(raw))
                        onMessage("Copied")
                    }
                }
                ActionButton("Save changes", Modifier.fillMaxWidth(), primary = true, enabled=valid!=null && !active && !busy) {
                    if (valid != null) scope.launch {
                        busy=true
                        val i=state.servers.indexOf(server)
                        val stillActive = ConnectionController.session.active &&
                            (ConnectionController.session.server?.id == server.id || server.id in state.settings.chain)
                        if (i>=0 && !stillActive) {
                            val change=valid.copy(id=server.id,name=server.name,notes=server.notes,tags=server.tags)
                            state.servers[i]=change
                            try {state.persist(); close()}
                            catch (error: Exception) {
                                if(state.servers.getOrNull(i)===change)state.servers[i]=server
                                onMessage("Could not save changes")
                            }
                        }
                        busy=false
                    }
                }
            }
        }
        "Data budget" -> BudgetDialog(state, server, close)
        "Health" -> {
            val ctx = LocalContext.current
            var health by remember { mutableStateOf(state.features.serverHealth(listOf(server)).first()) }
            var probing by remember { mutableStateOf(false) }
            var probeText by remember { mutableStateOf("") }
            ToolDialog("Server health", close) {
                HealthDetails(health)
                if (probeText.isNotEmpty()) Hint(probeText)
                Hint("Application probe loss (not ICMP). Avoids background polling.")
                ActionButton(
                    if (probing) "Testing…" else "Run 5 probes",
                    Modifier.fillMaxWidth(),
                    primary = true,
                    enabled = !probing && !state.settings.ultraLowUsage && !ir.kasra.kasrang.core.LogBus.privateSession,
                ) {
                    probing = true
                    scope.launch {
                        val samples = mutableListOf<Long>()
                        var missed = 0
                        try {
                            repeat(5) { idx ->
                                probeText = "${idx + 1}/5…"
                                val ms = runCatching { ir.kasra.kasrang.core.CoreManager.ping(ctx, server, state.settings) }.getOrNull()
                                if (ms != null && ms >= 0L) {
                                    samples += ms
                                    state.features.recordPing(server.id, ms)
                                } else {
                                    missed++
                                    state.features.recordPing(server.id, null)
                                }
                                if (idx < 4) kotlinx.coroutines.delay(200)
                            }
                            val loss = (missed * 100) / 5
                            probeText = if (samples.isNotEmpty()) {
                                val avg = samples.average().toLong()
                                val jitter = if (samples.size > 1) samples.zipWithNext { a, b -> kotlin.math.abs(b - a) }.average().toLong() else 0L
                                "$avg ms · Jitter $jitter ms · Loss $loss%"
                            } else "Loss 100% · No reply"
                            health = state.features.serverHealth(listOf(server)).first()
                        } finally { probing = false }
                    }
                }
                ActionButton("Clear history") { state.features.clearHealth(server.id); close() }
            }
        }
        "Share" -> ShareDialog(server, close)
        "Delete" -> ToolDialog("Delete server?", close) {
            Hint(server.name, translate = false)
            ActionButton("Delete", Modifier.fillMaxWidth()) { close(); onDelete() }
        }
    }
}

@Composable
private fun EditDialog(state: AppState, server: ServerConfig, close: () -> Unit) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val values = remember { mutableStateListOf(server.name, server.address, server.port.toString(),
        ServerTools.sniOf(server), ServerTools.fingerprintOf(server), server.notes,
        ServerTools.accountOf(server).first, ServerTools.accountOf(server).second,server.tags) }
    val proxy = remember(server) { ServerTools.isProxy(server) }
    var error by remember { mutableStateOf("") }
    var busy by remember { mutableStateOf(false) }
    val session = ConnectionController.session
    val active = session.server?.id == server.id
    ToolDialog("Edit server", close) {
        listOf("Name", "Host", "Port", "Server name (SNI)", "TLS fingerprint", "Notes").forEachIndexed { index, text ->
            if (index !in 3..4 || server.outboundJson.contains("tlsSettings") || server.outboundJson.contains("realitySettings")) {
                Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                    Hint(text)
                    InputField(values[index], { values[index] = it }, text, singleLine = index != 5)

                }
            }
        }
        Hint("Tags")
        InputField(values[8],{values[8]=it.take(256)},"Separate tags with spaces")
        if (proxy) listOf("Username", "Password").forEachIndexed { index, text ->
            Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                Hint(text)
                InputField(values[6 + index], { values[6 + index] = it }, text, secret = index == 1)
            }
        }
        val invalid = when {
            values[0].isBlank() -> "Enter a server name."
            values[1].isBlank() || values[1].any(Char::isWhitespace) -> "Enter a valid host."
            (values[2].toIntOrNull() ?: 0) !in 1..65535 -> "Use a port from 1 to 65535."
            else -> null
        }
        if (invalid != null) Hint(invalid, LocalPalette.current.danger)
        else if (error.isNotEmpty()) Hint(error, LocalPalette.current.danger)
        ActionButton(if (active && session.phase == Phase.Connected) "Save and reconnect" else "Save changes",
            Modifier.fillMaxWidth(), primary = true, enabled = !busy && !session.busy && invalid == null) {
            busy = true
            scope.launch {
                try {
                    state.updateServer(ServerEdit(server.id, values[0], values[5], values[1],
                        values[2].toIntOrNull() ?: 0, values[3], values[4],
                        values[6].takeIf { proxy }, values[7].takeIf { proxy },values[8]))
                    val updated = state.servers.first { it.id == server.id }
                    val current = ConnectionController.session
                    if (current.server?.id == server.id) {
                        if (current.phase == Phase.Paused) ConnectionController.selectPaused(context, updated)
                        if (current.phase == Phase.Connected) ConnectionController.connect(context, updated, state.settings.mode)
                    }
                    close()
                } catch (e: Exception) { error = e.message ?: "Could not save changes" }
                finally { busy = false }
            }
        }
    }
}

@Composable
internal fun BudgetDialog(state: AppState, server: ServerConfig, close: () -> Unit) {
    var b by remember { mutableStateOf(state.features.budgets()[server.id]?.copy()) }
    var limit by remember { mutableStateOf((b?.let { it.limitBytes / 1048576 } ?: 100).toString()) }
    var enabled by remember { mutableStateOf(b?.enabled ?: true) }
    var reset by remember { mutableStateOf(false) }
    ToolDialog("Data budget", close) {
        Hint(server.name, translate = false)
        b?.let { BudgetBar(it) }
        if (state.settings.ultraLowUsage) Hint("Tracking and enforcement are paused in Ultra Low Usage.", LocalPalette.current.danger)
        Hint("Limit in MB")
        InputField(limit, { limit = it.filter(Char::isDigit).take(10) }, "100")
        ToggleRow("Enforce budget", "Warn at 80% and disconnect at 100%. Usage accumulates until reset.", enabled, false) { enabled = it }
        val mb = limit.toLongOrNull() ?: 0
        ActionButton("Save budget", Modifier.fillMaxWidth(), primary = true, enabled = mb in 1..1_000_000_000L) {
            state.features.setBudget(server.id, mb, enabled); close()
        }
        if (b != null) ActionButton(if (reset) "Confirm reset" else "Reset usage", Modifier.fillMaxWidth()) {
            if (reset) {
                state.features.resetBudget(server.id)
                b = state.features.budgets()[server.id]?.copy()
                reset = false
            } else reset = true
        }
    }
}

@Composable
private fun ShareDialog(server: ServerConfig, close: () -> Unit) {
    var copied by remember { mutableStateOf(false) }
    val clipboard = LocalClipboardManager.current
    val link = remember(server) { ServerTools.exportShareLink(server) }
    var code by remember { mutableStateOf<Bitmap?>(null) }
    var ready by remember { mutableStateOf(false) }
    LaunchedEffect(link) {
        code = withContext(Dispatchers.Default) {
            runCatching {
                val matrix = QRCodeWriter().encode(link, BarcodeFormat.QR_CODE, 768, 768,
                    mapOf(EncodeHintType.CHARACTER_SET to "UTF-8"))
                val w = matrix.width
                val pixels = IntArray(w*w) { if (matrix[it%w, it/w]) android.graphics.Color.BLACK else android.graphics.Color.WHITE }
                Bitmap.createBitmap(pixels, w, w, Bitmap.Config.ARGB_8888)
            }.getOrNull()
        }
        ready = true
    }
    ToolDialog("Share server", close) {
        Hint("${server.name} · Anyone with the code or link can use this configuration.")
        val qr = code
        if (qr != null) Image(qr.asImageBitmap(), "Server QR code", Modifier.fillMaxWidth().aspectRatio(1f), filterQuality = FilterQuality.None)
        else Hint(if (ready) "This configuration is too long for a QR code." else "Preparing code…")
        ActionButton(if (copied) "Configuration copied" else "Copy link", Modifier.fillMaxWidth(), icon = if (copied) androidx.compose.material.icons.Icons.Filled.Check else null, primary = true) {
            clipboard.setText(AnnotatedString(link))
            copied = true
        }
    }
}
