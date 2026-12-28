# Windows and Linux desktop migration to GPUI

## Status and scope

- The setup and source audit phases are complete on `feat/gpui-migration`, based on `main` at `0134a212c102895ed48612be58345a9ab9e86946249a4e4ac25a1b69acaaaf2e`. The audited desktop is version 2.6.0 at `48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9`.
- The recursive tree contains 595 entries, including 542 tracked blobs. All 240 text blobs were retrieved and verified against their Git object IDs. The remaining 302 binary blobs were inventoried by path and object ID. The audit examined desktop behavior and cross-platform boundaries, including Android/Wear, macOS, the browser extension, the documentation site, the Go transport, shared assets, automation, and packaging. Binary payloads were not reverse engineered.
- Windows and Linux are the migration targets. The existing `windows/` crate also builds macOS. Keep the Tauri macOS entry point and its package path viable. Leave Android, Wear, the browser extension, and the public website outside implementation scope. Desktop compile-time reads from `app/src/main/assets/` are a dependency on data, with no Android edits required.
- The primary success measure is substantially lower resource usage on low-end machines, subject to feature, visual, security and OS parity. Runtime compatibility, fresh screenshots and performance baselines are open gates. The setup and audit commits changed documentation only.

## GPUI foundation

The Windows/Linux preview lives in [`desktop-gpui/`](desktop-gpui). It is an independent Cargo package with its own manifest, lockfile, Rust toolchain and build output. The Tauri package still builds from `windows/Cargo.toml` under its existing setup. The preview uses the distinct window identity `ir.kasra.kasrang.gpui`. Its independent profile, backend connection, and release boundaries are documented in the integration section.

- `src/app.rs` runs GPUI's native event loop. The native main window starts centered at 1090 × 800 with a 760 × 620 minimum request, matching the reference. Closing the last window quits the preview. A missing graphical session or rejected window request reports a startup failure. Tray and mini behavior are deferred until their platform contracts can be implemented and tested.
- `src/state.rs` reduces typed appearance and font registration events. `src/shell.rs` owns the state, subscribes to native window appearance, and requests a redraw only when visible state changes. The preview uses the reference palette for system light and dark modes.
- GPUI's background executor registers existing Inter Regular and SemiBold SFNT assets from the repository. The task returns to the foreground through a weak entity handle. The registration task and appearance subscription belong to the window, and platform text remains available if registration fails. There is no periodic polling, separate async runtime, or additional direct dependency.
- Cargo enables native Wayland and X11 platform features on Linux and the pinned Win32/D3D11 backend on Windows. The shell uses GPUI elements throughout. Existing font assets are read-only build inputs.

Run the following from the repository root on Linux or Windows. Linux needs the system packages in the pinned GPUI platform guide, including Fontconfig and XKB development libraries and a compatible Vulkan/GL driver. Windows needs MSVC, the Windows SDK, and `fxc.exe` for release shader compilation.

```sh
cd desktop-gpui
cargo fmt --check
cargo test --locked
cargo build --locked
cargo run --locked
```

### Foundation verification and blockers

| Check | Result |
| --- | --- |
| Linux x86-64 build, tests, formatting | Passed on Debian 13 with Rust 1.100.0 and the pinned GPUI source. `cargo build --locked`, `cargo test --locked` (2 passed), and `cargo fmt --check` passed. A workspace-local Debian development sysroot supplied the missing Fontconfig and XKB libraries. |
| Linux X11 runtime | Passed on an isolated Xvfb display with Mesa software rendering. The 1090 × 800 window was mapped and painted, and a native `WM_DELETE_WINDOW` event caused clean exit. |
| Linux Wayland runtime | The shell opened and attached and committed rendered buffers in Weston nested under Xvfb with a virtual input seat. Weston’s headless backend lacked `wl_seat`, which the pin requires. This smoke test does not establish parity on GNOME/KDE, legacy hardware or fractional scaling. |
| No display startup | The Linux executable reported a missing graphical session and exited with code 1. |
| Windows x64 | `cargo check --locked --tests --target x86_64-pc-windows-msvc` passed from Linux using LLVM’s resource compiler. The native Windows executable, rendering, and shutdown still need a Windows host with the SDK and D3D11. |
| Isolation | Target-specific Cargo trees resolve the pinned native GPUI backends and contain no Tauri, Wry, Chromium or WebView dependencies. The Linux executable’s linked libraries also showed no browser runtime. |
| Tauri reference | Version alignment and standalone Cargo metadata passed. The separate Linux Tauri check stopped in `glib-sys` because this environment lacks the GTK/WebKit development stack. Its manifest, lockfile, code and package wiring are untouched. |

The foundation milestone ended at the minimal shell. The shared backend was connected in the subsequent integration milestone below.

## Shared backend integration

The `windows` package now exposes a host-independent Rust library. Its default `tauri-host` feature still builds the original application and WebView frontend. The GPUI crate uses the same library with default features disabled. The library owns session execution and validation, profile serialization, monitor and worker lifecycle, and command implementations. Existing engine, routing, storage, import, DNS, protection, backup, proxy and sidecar logic remain in their original modules.

### Command and event boundaries

The Tauri adapter still registers all **45 commands** listed in the source indexes, in the same order and with their existing argument names. Browser assets and capabilities are unchanged. The 33 serialized `dispatch` actions retain their wire names. Prepared imports, checkpointed refreshes, and tested DNS changes can only be constructed inside the backend.

| Command group | Shared path and host edge |
| --- | --- |
| Dispatch, config import, profiles, routing, DNS and server selection | Native typed `Request` and `commands::dispatch` share the legacy result and error behavior. Slow import preparation, subscription fetches, and DNS probes stay outside the state lock. Commits still use the original profile validation and storage. |
| Server tests, HTTP routes and network diagnostics | Availability checks, privacy and low-usage restrictions, protected export, clipboard filtering, tunnel selection, timeouts and diagnostic target validation stay in the shared implementation. External browser leak tests still use the original system browser and local test document. |
| Traffic, budgets, health, log, timeline, mini read model and local control | Shared backend owns counters, history, and protected projections. Local browser-extension control stays opt-in, loopback-only, paired, restricted to its existing verbs and privacy-gated. The small GPUI status snapshot contains no server names, addresses, credentials or full profiles. |
| Backup, protected links, free configs and platform dialogs | Both hosts use the original protected payload and scan functions, including file/browse helpers. The native frontend can call them through `Client::run`, which dispatches the operation to Tokio's blocking pool. Tauri's command wrappers invoke the same functions off its event thread. |
| Host actions and release progress | Tauri keeps `toggle_mini_window`, icon and tray locale updates, close-to-tray and tray menus. Locale for the leak document, privacy suppression and Windows shortcut handling live in the backend. Windows/Linux packaging and native tray, mini-window and icon UI remain later work. Tauri forwards the same scoped `update-progress` event and installer exit callback. The experimental backend explicitly rejects the existing stable and beta updater operations before download or launch. |

The GPUI shell consumes a coalesced watch stream for phase, protection, DNS activity, profile revision, saved appearance and exit requests. It awaits events through a window-owned task and applies them through the existing reducer. The connection-status label and saved theme now come from the backend. The shell has no command polling, and the native monitor parks when no session or scheduled refresh needs it. Active session checks and sampling still drive recovery, timers and budgets. Tauri's existing frontend polling remains part of the reference implementation.

### Profile ownership and shutdown

- GPUI loads and writes the same `profile.bin` schema, legacy rule migrations, DPAPI or Linux key/envelope format, and protected backup formats. It has a separate installed data directory named `ir.kasra.kasrang.gpui` and uses `KadooBerryGpuiData` beside a portable executable. It does not silently repoint to the Tauri store. Existing profiles can be transferred through the shared encrypted backup formats as the native import UI is migrated. Native startup registration has a distinct Windows value and Linux desktop entry.
- An OS file lock permits one GPUI owner per profile and releases after session cleanup. Startup honors the existing auto-connect and DNS-only argument precedence, proxy recovery, and proxy watcher entry point. GPUI initialization starts after its native window opens. Windows elevation and native startup registration still require live validation on Windows.
- Both hosts stop accepting session operations during shutdown, wake the monitor and shortcut threads, stop local control, cancel the retained leak test, stop DNS and VPN, release the Kill Switch, and clear Discord activity through its existing worker. Late monitor results cannot acquire the session after shutdown. The GPUI application drops its backend owner before its Tokio runtime.

### Integration verification

- The Linux backend suite passed **61 tests** with `cargo test --locked --no-default-features --lib --manifest-path windows/Cargo.toml` and `KASRANG_TEST_XRAY` pointing to the checksum-verified fixture from `scripts/core.env`. The added regressions cover legacy encrypted profile and app-rule migration, validation without unwanted notifications, native profile ownership, updater isolation, forged internal actions, protected export, and closing a live loopback core through backend shutdown. Privileged firewall/elevation validation remains pending.
- The GPUI Linux build and all **3 tests** passed. An isolated X11 run painted the integrated status and exited cleanly on native close. A Wayland run in nested Weston attached and committed native buffers. The default Tauri package passed a Linux Cargo check with the workspace-local GTK/WebKit development sysroot. The reference GUI and installers were outside this integration run.
- The command registration comparison matched all 45 original names and ordering. The version check passed. The GPUI and shared-backend Windows MSVC cross-target check passed, including test compilation. The GPUI target dependency graphs exclude Tauri and browser rendering at build time.
- Pending native Windows execution, platform installers, real TUN/elevation/Tray and packaged sidecar validation, and broader parity and resource measurements. No pages or release workflows were migrated.

## Architecture and source pin

