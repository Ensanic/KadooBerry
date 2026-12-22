package ir.kasra.kasrang.ui

import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.layout.*
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.DragHandle
import androidx.compose.material.icons.rounded.KeyboardArrowDown
import androidx.compose.material.icons.rounded.KeyboardArrowUp
import androidx.compose.material3.Icon
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import kotlin.math.roundToInt

internal enum class HomeCard(val label: String) {
    Session("Session & IP"), Traffic("Traffic history"), Budget("Data budget"), Connection("Server & mode")
}

internal data class CardChoice(val card: HomeCard, val visible: Boolean)

@Composable
internal fun rememberCards(): MutableState<List<CardChoice>> {
    val prefs = LocalContext.current.getSharedPreferences("dashboard", 0)
    return remember {
        val order = prefs.getString("order", "").orEmpty().split(',')
        mutableStateOf(HomeCard.entries.sortedBy { order.indexOf(it.name) }
            .map { CardChoice(it, prefs.getBoolean(it.name, true)) })
    }
}

@Composable
internal fun CustomizeHome(cards: MutableState<List<CardChoice>>, close: () -> Unit, saved: (() -> Unit) -> Unit) {
    val prefs = LocalContext.current.getSharedPreferences("dashboard", 0)
    val original = cards.value
    val draft = remember { original.toMutableStateList() }
    fun move(from: Int, to: Int) {
        if (to in draft.indices && from != to) draft.add(to, draft.removeAt(from))
    }
    fun save(items: List<CardChoice>) {
        cards.value = items
        val editor = prefs.edit().putString("order", items.joinToString(",") { it.card.name })
        items.forEach { editor.putBoolean(it.card.name, it.visible) }
        editor.apply()
    }
    ToolDialog("Customize home", close) {
        draft.forEachIndexed { index, item ->
            key(item.card) {
                var offset by remember { mutableFloatStateOf(0f) }
                Row(Modifier.fillMaxWidth().height(60.dp), verticalAlignment = Alignment.CenterVertically) {
                    Icon(Icons.Rounded.DragHandle, null, tint = LocalPalette.current.muted,
                        modifier = Modifier.size(38.dp).pointerInput(item.card) {
                            detectDragGestures(onDragEnd = { offset = 0f }, onDragCancel = { offset = 0f }) { change, delta ->
                                change.consume()
                                offset += delta.y
                                val step = 60.dp.toPx()
                                val from = draft.indexOfFirst { it.card == item.card }
                                val to = (from + (offset / step).roundToInt()).coerceIn(draft.indices)
                                move(from, to)
                                offset -= (to-from)*step
                            }
                        }.padding(6.dp))
                    Text(item.card.label, modifier = Modifier.weight(1f), color = LocalPalette.current.text)
                    ToolbarButton(Icons.Rounded.KeyboardArrowUp, "Move up") { move(index,index-1) }
                    ToolbarButton(Icons.Rounded.KeyboardArrowDown, "Move down") { move(index,index+1) }
                    KasraSwitch(item.visible) { draft[index] = item.copy(visible = it) }
                }
            }
        }
        ActionButton("Save", Modifier.fillMaxWidth(), primary = true) {
            save(draft.toList())
            close()
            saved { save(original) }
        }
    }
}
