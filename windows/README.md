# KadooBerry for Windows

The Windows client uses Rust and Tauri 2. HTML, CSS, JavaScript and vector artwork live in `web/`. The frontend runs in the local WebView2 window. There is no npm step, hosted frontend or external asset service.

## Runtime

The Windows installers include [Xray-core](https://github.com/XTLS/Xray-core/releases) and Wintun. Standard setup includes Microsoft's WebView2 bootstrapper, which downloads the runtime if needed. Choose the offline installer to include the full runtime. Both offer a desktop shortcut. [Windows TUN](https://xtls.github.io/en/config/inbounds/tun.html) requires administrator access.

The update banner checks GitHub Releases for new stable versions. Selecting Update downloads the standard installer, verifies its SHA-256 digest and starts setup. Accepting setup closes the app and ends any active tunnel.

Local proxy mode starts SOCKS5 and HTTP on loopback. Applications must use those ports to participate. You can optionally set the Windows system proxy. TUN routes device traffic through a virtual adapter. Its SOCKS5 and HTTP listeners are off by default. In Settings → Proxy access, each mode has its own LAN switch. Sharing exposes both unauthenticated ports on every IPv4 interface.

The Xray version is pinned with checksums in [`scripts/core.env`](../scripts/core.env) and shared with Android, so users get a new core only with an app update. When preparing a release, run `scripts/update-core.sh`. It moves both platforms to the latest stable core built from the same commit, and the tests then check that core against every kind of configuration the app writes. Release builds stop if the core is behind.

## Behavior

- Import VLESS, VMess, Trojan, HTTP, SOCKS, WireGuard, Hysteria 2, and SIP002 Shadowsocks links, HTTPS subscriptions, plain or base64 subscription bodies, Clash YAML, sing-box, or supported Xray JSON outbounds. Paste text, open a local file, or enter an HTTP or SOCKS proxy by hand.
- The selected profile and rules are stored in a Windows DPAPI-protected file. The core receives its configuration through a pipe. KadooBerry shows readiness when the bundled Xray process reports startup. A server may still be unreachable. The latency check measures a TCP connection to its endpoint or probes through a disposable proxy.
- Pause stops the core and retains the selection. Resume starts a fresh session. The system tray keeps KadooBerry accessible, and an optional disconnect timer stops the session automatically. Switching a server or saving changed network settings while connected restarts the core. Traffic may go directly during interruptions.
- In DNS, save and name your own servers. With TUN on, the app tests the server through your VPN before using it there. Otherwise it runs on its own, without a VPN. This needs administrator approval, and systemd-resolved on Linux.
- In Split tunneling, add individual IPs, CIDRs, countries, or direct/blocked domains, or transfer routing presets between devices, then select **Save rules**. The client embeds the [shared local data](../IP-DATA.md) at compile time. Windows app rules use executable names and apply to the TUN inbound. See [Xray routing](https://xtls.github.io/en/config/routing.html).
- The Windows controls are in the app. Notification shade actions and the Quick Settings tile belong to Android.

## Source layout

| Path | Responsibility |
|---|---|
| `src/main.rs` | Desktop commands and profile selection |
| `src/engine.rs` | Core lifecycle and routing |
| `src/logs.rs` | Bounded activity log with levels |
| `src/leak.rs` | Public IP lookup, DNS and WebRTC leak test |
| `src/profile.rs` | Imports, preferences and IP validation |
| `src/storage.rs` | Windows profile storage |
| `src/subscriptions.rs` | HTTPS subscription fetch and group sync |
| `src/system.rs` | System tray, startup registration, elevation, and monitor |
| `web/` | Local UI and themes |

For development, keep this directory inside the KadooBerry source tree. Rust includes the country catalog and binary data from `../app/src/main/assets/`. The project targets Windows with the MSVC Rust toolchain. Cargo metadata and formatting checks do not start a build.
