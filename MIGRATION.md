# Desktop GPUI migration

## Progress

- Created `feat/gpui-migration` from `main` at `0134a212c102895ed48612be58345a9ab9e86946249a4e4ac25a1b69acaaaf2e`.
- Added permanent migration rules in `AGENTS.md`. This phase covers branch and documentation setup only.

## Architectural decisions

- Scope is Windows and Linux desktop. The Android application is outside the migration scope.
- Replace the Tauri WebView on desktop with native Rust GPUI rendering. Reuse existing Rust backend capabilities where possible and preserve security boundaries and application behavior.
- Keep stable and experimental update channels isolated. Any migration release must be both draft and prerelease.
- Treat the current desktop application as the reference for feature, visual, interaction, theme, and localization parity.

## Remaining tasks

- Inventory desktop features, UI states, shared backend entry points, security boundaries, and updater behavior.
- Identify and verify GPUI dependencies against their actual source and documentation.
- Capture reproducible baseline resource measurements on low-end Windows and Linux systems. Compare the native application under the same workloads once it is available.
- Migrate in scoped increments. Build and test each increment, check UI and UX parity, and record results here.
- Verify platform packaging and update-channel isolation before preparing any migration release.

## Known issues

- The cloud workspace had no checkout and its Git HTTPS proxy was unavailable during setup. Repository changes were made through the GitHub connector.
- GPUI compatibility, platform behavior, and resource usage remain unverified.

## Test results

- Setup changed Markdown documentation only. Application builds, runtime tests, and benchmarks were not run in this phase.
