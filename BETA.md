# KadooBerry 3.0 Beta 1

[Manual downloads](https://github.com/Kasra-Borjloo/KadooBerry/releases/tag/v3.0.0-beta.1) · [Stable downloads](https://github.com/Kasra-Borjloo/KadooBerry/releases/latest) · [Wear OS setup](WEAR.md)

**Back up first.** Export an encrypted backup and keep the password. Beta 1 replaces the installed app and can write new settings. Android uses the same package and signing certificate as 2.1.1. Returning to 2.x can require uninstalling the beta and restoring a backup.

Automatic checks stay on stable. In Beta 1, use **Check beta separately** in About on Android or Settings on desktop to look for newer beta builds. This checks the 20 most recent GitHub releases once. A beta must have a matching package and SHA-256 digest. Installation requires a separate click. The first beta is distributed as full packages.

## Choose a package

| Device | Package and limits |
| --- | --- |
| Android phone, tablet or TV | `KadooBerry-Android-Universal.apk`. TV navigation and folding layouts need physical-device testing. |
| Wear OS | `KadooBerry-WearOS.apk`. See [pairing, transfer and VPN consent](WEAR.md). Watch support is experimental. |
| Windows x64 | Use the offline installer for a machine without WebView2. Portable users need an existing WebView2 runtime. Extract the entire ZIP into a writable directory. Keep KadooBerryData when replacing the portable files. Saved credentials are tied to the Windows user. |
| macOS Intel and Apple Silicon | Open the universal DMG and drag KadooBerry to Applications. This build is ad-hoc signed and has no Apple notarization. Gatekeeper may block it. Uses a local proxy with optional system HTTP/HTTPS proxy on the selected network service. No Mac TUN or system-wide traffic guarantee. |
| Linux x86-64 | AppImage, DEB, RPM and tar.gz packages. Use the same format as your current installation. |

## Things to try

* **Home** offers layout presets, card ordering, visibility, preview and reset. The desktop floating panel has separate controls. Customize the accent, text size, navigation and in-app K or ک. The Android palette can also use Material You. Skip the first-run guide or replay it later.
* **Servers** supports country, protocol, text and group filters, first response, fastest selection and batch progress. Subscription cards show provider expiry in local time and the last successful fetch. Countdown updates do not download data. After renewing, refresh that subscription to get a new expiry. Expiry is unavailable if the provider omits it from the subscription-userinfo header. Ultra Low Usage pauses scheduled feed refresh.
* **Automation** supports local daily start and stop times while the app runs. Android can connect when Wi-Fi or mobile data becomes active. Optional checks rotate through favorites while disconnected. Sleeping devices can miss a schedule. A scheduled disconnect can expose direct traffic.
* **Diagnostics** show observed delays, missed probes, session history and a copyable summary. The missed probe percentage measures application tests, not individual network packets. The optional speed test sends about 5 MB through your connection to Cloudflare and includes connection setup time.
* **DNS and routing** include optional DNS over HTTPS for the tunnel. Configure a compatible resolver IP with a valid HTTPS certificate and the /dns-query endpoint. Service presets are editable domain lists with limited coverage. Domain blocking operates on proxy routing decisions.
* **Updates** show download progress, speed and verification. Desktop portable updates are manual.

## Remaining work

This first beta covers part of the v3 roadmap. Features differ by platform.

- Network tools still need separate TCP, TLS and HTTP timings, packet loss measurement, tunneled DNS over QUIC, DNS-level tracker filtering, automatic kill-switch verification, DNS-change alerts, traceroute and MTU diagnostics. The bundled [Xray implementation](https://github.com/XTLS/Xray-core/blob/676eaf66f8f05d4d558ee7a74b4736623d3feeb9/app/dns/nameserver.go) supports local QUIC DNS only.
- Profiles and filters cover some gaming and streaming needs. Dedicated UDP prioritization, streaming verification, expanded WireGuard support, TUIC, independent tags and automatic deletion of failed servers are pending. The JSON editor handles a single outbound.
- Encrypted backups transfer settings manually. Continuous cross-platform or cloud sync, a local automation API, browser extension and anonymous crash reporting are pending. No new crash collection service is enabled.
- App battery usage opens Android's estimate. Additional data saving, universal search on Android, launcher icon switching, comprehensive accessibility and monitor testing, PIN protection for settings, guaranteed hardware-backed keys, full private sessions and silent installation are unfinished. Shortcuts and startup support depend on the OS.
- CI builds do not verify watch pairing, TV remote input, real-world VPN routing or a notarized Mac install. Test on a secondary device before relying on this beta.

## Release maintenance

Use **beta** for prereleases and **main** for stable releases. Android 2.1.1 has versionCode 18. Reserve 19–99 for stable 2.x fixes. Beta 1 starts at 100. Increment for each subsequent beta, then give stable 3.0 a higher code than every published beta.
