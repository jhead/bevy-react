# Version support

The project targets one Bevy minor at a time. Use the plugin and the TypeScript renderer from the same revision.

| Component | Target |
| --- | --- |
| Bevy | 0.17.3 in the workspace lockfile |
| Rust | 1.90 or newer, edition 2024 |
| Boa | 0.21 |
| React | 19.1 or newer within React 19 |
| React reconciler | 0.32 |
| Example tooling | Node.js 22.12+ and pnpm 10 |

See the [Rust manifest](../plugin/Cargo.toml), [TypeScript manifest](../packages/bevy-react/package.json), [Cargo lockfile](../Cargo.lock) and [pnpm lockfile](../pnpm-lock.yaml) for dependency requirements and the tested resolution. Downstream applications resolve their own versions. Check for duplicate Bevy or React versions when integrating.

The headless widgets use Bevy's experimental UI widget feature. The reconciler also depends on version-specific React host APIs. When updating either dependency, run [automated checks](TESTING.md) and the [interactive scenarios](DEMO_SMOKE.md) together. Other Bevy minors have no compatibility guarantee.

WASM support is experimental. CI runs the WASM job queue in Node.js. Browser input, timers, fetch and rendering still need verification in the target game.
