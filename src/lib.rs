//! Parser and loader for [Potree](https://github.com/potree/potree) 2 point clouds, as produced by
//! [PotreeConverter](https://github.com/potree/PotreeConverter) 2: a directory with `metadata.json`,
//! `hierarchy.bin` and `octree.bin`.
//!
//! Points are organized in an octree: the root node is a coarse view of the whole cloud, and each
//! level adds details. Nodes and points are loaded on demand, from the filesystem, over HTTP, or
//! from [your own source](#custom-source). Storing them is up to you.
//!
//! # Usage
//!
//! Features are all disabled by default, so enable at least one source. With `blocking_fs`:
//!
#![cfg_attr(feature = "blocking_fs", doc = "```no_run")]
#![cfg_attr(not(feature = "blocking_fs"), doc = "```ignore")]
//! use potree::prelude::*;
//!
//! # fn main() -> Result<(), Box<dyn std::error::Error>> {
//! let cloud = Hierarchy::load_blocking(BlockingPotreeFsAsset::from_path("assets/heidentor"))?;
//! println!("{} points", cloud.metadata().points);
//!
//! // the first levels of the octree, starting with the root
//! let nodes = cloud.load_initial_hierarchy()?;
//! let points = cloud.load_points(&nodes[0])?;
//!
//! // absolute positions, with the precision of the file
//! for [x, y, z] in points.buffer.positions().unwrap_or_default() {
//!     println!("{x} {y} {z}");
//! }
//! # Ok(())
//! # }
//! ```
//!
//! The async API is the same, with `fs`, `reqwest` or `ehttp`:
//!
#![cfg_attr(any(feature = "reqwest", feature = "ehttp"), doc = "```no_run")]
#![cfg_attr(not(any(feature = "reqwest", feature = "ehttp")), doc = "```ignore")]
//! use potree::prelude::*;
//!
//! # async fn run() -> Result<(), Box<dyn std::error::Error>> {
//! let cloud = Hierarchy::from_http_url("https://potree.org/pointclouds/heidentor/").await?;
//!
//! for node in cloud.load_initial_hierarchy().await? {
//!     if node.node_type == NodeType::Proxy {
//!         // the octree continues below this node
//!         let _children = cloud.load_hierarchy(&node).await?;
//!     } else {
//!         let points = cloud.load_points(&node).await?;
//!         println!("{}: {} points", node.name, points.buffer.count);
//!     }
//! }
//! # Ok(())
//! # }
//! ```
//!
//! # Precision
//!
//! [`PointBuffer`](point::PointBuffer) gives two views of the points:
//!
//! - [`positions`](point::PointBuffer::positions) and
//!   [`attribute_f64`](point::PointBuffer::attribute_f64) keep the precision of the file;
//! - the interleaved `f32` values are convenient for rendering, but too coarse for georeferenced
//!   clouds: at 5,000 km from the origin, two consecutive `f32` are 50 cm apart.
//!
//! If the `f32` values are enough, save memory with
//! [`with_f64_values(false)`](hierarchy::Hierarchy::with_f64_values).
//!
//! # Features
//!
//! | Feature | Enables |
//! | --- | --- |
//! | `fs` | Async API, from the filesystem. Reads block the thread unless `tokio` is enabled |
//! | `reqwest` | Async API, over HTTP with `reqwest`. Enables `tokio` |
//! | `ehttp` | Async API, over HTTP with `ehttp`, native and WASM. `reqwest` has priority over it |
//! | `blocking_fs` | Blocking API, from the filesystem |
//! | `blocking_reqwest` | Blocking API, over HTTP. Enables `reqwest` |
//! | `async` | Async API only, for a custom source |
//! | `tokio` | `fs` reads files with `tokio`, and then requires its runtime |
//! | `wasm` | `ehttp` in a browser |
//! | `wasm_worker` | Same, with requests sent from the thread which opened the cloud |
//!
//! # Custom source
//!
//! Implement `PotreeAsset` (or `BlockingPotreeAsset`), then open it with `Hierarchy::load`:
//!
#![cfg_attr(feature = "async", doc = "```")]
#![cfg_attr(not(feature = "async"), doc = "```ignore")]
//! use bytes::Bytes;
//! use potree::prelude::*;
//!
//! struct InMemory {
//!     metadata: Bytes,
//!     hierarchy: Bytes,
//!     octree: Bytes,
//! }
//!
//! fn range(bytes: &Bytes, offset: u64, length: usize) -> std::io::Result<Bytes> {
//!     let start = offset as usize;
//!     if start + length > bytes.len() {
//!         return Err(std::io::ErrorKind::UnexpectedEof.into());
//!     }
//!     Ok(bytes.slice(start..start + length))
//! }
//!
//! impl PotreeAsset for InMemory {
//!     type Error = std::io::Error;
//!
//!     async fn read_metadata(&self) -> Result<Bytes, Self::Error> {
//!         Ok(self.metadata.clone())
//!     }
//!
//!     async fn read_hierarchy(&self, offset: u64, length: usize) -> Result<Bytes, Self::Error> {
//!         range(&self.hierarchy, offset, length)
//!     }
//!
//!     async fn read_octree(&self, offset: u64, length: usize) -> Result<Bytes, Self::Error> {
//!         range(&self.octree, offset, length)
//!     }
//! }
//! ```

#![warn(missing_docs)]
// show the required features on docs.rs
#![cfg_attr(docsrs, feature(doc_cfg))]

/// Sources a point cloud can be read from.
#[cfg(feature = "async")]
pub mod asset;
/// Blocking API, without async runtime.
#[cfg(any(feature = "blocking_fs", feature = "blocking_reqwest"))]
pub mod blocking;
/// Entry point: open a point cloud, load its nodes and points.
pub mod hierarchy;
/// Content of `metadata.json` and point decoding.
pub mod metadata;
mod morton;
/// Nodes of the octree.
pub mod octree;
#[cfg_attr(
    not(any(
        feature = "async",
        feature = "blocking_fs",
        feature = "blocking_reqwest"
    )),
    allow(dead_code)
)]
mod parse;
/// Decoded points and their attributes.
pub mod point;
pub mod prelude;
#[cfg(feature = "async")]
mod utils;

// compile the README example
#[cfg(all(doctest, feature = "blocking_fs"))]
#[doc = include_str!("../README.md")]
struct Readme;
