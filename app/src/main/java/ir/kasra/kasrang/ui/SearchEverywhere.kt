package ir.kasra.kasrang.ui

import androidx.compose.runtime.*
import ir.kasra.kasrang.core.AppState
import ir.kasra.kasrang.core.Language

@Composable
internal fun SearchEverywhere(state: AppState, dismiss: () -> Unit, open: (String, String?) -> Unit) {
    var query by remember { mutableStateOf("") }
    val words = query.trim().split(' ').filter(String::isNotBlank)
    fun matches(text: String) = words.all { text.contains(it, ignoreCase = true) }
    val groups = listOf("Appearance", "Start & stop", "Connection protection", "Data & automation",
        "Android controls", "Proxy access", "DNS & network", "Latency tests", "Backups & security")
    ToolDialog("Search everywhere", dismiss) {
        InputField(query, { query = it }, "Servers, settings and tools")
        val tools = listOf("Servers", "Settings", "DNS", "Split", "Activity", "About", "Import")
        tools.forEach { key ->
            val title = if (key == "Split") "Split tunneling" else key
            if (matches("$title ${Language.tr(title)}")) ActionButton(title) {
                open(key, if (key == "Servers" || key == "Settings") "" else null)
            }
        }
        if (words.isNotEmpty()) {
            groups.filter { matches("$it ${Language.tr(it)}") }.forEach { title ->
                ActionButton(title) { open("Settings", title) }
            }
            val results = state.servers.asSequence().filter {
                val tagText = it.tags.split(" ").filter(String::isNotBlank).joinToString(" ") { t -> "#$t" }
                matches("${it.name} ${it.protocol} ${it.group} ${it.notes} ${it.tags} $tagText ${it.address}")
            }.take(8).toList()
            if (results.isNotEmpty()) Hint("Servers")
            results.forEach { server ->
                androidx.compose.material3.TextButton(onClick = { open("Servers", server.name) }) {
                    Text(server.name, translate = false, maxLines = 1)
                }
            }
            ActionButton("Search settings") { open("Settings", "?" + query.trim()) }
        }
    }
}
