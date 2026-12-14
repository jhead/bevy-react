# Settings form

Type a display name and an email address, toggle sound effects, drag the volume slider and select a quality level. [App.tsx](ui/src/App.tsx) keeps the form and validation state in React.

![Settings form](../../docs/media/forms.png)

## Run from the repository root

```sh
pnpm install --frozen-lockfile --ignore-scripts
pnpm --filter bevy-react build
pnpm --dir examples/forms/ui dev
```

In another terminal, run `cargo run -p forms`. To use an embedded UI instead, stop Vite and build the [release version](../../docs/BUILD.md).

```sh
pnpm --dir examples/forms/ui build
cargo run --release -p forms
```

Text selection uses an in-process clipboard. See [the Rust host](src/main.rs) and [Boa compatibility](../../docs/BOA_COMPAT.md).
