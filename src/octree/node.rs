use super::aabb::Aabb;

/// Type of a node.
#[derive(Clone, Debug, Default, Copy, Eq, PartialEq)]
pub enum NodeType {
    /// a node that has children
    #[default]
    Node,
    /// a node that has no children
    Leaf,
    /// a node not yet loaded
    Proxy,
    /// unsupported node types
    Other(u8),
}

impl NodeType {
    /// Whether the points of the node can be loaded.
    pub fn has_points(&self) -> bool {
        matches!(self, NodeType::Node | NodeType::Leaf)
    }
}

impl From<u8> for NodeType {
    fn from(value: u8) -> Self {
        match value {
            0 => NodeType::Node,
            1 => NodeType::Leaf,
            2 => NodeType::Proxy,
            _ => NodeType::Other(value),
        }
    }
}

impl From<NodeType> for u8 {
    fn from(val: NodeType) -> Self {
        match val {
            NodeType::Node => 0,
            NodeType::Leaf => 1,
            NodeType::Proxy => 2,
            NodeType::Other(other) => other,
        }
    }
}

/// Node of the octree, without its points.
#[derive(Clone, Debug, Default)]
pub struct OctreeNode {
    /// Path from the root: `r`, then the octant of each descendant (e.g. `r042`).
    pub name: String,
    /// Octant of the node in its parent, from 0 to 7.
    pub child_index: u8,
    /// Bounding box in `f32`, see
    /// [`Metadata::node_bounding_box`](crate::metadata::Metadata::node_bounding_box) for `f64`.
    pub bounding_box: Aabb,
    /// Spacing between points.
    pub spacing: f32,
    /// Depth in the octree, 0 for the root.
    pub level: u32,
    /// Type of the node.
    pub node_type: NodeType,
    /// Number of points of the node, without its descendants.
    pub num_points: u32,
    /// Offset of the points in `octree.bin`.
    pub byte_offset: u64,
    /// Size in bytes of the points in `octree.bin`.
    pub byte_size: u64,
    /// Offset of the children in `hierarchy.bin`, for a proxy.
    pub hierarchy_byte_offset: u64,
    /// Size in bytes of the children in `hierarchy.bin`, for a proxy.
    pub hierarchy_byte_size: u64,

    /// Index of the parent in the returned nodes, `None` for the first one.
    pub parent: Option<usize>,

    /// Index of each child in the returned nodes, by octant.
    ///
    /// Only meaningful for the octants present in `children_mask`.
    pub children: [usize; 8],
    /// Existing children, one bit per octant. See [`iter_one_bits`].
    pub children_mask: u8,
}

/// Iterate on the octants without child of a `children_mask`.
pub fn iter_zero_bits(mask: u8) -> impl Iterator<Item = usize> {
    (0..8).filter(move |&i| (mask & (1 << i)) == 0)
}

/// Iterate on the octants with a child of a `children_mask`.
pub fn iter_one_bits(mask: u8) -> impl Iterator<Item = u8> {
    (0_u8..8).filter(move |&i| (mask & (1 << i)) != 0)
}
