use bytes::Bytes;
#[cfg(target_arch = "wasm32")]
use ehttp::Mode;
#[cfg(feature = "ehttp_local")]
use futures::{
    channel::{
        mpsc::{UnboundedReceiver, UnboundedSender},
        oneshot,
    },
    StreamExt,
};
use std::collections::BTreeMap;
use thiserror::Error;
#[cfg(feature = "ehttp_local")]
use wasm_bindgen_futures::spawn_local;

use crate::asset::PotreeAsset;

/// Status code and body.
type Response = (u16, Bytes);

/// Point cloud served over HTTP.
///
/// The server must support range requests. Uses `reqwest` if its feature is enabled, else `ehttp`.
/// With `ehttp_local`, requests are sent from the thread which created the asset.
pub struct PotreeHttpAsset {
    base_url: String,
    #[cfg(feature = "reqwest")]
    client: reqwest::Client,
    #[cfg(feature = "ehttp_local")]
    #[allow(unused)]
    tx_request: UnboundedSender<Request>,
}

#[cfg(feature = "ehttp_local")]
struct Request {
    tx_response: oneshot::Sender<Result<Response, <PotreeHttpAsset as PotreeAsset>::Error>>,
    url: String,
    headers: Option<BTreeMap<String, String>>,
}

impl PotreeHttpAsset {
    /// Create an asset from the URL of the directory, or of one of its three files.
    ///
    /// This does not send any request.
    pub fn from_url(url: &str) -> Self {
        #[cfg(feature = "ehttp_local")]
        let tx_request = {
            use futures::channel::mpsc::unbounded;
            use wasm_bindgen_futures::spawn_local;

            let (tx_request, rx_request) = unbounded();

            spawn_local(async move {
                tracing::info!("Starting requests");
                process_requests(rx_request)
                    .await
                    .expect("Failed to process requests");
            });

            tx_request
        };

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
            #[cfg(feature = "reqwest")]
            client: reqwest::Client::new(),
            #[cfg(feature = "ehttp_local")]
            tx_request,
        }
    }
}

impl PotreeAsset for PotreeHttpAsset {
    type Error = PotreeHttpAssetError;

    async fn read_metadata(&self) -> Result<Bytes, Self::Error> {
        let metadata_url = format!("{}/metadata.json", self.base_url);
        Ok(self.get(metadata_url.as_str(), None).await?.1)
    }

    async fn read_hierarchy(&self, offset: u64, length: usize) -> Result<Bytes, Self::Error> {
        let hierarchy_url = format!("{}/hierarchy.bin", self.base_url);
        self.get_range(hierarchy_url.as_str(), offset, length, None)
            .await
    }

    async fn read_octree(&self, offset: u64, length: usize) -> Result<Bytes, Self::Error> {
        let octree_url = format!("{}/octree.bin", self.base_url);
        self.get_range(octree_url.as_str(), offset, length, None)
            .await
    }
}

impl PotreeHttpAsset {
    #[cfg(feature = "reqwest")]
    async fn get(
        &self,
        url: &str,
        headers: Option<BTreeMap<String, String>>,
    ) -> Result<Response, <Self as PotreeAsset>::Error> {
        let mut req = self.client.get(url);

        if let Some(hdrs) = headers {
            for (k, v) in hdrs {
                req = req.header(k, v);
            }
        }

        let response = req.send().await?.error_for_status()?;

        Ok((response.status().as_u16(), response.bytes().await?))
    }

    #[cfg(all(feature = "ehttp", not(feature = "reqwest")))]
    async fn get(
        &self,
        url: &str,
        headers: Option<BTreeMap<String, String>>,
    ) -> Result<Response, <Self as PotreeAsset>::Error> {
        #[cfg(not(feature = "ehttp_local"))]
        {
            ehttp_get(url, headers).await
        }

        #[cfg(feature = "ehttp_local")]
        {
            use futures::SinkExt;

            let (tx_response, rx_response) = oneshot::channel();

            let request_message = Request {
                tx_response,
                url: url.to_string(),
                headers,
            };

            let mut tx_request = self.tx_request.clone();

            tx_request.send(request_message).await.map_err(|err| {
                <Self as PotreeAsset>::Error::Other(format!("Unable to send request: {}", err))
            })?;

            match rx_response.await {
                Ok(response) => response,
                Err(error) => Err(<Self as PotreeAsset>::Error::Other(format!(
                    "No response received: {}",
                    error
                ))),
            }
        }
    }

