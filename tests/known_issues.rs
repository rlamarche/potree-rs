//! Reproductions of the known bugs listed in `ROADMAP.md` (one `bNN_` prefix per entry).
//!
//! Each test asserts the *expected* behavior, and is `#[ignore]`d while the bug is open.
#![cfg(feature = "async")]

use bytes::Bytes;
use futures::executor::block_on;
use potree::asset::PotreeAsset;
use potree::hierarchy::{Hierarchy, HierarchyAsync};
use potree::metadata::{Metadata, Points};
use potree::octree::aabb::Aabb;
use potree::octree::node::{NodeType, OctreeNode};
use potree::point::{AttributeInfo, AttributeType, PointBuffer};
use serde_json::{json, Value};

// ---------------------------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------------------------

struct MemoryAsset {
    metadata: Value,
    hierarchy: Vec<u8>,
    octree: Vec<u8>,
}

impl PotreeAsset for MemoryAsset {
    type Error = std::io::Error;

    async fn read_metadata(&self) -> Result<Bytes, Self::Error> {
        Ok(self.metadata.to_string().into())
    }

    async fn read_hierarchy(&self, offset: u64, length: usize) -> Result<Bytes, Self::Error> {
        let start = offset as usize;
        Ok(Bytes::copy_from_slice(
            &self.hierarchy[start..start + length],
        ))
    }

    async fn read_octree(&self, offset: u64, length: usize) -> Result<Bytes, Self::Error> {
        let start = offset as usize;
        Ok(Bytes::copy_from_slice(&self.octree[start..start + length]))
    }
}

fn attribute(name: &str, ty: &str, element_size: u16, min: &[f64], max: &[f64]) -> Value {
    json!({
        "name": name, "description": "", "type": ty,
        "size": element_size * min.len() as u16,
        "numElements": min.len(), "elementSize": element_size,
        "min": min, "max": max,
    })
}

fn position() -> Value {
    attribute("position", "int32", 4, &[0.0; 3], &[1.0; 3])
}

fn metadata_json(encoding: &str, offset: [f64; 3], size: f64, attributes: Vec<Value>) -> Value {
    json!({
        "version": "2.0", "name": "test", "description": "", "points": 1, "projection": "",
        "hierarchy": { "firstChunkSize": 22, "stepSize": 4, "depth": 1 },
        "offset": offset, "scale": [0.001, 0.001, 0.001], "spacing": 1.0,
        "boundingBox": { "min": offset, "max": offset.map(|v| v + size) },
        "encoding": encoding, "attributes": attributes,
    })
}

fn decode(metadata: Value, num_points: u32, buffer: &[u8]) -> Points {
    let metadata: Metadata = serde_json::from_value(metadata).unwrap();
    let aabb: Aabb = metadata.bounding_box.clone().into();
    metadata.load_points(num_points, &aabb, buffer).unwrap()
}

fn values(points: &Points, name: &str) -> Vec<Vec<f32>> {
    let slice = points.buffer.attribute_slice(name).unwrap();
    slice.iter().map(<[f32]>::to_vec).collect()
}

/// Wrap `data` in a valid brotli stream made of a single uncompressed meta-block.
fn brotli_stored(data: &[u8]) -> Vec<u8> {
    let header = ((data.len() as u32 - 1) << 4) | (1 << 20);
    let mut out = header.to_le_bytes()[..3].to_vec();
    out.extend_from_slice(data);
    out.push(0x03);
    out
}

/// `fs` and `reqwest` need a tokio runtime when the `tokio` feature is enabled.
#[allow(unused)]
fn run<T>(future: impl Future<Output = T>) -> T {
    #[cfg(feature = "tokio")]
    return tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(future);
    #[cfg(not(feature = "tokio"))]
    block_on(future)
}

fn hierarchy_entry(ty: u8, child_mask: u8, offset: u64, size: u64) -> Vec<u8> {
    let mut out = vec![ty, child_mask];
    out.extend(1_u32.to_le_bytes());
    out.extend(offset.to_le_bytes());
    out.extend(size.to_le_bytes());
    out
}

