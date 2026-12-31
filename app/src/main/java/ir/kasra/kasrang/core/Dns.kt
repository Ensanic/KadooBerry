package ir.kasra.kasrang.core

import android.content.Context
import android.content.Intent
import android.net.ConnectivityManager
import android.net.NetworkCapabilities
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.core.content.ContextCompat
import ir.kasra.kasrang.BuildConfig
import ir.kasra.kasrang.data.ConnMode
import ir.kasra.kasrang.data.DnsServer
import ir.kasra.kasrang.service.KasraVpnService
import org.json.JSONArray
import org.json.JSONObject
import java.io.DataInputStream
import java.net.DatagramPacket
import java.net.DatagramSocket
import java.net.InetAddress
import java.net.InetSocketAddress
import java.net.Proxy
import java.net.Socket
import java.nio.ByteBuffer
import kotlin.random.Random

/** Rules and checks for saved DNS servers. Mirrors windows/src/dns.rs. */
object Dns {
    /** Addresses inside the DNS-only interface. Nothing but DNS is routed to it. */
    const val INTERFACE = "172.19.1.1"
    const val PREFIX = 29
    val RESOLVERS = listOf("172.19.1.2", "172.19.1.3")

    /** Returns the canonical address, or null if it cannot be a DNS server. */
    fun address(input: String): String? {
        val text = input.trim()
        if ('/' in text || IpRules.network(text) == null) return null
        val ip = InetAddress.getByName(text)
        if (ip.isAnyLocalAddress || ip.isLoopbackAddress || ip.isMulticastAddress ||
            ip.hostAddress == "255.255.255.255") return null
        return ip.hostAddress
    }

    /** Reachable from the local network or provider only, so never through a VPN server. */
    private fun localOnly(ip: InetAddress): Boolean {
        val bytes = ip.address.map { it.toInt() and 255 }
        return ip.isSiteLocalAddress || ip.isLinkLocalAddress ||
            (bytes.size == 4 && bytes[0] == 100 && bytes[1] in 64..127) ||
            (bytes.size == 16 && bytes[0] and 0xfe == 0xfc)
    }

    /** Why an address cannot be used inside the VPN, or null if it can be tried. */
    fun vpnBlock(address: String, ipv6: Boolean): String? {
        val ip = InetAddress.getByName(Dns.address(address) ?: return null)
        return when {
            localOnly(ip) -> "It is on a private network, which a VPN server cannot reach."
            ip.address.size == 16 && !ipv6 -> "It uses IPv6, which is off for the VPN."
            else -> null
        }
    }

    /** Forwards DNS unchanged to the chosen servers, outside any proxy. */
    fun config(dns: DnsServer): String {
        val outbounds = JSONArray().put(JSONObject().put("tag", "direct").put("protocol", "freedom"))
        val rules = JSONArray()
        dns.addresses.forEachIndexed { index, server ->
            outbounds.put(JSONObject().put("tag", "dns-$index").put("protocol", "dns")
                .put("settings", JSONObject().put("rewriteAddress", server).put("rewritePort", 53)
                    .put("rules", JSONArray().put(JSONObject().put("action", "direct")))))
            rules.put(JSONObject().put("type", "field").put("ip", JSONArray(listOf(RESOLVERS[index])))
                .put("port", 53).put("outboundTag", "dns-$index"))
        }
        outbounds.put(JSONObject().put("tag", "block").put("protocol", "freedom")
            .put("settings", JSONObject().put("firewall", JSONArray().put(JSONObject().put("action", "block")))))
        rules.put(JSONObject().put("type", "field").put("network", "tcp,udp").put("outboundTag", "block"))
        return JSONObject()
            .put("log", JSONObject().put("loglevel", "warning").put("access", "none"))
            .put("inbounds", JSONArray().put(JSONObject().put("tag", "tun").put("protocol", "tun")
                .put("settings", JSONObject().put("name", "kasrang0").put("mtu", 1500))))
            .put("outbounds", outbounds)
            .put("routing", JSONObject().put("rules", rules))
            .toString()
    }

