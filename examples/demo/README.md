# Counter and text input

Mount a React panel on the right side of a Bevy window. Click **Increment**, type in the field and edit the label in [App.tsx](ui/src/App.tsx) to see Vite reload it.

![Counter and text input](../../docs/media/demo.png)

## Run from the repository root

```sh
pnpm install --frozen-lockfile --ignore-scripts
pnpm --filter bevy-react build
pnpm --dir examples/demo/ui dev
```

In another terminal, run `cargo run -p demo`. To use an embedded UI instead, stop Vite and build the [release version](../../docs/BUILD.md).

```sh
pnpm --dir examples/demo/ui build
cargo run --release -p demo
```

See [the Rust host](src/main.rs) and [the setup guide](../../docs/GETTING_STARTED.md).