// ---------------------------------------------------------------------------------------------
// Point decoding
// ---------------------------------------------------------------------------------------------

#[test]
fn b01_default_multi_element_attribute() {
    let metadata = metadata_json(
        "DEFAULT",
        [0.0; 3],
        1.0,
        vec![attribute("pair", "uint16", 2, &[0.0; 2], &[1.0; 2])],
    );
    let buffer: Vec<u8> = [10_u16, 20, 30, 40]
        .iter()
        .flat_map(|v| v.to_le_bytes())
        .collect();

    let points = decode(metadata, 2, &buffer);

    assert_eq!(values(&points, "pair"), [[10.0, 20.0], [30.0, 40.0]]);
}

#[test]
fn b01_brotli_multi_element_attribute_does_not_shift_next_ones() {
    let metadata = metadata_json(
        "BROTLI",
        [0.0; 3],
        1.0,
        vec![
            attribute("pair", "uint8", 1, &[0.0; 2], &[1.0; 2]),
            attribute("after", "uint8", 1, &[0.0], &[1.0]),
        ],
    );
    // brotli nodes are stored attribute by attribute; padding avoids an out of bounds panic
    let buffer = brotli_stored(&[1, 2, 3, 4, 50, 60, 0, 0, 0, 0, 0, 0]);

    let points = decode(metadata, 2, &buffer);

    assert_eq!(values(&points, "pair"), [[1.0, 2.0], [3.0, 4.0]]);
    assert_eq!(values(&points, "after"), [[50.0], [60.0]]);
}

/// Potree packs 64 bits attributes with `(value - min) / (max - min)`.
#[test]
fn b02_64_bits_attribute_is_normalized_in_its_range() {
    let metadata = metadata_json(
        "DEFAULT",
        [0.0; 3],
        1.0,
        vec![attribute("gps-time", "double", 8, &[100.0], &[200.0])],
    );

    let points = decode(metadata, 1, &150.0_f64.to_le_bytes());

    assert_eq!(values(&points, "gps-time"), [[0.5]]);
}

#[test]
fn b02_64_bits_attribute_with_empty_range_is_finite() {
    let metadata = metadata_json(
        "DEFAULT",
        [0.0; 3],
        1.0,
        vec![attribute("gps-time", "double", 8, &[100.0], &[100.0])],
    );

    let points = decode(metadata, 1, &100.0_f64.to_le_bytes());

    assert!(values(&points, "gps-time")[0][0].is_finite());
}

/// UTM-like cloud with a millimeter scale.
#[test]
fn b03_georeferenced_positions_keep_their_precision() {
    let offset = [500_000.0, 5_000_000.0, 100.0];
    let default: Vec<u8> = [0_i32, 10_000, 0, 0, 10_100, 0]
        .iter()
        .flat_map(|v| v.to_le_bytes())
        .collect();
    // morton codes of (0, 0, 0) and (0, 1, 0): the lower half is in the last 8 bytes
    let mut morton = [0; 32];
    morton[24] = 0b010;

    for (encoding, buffer, expected) in [
        ("DEFAULT", default, [5_000_010.0, 5_000_010.1]),
        (
            "BROTLI",
            brotli_stored(&morton),
            [5_000_000.0, 5_000_000.001],
        ),
    ] {
        let points = decode(
            metadata_json(encoding, offset, 100.0, vec![position()]),
            2,
            &buffer,
        );

        let positions = points.buffer.positions().unwrap();
        assert_eq!(positions.len(), 2);
        for (position, y) in positions.iter().zip(expected) {
            assert_eq!(position[0], 500_000.0);
            assert!((position[1] - y).abs() < 1e-6, "{encoding}: {position:?}");
            assert_eq!(position[2], 100.0);
        }
    }
}

