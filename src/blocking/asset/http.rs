use bytes::Bytes;
use thiserror::Error;

use super::BlockingPotreeAsset;
use crate::metadata::Metadata;

/// Point cloud served over HTTP, read with `reqwest`.
///
/// The server must support range requests. Must not be used from an async runtime.
pub struct BlockingPotreeHttpAsset {
    base_url: String,
    #[cfg(feature = "blocking_reqwest")]
    client: reqwest::blocking::Client,
}

impl BlockingPotreeHttpAsset {
    /// Create an asset from the URL of the directory, or of one of its three files.
    ///
    /// This does not send any request.
    pub fn from_url(url: &str) -> Self {
        let base_url = if url.ends_with('/') {
            // remove leading /
            url.trim_end_matches('/').to_string()
        } else {
            match url.rfind('/') {
                // remove last part of the url if it ends with (metadata.json, hierarchy.bin or octree.bin)
                Some(index) => {
                    let (path, end) = url.split_at(index);
                    match &end[1..] {
                        "metadata.json" | "hierarchy.bin" | "octree.bin" => path.to_string(),
                        _ => url.to_string(),
                    }
                }
                None => url.to_string(),
            }
        };

        Self {
            base_url,
            client: reqwest::blocking::Client::new(),
        }
    }
}

impl BlockingPotreeAsset for BlockingPotreeHttpAsset {
    type Error = PotreeHttpAssetError;

    fn read_metadata(&self) -> Result<Metadata, Self::Error> {
        let metadata_url = format!("{}/metadata.json", self.base_url);

        Ok(self
            .client
            .get(metadata_url)
            .send()?
            .error_for_status()?
            .json()?)
    }

    fn read_hierarchy(&self, offset: u64, length: usize) -> Result<Bytes, Self::Error> {
        self.get_range("hierarchy.bin", offset, length)
    }

    fn read_octree(&self, offset: u64, length: usize) -> Result<Bytes, Self::Error> {
        self.get_range("octree.bin", offset, length)
    }
}

impl BlockingPotreeHttpAsset {
    fn get_range(
        &self,
        file: &str,
        offset: u64,
        length: usize,
    ) -> Result<Bytes, PotreeHttpAssetError> {
        if length == 0 {
            // the end of a range is inclusive: an empty one can't be expressed
            return Ok(Bytes::new());
        }

        let end = offset
            .checked_add(length as u64)
            .map(|v| v - 1)
            .ok_or_else(|| PotreeHttpAssetError::Other("Range overflow".into()))?;

        let response = self
            .client
            .get(format!("{}/{}", self.base_url, file))
            .header("range", format!("bytes={}-{}", offset, end))
            .send()?
            .error_for_status()?;

        let status = response.status().as_u16();
        if status != 206 {
            return Err(PotreeHttpAssetError::RangeNotSupported(status));
        }

        Ok(response.bytes()?)
    }
}

/// Error returned by [`BlockingPotreeHttpAsset`].
#[derive(Debug, Error)]
pub enum PotreeHttpAssetError {
    /// The request failed, or the server returned an error status.
    #[error("Reqwest error: {0}")]
    Reqwest(#[from] reqwest::Error),

    /// `metadata.json` is invalid.
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),

    /// The server ignored the range request, and would send the whole file for each read.
    /// Contains the HTTP status.
    #[error("The server does not support range requests (status {0} instead of 206)")]
    RangeNotSupported(u16),

    /// Any other error.
    #[error("{0}")]
    Other(String),

    /// The URL scheme is not supported, or its feature is disabled.
    #[error("Unsupported scheme: {0}")]
    Unsupported(String),
}
