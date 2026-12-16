use crate::morton::{read_morton_128, read_morton_64};
use crate::octree::aabb::Aabb;
use crate::octree::node::{NodeType, OctreeNode};
use crate::point::{AttributeInfo, AttributeType, PointBuffer};
use byteorder::{ByteOrder, LittleEndian};
use serde::Deserialize;
use std::io::{Cursor, Read};
use thiserror::Error;

const GRID_SIZE: usize = 32;

#[derive(Clone, Debug, Default)]
pub struct Points {
    pub buffer: PointBuffer,
    pub density: u32,
}

#[derive(Error, Debug)]
pub enum LoadPointsError {
    #[error("Encoding not implemented: {0}")]
    EncodingUnimplemented(String),

    #[error("Truncated points data: expected at least {expected} bytes, got {actual}")]
    Truncated { expected: usize, actual: usize },

    #[error("Invalid or unsupported description of attribute {0}")]
    InvalidAttribute(String),

    #[error("IO Error: {0}")]
    Io(#[from] std::io::Error),
}

#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Metadata {
    pub version: String,
    pub name: String,
    pub description: String,
    pub points: u64,
    pub projection: String,
    pub hierarchy: HierarchyMetadata,
    /// Stored as f64: georeferenced clouds (e.g. UTM coordinates ~10^5 m) lose
    /// decimeter-level precision in f32.
    pub offset: [f64; 3],
    pub scale: [f64; 3],
    pub spacing: f32,
    pub bounding_box: BoundingBox,
    pub encoding: String,
    pub attributes: Vec<AttributeMetadata>,
}

#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct HierarchyMetadata {
    pub first_chunk_size: u64,
    pub step_size: u16,
    pub depth: u16,
}

#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct BoundingBox {
    pub min: [f64; 3],
    pub max: [f64; 3],
}

#[derive(Deserialize, Clone, Debug)]
pub enum AttributeFormat {
    #[serde(rename = "int8")]
    Int8,
    #[serde(rename = "int16")]
    Int16,
    #[serde(rename = "int32")]
    Int32,
    #[serde(rename = "int64")]
    Int64,
    #[serde(rename = "uint8")]
    UInt8,
    #[serde(rename = "uint16")]
    UInt16,
    #[serde(rename = "uint32")]
    UInt32,
    #[serde(rename = "uint64")]
    UInt64,
    #[serde(rename = "float")]
    Float,
    #[serde(rename = "double")]
    Double,
    #[serde(rename = "undefined")]
    Undefined,
}

impl AttributeFormat {
    /// Size in bytes of one element.
    fn size(&self) -> usize {
        match self {
            AttributeFormat::Int8 | AttributeFormat::UInt8 => 1,
            AttributeFormat::Int16 | AttributeFormat::UInt16 => 2,
            AttributeFormat::Int32 | AttributeFormat::UInt32 | AttributeFormat::Float => 4,
            AttributeFormat::Int64 | AttributeFormat::UInt64 | AttributeFormat::Double => 8,
            AttributeFormat::Undefined => 0,
        }
    }

    pub fn parse(&self, bytes: &[u8]) -> f64 {
        match self {
            AttributeFormat::Int8 => bytes[0] as i8 as f64,

            AttributeFormat::UInt8 => bytes[0] as f64,

            AttributeFormat::Int16 => {
                let v = i16::from_le_bytes(bytes[0..2].try_into().unwrap());
                v as f64
            }

            AttributeFormat::UInt16 => {
                let v = u16::from_le_bytes(bytes[0..2].try_into().unwrap());
                v as f64
            }

            AttributeFormat::Int32 => {
                let v = i32::from_le_bytes(bytes[0..4].try_into().unwrap());
                v as f64
            }

            AttributeFormat::UInt32 => {
                let v = u32::from_le_bytes(bytes[0..4].try_into().unwrap());
                v as f64
            }

            AttributeFormat::Int64 => {
                let v = i64::from_le_bytes(bytes[0..8].try_into().unwrap());
                v as f64
            }

            AttributeFormat::UInt64 => {
                let v = u64::from_le_bytes(bytes[0..8].try_into().unwrap());
                v as f64
            }

            AttributeFormat::Float => f32::from_le_bytes(bytes[0..4].try_into().unwrap()) as f64,

            AttributeFormat::Double => f64::from_le_bytes(bytes[0..8].try_into().unwrap()),

            AttributeFormat::Undefined => 0.0,
        }
    }
}

#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct AttributeMetadata {
    pub name: String,
    pub description: String,
    /// usually contains total size of a point attribute (`num_elements * element_size`)
    pub size: u16,
    /// number of elements in the attribute
    pub num_elements: u16,
    /// contains a single element size
    pub element_size: u16,
    pub r#type: AttributeFormat,
    pub min: Vec<f64>,
    pub max: Vec<f64>,
}

