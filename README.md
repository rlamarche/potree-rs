# potree

[![crates.io](https://img.shields.io/crates/v/potree.svg)](https://crates.io/crates/potree)
[![docs.rs](https://docs.rs/potree/badge.svg)](https://docs.rs/potree)
[![CI](https://github.com/rlamarche/potree-rs/actions/workflows/ci.yml/badge.svg)](https://github.com/rlamarche/potree-rs/actions/workflows/ci.yml)

Parser and loader for [Potree](https://github.com/potree/potree) 2 point clouds in Rust, as produced
by [PotreeConverter](https://github.com/potree/PotreeConverter) 2.

- Load nodes and points on demand, from the filesystem, over HTTP, or from your own source
- Async and blocking APIs
- Native and WASM, including web workers
- `DEFAULT` (uncompressed) and `BROTLI` encodings, with all the point attributes
- `f64` positions for georeferenced clouds, interleaved `f32` values for rendering

This crate does not render anything: see
[bevy_pointcloud](https://github.com/rlamarche/bevy_pointcloud) for a renderer based on it.

The API may still change between 0.0.x versions.

## Usage

All features are disabled by default, so enable at least one source:

```bash
cargo add potree --features blocking_fs
```

```rust,no_run
use potree::prelude::*;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // directory with metadata.json, hierarchy.bin and octree.bin
    let cloud = Hierarchy::load_blocking(BlockingPotreeFsAsset::from_path("assets/heidentor"))?;
    println!("{} points", cloud.metadata().points);

    // the first levels of the octree, starting with the root
    let nodes = cloud.load_initial_hierarchy()?;
    let points = cloud.load_points(&nodes[0])?;

    for [x, y, z] in points.buffer.positions().unwrap_or_default() {
        println!("{x} {y} {z}");
    }

    Ok(())
}
```

The async API is the same. See the [documentation](https://docs.rs/potree) to browse the octree, read
other attributes or implement your own source.

## Features

| Feature | Enables |
| --- | --- |
| `fs` | Async API, from the filesystem. Reads block the thread unless `tokio` is enabled |
| `reqwest` | Async API, over HTTP with `reqwest`. Enables `tokio` |
| `ehttp` | Async API, over HTTP with `ehttp`, native and WASM |
| `blocking_fs` | Blocking API, from the filesystem |
| `blocking_reqwest` | Blocking API, over HTTP |
| `async` | Async API only, for a custom source |
| `tokio` | `fs` reads files with `tokio`, and then requires its runtime |
| `wasm` | `ehttp` in a browser |
| `wasm_worker` | Same, with requests sent from the thread which opened the cloud |

HTTP servers must support range requests. The minimum Rust version is 1.88.

## Examples

The filesystem and WASM examples need the `heidentor` sample (about 120 MB):

```bash
cd assets/heidentor && ./dl.sh
```

| Source | Command |
| --- | --- |
| Filesystem | `cargo run --example read_native_fs --features fs,tokio_dev` |
| Filesystem, blocking | `cargo run --example read_native_blocking_fs --features blocking_fs` |
| HTTP, `reqwest` | `cargo run --example read_native_reqwest --features reqwest,tokio_dev` |
| HTTP, `ehttp` | `cargo run --example read_native_ehttp --features ehttp,tokio_dev` |
| HTTP, blocking | `cargo run --example read_native_blocking_http --features blocking_reqwest` |

### WASM

Building the WASM examples requires:

- a nightly toolchain with the `rust-src` component and the `wasm32-unknown-unknown` target;
- the `wasm-bindgen` CLI, in the same version as `wasm-bindgen` in your `Cargo.lock`.

```bash
./build_wasm.sh         # loads the cloud in the main thread
./build_wasm_worker.sh  # parses it in a web worker, requests are sent by the main thread
```

Then start the server, which sends the headers required by `SharedArrayBuffer`:

```bash
npm install express
node serve.js
```

Open <http://localhost:8080/wasm/> or <http://localhost:8080/wasm/worker.html>, and look at the
browser console. Both examples keep the thread alive with a
[workaround](https://github.com/rustwasm/wasm-bindgen/issues/2945), which logs an expected error.

## License

[MIT](LICENSE). Parts of this crate are based on Potree, by Markus Schütz, under the BSD 2-Clause
license: see [THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md).
