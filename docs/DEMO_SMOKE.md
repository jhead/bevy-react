# Verify an example build

## Headless checks

Run `./scripts/demo-smoke.sh` from the repository root to exercise the built React bundles through Boa and Bevy. These tests can inject input events directly. They cannot verify pointer picking, glyphs or rendered pixels. See [testing](TESTING.md) for individual commands.

## Interactive checks

On each supported platform, follow the [example commands](EXAMPLES.md) in development and release mode. Use a display and a working graphics driver. For the release pass, stop Vite and launch the packaged game from outside the source tree.

- [ ] **Demo** — the panel appears on the right. Increment, decrement and reset update the visible number. Rapid clicks produce one change per click.
- [ ] **Development reload** — edit a label in `examples/demo/ui/src/App.tsx`. The new label appears without restarting Bevy. Buttons still respond after repeated edits.
- [ ] **Menu** — hover, press and release inside and outside a button. The original colors return. Visit each panel and go back repeatedly.
- [ ] **Forms** — type quickly, select and replace text, try arrows, Home, End and the in-process clipboard. Move focus with Tab and by clicking. Check validation and scrolling, then exercise the checkbox, slider and select.
- [ ] **HUD** — compare the health and score labels with game state. **+10 Score** adds ten once. **Heal** raises health when it is below maximum.
- [ ] **Gallery** — visit each section and resize the window. Verify the UI remains readable at your target resolutions and display scales.
- [ ] **Failure handling** — use a test build with an intentional script error. Check the [debug overlay](TROUBLESHOOTING.md) or your game's fallback, then restore the valid bundle.
- [ ] **Exit** — close the window during an update and check that the process exits.

## Before shipping

Measure input latency, frame time, memory and outstanding work on target hardware. Include repeated mount and unmount cycles, a burst of state changes and a period of inactivity. Compare against the game's budgets. Inspect the entity map for retained UI after each cycle.

For browser targets, test the actual packaged app in the supported browsers. Check timers, promises, fetch, focus and shutdown. A successful WASM build establishes compilation only.