impl AttributeMetadata {
    fn is_position(&self) -> bool {
        AttributeType::from(self.name.as_str()) == AttributeType::Position
    }

    fn is_rgb(&self) -> bool {
        AttributeType::from(self.name.as_str()) == AttributeType::Rgb
    }

    /// Check everything the decoders rely on to index into a point.
    fn validate(&self) -> Result<(), LoadPointsError> {
        let num_elements = self.num_elements as usize;
        let element_size = self.element_size as usize;

        let is_valid = num_elements * element_size <= self.size as usize
            && if self.is_position() {
                num_elements == 3 && element_size == 4
            } else if self.is_rgb() {
                num_elements >= 3 && element_size == 2
            } else {
                element_size >= self.r#type.size()
                    && (element_size <= 4
                        || (self.min.len() >= num_elements && self.max.len() >= num_elements))
            };

        if is_valid {
            Ok(())
        } else {
            Err(LoadPointsError::InvalidAttribute(self.name.clone()))
        }
    }

    /// Decode one point of a generic attribute.
    /// Like Potree, 64 bits types are normalized in `[min, max]` to fit in a f32.
    /// The original value is added to `exact` when it may not fit in a f32.
    fn decode(&self, bytes: &[u8], output: &mut [f32], exact: &mut Vec<f64>) {
        let element_size = self.element_size as usize;
        let is_lossy = matches!(
            self.r#type,
            AttributeFormat::Int32
                | AttributeFormat::UInt32
                | AttributeFormat::Int64
                | AttributeFormat::UInt64
                | AttributeFormat::Double
        );

        for (i, output) in output.iter_mut().enumerate() {
            let value = self.r#type.parse(&bytes[i * element_size..]);
            if is_lossy {
                exact.push(value);
            }

            *output = if element_size > 4 {
                let range = self.max[i] - self.min[i];
                // guard against empty ranges, see https://github.com/potree/potree/issues/909
                let range = if range == 0.0 { 1.0 } else { range };
                ((value - self.min[i]) / range) as f32
            } else {
                value as f32
            };
        }
    }
}

fn check_length(buffer: &[u8], expected: usize) -> Result<(), LoadPointsError> {
    if buffer.len() < expected {
        return Err(LoadPointsError::Truncated {
            expected,
            actual: buffer.len(),
        });
    }
    Ok(())
}

impl Metadata {
    #[allow(unused)]
    pub(crate) fn create_flat_root_node(&self) -> OctreeNode {
        OctreeNode {
            name: "r".to_string(),
            bounding_box: self.bounding_box.clone().into(),
            spacing: self.spacing,
            node_type: NodeType::Proxy,
            hierarchy_byte_size: self.hierarchy.first_chunk_size,
            ..Default::default()
        }
    }

    pub fn load_points(
        &self,
        num_points: u32,
        bounding_box: &Aabb,
        buffer: &[u8],
    ) -> Result<Points, LoadPointsError> {
        self.decode_points(num_points, &bounding_box.into(), buffer)
    }

    /// Bounding box of a node in `f64`, computed from the one of the point cloud.
    ///
    /// Prefer it to [`OctreeNode::bounding_box`] for georeferenced clouds: `f32` can't represent
    /// the box of their deepest nodes.
    pub fn node_bounding_box(&self, node: &OctreeNode) -> BoundingBox {
        let mut bounding_box = self.bounding_box.clone();

        // the name is the path from the root: `r` followed by child indices
        for c in node.name.chars().skip(1) {
            let Some(index) = c.to_digit(8) else {
                return (&node.bounding_box).into();
            };
            // x is the highest bit
            for (axis, bit) in [4, 2, 1].into_iter().enumerate() {
                let center = (bounding_box.min[axis] + bounding_box.max[axis]) / 2.0;
                if index & bit != 0 {
                    bounding_box.min[axis] = center;
                } else {
                    bounding_box.max[axis] = center;
                }
            }
        }

        bounding_box
    }

    fn decode_position(&self, position: [i32; 3]) -> [f64; 3] {
        std::array::from_fn(|i| position[i] as f64 * self.scale[i] + self.offset[i])
    }

    pub(crate) fn decode_points(
        &self,
        num_points: u32,
        bounding_box: &BoundingBox,
        buffer: &[u8],
    ) -> Result<Points, LoadPointsError> {
        if num_points == 0 {
            return Ok(Points {
                buffer: PointBuffer::new(self.create_attribute_layout()),
                density: 0,
            });
        }

        for attribute in &self.attributes {
            attribute.validate()?;
        }

        let points = match self.encoding.as_str() {
            "BROTLI" => self.parse_points_brotli(num_points, bounding_box, buffer)?,
            "DEFAULT" => self.parse_points_default(num_points, bounding_box, buffer)?,
            _ => {
                return Err(LoadPointsError::EncodingUnimplemented(
                    self.encoding.clone(),
                ));
            }
        };

        Ok(points)
    }

