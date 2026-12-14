# Examples

Each example pairs a Bevy host in `src/main.rs` with a React app in `ui/src/`. From the repository root, install dependencies and build the renderer once.

```sh
pnpm install --frozen-lockfile --ignore-scripts
pnpm --filter bevy-react build
```

Pick a row. Run the UI command in one terminal, then the game command in another. Start one Vite server at a time on port 5173.

| Example | Start Vite | Run Bevy | Try it |
| --- | --- | --- | --- |
| [Demo](../examples/demo/) | `pnpm --dir examples/demo/ui dev` | `cargo run -p demo` | Change the counter, type text, edit the UI |
| [Menu](../examples/menu/) | `pnpm --dir examples/menu/ui dev` | `cargo run -p menu` | Switch between Play, Options and Credits |
| [Forms](../examples/forms/) | `pnpm --dir examples/forms/ui dev` | `cargo run -p forms` | Edit settings, validate fields, adjust a slider |
| [HUD](../examples/hud/) | `pnpm --dir examples/hud/ui dev` | `cargo run -p hud` | Add score and heal via the [data bridge](BRIDGE.md) |
| [Gallery](../examples/gallery/) | `pnpm --dir examples/gallery/ui dev` | `cargo run -p gallery` | Browse controls and [inspect entities](DEVTOOLS.md) |

## Screenshots

| [Counter and text input](../examples/demo/ui/src/App.tsx) | [Main menu](../examples/menu/ui/src/App.tsx) |
| --- | --- |
| ![Demo counter and input](media/demo.png) | ![Menu navigation](media/menu.png) |
| [Settings](../examples/forms/ui/src/App.tsx) | [HUD](../examples/hud/ui/src/App.tsx) |
| ![Settings form](media/forms.png) | ![Player health and score](media/hud.png) |

[![Component gallery with the available controls](media/gallery.png)](../examples/gallery/)

## Run without Vite

Build the selected UI before compiling the release binary. For example, to run the HUD with an embedded UI, use these commands.

```sh
pnpm --dir examples/hud/ui build
cargo run --release -p hud
```

For other examples, change `hud` in both commands. To build every UI at once, use `pnpm --filter "./examples/*/ui" run build` after building the renderer. See [packaging](BUILD.md) and [interactive checks](DEMO_SMOKE.md).

On a machine with a display, `./scripts/capture-example-screenshots.sh` refreshes the example images in [media](media/).
