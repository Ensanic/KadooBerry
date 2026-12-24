package ir.kasra.kasrang.ui

import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.Route
import androidx.compose.runtime.*
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.ui.Modifier
import ir.kasra.kasrang.core.ConnectionController
import ir.kasra.kasrang.core.Language
import ir.kasra.kasrang.core.LogBus
import kotlinx.coroutines.*

private const val DEST = "1.1.1.1"
private val addressPattern = Regex("""(?:\d{1,3}\.){3}\d{1,3}""")

// Fixed destination and numeric arguments. The trace never resolves intermediate names.
private suspend fun echo(ttl: Int, size: Int): Pair<Boolean,String?> = withContext(Dispatchers.IO) {
    check(!ConnectionController.session.active && !LogBus.privateSession)
    val command = mutableListOf("/system/bin/ping","-n","-c","1","-W","1","-t",ttl.toString())
    if (size > 0) command.addAll(listOf("-M","do","-s",size.toString()))
    val process = ProcessBuilder(command + DEST).redirectErrorStream(true).start()
    try {
        withTimeout(3000) {
            while (process.isAlive) delay(50)
        }
        val output = process.inputStream.bufferedReader().use { it.readText() }
        check(process.exitValue() in 0..1)
        val reply = process.exitValue() == 0 && output.contains("ttl=",true)
        val hop = output.lineSequence().firstOrNull { it.trim().startsWith("From ",true) }
            ?.let { addressPattern.find(it)?.value }
        reply to if (reply) DEST else hop
    } finally { if (process.isAlive) process.destroyForcibly() }
}

@Composable
internal fun NetworkProbe(low: Boolean) {
    if (low || ConnectionController.session.active || LogBus.privateSession) return
    var open by remember { mutableStateOf(false) }
    Hairline()
    LinkRow("Network path", "Packet loss, route and MTU without the VPN.", Icons.Outlined.Route, showDivider = false) { open = true }
    if (!open) return
    val scope = rememberCoroutineScope()
    var job by remember { mutableStateOf<Job?>(null) }
    var result by remember { mutableStateOf("") }
    fun run(mode: Int) {
        result = Language.tr("Working…")
        job = scope.launch {
            try {
                when (mode) {
                    0 -> {
                        var received = 0
                        repeat(5) {
                            if (echo(64,0).first) received++
                            result = "${it+1}/5"
                            if (it<4) delay(300)
                        }
                        result = Language.tr("ICMP packet loss") + " · ${100-received*20}%"
                    }
                    1 -> {
                        val rows = mutableListOf<String>()
                        for (ttl in 1..16) {
                            val (done,hop) = echo(ttl,0)
                            rows.add("$ttl   ${hop ?: "*"}")
                            result = rows.joinToString("\n")
                            if (done) break
                        }
                    }
                    else -> {
                        val passed = mutableListOf<Int>()
                        for (mtu in listOf(1280,1360,1400,1420,1450,1492,1500)) {
                            if (echo(64,mtu-28).first) passed.add(mtu)
                            result = "MTU · $mtu"
                        }
                        result = Language.tr("Largest acknowledged IPv4 packet") + " · " +
                            (passed.maxOrNull()?.toString() ?: "—")
                    }
                }
            } catch (_: TimeoutCancellationException) { result = Language.tr("Test unavailable") }
            catch (e: CancellationException) { throw e }
            catch (_: Exception) { result = Language.tr("Test unavailable") }
            finally { job = null }
        }
    }
    ToolDialog("Network path", { job?.cancel(); open=false }) {
        Hint("Uses system ICMP to Cloudflare (1.1.1.1) outside KadooBerry. Routers may ignore probes. Results stay here.")
        if (job == null) {
            ActionButton("ICMP packet loss", Modifier.fillMaxWidth()) { run(0) }
            ActionButton("Trace route", Modifier.fillMaxWidth()) { run(1) }
            ActionButton("Check MTU", Modifier.fillMaxWidth()) { run(2) }
        } else ActionButton("Cancel") { job?.cancel(); result="" }
        if (result.isNotEmpty()) Hint(result,translate=false)
    }
}
