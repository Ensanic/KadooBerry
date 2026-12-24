package ir.kasra.kasrang.data

import android.content.Context
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import ir.kasra.kasrang.core.LogLevel

/** All user settings, persisted in SharedPreferences, observable by Compose. */
class Settings(context: Context) {
    private val prefs = context.getSharedPreferences("kasrang_settings", Context.MODE_PRIVATE)

    var favorites by mutableStateOf(prefs.getStringSet("favorites", emptySet())!!.toSet())
        private set
    var directDomains by mutableStateOf(prefs.getStringSet("directDomains", emptySet())!!.toSet())
        private set
    var blockedDomains by mutableStateOf(prefs.getStringSet("blockedDomains", emptySet())!!.toSet())
        private set
    var timerMinutes by mutableStateOf(prefs.getInt("timerMinutes", 0))
        private set

    fun updateTimer(minutes: Int) {
        timerMinutes = minutes
        prefs.edit().putInt("timerMinutes", minutes).apply()
    }

    fun updateFavorites(ids: Set<String>) {
        favorites = ids.toSet()
        prefs.edit().putStringSet("favorites", favorites).apply()
    }

    fun applyPreset(preset: ir.kasra.kasrang.core.RoutePreset) {
        directDomains = preset.direct
        blockedDomains = preset.blocked
        directNetworks = preset.networks
        directCountries = preset.countries
        prefs.edit().putStringSet("directDomains", directDomains)
            .putStringSet("blockedDomains", blockedDomains)
            .putStringSet("directCountries", directCountries)
            .putStringSet("directNetworks", directNetworks).apply()
    }

    var theme by mutableStateOf(ThemeMode.valueOf(prefs.getString("theme", "DEFAULT")!!))
        private set
    var language by mutableStateOf(AppLanguage.valueOf(prefs.getString("language", "SYSTEM")!!))
        private set
    var pingMethod by mutableStateOf(PingMethod.valueOf(prefs.getString("pingMethod", "URL_TEST")!!))
        private set
    var pingUrl by mutableStateOf(prefs.getString("pingUrl", "https://www.gstatic.com/generate_204")!!)
        private set
    var tunProxy by mutableStateOf(prefs.getBoolean("tunProxy", false))
        private set
    var tunLan by mutableStateOf(tunProxy && prefs.getBoolean("tunLan", false))
        private set
    var localLan by mutableStateOf(prefs.getBoolean("localLan", false))
        private set

    var vpnBridge by mutableStateOf(prefs.getBoolean("vpnBridge",false))
        private set
    var wifiProxy by mutableStateOf(prefs.getBoolean("wifiProxy",false))
        private set
    fun chooseProxy(bridge: Boolean) {
        updateMode(ConnMode.LOCAL_PROXY)
        updateProxyAccess(tunProxy,tunLan,false)
        vpnBridge = bridge
        wifiProxy = !bridge
        prefs.edit().putBoolean("vpnBridge",bridge).putBoolean("wifiProxy",!bridge).apply()
    }
    fun proxyAddress(mode: ConnMode): String? = when {
        mode == ConnMode.LOCAL_PROXY && (vpnBridge || wifiProxy) -> "127.0.0.1"
        mode == ConnMode.TUN && !tunProxy -> null
        if (mode == ConnMode.TUN) tunLan else localLan -> "0.0.0.0"
        else -> "127.0.0.1"
    }

    fun updateProxyAccess(tunProxy: Boolean, tunLan: Boolean, localLan: Boolean) {
        this.tunProxy = tunProxy
        this.tunLan = tunProxy && tunLan
        this.localLan = localLan
        prefs.edit().putBoolean("tunProxy", tunProxy)
            .putBoolean("tunLan", this.tunLan).putBoolean("localLan", localLan).apply()
    }

    var proxyPort by mutableStateOf(prefs.getInt("proxyPort", 10808))
        private set
    var dnsServer by mutableStateOf(prefs.getString("dns", "1.1.1.1")!!)
        private set
    var dnsServers by mutableStateOf(
        prefs.getString("dnsServers", null)?.let { saved ->
            runCatching { DnsServer.list(org.json.JSONArray(saved)) }.getOrNull()
        } ?: DnsServer.defaults
    )
        private set

    /** DNS servers used inside the VPN: the chosen address, plus its saved secondary. */
    val vpnDns: List<String>
        get() {
            val second = dnsServers.firstOrNull { it.address == dnsServer }?.secondary.orEmpty()
            val usable = second.isNotEmpty() && ir.kasra.kasrang.core.Dns.vpnBlock(second, ipv6) == null
            return if (usable) listOf(dnsServer, second) else listOf(dnsServer)
        }

