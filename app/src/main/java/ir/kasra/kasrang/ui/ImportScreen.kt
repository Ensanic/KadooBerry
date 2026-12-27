package ir.kasra.kasrang.ui

import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.ContentPaste
import androidx.compose.material.icons.filled.Description
import androidx.compose.material.icons.filled.QrCodeScanner
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.activity.compose.BackHandler
import ir.kasra.kasrang.core.AppState
import ir.kasra.kasrang.core.Parser
import ir.kasra.kasrang.core.Seal
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

private val PROXY_TYPES = listOf("socks5", "http", "https")

@Composable
fun ImportScreen(
    state: AppState,
    initialText: String = "",
    onDismiss: () -> Unit,
    onMessage: (String) -> Unit,
) {
    val p = LocalPalette.current
    val context = LocalContext.current
    val clipboard = LocalClipboardManager.current
    val scope = rememberCoroutineScope()
    var text by remember(initialText) { mutableStateOf(initialText) }
    var subUrl by remember { mutableStateOf("") }
    var group by remember { mutableStateOf("") }
    var manual by remember { mutableStateOf(false) }
    var proxyType by remember { mutableStateOf(0) }
    var proxyName by remember { mutableStateOf("") }
    var proxyHost by remember { mutableStateOf("") }
    var proxyPort by remember { mutableStateOf("") }
    var proxyUser by remember { mutableStateOf("") }
    var proxyPass by remember { mutableStateOf("") }
    var sealPass by remember { mutableStateOf("") }
    var showSeal by remember { mutableStateOf(false) }
    var busy by remember { mutableStateOf(false) }
    var scanning by rememberSaveable { mutableStateOf(false) }
    val sealPreview = remember(text) {
        if (Seal.isSealed(text)) runCatching { Seal.peek(text) }.getOrNull() else null
    }

    fun submit(source: String, url: String) {
        busy = true
        scope.launch {
            val (count, err) = state.import(source, url, group, sealPass.ifBlank { null })
            busy = false
            if (err != null) onMessage(if (err == "PASSWORD_REQUIRED") "Enter the password for this protected link." else err)
            else {
                onMessage("Imported $count server(s)")
                onDismiss()
            }
        }
    }

    if (showSeal) {
        SealDialog(onDismiss = { showSeal = false }, onMessage = onMessage)
    }

    if (scanning) {
        QrScanner(onClose = { scanning = false }) { code ->
            scanning = false
            manual = false
            text = code
            subUrl = ""
            // Unknown content stays in the field for the user to check.
            if (Parser.detectHint(code) != null) submit(code, "")
            else onMessage("This QR code is not a supported configuration")
        }
        return
    }

    val fileLauncher = rememberLauncherForActivityResult(
        ActivityResultContracts.OpenDocument()
    ) { uri: Uri? ->
        if (uri != null) {
            scope.launch {
                val content = withContext(Dispatchers.IO) {
                    runCatching {
                        context.contentResolver.openInputStream(uri)?.bufferedReader()?.readText()
                    }.getOrNull()
                }
                if (content != null) text = content else onMessage("Could not read that file")
            }
        }
    }

    BackHandler(onBack = onDismiss)
    Column(
        Modifier.fillMaxWidth()
            .verticalScroll(rememberScrollState())
            .padding(22.dp)
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text(t("import_servers"), color = p.text, fontSize = 23.sp,
                fontWeight = FontWeight.Bold, letterSpacing = (-0.5).sp, modifier = Modifier.weight(1f))
            ToolbarButton(Icons.Filled.Close, "Close", onClick = onDismiss)
        }
        Spacer(Modifier.height(12.dp))
        Text(t("import_desc"), color = p.muted, fontSize = 13.5.sp, lineHeight = 19.sp)
        Spacer(Modifier.height(16.dp))
        SegmentedControl(listOf(t("import_links"), t("import_proxy")), if (manual) 1 else 0) { manual = it == 1 }
        Spacer(Modifier.height(16.dp))
        if (manual) {
            SegmentedControl(PROXY_TYPES.map { it.uppercase() }, proxyType) { proxyType = it }
            Spacer(Modifier.height(12.dp))
            InputField(proxyName, { proxyName = it.take(128) }, t("proxy_name"))
            Spacer(Modifier.height(12.dp))
            Row {
                InputField(proxyHost, { proxyHost = it }, t("proxy_host"), Modifier.weight(2f), mono = true)
                Spacer(Modifier.size(12.dp))
                InputField(proxyPort, { proxyPort = it.filter(Char::isDigit).take(5) }, t("proxy_port"),
                    Modifier.weight(1f), mono = true, numeric = true)
            }
            Spacer(Modifier.height(12.dp))
            InputField(proxyUser, { proxyUser = it }, t("proxy_user"))
            Spacer(Modifier.height(12.dp))
            InputField(proxyPass, { proxyPass = it }, t("proxy_pass"), secret = true)
            Spacer(Modifier.height(10.dp))
            Text(t("proxy_note_${PROXY_TYPES[proxyType]}"), color = p.muted, fontSize = 13.sp, lineHeight = 18.sp)
        } else {
            ActionButton("Scan QR code", Modifier.fillMaxWidth(), Icons.Filled.QrCodeScanner, enabled = !busy) {
                scanning = true
            }
            Spacer(Modifier.height(16.dp))
            InputField(
                text, { text = it }, "Server links, kadooberry://, YAML or JSON",
                mono = true, singleLine = false,
                modifier = Modifier.heightIn(min = 110.dp, max = 200.dp),
            )
            if (sealPreview != null) {
                Spacer(Modifier.height(10.dp))
                val label = if (sealPreview.provider.isNotBlank()) "🔒 ${sealPreview.provider}" else "🔒 Protected link"
                Text(label, color = p.accent, fontSize = 13.sp, fontWeight = FontWeight.SemiBold, translate = false)
                if (sealPreview.mode == "pass") {
                    Spacer(Modifier.height(10.dp))
                    InputField(sealPass, { sealPass = it }, "Link password", secret = true)
                }
            } else {
                remember(text) { Parser.detectHint(text) }?.let { hint ->
                    Spacer(Modifier.height(10.dp))
                    Text(hint, color = p.accent, fontSize = 13.sp, fontWeight = FontWeight.SemiBold)
                }
            }
            Spacer(Modifier.height(16.dp))
            Row {
                ActionButton(t("paste"), Modifier.weight(1f), Icons.Filled.ContentPaste) {
                    clipboard.getText()?.text?.let { text = it }
                }
                Spacer(Modifier.size(12.dp))
                ActionButton(t("open_file"), Modifier.weight(1f), Icons.Filled.Description) {
                    fileLauncher.launch(arrayOf("*/*"))
                }
            }
            Spacer(Modifier.height(12.dp))
            ActionButton("Protected link (kadooberry://)", Modifier.fillMaxWidth()) {
                showSeal = true
            }
            Spacer(Modifier.height(16.dp))
            InputField(subUrl, { subUrl = it }, t("sub_url_hint"), mono = true)
        }
        Spacer(Modifier.height(12.dp))
        InputField(group, { group = it }, t("group_hint"))
        Spacer(Modifier.height(20.dp))
        ActionButton(
            if (busy) "Importing…" else t("import"), Modifier.fillMaxWidth(),
            primary = true, enabled = !busy,
        ) {
            val source = if (!manual) text else runCatching {
                Parser.proxyLink(PROXY_TYPES[proxyType], proxyName, proxyHost, proxyPort.toIntOrNull() ?: 0, proxyUser, proxyPass)
            }.getOrElse { onMessage(it.message ?: "Check the proxy address"); return@ActionButton }
            submit(source, if (manual) "" else subUrl)
        }
    }
}
