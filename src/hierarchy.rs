#[cfg(feature = "fs")]
use crate::asset::fs::PotreeFsAsset;
#[cfg(any(feature = "reqwest", feature = "ehttp"))]
use crate::asset::http::PotreeHttpAsset;
#[cfg(any(feature = "reqwest", feature = "ehttp", feature = "fs"))]
use crate::asset::url::PotreeUrlAsset;
#[cfg(feature = "async")]
use crate::asset::PotreeAsset;
#[cfg(feature = "async")]
use crate::metadata::Points;
use crate::metadata::{LoadPointsError, Metadata};
#[cfg(feature = "async")]
use crate::octree::node::{NodeType, OctreeNode};
#[cfg(feature = "async")]
use crate::parse::parse_flat_hierarchy;
pub use crate::parse::ParseHierarchyError;
#[cfg(feature = "async")]
use crate::utils::ConditionalSendFuture;
use binrw::prelude::*;
#[cfg(feature = "async")]
use std::collections::VecDeque;
#[cfg(feature = "fs")]
use std::path::PathBuf;
use thiserror::Error;
#[cfg(feature = "async")]
use tracing::warn;

/// A point cloud opened from an asset `T`: the entry point of this crate.
///
/// It only keeps the metadata in memory. Nodes and points are returned to the caller, who stores them.
#[derive(Clone, Debug)]
pub struct Hierarchy<T> {
    #[allow(unused)]
    pub(crate) metadata: Metadata,
    #[allow(unused)]
    pub(crate) asset: T,
    #[allow(unused)]
    pub(crate) keep_f64_values: bool,
}

impl<T> Hierarchy<T> {
    /// Metadata of the point cloud.
    pub fn metadata(&self) -> &Metadata {
        &self.metadata
    }

    /// Choose whether to keep the attributes that `f32` can't represent in `f64` too. Enabled by
    /// default.
    ///
    /// Disable it to save memory when the `f32` values are enough: 24 bytes per point for positions,
    /// and 8 bytes per element for 32 bits integers and 64 bits types.
    /// [`PointBuffer::positions`](crate::point::PointBuffer::positions) then returns `None`, as well
    /// as [`PointBuffer::attribute_f64`](crate::point::PointBuffer::attribute_f64) for these
    /// attributes.
    pub fn with_f64_values(mut self, enabled: bool) -> Self {
        self.keep_f64_values = enabled;
        self
    }
}

#[cfg(any(feature = "reqwest", feature = "ehttp", feature = "fs"))]
impl Hierarchy<PotreeUrlAsset> {
    /// Load a Potree point cloud from a URL.
    ///
    /// The URL is the one of the directory containing `metadata.json`, `hierarchy.bin` and
    /// `octree.bin`. Only the metadata is loaded.
    pub async fn try_from_url(url: &str) -> Result<Self, PotreeHierarchyError> {
        let asset =
            PotreeUrlAsset::from_url(url).map_err(|e| PotreeHierarchyError::Read(Box::new(e)))?;

        Self::load(asset).await
    }
}

#[cfg(any(feature = "reqwest", feature = "ehttp"))]
impl Hierarchy<PotreeHttpAsset> {
    /// Load a Potree point cloud from a URL.
    ///
    /// The URL is the one of the directory containing `metadata.json`, `hierarchy.bin` and
    /// `octree.bin`. Only the metadata is loaded.
    #[cfg(any(feature = "reqwest", feature = "ehttp"))]
    pub async fn from_http_url(url: &str) -> Result<Self, PotreeHierarchyError> {
        let asset = PotreeHttpAsset::from_url(url);

        Self::load(asset).await
    }
}

#[cfg(feature = "fs")]
impl Hierarchy<PotreeFsAsset> {
    /// Load a Potree point cloud from a path.
    ///
    /// The path is the one of the directory containing `metadata.json`, `hierarchy.bin` and
    /// `octree.bin`. Only the metadata is loaded.
    pub async fn from_path(path: impl Into<PathBuf>) -> Result<Self, PotreeHierarchyError> {
        let asset = PotreeFsAsset::from_path(path);

        Self::load(asset).await
    }
}

