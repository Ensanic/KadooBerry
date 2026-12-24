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
    Map("Route map"), Session("Duration & latency"), Address("IP address"), Traffic("Traffic history"),
    Budget("Data budget"), Connection("Server"), Mode("Connection mode"), Tools("Quick actions")
}

internal data class CardChoice(val card: HomeCard, val visible: Boolean)

internal fun homePreset(name: String): List<CardChoice> {
    val order = when (name) {
        "Focus" -> listOf(HomeCard.Connection, HomeCard.Session, HomeCard.Tools)
        "Monitor" -> listOf(HomeCard.Traffic, HomeCard.Session, HomeCard.Budget, HomeCard.Address, HomeCard.Connection, HomeCard.Mode, HomeCard.Tools)
        else -> HomeCard.entries.filterNot { it == HomeCard.Tools }
    }
    return (order + HomeCard.entries).distinct().map { CardChoice(it, it in order) }
}

@Composable
internal fun rememberCards(): MutableState<List<CardChoice>> {
    val prefs = LocalContext.current.getSharedPreferences("dashboard", 0)
    return remember {
        val order = prefs.getString("order", "").orEmpty().split(',')
        val defaults = homePreset("")
        val previous = order.mapNotNull { name -> HomeCard.entries.find { it.name == name } }.distinct()
        val expanded = previous.flatMap {
            when (it) {
                HomeCard.Session -> listOf(it, HomeCard.Address).filter { c -> c == it || c !in previous }
                HomeCard.Connection -> listOf(it, HomeCard.Mode).filter { c -> c == it || c !in previous }
                else -> listOf(it)
            }
        }
        val saved = (listOf(HomeCard.Map).filterNot { it in previous } + expanded + HomeCard.entries).distinct()
        mutableStateOf(saved.map { card ->
            val fallback = when (card) {
                HomeCard.Address -> prefs.getBoolean("Session", true)
                HomeCard.Mode -> prefs.getBoolean("Connection", true)
                else -> defaults.first { it.card == card }.visible
            }
            CardChoice(card, prefs.getBoolean(card.name, fallback))
        })
    }
}

@Composable
internal fun CustomizeHome(cards: MutableState<List<CardChoice>>, close: () -> Unit, saved: (() -> Unit) -> Unit) {
    val prefs = LocalContext.current.getSharedPreferences("dashboard", 0)
    val original = remember { cards.value }
    val committed = remember { mutableStateOf(original) }
    DisposableEffect(Unit) { onDispose { cards.value = committed.value } }
    val draft = remember { original.toMutableStateList() }
    fun move(from: Int, to: Int) {
        if (to in draft.indices && from != to) draft.add(to, draft.removeAt(from))
    }
    fun save(items: List<CardChoice>) {
        committed.value = items
        cards.value = items
        val editor = prefs.edit().putString("order", items.joinToString(",") { it.card.name })
        items.forEach { editor.putBoolean(it.card.name, it.visible) }
        editor.apply()
    }
    var preview by remember { mutableStateOf(false) }
    androidx.compose.runtime.LaunchedEffect(preview) { cards.value = if (preview) draft.toList() else original }
    if (preview) {
        androidx.activity.compose.BackHandler { preview = false }
        Row(Modifier.fillMaxWidth().padding(horizontal = 16.dp), horizontalArrangement = Arrangement.SpaceBetween) {
            ActionButton("Back to editor") { preview = false }
            ActionButton("Save", primary = true) {
                save(draft.toList()); close(); saved { save(original) }
            }
        }
        return
    }
    ToolDialog("Customize home", close) {
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            for (name in listOf("Focus", "Monitor")) {
                val preset = homePreset(name)
                Chip(name, draft == preset) { draft.clear(); draft.addAll(preset) }
            }
        }
        Hint("Drag to reorder or use the arrows. Connection controls stay on top.")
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
        ActionButton("Reset to default", Modifier.fillMaxWidth()) {
            draft.clear()
            draft.addAll(homePreset(""))
        }
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            ActionButton("Preview", Modifier.weight(1f)) { preview = true }
            ActionButton("Save", Modifier.weight(1f), primary = true) {
            save(draft.toList())
            close()
            saved { save(original) }
            }
        }
    }
}