    fn parse_points_default(
        &self,
        num_points: u32,
        bounding_box: &BoundingBox,
        buffer: &[u8],
    ) -> Result<Points, LoadPointsError> {
        let num_points_usize = num_points as usize;

        // compute bytes per point
        let bytes_per_point: usize = self.attributes.iter().map(|a| a.size as usize).sum();
        check_length(buffer, num_points_usize * bytes_per_point)?;

        let layout = self.create_attribute_layout();

        // allocate point buffer
        let mut point_buffer = PointBuffer::with_size(num_points_usize, layout);

        let mut grid = DensityGrid::new(bounding_box);

        let mut attribute_offset: usize = 0;

        for (index, point_attribute) in self.attributes.iter().enumerate() {
            let attribute_size = point_attribute.size as usize;
            let Some(mut attribute_slice) = point_buffer.attribute_slice_mut(&point_attribute.name)
            else {
                attribute_offset += attribute_size;
                continue;
            };

            let element_size = point_attribute.element_size as usize;

            // values that f32 can't represent exactly
            let mut exact: Vec<f64> = Vec::new();

            match point_attribute.name.as_str() {
                "POSITION_CARTESIAN" | "position" => {
                    for j in 0..num_points_usize {
                        let attribute = attribute_slice.get_mut(j);

                        let point_offset = j * bytes_per_point;
                        let bytes = &buffer[(point_offset + attribute_offset)
                            ..(point_offset + attribute_offset + attribute_size)];

                        let x = LittleEndian::read_i32(&bytes[0..element_size]);
                        let y = LittleEndian::read_i32(&bytes[element_size..2 * element_size]);
                        let z = LittleEndian::read_i32(&bytes[2 * element_size..3 * element_size]);

                        let position = self.decode_position([x, y, z]);
                        grid.add(&position);

                        for (i, value) in position.into_iter().enumerate() {
                            attribute[i] = value as f32;
                            exact.push(value);
                        }
                    }
                }
                "RGBA" | "rgba" | "RGB" | "rgb" => {
                    for j in 0..num_points_usize {
                        let attribute = attribute_slice.get_mut(j);

                        let point_offset = j * bytes_per_point;
                        let bytes = &buffer[(point_offset + attribute_offset)
                            ..(point_offset + attribute_offset + attribute_size)];

                        let r = LittleEndian::read_u16(&bytes[0..element_size]);
                        let g = LittleEndian::read_u16(&bytes[element_size..2 * element_size]);
                        let b = LittleEndian::read_u16(&bytes[2 * element_size..3 * element_size]);

                        store_color(r, g, b, attribute);
                    }
                }
                _ => {
                    for j in 0..num_points_usize {
                        let attribute = attribute_slice.get_mut(j);
                        let point_offset = j * bytes_per_point;
                        let bytes = &buffer[(point_offset + attribute_offset)
                            ..(point_offset + attribute_offset + attribute_size)];

                        point_attribute.decode(bytes, attribute, &mut exact);
                    }
                }
            }

            if !exact.is_empty() {
                point_buffer.set_exact(index, exact);
            }

            attribute_offset += attribute_size;
        }

        Ok(Points {
            buffer: point_buffer,
            density: grid.density(num_points),
        })
    }

