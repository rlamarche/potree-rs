//! Everything needed to open a point cloud and use its points: `use potree::prelude::*;`
//!
//! The content depends on the enabled features.

pub use crate::hierarchy::{Hierarchy, ParseHierarchyError, PotreeHierarchyError};
pub use crate::metadata::{BoundingBox, LoadPointsError, Metadata, Points};
pub use crate::octree::node::{NodeType, OctreeNode};
pub use crate::point::{AttributeType, PointBuffer};

#[cfg(feature = "fs")]
pub use crate::asset::fs::PotreeFsAsset;
#[cfg(any(feature = "reqwest", feature = "ehttp"))]
pub use crate::asset::http::PotreeHttpAsset;
#[cfg(any(feature = "reqwest", feature = "ehttp", feature = "fs"))]
pub use crate::asset::url::PotreeUrlAsset;
#[cfg(feature = "async")]
pub use crate::{asset::PotreeAsset, hierarchy::HierarchyAsync};

#[cfg(feature = "blocking_fs")]
pub use crate::blocking::asset::fs::BlockingPotreeFsAsset;
#[cfg(feature = "blocking_reqwest")]
pub use crate::blocking::asset::http::BlockingPotreeHttpAsset;
#[cfg(any(feature = "blocking_fs", feature = "blocking_reqwest"))]
pub use crate::blocking::{
    asset::{url::BlockingPotreeUrlAsset, BlockingPotreeAsset},
    hierarchy::HierarchySync,
};
