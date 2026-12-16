use std::{borrow::Cow, sync::Arc};

/// Well-known attributes, identified by their name.
#[derive(Clone, Debug, Copy, Eq, PartialEq)]
pub enum AttributeType {
    /// Position (x, y, z).
    Position,
    /// Color (red, green, blue).
    Rgb,
    /// Intensity of the pulse return.
    Intensity,
    /// Number of the return in its pulse.
    ReturnNumber,
    /// Number of returns of the pulse.
    NumberOfReturns,
    /// Classification, e.g. ground or vegetation.
    Classification,
    /// Scan angle.
    ScanAngleRank,
    /// Identifier of the source of the point.
    PointSourceId,
    /// Normal (x, y, z).
    Normal,
    /// Normal, x axis.
    NormalX,
    /// Normal, y axis.
    NormalY,
    /// Normal, z axis.
    NormalZ,
    /// User data, and any attribute with an unknown name.
    UserData,
}

impl From<&str> for AttributeType {
    fn from(value: &str) -> Self {
        match value {
            "POSITION_CARTESIAN" | "position" => Self::Position,
            "RGBA" | "rgba" | "RGB" | "rgb" => Self::Rgb,
            "intensity" => Self::Intensity,
            "return number" => Self::ReturnNumber,
            "number of returns" => Self::NumberOfReturns,
            "classification" => Self::Classification,
            "scan angle rank" => Self::ScanAngleRank,
            "point source id" => Self::PointSourceId,
            "normal" => Self::Normal,
            "normal x" => Self::NormalX,
            "normal y" => Self::NormalY,
            "normal z" => Self::NormalZ,
            _ => Self::UserData,
        }
    }
}

/// Location of an attribute in a point of a [`PointBuffer`].
#[derive(Clone, Debug)]
pub struct AttributeInfo {
    /// Name of the attribute, as in the metadata.
    pub name: String,
    /// Type of the attribute, deduced from its name.
    pub r#type: AttributeType,
    /// Index of its first element in a point.
    pub offset: usize,
    /// Number of elements.
    pub stride: usize,
}

/// Attributes of a point, in storage order.
pub type AttributeLayout = Vec<AttributeInfo>;

/// Attributes of a set of points.
///
/// Every attribute is available in `f32`, interleaved and ready for rendering. This loses
/// precision for positions of georeferenced clouds, 32 bits integers and 64 bits types (which are
/// normalized in their `[min, max]` range). Use [`positions`](Self::positions) and
/// [`attribute_f64`](Self::attribute_f64) to get the values as stored in the file.
#[derive(Clone, Debug, Default)]
pub struct PointBuffer {
    /// Number of points.
    pub count: usize,
    /// Number of `f32` values per point.
    pub stride: usize,
    /// Interleaved values: `stride` values for the first point, then for the second...
    ///
    /// Colors are normalized between 0 and 1.
    pub attributes: Vec<f32>,
    /// Location of each attribute in a point.
    pub layout: Arc<AttributeLayout>,
    /// Values of the attributes that don't fit in a f32, by index in the layout.
    /// `None` if they were not kept, see `Hierarchy::with_f64_values`.
    f64_values: Vec<(usize, Option<Vec<f64>>)>,
}

impl PointBuffer {
    /// Create an empty buffer.
    pub fn new(layout: AttributeLayout) -> Self {
        let stride: usize = layout
            .iter()
            .map(|attribute_info| attribute_info.stride)
            .sum();

        Self {
            count: 0,
            stride,
            attributes: Vec::new(),
            layout: layout.into(),
            f64_values: Vec::new(),
        }
    }

    /// Create a buffer of `size` points filled with zeros.
    pub fn with_size(size: usize, layout: AttributeLayout) -> Self {
        let stride: usize = layout.iter().map(|a| a.stride).sum();

        Self {
            count: size,
            stride,
            attributes: vec![0.0; stride * size],
            layout: layout.into(),
            f64_values: Vec::new(),
        }
    }

