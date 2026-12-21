package ir.kasra.kasrang.ui

import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.ContentPaste
import androidx.compose.material.icons.filled.Description
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import ir.kasra.kasrang.core.AppState
import ir.kasra.kasrang.core.Parser
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

@Composable
fun ImportDialog(
    state: AppState,
    initialText: String = "",
    onDismiss: () -> Unit,
    onMessage: (String) -> Unit,
) {
    val p = LocalPalette.current
    val context = LocalContext.current
    val clipboard = LocalClipboardManager.current
    val scope = rememberCoroutineScope()
    var text by remember { mutableStateOf(initialText) }
    var subUrl by remember { mutableStateOf("") }
    var group by remember { mutableStateOf("") }
    var busy by remember { mutableStateOf(false) }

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


    Dialog(onDismissRequest = onDismiss) {
        Column(
            Modifier.fillMaxWidth()
                .glass(p, RoundedCornerShape(32.dp))
                .background(if (p.dark) Color(0xFF0B0F14).copy(alpha = 0.72f) else Color.White.copy(alpha = 0.55f), RoundedCornerShape(32.dp))
                .verticalScroll(rememberScrollState())
                .padding(22.dp)
        ) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(t("import_servers"), color = p.text, fontSize = 23.sp,
                    fontWeight = FontWeight.Bold, letterSpacing = (-0.5).sp, modifier = Modifier.weight(1f))
                Icon(Icons.Filled.Close, null, tint = p.muted,
                    modifier = Modifier.size(26.dp).clickable { onDismiss() })
            }
            Spacer(Modifier.height(12.dp))
            Text(t("import_desc"), color = p.muted, fontSize = 13.5.sp, lineHeight = 19.sp)
            Spacer(Modifier.height(16.dp))
            GlassField(
                text, { text = it }, "Paste links, a subscription, Clash YAML or JSON…",
                mono = true, singleLine = false,
                modifier = Modifier.heightIn(min = 110.dp, max = 200.dp),
            )
            Parser.detectHint(text)?.let { hint ->
                Spacer(Modifier.height(10.dp))
                Text(hint, color = p.accent, fontSize = 13.sp, fontWeight = FontWeight.SemiBold)
            }
            Spacer(Modifier.height(16.dp))
            Row {
                SmallButton(Icons.Filled.ContentPaste, t("paste")) {
                    clipboard.getText()?.text?.let { text = it }
                }
                Spacer(Modifier.size(12.dp))
                SmallButton(Icons.Filled.Description, t("open_file")) {
                    fileLauncher.launch(arrayOf("*/*"))
                }
            }
            Spacer(Modifier.height(16.dp))
            GlassField(subUrl, { subUrl = it }, t("sub_url_hint"), mono = true)
            Spacer(Modifier.height(12.dp))
            GlassField(group, { group = it }, t("group_hint"))
            Spacer(Modifier.height(20.dp))
            Box(
                Modifier.fillMaxWidth().glass(p, RoundedCornerShape(50), tint = p.accent)
                    .background(
                        androidx.compose.ui.graphics.Brush.verticalGradient(
                            listOf(p.accent.copy(alpha = 0.98f), p.accent.copy(alpha = 0.80f))
                        ), RoundedCornerShape(50))
                    .clickable(enabled = !busy) {
                        busy = true
                        scope.launch {
                            val (count, err) = state.import(text, subUrl, group)
                            busy = false
                            if (err != null) onMessage(err)
                            else {
                                onMessage("Imported $count server(s)")
                                onDismiss()
                            }
                        }
                    }
                    .padding(vertical = 18.dp),
                contentAlignment = Alignment.Center
            ) {
                if (busy) CircularProgressIndicator(
                    color = p.onAccent, modifier = Modifier.size(24.dp))
                else Text(t("import"), color = p.onAccent,
                    fontSize = 16.sp, fontWeight = FontWeight.Bold)
            }
        }
    }
}

@Composable
private fun SmallButton(
    icon: androidx.compose.ui.graphics.vector.ImageVector,
    label: String,
    onClick: () -> Unit,
) {
    val p = LocalPalette.current
    Box(
        Modifier.glass(p, RoundedCornerShape(50))
            .clickable { onClick() }
            .padding(horizontal = 18.dp, vertical = 12.dp)
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Icon(icon, null, tint = p.text, modifier = Modifier.size(18.dp))
            Spacer(Modifier.size(8.dp))
            Text(label, color = p.text, fontSize = 14.5.sp, fontWeight = FontWeight.SemiBold)
        }
    }
}
