package ir.kasra.kasrang.ui

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Delete
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import ir.kasra.kasrang.KasraApp
import ir.kasra.kasrang.core.*
import ir.kasra.kasrang.data.Settings
import kotlinx.coroutines.delay
import java.text.DateFormat
import java.util.Date

@Composable
internal fun RuleLabel(label: String, tint: Color) {
    Text(label, Modifier.background(tint.copy(alpha = .1f), RoundedCornerShape(10.dp))
        .padding(horizontal = 8.dp, vertical = 6.dp), color = tint, style = KasraTypography.labelMedium)
}

@Composable
internal fun RouteDialog(settings: Settings, close: () -> Unit) {
    val p = LocalPalette.current
    var target by remember { mutableStateOf("") }
    var result by remember { mutableStateOf<RouteSimulation?>(null) }
    var error by remember { mutableStateOf(false) }
    ToolDialog("Test a route", close) {
        Hint("Preview saved IP and domain rules offline. App rules, DNS lookups, country and bundled ad lists are excluded.")
        InputField(target, { target = it; result = null; error = false }, "Domain or IP address")
        ActionButton("Test route", Modifier.fillMaxWidth(), primary = true, enabled = target.isNotBlank()) {
            val value = target.trim().removePrefix("https://").removePrefix("http://").substringBefore('/')
            error = IpRules.network(value) == null && RoutePreset.domain(value) == null && value != "localhost"
            if (!error) result = RouteSimulator.simulate(value, settings)
        }
        if (error) Hint("Enter a domain or IP address.", p.danger)
        result?.let { route ->
            when (route.action) {
                "direct" -> RuleLabel("Direct", p.success)
                "block" -> RuleLabel("Blocked", p.danger)
                else -> RuleLabel("VPN", p.accent)
            }
            Text(route.matchedRule, color = p.text, style = KasraTypography.titleMedium)
            Hint(route.reason)
        }
    }
}

@Composable
internal fun HealthDetails(h: ServerHealthSummary) {
    val p = LocalPalette.current
    fun ms(n: Long?) = n?.let { "$it ms" } ?: "—"
    val measured = h.attempts > 0 || h.samples.isNotEmpty()
    Row(verticalAlignment = Alignment.CenterVertically) {
        Text(h.serverName, Modifier.weight(1f), color = p.text, style = KasraTypography.titleMedium, translate = false)
        if (measured) RuleLabel("${h.reliabilityScore}/100", p.accent)
    }
    if (h.samples.isNotEmpty()) Canvas(Modifier.fillMaxWidth().padding(vertical = 10.dp).height(36.dp)) {
        val step = size.width / 30
        h.samples.forEachIndexed { index, sample ->
            val x = step * (index + .5f)
            val fraction = (sample.ms?.toFloat() ?: 0f) / maxOf(1L, h.maxMs ?: 1L)
            drawLine(if (sample.ok) p.success else p.danger, Offset(x, size.height),
                Offset(x, if (sample.ok) size.height * (1f - fraction.coerceIn(.08f,1f)) else 0f),
                step * .64f)
        }
    }
    Spacer(Modifier.height(6.dp))
    if (measured) {
        Hint("Average ${ms(h.avgMs)} · Jitter ${ms(h.jitterMs)}")
        Hint("Min ${ms(h.minMs)} · Max ${ms(h.maxMs)}")
        if (h.samples.isNotEmpty()) Hint("Missed probes · ${h.samples.count { !it.ok } * 100 / h.samples.size}%")
        if (h.attempts > 0) Hint("${h.successes} of ${h.attempts} connections succeeded · ${h.successRate}%")
    } else Hint("Connect or run a latency test to start.")
}

@Composable
internal fun ActivityScreen(onMessage: (String) -> Unit, onBack: () -> Unit) {
    val state = (LocalContext.current.applicationContext as KasraApp).state
    val p = LocalPalette.current
    var tab by remember { mutableIntStateOf(0) }
    var clear by remember { mutableStateOf(false) }
    var events by remember { mutableStateOf(state.features.timeline.list(200)) }
    var health by remember { mutableStateOf(emptyList<ServerHealthSummary>()) }
    val time = remember { DateFormat.getTimeInstance(DateFormat.MEDIUM) }
    LaunchedEffect(tab) {
        if (tab == 1) health = state.features.serverHealth(state.servers)
        while (tab == 0) {
            events = state.features.timeline.list(200)
            delay(2000)
        }
    }
    if (clear) ToolDialog(if (tab == 0) "Clear timeline?" else "Clear all measurements?", { clear = false }) {
        ActionButton("Clear", Modifier.fillMaxWidth()) {
            if (tab == 0) { state.features.timeline.clear(); events = emptyList() }
            else { state.features.clearHealth(); health = state.features.serverHealth(state.servers) }
            clear = false
        }
    }
    Column(Modifier.fillMaxSize().padding(top = 18.dp)) {
        ScreenTitle("Activity", onBack = onBack) {
            if (tab != 2) ToolbarButton(Icons.Filled.Delete, "Clear history") { clear = true }
        }
        SegmentedControl(listOf("Timeline", "Health", "Log"), tab, Modifier.padding(16.dp)) { tab = it }
        if (tab == 2) LogScreen(onMessage)
        else LazyColumn(Modifier.fillMaxSize(), verticalArrangement = Arrangement.spacedBy(10.dp), contentPadding = PaddingValues(bottom = 16.dp)) {
            if (tab == 1) {
                if (health.isEmpty()) item { Card { Hint("Add a server to measure its health.") } }
                items(health, key = { it.serverId }) { h -> Card { HealthDetails(h) } }
            } else {
                if (events.isEmpty()) item { Card { Hint("Connection events will appear here.") } }
                items(events, key = { it.id }) { event ->
                    val color = when (event.kind) {
                        "connected", "resumed" -> p.success
                        "error", "budget_limit", "budget_warn" -> p.danger
                        else -> p.accent
                    }
                    Row(Modifier.fillMaxWidth().padding(horizontal = 20.dp, vertical = 8.dp),
                        horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                        Text(time.format(Date(event.tsMs)), style = KasraTypography.bodySmall, color = p.muted)
                        Box(Modifier.padding(top = 5.dp).size(9.dp).background(color, RoundedCornerShape(9.dp)))
                        Column(Modifier.weight(1f)) {
                            Text(listOf(event.kind.replace('_', ' ').replaceFirstChar { it.uppercase() }, event.serverName)
                                .filter { it.isNotBlank() }.joinToString(" · "), style = KasraTypography.titleMedium, color = p.text)
                            Hint(event.detail)
                        }
                    }
                }
            }
        }
    }
}