    /// Append one point.
    ///
    /// `attrs` – f32 values in the **same order** attributes were registered
    ///
    /// # Panics
    /// Panics in debug mode if `attrs.len() != self.stride`.
    #[inline]
    pub fn push(&mut self, attrs: &[f32]) {
        debug_assert_eq!(
            attrs.len(),
            self.stride,
            "attribute slice length must equal stride ({})",
            self.stride
        );
        self.attributes.extend_from_slice(attrs);
        self.count += 1;

        for (index, values) in &mut self.f64_values {
            let info = &self.layout[*index];
            let attribute = &attrs[info.offset..info.offset + info.stride];
            if let Some(values) = values {
                values.extend(attribute.iter().copied().map(f64::from));
            }
        }
    }

    pub(crate) fn set_f64_values(&mut self, index: usize, values: Option<Vec<f64>>) {
        self.f64_values.retain(|(i, _)| *i != index);
        self.f64_values.push((index, values));
    }

    /// Absolute positions of all points, without precision loss.
    ///
    /// Returns `None` if there is no position, if the buffer was not loaded from a point cloud, or if
    /// [`with_f64_values`](crate::hierarchy::Hierarchy::with_f64_values) is disabled.
    pub fn positions(&self) -> Option<&[[f64; 3]]> {
        let index = self
            .layout
            .iter()
            .position(|a| a.r#type == AttributeType::Position && a.stride == 3)?;
        let (_, values) = self.f64_values.iter().find(|(i, _)| *i == index)?;

        Some(values.as_ref()?.as_chunks().0)
    }

    /// Values of 1 attribute for all points, as stored in the file (positions are absolute).
    ///
    /// The elements of each point are contiguous. Only 64 bits integers above 2^53 are rounded.
    /// Colors are the exception: they are normalized, as in the `f32` buffer.
    ///
    /// Returns `None` if there is no such attribute, or if `f32` can't represent its values and
    /// [`with_f64_values`](crate::hierarchy::Hierarchy::with_f64_values) is disabled.
    pub fn attribute_f64(&self, name: &str) -> Option<Cow<'_, [f64]>> {
        let index = self.layout.iter().position(|a| a.name == name)?;

        if let Some((_, values)) = self.f64_values.iter().find(|(i, _)| *i == index) {
            return values.as_ref().map(Cow::from);
        }

        let slice = self.attribute_slice(name)?;
        Some(slice.iter().flatten().copied().map(f64::from).collect())
    }

    /// All the attributes of the nth point.
    pub fn get(&self, i: usize) -> Option<PointSlice<'_>> {
        if i < self.count && self.attributes.len() >= (i + 1) * self.stride {
            Some(PointSlice {
                data: &self.attributes[i * self.stride..(i + 1) * self.stride],
                layout: &self.layout,
            })
        } else {
            None
        }
    }

    /// Iterate on all points.
    pub fn iter(&self) -> impl Iterator<Item = PointSlice<'_>> {
        self.attributes
            // the stride is 0 when the layout is empty
            .chunks_exact(self.stride.max(1))
            .take(self.count)
            .map(|chunk| PointSlice {
                data: chunk,
                layout: &self.layout,
            })
    }

    /// Slice on 1 attribute, for all points
    pub fn attribute_slice(&self, name: &str) -> Option<AttributeSlice<'_>> {
        let info = self.layout.iter().find(|a| a.name == name)?;
        Some(AttributeSlice {
            data: &self.attributes,
            offset: info.offset,
            stride: self.stride,
            count: self.count,
            width: info.stride,
        })
    }

    /// Slice on 1 attribute, for all points, with mutable access.
    ///
    /// The `f64` values of this attribute are dropped, as they would no longer match.
    pub fn attribute_slice_mut(&mut self, name: &str) -> Option<AttributeSliceMut<'_>> {
        let index = self.layout.iter().position(|a| a.name == name)?;
        self.f64_values
            .retain(|(i, values)| *i != index || values.is_none());
        let info = &self.layout[index];
        Some(AttributeSliceMut {
            data: &mut self.attributes,
            offset: info.offset,
            stride: self.stride,
            count: self.count,
            width: info.stride,
        })
    }
}

