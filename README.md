# KasraNG

KasraNG is an Android VPN client in Kotlin and Jetpack Compose with a companion [Rust desktop client for Windows](windows/README.md). Both use Xray-core and the same [offline country database](IP-DATA.md).

## Android

The Material 3 interface follows the system theme or uses an explicit light or dark theme. Accent colors are configurable. Inter and JetBrains Mono are bundled with their licenses.

- **Home** shows session changes, server, elapsed time, latency and connection mode. Select the server row to change servers.
- **Servers** supports import, search, group filters, selection, individual tests, batch testing and subscription management. Selecting a different server while connected restarts the session with that server.
- **Split** has independent Apps and IP ranges tabs. App inclusion and exclusion apply in TUN mode. IP destinations apply to traffic handled by the core in both modes.
- **Settings** includes appearance, network preferences, connection behavior and permissions. Log and About are available from the toolbar.
- The connection notification offers **Pause**, **Resume** and **Disconnect**. Allow notifications and enable the Connection channel for controls in the notification shade. Pinning a shortcut while disconnected is optional. The Quick Settings tile reflects session state.

Pause stops the connection. Traffic can go directly until you resume. Switching servers also interrupts the connection. The app reports core startup and failure separately from the server latency check.

### Destination examples

Open **Split → IP ranges** and search for Germany or DE. Select Germany and reconnect. Destination addresses in the local DE group now use the direct outbound. Alternatively enter an IPv4 or IPv6 address or a CIDR range. Uncheck a country or remove a range to reverse the exception. Android saves changes immediately and applies them on the next connection.

Direct destinations can see your regular IP address. Resolver traffic has its own routing rules. A country's IP allocations are an approximation of location. The offline snapshot comes from [DB-IP](https://db-ip.com/db/download/ip-to-country-lite) under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). See [provenance and verification](IP-DATA.md).

### Android development

Use JDK 17, Android SDK 35 and build-tools 35.0.0. Set `ANDROID_HOME` or specify `sdk.dir` in your local `local.properties`. The app uses [AndroidLibXrayLite](https://github.com/2dust/AndroidLibXrayLite) and package `ir.kasra.kasrang`.

```sh
bash scripts/download-core.sh
./gradlew testDebugUnitTest lintDebug
./gradlew assembleDebug
```

On Windows use `gradlew.bat`. The core AAR is an external dependency, excluded from source control. The local GeoIP files are part of the repository.

Robolectric tests cover screen state and notification commands with a simulated core. Live TUN traffic, platform permissions and physical-device performance still require device verification.

## Windows

The [Windows project](windows/) uses Tauri 2, Rust and a local WebView2 interface. It supports server import, session controls, app and destination rules, local proxy and TUN modes. The [runtime notes](windows/README.md) describe the separate Xray executable and platform requirements. No build products are included.
