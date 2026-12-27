# GPUI desktop migration rules

- Make substantially lower resource usage on low-end computers the primary goal.
- Preserve the existing UI and UX as closely as technically possible. Preserve typography, icons, colors, spacing, layouts, animations, interactions, themes, and localization.
- Do not redesign, simplify, remove, or replace existing features for convenience.
- Migrate only the Windows and Linux desktop applications. Do not modify the Android application.
- Reuse the existing Rust backend wherever possible. Preserve existing security boundaries and application behavior.
- Work exclusively on `feat/gpui-migration`, created from `main`. Never push directly to `main` or `beta`. Never merge branches without explicit approval.
- Never publish public releases automatically. Every migration release must be both a draft and a prerelease. Keep stable and experimental update channels isolated.
- Use native GPUI rendering without embedding a browser or WebView.
- Verify GPUI APIs against the actual dependency source and documentation for the version in use. Never invent APIs.
- Build and test after each meaningful change. Record the checks, results, and any blockers in `MIGRATION.md`.
- Maintain `MIGRATION.md` with progress, remaining tasks, known issues, architectural decisions, and test results.
- Avoid unrelated refactoring and unnecessary dependencies.
- Never fabricate benchmark results.
- Work incrementally and stop after completing the requested phase.
