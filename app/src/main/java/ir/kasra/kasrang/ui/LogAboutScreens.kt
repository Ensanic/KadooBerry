package ir.kasra.kasrang.ui

import android.content.Intent
import android.net.Uri
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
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
import androidx.compose.runtime.Composable
import kotlinx.coroutines.delay
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import ir.kasra.kasrang.core.CoreManager
import ir.kasra.kasrang.core.LogBus
import ir.kasra.kasrang.core.LogEntry
import ir.kasra.kasrang.core.LogLevel
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

@Composable
fun LogScreen(onMessage: (String) -> Unit) {
    val p = LocalPalette.current
    val clipboard = LocalClipboardManager.current
    val listState = rememberLazyListState()
    // From everything down to errors only.
    val limits = listOf(LogLevel.DEBUG, LogLevel.INFO, LogLevel.WARNING, LogLevel.ERROR)
    var limit by rememberSaveable { mutableIntStateOf(0) }
    var app by rememberSaveable { mutableStateOf(true) }
    var core by rememberSaveable { mutableStateOf(true) }
    var query by rememberSaveable { mutableStateOf("") }
    // Conflate bursts from detailed logs while this screen is visible.
    val all by produceState(initialValue = emptyList<LogEntry>()) {
        LogBus.changes.collect {
            value = LogBus.snapshot()
            delay(150)
        }
    }
    val lines = remember(all, limit, app, core, query) {
        all.filter {
            it.level <= limits[limit] && (if (it.fromCore) core else app) && it.text.contains(query.trim(), ignoreCase = true)
        }
    }
    // The list still shows its previous length here, so this tells whether its end was visible.
    val follow = !listState.canScrollForward
    LaunchedEffect(lines) {
        if (follow && lines.isNotEmpty()) listState.requestScrollToItem(lines.lastIndex)
    }
    Column(Modifier.fillMaxSize()) {
        Row(Modifier.fillMaxWidth().padding(horizontal = 16.dp), verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Chip("KadooBerry", app) { app = !app }
            Chip("Xray", core) { core = !core }
            Spacer(Modifier.weight(1f))
            ToolbarButton(Icons.Filled.ContentCopy, t("copy")) {
                clipboard.setText(AnnotatedString(lines.joinToString("\n")))
                onMessage("Log copied")
            }
            ToolbarButton(Icons.Filled.Delete, t("clear")) { LogBus.clear() }
        }
        SegmentedControl(listOf("All", "Info", "Warnings", "Errors"), limit,
            Modifier.padding(horizontal = 16.dp, vertical = 8.dp)) { limit = it }
        SearchField(query, { query = it }, "Search the log")
        Box(
            Modifier.padding(horizontal = 16.dp, vertical = 12.dp).fillMaxWidth().weight(1f)
                .panel(p, Corners.card).padding(16.dp),
        ) {
            if (lines.isEmpty()) Text(if (all.isEmpty()) "No log entries yet" else "No entries match these filters", color = p.muted)
            LazyColumn(state = listState, modifier = Modifier.fillMaxSize()) {
                items(lines) { line ->
                    val tint = when (line.level) {
                        LogLevel.ERROR -> p.danger
                        LogLevel.WARNING -> p.warning
                        LogLevel.INFO -> p.accent
                        LogLevel.DEBUG -> p.muted
                    }
                    Text(buildAnnotatedString {
                        withStyle(SpanStyle(color = p.muted)) { append(line.time) }
                        withStyle(SpanStyle(color = tint)) { append(" ${line.level.id} ") }
                        append(line.text)
                    }, color = p.text, fontSize = 12.sp, fontFamily = JetBrainsMono, lineHeight = 18.sp,
                        textAlign = TextAlign.Left)
                }
            }
        }
    }
}