#[test]
fn b03_lossy_attributes_are_available_in_f64() {
    let metadata = metadata_json(
        "DEFAULT",
        [0.0; 3],
        1.0,
        vec![
            attribute("gps-time", "double", 8, &[0.0], &[4e8]),
            attribute("id", "uint32", 4, &[0.0], &[5e7]),
            attribute("intensity", "uint16", 2, &[0.0], &[1.0]),
        ],
    );
    let mut buffer = 327_680_000.123_f64.to_le_bytes().to_vec();
    buffer.extend(16_777_217_u32.to_le_bytes());
    buffer.extend(42_u16.to_le_bytes());

    let mut points = decode(metadata, 1, &buffer).buffer;

    assert_eq!(
        *points.attribute_f64("gps-time").unwrap(),
        [327_680_000.123]
    );
    assert_eq!(*points.attribute_f64("id").unwrap(), [16_777_217.0]);
    assert_eq!(*points.attribute_f64("intensity").unwrap(), [42.0]);
    assert!(points.attribute_f64("missing").is_none());

    // the f64 values never get out of sync
    points.push(&[0.5, 1.0, 2.0]);
    assert_eq!(*points.attribute_f64("id").unwrap(), [16_777_217.0, 1.0]);
    points.attribute_slice_mut("id").unwrap().get_mut(0)[0] = 7.0;
    assert_eq!(*points.attribute_f64("id").unwrap(), [7.0, 1.0]);
}

/// Positions are declared `int32`, Potree reads them with `getInt32`.
#[test]
fn b04_default_positions_are_signed() {
    let mut metadata = metadata_json("DEFAULT", [0.0; 3], 10.0, vec![position()]);
    metadata["boundingBox"]["min"] = json!([-10.0, -10.0, -10.0]);
    let buffer: Vec<u8> = [-1000_i32; 3]
        .iter()
        .flat_map(|v| v.to_le_bytes())
        .collect();

    let points = decode(metadata, 1, &buffer);

    let x = values(&points, "position")[0][0];
    // relative to the cloud origin or to the node min, whatever the API exposes
    assert!((x + 1.0).abs() < 1e-3 || (x - 9.0).abs() < 1e-3, "x is {x}");
}

/// The box of a deep node of a georeferenced cloud collapses in `f32`, which broke the density.
#[test]
fn b14_density_of_a_deep_georeferenced_node() {
    let name = "r0000000000"; // 100 m / 2^10 = 10 cm
    let mut metadata = metadata_json(
        "DEFAULT",
        [500_000.0, 5_000_000.0, 100.0],
        100.0,
        vec![position()],
    );
    metadata["hierarchy"]["firstChunkSize"] = json!(22 * 11);
    let mut hierarchy = Vec::new();
    for _ in 0..10 {
        hierarchy.extend(hierarchy_entry(0, 0b1, 0, 0));
    }
    hierarchy.extend(hierarchy_entry(1, 0, 0, 8 * 12));
    // 8 points spread every 1 cm along y: one per cell
    let octree: Vec<u8> = (0..8_i32)
        .flat_map(|i| [0, i * 10, 0])
        .flat_map(|v| v.to_le_bytes())
        .collect();
    let hierarchy = block_on(Hierarchy::load(MemoryAsset {
        metadata,
        hierarchy,
        octree,
    }))
    .unwrap();
    let nodes = block_on(hierarchy.load_initial_hierarchy()).unwrap();
    let mut node = nodes.last().unwrap().clone();
    assert_eq!(node.name, name);
    node.num_points = 8;

    let points = block_on(hierarchy.load_points(&node)).unwrap();

    assert_eq!(points.density, 1);
}

// ---------------------------------------------------------------------------------------------
// Robustness: invalid data must return an error, not panic
// ---------------------------------------------------------------------------------------------

#[test]
fn b05_truncated_default_points_return_an_error() {
    let metadata = metadata_json("DEFAULT", [0.0; 3], 1.0, vec![position()]);
    let metadata: Metadata = serde_json::from_value(metadata).unwrap();

    assert!(metadata.load_points(2, &Aabb::default(), &[0; 12]).is_err());
}