    var mode by mutableStateOf(ConnMode.valueOf(prefs.getString("mode", "TUN")!!))
        private set
    var splitMode by mutableStateOf(SplitMode.valueOf(prefs.getString("splitMode", "OFF")!!))
        private set
    var bypassApps by mutableStateOf(
        (prefs.getStringSet("splitBypassApps", null)
            ?: if (prefs.getString("splitMode", "OFF") != "ONLY_LISTED") prefs.getStringSet("splitApps", emptySet()) else emptySet())!!.toSet()
    )
        private set
    var onlyApps by mutableStateOf(
        (prefs.getStringSet("splitOnlyApps", null)
            ?: if (prefs.getString("splitMode", "OFF") == "ONLY_LISTED") prefs.getStringSet("splitApps", emptySet()) else emptySet())!!.toSet()
    )
        private set
    val splitApps: Set<String>
        get() = if (splitMode == SplitMode.ONLY_LISTED) onlyApps else bypassApps
    var ipRulesEnabled by mutableStateOf(prefs.getBoolean("ipRulesEnabled", true))
        private set
    var domainRulesEnabled by mutableStateOf(prefs.getBoolean("domainRulesEnabled", true))
        private set
    var directCountries by mutableStateOf(prefs.getStringSet("directCountries", emptySet())!!.toSet())
        private set
    var directNetworks by mutableStateOf(prefs.getStringSet("directNetworks", emptySet())!!.toSet())
        private set
    var connectAutomatically by mutableStateOf(prefs.getBoolean("connectAuto", false))
        private set
    var startOnBoot by mutableStateOf(prefs.getBoolean("startOnBoot", false))
        private set
    var pinnedNotification by mutableStateOf(prefs.getBoolean("pinnedNotif", false))
        private set
    var encryptServers by mutableStateOf(prefs.getBoolean("encrypt", true))
        private set
    var originCheck by mutableStateOf(prefs.getBoolean("originCheck", true))
        private set
    var vpnDoq by mutableStateOf(prefs.getBoolean("vpnDoq",false))
        private set
    fun updateVpnDoq(value:Boolean) {
        if(value) updateVpnDoh(false)
        vpnDoq=value
        prefs.edit().putBoolean("vpnDoq",value).apply()
    }
    var vpnDoh by mutableStateOf(prefs.getBoolean("vpnDoh", false))
        private set
    var udpPriority by mutableStateOf(prefs.getBoolean("udpPriority",false))
        private set
    fun updateUdpPriority(value:Boolean) {
        udpPriority=value
        prefs.edit().putBoolean("udpPriority",value).apply()
    }
    var blockQuic by mutableStateOf(prefs.getBoolean("blockQuic", true))
        private set
    var ipv6 by mutableStateOf(prefs.getBoolean("ipv6", false))
        private set
    /** Older versions had one switch for a detailed log. */
    var logLevel by mutableStateOf(
        if (!prefs.contains("logLevel") && prefs.getBoolean("verboseLog", false)) LogLevel.DEBUG
        else LogLevel.of(prefs.getString("logLevel", null))
    )
        private set
    var ultraLowUsage by mutableStateOf(prefs.getBoolean("ultraLowUsage", false))
        private set
    var blockAds by mutableStateOf(prefs.getBoolean("blockAds", false))
        private set
    var autoFailover by mutableStateOf(prefs.getBoolean("autoFailover", false))
        private set
    var autoReconnect by mutableStateOf(prefs.getBoolean("autoReconnect", true))
        private set
    var killSwitch by mutableStateOf(prefs.getBoolean("killSwitch", false))
        private set
    /** Belongs to this device, so backups leave it out. */
    var appLock by mutableStateOf(prefs.getBoolean("appLock", false))
        private set
    var subAutoRefreshHours by mutableStateOf(prefs.getInt("subAutoRefreshHours", 0))
        private set
    var sortByPing by mutableStateOf(prefs.getBoolean("sortByPing", false))
        private set
    /** Copy time of the last clipboard entry that was checked, so each is read once. */
    var checkedClipMs: Long
        get() = prefs.getLong("checkedClipMs", 0L)
        set(value) { prefs.edit().putLong("checkedClipMs", value).apply() }
    /** Subscription warnings already sent as notifications. */
    var sentWarnings: Set<String>
        get() = prefs.getStringSet("sentWarnings", emptySet()).orEmpty().toSet()
        set(value) { prefs.edit().putStringSet("sentWarnings", value).apply() }
    private var selectedId by mutableStateOf(prefs.getString("selectedServer", null))
    var chain by mutableStateOf(prefs.getString("chain","").orEmpty().split(',').filter { it.isNotBlank() })
        private set
    fun setTunnelRoute(ids: List<String>) {
        require(ids.all { ',' !in it && it.isNotBlank() })
        chain = ids.toList()
        prefs.edit().putString("chain",chain.joinToString(",")).apply()
        ids.lastOrNull()?.let { selectedServerId = it }
    }

    var selectedServerId: String?
        get() = selectedId
        set(value) {
            if (value == selectedId) return
            selectedId = value
            prefs.edit().putString("selectedServer", value).apply()
        }

