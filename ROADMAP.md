# Roadmap to 0.0.1

Goal: publish `potree` 0.0.1 on crates.io with correct decoding and an API we can keep.

Rule: a suspected bug gets a failing test first, and only then a fix.

## Order of work

1. **Bugs** (done).
2. **API cleanup**: A1, A2, A4-A8.
3. **Release**: R1-R6.

Step 2 breaks the API. `bevy_pointcloud` tracks the `main` branch, so migrate it at the same time.

## Bugs

Reproduced in `tests/known_issues.rs`.

| Id  | Status | Problem |
| --- | --- | --- |
| B01 | Fixed | Multi-element attributes misread; following ones shifted in BROTLI |
| B02 | Fixed | 64-bit attributes (`gps-time`) wrongly normalized; infinite when `min == max` |
| B03 | Fixed | Positions only available in `f32`: georeferenced points 10 cm apart collapse |
| B04 | Fixed | Positions read as unsigned |
| B05 | Fixed | Panic on truncated hierarchy or points, or inconsistent attributes |
| B06 | Fixed | Nodes with 0 bytes were requested and decoded |
| B07 | Fixed | `load_entire_hierarchy_from_proxy` panicked on a proxy with a parent |
| B08 | Removed | Snapshot topology (`slab`) |
| B09 | Fixed | `file://` URLs were not percent-decoded |
| B10 | Fixed | HTTP `200` accepted for a range request; now `RangeNotSupported` |
| B11 | Fixed | `PointBuffer::push` did not update `count`; panic on an empty layout |
| B12 | Not a bug | Normals are named `normal x/y/z` in practice; `NormalX/Y/Z` was never observed |
| B13 | Removed | `PointCloud::from_url` ambiguous (`slab`) |
| B14 | Fixed | Wrong density for deep georeferenced nodes, whose box collapses in `f32` |
| B15 | Fixed | `positions()` returned `None` for an empty node |

## Data model

**Decision (2026-12-16): expose the precision of the file.** Reducing it is not the role of this
library. Done without breaking the API:

- `PointBuffer::positions()` returns absolute `f64` positions, `attribute_f64()` any attribute.
- `Metadata::node_bounding_box()` returns the `f64` box of a node.
- The interleaved `f32` buffer stays, as a rendering convenience.

Cost: 24 more bytes per point for positions, 8 per element for 32-bit integers and 64-bit types.
Opt out with `Hierarchy::with_f64_values(false)`.

To decide before 0.1.0: keep both, or store each attribute once in its native type (`heidentor`: 27
bytes per point, against 76 today). Raw colors are not exposed yet: they are normalized, 255 maps to
0.996, and 8 or 16 bits is guessed per channel.

## API review

- **A1. Loading traits.** `HierarchyAsync` and `HierarchySync` have one implementor each, must be
  imported, and clash when both are. Use inherent methods, with a separate `blocking::Hierarchy`.
- **A2. Constructors.** Blocking ones are no longer `async`. Names are still inconsistent
  (`try_from_url`, `from_http_url`, `from_path`, `load`). Use the same set on every type.
- **A3. `PointCloud` / `slab`.** Done: removed. Tree storage is left to the consumer
  (`bevy_pointcloud` uses `slotmap`).
- **A4. Public surface.** Done: internals are hidden, unused items and error variants removed, the
  prelude is complete. Remaining: `#[non_exhaustive]` on enums and metadata structs.
- **A5. Errors.** Constructors wrap `PotreeHierarchyError` in itself, URL assets turn errors into
  strings, and `reqwest`/`serde_json`/`binrw` types are public. Flatten, keep sources, box them.
- **A6. Nodes.** `children: [usize; 8]` uses 0 as "none" and its meaning depends on the container.
  Expose `Option`-based accessors. `AttributeType::UserData` also means "unknown": add `Other`.
- **A7. Features.** `blocking_reqwest` pulls in the async API and tokio. `fs` silently does blocking
  I/O, then requires a tokio runtime once any crate enables `reqwest`. Make features additive.
- **A8. Dependencies.** `glam` is public only through `Aabb`: use `[f64; 3]` and make it private, so
  Bevy upgrades stop being breaking.

`BlockingPotreeAsset::read_metadata` should return `Bytes` like its async counterpart (with A1).

## Release

- **R1.** Done: `Cargo.toml` metadata, packaged files, minimum Rust version (1.88).
- **R2.** Done: the public API is documented, and CI rejects undocumented items.
- **R3.** Done: CI (`.github/workflows/ci.yml`). The wasm examples (nightly) are not covered.
- **R4.** A small real cloud as a committed fixture, checked against Potree's output. The full
  `heidentor` sample decodes correctly (`tests/heidentor.rs`, run on demand) but is BROTLI only, not
  georeferenced, and has no `gps-time` or normals: it does not exercise B01-B04. A second sample
  (`DEFAULT`, UTM, `gps-time`) is needed.
- **R5.** README: quick start, feature table. Changelog.
- **R6.** `cargo publish --dry-run`, tag, publish, move `bevy_pointcloud` to the crates.io version.

The name `potree` was free on crates.io on 2026-12-16. Cargo treats every 0.0.x release as breaking,
so 0.0.1 does not freeze the API; 0.1.0 is the first version where compatibility matters.

## Later

- More decoding options, e.g. choose which attributes to decode (`bevy_pointcloud` only needs
  positions, colors, classification and normals).
- Share the async and blocking hierarchy logic instead of mirroring it.
- Merge adjacent range requests; reuse file handles; benchmark decoding.