@Composable
fun AboutScreen(onMessage: (String) -> Unit, onBack: () -> Unit, downloading: Boolean,
                install: (ir.kasra.kasrang.core.UpdateInfo) -> Unit) {
    val p = LocalPalette.current
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var checking by remember { mutableStateOf(false) }

    val coreVersion by produceState("…") {
        value = withContext(Dispatchers.IO) { CoreManager.coreVersion() }
    }
    val state = (context.applicationContext as ir.kasra.kasrang.KasraApp).state
    var update by remember { mutableStateOf<ir.kasra.kasrang.core.UpdateInfo?>(null) }
    fun checkChannel(beta: Boolean) {
        if (checking) return
        checking = true
        scope.launch {
            try {
                update = ir.kasra.kasrang.core.ServerTools.checkUpdate(
                    context, ir.kasra.kasrang.BuildConfig.VERSION_NAME, beta)
            } catch (_: Exception) {
                onMessage(if (beta) "No verified beta found. Check your connection and try again."
                    else "Could not read GitHub Releases. Check connection and repository access.")
            } finally { checking = false }
        }
    }
    update?.let { info ->
        ToolDialog(if (info.updateAvailable) "Version ${info.latestVersion} available" else "Up to date", { update = null }) {
            Hint("Installed version ${info.currentVersion}")
            if ("-beta." in info.latestVersion) Hint("Test release. Back up before installing. Automatic checks stay on stable.")
            if (info.notes.isNotBlank()) ReleaseNotes(info.notes)
            if (info.updateAvailable && info.apkDigest != null) {
                ActionButton(if (downloading) "Downloading…" else "Update", primary = true, enabled = !downloading) {
                    update = null
                    install(info)
                }
            }
            ActionButton("Open release") {
                runCatching { context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(info.releaseUrl))) }
                    .onFailure { onMessage("Could not open release") }
            }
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
                    BrandMark(60.dp)
                }
                Spacer(Modifier.height(16.dp))
                Text("Kasra Borjloo", color = p.text, translate = false, fontSize = 26.sp, fontWeight = FontWeight.Bold, letterSpacing = (-0.6).sp)
                Spacer(Modifier.height(4.dp))
                Text("${t("developer")} · Kasra-Borjloo", color = p.muted, fontSize = 14.sp)
                Spacer(Modifier.height(16.dp))
                Row(verticalAlignment = Alignment.CenterVertically) {
                    androidx.compose.foundation.Image(
                        androidx.compose.ui.res.painterResource(ir.kasra.kasrang.R.drawable.ensanic), null, Modifier.size(34.dp))
                    Spacer(Modifier.width(10.dp))
                    Text("ENSANIC", color = p.text, translate = false, fontSize = 26.sp, fontWeight = FontWeight.Bold)
                }
                Spacer(Modifier.height(4.dp))
                Text(t("developer"), color = p.muted, fontSize = 14.sp)
                Spacer(Modifier.height(20.dp))
                Column {
                    ActionButton(t("open_github"), Modifier.fillMaxWidth(), Icons.Filled.Link) {
                        context.startActivity(
                            Intent(Intent.ACTION_VIEW, Uri.parse("https://github.com/Kasra-Borjloo/KadooBerry"))
                        )
                    }
                    Spacer(Modifier.height(10.dp))
                    ActionButton(
                        if (checking) "Checking…" else t("check_update"), Modifier.fillMaxWidth(),
                        Icons.Filled.Refresh, enabled = !checking,
                    ) {
                        checkChannel(false)
                    }
                    Spacer(Modifier.height(10.dp))
                    ActionButton("Check beta separately", Modifier.fillMaxWidth(), enabled = !checking) {
                        checkChannel(true)
                    }
                }
            }
        }
        Spacer(Modifier.height(16.dp))
        Card {
            Row(verticalAlignment = Alignment.CenterVertically) {
                BrandMark()
                Spacer(Modifier.size(12.dp))
                Text("KadooBerry", color = p.text, fontSize = 20.sp, fontWeight = FontWeight.Bold, letterSpacing = (-0.4).sp)
            }
            Spacer(Modifier.height(14.dp))
            Text("Version ${ir.kasra.kasrang.BuildConfig.VERSION_NAME}", color = p.muted, fontSize = 14.sp)
            Spacer(Modifier.height(6.dp))
            Text("Core: $coreVersion", color = p.muted, fontSize = 14.sp)
            Spacer(Modifier.height(12.dp))
            Text("Approximate cities by DB-IP.com (CC BY 4.0), December 2026. Country boundaries by Natural Earth.", color = p.muted, style = KasraTypography.bodySmall)
            Spacer(Modifier.height(14.dp))
            Text(
                "KadooBerry (GPL v3 or later) runs Xray-core (MPL 2.0) through AndroidLibXrayLite and sing-box (GPL v3) for TUIC and DoQ. Flags by Twemoji contributors, CC BY 4.0.",
                color = p.muted, fontSize = 13.5.sp, lineHeight = 20.sp
            )
        }
    }
}