    async fn get_range(
        &self,
        url: &str,
        offset: u64,
        length: usize,
        headers: Option<BTreeMap<String, String>>,
    ) -> Result<Bytes, <Self as PotreeAsset>::Error> {
        if length == 0 {
            // the end of a range is inclusive: an empty one can't be expressed
            return Ok(Bytes::new());
        }

        let end = offset
            .checked_add(length as u64)
            .map(|v| v - 1)
            .ok_or_else(|| <Self as PotreeAsset>::Error::Other("Range overflow".into()))?;
        let range_value = format!("bytes={}-{}", offset, end);

        let mut headers = headers.unwrap_or_default();
        headers.insert("range".to_string(), range_value);

        let (status, bytes) = self.get(url, Some(headers)).await?;
        if status != 206 {
            return Err(<Self as PotreeAsset>::Error::RangeNotSupported(status));
        }

        Ok(bytes)
    }
}

/// Error returned by [`PotreeHttpAsset`].
#[derive(Debug, Error)]
pub enum PotreeHttpAssetError {
    /// The request failed, or the server returned an error status.
    #[cfg(feature = "reqwest")]
    #[error("Reqwest error: {0}")]
    Reqwest(#[from] reqwest::Error),

    /// The request failed, or the server returned an error status.
    #[cfg(feature = "ehttp")]
    #[error("EHttp error: {0}")]
    Ehttp(String),

    /// `metadata.json` is invalid.
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),

    /// The URL is invalid.
    #[error("Unable to parse url: {0}")]
    Url(#[from] url::ParseError),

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

#[cfg(feature = "ehttp_local")]
async fn process_requests(
    mut rx_requests: UnboundedReceiver<Request>,
) -> Result<(), <PotreeHttpAsset as PotreeAsset>::Error> {
    while let Some(message) = rx_requests.next().await {
        spawn_local(async move {
            let response = ehttp_get(&message.url, message.headers).await;
            let _ = message.tx_response.send(response);
        });
    }

    Ok(())
}

#[cfg(any(feature = "ehttp", feature = "ehttp_local"))]
#[allow(unused)]
async fn ehttp_get(
    url: &str,
    headers: Option<BTreeMap<String, String>>,
) -> Result<Response, <PotreeHttpAsset as PotreeAsset>::Error> {
    let headers = {
        if let Some(hdrs) = headers {
            let mut headers = ehttp::Headers::default();
            for (k, v) in hdrs {
                headers.insert(k, v);
            }
            headers
        } else {
            Default::default()
        }
    };

    let request = ehttp::Request {
        method: "GET".to_owned(),
        url: url.to_string(),
        body: vec![],
        headers,
        // To support headers, see https://github.com/emilk/ehttp/issues/57#issuecomment-2278447524
        #[cfg(target_arch = "wasm32")]
        mode: Mode::default(),
    };

    let (tx, rx) = futures::channel::oneshot::channel();
    ehttp::fetch(request, move |res| {
        let _ = tx.send(res);
    });

    let result = rx.await.map_err(|_| {
        <PotreeHttpAsset as PotreeAsset>::Error::Other("channel closed".to_string())
    })?;

    let response =
        result.map_err(|e| <PotreeHttpAsset as PotreeAsset>::Error::Ehttp(format!("{:?}", e)))?;

    if response.status < 200 || response.status >= 300 {
        return Err(<PotreeHttpAsset as PotreeAsset>::Error::Ehttp(format!(
            "HTTP Request error, got {} status code.",
            response.status
        )));
    }

    Ok((response.status, response.bytes.into()))
}
