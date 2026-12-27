# KadooBerry 2.5

[Manual downloads](https://github.com/Ensanic/KadooBerry/releases) · [Stable downloads](https://github.com/Ensanic/KadooBerry/releases/latest) · [Wear OS setup](WEAR.md)

**Back up first.** Export an encrypted backup and keep the password. Version 2.5 carries what was tested as 3.0 Beta 1 to 5. If you have a 3.0 beta, install 2.5 once by hand, because the update check sees 3.0 as newer. Android uses the same package and signing certificate as 2.1.1. Returning to 2.1.1 can require uninstalling the app and restoring a backup.

Automatic checks stay on stable. In a beta, use **Check beta separately** in About on Android or Settings on desktop to look for newer beta builds. This checks the 20 most recent GitHub releases once. A beta must have a matching package and SHA-256 digest. Installation requires a separate click. Beta-to-beta delta packages are published when available; otherwise the full package is used. Android APKs are split by ABI, with a universal APK also provided.

## Choose a package

| Device | Package and limits |
| --- | --- |
| Android phone, tablet or TV | `KadooBerry-Android-Universal.apk`. TV navigation and folding layouts need physical-device testing. |
| Wear OS | `KadooBerry-WearOS.apk`. See [pairing, transfer and VPN consent](WEAR.md). Watch support is experimental. |
| Windows x64 | Use the offline installer for a machine without WebView2. Portable users need an existing WebView2 runtime. Extract the entire ZIP into a writable directory. Keep KadooBerryData when replacing the portable files. Saved credentials are tied to the Windows user. |
| macOS Intel and Apple Silicon | The DMG is attached separately when the macOS build finishes. Open the universal DMG and drag KadooBerry to Applications. This build is ad-hoc signed and has no Apple notarization. Gatekeeper may block it. Uses a local proxy with optional system HTTP/HTTPS proxy on the selected network service. No Mac TUN or system-wide traffic guarantee. |
| Linux x86-64 | AppImage, DEB, RPM and tar.gz packages. Use the same format as your current installation. |

## What changed since the 3.0 betas

* **Smaller files.** The TUIC and DNS over QUIC helper contains only the protocols it uses. The offline city map is stored compactly and gives the same answers. Everything still ships inside the app, so no CDN is needed.
* **Servers** has one search field, two main buttons and one row of filters. **Connect to first reply**, **Chain Tunnel** and **Clean up failed servers** are in the menu next to them. On Android, tap a ping result to test that server again. Favorites are in the server's own menu.
* **Tests** holds the leak, connection, speed and network path tests. Home keeps the leak test.
* **Settings** is one list of groups. On desktop, colors and text size are under **Display & accessibility**, and the PIN, activity history and diagnostics are under **Privacy & activity**.

## Map and network changes

The map shows the public address visible on the current connection. If another VPN is active, its exit can appear as the origin. Location is approximate and uses the bundled database. The app does not request GPS. With **Refresh map origin** enabled, the app can send a direct HTTPS request to Cloudflare for the origin while connected. Turn this setting off to prevent that direct lookup. Kill Switch and Ultra Low Usage disable connected origin checks. The exit lookup travels through the selected server.

Version 2.5 uses Xray 26.12.22. Saved proxy settings are converted to its new outbound format in memory. Backups retain their existing structure. Some older unencrypted VLESS and Trojan configurations may be rejected by the new core.

## Things to try

* **Home** offers layout presets, card ordering, visibility, preview and reset. The desktop floating panel has separate controls. Customize the accent, text size, navigation and in-app K or ک. The Android palette can also use Material You. Skip the first-run guide or replay it later.
* **Servers** supports country, protocol, text and group filters, first response, fastest selection and batch progress. Subscription cards show provider expiry in local time and the last successful fetch. Countdown updates do not download data. After renewing, refresh that subscription to get a new expiry. Expiry is unavailable if the provider omits it from the subscription-userinfo header. Ultra Low Usage pauses scheduled feed refresh.
* **Automation** supports local daily start and stop times while the app runs. Android can connect when Wi-Fi or mobile data becomes active. Optional checks rotate through favorites while disconnected. Sleeping devices can miss a schedule. A scheduled disconnect can expose direct traffic.
* **Diagnostics** show observed delays, missed probes, session history and a copyable summary. The missed probe percentage measures application tests, not individual network packets. The optional speed test sends about 5 MB through your connection to Cloudflare and includes connection setup time.
* **DNS and routing** include optional DNS over HTTPS for the tunnel. Configure a compatible resolver IP with a valid HTTPS certificate and the /dns-query endpoint. Service presets are editable domain lists with limited coverage. Domain blocking operates on proxy routing decisions.
* **Updates** show download progress, speed and verification. Desktop portable updates are manual.

## Additional controls

- Add #work or #video to a server note, separated by spaces. The tag filter supports English and Persian. Pick a country and choose **Stream in country** to test the matching servers and connect to the fastest reply. The country comes from the server label. A reply cannot guarantee access to a streaming catalog.
- **Clean up failed servers**, in the menu on Servers, is off by default. If enabled, three failed complete batch checks can remove a manually added server permanently. Each batch needs at least one successful server. Grouped, selected and favorite servers are excluded.
- Open **Tests** and run **Connection test** over an active tunnel to time TCP plus proxy CONNECT, TLS negotiation and HTTP response separately. TCP includes the local core's setup. On Android use the search button on Home to jump to tools, settings sections and server results.
- Desktop can pre-download stable packages and verify them in the background. The installer opens only after approval. Old cached packages are cleaned during later downloads.
- [Browser control and local automation](browser/README.md) require desktop pairing. The extension is supplied as source for Chromium browsers. Stop the local session to revoke all paired clients.

- Transfer encrypted backups between Android and desktop with an HTTPS WebDAV file URL. The initial transfer requires confirmation. Use separate account and backup passwords. Credentials are not written to disk. Transfers may use the system network. Disconnect before restoring.
- Android can switch launcher artwork, require the device screen lock for Settings, report hardware key protection and skip scheduled refreshes on metered networks. Diagnostics displays the default link MTU and Android VPN policy when available. It does not probe for leaks.
- Both apps can clear activity hourly. Android can warn about a DNS server change on the same network during a session. Desktop monitors changes to the configured resolver. Neither warning establishes a leak. Optional Android crash reports stay local and exclude exception messages.

- Paste a WireGuard configuration into the server importer. Include Address, AllowedIPs and Endpoint. Keepalive, optional preshared keys and MTU are supported. OS hooks, interface DNS and routing commands are ignored. Use the app settings for DNS. Up to 128 distinct peers share a single interface. The first endpoint is used for the list and latency checks.
- Domain blocking now also maps matching names to unspecified IP addresses in the tunnel resolver. Applications with independent encrypted DNS can bypass DNS filtering.
- Privacy mode suspends new app logs, server health records, timeline events, graph samples and desktop Discord updates. Existing history, data budgets and OS records are separate.
- Desktop Settings can use a local PIN to discourage casual access. This only gates the Settings screen. The PIN does not encrypt profile files. Choosing K or ک also changes the running window and tray icons. High contrast and reduced motion are optional. The floating window opens on the main window's display and can recover after a monitor disconnect.

- On Windows and Android, open Network path while disconnected to run five ICMP echo requests, a numeric trace capped at 16 hops, or an IPv4 packet size check. The OS sends these to 1.1.1.1 over the system route. Some Android builds lack the required ping flags. A missing reply can indicate rate limiting. The largest acknowledged size is a lower bound, not an exact path MTU. These checks do not measure each VPN server.
- Windows checks installed Kill Switch filter IDs, actions and sublayer on status refresh, at most every 30 seconds. An alert appears if verification fails. This does not intentionally break a tunnel or prove that traffic cannot leak.

- Android metered data saving also pauses automatic map lookups, disables speed tests and limits automatic update checks to once a day. You can share a redacted crash report through Android's share sheet after reviewing it.
- Installed Windows copies can skip the setup wizard on stable updates after clicking Update. The system permission prompt still applies. Disconnect VPN and standalone DNS first. Reopen the app after setup finishes.

## VPN bridge and Tests

Select VPN bridge on Home and connect to a configuration. In the second VPN client, manually set its upstream proxy to the displayed loopback HTTP or SOCKS5 endpoint. Use a compatible transport and exclude KadooBerry and Xray from the second VPN where supported. Bridge mode does not install a competing TUN, change the system proxy or share a LAN listener. Configured Direct exceptions are skipped and private destinations are blocked. Other local apps can also use the listener. A VPN client with no upstream proxy support cannot use this mode directly. The second VPN controls its own routing and leak protection.

System proxy uses the desktop OS proxy integration. Android opens Wi-Fi settings for manual setup. Remove the Wi-Fi proxy before disconnecting. Apps that ignore the system proxy use their own route.

Tests compares browser DNS and WebRTC against the KadooBerry tunnel, including a regular connection lookup where available. In bridge mode the browser may be on a different route. Missing results are inconclusive. IP quality checks use three tunnel lookups to measure observed address stability, median HTTPS response time and variation. Results do not establish IP reputation or guarantee streaming playback.

## Chain Tunnel

In Servers, open Chain Tunnel. Add at least two different compatible servers in order, then choose Connect chain. Drag tiles on desktop or use the arrows on either platform. The first server is the entry and the last is the exit. Reverse changes the order before connecting. Disconnect to edit the route or turn it off. Only local server IDs are stored for this route. Imported backups do not carry a chain.

The app compiles the route into Xray outbounds using [dialerProxy](https://github.com/XTLS/Xray-core/blob/main/infra/conf/xray.go). The chain accepts TCP-compatible VMess, VLESS, Trojan, Shadowsocks, SOCKS and HTTP configurations. Each hop must support the next transport. There is no fixed hop count in the editor. Latency and resource use increase with each hop. Missing entries prevent the next connection. Automatic failover is suspended. Direct and blocked split-routing rules still apply.

Access checks contact YouTube, Telegram Web, X or Instagram only when selected. An HTTPS response or normal site redirect does not guarantee sign-in, video playback or native app access.

## Optional WebDAV session sync

After a confirmed upload or restore, enable session sync using the checkbox on the transfer form. The app keeps the credentials in memory until sync stops or the process exits. It checks every five minutes while foregrounded, disconnected and outside privacy or data saving mode. Local changes trigger an encrypted upload using If-Match. A different remote version stops sync instead of automatically replacing local data. The server must support strong ETags and honor conditional requests. Review remote changes through Restore. Back up local edits before restoring. Stopping sync cannot recall a request already sent.

## TUIC v5

Import a tuic:// link with a UUID and password. Recognized parameters include sni, alpn, congestion_control and udp_relay_mode. Certificate verification stays enabled. TUIC is a single-server transport and is excluded from the chain editor. The bundled helper runs for TUIC sessions and URL checks, or separately for DNS over QUIC. Its authenticated loopback listener closes with the connection. Switching protected transports on Windows requires a disconnect first.

## UDP priority

Gaming enables UDP priority. You can also select it in network settings. Reconnect to apply. Linux and Android use SO_PRIORITY on compatible Xray UDP sockets. On Windows an elevated session requests DSCP 40 through a temporary ActiveStore policy for the active engine executable. A companion removes the policy when the app closes its pipe. If permissions or QoS support are missing, the session can continue without prioritization. Networks can ignore priority markings. TCP transports do not become UDP. macOS has no priority toggle.

## Tunnel DNS over QUIC

Enable this option to use AdGuard DNS for tunnel DNS questions. It replaces the resolver selection for this session and is mutually exclusive with DNS over HTTPS. A local helper wraps queries in QUIC with certificate verification for dns.adguard-dns.com. Xray sends the resulting packets to 94.140.14.14 on UDP 853 through the selected tunnel. If UDP is blocked, switch to DoH manually. Existing separate routes for update lookups and initial server resolution are unchanged.

Server tags have a separate field in Edit server and travel with encrypted backups. Existing hashtags in notes still work.

## Remaining work

Version 2.5 covers part of the v3 roadmap. Features differ by platform.

- Network tools still need per-server packet loss measurement and end-to-end kill-switch verification.
- Profiles and filters cover some gaming and streaming needs. Streaming playback verification is pending. The JSON editor handles a single outbound.
- Automatic merging across devices and automatic anonymous crash reporting are pending. No new crash collection service is enabled.
- App battery usage opens Android's estimate. Comprehensive accessibility and monitor testing, guaranteed hardware-backed keys and unattended installation are unfinished. Shortcuts and startup support depend on the OS.
- CI builds do not verify watch pairing, TV remote input, real-world VPN routing or a notarized Mac install. Test on a secondary device before relying on it.

## Release maintenance

Use **beta** for prereleases and **main** for stable releases. Android 2.1.1 has versionCode 18. The first tag reserved code 100. Betas 2 to 5 use 101 to 104, 2.5.0 uses 105, 2.5.1 uses 106, 2.5.2 uses 107, 2.5.3 uses 108, 2.6.0-beta.1 uses 109, and 2.6.0 uses 110. Give every later release a higher code than all before it, whatever its version name.
