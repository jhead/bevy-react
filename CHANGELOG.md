# Changelog

The Rust crate and TypeScript package are in development. Their manifest versions do not indicate a registry release.

## Unreleased

### Added

- React renderer for native Bevy UI with hooks, input, interactive styles, forms and named gameplay components.
- Data bridge for resource and query subscriptions, asynchronous commands and generated TypeScript bindings.
- Optional binary render protocol, local inspectors and an in-game error overlay.
- Vite hot reload and release bundles loaded from embedded source, Bevy assets or a native file.
- Counter, menu, forms, HUD and gallery examples, with [build instructions](docs/EXAMPLES.md).
- Workspace dependency locks, crate documentation and integration checks using built React bundles.
- Per-root startup status and retry support, typed themes and primary window subscriptions.
- Native grid tracks, inherited typography and opacity, transforms and nine-slice backgrounds.

### Changed

- The gallery inspector is opt-in. Use `cargo run -p gallery --features devtools` to enable the local WebSocket.
- Style animation tracks are now internal. Use style props and transitions in place of the former low-level `ColorAnim` and `FloatAnim` types.
- The built-in error overlay appears by default in debug builds. Enable `error-overlay` to show it in release builds.
- The renderer uses React 19.1+ within React 19 as a peer dependency. See [version support](docs/BEVY_VERSION.md).
- The examples embed the production JavaScript bundle at compile time. [Build the UI](docs/BUILD.md) before running a release example.

### Fixed

- Restore the latest state for late-mounted UIs and route input to the right root when several bundles are active.
- Release nested entity mappings during clears and teardown. Remount existing roots after a native context restart.
- Apply text layout, pointer settings and interaction overrides consistently. Preserve required text components during updates.
- Advance asynchronous jobs without blocking on HTTP requests and keep timers with equal deadlines.

See [release readiness](docs/PROJECT_PLAN.md) for remaining platform and integration checks.
