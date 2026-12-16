# potree

Rust parser/loader for the Potree 2 point cloud format (`metadata.json`, `hierarchy.bin`,
`octree.bin`). Library crate, native + WASM. See `README.md` for examples.

## Module map

- `src/hierarchy.rs` — `Hierarchy<T>` entry point, `HierarchyAsync` trait, `PotreeHierarchyError`.
- `src/parse.rs` — `parse_flat_hierarchy`: `hierarchy.bin` chunk → flat `Vec<OctreeNode>`.
- `src/metadata.rs` — `metadata.json` model; point decoding (`DEFAULT` and `BROTLI` encodings).
- `src/morton.rs` — Morton decoding used by the `BROTLI` encoding.
- `src/point.rs` — `PointBuffer` (interleaved `f32` attributes) and its slices/layout.
- `src/octree/` — `OctreeNode`/`NodeType`, `Aabb`. Tree storage is left to the consumer.
- `src/asset/` — `PotreeAsset` trait (async range reads); `fs`, `http`, `url` implementations.
- `src/blocking/` — sync mirror of `asset/` and `hierarchy.rs`.
- `src/prelude.rs` — main types, traits and assets; add new user-facing ones here.
- `src/utils.rs` — `ConditionalSend`/`ConditionalSendFuture` (`Send` except on wasm32).

## Critical invariants

- Async and blocking APIs are hand-written mirrors: apply any logic change to both. Same for
  `parse_points_default` and `parse_points_brotli`.
- Only `NodeType::Proxy` nodes have a hierarchy left to load; others return `NothingToLoad`.
- `OctreeNode::parent`/`children` are indices into the returned `Vec` (parents first, loaded node at 0
  with `parent = None`).
- `children` entries are only meaningful where the `children_mask` bit is set (0 is the filler).
- Never reduce the precision of the file: compute in `f64` and expose it (`PointBuffer::positions`,
  `attribute_f64`, `Metadata::node_bounding_box`). The `f32` buffer and `Aabb` are lossy conveniences.
- Invalid input (truncated data, inconsistent metadata) must return an error, never panic.
- Public async trait methods return `impl ConditionalSendFuture`, never a bare `Send` bound: wasm
  futures are not `Send`.
- When both HTTP clients are enabled, `reqwest` takes precedence over `ehttp`.
- `glam` types are public API: keep the version aligned with the one used by Bevy.
- `bevy_pointcloud` tracks the `main` branch: its `main` must keep compiling.
- Never pin `wasm-bindgen` exactly, it would block downstream users. To build the WASM examples, the
  installed `wasm-bindgen` CLI must match the version in `Cargo.lock`.
- Every public item is documented (`missing_docs`); examples in docs must compile.

## Build & test

- Default features are empty, so always pass features. Native set (`$F`):
  `fs,ehttp,blocking_fs,blocking_reqwest,tokio_dev`.
- Prefer: `RUSTFLAGS="-Awarnings" cargo check -q --message-format=short --features $F` (saves tokens).
- Tests: `RUSTFLAGS="-Awarnings" cargo test -q --lib --tests --features $F`.
- After touching decoding or hierarchy code, if `assets/heidentor/` is downloaded (git-ignored):
  `cargo test -q --release --test heidentor --features blocking_fs -- --ignored`.
- When touching `#[cfg(feature)]` code, also check the affected features alone (e.g. `--features fs`).
- WASM check: `RUSTFLAGS='-Awarnings --cfg getrandom_backend="wasm_js"' cargo check -q --lib
  --target wasm32-unknown-unknown --features wasm` (also with `wasm_worker`).
- WASM examples: `./build_wasm.sh` and `./build_wasm_worker.sh` (nightly, `build-std`).
- `Cargo.lock` is intentionally not committed (library).

## Workflow

- Suspected bug: write a test that reproduces it and see it fail, only then fix it. They live in
  `tests/known_issues.rs`, `#[ignore]`d while open.
- `ROADMAP.md` tracks the work toward the 0.0.1 release; update it when an item is done.
- Think and run searches/greps in English; answer the user in French.
- If `docs/` contains architecture docs, check them before re-deriving design from source.