    fun updateSortByPing(v: Boolean) { sortByPing = v; prefs.edit().putBoolean("sortByPing", v).apply() }
    fun updateTheme(v: ThemeMode) { theme = v; prefs.edit().putString("theme", v.name).apply() }
    fun updateLanguage(v: AppLanguage) { language = v; prefs.edit().putString("language", v.name).apply() }
    fun updatePingMethod(v: PingMethod) { pingMethod = v; prefs.edit().putString("pingMethod", v.name).apply() }
    fun updatePingUrl(v: String) { pingUrl = v; prefs.edit().putString("pingUrl", v).apply() }
    fun updateProxyPort(v: Int) { proxyPort = v; prefs.edit().putInt("proxyPort", v).apply() }
    fun updateDns(v: String) { dnsServer = v; prefs.edit().putString("dns", v).apply() }
    fun updateDnsServers(v: List<DnsServer>) {
        dnsServers = v.toList()
        val saved = org.json.JSONArray().also { a -> v.forEach { a.put(it.toJson()) } }
        prefs.edit().putString("dnsServers", saved.toString()).apply()
    }
    fun updateMode(v: ConnMode) {
        mode = v
        vpnBridge = false
        wifiProxy = false
        prefs.edit().putString("mode", v.name).putBoolean("vpnBridge",false).putBoolean("wifiProxy",false).apply()
    }
    fun updateSplitMode(v: SplitMode) { splitMode = v; prefs.edit().putString("splitMode", v.name).apply() }
    fun updateBypassApps(v: Set<String>) { bypassApps = v.toSet(); prefs.edit().putStringSet("splitBypassApps", bypassApps).apply() }
    fun updateOnlyApps(v: Set<String>) { onlyApps = v.toSet(); prefs.edit().putStringSet("splitOnlyApps", onlyApps).apply() }
    fun updateSplitApps(v: Set<String>) {
        if (splitMode == SplitMode.ONLY_LISTED) updateOnlyApps(v) else updateBypassApps(v)
    }
    fun updateIpRulesEnabled(v: Boolean) { ipRulesEnabled = v; prefs.edit().putBoolean("ipRulesEnabled", v).apply() }
    fun updateDomainRulesEnabled(v: Boolean) { domainRulesEnabled = v; prefs.edit().putBoolean("domainRulesEnabled", v).apply() }
    fun updateDirectCountries(codes: Set<String>) {
        directCountries = codes.toSet()
        prefs.edit().putStringSet("directCountries", directCountries).apply()
    }

    fun updateDirectNetworks(networks: Set<String>) {
        directNetworks = networks.toSet()
        prefs.edit().putStringSet("directNetworks", directNetworks).apply()
    }

    fun updateConnectAutomatically(v: Boolean) { connectAutomatically = v; prefs.edit().putBoolean("connectAuto", v).apply() }
    fun updateStartOnBoot(v: Boolean) { startOnBoot = v; prefs.edit().putBoolean("startOnBoot", v).apply() }
    fun updatePinnedNotification(v: Boolean) { pinnedNotification = v; prefs.edit().putBoolean("pinnedNotif", v).apply() }
    fun updateEncryptServers(v: Boolean) { encryptServers = v; prefs.edit().putBoolean("encrypt", v).apply() }
    fun updateOriginCheck(v: Boolean) { originCheck = v; prefs.edit().putBoolean("originCheck", v).apply() }
    fun updateVpnDoh(v: Boolean) { if(v) updateVpnDoq(false); vpnDoh = v; prefs.edit().putBoolean("vpnDoh", v).apply() }
    fun updateBlockQuic(v: Boolean) { blockQuic = v; prefs.edit().putBoolean("blockQuic", v).apply() }
    fun updateIpv6(v: Boolean) { ipv6 = v; prefs.edit().putBoolean("ipv6", v).apply() }
    fun updateLogLevel(v: LogLevel) { logLevel = v; prefs.edit().putString("logLevel", v.id).apply() }
    fun updateUltraLowUsage(v: Boolean) { ultraLowUsage = v; prefs.edit().putBoolean("ultraLowUsage", v).apply() }
    fun updateBlockAds(v: Boolean) { blockAds = v; prefs.edit().putBoolean("blockAds", v).apply() }
    fun updateAutoFailover(v: Boolean) { autoFailover = v; prefs.edit().putBoolean("autoFailover", v).apply() }
    fun updateAutoReconnect(v: Boolean) { autoReconnect = v; prefs.edit().putBoolean("autoReconnect", v).apply() }
    fun updateKillSwitch(v: Boolean) { killSwitch = v; prefs.edit().putBoolean("killSwitch", v).apply() }
    fun updateAppLock(v: Boolean) { appLock = v; prefs.edit().putBoolean("appLock", v).apply() }
    fun updateSubAutoRefreshHours(hours: Int) {
        require(hours in listOf(0, 6, 12, 24)) { "Use 0, 6, 12, or 24 hours." }
        subAutoRefreshHours = hours
        prefs.edit().putInt("subAutoRefreshHours", hours).apply()
    }
}
