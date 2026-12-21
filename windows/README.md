# KadooBerry for Windows

The Windows client uses Rust and Tauri 2. HTML, CSS, JavaScript and vector artwork live in `web/`. The frontend runs in the local WebView2 window. There is no npm step, hosted frontend or external asset service.

## Runtime

The source distribution excludes compiled programs. A working installation needs the Windows WebView2 runtime and a compatible [Xray-core executable](https://github.com/XTLS/Xray-core/releases) named `xray.exe` beside KadooBerry. For [Windows TUN](https://xtls.github.io/en/config/inbounds/tun.html), use a core with automatic interface binding and routing support, its required Wintun components, and administrator access. The client never downloads an executable or requests elevation automatically.

Local proxy mode starts SOCKS5 and HTTP on loopback. Applications must use those ports to participate. It leaves Windows proxy settings unchanged. TUN mode asks the core to route IPv4 and IPv6 through a virtual adapter.

## Behavior

- Import VLESS, VMess, Trojan, SOCKS, WireGuard, Hysteria 2, and SIP002 Shadowsocks links, HTTPS subscriptions, plain or base64 subscription bodies, Clash YAML, sing-box, or supported Xray JSON outbounds. Paste text or open a local file.
- The selected profile and rules are stored in a Windows DPAPI-protected file. The core receives its configuration through a pipe. KadooBerry shows readiness when the local listener responds. A server may still be unreachable. The latency check measures a TCP connection to its endpoint or probes through a disposable proxy.
- Pause stops the core and retains the selection. Resume starts a fresh session. The system tray keeps KadooBerry accessible, and an optional disconnect timer stops the session automatically. Switching a server or saving changed network settings while connected restarts the core. Traffic may go directly during interruptions.
- In Split tunneling, add individual IPs, CIDRs, countries, or direct/blocked domains, or transfer routing presets between devices, then select **Save rules**. The client embeds the [shared local data](../IP-DATA.md) at compile time. Windows app rules use executable names and apply to the TUN inbound. See [Xray routing](https://xtls.github.io/en/config/routing.html).
- The Windows controls are in the app. Notification shade actions and the Quick Settings tile belong to Android.

## Source layout

| Path | Responsibility |
|---|---|
| `src/main.rs` | Desktop commands and profile selection |
| `src/engine.rs` | Core lifecycle, routing and bounded activity log |
| `src/profile.rs` | Imports, preferences and IP validation |
| `src/storage.rs` | Windows profile storage |
| `src/subscriptions.rs` | HTTPS subscription fetch and group sync |
| `src/system.rs` | System tray, startup registration, elevation, and monitor |
| `web/` | Local UI and themes |

For development, keep this directory inside the KadooBerry source tree. Rust includes the country catalog and binary data from `../app/src/main/assets/`. The project targets Windows with the MSVC Rust toolchain. Cargo metadata and formatting checks do not start a build.