/// Methods to load the nodes and points of a [`Hierarchy`]. Import this trait to use them.
#[cfg(feature = "async")]
pub trait HierarchyAsync<T: PotreeAsset> {
    /// Load the first levels of the octree: the root node first, always before its descendants.
    ///
    /// Nodes of type [`NodeType::Proxy`] are the root of a part which is not loaded yet, see
    /// [`load_hierarchy`](Self::load_hierarchy).
    fn load_initial_hierarchy(
        &self,
    ) -> impl ConditionalSendFuture<Output = Result<Vec<OctreeNode>, PotreeHierarchyError>>;

    /// Load the next levels of the octree below a [`NodeType::Proxy`] node.
    ///
    /// The first returned node replaces `node`, with its definitive type. It has no parent, and the
    /// indices of the others are relative to the returned list.
    ///
    /// Returns [`PotreeHierarchyError::NothingToLoad`] if the node is not a proxy.
    fn load_hierarchy(
        &self,
        node: &OctreeNode,
    ) -> impl ConditionalSendFuture<Output = Result<Vec<OctreeNode>, PotreeHierarchyError>>;

    /// Load all the nodes of the octree, the root node first.
    ///
    /// This reads the whole `hierarchy.bin`, in as many requests as there are proxies.
    fn load_entire_hierarchy(
        &self,
    ) -> impl ConditionalSendFuture<Output = Result<Vec<OctreeNode>, PotreeHierarchyError>>;

    /// Load all the nodes below a [`NodeType::Proxy`] node, which becomes the first of the list.
    ///
    /// Returns [`PotreeHierarchyError::NothingToLoad`] if the node is not a proxy.
    fn load_entire_hierarchy_from_proxy(
        &self,
        node: OctreeNode,
    ) -> impl ConditionalSendFuture<Output = Result<Vec<OctreeNode>, PotreeHierarchyError>>;

    /// Load and decode the points of a node.
    ///
    /// Each node only contains its own points: a level of detail is made of a node and all its
    /// ancestors. Proxies must be replaced first, see [`load_hierarchy`](Self::load_hierarchy).
    fn load_points(
        &self,
        node: &OctreeNode,
    ) -> impl ConditionalSendFuture<Output = Result<Points, PotreeHierarchyError>>;
}

#[cfg(feature = "async")]
impl<T: PotreeAsset> Hierarchy<T> {
    /// Open a point cloud from any [`PotreeAsset`]. Only the metadata is loaded.
    pub async fn load(asset: T) -> Result<Self, PotreeHierarchyError> {
        let buffer = asset
            .read_metadata()
            .await
            .map_err(|e| PotreeHierarchyError::Read(Box::new(e)))?;

        let metadata = serde_json::from_slice(&buffer)?;

        Ok(Self {
            metadata,
            asset,
            keep_f64_values: true,
        })
    }
}

#[cfg(feature = "async")]
impl<T: PotreeAsset> HierarchyAsync<T> for Hierarchy<T> {
    async fn load_initial_hierarchy(&self) -> Result<Vec<OctreeNode>, PotreeHierarchyError> {
        // load root node metadatas
        let root = self.metadata.create_flat_root_node();

        // load its hierarchy
        let nodes = self.load_hierarchy(&root).await?;

        Ok(nodes)
    }

    async fn load_hierarchy(
        &self,
        node: &OctreeNode,
    ) -> Result<Vec<OctreeNode>, PotreeHierarchyError> {
        if matches!(node.node_type, NodeType::Proxy) {
            let data = self
                .asset
                .read_hierarchy(
                    node.hierarchy_byte_offset,
                    node.hierarchy_byte_size as usize,
                )
                .await
                .map_err(|e| PotreeHierarchyError::Read(Box::new(e)))?;

            Ok(parse_flat_hierarchy(node, &data)?)
        } else {
            // this node is not a proxy, so its hierarchy can't be loaded
            Err(PotreeHierarchyError::NothingToLoad)
        }
    }

