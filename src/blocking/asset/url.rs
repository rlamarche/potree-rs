use bytes::Bytes;
use thiserror::Error;
use url::Url;

#[cfg(feature = "blocking_fs")]
use crate::blocking::asset::fs::BlockingPotreeFsAsset;
#[cfg(feature = "blocking_reqwest")]
use crate::blocking::asset::http::BlockingPotreeHttpAsset;
use crate::{blocking::asset::BlockingPotreeAsset, metadata::Metadata};

/// Point cloud read over HTTP or from the filesystem, depending on its URL.
pub struct BlockingPotreeUrlAsset {
    inner: InnerAsset,
}

/// Asset used by [`BlockingPotreeUrlAsset`].
pub enum InnerAsset {
    /// Read over HTTP.
    #[cfg(feature = "blocking_reqwest")]
    Http(BlockingPotreeHttpAsset),
    /// Read from the filesystem.
    #[cfg(feature = "blocking_fs")]
    Fs(BlockingPotreeFsAsset),
}

impl BlockingPotreeUrlAsset {
    /// Create an asset from a `http(s)://` or `file://` URL, or from a string without scheme:
    /// a path if the `blocking_fs` feature is enabled, else a relative URL.
    pub fn from_url(url: &str) -> Result<Self, BlockingPotreeUrlAssetError> {
        if url.contains("://") {
            let parsed_url = Url::parse(url)?;
            let scheme = parsed_url.scheme();

            match scheme {
                #[cfg(feature = "blocking_reqwest")]
                "http" | "https" => Ok(Self {
                    inner: InnerAsset::Http(BlockingPotreeHttpAsset::from_url(url)),
                }),
                #[cfg(feature = "blocking_fs")]
                "file" => {
                    let path = parsed_url.to_file_path().map_err(|_| {
                        BlockingPotreeUrlAssetError::Unsupported(format!(
                            "Invalid file url {}",
                            url
                        ))
                    })?;
                    Ok(Self {
                        inner: InnerAsset::Fs(BlockingPotreeFsAsset::from_path(path)),
                    })
                }
                _ => Err(BlockingPotreeUrlAssetError::Unsupported(format!(
                    "Unknown scheme {}",
                    scheme
                ))),
            }
        } else {
            #[cfg(feature = "blocking_fs")]
            {
                Ok(Self {
                    inner: InnerAsset::Fs(BlockingPotreeFsAsset::from_path(url)),
                })
            }

            #[cfg(all(not(feature = "blocking_fs"), feature = "blocking_reqwest"))]
            {
                Ok(Self {
                    inner: InnerAsset::Http(BlockingPotreeHttpAsset::from_url(url)),
                })
            }

            #[cfg(all(not(feature = "blocking_fs"), not(feature = "blocking_reqwest"),))]
            Err(BlockingPotreeUrlAssetError::Unsupported(
                "Relative urls are not supported in this configuration.".to_string(),
            ))
        }
    }
}

impl BlockingPotreeAsset for BlockingPotreeUrlAsset {
    type Error = BlockingPotreeUrlAssetError;

    fn read_metadata(&self) -> Result<Metadata, Self::Error> {
        match &self.inner {
            #[cfg(feature = "blocking_reqwest")]
            InnerAsset::Http(potree_http_asset) => Ok(potree_http_asset
                .read_metadata()
                .map_err(|err| Self::Error::Read(err.to_string()))?),
            #[cfg(feature = "blocking_fs")]
            InnerAsset::Fs(potree_fs_asset) => Ok(potree_fs_asset
                .read_metadata()
                .map_err(|err| Self::Error::Read(err.to_string()))?),
        }
    }

    fn read_hierarchy(&self, offset: u64, length: usize) -> Result<Bytes, Self::Error> {
        match &self.inner {
            #[cfg(feature = "blocking_reqwest")]
            InnerAsset::Http(potree_http_asset) => Ok(potree_http_asset
                .read_hierarchy(offset, length)
                .map_err(|err| Self::Error::Read(err.to_string()))?),
            #[cfg(feature = "blocking_fs")]
            InnerAsset::Fs(potree_fs_asset) => {
                Ok(potree_fs_asset
                    .read_hierarchy(offset, length)
                    .map_err(|err| Self::Error::Read(err.to_string()))?)
            }
        }
    }

    fn read_octree(&self, offset: u64, length: usize) -> Result<Bytes, Self::Error> {
        match &self.inner {
            #[cfg(feature = "blocking_reqwest")]
            InnerAsset::Http(potree_http_asset) => Ok(potree_http_asset
                .read_octree(offset, length)
                .map_err(|err| Self::Error::Read(err.to_string()))?),
            #[cfg(feature = "blocking_fs")]
            InnerAsset::Fs(potree_fs_asset) => Ok(potree_fs_asset
                .read_octree(offset, length)
                .map_err(|err| Self::Error::Read(err.to_string()))?),
        }
    }
}

/// Error returned by [`BlockingPotreeUrlAsset`].
#[derive(Debug, Error)]
pub enum BlockingPotreeUrlAssetError {
    /// The underlying asset failed to read its data.
    #[error("Read error: {0}")]
    Read(String),

    /// `metadata.json` is invalid.
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),

    /// The URL is invalid.
    #[error("Unable to parse url: {0}")]
    Url(#[from] url::ParseError),

    /// Any other error.
    #[error("{0}")]
    Other(String),

    /// The URL scheme is not supported, or its feature is disabled.
    #[error("Unsupported scheme: {0}")]
    Unsupported(String),
}