    /** A query for the IPv4 address of a host name. */
    internal fun query(id: Int, host: String = "example.com"): ByteArray {
        val head = byteArrayOf((id shr 8).toByte(), id.toByte(), 1, 0, 0, 1, 0, 0, 0, 0, 0, 0)
        val name = host.split('.').map { byteArrayOf(it.length.toByte()) + it.toByteArray() }.reduce(ByteArray::plus)
        return head + name + byteArrayOf(0, 0, 1, 0, 1)
    }

    internal fun answered(id: Int, reply: ByteArray): Boolean = reply.size > 12 &&
        ByteBuffer.wrap(reply).short == id.toShort() &&
        reply[2].toInt() and 0x80 != 0 && reply[3].toInt() and 0x0f == 0 &&
        (reply[6].toInt() != 0 || reply[7].toInt() != 0)

    /** Ask the server directly, without a proxy. */
    fun responds(address: String): Boolean = (0 until 2).any {
        runCatching {
            DatagramSocket().use { socket ->
                socket.soTimeout = 1500
                socket.connect(InetAddress.getByName(address), 53)
                val id = Random.nextInt(65536)
                val packet = query(id)
                socket.send(DatagramPacket(packet, packet.size))
                val reply = DatagramPacket(ByteArray(1500), 1500)
                socket.receive(reply)
                answered(id, reply.data.copyOf(reply.length))
            }
        }.getOrDefault(false)
    }

    /** Ask through a local SOCKS port, which hands DNS to the resolver of that Xray instance. */
    fun respondsThrough(socksPort: Int): Boolean = runCatching {
        Socket(Proxy(Proxy.Type.SOCKS, InetSocketAddress("127.0.0.1", socksPort))).use { socket ->
            socket.soTimeout = 8000
            // Any address works here: Xray answers port 53 from its own DNS servers.
            socket.connect(InetSocketAddress(InetAddress.getByName("192.0.2.53"), 53), 5000)
            val id = Random.nextInt(65536)
            val packet = query(id)
            socket.getOutputStream().write(byteArrayOf(0, packet.size.toByte()) + packet)
            val input = DataInputStream(socket.getInputStream())
            val reply = ByteArray(input.readUnsignedShort())
            input.readFully(reply)
            answered(id, reply)
        }
    }.getOrDefault(false)
}

/** The DNS that runs on its own, separately from [ConnectionController.session]. */
data class DnsSession(val server: DnsServer, val connected: Boolean = false)

object DnsController {
    const val START = "${BuildConfig.APPLICATION_ID}.DNS_START"
    const val STOP = "${BuildConfig.APPLICATION_ID}.DNS_STOP"
    const val DNS_ID = "dns_id"

    var session by mutableStateOf<DnsSession?>(null)
        internal set
    var error by mutableStateOf<String?>(null)
        internal set

    /** A TUN session handles the whole device's DNS. A local proxy leaves it alone. */
    val vpnOwnsDns: Boolean
        get() = ConnectionController.session.let { it.active && it.mode == ConnMode.TUN }

    /** Android runs one VPN at a time, and a DNS on its own needs that slot too. */
    fun otherVpnActive(context: Context): Boolean {
        if (vpnOwnsDns || session != null) return false
        val manager = context.getSystemService(ConnectivityManager::class.java)
        return manager.getNetworkCapabilities(manager.activeNetwork)
            ?.hasTransport(NetworkCapabilities.TRANSPORT_VPN) == true
    }

    /** Needs VPN consent first, see VpnService.prepare. */
    fun start(context: Context, server: DnsServer) {
        error = null
        try {
            ContextCompat.startForegroundService(context, command(context, START).putExtra(DNS_ID, server.id))
        } catch (e: RuntimeException) {
            LogBus.error("DNS start failed: ${e.message}")
            error = "Could not start ${server.name}"
        }
    }

    fun stop(context: Context) {
        if (session != null) context.startService(command(context, STOP))
    }

    fun command(context: Context, action: String): Intent =
        Intent(context, KasraVpnService::class.java).setAction(action)
}