#[test]
fn b05_truncated_brotli_points_return_an_error() {
    let metadata = metadata_json("BROTLI", [0.0; 3], 1.0, vec![position()]);
    let metadata: Metadata = serde_json::from_value(metadata).unwrap();
    let buffer = brotli_stored(&[0; 16]);

    assert!(metadata.load_points(2, &Aabb::default(), &buffer).is_err());
}

#[test]
fn b05_truncated_hierarchy_returns_an_error() {
    let proxy = OctreeNode {
        node_type: NodeType::Proxy,
        ..Default::default()
    };
    // the root declares 2 children which are missing from the buffer
    let buffer = hierarchy_entry(0, 0b11, 0, 1);

    assert!(potree::parse::parse_flat_hierarchy(&proxy, &buffer).is_err());
}

/// Inconsistent attribute description: 3 elements declared, but too small to hold them.
#[test]
fn b05_invalid_attribute_returns_an_error() {
    let mut attribute = position();
    attribute["elementSize"] = json!(2);
    attribute["size"] = json!(6);
    let metadata = metadata_json("DEFAULT", [0.0; 3], 1.0, vec![attribute]);
    let metadata: Metadata = serde_json::from_value(metadata).unwrap();

    assert!(metadata.load_points(1, &Aabb::default(), &[0; 64]).is_err());
}

/// Potree skips the read: some inner nodes have 0 byte (potree/potree#1125).
#[test]
fn b06_empty_brotli_node_loads_no_points() {
    let hierarchy = block_on(Hierarchy::load(MemoryAsset {
        metadata: metadata_json("BROTLI", [0.0; 3], 1.0, vec![position()]),
        hierarchy: vec![],
        octree: vec![],
    }))
    .unwrap();

    let points = block_on(hierarchy.load_points(&OctreeNode::default())).unwrap();

    assert_eq!(points.buffer.count, 0);
}

// ---------------------------------------------------------------------------------------------
// Hierarchy
// ---------------------------------------------------------------------------------------------

/// A proxy found in a previously loaded hierarchy has a parent, which is not in the new output.
#[test]
fn b07_entire_hierarchy_from_a_nested_proxy() {
    // chunk 0: root -> proxy child, chunk 1: the child as a leaf
    let mut buffer = hierarchy_entry(0, 0b1, 0, 1);
    buffer.extend(hierarchy_entry(2, 0, 44, 22));
    buffer.extend(hierarchy_entry(1, 0, 1, 1));
    let mut metadata = metadata_json("DEFAULT", [0.0; 3], 1.0, vec![position()]);
    metadata["hierarchy"]["firstChunkSize"] = json!(44);
    let hierarchy = block_on(Hierarchy::load(MemoryAsset {
        metadata,
        hierarchy: buffer,
        octree: vec![],
    }))
    .unwrap();

    let nodes = block_on(hierarchy.load_initial_hierarchy()).unwrap();
    let proxy = nodes[1].clone();
    assert_eq!(proxy.node_type, NodeType::Proxy);
    let sub_nodes = block_on(hierarchy.load_entire_hierarchy_from_proxy(proxy)).unwrap();

    assert_eq!(sub_nodes.len(), 1);
    assert_eq!(sub_nodes[0].name, "r0".to_string());
}

#[cfg(feature = "fs")]
#[test]
fn b09_file_url_is_percent_decoded() {
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("with space");
    std::fs::create_dir_all(&dir).unwrap();
    let metadata = metadata_json("DEFAULT", [0.0; 3], 1.0, vec![position()]);
    std::fs::write(dir.join("metadata.json"), metadata.to_string()).unwrap();
    let url = url::Url::from_file_path(&dir).unwrap().to_string();
    assert!(url.contains("%20"));

    let asset = potree::asset::url::PotreeUrlAsset::from_url(&url).unwrap();

    assert!(run(Hierarchy::load(asset)).is_ok());
}

