# KasraNG

Kasra's own Android VPN client — a clean-room recreation of the LumenNG
feature set and UI layout, written from scratch in Kotlin + Jetpack Compose.
Package: `ir.kasra.kasrang`.

Core: **Xray-core** via [AndroidLibXrayLite](https://github.com/2dust/AndroidLibXrayLite)
(`libv2ray.aar`, MPL-2.0). TUN mode uses Android `VpnService` and passes the
TUN fd to Xray's built-in `tun` inbound; Local proxy mode exposes SOCKS5
(default 10808) + HTTP (port + 1) on 127.0.0.1.

## Design

Full **Liquid Glass** (iOS 26 style): layered glass material — diagonal
frosted fill, specular rim brightest at the top edge, inner meniscus
highlight, accent-tinted ambient shadow — over a deep aurora backdrop with
film grain and vignette. Settings → Appearance → **Liquid Glass** slider
(0–100) adjusts glassiness live app-wide; the accent color tints the glass.
Typography is bundled **Inter** (400/500/600/700) with tight tracking on
headings; **JetBrains Mono** for log, ping and addresses. English-only UI,
LTR. Works on all API levels without backdrop-blur support.

## Features

- 6 tabs: Home, Servers, Split tunneling, Settings, Log, About
- Home: connection diagram (phone → TUN/Local proxy → server), session timer,
  ping, big power button, TUN ⇄ Local proxy pill toggle, security card,
  Import button
- Servers: search, subscription filter chips, Test all + per-server ping
  (URL test through the core, or real TCP delay), delete, subscription
  refresh / delete, selected highlight, protocol badges
- Import: vless / vmess / trojan / ss / socks / hysteria2 / wireguard links,
  subscription URLs (base64 or plain), Clash YAML, Xray JSON, sing-box JSON,
  paste / open file, group name, auto-detect hint. Also handles
  `vless://` etc. deep links.
- Split tunneling: off / only listed apps / skip listed apps, app search
- Settings: theme, Liquid Glass intensity, accent colors, ping method +
  test URL, accent colors, local proxy port, DNS server, connect
  automatically, start on boot, pinned notification, Quick Settings tile,
  encrypt saved servers (Android Keystore AES-GCM), block QUIC, IPv6,
  verbose log, permissions (notifications / battery / always-on VPN)
- Log: live core log with Copy / Clear
- About: Kasra Borjloo GitHub card + avatar, Open GitHub, Check for update
  (GitHub releases of Kasra-Borjloo/KasraNG)
- Foreground-service notification with Disconnect while connected

## Build

Requirements: JDK 17, Android SDK platform 35 + build-tools 35.

```bash
./scripts/download-core.sh        # fetches app/libs/libv2ray.aar (~62 MB)
./gradlew assembleDebug           # or: gradle assembleDebug
# APK: app/build/outputs/apk/debug/app-debug.apk
```

`local.properties` must point at your SDK (`sdk.dir=...`) if `ANDROID_HOME`
is not set.

## Status

`assembleDebug` builds and the APK is verified (package, services, native
core libs for arm64-v8a / armeabi-v7a / x86_64, debug signature). It has
**not been run on a real device yet** — first install is the real test,
especially TUN mode, subscription refresh, split tunneling, QS tile and
start-on-boot. If TUN misbehaves, try Local proxy mode first to check the
server config itself.

## Notes / known limitations

- Hysteria2 and WireGuard outbounds are generated for Xray-core; Hysteria2
  needs a recent core (the bundled one is). Not device-tested yet.
- Ping "Real Delay" is a TCP connect time; "URL Test" runs a throwaway core
  instance and times a real request through the server.
- Split tunneling applies to TUN mode (Android `VpnService` per-app rules);
  in Local proxy mode it has no effect, same as most clients.
- The debug APK is signed with the debug key; install with
  `adb install KasraNG-debug.apk` or copy it to the phone and tap it
  (allow install from unknown sources).