    async fn load_entire_hierarchy(&self) -> Result<Vec<OctreeNode>, PotreeHierarchyError> {
        let root = self.metadata.create_flat_root_node();

        self.load_entire_hierarchy_from_proxy(root).await
    }

    async fn load_entire_hierarchy_from_proxy(
        &self,
        node: OctreeNode,
    ) -> Result<Vec<OctreeNode>, PotreeHierarchyError> {
        if !matches!(node.node_type, NodeType::Proxy) {
            // node is not a proxy
            return Err(PotreeHierarchyError::NothingToLoad);
        }

        // initialize a stack
        let mut stack = VecDeque::new();
        // the node becomes the root: its parent is not part of the output
        stack.push_back(OctreeNode {
            parent: None,
            ..node
        });

        // initialize the output nodes
        let mut nodes: Vec<OctreeNode> = Vec::new();

        // for each node in stack
        while let Some(node) = stack.pop_front() {
            let next_index = nodes.len();
            let stack_offset = stack.len();

            let node = match node.node_type {
                // if it's proxy, load it and its hierarchy, and all new nodes to the stack
                NodeType::Proxy => {
                    // keep node's parent
                    let first_node_parent = node.parent;
                    let nodes = self.load_hierarchy(&node).await?;

                    // assign correct parent index
                    let Some(node) = ({
                        let mut first_node = None;
                        for (i, mut node) in nodes.into_iter().enumerate() {
                            if i == 0 {
                                // reassign initial node's parent because it hasn't changed
                                node.parent = first_node_parent;
                                first_node = Some(node);
                            } else {
                                // update node's parent index
                                match node.parent {
                                    Some(0) => {
                                        node.parent = Some(next_index);
                                    }
                                    Some(parent @ 1..) => {
                                        node.parent = Some(parent + next_index + stack_offset);
                                    }
                                    None => {}
                                }
                                stack.push_back(node);
                            }
                        }
                        first_node
                    }) else {
                        warn!("A proxy node has missing hierarchy, should not happen.");
                        continue;
                    };
                    node
                }
                // else, just process this node
                _ => node,
            };

            // update child index in parent's children
            if let Some(parent) = node.parent {
                nodes[parent].children[node.child_index as usize] = next_index;
            }

            // add the node to the list of nodes
            nodes.push(node);
        }

        Ok(nodes)
    }

    async fn load_points(&self, node: &OctreeNode) -> Result<Points, PotreeHierarchyError> {
        if node.byte_size == 0 {
            // some inner nodes are empty, see https://github.com/potree/potree/issues/1125
            return Ok(self.metadata.decode_points(
                0,
                &self.metadata.node_bounding_box(node),
                &[],
                self.keep_f64_values,
            )?);
        }

        let buffer = self
            .asset
            .read_octree(node.byte_offset, node.byte_size as usize)
            .await
            .map_err(|e| PotreeHierarchyError::Read(Box::new(e)))?;

        let points = self.metadata.decode_points(
            node.num_points,
            &self.metadata.node_bounding_box(node),
            &buffer,
            self.keep_f64_values,
        )?;

        Ok(points)
    }
}

/// Error returned by an asset.
pub type ReadError = Box<dyn std::error::Error + Send + Sync + 'static>;

/// Error returned when loading a [`Hierarchy`], its nodes or its points.
#[derive(Debug, Error)]
pub enum PotreeHierarchyError {
    /// `metadata.json` is invalid.
    #[error("parse metadata error: {0}")]
    ParseMetadata(#[from] serde_json::Error),

    /// `hierarchy.bin` is invalid.
    #[error("parse hierarchy error: {0}")]
    ParseHierarchy(#[from] ParseHierarchyError),

    /// The points can't be decoded.
    #[error("load points error: {0}")]
    ParsePoints(#[from] LoadPointsError),

    /// The asset failed to read its data.
    #[error("read error: {0}")]
    Read(#[source] ReadError),

    /// The node is not a proxy: its children are already known.
    #[error("There is nothing to load because node is not a proxy")]
    NothingToLoad,
}
