package ir.kasra.kasrang.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.KeyboardArrowDown
import androidx.compose.material.icons.rounded.KeyboardArrowUp
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import ir.kasra.kasrang.core.*
import ir.kasra.kasrang.data.ServerConfig

@Composable
internal fun ChainDialog(state: AppState, connect: (ServerConfig) -> Unit, close: () -> Unit) {
    val palette = LocalPalette.current
    val active = ConnectionController.session.active
    val saved = state.settings.chain
    var route by remember(saved) { mutableStateOf(saved) }
    var query by remember { mutableStateOf("") }
    var limit by remember(query) { mutableIntStateOf(12) }
    val all = state.servers.toList()
    val eligible = remember(all) { all.filter(XrayConfig::chainCompatible).associateBy { it.id } }
    val ready = !active && route.size >= 2 && route.distinct().size == route.size && route.all { it in eligible }
    fun move(from: Int, to: Int) {
        if (!active && to in route.indices) route = route.toMutableList().apply { add(to,removeAt(from)) }
    }
    ToolDialog("Chain Tunnel",close) {
        Hint(if(active) "Disconnect before editing the chain." else "Add servers in order. The last one is your exit. Automatic failover pauses while chaining.")
        if (route.isEmpty()) Hint("Choose at least two compatible servers.")
        Column(verticalArrangement=Arrangement.spacedBy(3.dp)) {
            route.forEachIndexed { i,id ->
                val hop = eligible[id]
                val last = i == route.lastIndex
                val fill = if (last && i>0) palette.accent.copy(alpha=.20f) else palette.fieldFill
                val label = when { i==0 -> "Entry"; last -> "Exit"; else -> "Relay" }
                Row(Modifier.fillMaxWidth().background(fill,RoundedCornerShape(14.dp))
                    .drawBehind {
                        val x=28.dp.toPx()
                        if (i>0) drawCircle(palette.card,10.dp.toPx(),Offset(x,0f))
                        if (!last) drawCircle(fill,8.dp.toPx(),Offset(x,size.height))
                    }.padding(start=10.dp,end=4.dp,top=13.dp,bottom=13.dp),
                    verticalAlignment=Alignment.CenterVertically) {
                    Box(Modifier.size(36.dp).background(palette.card,CircleShape),contentAlignment=Alignment.Center) {
                        Text((i+1).toString(),color=palette.accent,style=KasraTypography.labelLarge)
                    }
                    Spacer(Modifier.width(8.dp))
                    Column(Modifier.weight(1f)) {
                        Text(Language.tr(label)+" · "+(hop?.protocol ?: "—"),style=KasraTypography.bodySmall,color=palette.muted,translate=false)
                        Text(hop?.name ?: Language.tr("Missing chain server."),maxLines=1,overflow=TextOverflow.Ellipsis,
                            style=KasraTypography.titleSmall,color=if(hop==null)palette.danger else palette.text,translate=false)
                    }
                    if (!active) {
                        if(i>0) ToolbarButton(Icons.Rounded.KeyboardArrowUp,"Move up"){move(i,i-1)}
                        if(!last) ToolbarButton(Icons.Rounded.KeyboardArrowDown,"Move down"){move(i,i+1)}
                        ToolbarButton(Icons.Rounded.Close,"Remove"){route=route-id}
                    }
                }
            }
        }
        if(!active) {
            if(route.isNotEmpty()) {
                ActionButton("Connect chain",Modifier.fillMaxWidth(),primary=true,enabled=ready) {
                    if (!ConnectionController.session.active) {
                        val exit = eligible.getValue(route.last())
                        state.settings.setTunnelRoute(route)
                        close()
                        connect(exit)
                    }
                }
                Row(horizontalArrangement=Arrangement.spacedBy(8.dp)) {
                    ActionButton("Reverse",Modifier.weight(1f),enabled=route.size>1) { route=route.reversed() }
                    ActionButton("Clear",Modifier.weight(1f)) { route=emptyList() }
                }
            }
            if(saved.isNotEmpty()) ActionButton("Turn off Chain Tunnel") { state.settings.setTunnelRoute(emptyList());close() }
            InputField(query,{query=it},"Search servers")
            val matches=eligible.values.filter { it.id !in route && (it.name+" "+it.protocol+" "+it.group).contains(query.trim(),true) }
            matches.take(limit).forEach { hop ->
                ActionButton("+   "+hop.name,Modifier.fillMaxWidth()) {route=route+hop.id;query=""}
            }
            if(matches.size>limit) ActionButton("Show more") {limit+=12}
            if(matches.isEmpty()) Hint("No more compatible servers.")
        }
    }
}
