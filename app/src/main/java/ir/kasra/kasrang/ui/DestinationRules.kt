package ir.kasra.kasrang.ui

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.selection.toggleable
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material3.Checkbox
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import ir.kasra.kasrang.core.Country
import ir.kasra.kasrang.core.IpRules
import ir.kasra.kasrang.data.Settings
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

@Composable
internal fun DestinationRules(settings: Settings) {
    val p = LocalPalette.current
    val assets = LocalContext.current.assets
    var countries by remember(assets) { mutableStateOf<List<Country>?>(null) }
    LaunchedEffect(assets) {
        countries = withContext(Dispatchers.IO) { IpRules.countries(assets) }
    }
    var query by rememberSaveable { mutableStateOf("") }
    var network by rememberSaveable { mutableStateOf("") }
    var error by rememberSaveable { mutableStateOf<String?>(null) }
    val selected = settings.directCountries
    val ranges = settings.directNetworks
    val matches = remember(countries, query) {
        val key = query.trim()
        countries.orEmpty().filter {
            it.name.contains(key, ignoreCase = true) || it.code.equals(key, ignoreCase = true)
        }
    }

    LazyColumn(
        Modifier.fillMaxSize(), contentPadding = PaddingValues(top = 18.dp, bottom = 20.dp),
    ) {
        item {
            Column(Modifier.padding(horizontal = 20.dp)) {
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    Column(Modifier.weight(1f)) {
                        Text("Bypass the VPN", style = KasraTypography.titleLarge, color = p.text)
                        Spacer(Modifier.height(4.dp))
                        Text(
                            if (settings.ipRulesEnabled)
                                "Selected destinations connect directly and can see your regular IP address. Changes apply on the next connection."
                            else "Disabled. Saved IP and country rules are paused.",
                            style = KasraTypography.bodyMedium, color = p.muted,
                        )
                    }
                    Spacer(Modifier.width(12.dp))
                    Switch(
                        checked = settings.ipRulesEnabled,
                        onCheckedChange = { settings.updateIpRulesEnabled(it) },
                    )
                }
                Spacer(Modifier.height(16.dp))
                Row(verticalAlignment = Alignment.CenterVertically) {
                    InputField(network, { network = it; error = null }, "IP address or CIDR",
                        modifier = Modifier.weight(1f), mono = true)
                    Spacer(Modifier.width(10.dp))
                    ActionButton("Add", primary = true) {
                        val value = IpRules.network(network)
                        when {
                            value == null -> error = "Enter an IPv4 or IPv6 address or range."
                            value in ranges -> error = "This range is already listed."
                            else -> {
                                settings.updateDirectNetworks(ranges + value)
                                network = ""
                                error = null
                            }
                        }
                    }
                }
                error?.let { Text(it, color = p.danger, style = KasraTypography.bodySmall) }
            }
        }
        items(ranges.sorted(), key = { it }) { range ->
            Row(
                Modifier.fillMaxWidth().padding(start = 22.dp, end = 12.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(range, modifier = Modifier.weight(1f), color = p.text,
                    fontFamily = JetBrainsMono, style = KasraTypography.bodyMedium)
                ToolbarButton(Icons.Rounded.Close, "Remove $range") {
                    settings.updateDirectNetworks(settings.directNetworks - range)
                }
            }
        }
        item {
            SectionLabel("Countries and territories (${selected.size} selected)")
            SearchField(query, { query = it }, "Search by country or code")
            Text(
                "Offline IP data by DB-IP.com · December 2026. Locations are approximate.",
                style = KasraTypography.bodySmall, color = p.muted,
                modifier = Modifier.padding(horizontal = 20.dp, vertical = 10.dp),
            )
            if (matches.isEmpty()) Text(
                if (countries == null) "Loading countries…" else "No countries found",
                color = p.muted, modifier = Modifier.padding(20.dp),
            )
        }
        items(matches, key = { it.code }) { country ->
            val checked = country.code in selected
            Row(
                Modifier.fillMaxWidth()
                    .toggleable(checked, role = Role.Checkbox) {
                        val current = settings.directCountries
                        settings.updateDirectCountries(if (it) current + country.code else current - country.code)
                    }.padding(horizontal = 20.dp, vertical = 13.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Flag(country.code, Modifier.width(40.dp).height(30.dp)) {
                    Text(country.code, color = p.accent, modifier = Modifier.width(40.dp), style = KasraTypography.labelLarge)
                }
                Spacer(Modifier.width(6.dp))
                Column(Modifier.weight(1f)) {
                    Text(country.name, color = p.text, style = KasraTypography.titleMedium)
                    Text("%,d ranges".format(country.prefixes), color = p.muted,
                        style = KasraTypography.bodySmall)
                }
                Checkbox(checked, onCheckedChange = null)
            }
            Hairline(Modifier.padding(start = 60.dp))
        }
    }
}
