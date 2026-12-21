package ir.kasra.kasrang.ui

import androidx.compose.runtime.Composable
import androidx.compose.runtime.staticCompositionLocalOf
import java.util.Locale

val LocalLang = staticCompositionLocalOf { "en" }

fun resolveLang(setting: String): String = when (setting) {
    "default" -> when (Locale.getDefault().language) {
        "fa" -> "fa"; "zh" -> "zh"; "ru" -> "ru"; else -> "en"
    }
    else -> setting
}

@Composable
fun t(key: String): String {
    val lang = LocalLang.current
    return STRINGS[lang]?.get(key) ?: STRINGS["en"]?.get(key) ?: key
}

private val STRINGS: Map<String, Map<String, String>> = mapOf(
    "en" to mapOf(
        "connected" to "Connected", "disconnected" to "Disconnected",
        "connected_for" to "Connected for", "connect" to "Connect", "disconnect" to "Disconnect",
        "this_phone" to "This phone", "tun_mode" to "TUN mode", "local_proxy" to "Local proxy",
        "import" to "Import", "servers" to "Servers", "search_servers" to "Search servers",
        "test_all" to "Test all", "all" to "All",
        "split_title" to "Split tunneling",
        "split_desc" to "Choose which apps use the proxy and which connect directly.",
        "split_off" to "Split off", "only_listed" to "Only listed apps", "skip_listed" to "Skip listed apps",
        "split_off_desc" to "Every app goes through the proxy.",
        "only_listed_desc" to "Only the checked apps use the proxy.",
        "skip_listed_desc" to "Checked apps connect directly, everything else uses the proxy.",
        "search_apps" to "Search apps", "installed_apps" to "Installed apps",
        "settings" to "Settings", "language" to "Language",
        "choose_language" to "Choose the language of KasraNG.",
        "theme" to "Theme", "choose_theme" to "Choose light or dark, or follow the phone settings.",
        "default" to "Default", "light" to "Light", "dark" to "Dark",
        "ping_method" to "Ping method", "url_test" to "URL Test", "real_delay" to "Real Delay",
        "ping_desc" to "Sends a real request through the server to the address below and times the answer. A server that is up but does not carry traffic shows as timeout.",
        "real_delay_desc" to "Times a plain TCP connection to the server. Fast, but a server that accepts connections and drops traffic still looks alive.",
        "save" to "Save", "accent_color" to "Accent color",
        "accent_desc" to "Changes buttons, highlights and the connection line.",
        "local_proxy_port" to "Local proxy port",
        "port_desc" to "Port of the Local proxy on 127.0.0.1 (SOCKS5; the HTTP port is this number + 1). Default 10808.\n\nUsed by Local proxy mode only. TUN mode picks a free port by itself if this one is busy.",
        "dns_server" to "DNS server",
        "dns_desc" to "Used inside the tunnel. Enter an IP address, for example 1.1.1.1.",
        "connect_auto" to "Connect automatically",
        "connect_auto_desc" to "Every time KasraNG opens it connects by itself with the last server and the last settings. The VPN permission must already be granted.",
        "start_on_boot" to "Start on boot",
        "start_on_boot_desc" to "Connects after the phone restarts. The VPN permission must already be granted.",
        "pinned_notif" to "Pinned notification",
        "pinned_notif_desc" to "Keeps a KasraNG notification in the shade even when disconnected, with a Connect button that connects to the last selected server. The VPN permission must already be granted.",
        "qs_tile" to "Quick Settings tile",
        "qs_tile_desc" to "Add a KasraNG button to the Quick Settings panel (next to flashlight, Bluetooth and others) to connect or disconnect with one tap.",
        "add_tile" to "Add tile",
        "encrypt" to "Encrypt saved servers",
        "encrypt_desc" to "Stores the server list encrypted with the Android Keystore, so server addresses and passwords are not readable as plain text.",
        "block_quic" to "Block QUIC (UDP 443)",
        "block_quic_desc" to "Apps fall back to normal HTTPS, which is faster through most tunnels.",
        "ipv6" to "IPv6",
        "ipv6_desc" to "Routes IPv6 traffic through the tunnel too. Turn it on only if your server supports IPv6.",
        "verbose_log" to "Verbose log",
        "verbose_log_desc" to "Writes thousands of lines. Turn it on only when something fails.",
        "permissions" to "Permissions", "notifications" to "Notifications",
        "notif_allowed" to "Notifications are allowed.", "notif_denied" to "Notifications are off.",
        "battery" to "Battery optimization",
        "battery_desc" to "Android may stop the VPN in the background. Exempt KasraNG from battery optimization to keep it running.",
        "allow" to "Allow", "always_on" to "Always-on VPN",
        "always_on_desc" to "Android can keep KasraNG connected and block traffic when it is not. Open the system VPN settings to turn it on.",
        "open" to "Open", "log" to "Log", "copy" to "Copy", "clear" to "Clear",
        "about" to "About", "developer" to "Developer",
        "open_github" to "Open GitHub", "check_update" to "Check for update",
        "import_servers" to "Import servers",
        "import_desc" to "Paste anything that contains servers: links (vless, vmess, trojan, ss, socks, hysteria2, wireguard), a subscription, Clash YAML, Xray or sing-box JSON.",
        "paste" to "Paste", "open_file" to "Open file",
        "sub_url_hint" to "or a subscription URL: https://...",
        "group_hint" to "Group name (optional)",
        "no_server" to "No server selected",
        "timeout" to "timeout",
    ),
    "fa" to mapOf(
        "connected" to "متصل", "disconnected" to "قطع",
        "connected_for" to "مدت اتصال", "connect" to "اتصال", "disconnect" to "قطع اتصال",
        "this_phone" to "این گوشی", "tun_mode" to "حالت TUN", "local_proxy" to "پروکسی محلی",
        "import" to "وارد کردن", "servers" to "سرورها", "search_servers" to "جستجوی سرور",
        "test_all" to "تست همه", "all" to "همه",
        "split_title" to "تونل جدا (Split)",
        "split_desc" to "انتخاب کنید کدام اپ‌ها از پروکسی استفاده کنند و کدام مستقیم وصل شوند.",
        "split_off" to "خاموش", "only_listed" to "فقط اپ‌های انتخاب‌شده", "skip_listed" to "رد کردن اپ‌های انتخاب‌شده",
        "split_off_desc" to "همه اپ‌ها از پروکسی رد می‌شوند.",
        "only_listed_desc" to "فقط اپ‌های تیک‌خورده از پروکسی استفاده می‌کنند.",
        "skip_listed_desc" to "اپ‌های تیک‌خورده مستقیم وصل می‌شوند و بقیه از پروکسی.",
        "search_apps" to "جستجوی اپ", "installed_apps" to "اپ‌های نصب‌شده",
        "settings" to "تنظیمات", "language" to "زبان",
        "choose_language" to "زبان KasraNG را انتخاب کنید.",
        "theme" to "تم", "choose_theme" to "روشن یا تیره، یا طبق تنظیمات گوشی.",
        "default" to "پیش‌فرض", "light" to "روشن", "dark" to "تیره",
        "ping_method" to "روش پینگ", "url_test" to "تست URL", "real_delay" to "تأخیر واقعی",
        "save" to "ذخیره", "accent_color" to "رنگ اصلی",
        "accent_desc" to "رنگ دکمه‌ها، هایلایت‌ها و خط اتصال را عوض می‌کند.",
        "local_proxy_port" to "پورت پروکسی محلی", "dns_server" to "سرور DNS",
        "connect_auto" to "اتصال خودکار", "start_on_boot" to "شروع بعد از ری‌استارت",
        "pinned_notif" to "نوتیفیکیشن ثابت", "qs_tile" to "تایل تنظیمات سریع",
        "add_tile" to "افزودن تایل", "encrypt" to "رمزنگاری سرورهای ذخیره‌شده",
        "block_quic" to "بلاک QUIC (UDP 443)", "ipv6" to "IPv6",
        "verbose_log" to "لاگ مفصل", "permissions" to "دسترسی‌ها",
        "notifications" to "نوتیفیکیشن‌ها", "battery" to "بهینه‌سازی باتری",
        "allow" to "اجازه", "always_on" to "VPN همیشه روشن", "open" to "باز کردن",
        "log" to "لاگ", "copy" to "کپی", "clear" to "پاک کردن",
        "about" to "درباره", "developer" to "توسعه‌دهنده",
        "open_github" to "گیت‌هاب", "check_update" to "بررسی به‌روزرسانی",
        "import_servers" to "وارد کردن سرور", "paste" to "پیست", "open_file" to "باز کردن فایل",
        "group_hint" to "نام گروه (اختیاری)", "no_server" to "سروری انتخاب نشده",
        "timeout" to "تایم‌اوت",
    ),
    "zh" to mapOf(
        "connected" to "已连接", "disconnected" to "未连接", "connect" to "连接", "disconnect" to "断开",
        "servers" to "服务器", "settings" to "设置", "log" to "日志", "about" to "关于",
        "import" to "导入", "test_all" to "全部测试", "all" to "全部",
        "split_title" to "分流", "language" to "语言", "theme" to "主题",
    ),
    "ru" to mapOf(
        "connected" to "Подключено", "disconnected" to "Отключено", "connect" to "Подключить",
        "disconnect" to "Отключить", "servers" to "Серверы", "settings" to "Настройки",
        "log" to "Журнал", "about" to "О приложении", "import" to "Импорт",
        "test_all" to "Тест всех", "all" to "Все", "split_title" to "Раздельный туннель",
        "language" to "Язык", "theme" to "Тема",
    ),
)
