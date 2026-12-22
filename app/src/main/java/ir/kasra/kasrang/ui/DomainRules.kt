package ir.kasra.kasrang.ui

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material3.AlertDialog
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.unit.dp
import ir.kasra.kasrang.core.IpRules
import ir.kasra.kasrang.core.RoutePreset
import ir.kasra.kasrang.data.Settings
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

@Composable
internal fun DomainRules(s: Settings) {
    val p = LocalPalette.current
    val clipboard = LocalClipboardManager.current
    val assets = LocalContext.current.assets
    val scope = rememberCoroutineScope()
    var input by rememberSaveable { mutableStateOf("") }
    var block by rememberSaveable { mutableStateOf(false) }
    var hint by remember { mutableStateOf("") }
    var pending by remember { mutableStateOf<RoutePreset?>(null) }
    val rules = RoutePreset.from(s)
    val entries = if (block) rules.blocked else rules.direct
    LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(20.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp)) {
        item {
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                Column(Modifier.weight(1f)) {
                    SettingTitle("Domain routing", style = KasraTypography.titleLarge)
                    Spacer(Modifier.height(4.dp))
                    Text(
                        if (s.domainRulesEnabled)
                            "Includes subdomains when the hostname is visible. Blocking takes priority. Direct traffic exposes your regular IP. Reconnect to apply."
                        else "Disabled. Saved domain rules are paused.",
                        style = KasraTypography.bodyMedium, color = p.muted,
                    )
                }
                Spacer(Modifier.width(12.dp))
                KasraSwitch(s.domainRulesEnabled) { s.updateDomainRulesEnabled(it) }
            }
        }
        if (s.domainRulesEnabled) item {
            ToggleRow("Block ads and trackers", "Use the bundled domain list. Reconnect to apply.", s.blockAds, false) {
                s.updateBlockAds(it)
            }
        }
        item { SegmentedControl(listOf("Direct", "Block"), if (block) 1 else 0) { block = it == 1 } }
        item {
            val services = remember { assets.open("i18n/services.json").bufferedReader().use { org.json.JSONObject(it.readText()) } }
            var selection by remember { mutableStateOf("") }
            ActionButton("Service rules") { selection = services.keys().next() }
            if (selection.isNotEmpty()) ToolDialog("Service rules", { selection = "" }) {
                val list = services.getJSONArray(selection)
                val domains = List(list.length()) { list.getString(it) }.toSet()
                androidx.compose.foundation.lazy.LazyRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    items(services.keys().asSequence().toList()) { key -> Chip(key, key == selection) { selection = key } }
                }
                Hint(domains.joinToString(" · "), translate = false)
                Hint("Direct traffic exposes your regular IP. Reconnect to apply.")
                listOf("Direct", "Block", "Remove rules").forEach { action ->
                    ActionButton(action, Modifier.fillMaxWidth()) {
                        s.applyPreset(rules.copy(
                            direct = if (action == "Direct") rules.direct + domains else rules.direct - domains,
                            blocked = if (action == "Block") rules.blocked + domains else rules.blocked - domains))
                        selection = ""
                    }
                }
            }
        }
        item {
            Row(verticalAlignment = Alignment.CenterVertically) {
                InputField(input, { input = it; hint = "" }, "example.com", modifier = Modifier.weight(1f))
                Spacer(Modifier.width(10.dp))
                ActionButton("Add", primary = true) {
                    val domain = RoutePreset.domain(input)
                    if (domain == null) hint = "Enter a domain without a URL or wildcard."
                    else {
                        s.applyPreset(if (block) rules.copy(blocked = entries + domain, direct = rules.direct - domain)
                            else rules.copy(direct = entries + domain, blocked = rules.blocked - domain))
                        input = ""
                        hint = ""
                    }
                }
            }
        }
        item {
            Text("Routing preset", color = p.text, style = KasraTypography.titleMedium)
            Text("Transfer countries, IP ranges and domain rules between devices. Server credentials and app lists stay here.",
                color = p.muted, style = KasraTypography.bodySmall)
            Spacer(Modifier.height(8.dp))
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                ActionButton("Copy preset") {
                    val text = rules.encode()
                    if (text.length > 256000) hint = "Preset too large to copy."
                    else { clipboard.setText(AnnotatedString(text)); hint = "Preset copied" }
                }
                ActionButton("Paste preset") {
                    val text = clipboard.getText()?.text.orEmpty()
                    scope.launch {
                        pending = withContext(Dispatchers.Default) {
                            runCatching { RoutePreset.parse(text, IpRules.countries(assets).map { it.code }.toSet()) }.getOrNull()
                        }
                        if (pending == null) hint = "Invalid routing preset"
                    }
                }
            }
            if (hint.isNotEmpty()) Text(hint, color = p.accent)
        }
        items(entries.sorted(), key = { it }) { domain ->
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(domain, Modifier.weight(1f), color = if (block) p.danger else p.success, translate = false)
                ToolbarButton(Icons.Rounded.Close, "Remove $domain") {
                    s.applyPreset(if (block) rules.copy(blocked = entries - domain) else rules.copy(direct = entries - domain))
                }
            }
        }
    }
    pending?.let { preset ->
        AlertDialog(onDismissRequest = { pending = null }, title = { Text("Replace destination rules?") },
            text = { Text("${preset.countries.size} countries, ${preset.networks.size} IP ranges, ${preset.direct.size} direct and ${preset.blocked.size} blocked domains. Direct traffic can reveal your IP.") },
            confirmButton = { ActionButton("Replace") { s.applyPreset(preset); pending = null; hint = "Reconnect to apply" } },
            dismissButton = { ActionButton("Cancel") { pending = null } })
    }
}
