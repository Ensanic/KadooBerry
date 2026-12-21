package ir.kasra.kasrang.data

import android.content.Context
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue

/** All user settings, persisted in SharedPreferences, observable by Compose. */
class Settings(context: Context) {
    private val prefs = context.getSharedPreferences("kasrang_settings", Context.MODE_PRIVATE)

    var language by mutableStateOf(prefs.getString("language", "default")!!)
        private set
    var theme by mutableStateOf(ThemeMode.valueOf(prefs.getString("theme", "DEFAULT")!!))
        private set
    var accentIndex by mutableStateOf(prefs.getInt("accent", 0))
        private set
    var pingMethod by mutableStateOf(PingMethod.valueOf(prefs.getString("pingMethod", "URL_TEST")!!))
        private set
    var pingUrl by mutableStateOf(prefs.getString("pingUrl", "https://www.gstatic.com/generate_204")!!)
        private set
    var proxyPort by mutableStateOf(prefs.getInt("proxyPort", 10808))
        private set
    var dnsServer by mutableStateOf(prefs.getString("dns", "1.1.1.1")!!)
        private set
    var mode by mutableStateOf(ConnMode.valueOf(prefs.getString("mode", "TUN")!!))
        private set
    var splitMode by mutableStateOf(SplitMode.valueOf(prefs.getString("splitMode", "OFF")!!))
        private set
    var splitApps by mutableStateOf(prefs.getStringSet("splitApps", emptySet())!!.toSet())
        private set
    var connectAutomatically by mutableStateOf(prefs.getBoolean("connectAuto", false))
        private set
    var startOnBoot by mutableStateOf(prefs.getBoolean("startOnBoot", false))
        private set
    var pinnedNotification by mutableStateOf(prefs.getBoolean("pinnedNotif", false))
        private set
    var encryptServers by mutableStateOf(prefs.getBoolean("encrypt", true))
        private set
    var blockQuic by mutableStateOf(prefs.getBoolean("blockQuic", true))
        private set
    var ipv6 by mutableStateOf(prefs.getBoolean("ipv6", false))
        private set
    var verboseLog by mutableStateOf(prefs.getBoolean("verboseLog", false))
        private set
    var glassIntensity by mutableStateOf(prefs.getInt("glassIntensity", 70))
        private set
    var selectedServerId: String?
        get() = prefs.getString("selectedServer", null)
        set(v) { prefs.edit().putString("selectedServer", v).apply() }

    fun updateLanguage(v: String) { language = v; prefs.edit().putString("language", v).apply() }
    fun updateTheme(v: ThemeMode) { theme = v; prefs.edit().putString("theme", v.name).apply() }
    fun updateAccent(v: Int) { accentIndex = v; prefs.edit().putInt("accent", v).apply() }
    fun updatePingMethod(v: PingMethod) { pingMethod = v; prefs.edit().putString("pingMethod", v.name).apply() }
    fun updatePingUrl(v: String) { pingUrl = v; prefs.edit().putString("pingUrl", v).apply() }
    fun updateProxyPort(v: Int) { proxyPort = v; prefs.edit().putInt("proxyPort", v).apply() }
    fun updateDns(v: String) { dnsServer = v; prefs.edit().putString("dns", v).apply() }
    fun updateMode(v: ConnMode) { mode = v; prefs.edit().putString("mode", v.name).apply() }
    fun updateSplitMode(v: SplitMode) { splitMode = v; prefs.edit().putString("splitMode", v.name).apply() }
    fun updateSplitApps(v: Set<String>) { splitApps = v; prefs.edit().putStringSet("splitApps", v).apply() }
    fun updateConnectAutomatically(v: Boolean) { connectAutomatically = v; prefs.edit().putBoolean("connectAuto", v).apply() }
    fun updateStartOnBoot(v: Boolean) { startOnBoot = v; prefs.edit().putBoolean("startOnBoot", v).apply() }
    fun updatePinnedNotification(v: Boolean) { pinnedNotification = v; prefs.edit().putBoolean("pinnedNotif", v).apply() }
    fun updateEncryptServers(v: Boolean) { encryptServers = v; prefs.edit().putBoolean("encrypt", v).apply() }
    fun updateBlockQuic(v: Boolean) { blockQuic = v; prefs.edit().putBoolean("blockQuic", v).apply() }
    fun updateIpv6(v: Boolean) { ipv6 = v; prefs.edit().putBoolean("ipv6", v).apply() }
    fun updateGlassIntensity(v: Int) { glassIntensity = v.coerceIn(0, 100); prefs.edit().putInt("glassIntensity", glassIntensity).apply() }
    fun updateVerboseLog(v: Boolean) { verboseLog = v; prefs.edit().putBoolean("verboseLog", v).apply() }
}
