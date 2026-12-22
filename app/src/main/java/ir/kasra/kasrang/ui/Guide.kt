package ir.kasra.kasrang.ui

import androidx.compose.foundation.layout.*
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp

@Composable
internal fun QuickGuide(step: Int, go: (Int) -> Unit) {
    val p = LocalPalette.current
    val tips = listOf(
        "Use + to import a server link or a subscription. You can do this later.",
        "Test your servers here. Find fastest selects the quickest reply.",
        "Choose which apps and destinations use the tunnel. Leave the defaults to start.",
        "Tap Connect when ready. Use Customize home to move or hide cards."
    )
    Column(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 4.dp)
        .panel(p, Corners.card, p.accent).padding(horizontal = 12.dp, vertical = 6.dp)) {
        Text(tips[step], color = p.text, style = KasraTypography.bodyMedium)
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            Text("${step + 1} / ${tips.size}", Modifier.weight(1f), color = p.accent)
            TextButton(onClick = { go(-1) }) { Text("Skip", color = p.muted) }
            if (step > 0) TextButton(onClick = { go(step - 1) }) { Text("Back", color = p.accent) }
            ActionButton(if (step == tips.lastIndex) "Done" else "Next", primary = true) {
                go(if (step == tips.lastIndex) -1 else step + 1)
            }
        }
    }
}
