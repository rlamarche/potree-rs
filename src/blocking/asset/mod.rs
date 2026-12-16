/// Read a point cloud over HTTP.
#[cfg(feature = "blocking_reqwest")]
pub mod http;

/// Read a point cloud from the filesystem.
#[cfg(feature = "blocking_fs")]
pub mod fs;

/// Choose between HTTP and filesystem from a URL.
#[cfg(any(feature = "blocking_fs", feature = "blocking_reqwest"))]
pub mod url;

use bytes::Bytes;

use crate::metadata::Metadata;

/// Source of the three files of a point cloud: `metadata.json`, `hierarchy.bin` and `octree.bin`.
///
/// Implement it to read from anywhere else: archive, object storage, in-memory data...
pub trait BlockingPotreeAsset: Sync + Send {
    /// Error returned when a read fails.
    type Error: std::error::Error + Sync + Send + 'static;

    /// Read and parse `metadata.json`.
    fn read_metadata(&self) -> Result<Metadata, Self::Error>;

    /// Read exactly `length` bytes of `hierarchy.bin`, starting at `offset`.
    fn read_hierarchy(&self, offset: u64, length: usize) -> Result<Bytes, Self::Error>;

    /// Read exactly `length` bytes of `octree.bin`, starting at `offset`.
    fn read_octree(&self, offset: u64, length: usize) -> Result<Bytes, Self::Error>;
}