**Foundation dependency pin** · `https://github.com/zed-industries/gpui.git` revision `dae5f99965b8da7f845223060411f6ad9058de72`. Use the same full revision for `gpui` and `gpui_platform` (workspace version 0.3.0). Use upstream’s pinned Rust `1.100.0` for the spike, with Windows MSVC and SDK including `fxc.exe`, and Linux `gpui_platform` features `x11` and `wayland`. Keep browser and mobile backends out of the desktop binary. The independent foundation crate locks its resolved graph so both targets use the same package revisions. The lock does not establish runtime compatibility. Upstream README lists optional calloop and khronos-egl fixes. Audit this pin’s resolved dependency graph and reproduce a matching issue before applying an app-level patch. See the [pinned workspace](https://github.com/zed-industries/gpui/tree/dae5f99965b8da7f845223060411f6ad9058de72), [Linux guide](https://github.com/zed-industries/gpui/blob/dae5f99965b8da7f845223060411f6ad9058de72/docs/src/platforms/linux.md), and [Windows guide](https://github.com/zed-industries/gpui/blob/dae5f99965b8da7f845223060411f6ad9058de72/docs/src/platforms/windows.md).

Source selection is based on the native platform examples, renderer initialization, DirectWrite/Linux text paths and multilingual tests. Window creation via `gpui_platform::application().run` and `App::open_window`, actions and key bindings, focus/accessibility, virtual lists, canvas and native painting are present. `canvas`, `PathBuilder`, `Window::paint_path` and `Window::paint_quad` cover the required drawing primitives. `EntityInputHandler` and `ElementInputHandler` are building blocks for a KadooBerry editor. The upstream examples and tests are source evidence, and the pin remains provisional for release until the runtime gates pass. See [examples](https://github.com/zed-industries/gpui/tree/dae5f99965b8da7f845223060411f6ad9058de72/crates/gpui/examples), [text tests](https://github.com/zed-industries/gpui/blob/dae5f99965b8da7f845223060411f6ad9058de72/crates/gpui_platform/tests/text_system.rs), and [platform callback notes](https://github.com/zed-industries/gpui/blob/dae5f99965b8da7f845223060411f6ad9058de72/docs/platform-backends.md).

### Boundaries

1. **Shared backend** owns the profile, VPN/core and DNS lifecycles, data directory, protection, validation, disk writes and local-control authorization. Extract host-independent state and request execution from `main.rs` with a thin Tauri adapter for existing targets and a GPUI desktop entry point for Windows/Linux. Evaluate Cargo target dependency separation versus an additional native binary sharing a library after the smoke build. Keep stable identifiers, sidecar discovery, data format, old paths and test entry points. Never run two hosts against the same live mutable profile during comparative testing.
2. **Controller and tasks** send typed intents and return snapshots, operation outcomes and targeted progress. GPUI entities own page focus, selection, scroll, dirty drafts and dialogs. Blocking work stays off the foreground thread. Preserve preparation outside the session lock, checkpoint/session/revision checks before applying async results, and serialization of state transitions. Deliver UI events after locks are released, including callbacks from native menus, file dialogs and OS APIs. Scope subscriptions to window lifetime and coalesce updates when values are unchanged.
3. **Platform services** cover installed/portable data directories, tray, window positioning and lifecycle, icons, clipboard, dialogs, external browser, OS theme, launcher and explicit exit for updates. Reuse Win32 and Linux system helpers. Keep window/shell APIs separate from privilege, proxy, networking and profile operations. Publish an intentionally limited read model and actions to the mini window, equivalent to existing use and its narrow capability.
4. **Native views and assets** use GPUI elements with explicit focus and overlay stacks. Render charts/maps inside GPUI from existing bundled data. Render notes/release notes from the same constrained subset, with sanitized text, external links via the OS and no remote UI or embedded browser. A user-initiated existing leak test still opens the default external browser for WebRTC; keep the test document, scoped listener and consent flow.

## Desktop UI parity checklist

Use the source-derived indexes below for exact static controls, events and visual assets. The renderer must preserve issue/error copy, selected/disabled/busy/empty states, keyboard and mouse affordances, localization, and state retention wherever the baseline supplies them.

| Area and source | Views, actions and required states |
| --- | --- |
| Shell · `index.html`, `app.js`, `workspace.js`, `help.js` | Local loading/startup, Latin/Persian brand, collapsible sidebar, moving active indicator, Home/Servers/Split tunneling/DNS/Tests/Settings navigation, separate Activity entry, privacy toggle, live phase footer, page title and context toolbar, import/profile/customize/mini controls, help tooltip/popover, scroll thumbs, notices with timeout and Undo, first-run four-step guide with back/next/skip/done and replay. Retain tab traversal, focus visibility, Enter/Escape, close and focus restoration, vertical scrolling, RTL mirroring, responsive sidebar and nested content. |
| Home hero · `app.js`, `dashboard.js`, `globe.js`, `world.js` | No server and ready states, connect/disconnect, pause sheet and timed/indefinite pause, resume, switching/applying/checking/connecting/disconnecting/pausing progress, connected/paused/disconnected/failure/reconnecting, Kill Switch blocking and missing-rule warning. Preserve local artwork/globe/route map, route stages, animated markers, flags, labels, language and fallback art, TUN/local/system choices and explanations, current server link and chain badge, LAN endpoints/copy action. |
| Home readings and layout · `dashboard.js`, `workspace.js` | Elapsed clock, TCP/URL ping with pending/result/unavailable, public-IP lookup/retry/reveal/remask, country/flag and optional origin, public-IP error and browser leak-test entry, upload/download rates and total/peak, 1m/5m/session chart windows, no-history/ultra-low/hidden and disconnected states, profile and budget displays, Focus/Monitor/Reset to default presets, custom card visibility/ordering by drag and arrows, reset and privacy restrictions. |
| Servers · `app.js`, `dashboard.js` | Groups, favorites, tags and protocol/country filters, search, row selection and quick actions, locked items, no servers/no matches, single latency, quick test, all/streamed test, fastest selection and progress/cancel, ping sorting, repeat-failure cleanup confirmation/exemptions, feed balance and usage/expiry/status, manual refresh, history and rollback, delete group. Server sheet provides edit name/notes/tags/endpoint fields, copy/share QR or link when allowed, duplicate/remove, raw outbound when allowed, safe notes/Markdown, health history/stats/clear, data budget edit/reset and warning/disconnect states. |
| Import · `index.html`, `app.js`, `dashboard.js`, `free.js` | Paste/clipboard notification/manual clipboard, file picker and text ingest, group field, manual HTTP/SOCKS host/port and optional credentials with preview, links/config/subscription, locked/protected password and follow-up, empty/invalid/already-imported/added/error states. Preserve protected link create, options/preview, creator password inspection, and permitted outputs/copy. |
| Free configs and Chain · `free.js`, `chain.js` | Collapsible free sources, default/custom list, scan scope, start/in-progress/cancel/results/error/empty, per-source counts, reachability and local dead-host count/reset, bulk select/copy/import/protect and per-row results, respect existing verification/consent wording. Chain sheet includes searchable compatible choices, ordering/arrows/drag-drop, add/remove/clear/save, hop labels/exit and active-session restrictions, chain status and failover interaction. |
| Split tunneling · `app.js`, `dashboard.js` | IP ranges, Domains, Apps tabs. Country search/select/count/catalog details, CIDR/IP input and removable chips, direct/blocked domain lists and preset service rules, app include/exclude mode, running-app refresh/search, browse or type executable, routing hints and device/reconnect behavior, copy/paste/validate preset, dirty save/reconnect and discard confirmation, offline route simulator with exclusions and validation feedback. |
| DNS · `dashboard.js` | Saved/default DNS rows, add/edit/delete (primary and secondary addresses), selected/in-use/connecting/blocked/offline states, standalone DNS versus DNS inside VPN, coexistence and conflict confirmation before leaving VPN, connect/disconnect, validation and platform permission errors. |
| Tests · `dashboard.js`, `leak.rs`, `probe.rs` | Connection test, network path, speed test, service quality check, Windows direct network probe, DNS/WebRTC leak sheet and run again/copy/open-browser fallback. Preserve prerequisites, progress and cancellation-on-close where present, results and no-result/interrupted/error, warning/readout distinctions, and separation of tunneled and out-of-tunnel paths. |
| Settings · `index.html`, `app.js`, `dashboard.js`, `workspace.js`, `guard.js` | Live settings search and accordion, appearance/language (system, English, Persian), theme (system/light/dark), palette/hue/scale/logo/simple/contrast/motion and mini options. Start/stop, on-login, tray, tray server picks, hotkeys, auto-connect, stop timer, schedule and favorite health; connection protection, Kill Switch/reconnect/failover, firewall health; data/automation, no-history, auto-refresh, low usage, log level and hourly clearing; local and TUN LAN ports, system proxy, IPv6, DNS/DoH/DoQ, QUIC and Windows UDP priority, latency method/URL, origin and DNS warning. Retain Settings PIN setup/unlock/failure/removal and relock on hide/blur. |
| Settings support and data · `dashboard.js`, `workspace.js`, `markdown.js` | Encrypted save/restore with password, confirm replacement, result/failure, local-control enable/status/stop/replace/pair-code copy, Discord presence options/status and preview assets, diagnostics/feedback and copy, app/core version, guide and notices, stable update banner and manual beta sheet, notes/markdown, defer/dismiss, staged/quiet options, checking/current/update available/progress/verify/error/external/manual/install outcomes. |
| Activity · `app.js`, `dashboard.js` | Timeline, health and raw logs; empty/filter/no match, severity/source/search, count, refresh/copy/clear and confirmation, scroll-to-latest only when following, privacy and no-history behavior. |
| Mini and tray · `mini.*`, `system.rs` | Independent localized floating dashboard, 324×238, frameless, nonresizable, always on top, skip taskbar, drag, close/hide, reopen and screen recovery (16 px scaled inset initially), live status, clock, route canvas, name/rates, connect/disconnect/resume/pause 15 min, no session, privacy and layout settings sync. Tray has Open, Servers (up to 12, favorites first), Connect/Resume, Pause, Disconnect, Quit, locale/icon switching, privacy masking, hide-to-tray with close, and accessible fallback when tray creation fails. |

Modal baseline uses `#sheet` with built-in error area, `#ask` for destructive or sensitive confirmations, and `#import-dialog`; transient channel includes toast and help popover. Keep nested confirm focus, cancellation, dismiss/restore and route-draft protection. Test every sheet named in the index, plus async transitions where opening a child sheet replaces the parent. Preserve passwords and original text bytes on clipboard and submit. UI privacy, settings PIN and no-history are distinct behaviors.

## Phase 5 implementation checkpoints

The branch resumed at `403690f` with the shared backend committed and the design primitives recovered from the working tree. The source-derived parity checklist below remains the acceptance inventory. A row stays open until its listed states, interactions and platform behavior are verified.

| Surface | Native implementation and verification | Remaining parity work |
| --- | --- | --- |
| Design system and gallery | Shared palette, Inter/Dastkhat faces, Persian dictionary, logo and icon masks, focus, buttons, tabs, text fields, toggles, tooltips and overlays. The debug-only `gallery` feature opens an isolated component gallery with `--gallery`, `--fa` and `--dark`. English light and Persian dark opened on Linux. | Validate bidirectional cursor movement, IME, shaping, focus restoration, original animations, accent and appearance settings, and native accessibility with assistive technology. |
| Shell and navigation | Native close and private-profile startup on Linux. Home, DNS, Tests, Activity and privacy navigation. | Remaining navigation, toolbar, responsive sidebar, toasts, help/guide, persistent theme/language settings, keyboard and pixel comparisons. |
| Home | Session command controls, timed/indefinite pause, elapsed time, latency, connection-mode updates, LAN endpoints, masked manual IP lookup and three traffic-range selections. Native history chart uses existing backend samples. Linux opened the disconnected English dashboard. | Compare progress, active, paused and recovery states with real isolated fixtures. Original route map/globe, origins/flags, automatic IP updates and Home leak shortcut, server shortcut, profile/budget panels, custom cards, chart fill/hover and visual transitions remain open. The Home import sheet currently accepts text/group only. File, multiline, manual proxy and protected-password flows remain open. |
| Servers, Import, Free, Chain | Source and backend audited. | Port the corresponding checklist sections, including all dialogs. |
| Split tunneling | Native IP ranges/country search, direct/block domain editing, service groups, ads switch, named app lists, app browsing, presets, draft confirmation, saves and offline simulator. Flags load from bundled reference assets. Linux smoke opened all three tabs and returned the expected direct/private result for `192.168.0.1`. | Run save/reconnect and discard flows against isolated profiles, verify app picking on Windows and match responsive layout, service selector and Persian country names. |
| DNS | Saved/default rows, editor, delete, connect/disconnect, and VPN conflict confirmation wired to shared requests. Linux smoke screenshot shows all three baseline DNS defaults disconnected. Unit test distinguishes VPN DNS from standalone selection. | Run editor and conflict interactions through a native end-to-end fixture. Verify permission failures, event ordering, original dynamic translations and connected screenshot parity. |
| Tests | Session-gated path, speed, service quality, external browser leak test, and Windows direct probe wired to existing backend. Linux smoke verified disconnected availability. Windows direct-probe code cross-checked. | Verify full progress, cancellation, result, error and masking states with controlled services, and capture leak sheet. |
| Settings and support | Source and backend audited. | Port settings groups, PIN, backup, local control, Discord, notices, and isolated update flows. |
| Activity | Timeline, Health and Log tabs, search/severity/source filters, refresh, copy and clear through shared history commands. Linux smoke verified empty Timeline. Unit test covers combined filtering. | Scroll follow, complete dynamic Persian formatting, populated fixture captures, no-history and clipboard/confirmation regression runs. |
| Mini and tray | Host behavior audited. | Native mini and OS tray, low-end graphics and lifecycle validation. |

**Checkpoint verification.** Linux locked/offline build and native unit tests with `--features gallery` passed (7 tests); `cargo check --locked --offline --target x86_64-pc-windows-msvc --features gallery --tests` passed. Linux X11/Lavapipe smoke opened the English light and Persian dark gallery, main shell, Activity, DNS and Tests, then exited on native close. Scratch screenshots use a separate GPUI profile, disconnected state, a 1090 × 800 window and a software Vulkan adapter. Windows execution, Wayland, privileged services and physical GPU measurements remain pending. The Tauri implementation was untouched in this checkpoint.

**Home checkpoint.** Locked/offline Linux build and 8 tests passed. Windows MSVC test-target check passed. The Linux software-rendered English Home capture verified the disconnected layout. Live connection, timed pause, chart data and IP lookup need end-to-end testing. The chart reads the shared sampler only while Home is visible, connected and outside Ultra Low Usage.

**Split checkpoint.** Locked Linux build and nine tests passed. Windows MSVC test-target check passed. The preset test verifies that copying destinations preserves app rules and rejects invalid domains through backend validation. Linux X11 screenshots cover IP ranges, Domains, Apps and the offline simulator.

**Comparison.** The included original desktop captures cover connected/populated states, whereas the current GPUI screenshots show an isolated disconnected profile. The sidebar currently has fewer entries and no moving indicator, and the Tests and DNS screenshots need matched-data comparisons. Live IP, credentials and VPN/DNS connections were avoided during this smoke run. Fresh Tauri screenshots remain pending.

## Rust backend and host dependencies

The following classification refers to the module implementation, with its current external contracts retained. Some unchanged modules must be moved into a library or kept reachable under the same module path, and some rely on stable functions in an adapted neighbor.

| File under `windows/src/` | Disposition | Contract to carry forward |
| --- | --- | --- |
| `atlas.rs` | Reuse | Offline city/place IP index and lookup. Uses shared binary data; keep format, offsets, checks and attribution. |
| `automation.rs` | Adapter | Replace Tauri State command wrapper; retain loopback-only session, pairing/expiry, bounded request parsing, privacy gate, allowlisted actions/status-only data and extension interoperability. |
| `dns.rs` | Reuse | Built-in/saved resolvers, validation, restricted VPN DNS choices, local/raw DNS query and tunneled reachability. |
| `engine.rs` | Reuse | Xray/TUIC process/session ownership, profiles/TUN/DNS/rules/config through pipe, logs, counters, readiness/health, child cleanup and elevated integration. Keep host service calls behind compatible interfaces. |
| `features.rs` | Reuse | Connection templates, budgets, traffic history, route simulation, timeline/health, authenticated backup envelopes and platform primitives. |
| `free_configs.rs` | Reuse | Source ingestion, scan concurrency and dead-host cache; carry existing limits and errors into native progress/cancel surface. |
| `killswitch.rs` | Reuse | Lifetime-owned OS filtering, rule verification and protected transport invariants. |
| `leak.rs` | Reuse | Local test browser document and listener, external browser, tunnel-constrained lookups, route/public-IP/DNS/WebRTC verdicts. Preserve privacy masking and cleanup. |
| `logs.rs` | Reuse | Bounded structured activity and parsing/filters; no-history suppression. |
| `mac_proxy.rs` | Reuse outside target | macOS backend under the proxy module. Keep macOS build and packaging independent. |
| `main.rs` | Extract and adapt | `Desktop`, typed request execution and transactional persistence become shared. Host owns app setup, injection, path discovery, blocking dispatch wrappers, command serialization, window and shutdown hooks. |
| `presence.rs` | Adapter | Move `tauri::async_runtime::spawn` to host-owned Tokio runtime; retain IPC worker, platform pipe/socket, frame and settings behavior, backoff, privacy and preview. |
| `probe.rs` | Adapter | Replace IPC argument/state and blocking wrapper; retain the Windows network path probe, disconnected/guarded/low-usage eligibility and result. |
| `profile.rs` | Reuse | Preferences/defaults, server models and parser/import conversions, rule normalization and validation, shared countries/GeoIP, chain compatibility. |
| `proxy.rs` | Reuse | OS proxy management, watcher/recovery and safe restoration after interrupted sessions; retain `--watch-system-proxy`. |
| `qos.rs` | Reuse | Windows-only UDP priority control with cleanup. |
| `recovery.rs` | Reuse | Health and reconnection timing/backoff. |
| `remote_backup.rs` | Adapter | Replace Tauri runtime/State wrapper, preserving HTTPS WebDAV behavior, redaction, authorization and trusted backup pipeline. The command is registered but has no shipped desktop JavaScript call site in this revision. |
| `seal.rs` | Reuse | Protected-link format, preview and existing opener/creator authorization; preserve bytes, settings and release build input handling. |
| `session.rs` | Move with Desktop | Inherent implementation over Desktop; reuse session, wake, retry/failover, protected switch and epoch logic. |
| `storage.rs` | Reuse | Existing protected storage and atomic write semantics. Keep installed/portable paths stable and test old profile readability and restart. The files are `profile.bin`, temporary `profile.new`, and non-Windows `profile.key`. Preserve their permissions and existing install paths. |
| `subscriptions.rs` | Reuse | Prepare HTTPS imports outside locks, metadata/limits, revision history, expired/failed/locked states and checkpointed refresh. |
| `system.rs` | Split and adapt | Keep native OS helper modules for startup, elevation, file dialogs, LAN, hotkeys and browser launch. Replace Tauri tray/menu/icon/window/path callbacks and monitor-to-window coupling. |
| `updates.rs` | Split and adapt | Retain release selection, validation, routing, streaming, verification, delta and staging. Replace State/AppHandle, progress emitter and confirmed shutdown/launcher coordination. |

Direct Tauri dependencies are `tauri` 2.13.1 (features `tray-icon`, `custom-protocol`) and build-time `tauri-build` 2.8.1. Lockfile chain includes `tauri-codegen` 2.8.1, `tauri-macros` 2.8.1, `tauri-runtime` 2.13.1, `tauri-runtime-wry` 2.14.0, `tauri-utils` 2.11.1, `tauri-winres` 0.3.7, Wry 0.58.2, Tao 0.38.0/tao-macros, WebView2 COM/sys/macros, Linux WebKitGTK/sys and related JavaScriptCore/soup/GTK stack, and tray-icon 0.27.0/muda 0.22.3/libappindicator. Inspect target-specific `cargo tree` before retaining standalone native tray libraries. A GTK tray dependency is a separate decision from retaining WebKitGTK.

Existing direct non-Tauri dependencies are `flate2`, `tokio` (net/io-util/rt/time/sync), `sha2`, `qrcode` (SVG), `native-tls`, `reqwest` (blocking/native-tls), `serde_yaml_ng`, `serde`, `serde_json`, `base64`, `percent-encoding`, `url`, `ipnet`, `arboard` (Wayland data control) and `uuid`. Windows uses `winreg` and Win32 features from `windows-sys`. Non-Windows uses `aes-gcm`, `pbkdf2`, `getrandom`, `libc`. Keep the shared Xray pin, country/GeoIP inputs and Go `kb-transport` TUIC sidecar and licenses. See `windows/Cargo.toml`, `Cargo.lock`, `build.rs`, `scripts/core.env`, `transport/` and `IP-DATA.md`.

The current Tauri contract includes `frontendDist=web`, local custom protocol, global `__TAURI__`, CSP restricting navigation/resources/frames/objects/IPC, `generate_context!`, app setup/state and blocking runtime, local installed app data under `ir.kasra.kasrang`, window labels `main` and `mini`, core/default capability for main and start-dragging capability for mini. Main is centered at 1090×800 with minimum 760×620. Native views eliminate this renderer-to-host IPC surface. Keep the extension's explicit, scoped loopback interface separate. Never expose typed session commands through arbitrary links or untrusted notes, import text, browser content or an ambient network service.

## Lifecycle, events and scheduling

- **Startup:** proxy watcher mode branches before UI; resolve installed/portable folder (`portable.flag` → `KadooBerryData`), restore interrupted system proxy safely, load profile, refresh enabled login entry, honor `--connect`/profile auto-connect and `--dns=<id>` precedence. Start engines, Discord worker, history suppression, tray and monitor. Keep desktop startup failure feedback, no window for the watcher, elevation restart semantics, deferred runtime I/O and localized tray initialization.
- **Native monitor:** one-second cadence, auto-resume/stop timer, connection health and generation-safe probe results, wake-gap detection (>10 s), protection and auto-reconnect/failover, two-tick active traffic/budget sampling, presence and tray updates. Subscription worker checks at startup, each 60 ticks and wake with per-group 15-minute attempt guard, no overlap and no slow fetch under state lock. Preserve behavior while hidden, stop workers on quit and prevent a late result from touching disposed state.
- **Other workers:** Xray/TUIC/DNS/process/log streams and temporary probes, asynchronous Discord named-pipe/Unix-socket session, free scan worker pool, local control accept/timeouts/expiry, leak-test HTTP worker and background address baseline, clipboard/fetch/network/speed/health operations and updater streaming. Windows global hotkey message worker and proxy recovery watcher are independent of front-window focus.
- **Frontend cadence:** `app.js` status loop 1 s focused/2.5 s otherwise, hidden skips status; load again on revision/selection change. Home/chart and Settings presence refresh from this loop. Mini polls 1 s; native replacement needs visibility-aware snapshots and reliable clocks. Feed age updates 15 s plus focus/visibility. Route epoch checks 5 s plus online/offline/focus/visibility/connection changes, with 650 ms follow-up. Startup/return/periodic updater checks every 60 s through eligibility and throttling, including low-usage rules. Workspace checks schedules at 15 s, favorite probe at 15 min and optional activity clearing hourly. Keep the original timing, privacy, locking and visibility predicates when moving work out of WebView timers. Headless/tray tasks and view-only animation may have different lifetimes.
- **Events:** current application-level Rust → JS event is `update-progress` targeted to `main`; subscription is scoped to install/stage with cleanup. Local events include `languagechanged`, cross-window `storage`, `mask-ips`, appearance/media queries, platform online/connection changes, focus/blur/visibility, resize, fonts loaded, dialog close and animation finish. Native replacement should explicitly route those signals to the relevant entities; keep language, privacy and mini options synchronized and mask IP when focus is lost. Key/mouse/drag/input bindings are indexed below.
- **Exit:** main close hides only if tray exists and preference is enabled, otherwise closes with mini destruction; mini hide preserves session. Quit or install-triggered exit stops DNS and VPN and releases protection. Test clean quit, forced termination, parent/child cleanup, proxy restore, suspend/resume, fullscreen/monitor loss and duplicate update requests. Do not convert mini close into global quit.

## Platform and delivery

| Scope | Existing functionality and migration gate |
| --- | --- |
| Windows x64 | Win32/UAC elevation, Windows Filtering Platform Kill Switch, Wintun TUN, process discovery and executable picker, DPAPI, WinInet/registry proxy and notifications, login registration, Windows-only hotkeys, Windows QoS/ICMP probe, named-pipe Discord, tray/windows and installer launch, job-object cleanup. Retain the current Inno minimum `10.0.17763` until real tests justify an explicitly approved support change. Test standard user, denied/accepted elevation, mixed DPIs, sleep and driver reset on Windows 10 and 11. |
| Linux x86-64 | Xray/TUIC TUN with root helper/staging and pkexec or sudo/askpass, systemd-resolved standalone DNS, Linux socket priority, nftables Kill Switch, process/file selection, GNOME gsettings/KDE proxy recover, XDG login and browser behavior, wayland-data-control clipboard, Unix Discord sockets, native file chooser, tray/AppIndicator and AppImage. Test Wayland and X11 under GNOME and KDE, portal present/unavailable, tray present/unavailable and unprivileged normal UI. Validate parent/core process ownership and package updates on actual distro builds. |
| Windows packages | `windows/package.ps1` verifies Xray and WebView2 binaries, verifies WebView2 Authenticode, builds Go transport, runs Rust locked release tests/build, invokes Inno with standard/offline modes and builds portable ZIP. `windows/setup.iss` installs sidecars/licenses/shortcuts, handles upgrade from KasraNG and WebView2 prereqs. Remove browser prerequisites from the GPUI distribution only after native parity; retain standard/offline/portable upgrade behavior and confirm distinct artifact identities for experiments. The existing CI size ratio assumes embedded offline WebView2 and must be replaced by real disconnected-install and dependency checks. |
| Linux packages | `linux/package.sh` uses verified Xray, Go transport, locked Rust tests/build, .deb/.rpm/.tar.gz/AppImage, desktop launchers, licenses and upgrades from KasraNG. Preserve app ID and paths for stable migration when approved. Establish minimum glibc/runtime baselines from target distros; inspect linked shared objects and package metadata. Derive required libraries from the enabled native backends and tray implementation, including Fontconfig, Wayland, XKB and XCB, Vulkan/GL ICDs and native TLS. Verify AppImage FUSE/extract-run, self-update and dependency fallback on clean systems. |
| CI/CD | `.github/workflows/build.yml` runs on main/beta pushes, `v*` tags, PRs and dispatch; core freshness check, Android test/build/sign, pinned runner actions/cache, Windows installer and WebView2/CDP mini smoke, Linux packaging and inspection, macOS universal packaging/attachment. Preserve the stable matrix. Add isolated Windows/Linux experimental build/test jobs with read-only permissions and artifacts by default. Replace the GPUI leg of `scripts/test-dashboard.mjs` with native smoke/UI automation; retain the Tauri test for its baseline. `scripts/check-version.sh` couples Cargo, Tauri config, Inno, Android and tags; give the experimental build its own version validation without changing Android. |
| Releases and updates | Current release jobs can publish from matching tags even without draft, and are shared with Android. No migration tag should match either existing trigger. Prefer Actions artifacts for validation. If explicitly approved, use a separate gated workflow that creates/verifies **draft and prerelease** together, with unique experimental identity, no latest marker and no public publication or merge. Use a separate artifact/catalog namespace and an explicit opt-in through authenticated test distribution; current updater filters out drafts, including beta. Neither stable nor ordinary beta should discover GPUI builds. Add negative cross-feed tests both directions and keep stable cache/staging paths distinct from experiments. |

`updates.rs` uses GitHub Releases latest for stable and a version-ranked prerelease listing for explicit beta; validates matching channel/version, package name, trusted hosts and digest, and ignores drafts. Downloads use a tunnel where required, are bounded, report progress to main, stage verified assets, optionally apply matching-base compressed delta and verify final bytes, or fall back to full downloads. Windows launches the standard installer (quiet optional), Linux detects package context and can replace an AppImage or offer an external/manual path, and macOS DMG remains outside this migration. Preserve policy for direct versus tunneled routes, user-confirmed launch, disk/cache cleanup and failed/retry/concurrent cases. Verify how existing installed and portable variants choose updates before enabling any migration delivery.

## Design system and localization

- Use the four desktop stylesheets as references. Layout uses geometry/spacing, conditional CSS variables, component-local constants, truncation, grid/flex scopes, scrollbars, shadow layers, overlay backdrop and contrast treatments. Keep actual viewport breakpoints (880/900/930/965 px, source index below), OS scale handling, 100%/110%/125% text scale, button/field/row/card states, selected/sidebar/tabs indicators, focus rings, gradients and privacy visibility. Preserve color interpolation where it changes visible states. The mini uses its own dark palette and geometry.
- Reuse bundled Inter WOFF2 weights 400/500/600/700 and variable Dastkhat WOFF2, English fallback Inter → Dastkhat → Segoe UI/system and Persian inverse. Verify equivalent licensed SFNT/TTF inputs or lossless format conversion for native font registration and preserve variable weight/metrics. Keep font license files. Match Persian text leading and disable letter spacing that breaks joins. Preserve monospace UI and help glyph fallbacks where present.
- Reuse the full `app.js` SVG path registry (stroke/current-color/path subparts), inline marks and other static icons in HTML, flags and their credits and custom IR override, protocol marks, app/tray Latin and Persian icons, ENSANIC artwork, Discord previews, map/atlas assets and QR render. Use paths/decoders rather than an icon pack substitution. Maintain logical arrow, route and log mirroring with RTL, logo language override, and platform/app/file icons.
- Preserve exact localization dictionaries in `web/i18n/{fa,help,services,tokens}.json` and current English default. Use deterministic localization at render time for labels, tooltips, alt/accessibility, OS menu text, toasts, errors and dynamic interpolation. Translate numerical/date/region display where the original does, keep timings/rates and Latin units isolated in mixed lines, keep addresses, ports, CIDRs, credentials, code, custom names and supplied text verbatim. Test Farsi initial launch, switching locale while a dialog/mini is open, layout mirroring, Persian digits, ZWNJ and line wrapping. Match native system-language fallback.
- Native user preference storage must preserve both Rust profile preferences and WebView-local values indexed below, including PIN state and workflow counters where persistent. Evaluate an explicit consented or automatic one-time local import on both platforms with fixture profiles and rollback. Document exact WebView paths/schema after observing installed and portable baselines. Never read from unrelated browser profiles, silently reset the Settings PIN, or turn the settings gate into a different security feature.

## Technical risks and proof gates

| Risk | Evidence at the pin and required proof |
| --- | --- |
| RTL and Persian | GPUI upstream has Arabic/RTL cluster and wrapped mixed-script text tests. KadooBerry still needs actual Dastkhat shaping, run measurement, control ordering, numeric LTR isolates, line wrap, punctuation, mixed-direction selection/caret and per-field direction on DirectWrite and Linux. Test fixtures containing ZWNJ, combining marks, Persian/Latin digits, mixed host names and multiline notes. Compare screenshots and copied bytes. |
| Editable controls | The pin exposes entity input handling and example text controls, not evidence that the app’s forms have parity. Prototype single/multiline, password, number/port, time, filter, slider, select/checkbox, drop and local file selection. Verify IME marked ranges, UTF-16/grapheme conversion, visual caret navigation, clipboard/undo/selection, shortcuts, accessibility, secret masking, long paste, search and no autocorrect/spellcheck on config fields. Validate focus traps/Escape/return and native clipboard behavior when Wayland data-control is absent. |
| Charts and maps | Native canvas/path APIs exist. Translate existing samples, range/scale/fill/legend math, HiDPI and chart colors. Preserve globe and route-map projections, atlas/flags, curves, masks, background art, endpoint labels and animation states. Cache static geometry by relevant size/theme/projection, cap animation churn, stop repaint while hidden/blurred where the baseline does, and verify reduced/ultra-low modes on software/old GPUs. Test coordinate/order and golden render at multiple scales/RTL and substantiate idle gain with profiling. |
| Low-end GPU and CPU | Windows uses D3D11; device source requests levels 11.1/11.0/10.1 and does not establish a guaranteed software fallback. Linux uses wgpu with Vulkan/GL selection, and some paths can reject CPU adapters. Test old integrated hardware, RDP/VM/software-only Windows, Mesa Vulkan, GL-only hardware, llvmpipe, Wayland/X11, mixed DPI and device/surface loss. Record adapter/driver/feature level and actual presentation/cold start. A build or headless render is insufficient. Preserve usability on supported low-end systems using native rendering or block the rollout. |
| Tray, mini and OS integration | The pin has native window, drag and close hooks, but the reviewed interfaces do not establish OS-wide parity for wayland always-on-top, skip-taskbar, global placement, close-to-tray or re-open. Prototype native Windows/X11/Wayland window contracts and tray APIs. On Wayland, compositor capabilities vary; record any unmet requirement and obtain a decision before release. File chooser may require XDG portal. |
| State, privilege and data | Removing `AppHandle` affects path discovery, quit, monitor callbacks and command serialization. Differentially exercise session lock ownership, stale refresh/probe result, user canceled elevation, locked profile/HTTP timeout, disk write failure, worker cancellation, local control privacy, protected server redaction, snapshots, LAN binding and transport cleanup. Preserve schemas, credentials handling and privilege boundaries without surfacing private data in metrics/screenshots. |
| Dependency and rollout | GPUI is pre-1.0. Prove toolchain availability, Windows static CRT and shader generation, Linux distro/runtime portability, closed/hidden resource use, license inventory, and release isolation. Use identical backend binaries and data for reference and GPUI comparisons; no measurement can be inferred from removing a WebView. |

The renderer risks are grounded in the pinned [Windows device initialization](https://github.com/zed-industries/gpui/blob/dae5f99965b8da7f845223060411f6ad9058de72/crates/gpui_renderer_d3d11/src/directx_devices.rs), [Linux adapter selection](https://github.com/zed-industries/gpui/blob/dae5f99965b8da7f845223060411f6ad9058de72/crates/gpui_renderer_wgpu/src/wgpu_context.rs), and [Wayland window backend](https://github.com/zed-industries/gpui/blob/dae5f99965b8da7f845223060411f6ad9058de72/crates/gpui_platform_linux/src/linux/wayland/window.rs).

## Reference screenshots

Existing repository references were recovered and visually checked. All 14 are 2180×1600. These are the repository’s documentation captures. Their OS, exact runtime build, DPI and fixture provenance are unverified, so use them for visual reference and capture new matched baselines before pixel comparisons.

| View | English | Persian |
| --- | --- | --- |
| Connected Home with chart and route map | [desktop.webp][en-desktop] | [desktop.webp][fa-desktop] |
| Saved DNS and VPN resolver state | [dns.webp][en-dns] | [dns.webp][fa-dns] |
| Leak result sheet | [leak.webp][en-leak] | [leak.webp][fa-leak] |
| Settings connection protection | [protection.webp][en-protection] | [protection.webp][fa-protection] |
| Settings proxy access | [proxy.webp][en-proxy] | [proxy.webp][fa-proxy] |
| Split tunneling IP ranges and countries | [routing.webp][en-routing] | [routing.webp][fa-routing] |
| Servers rows and subscription summary | [servers.webp][en-servers] | [servers.webp][fa-servers] |

Fresh captures are pending. The workspace has no native desktop binary or Rust toolchain, WebKitGTK/GTK development dependencies were missing, and the GitHub HTTPS proxy refused clone and release requests; the connector provided source and reference images. A standalone browser rendering with missing or mocked IPC is not a valid desktop capture.

Capture the pinned Tauri build first on Windows and Linux, using isolated test profiles and controlled synthetic servers. Record commit/OS/display backend/DPI/window size/theme/locale/motion/privacy flags and fixture state for each image. Capture Home empty/ready/connecting/connected/paused/reconnecting/failure/blocked, chart windows/map/privacy variants, all routing tabs, server filters/actions/chain/free/import/protected flows, all Settings groups and sheets, Tests/probe states, Activity tabs/empty, DNS conflict/standalone, updates/check/stage/result, and mini/tray. Cover EN/FA, light/dark, system/contrast, 100/125%, narrow/wide and reduced motion. Mark any platform/state unavailable and record the reason. Capture interaction recordings for drag, focus, animation and native window behavior. Use synthetic addresses and redact secrets/IPs in artifacts.

## Migration order and acceptance

| Phase | Checkpoint required to proceed |
| --- | --- |
| 1. Reference and compatibility | Build and run the audited Tauri version on Windows/Linux, get fresh captures and resource baselines, then build the pinned GPUI examples and minimal isolated probes for native rendering, RTL/input, mini/tray and legacy hardware. Record blockers and supported matrix. Stop for an explicit decision if a baseline capability cannot be preserved. |
| 2. Separate desktop host | Extract backend from Tauri entry point without changing current runtime behavior, then run original integration/build tests on affected targets including macOS compile/package path. Cover native data path/profile migration first. Keep async controller and state comparison tests before native screen work. |
| 3. Foundation and read-only screens | Port tokens/assets/locale/focus and text widgets; implement native navigation, window/tray shell and overlays. Check EN/FA goldens, keyboard/a11y, all static views and window lifecycle with representative data; no entitlement changes. |
| 4. Core flows | Port profile/session, import/servers/free/chain, split/DNS, Settings, Tests/Activity, privacy and local control with typed worker results. Use parity checklists, cancellation/failure cases, backend fixture comparisons and unchanged permission tests. |
| 5. Graphics and full integration | Port live chart, map/globe, mini and all timing/animation interactions. Verify hidden/tray polling, focus masking, DPI, reduced motion, accessibility and responsiveness on the agreed low-end matrix. |
| 6. Package and measure | Run locked release tests and packaging, upgrades, clean online/offline installs and uninstall, legacy profile and sidecar tests, update isolation, performance comparison. Only after passing may an explicitly authorized draft prerelease be prepared. No automatic public release, direct pushes to main/beta, or merges without approval. |

For phase 1, use a disposable test profile and run the Tauri build from the audited commit using the existing platform package scripts. In a separate GPUI checkout at the pin, run the upstream examples with `cargo run --locked -p gpui --example hello_world`, then `input`, `painting` and `window` on each platform. On Linux, confirm which display backend the examples opened against. Then record a small, separately buildable compatibility probe with the candidate dependency selection for app-specific RTL/IME, window/tray and GPU cases. The Phase 1 report should include exact revisions, toolchain, commands, adapter/driver, window behavior and screenshot provenance.

### Test strategy

- Run the existing version check and `cargo test --locked --release --manifest-path windows/Cargo.toml` with the package scripts’ verified `KASRANG_TEST_XRAY`, then `cargo build --locked --release --manifest-path windows/Cargo.toml` after each meaningful backend/host change. Run privileged firewall tests on disposable hosts only. Keep existing real core config, subscription, routing, DNS, storage, proxy recovery, process, backup, protected link, IP data, updater and platform tests. At native checkpoints, run the equivalent locked native targets and existing Tauri target checks.
- Use Rust fixture tests for requests/snapshots, preserving defaults, redaction, revisions and failures. Test both GPUI display backends separately on Linux, native UI automation on Windows, and screenshot comparisons at documented DPI. Assert focus/labels/keyboard and accessibility tree with Narrator and Orca where supported. Include offline, clean install, crash recovery, denied permissions, missing tray/portal, cross-window concurrency and old-profile restart cases.
- Benchmark Tauri and GPUI with identical core/data, release optimization, OS power mode, display settings, fixture profiles and same workload. Measure whole app process tree including WebView/sidecars and report application and sidecar costs separately. Record cold/warm ready time, peak and steady private memory or proportional set size, CPU time and wakeups, paint/frame/input latency, GPU memory, and package size. Trace idle visible, hide-to-tray, mini open, live tunnel idle/active, map/chart animation, large list/scroll and repeated connect/disconnect. Repeat runs, report sample count and median/tail with hardware/driver/backend and raw artifacts.
- **Release acceptance:** all checked-in desktop surface rows and source-indexed actions accounted for, no unsupported baseline platforms silently dropped, behavior/security/RTL and package parity pass, no WebView renderer dependency or process on GPUI targets, stable/experimental channels isolated, and a reproducible substantial reduction on agreed low-end systems. Proposed gate for maintainer agreement before implementation is at least 30% lower steady app-tree memory in visible idle and 20% lower while connected with mini closed, and no regression in median startup or idle CPU on the minimum test matrix. Treat these as proposed targets, never as measured results. A platform exception requires an explicit decision before release.

### Audit test results and remaining work

- Verified recursive tree, text blob integrity, existing version alignment, 14 screenshot Git object IDs, decoding and dimensions. Static checks and coverage counts are recorded with the source indexes below.
- Pending Windows/Linux native builds and GUI tests, fresh screenshots, GPU/IME/tray experiments, native dependency resolution, installed-profile and WebView-local preference extraction fixtures, packaging/updater exercises, and benchmarks. No runtime results are claimed.
- Next actionable phase is **reference and compatibility** in the order table. Record results and blockers in this file before extracting or rewriting the desktop.

## Source indexes for parity checks

Identifiers below refer to the audited source, so each port can be checked back to its original markup, styles and handlers. JavaScript-generated controls also appear in the modal and event indexes.

### Static elements in index.html

- **Shell** · `sidebar-toggle`, `data-go=home`, `data-go=servers`, `data-go=split`, `data-go=resolver`, `data-go=tests`, `data-go=settings`, `privacy`, `data-go=log`, `side-status`, `page-title`, `header-actions`, `customize`, `mini`, `profiles`, `data-import=None`, `firewall-warning`, `chain-status`, `guide`, `layout-preview`, `update-notice`, `update-label`, `update-bar`, `update-stats`, `install-update`, `dismiss-update`, `copied-notice`, `copied-label`, `import-copied`, `dismiss-copied`, `notice`
- **home** · `home`, `route-map`, `projection`, `world`, `from`, `to`, `phase`, `subtitle`, `power`, `alternate`, `feed-warning`, `timed-pause`, `readings`, `elapsed`, `latency-label`, `latency`, `test-one`, `home-address`, `ip-flag`, `ip-label`, `ip`, `ip-country`, `ip-visibility`, `ip-refresh`, `leak-test`, `home-budget`, `connection-card`, `current`, `server-name`, `server-info`, `mode-card`, `modes`, `data-mode=tun`, `data-mode=proxy`, `data-mode=system`, `mode-help`, `lan`, `home-tools`
- **meter** · `meter`, `rx`, `tx`, `data-range=1m`, `data-range=5m`, `data-range=session`, `chart`, `totals`, `peaks`
- **servers** · `servers`, `data-server-view=mine`, `data-server-view=free`, `servers-mine`, `server-search`, `test-all`, `fastest`, `seal-btn`, `server-menu`, `first-reply`, `chain-open`, `seal-open`, `cleanup`, `favorites`, `sort-ping`, `group-filter`, `country-filter`, `protocol-filter`, `tag-filter`, `stream-country`, `feed-history`, `refresh-feed`, `remove-feed`, `batch-progress`, `batch-bar`, `batch-count`, `cancel-batch`, `feeds`, `server-count`, `server-list`, `free`, `free-scan`, `free-clear-dead`, `free-dead-count`, `free-status`, `free-sources`, `free-list`
- **split** · `split`, `active-rules`, `simulate`, `data-tab=destinations`, `data-tab=domains`, `data-tab=apps`, `destinations`, `ip-enabled`, `destinations-body`, `network-form`, `network`, `networks`, `country-count`, `country-search`, `country-list`, `domains`, `domains-enabled`, `domains-body`, `block-ads`, `services`, `domain-form`, `domain`, `domain-action`, `direct`, `blocked`, `copy-rules`, `paste-rules`, `apps`, `apps-enabled`, `apps-mode`, `apps-tun`, `apps-body`, `data-apps=skip`, `data-apps=only`, `browse-app`, `app-names`, `app-count`, `refresh-apps`, `app-search`, `running-apps-list`, `app-form`, `app`, `save-hint`, `save-rules`
- **resolver** · `resolver`, `dns-status`, `dns-title`, `dns-detail`, `dns-stop`, `dns-add`, `dns-list`
- **tests** · `tests`, `test-access`, `tests-leak`, `path-test`, `speed-test`, `network-probe`, `data-check=quality`, `data-check=YouTube`, `data-check=Telegram`, `data-check=X`, `data-check=Instagram`, `quality-result`
- **settings** · `settings`, `find-settings`, `data-theme-choice=system`, `data-theme-choice=light`, `data-theme-choice=dark`, `data-language=system`, `data-language=en`, `data-language=fa`, `style-options`, `contrast-mode`, `reduce-motion`, `session-summary`, `autoConnect`, `login`, `trayServers`, `hotkey-row`, `hotkeys`, `hotkey-note`, `tray`, `timer`, `schedule`, `protection-summary`, `killSwitch`, `autoReconnect`, `data-summary`, `ultraLowUsage`, `autoFailover`, `subAutoRefreshHours`, `proxy-summary`, `tunProxy`, `tun-lan-row`, `tunLan`, `localLan`, `systemProxy`, `proxy-port-form`, `port`, `http-port`, `save-proxy-port`, `dns-summary`, `port-form`, `dns`, `vpnDoh`, `vpnDoq`, `ipv6`, `blockQuic`, `udp-priority-row`, `udpPriority`, `udp-priority-note`, `method`, `url`, `save-port`, `origin-check`, `noHistory`, `hourly-clear`, `dns-warning`, `logLevel`, `settings-pin`, `local-control`, `report`, `backup`, `restore`, `presence`, `rpc-status`, `data-rpc=enabled`, `data-rpc=country`, `data-rpc=latency`, `data-helped=None`, `data-rpc=mode`, `data-rpc=duration`, `data-rpc=traffic`, `data-rpc=button`, `data-rpc=hideOffline`, `rpc-label`, `rpc-icon`, `rpc-details`, `rpc-state`, `rpc-time`, `rpc-get`, `app-version`, `updates`, `replay-guide`, `background-download`, `quiet-setup-row`, `quiet-setup`, `core-version`, `beta-updates`
- **log** · `log`, `data-activity=timeline`, `data-activity=health`, `data-activity=raw`, `refresh-log`, `clear-log`, `events`, `raw`, `log-filter`, `log-source`, `log-search`, `copy-log`, `log-count`, `lines`
- **sheet** · `sheet`, `sheet-title`, `close-sheet`, `sheet-body`, `sheet-error`
- **ask** · `ask`, `ask-text`, `ask-no`, `ask-yes`
- **import-dialog** · `import-dialog`, `import-form`, `data-import-mode=text`, `data-import-mode=proxy`, `import-text`, `source`, `import-proxy`, `proxy-type`, `proxy-name`, `proxy-host`, `proxy-port`, `proxy-user`, `proxy-pass`, `proxy-hint`, `group`, `seal-pass`, `file`, `import-error`, `open-file`, `cancel-import`

### Static elements in mini.html

- **Shell** · `state`, `clock`, `hide`, `mini-map`, `name`, `traffic`, `toggle`, `pause`

### All 45 registered Tauri commands

- **Session, routing and selection** · `dispatch`, `countries`, `ping`, `validate_routes`, `running_apps`, `browse_app`, `copied_config`, `lan_info`, `export_server`, `simulate_route`, `list_profiles`
- **Meters, mini, activity and health** · `traffic`, `traffic_history`, `list_budgets`, `widget_state`, `toggle_mini_window`, `timeline`, `clear_timeline`, `server_health`, `clear_server_health`
- **Backup, locale, privacy and local control** · `export_backup`, `save_backup`, `set_language`, `system::tray_privacy`, `remote_backup::webdav_backup`, `automation::local_control`
- **Network, DNS/leak checks and core** · `public_ip`, `map_origin`, `network_epoch`, `probe::network_echo`, `path_test`, `quality_check`, `speed_sample`, `start_leak_test`, `finish_leak_test`, `core_version`
- **Updates and protected/free configs** · `check_update`, `updates::install_update`, `seal_peek`, `seal_create`, `seal_inspect`, `free_scan`, `free_dead_count`, `free_clear_dead`, `free_sources`

The 33 serialized `dispatch` kinds are `load`, `status`, `setChain`, `cleanFailed`, `connect`, `disconnect`, `pause`, `pauseFor`, `resume`, `saveProfile`, `applyProfile`, `deleteProfile`, `setDataBudget`, `resetDataBudget`, `importBackup`, `import`, `refresh`, `restoreSubscription`, `unsubscribe`, `favorite`, `editOutbound`, `editServer`, `duplicateServer`, `select`, `remove`, `saveDns`, `deleteDns`, `connectDns`, `disconnectDns`, `discord`, `discordPreview`, `configure`, `log`. Internal-only request variants are `Prepared`, `Refreshed`, `VpnDns`.
The mini calls `countries`, `widget_state`, `toggle_mini_window` and `dispatch` (Connect, Disconnect, Resume, PauseFor), and uses the drag capability. Preserve that narrow surface.

### Dynamic sheets and confirmations

**app.js**

- [app.js:297](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/app.js#L297) ask · Discard unsaved routing changes?
- [app.js:508](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/app.js#L508) panel · Subscription history
- [app.js:521](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/app.js#L521) ask · Replace this subscription with the servers it had before this change?
- [app.js:533](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/app.js#L533) ask · Delete 
- [app.js:540](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/app.js#L540) ask · Permanently remove manual servers after three failed batches in this session. Each batch needs a successful reply. Favorites, grouped and selected servers are kept.
- [app.js:867](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/app.js#L867) panel · Service rules
- [app.js:911](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/app.js#L911) ask · Replace destinations with 

**chain.js**

- [chain.js:6](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/chain.js#L6) panel · Chain Tunnel

**dashboard.js**

- [dashboard.js:54](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/dashboard.js#L54) panel · Pause connection
- [dashboard.js:59](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/dashboard.js#L59) panel · Connection profiles
- [dashboard.js:72](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/dashboard.js#L72) ask · Apply 
- [dashboard.js:76](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/dashboard.js#L76) ask · Delete 
- [dashboard.js:82](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/dashboard.js#L82) panel · Dynamic title
- [dashboard.js:92](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/dashboard.js#L92) panel · Xray outbound
- [dashboard.js:128](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/dashboard.js#L128) panel · Server health
- [dashboard.js:165](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/dashboard.js#L165) ask · Clear this server’s measurements?
- [dashboard.js:172](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/dashboard.js#L172) panel · Share server
- [dashboard.js:181](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/dashboard.js#L181) ask · Delete 
- [dashboard.js:185](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/dashboard.js#L185) panel · Edit server
- [dashboard.js:217](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/dashboard.js#L217) panel · Data budget
- [dashboard.js:230](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/dashboard.js#L230) ask · Reset usage for 
- [dashboard.js:234](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/dashboard.js#L234) panel · Edit DNS / Add DNS
- [dashboard.js:248](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/dashboard.js#L248) ask ·  can’t run together with the VPN. 
- [dashboard.js:277](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/dashboard.js#L277) ask · Delete 
- [dashboard.js:302](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/dashboard.js#L302) panel · Test a route
- [dashboard.js:315](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/dashboard.js#L315) panel · Restore backup / Save encrypted backup
- [dashboard.js:327](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/dashboard.js#L327) ask · Replace current data with this backup?
- [dashboard.js:335](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/dashboard.js#L335) panel · LAN proxy
- [dashboard.js:553](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/dashboard.js#L553) panel · Check beta separately / Check for updates
- [dashboard.js:740](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/dashboard.js#L740) panel · Leak test
- [dashboard.js:865](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/dashboard.js#L865) ask · Clear 
- [dashboard.js:951](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/dashboard.js#L951) panel · Connection test
- [dashboard.js:973](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/dashboard.js#L973) panel · Network path
- [dashboard.js:1001](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/dashboard.js#L1001) panel · Speed test
- [dashboard.js:1019](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/dashboard.js#L1019) panel · Data & diagnostics

**free.js**

- [free.js:129](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/free.js#L129) ask · Clear the local dead-host blocklist so previously failed servers can be tested again?
- [free.js:226](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/free.js#L226) panel · Protected link (kadooberry://)

**guard.js**

- [guard.js:28](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/guard.js#L28) panel · Settings PIN
- [guard.js:63](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/guard.js#L63) ask · Remove Settings PIN?

**workspace.js**

- [workspace.js:51](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/workspace.js#L51) panel · Browser & local control
- [workspace.js:122](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/workspace.js#L122) panel · Color & text size
- [workspace.js:165](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/workspace.js#L165) panel · Connection schedule
- [workspace.js:272](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/workspace.js#L272) panel · Customize home


### Listeners, bindings and periodic triggers

The groups below index DOM event properties and explicit subscriptions. Rust callbacks and worker lifetimes are covered above.

- [app.js](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/app.js) · `click`, `resize`, `loadingdone`, `languagechanged`, `pointerdown`, `animationend`, `onclick`, `onclose`, `onchange`, `oninput`, `onsubmit`, `oncontextmenu`, `onkeydown`, `ontoggle` · controls `ask-yes`, `ask-no`, `current`, `proxy-type`, `open-file`, `file`, `cancel-import`, `import-dialog`, `source`, `import-form`, `server-search`, `tag-filter`, `country-filter`, `protocol-filter`, `group-filter`, `favorites`, `sort-ping`, `refresh-feed`, `feed-history`, `remove-feed`, `test-one`, `cancel-batch`, `stream-country`, `first-reply`, `test-all`, `fastest`, `presence`, `vpnDoq`, `vpnDoh`, `port`, `proxy-port-form`, `port-form`, `logLevel`, `dns-add`, `dns-stop`, `timer`, `country-search`, `app-search`, `apps-tun`, `refresh-apps`, `browse-app`, `network-form`, `app-form`, `services`, `domain-form`, `copy-rules`, `paste-rules`, `save-rules`, `log-search`, `copy-log`, `refresh-log`, `clear-log`
- [chain.js](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/chain.js) · `ondragstart`, `ondragend`, `ondragover`, `ondrop`, `oninput`, `onclick` · controls `chain-open`, `chain-status`
- [dashboard.js](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/dashboard.js) · `visibilitychange`, `focus`, `languagechanged`, `online`, `offline`, `blur`, `click`, `mask-ips`, `close`, `onclick`, `oninput`, `onkeydown`, `onchange`, `onpointermove`, `onclose` · controls `home-budget`, `tests-leak`, `path-test`, `network-probe`, `speed-test`, `noHistory`, `report`, `ip-visibility`, `import-copied`, `dismiss-copied`, `install-update`, `dismiss-update`, `sheet`, `close-sheet`, `subAutoRefreshHours`, `block-ads`
- [free.js](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/free.js) · `onchange`, `onclick`, `oninput`
- [globe.js](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/globe.js) · `pointerdown`, `lostpointercapture`, `pointermove`, `keydown`
- [guard.js](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/guard.js) · `close`, `visibilitychange`, `blur`, `onchange`, `onkeydown`, `onclick`
- [help.js](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/help.js) · `languagechanged`, `scroll`, `resize`, `keydown`, `onpointerenter`, `onpointerleave`, `onfocus`, `onblur`, `onclick`
- [i18n.js](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/i18n.js) · `storage`
- [mini.js](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/mini.js) · `storage`, `languagechanged`, `onclick`, `onvisibilitychange` · controls `toggle`, `pause`, `hide`
- [workspace.js](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/workspace.js) · `languagechanged`, `toggle`, `onclick`, `onchange`, `oninput`, `onpointerdown`, `onpointermove`, `onlostpointercapture` · controls `local-control`, `style-options`, `schedule`, `replay-guide`, `customize`
- [world.js](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/world.js) · `change`, `visibilitychange`, `focus`, `blur`, `languagechanged`, `onclick`, `onpointermove`, `onkeydown`

### Persisted WebView preferences

- [app.js](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/app.js) · `privacy`, `guideSeen`, `settings-pin`, `sortByPing`, `autoClean`, `logo`
- [dashboard.js](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/dashboard.js) · `quietSetup`, `autoStage`, `dismissedUpdate`, `lastLowUsageUpdateCheck`, `originCheck`, `dns-warning`
- [free.js](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/free.js) · `freeSources`
- [i18n.js](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/i18n.js) · `language`
- [mini.js](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/mini.js) · `privacy`, `hideMiniName`, `hideMiniMap`, `trafficFirst`
- [workspace.js](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/workspace.js) · `sidebarCollapsed`, `privacy`, `originCheck`, `accent`, `hue`, `scale`, `logo`, `simple`, `daily-`, `daily-probe`, `daily-start`, `daily-end`, `daily-enabled`, `guideSeen`, `homeLayout`, `showRouteMap`
- [world.js](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/world.js) · `projection`
- Dynamic keys include `settings-pin`, the reduced-motion and high-contrast switches from `guard.js`, `hourly-clear` and `dns-warning` from `workspace.js`, and the resettable appearance/mini options listed above. Native persistence needs schema validation, safe default handling, and migration/rollback fixtures.

### CSS design tokens, motion and visual assets

**Custom property declarations in dashboard.css**

- [dashboard.css:133](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/dashboard.css#L133) `--muted: #8b90b8`, `--danger: #ff9eaa`, `--warn: #ffc46b`, `--primary: #c7adff`

- [dashboard.css](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/dashboard.css) keyframes · `update-in`
- [dashboard.css](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/dashboard.css) media conditions · `(max-width:900px)`, `(max-width:965px)`

**Custom property declarations in locale.css**

- [locale.css:9](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/locale.css#L9) `--text-font: "Inter","Dastkhat","Segoe UI",system-ui,sans-serif`
- [locale.css:10](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/locale.css#L10) `--text-font: "Dastkhat","Inter","Segoe UI",system-ui,sans-serif`
- [locale.css:63](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/locale.css#L63) `--text: #110d20`, `--muted: #39354a`, `--line: #706b7a`, `--line-strong: #50475f`
- [locale.css:64](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/locale.css#L64) `--primary: #5020a4!important`, `--on-primary: #fff`
- [locale.css:67](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/locale.css#L67) `--text: #fff`, `--muted: #e3def3`, `--line: #91899f`, `--line-strong: #d4cce6`
- [locale.css:68](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/locale.css#L68) `--primary: #d7c3ff!important`, `--on-primary: #190b32`
- [locale.css:86](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/locale.css#L86) `--piece: color-mix(in srgb,var(--primary) 9%,var(--surface))`
- [locale.css:89](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/locale.css#L89) `--piece: color-mix(in srgb,var(--primary) 20%,var(--surface))`

- [locale.css](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/locale.css) keyframes · `titleInEnd`
- [locale.css](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/locale.css) media conditions · `(forced-colors:active)`

- [mini.css](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/mini.css) keyframes · none
- [mini.css](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/mini.css) media conditions · none

**Custom property declarations in style.css**

- [style.css:4](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/style.css#L4) `--bg: #f3f4fa`, `--surface: #fff`, `--surface-2: #f7f8fc`, `--text: #13152e`, `--muted: #5c6080`
- [style.css:5](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/style.css#L5) `--line: #e4e6f0`, `--line-strong: #d4d7e5`, `--primary: #7040cf`, `--on-primary: #fff`, `--tonal: #efe8ff`
- [style.css:6](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/style.css#L6) `--track: #e9ebf4`, `--hover: #eef0f8`, `--danger: #c22f4f`, `--on-danger: #fff`, `--good: #0a8a6c`, `--warn: #b06a00`
- [style.css:7](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/style.css#L7) `--shadow-sm: 0 1px 2px #1316300f`
- [style.css:8](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/style.css#L8) `--shadow: 0 1px 2px #1316300d, 0 12px 30px -16px #13163033`
- [style.css:9](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/style.css#L9) `--shadow-lg: 0 40px 90px -24px #10123a66, 0 2px 6px #10123a14`
- [style.css:10](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/style.css#L10) `--spring: cubic-bezier(.34,1.56,.64,1)`
- [style.css:11](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/style.css#L11) `--out: cubic-bezier(.2,.8,.2,1)`
- [style.css:12](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/style.css#L12) `--raised: #fff`
- [style.css:14](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/style.css#L14) `--r-control: 10px`, `--r-card: 16px`, `--r-hero: 22px`
- [style.css:15](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/style.css#L15) `--gap: 12px`, `--gap-l: 24px`
- [style.css:20](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/style.css#L20) `--bg: #0e0e13`, `--surface: #17171f`, `--surface-2: #20202a`, `--text: #eef0ff`, `--muted: #a6aac6`
- [style.css:21](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/style.css#L21) `--line: #2b2b37`, `--line-strong: #31364f`, `--primary: #b69bff`, `--on-primary: #17143f`, `--tonal: #342550`
- [style.css:22](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/style.css#L22) `--track: #20202a`, `--hover: #1d2137`, `--danger: #ff9eaa`, `--on-danger: #3a0912`, `--good: #5fe0bf`, `--warn: #ffc46b`
- [style.css:23](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/style.css#L23) `--raised: #353445`
- [style.css:24](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/style.css#L24) `--shadow-sm: 0 1px 2px #0006`
- [style.css:25](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/style.css#L25) `--shadow: 0 1px 2px #0005, 0 14px 30px -16px #000c`
- [style.css:26](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/style.css#L26) `--shadow-lg: 0 40px 100px -20px #000e, 0 0 0 1px #ffffff0d`

- [style.css](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/style.css) keyframes · `ripple`, `spin`, `hop`, `zap`, `turn`, `bars`, `blink`, `draw`, `drop`, `halo`, `enter`, `titleIn`, `phaseIn`, `pulse`, `pop`, `float`, `tagIn`, `dialogIn`, `fade`, `toast`, `shimmer`, `preview-in`
- [style.css](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/style.css) media conditions · `(prefers-reduced-motion:no-preference)`, `(max-width:930px)`, `(prefers-reduced-motion:reduce)`, `(hover:hover)`, `(max-width:880px)`

- **All 35 entries in the desktop SVG path registry** · `eye`, `eyeOff`, `more`, `tune`, `profiles`, `mini`, `home`, `servers`, `route`, `settings`, `apps`, `log`, `star`, `plus`, `shield`, `router`, `power`, `pause`, `clock`, `signal`, `refresh`, `globe`, `arrow`, `trash`, `bolt`, `search`, `copy`, `paste`, `file`, `import`, `sun`, `moon`, `monitor`, `language`, `palette`.
- **Bundled flags** · 250 PNG flags plus `IR.svg` and `CREDITS.txt`. Asset codes · `AD`, `AE`, `AF`, `AG`, `AI`, `AL`, `AM`, `AO`, `AQ`, `AR`, `AS`, `AT`, `AU`, `AW`, `AX`, `AZ`, `BA`, `BB`, `BD`, `BE`, `BF`, `BG`, `BH`, `BI`, `BJ`, `BL`, `BM`, `BN`, `BO`, `BQ`, `BR`, `BS`, `BT`, `BV`, `BW`, `BY`, `BZ`, `CA`, `CC`, `CD`, `CF`, `CG`, `CH`, `CI`, `CK`, `CL`, `CM`, `CN`, `CO`, `CR`, `CU`, `CV`, `CW`, `CX`, `CY`, `CZ`, `DE`, `DJ`, `DK`, `DM`, `DO`, `DZ`, `EC`, `EE`, `EG`, `EH`, `ER`, `ES`, `ET`, `FI`, `FJ`, `FK`, `FM`, `FO`, `FR`, `GA`, `GB`, `GD`, `GE`, `GF`, `GG`, `GH`, `GI`, `GL`, `GM`, `GN`, `GP`, `GQ`, `GR`, `GS`, `GT`, `GU`, `GW`, `GY`, `HK`, `HM`, `HN`, `HR`, `HT`, `HU`, `ID`, `IE`, `IL`, `IM`, `IN`, `IO`, `IQ`, `IR`, `IS`, `IT`, `JE`, `JM`, `JO`, `JP`, `KE`, `KG`, `KH`, `KI`, `KM`, `KN`, `KP`, `KR`, `KW`, `KY`, `KZ`, `LA`, `LB`, `LC`, `LI`, `LK`, `LR`, `LS`, `LT`, `LU`, `LV`, `LY`, `MA`, `MC`, `MD`, `ME`, `MF`, `MG`, `MH`, `MK`, `ML`, `MM`, `MN`, `MO`, `MP`, `MQ`, `MR`, `MS`, `MT`, `MU`, `MV`, `MW`, `MX`, `MY`, `MZ`, `NA`, `NC`, `NE`, `NF`, `NG`, `NI`, `NL`, `NO`, `NP`, `NR`, `NU`, `NZ`, `OM`, `PA`, `PE`, `PF`, `PG`, `PH`, `PK`, `PL`, `PM`, `PN`, `PR`, `PS`, `PT`, `PW`, `PY`, `QA`, `RE`, `RO`, `RS`, `RU`, `RW`, `SA`, `SB`, `SC`, `SD`, `SE`, `SG`, `SH`, `SI`, `SJ`, `SK`, `SL`, `SM`, `SN`, `SO`, `SR`, `SS`, `ST`, `SV`, `SX`, `SY`, `SZ`, `TC`, `TD`, `TF`, `TG`, `TH`, `TJ`, `TK`, `TL`, `TM`, `TN`, `TO`, `TR`, `TT`, `TV`, `TW`, `TZ`, `UA`, `UG`, `UM`, `US`, `UY`, `UZ`, `VA`, `VC`, `VE`, `VG`, `VI`, `VN`, `VU`, `WF`, `WS`, `XK`, `YE`, `YT`, `ZA`, `ZM`, `ZW`.
- **Other desktop visuals** · `ensanic.svg`, HTML brand and hero artwork, inline shell glyphs, Windows ICO and Latin/Persian tray PNGs, the bundled atlas, SVG QR generated by Rust, four Discord preview PNGs and the five font files in `windows/web/fonts/`.
- [fa.json](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/i18n/fa.json) · 1331 top-level entries.
- [help.json](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/i18n/help.json) · 38 top-level entries.
- [services.json](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/i18n/services.json) · 5 top-level entries.
- [tokens.json](https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/windows/web/i18n/tokens.json) · 3 top-level entries.

### Verification performed

- Version alignment passed. Output was `Version 2.6.0`.
- Linux package script Bash syntax passed.
- macOS package script Bash syntax passed.
- Go sidecar build script Bash syntax passed.
- JavaScript syntax checks passed for 14 desktop and smoke-test scripts.
- JSON decoding passed for all 5 desktop web catalogs and the Tauri config and capabilities.

[en-desktop]: https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/docs/assets/en/desktop.webp
[en-dns]: https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/docs/assets/en/dns.webp
[en-leak]: https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/docs/assets/en/leak.webp
[en-protection]: https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/docs/assets/en/protection.webp
[en-proxy]: https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/docs/assets/en/proxy.webp
[en-routing]: https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/docs/assets/en/routing.webp
[en-servers]: https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/docs/assets/en/servers.webp
[fa-desktop]: https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/docs/assets/fa/desktop.webp
[fa-dns]: https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/docs/assets/fa/dns.webp
[fa-leak]: https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/docs/assets/fa/leak.webp
[fa-protection]: https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/docs/assets/fa/protection.webp
[fa-proxy]: https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/docs/assets/fa/proxy.webp
[fa-routing]: https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/docs/assets/fa/routing.webp
[fa-servers]: https://github.com/Ensanic/KadooBerry/blob/48ef451c274f800385ef79c547d854ae17d872a28c092e7a3711e9aa4b0148c9/docs/assets/fa/servers.webp
