use std::{borrow::Cow, sync::Arc};

#[derive(Clone, Debug, Copy, Eq, PartialEq)]
pub enum AttributeType {
    Position,
    Rgb,
    Intensity,
    ReturnNumber,
    NumberOfReturns,
    Classification,
    ScanAngleRank,
    PointSourceId,
    Normal,
    NormalX,
    NormalY,
    NormalZ,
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
            "normal x" | "NormalX" => Self::NormalX,
            "normal y" | "NormalY" => Self::NormalY,
            "normal z" | "NormalZ" => Self::NormalZ,
            _ => Self::UserData,
        }
    }
}

/// Attribute metadata
#[derive(Clone, Debug)]
pub struct AttributeInfo {
    pub name: String,
    pub r#type: AttributeType,
    pub offset: usize,
    pub stride: usize,
}

pub type AttributeLayout = Vec<AttributeInfo>;

/// Attributes of a set of points.
///
/// Every attribute is available in `f32`, interleaved and ready for rendering. This loses
/// precision for positions of georeferenced clouds, 32 bits integers and 64 bits types (which are
/// normalized in their `[min, max]` range). Use [`positions`](Self::positions) and
/// [`attribute_f64`](Self::attribute_f64) to get the values as stored in the file.
#[derive(Clone, Debug, Default)]
pub struct PointBuffer {
    pub count: usize,
    pub stride: usize,
    pub attributes: Vec<f32>, // count * attributes_stride_total
    pub layout: Arc<AttributeLayout>,
    /// Values of the attributes that don't fit in a f32, by index in the layout.
    exact: Vec<(usize, Vec<f64>)>,
}

impl PointBuffer {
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
            exact: Vec::new(),
        }
    }

    pub fn with_size(size: usize, layout: AttributeLayout) -> Self {
        let stride: usize = layout.iter().map(|a| a.stride).sum();

        Self {
            count: size,
            stride,
            attributes: vec![0.0; stride * size],
            layout: layout.into(),
            exact: Vec::new(),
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

        for (index, values) in &mut self.exact {
            let info = &self.layout[*index];
            let attribute = &attrs[info.offset..info.offset + info.stride];
            values.extend(attribute.iter().copied().map(f64::from));
        }
    }

    pub(crate) fn set_exact(&mut self, index: usize, values: Vec<f64>) {
        self.exact.retain(|(i, _)| *i != index);
        self.exact.push((index, values));
    }

    /// Absolute positions of all points, without precision loss.
    ///
    /// Returns `None` if there is no position, or if the buffer was not loaded from a point cloud.
    pub fn positions(&self) -> Option<&[[f64; 3]]> {
        let index = self
            .layout
            .iter()
            .position(|a| a.r#type == AttributeType::Position && a.stride == 3)?;
        let (_, values) = self.exact.iter().find(|(i, _)| *i == index)?;

        Some(values.as_chunks().0)
    }

    /// Values of 1 attribute for all points, as stored in the file (positions are absolute).
    ///
    /// The elements of each point are contiguous. Only 64 bits integers above 2^53 are rounded.
    /// Colors are the exception: they are normalized, as in the `f32` buffer.
    pub fn attribute_f64(&self, name: &str) -> Option<Cow<'_, [f64]>> {
        let index = self.layout.iter().position(|a| a.name == name)?;

        if let Some((_, values)) = self.exact.iter().find(|(i, _)| *i == index) {
            return Some(values.into());
        }

        let slice = self.attribute_slice(name)?;
        Some(slice.iter().flatten().copied().map(f64::from).collect())
    }

    /// Slice on all attributes, for 1 points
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
        self.exact.retain(|(i, _)| *i != index);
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

/// Iterator/accessor on attributes
pub struct PointSlice<'a> {
    pub data: &'a [f32],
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

/// Iterator/accessor on attributes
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

    /// Iterator on all points
    pub fn iter(&self) -> impl Iterator<Item = &[f32]> {
        (0..self.count).map(move |i| self.get(i))
    }
}

/// Iterator/accessor on attributes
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

    pub fn iter(&self) -> impl Iterator<Item = &[f32]> {
        self.data
            .chunks_exact(self.stride)
            .take(self.count)
            .map(|chunk| &chunk[self.offset..self.offset + self.width])
    }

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
