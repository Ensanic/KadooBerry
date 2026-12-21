package ir.kasra.kasrang.ui

import android.content.Intent
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.net.Uri
import androidx.compose.foundation.Image
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.ContentCopy
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.Link
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import kotlinx.coroutines.delay
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import ir.kasra.kasrang.R
import ir.kasra.kasrang.core.CoreManager
import ir.kasra.kasrang.core.LogBus
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONObject
import java.net.HttpURLConnection
import java.net.URL

@Composable
fun LogScreen(onMessage: (String) -> Unit, onBack: () -> Unit) {
    val p = LocalPalette.current
    val clipboard = LocalClipboardManager.current
    val listState = rememberLazyListState()
    // Conflate bursts from verbose logcat while this screen is visible.
    val lines by produceState(initialValue = emptyList<String>()) {
        LogBus.changes.collect {
            val follow = value.isEmpty() || !listState.canScrollForward
            value = LogBus.snapshot()
            if (follow && value.isNotEmpty()) listState.requestScrollToItem(value.lastIndex)
            delay(150)
        }
    }
    Column(Modifier.fillMaxSize().padding(top = 18.dp)) {
        ScreenTitle(t("log"), onBack = onBack) {
            ToolbarButton(Icons.Filled.ContentCopy, t("copy")) {
                clipboard.setText(AnnotatedString(LogBus.dump()))
                onMessage("Log copied")
            }
            ToolbarButton(Icons.Filled.Delete, t("clear")) { LogBus.clear() }
        }
        Spacer(Modifier.height(18.dp))
        Box(
            Modifier.padding(horizontal = 16.dp, vertical = 8.dp).fillMaxWidth().weight(1f)
                .panel(p, RoundedCornerShape(18.dp)).padding(16.dp),
        ) {
            if (lines.isEmpty()) Text("No log entries yet", color = p.muted)
            LazyColumn(state = listState, modifier = Modifier.fillMaxSize()) {
                items(lines) { line ->
                    Text(line, color = p.text, fontSize = 12.sp, fontFamily = JetBrainsMono, lineHeight = 18.sp)
                }
            }
        }
    }
}

@Composable
fun AboutScreen(onMessage: (String) -> Unit, onBack: () -> Unit) {
    val p = LocalPalette.current
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var checking by remember { mutableStateOf(false) }

    val coreVersion by produceState("…") {
        value = withContext(Dispatchers.IO) { CoreManager.coreVersion() }
    }
    val avatar by produceState<Bitmap?>(initialValue = null) {
        value = withContext(Dispatchers.IO) {
            runCatching {
                val conn = URL("https://avatars.githubusercontent.com/u/312432373?v=4")
                    .openConnection() as HttpURLConnection
                conn.connectTimeout = 10000
                conn.inputStream.use { BitmapFactory.decodeStream(it) }
            }.getOrNull()
        }
    }

    Column(
        Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(top = 18.dp, bottom = 16.dp)
    ) {
        ScreenTitle(t("about"), onBack = onBack)
        Spacer(Modifier.height(22.dp))
        Card {
            Column(
                Modifier.fillMaxWidth().padding(vertical = 10.dp),
                horizontalAlignment = Alignment.CenterHorizontally
            ) {
                Box(
                    Modifier.size(128.dp)
                        .panel(p, CircleShape, tint = p.accent)
                        .border(2.5.dp, p.accent.copy(alpha = 0.85f), CircleShape),
                    contentAlignment = Alignment.Center
                ) {
                    val bmp = avatar
                    if (bmp != null) {
                        Image(
                            bmp.asImageBitmap(), null,
                            modifier = Modifier.fillMaxSize(),
                            contentScale = ContentScale.Crop
                        )
                    } else {
                        Image(
                            painterResource(R.drawable.ic_logo), null,
                            modifier = Modifier.size(72.dp)
                        )
                    }
                }
                Spacer(Modifier.height(16.dp))
                Text("Kasra Borjloo", color = p.text, fontSize = 26.sp, fontWeight = FontWeight.Bold, letterSpacing = (-0.6).sp)
                Spacer(Modifier.height(4.dp))
                Text("${t("developer")} · Kasra-Borjloo", color = p.muted, fontSize = 14.sp)
                Spacer(Modifier.height(20.dp))
                Column {
                    ActionButton(t("open_github"), Modifier.fillMaxWidth(), Icons.Filled.Link) {
                        context.startActivity(
                            Intent(Intent.ACTION_VIEW, Uri.parse("https://github.com/Kasra-Borjloo"))
                        )
                    }
                    Spacer(Modifier.height(10.dp))
                    ActionButton(
                        if (checking) "Checking…" else t("check_update"), Modifier.fillMaxWidth(),
                        Icons.Filled.Refresh, enabled = !checking,
                    ) {
                        if (!checking) {
                            checking = true
                            scope.launch {
                                val msg = withContext(Dispatchers.IO) { checkForUpdate() }
                                checking = false
                                onMessage(msg)
                            }
                        }
                    }
                }
            }
        }
        Spacer(Modifier.height(16.dp))
        Card {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Image(painterResource(R.drawable.ic_logo), null, modifier = Modifier.size(36.dp))
                Spacer(Modifier.size(12.dp))
                Text("KasraNG", color = p.text, fontSize = 20.sp, fontWeight = FontWeight.Bold, letterSpacing = (-0.4).sp)
            }
            Spacer(Modifier.height(14.dp))
            Text("Version ${ir.kasra.kasrang.BuildConfig.VERSION_NAME}", color = p.muted, fontSize = 14.sp)
            Spacer(Modifier.height(6.dp))
            Text("Core: $coreVersion", color = p.muted, fontSize = 14.sp)
            Spacer(Modifier.height(14.dp))
            Text(
                "KasraNG runs Xray-core (MPL 2.0) through AndroidLibXrayLite.",
                color = p.muted, fontSize = 13.5.sp, lineHeight = 20.sp
            )
        }
    }
}

/** Checks GitHub releases of Kasra-Borjloo/KasraNG; handles missing repo gracefully. */
private fun checkForUpdate(): String {
    return try {
        val conn = URL("https://api.github.com/repos/Kasra-Borjloo/KasraNG/releases/latest")
            .openConnection() as HttpURLConnection
        conn.connectTimeout = 10000
        conn.readTimeout = 10000
        conn.setRequestProperty("Accept", "application/vnd.github+json")
        conn.setRequestProperty("User-Agent", "KasraNG/${ir.kasra.kasrang.BuildConfig.VERSION_NAME}")
        when (conn.responseCode) {
            200 -> {
                val body = conn.inputStream.bufferedReader().use { it.readText() }
                val tag = JSONObject(body).optString("tag_name", "")
                val latest = tag.trimStart('v')
                if (latest.isNotEmpty() && latest != "${ir.kasra.kasrang.BuildConfig.VERSION_NAME}") "Update available: $tag"
                else "KasraNG is up to date (${ir.kasra.kasrang.BuildConfig.VERSION_NAME})"
            }
            404 -> "No releases published yet"
            else -> "Update check failed (${conn.responseCode})"
        }
    } catch (e: Exception) {
        "Update check failed: ${e.message}"
    }
}
