/// Read a point cloud over HTTP.
#[cfg(any(feature = "reqwest", feature = "ehttp"))]
pub mod http;

/// Read a point cloud from the filesystem.
#[cfg(feature = "fs")]
pub mod fs;

/// Choose between HTTP and filesystem from a URL.
#[cfg(any(feature = "reqwest", feature = "ehttp", feature = "fs"))]
pub mod url;

use bytes::Bytes;

pub use crate::utils::{ConditionalSend, ConditionalSendFuture};

/// Source of the three files of a point cloud: `metadata.json`, `hierarchy.bin` and `octree.bin`.
///
/// Implement it to read from anywhere else: archive, object storage, in-memory data...
/// The methods can be implemented as `async fn`.
pub trait PotreeAsset: Sync + Send {
    /// Error returned when a read fails.
    type Error: std::error::Error + Sync + Send + 'static;

    /// Read the whole `metadata.json`.
    fn read_metadata(&self) -> impl ConditionalSendFuture<Output = Result<Bytes, Self::Error>>;

    /// Read exactly `length` bytes of `hierarchy.bin`, starting at `offset`.
    fn read_hierarchy(
        &self,
        offset: u64,
        length: usize,
    ) -> impl ConditionalSendFuture<Output = Result<Bytes, Self::Error>>;

    /// Read exactly `length` bytes of `octree.bin`, starting at `offset`.
    fn read_octree(
        &self,
        offset: u64,
        length: usize,
    ) -> impl ConditionalSendFuture<Output = Result<Bytes, Self::Error>>;
}
