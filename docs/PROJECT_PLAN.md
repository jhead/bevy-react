# Release readiness

The immediate goal is a reliable native game UI using trusted, bundled JavaScript. Both packages are pre-release. See [version support](BEVY_VERSION.md) for the current targets.

## Available now

- React roots, reconciliation and [native input](ARCHITECTURE.md) backed by Bevy UI.
- [Resource and query stores, commands and TypeScript generation](BRIDGE.md).
- [Style props](STYLE_PROPS.md), interaction states, Bevy widgets and [named gameplay components](ECS_ESCAPE.md).
- [Development reloads](GETTING_STARTED.md), [packaged UI](BUILD.md), [diagnostics](TROUBLESHOOTING.md) and [inspectors](DEVTOOLS.md).
- [Five examples](EXAMPLES.md), two [mutation transports](PROTO.md) and [automated checks](TESTING.md).

## Release gates

### Native game

1. Run the renderer, Rust and built-bundle tests for the exact revision being shipped. Keep the Rust and TypeScript dependency locks together.
2. Run the [interactive checklist](DEMO_SMOKE.md) on the target OS and hardware. Check visible text after updates, rapid input, multiple screen transitions, resizing, reload and shutdown.
3. Check late-mounted screens, independently loaded bundles and teardown. In a long session, verify entity counts and memory stabilize after repeated opens and closes.
4. Record input latency, frame times and queue depth on realistic screens. The game team sets the acceptable budgets. A larger UI or slower device can change the result.
5. Launch the packaged build without Vite or a source checkout. Exercise script failure and the game's fallback before distributing it.

### Public packages and additional targets

- Smoke-test installed Cargo and npm artifacts in a separate consumer project. Publish compatible versions together and document migration steps.
- Test a real browser application before treating WASM as a supported runtime. Cover async jobs, equal-deadline timers, input and shutdown.
- Verify accessibility and navigation requirements on the target devices. Current text editing uses an in-process clipboard. The portal component is an overlay within the current tree.

## Scope

Use [Boa-compatible packages](BOA_COMPAT.md). The project does not provide a browser DOM, full CSS compatibility, the operating system clipboard, or the standalone React DevTools protocol. Treat UI scripts and development servers as trusted game code.