#[cfg(feature = "blocking_fs")]
#[test]
fn b09_blocking_file_url_is_percent_decoded() {
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("with space blocking");
    std::fs::create_dir_all(&dir).unwrap();
    let metadata = metadata_json("DEFAULT", [0.0; 3], 1.0, vec![position()]);
    std::fs::write(dir.join("metadata.json"), metadata.to_string()).unwrap();
    let url = url::Url::from_file_path(&dir).unwrap().to_string();
    assert!(url.contains("%20"));

    let asset = potree::blocking::asset::url::BlockingPotreeUrlAsset::from_url(&url).unwrap();

    assert!(Hierarchy::load_blocking(asset).is_ok());
}

// ---------------------------------------------------------------------------------------------
// HTTP
// ---------------------------------------------------------------------------------------------

/// A server without range support: answers one request with `200` and the whole file.
#[allow(unused)]
fn serve_without_ranges() -> String {
    use std::io::{Read, Write};

    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let _ = stream.read(&mut [0; 4096]).unwrap();
        stream
            .write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 8\r\nconnection: close\r\n\r\n01234567")
            .unwrap();
    });
    url
}

#[cfg(any(feature = "reqwest", feature = "ehttp"))]
#[test]
fn b10_http_server_ignoring_ranges_is_an_error() {
    let asset = potree::asset::http::PotreeHttpAsset::from_url(&serve_without_ranges());

    assert!(run(asset.read_octree(2, 3)).is_err());
}

#[cfg(feature = "blocking_reqwest")]
#[test]
fn b10_blocking_http_server_ignoring_ranges_is_an_error() {
    use potree::blocking::asset::{http::BlockingPotreeHttpAsset, BlockingPotreeAsset};

    let asset = BlockingPotreeHttpAsset::from_url(&serve_without_ranges());

    assert!(asset.read_octree(2, 3).is_err());
}

/// The end of the range is inclusive: an empty range cannot be requested.
#[cfg(any(feature = "reqwest", feature = "ehttp"))]
#[test]
fn b06_empty_http_range_is_not_requested() {
    let asset = potree::asset::http::PotreeHttpAsset::from_url("http://127.0.0.1:1");

    assert!(run(asset.read_octree(0, 0)).unwrap().is_empty());
}

#[cfg(feature = "blocking_reqwest")]
#[test]
fn b06_empty_blocking_http_range_is_not_requested() {
    use potree::blocking::asset::{http::BlockingPotreeHttpAsset, BlockingPotreeAsset};

    let asset = BlockingPotreeHttpAsset::from_url("http://127.0.0.1:1");

    assert!(asset.read_octree(0, 0).unwrap().is_empty());
}

// ---------------------------------------------------------------------------------------------
// PointBuffer & attributes
// ---------------------------------------------------------------------------------------------

#[test]
fn b11_pushed_points_are_counted_and_iterated() {
    let mut buffer = PointBuffer::new(vec![AttributeInfo {
        name: "position".to_string(),
        r#type: AttributeType::Position,
        offset: 0,
        stride: 3,
    }]);
    buffer.push(&[1.0, 2.0, 3.0]);

    assert_eq!(buffer.count, 1);
    assert_eq!(buffer.iter().count(), 1);
}

#[test]
fn b11_default_buffer_is_iterable() {
    assert_eq!(PointBuffer::default().iter().count(), 0);
}

#[test]
fn b11_default_buffer_has_no_point() {
    assert!(PointBuffer::default().get(0).is_none());
}

#[test]
fn las_like_normal_names_are_recognized() {
    assert_eq!(AttributeType::from("normal x"), AttributeType::NormalX);
    assert_eq!(AttributeType::from("normal y"), AttributeType::NormalY);
    assert_eq!(AttributeType::from("normal z"), AttributeType::NormalZ);
}

/// Names used by Potree to detect normals.
#[test]
fn b12_potree_normal_names_are_recognized() {
    assert_eq!(AttributeType::from("NormalX"), AttributeType::NormalX);
    assert_eq!(AttributeType::from("NormalY"), AttributeType::NormalY);
    assert_eq!(AttributeType::from("NormalZ"), AttributeType::NormalZ);
}
