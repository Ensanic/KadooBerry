<p align="center">
  <a href="https://kasra-borjloo.github.io/KadooBerry/"><img src="docs/og.png" width="780" alt="KadooBerry — open-source VPN client for Android, Windows and Linux"></a>
</p>

<p align="center">
  <a href="BETA.md"><strong>3.0 Beta 5 and known limitations</strong></a> ·
  <a href="README.fa.md" lang="fa" dir="rtl"><strong>راهنمای فارسی</strong></a> ·
  <a href="https://github.com/Kasra-Borjloo/KadooBerry/releases/latest"><strong>Latest release</strong></a> ·
  <a href="https://kasra-borjloo.github.io/KadooBerry/#install">Installation guide</a> ·
  <a href="https://github.com/Kasra-Borjloo/KadooBerry/actions/workflows/build.yml">Builds</a> ·
  <a href="LICENSE">GPL-3.0-or-later</a>
</p>

# KadooBerry · کدوبری

KadooBerry is an [Xray-core](https://github.com/XTLS/Xray-core) client for people who want to choose which traffic uses their VPN. It speaks English and Persian. Connect to your own servers, keep selected apps or destinations on your regular connection, and test a routing rule before you rely on it.

**Bring a server link, subscription URL, or configuration file.** KadooBerry includes no VPN service or server list. You can use it without a KadooBerry account.

## Install

Open the [latest GitHub release](https://github.com/Kasra-Borjloo/KadooBerry/releases/latest) and choose an asset for your device. KadooBerry was previously named **KasraNG**. The desktop profile location and portable backup format are compatible with earlier releases. Android users upgrading from 2.0.1 or earlier can follow the migration steps below.

| Platform | Download | First launch |
| --- | --- | --- |
| Android 8 or later | `.apk` | Install the APK and approve the VPN prompt when connecting. Allow notifications for pause and disconnect controls. |
| Windows 10 or 11, x64 | `Setup.exe` or `Offline.exe` | Both include Xray and Wintun. Setup fetches WebView2 only if missing. Offline includes it. Select the desktop shortcut during setup if you want one. |
| Linux, x86-64 | `.deb`, `.rpm`, `.AppImage` or `.tar.gz` | Use your package manager, make the AppImage executable, or extract the archive. The desktop UI uses GTK 3 and WebKitGTK 4.1. |
| macOS, Intel and Apple Silicon (3.0 beta) | `.dmg` | Beta only, attached to prereleases when the macOS build finishes. System-proxy mode, no TUN. See [BETA.md](BETA.md). |
| Wear OS (3.0 beta) | `KadooBerry-WearOS.apk` | Beta only and experimental. See [WEAR.md](WEAR.md) for pairing and installation. |

Each release includes `SHA256SUMS.txt`. Compare the hash of your download with its entry using `Get-FileHash` in PowerShell or `sha256sum` on Linux.

### Move from Android 2.0.1 or earlier

Android 2.0.2 uses the application ID `com.kadooberry.app`. Install the new APK alongside the old app. In the old app, open **Settings → Backups & security → Encrypted backup** and save a backup. Disconnect the old VPN, then open the new app and restore that file with the same password. Check that your servers and rules are present before removing the old app. Android permissions, shortcuts, widgets, and local subscription history are set up separately.

### Updates

KadooBerry checks GitHub for stable releases when opened and about every five minutes while in the foreground. Returning to the app also triggers a check if at least one minute has passed. Choose **Update** to install. When GitHub has a smaller delta for your exact version and the app has the matching original package, KadooBerry downloads the delta and verifies the rebuilt package against the new release. Otherwise it downloads the full package. Android also checks the app signing certificate. On Windows, deltas need the matching Setup file from a prior in-app update. Linux deltas use the installed AppImage. Approve the system installer when prompted.

Dismiss the banner to skip that version. You can still check manually in **About** on Android or **Settings** on desktop. Ultra Low Usage checks at most once every 24 hours while the app is open. Checks and downloads use the direct connection and can fail if GitHub is unreachable on that network. If you have an earlier version, install v1.4.0 from [Releases](https://github.com/Kasra-Borjloo/KadooBerry/releases/latest) first.

## Make your first connection

1. Open **Import**. Paste a link or subscription, or open a local configuration file.
2. Select a server in **Servers**. Test latency there to compare them, or sort them by ping.
3. Choose **TUN** to route device traffic, or **Local proxy** for apps you configure to use the HTTP or SOCKS proxy.
4. Select **Connect**. The dashboard shows the active server, your public IP address and country, session time and traffic. Pause stops the tunnel, so traffic can go directly until you resume.

Supported imports include VLESS, VMess, Trojan, Shadowsocks, HTTP, SOCKS, Hysteria 2, WireGuard and TUIC v5 links, WireGuard configuration files, plus supported entries in Clash YAML, Xray JSON and sing-box JSON.

### Connect through an HTTP or SOCKS proxy

Paste a link such as `http://user:password@host:8080`, `https://host:443` or `socks5://user:password@host:1080`, or choose **Import → Manual proxy** and fill in the address. An `https://` address with a path is read as a subscription. The proxy then works like any other server, in TUN or Local proxy mode.

- HTTP proxies carry TCP only. SOCKS5 carries UDP when the proxy allows it.
- Only HTTPS proxies encrypt the connection to the proxy itself.
- If the proxy is an app on the same device, exclude that app from the tunnel in **Split**. Otherwise its own traffic loops back into TUN.

### Proxy access

Open **Settings → Proxy access**. TUN leaves SOCKS5 and HTTP off by default. Enable the TUN proxy to use both on this device. Local proxy mode always runs both services. The default addresses are `127.0.0.1:10808` for SOCKS5 and `127.0.0.1:10809` for HTTP.

Each mode has its own LAN switch. Sharing opens both ports on all IPv4 interfaces without a password. Use it only on a trusted network. Turning off the TUN proxy clears its LAN permission. Restoring a backup turns off the TUN proxy and both LAN switches.

### Custom DNS

Open **DNS**, choose **Add DNS** and enter a name and a primary IPv4 or IPv6 address. A secondary address is optional. Then select **Connect** next to a saved server.

- **With TUN on**, KadooBerry tests the DNS through your VPN server and uses it inside the VPN if it answers. If it cannot work there, as with a router address such as `192.168.1.1`, the app explains why and offers to disconnect the VPN.
- **With the VPN off or in Local proxy mode**, the DNS runs on its own. Only name lookups change: your IP address stays the same and your traffic is not encrypted.

On its own, a DNS needs administrator approval on Windows and Linux. Linux also needs systemd-resolved. DNS over HTTPS and DNS over TLS addresses are not supported.

## Choose what goes through the tunnel

For example, to reach German IP ranges directly, open **Split → IP ranges**, select **Germany (DE)** for bypass, save if prompted and reconnect. The rest of your traffic follows your other rules. Use **Test route** to check a destination.

- **Direct** sends traffic over your normal connection. The destination can see your regular IP address.
- **VPN** sends traffic through the selected server.
- **Blocked** stops matching requests.

You can also select apps in TUN mode, enter IPv4 or IPv6 ranges, and set domain rules. Country matching uses a [bundled DB-IP snapshot](IP-DATA.md) with 250 countries and territories. It needs no GPS or remote lookup. A server’s IP location may differ from the location of the site’s owner.

<p align="center">
  <img src="docs/assets/en/routing.webp" width="63%" alt="Desktop country and IP routing rules">
  <img src="docs/assets/en/android.webp" width="22%" alt="Android session dashboard">
</p>

## Stay protected when the connection drops

Open **Settings → Connection protection**.

- **Kill Switch** is off by default. In TUN mode it holds back traffic if the VPN drops, until it returns or you disconnect. Pause and Disconnect lift it. On Windows and Linux your local network stays reachable, and the block ends if KadooBerry itself closes. Linux needs the `nftables` package. On Android, apps that skip the VPN stay online. To block traffic even when KadooBerry is not running, turn on Always-on VPN in Android's settings.
- **Auto Reconnect** is on by default. It notices a stopped core or a server that no longer answers, and tries again with growing pauses. With failover on, it moves to your other servers after two attempts. Idle connections are checked with a small request to your latency test URL. Ultra Low Usage pauses these checks.

On Android, **Settings → Backups & security → App lock** asks for your fingerprint, face or screen lock when you open the app.

## Check your address and test for leaks

The home screen shows the IP address and country that other sites see: your regular address when disconnected, the VPN server’s when connected.

Select **Leak test** while connected to check whether your default browser reveals your real address or DNS servers. A test page opens in the browser for about ten seconds and the result appears in the app. The test contacts bash.ws, Cloudflare and Google.

## Discord Rich Presence

On Windows and Linux, open **Settings → Discord Rich Presence**. Preview the fields and enable sharing if you want other Discord users to see your activity. The feature is off by default and requires the Discord desktop app. Choose whether to show country, recent latency, mode, elapsed time, transfer rates and a download button. Country comes from the server label. The integration never publishes the raw server label, address or credentials. Disconnecting hides the activity by default.

## Language and help

KadooBerry is available in English and Persian on Android, Windows and Linux. It follows your system language until you choose one in **Settings → Language**. Persian uses the bundled [Dastkhat](https://github.com/dastyar-io/dastkhat-font) font under the [SIL Open Font License](licenses/FONT-LICENSE-Dastkhat.txt).

Every setting has an **ⓘ** button that explains it. Point at it on the desktop, or tap it on Android.

For contributors: the English text in the code is the translation key. Add its Persian line to [`windows/web/i18n/fa.json`](windows/web/i18n/fa.json) and the explanation of a new setting to [`help.json`](windows/web/i18n/help.json). Android and the desktop share both files.

## Daily use

- Save connection profiles, refresh subscriptions and enable automatic failover.
- Import a server or subscription by copying its link: KadooBerry offers to import it when you open the app. On Android you can also scan a QR code with the camera or from a picture.
- Select a subscription on **Servers** and open **Subscription history** to review the last five server changes and restore the list from before any of them. Restores also create a history entry. Quota and expiry still come from the provider. History stays in local profile storage.
- See the remaining traffic and expiry date of each subscription, when the provider reports them. KadooBerry warns you from three days before expiry, or when 90% of the traffic is used.
- Sort servers by ping in **Servers**. Test them first; servers that did not answer go last.
- Track traffic and set server budgets. Ultra Low Usage mode pauses background checks and traffic tracking.
- Filter the activity log by level, source or text, and choose how much Xray writes to it in **Log level**.
- Control a session from Android’s notification, Quick Settings tile or widget, or use the desktop tray and mini dashboard.
- Export an encrypted backup to move profiles and routing rules between devices. Keep the backup password somewhere safe.

### 3.0 beta

The current prerelease line is **3.0.0-beta.5**. It adds a Wear OS app with phone/watch linking, sync and a shared widget, a macOS universal DMG (system-proxy mode), ordered multi-hop chain tunnels, local VPN bridge and system proxy modes, TUIC v5, WireGuard file import, server tags and global search, encrypted WebDAV backup and session sync, a leak and IP quality tab, automation and scheduling, appearance controls and dashboard layouts. Android beta APKs are split by ABI, and beta updates can use smaller delta packages. Details and limitations are in [BETA.md](BETA.md); back up before installing a beta.

## Build from source

Run commands from the repository root. The [build workflow](.github/workflows/build.yml) lists the tools and checks used to package each platform. The [download site](docs/) is served directly from this repository.

### Android

Use JDK 17, Android SDK 35 and Build Tools 35.0.0. Set `ANDROID_HOME` or put `sdk.dir` in an untracked `local.properties`.

```sh
bash scripts/download-core.sh
./gradlew testDebugUnitTest lintDebug assembleDebug
```

On Windows use Git Bash for the download script and `gradlew.bat` for Gradle. The APK is written to `app/build/outputs/apk/debug/`.

### Windows and Linux

Both platforms share the [Rust and Tauri desktop client](windows/). Use stable Rust and the platform dependencies listed in CI. For Windows, install the MSVC build tools and Inno Setup 6.

```sh
cargo test --locked --manifest-path windows/Cargo.toml
```

Run `./windows/package.ps1` in Windows PowerShell or `bash linux/package.sh` on Linux to fetch the core, run the integration tests and generate packages in `build/dist/`.

## Contributing

Include your OS, app version and steps to reproduce when [reporting a bug](https://github.com/Kasra-Borjloo/KadooBerry/issues). Remove subscription URLs, credentials and private server details from logs and screenshots. For changes to routing, include a sample destination and the expected route.

## License and credits

KadooBerry’s original code is licensed under the [GNU GPL version 3 or later](LICENSE). Third-party code, fonts and data retain their own licenses.

- Developed by [Kasra Borjloo](https://github.com/Kasra-Borjloo) and [Sadra Khosravi](https://github.com/Sadra-Khosravi).
- [sing-box](https://github.com/SagerNet/sing-box/tree/v1.14.11) provides TUIC v5 via the [transport helper](transport/). Its [license](licenses/SING-BOX.txt) is included in the app packages. Building the helper requires Go 1.26 and, for Android, a Linux host with ANDROID_NDK_HOME set. Run `bash transport/build.sh android` before Gradle when packaging manually.
- [Xray-core](https://github.com/XTLS/Xray-core) and [AndroidLibXrayLite](https://github.com/2dust/AndroidLibXrayLite) power the network engine.
- [DB-IP](https://db-ip.com/) provides the [country data](IP-DATA.md). [Twemoji contributors](windows/web/flags/CREDITS.txt) provide the flag artwork. Both use [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). The Iran flag is modified to plain stripes, as described in the flag notes.
- [Inter](licenses/FONT-LICENSE-Inter.txt), [Dastkhat](licenses/FONT-LICENSE-Dastkhat.txt) and [JetBrains Mono](licenses/FONT-LICENSE-JetBrainsMono.txt) are bundled under the SIL Open Font License.
