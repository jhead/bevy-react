# Binary op protocol (BRRP)

Bevy-React Render Protocol — a compact little-endian batch format for the hot React → Bevy mutation path (`CreateNode`, `UpdateNode`, `AppendChild`, …).

Both the binary and individual operation paths enqueue `ReactClientProto` messages for Bevy. When the host registers `__react_commit_ops` (`binary_ops` feature), the TS reconciler **auto-detects** it and uses BRRP by default.

## Status

| Piece | State |
|---|---|
| Schema + design notes | This doc |
| Rust encode/decode (`plugin/src/react/proto/`) | Landed; unit-tested (inline + string table) |
| Cargo feature `binary_ops` | Registers `__react_commit_ops` |
| TS encode/decode (`packages/bevy-react/src/protocol.ts`) | Landed; golden-byte + round-trip tests |
| TS reconciler binary commit path | Default when `__react_commit_ops` exists |
| Soak / integration | TS reconciler soak + `plugin/tests/binary_ops_soak.rs` |

## Enabling the binary hot path

**Host** (registers `__react_commit_ops`):

```bash
cargo build --manifest-path plugin/Cargo.toml --features binary_ops
# examples: features = ["binary_ops"] on the bevy_react dependency
```

**JS reconciler** — no opt-in needed when the host has the feature:

```
Priority:
  1. createBevyApp(<App />, { binaryOps })
  2. globalThis.__BEVY_REACT_BINARY_OPS when set
     (true | 1 | "1" → on; any other value → off)
  3. typeof __react_commit_ops === "function" → on
  4. else → enum natives
```

### Force the enum path

```js
createBevyApp(<App />, { binaryOps: false });
// or
globalThis.__BEVY_REACT_BINARY_OPS = 0; // also false / "0"
```

### Force binary without relying on auto-detect

```js
createBevyApp(<App />, { binaryOps: true });
// or
globalThis.__BEVY_REACT_BINARY_OPS = 1;
```

When binary is active, mutation RPCs are queued during the React commit and flushed once via `__react_commit_ops(Uint8Array)` from `resetAfterCommit`. The renderer reserves node IDs from the host in blocks. This shares an ID space with other bundles and the individual operation path.

## Why binary batches

A batch carries the root ID once and groups all operations into one JavaScript-to-host call. Both transports still serialize props to JSON. Profile representative screens before choosing a transport for performance.

## Frame layout (v1)

All multi-byte integers are **little-endian**.

```
Frame {
  magic:      u32   // ASCII "BRRP" on the wire (B at low byte) = 0x50525242
  version:    u16   // 1
  flags:      u16   // bit0 = FLAG_STRING_TABLE; other bits rejected
  [table: {         // only when FLAG_STRING_TABLE
    count: u32
    entries: String[count]   // index 0 reserved / unused
  }]
  root_id:    String | StringRef
  op_count:   u32
  ops:        Op[op_count]
}

String {
  len:   u32
  utf8:  u8[len]
}

StringRef = u32 index   // 0 ⇒ inline String follows; else table[index]
```

`root_id` is written **once per frame** and expanded onto each decoded `ReactClientProto` message.

### Opcodes

| Code | Name | Payload |
|---|---|---|
| `0x01` | CreateNode | `node_id:u64`, `node_type:String or StringRef`, `props_json:String or StringRef` |
| `0x02` | CreateText | `node_id:u64`, `content:String or StringRef` |
| `0x03` | AppendChild | `parent_id:u64`, `child_id:u64` |
| `0x04` | InsertBefore | `parent_id:u64`, `child_id:u64`, `before_id:u64` |
| `0x05` | RemoveChild | `parent_id:u64`, `child_id:u64` |
| `0x06` | UpdateNode | `node_id:u64`, `props_json:String or StringRef` |
| `0x07` | UpdateText | `node_id:u64`, `content:String or StringRef` |
| `0x08` | DestroyNode | `node_id:u64` |
| `0x09` | ClearContainer | _(none)_ |
| `0x0A` | Commit | _(none)_ → `ReactClientProto::Complete` |

Props remain JSON strings in v1 (style conversion still parses JSON). A later revision can intern style keys or send typed prop bags.

## Frame-aligned commits

One BRRP frame = one React commit batch for a single root:

1. Reconciler encodes all mutations for the commit into one buffer (plus trailing `Commit`).
2. Host decodes and enqueues `ReactClientProto` messages in order.
3. Trailing `Commit` (`0x0A`) maps to `Complete` (same marker the enum path already uses).

A decoded binary commit enters the mutation queue under one lock. Bevy takes a snapshot of the queue for each update and processes the snapshot in order.

## String interning (`FLAG_STRING_TABLE`)

When `flags & FLAG_STRING_TABLE` is set, the frame includes a string table after `flags`, and every string field is a `StringRef` (`u32` index). Index `0` is reserved as an inline escape (`0` + following `String`).

```rust
encode_batch_with(&root, &ops, EncodeOptions { string_table: true }).unwrap();
```

```ts
encodeBatch(rootId, ops, { stringTable: true });
```

The reconciler binary path currently uses **inline strings** (`flags == 0`) for soak simplicity; pass `{ stringTable: true }` to the encoder when you want interning. Decoders reject unknown flag bits so old hosts fail loudly.

## Dual path

| Path | How |
|---|---|
| **Binary (default when host has `binary_ops`)** | Queue ops → `encodeBatch` → `__react_commit_ops` → `decode_protos` → same channel |
| **Enum** | `__react_create_node`, `__react_append_child`, … → `ReactClient::send` |

## Rust API

```rust
use bevy_react::react::proto::{decode_batch, encode_batch, encode_batch_with, BinaryOp, EncodeOptions};

let bytes = encode_batch("root", &[
    BinaryOp::CreateNode {
        node_id: 1,
        node_type: "bevy-node".into(),
        props_json: "{}".into(),
    },
    BinaryOp::Commit,
]).unwrap();
let (root, ops) = decode_batch(&bytes).unwrap();

let interned = encode_batch_with(&root, &ops, EncodeOptions { string_table: true }).unwrap();
assert_eq!(decode_batch(&interned).unwrap(), (root, ops));
```

`encode_protos` / `decode_protos` convert to/from `ReactClientProto`.
