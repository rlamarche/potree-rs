//! `Hierarchy::with_f64_values`
#![cfg(feature = "blocking_fs")]

use potree::prelude::*;
use serde_json::{json, Value};

fn attribute(name: &str, ty: &str, element_size: usize, num_elements: usize) -> Value {
    json!({
        "name": name, "description": "", "type": ty,
        "size": element_size * num_elements,
        "numElements": num_elements, "elementSize": element_size,
        "min": vec![0.0; num_elements], "max": vec![200.0; num_elements],
    })
}

/// A single node with one point: position, gps-time, intensity.
fn open(name: &str) -> (Hierarchy<BlockingPotreeFsAsset>, OctreeNode) {
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    std::fs::create_dir_all(&dir).unwrap();
    let metadata = json!({
        "version": "2.0", "name": "", "description": "", "points": 1, "projection": "",
        "hierarchy": { "firstChunkSize": 22, "stepSize": 4, "depth": 1 },
        "offset": [0.0, 0.0, 0.0], "scale": [0.001, 0.001, 0.001], "spacing": 1.0,
        "boundingBox": { "min": [0.0, 0.0, 0.0], "max": [1.0, 1.0, 1.0] },
        "encoding": "DEFAULT",
        "attributes": [
            attribute("position", "int32", 4, 3),
            attribute("gps-time", "double", 8, 1),
            attribute("intensity", "uint16", 2, 1),
        ],
    });
    let mut octree: Vec<u8> = [100_i32, 200, 300]
        .iter()
        .flat_map(|v| v.to_le_bytes())
        .collect();
    octree.extend(150.0_f64.to_le_bytes());
    octree.extend(42_u16.to_le_bytes());
    let mut hierarchy = vec![1, 0];
    hierarchy.extend(1_u32.to_le_bytes());
    hierarchy.extend(0_u64.to_le_bytes());
    hierarchy.extend((octree.len() as u64).to_le_bytes());
    std::fs::write(dir.join("metadata.json"), metadata.to_string()).unwrap();
    std::fs::write(dir.join("hierarchy.bin"), hierarchy).unwrap();
    std::fs::write(dir.join("octree.bin"), octree).unwrap();

    let cloud = Hierarchy::load_blocking(BlockingPotreeFsAsset::from_path(dir)).unwrap();
    let node = cloud.load_initial_hierarchy().unwrap().remove(0);
    (cloud, node)
}

#[test]
fn f64_values_are_kept_by_default() {
    let (cloud, node) = open("f64_default");

    let points = cloud.load_points(&node).unwrap().buffer;

    assert_eq!(points.positions().unwrap().len(), 1);
    assert_eq!(*points.attribute_f64("gps-time").unwrap(), [150.0]);
    assert_eq!(*points.attribute_f64("intensity").unwrap(), [42.0]);
}

#[test]
fn f64_values_can_be_disabled() {
    let (cloud, node) = open("f64_disabled");
    let cloud = cloud.with_f64_values(false);

    let mut points = cloud.load_points(&node).unwrap().buffer;

    // never return a rounded value silently
    assert!(points.positions().is_none());
    assert!(points.attribute_f64("position").is_none());
    assert!(points.attribute_f64("gps-time").is_none());
    // f32 is enough for this one
    assert_eq!(*points.attribute_f64("intensity").unwrap(), [42.0]);
    assert_eq!(points.get(0).unwrap().data, [0.1, 0.2, 0.3, 0.75, 42.0]);

    points.push(&[0.0; 5]);
    assert!(points.positions().is_none());
    points.attribute_slice_mut("gps-time").unwrap();
    assert!(points.attribute_f64("gps-time").is_none());

    let empty = OctreeNode::default();
    assert!(cloud
        .load_points(&empty)
        .unwrap()
        .buffer
        .positions()
        .is_none());
}