    fn parse_points_brotli(
        &self,
        num_points: u32,
        bounding_box: &BoundingBox,
        buffer: &[u8],
    ) -> Result<Points, LoadPointsError> {
        let num_points_usize = num_points as usize;
        let mut cursor = Cursor::new(buffer);
        let mut input = brotli_decompressor::Decompressor::new(&mut cursor, 4096);
        let mut decompressed_buffer = Vec::new();
        input.read_to_end(&mut decompressed_buffer)?;

        // positions and colors are stored as morton codes
        let bytes_per_point: usize = self
            .attributes
            .iter()
            .map(|a| match a {
                a if a.is_position() => 16,
                a if a.is_rgb() => 8,
                a => a.size as usize,
            })
            .sum();
        check_length(&decompressed_buffer, num_points_usize * bytes_per_point)?;

        let layout = self.create_attribute_layout();

        // allocate point buffer
        let mut point_buffer = PointBuffer::with_size(num_points_usize, layout);

        let mut grid = DensityGrid::new(bounding_box);

        let mut byte_offset: usize = 0;

        for (index, point_attribute) in self.attributes.iter().enumerate() {
            let attribute_size = point_attribute.size as usize;
            let Some(mut attribute_slice) = point_buffer.attribute_slice_mut(&point_attribute.name)
            else {
                byte_offset += attribute_size;
                continue;
            };

            // values that f32 can't represent exactly
            let mut exact: Vec<f64> = Vec::new();

            match point_attribute.name.as_str() {
                "POSITION_CARTESIAN" | "position" => {
                    for j in 0..num_points_usize {
                        let attribute = attribute_slice.get_mut(j);

                        let bytes = &decompressed_buffer[byte_offset..byte_offset + 16];
                        let (x, y, z) = read_morton_128(bytes);
                        // positions are signed
                        let (x, y, z) = (x as i32, y as i32, z as i32);

                        let position = self.decode_position([x, y, z]);
                        grid.add(&position);

                        for (i, value) in position.into_iter().enumerate() {
                            attribute[i] = value as f32;
                            exact.push(value);
                        }

                        byte_offset += 16;
                    }
                }
                "RGBA" | "rgba" | "RGB" | "rgb" => {
                    for j in 0..num_points_usize {
                        let attribute = attribute_slice.get_mut(j);

                        let bytes = &decompressed_buffer[byte_offset..byte_offset + 8];
                        let (r, g, b) = read_morton_64(bytes);

                        store_color(r, g, b, attribute);
                        byte_offset += 8;
                    }
                }
                _ => {
                    for j in 0..num_points_usize {
                        let attribute = attribute_slice.get_mut(j);
                        let bytes = &decompressed_buffer
                            [byte_offset..byte_offset + point_attribute.size as usize];

                        point_attribute.decode(bytes, attribute, &mut exact);

                        byte_offset += attribute_size;
                    }
                }
            }

            if !exact.is_empty() {
                point_buffer.set_exact(index, exact);
            }
        }

        Ok(Points {
            buffer: point_buffer,
            density: grid.density(num_points),
        })
    }

    fn create_attribute_layout(&self) -> Vec<AttributeInfo> {
        self.attributes
            .iter()
            .scan(0_usize, |offset, a| {
                let current_offset = *offset;
                *offset += a.num_elements as usize;

                Some(AttributeInfo {
                    name: a.name.clone(),
                    r#type: AttributeType::from(a.name.as_str()),
                    offset: current_offset,
                    stride: a.num_elements as usize,
                })
            })
            .collect::<Vec<_>>()
    }
}

/// Counts the cells of a node occupied by at least one point.
struct DensityGrid<'a> {
    bounding_box: &'a BoundingBox,
    cells: Vec<bool>,
    num_occupied: u32,
}

impl<'a> DensityGrid<'a> {
    fn new(bounding_box: &'a BoundingBox) -> Self {
        Self {
            bounding_box,
            cells: vec![false; GRID_SIZE.pow(3)],
            num_occupied: 0,
        }
    }

    fn add(&mut self, position: &[f64; 3]) {
        let BoundingBox { min, max } = self.bounding_box;
        let [x, y, z] = std::array::from_fn(|i| {
            let cell = GRID_SIZE as f64 * (position[i] - min[i]) / (max[i] - min[i]);
            // the cast saturates: negative and NaN values go to the first cell
            (cell as usize).min(GRID_SIZE - 1)
        });

        let cell = &mut self.cells[x + GRID_SIZE * (y + GRID_SIZE * z)];
        if !*cell {
            *cell = true;
            self.num_occupied += 1;
        }
    }

    fn density(&self, num_points: u32) -> u32 {
        num_points
            .checked_div(self.num_occupied)
            .unwrap_or_default()
    }
}

impl From<&Aabb> for BoundingBox {
    fn from(val: &Aabb) -> Self {
        Self {
            min: val.min.to_array().map(f64::from),
            max: val.max.to_array().map(f64::from),
        }
    }
}

impl From<BoundingBox> for Aabb {
    fn from(val: BoundingBox) -> Self {
        // Render-boundary narrowing: Aabb is glam/f32 territory.
        Aabb {
            min: val.min.map(|v| v as f32).into(),
            max: val.max.map(|v| v as f32).into(),
        }
    }
}

/// Reproduce original potree behaviour, but store color between 0 and 1.0 as f32.
fn store_color(r: u16, g: u16, b: u16, attribute: &mut [f32]) {
    attribute[0] = if r > 255 {
        r as f32 / 65536.0
    } else {
        r as f32 / 256.0
    };
    attribute[1] = if g > 255 {
        g as f32 / 65536.0
    } else {
        g as f32 / 256.0
    };
    attribute[2] = if b > 255 {
        b as f32 / 65536.0
    } else {
        b as f32 / 256.0
    };
}
