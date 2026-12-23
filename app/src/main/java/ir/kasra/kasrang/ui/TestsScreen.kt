package ir.kasra.kasrang.ui

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import ir.kasra.kasrang.core.*
import kotlinx.coroutines.*

@Composable
internal fun TestsScreen(state: AppState, message: (String) -> Unit) {
    val session = ConnectionController.session
    val names = countryNames()
    val low = state.settings.ultraLowUsage || LocalDiagnostics.savingData
    val connected = session.phase == Phase.Connected
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(vertical=16.dp),
        verticalArrangement = Arrangement.spacedBy(14.dp)) {
        key(session.since, session.server?.id, connected, low) {
            var leak by remember { mutableStateOf(false) }
            if (leak) LeakDialog(names) { leak=false }
            Card {
                Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                    Text("DNS & IP leaks",style=KasraTypography.titleMedium,color=LocalPalette.current.text)
                    Hint(if (connected) "Compare browser DNS and WebRTC with your tunnel." else "Connect to a server first.")
                    ActionButton("Leak test",enabled=connected,primary=true) { leak=true }
                }
            }
            Card {
                Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                    Text("IP & connection quality",style=KasraTypography.titleMedium,color=LocalPalette.current.text)
                    Hint("Three checks via Cloudflare or Amazon measure IP stability and response time. Access checks only test the selected website.")
                    val scope = rememberCoroutineScope()
                    var busy by remember { mutableStateOf(false) }
                    var result by remember { mutableStateOf("") }
                    var failed by remember { mutableStateOf(false) }
                    fun start(service: String?) {
                        val tunnel = CoreManager.tunnel ?: run { failed=true;return }
                        busy=true;failed=false;result=""
                        scope.launch {
                            try {
                                val summary = withContext(Dispatchers.IO) {
                                    if (service != null) {
                                        check(tunnel.streamReachable(service))
                                        service+" · "+Language.tr("Reachable")
                                    } else {
                                        val exits = mutableListOf<PublicIp>()
                                        val times=List(3) {
                                            ensureActive()
                                            check(CoreManager.tunnel === tunnel)
                                            val start=android.os.SystemClock.elapsedRealtime()
                                            exits.add(checkNotNull(Leak.publicIp(tunnel)))
                                            android.os.SystemClock.elapsedRealtime()-start
                                        }
                                        val ip=exits.last()
                                        val stable=exits.map { it.address }.distinct().size==1
                                        val variation=times.zipWithNext { a,b -> kotlin.math.abs(b-a) }.average().toInt()
                                        val code=ip.country
                                        val location=code?.let { Language.country(it,names[it] ?: it) }
                                        val expected=session.server?.let { flagCode(it.name) }
                                        listOfNotNull(location,Language.tr(if (stable) "Same IP across three checks" else "IP changed during the test"),Language.tr("Median response")+" · "+times.sorted()[1]+" ms",
                                            Language.tr("Variation")+" · "+variation+" ms",
                                            if (expected!=null && code!=null && expected!=code) Language.tr("Exit country differs from the server label.") else null).joinToString("\n")
                                    }
                                }
                                check(CoreManager.tunnel === tunnel)
                                result=summary
                            } catch (e: CancellationException) { throw e }
                            catch (_: Exception) { failed=true }
                            finally { busy=false }
                        }
                    }
                    val enabled=connected && !low && !busy
                    ActionButton(if (busy) "Testing…" else "Check quality",enabled=enabled) { start(null) }
                    for (pair in listOf(listOf("YouTube","Telegram"), listOf("X","Instagram"))) {
                      Row(horizontalArrangement=Arrangement.spacedBy(8.dp)) {
                        pair.forEach { name ->
                            ActionButton(name,Modifier.weight(1f),enabled=enabled) { start(name) }
                        }
                    }
                    }
                    if (low) Hint("Disabled while saving data")
                    if (failed) Hint("Test unavailable",LocalPalette.current.danger)
                    if (result.isNotEmpty()) Hint(result,translate=false)
                }
            }
        }
        NetworkProbe(low)
        DataReport(state,message)
    }
}
