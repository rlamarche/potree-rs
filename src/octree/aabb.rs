use glam::Vec3;

/// Axis-aligned bounding box, in `f32`.
///
/// Too coarse for the deepest nodes of georeferenced clouds, see
/// [`Metadata::node_bounding_box`](crate::metadata::Metadata::node_bounding_box).
#[derive(Clone, Debug, Default)]
pub struct Aabb {
    /// Lowest corner.
    pub min: Vec3,
    /// Highest corner.
    pub max: Vec3,
}

impl Aabb {
    /// Create a box from its corners.
    pub fn new(min: Vec3, max: Vec3) -> Self {
        Self { min, max }
    }
}

/// Box of the child in octant `index`: bit 0 is the upper half along z, bit 1 along y, bit 2 along x.
pub(crate) fn create_child_aabb(aabb: &Aabb, index: u8) -> Aabb {
    let mut min = aabb.min;
    let mut max = aabb.max;
    let size = (max - min) * 0.5;

    if (index & 0b0001) > 0 {
        min.z += size.z;
    } else {
        max.z -= size.z;
    }
    if (index & 0b0010) > 0 {
        min.y += size.y;
    } else {
        max.y -= size.y;
    }
    if (index & 0b0100) > 0 {
        min.x += size.x;
    } else {
        max.x -= size.x;
    }

    Aabb::new(min, max)
}