/// All the attributes of one point.
pub struct PointSlice<'a> {
    /// Values of all the attributes.
    pub data: &'a [f32],
    /// Location of each attribute in `data`.
    pub layout: &'a AttributeLayout,
}

impl<'a> PointSlice<'a> {
    /// Returns the attribute matching provided `attribute_info` parameter.
    pub fn attribute(&self, attribute_info: &AttributeInfo) -> Option<&[f32]> {
        Some(&self.data[attribute_info.offset..(attribute_info.offset + attribute_info.stride)])
    }

    /// Returns the first attribute whose name matches `name` parameter.
    pub fn attribute_by_name(&self, name: &str) -> Option<&[f32]> {
        let attribute_info = self.layout.iter().find(|a| a.name.eq(name))?;

        self.attribute(attribute_info)
    }

    /// Returns the first attribute whose type matches `attribute_type` parameter.
    pub fn attribute_by_type(&self, attribute_type: AttributeType) -> Option<&[f32]> {
        let attribute_info = self.layout.iter().find(|a| a.r#type.eq(&attribute_type))?;

        self.attribute(attribute_info)
    }
}

/// One attribute, for all points.
pub struct AttributeSlice<'a> {
    data: &'a [f32],
    offset: usize,
    stride: usize,
    count: usize,
    width: usize,
}

impl<'a> AttributeSlice<'a> {
    /// Get nth point
    #[inline]
    pub fn get(&self, i: usize) -> &[f32] {
        let start = i * self.stride + self.offset;
        &self.data[start..start + self.width]
    }

    /// Iterate on all points.
    pub fn iter(&self) -> impl Iterator<Item = &[f32]> {
        (0..self.count).map(move |i| self.get(i))
    }
}

/// One attribute, for all points, with mutable access.
pub struct AttributeSliceMut<'a> {
    data: &'a mut [f32],
    offset: usize,
    stride: usize,
    count: usize,
    width: usize,
}

impl<'a> AttributeSliceMut<'a> {
    /// Get nth point
    #[inline]
    pub fn get(&self, i: usize) -> &[f32] {
        let start = i * self.stride + self.offset;
        &self.data[start..start + self.width]
    }

    /// Get nth point
    #[inline]
    pub fn get_mut(&mut self, i: usize) -> &mut [f32] {
        let start = i * self.stride + self.offset;
        &mut self.data[start..start + self.width]
    }

    /// Iterate on all points.
    pub fn iter(&self) -> impl Iterator<Item = &[f32]> {
        self.data
            .chunks_exact(self.stride)
            .take(self.count)
            .map(|chunk| &chunk[self.offset..self.offset + self.width])
    }

    /// Iterate on all points, with mutable access.
    pub fn iter_mut(&mut self) -> impl Iterator<Item = &mut [f32]> {
        self.data
            .chunks_exact_mut(self.stride)
            .map(|chunk| &mut chunk[self.offset..self.offset + self.width])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn xyz_layout() -> AttributeLayout {
        vec![AttributeInfo {
            name: "position".to_string(),
            r#type: AttributeType::Position,
            offset: 0,
            stride: 3,
        }]
    }

    #[test]
    fn get_returns_every_point_including_the_last() {
        let mut buffer = PointBuffer::new(xyz_layout());
        buffer.push(&[1.0, 2.0, 3.0]);
        buffer.push(&[4.0, 5.0, 6.0]);

        assert_eq!(buffer.get(0).unwrap().data, &[1.0, 2.0, 3.0]);
        assert_eq!(
            buffer.get(1).expect("last point must be accessible").data,
            &[4.0, 5.0, 6.0]
        );
        assert!(buffer.get(2).is_none());
    }
}
