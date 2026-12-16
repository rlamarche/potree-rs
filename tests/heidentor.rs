//! Decodes the whole `heidentor` sample (BROTLI). Too large to be committed: download it with
//! `assets/heidentor/dl.sh`, then run
//! `cargo test --release --test heidentor --features blocking_fs -- --ignored`.
#![cfg(feature = "blocking_fs")]

use potree::blocking::asset::fs::BlockingPotreeFsAsset;
use potree::blocking::hierarchy::HierarchySync;
use potree::hierarchy::Hierarchy;

#[test]
#[ignore = "needs the heidentor sample"]
fn decodes_every_point_inside_its_node() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/assets/heidentor");
    let hierarchy = Hierarchy::load_blocking(BlockingPotreeFsAsset::from_path(path)).unwrap();
    let nodes = hierarchy.load_entire_hierarchy().unwrap();
    assert_eq!(nodes.len(), 8882);

    // the converter may round positions up to one quantization step outside of the node
    let tolerance = hierarchy.metadata().scale[0] * 1.1;
    let mut total = 0;
    for node in &nodes {
        let bounding_box = hierarchy.metadata().node_bounding_box(node);
        for axis in 0..3 {
            assert!((bounding_box.min[axis] - node.bounding_box.min[axis] as f64).abs() < 1e-5);
            assert!((bounding_box.max[axis] - node.bounding_box.max[axis] as f64).abs() < 1e-5);
        }

        let points = hierarchy.load_points(node).unwrap();
        let positions = points.buffer.positions().unwrap();
        let rounded = points.buffer.attribute_slice("position").unwrap();
        for (position, rounded) in positions.iter().zip(rounded.iter()) {
            for axis in 0..3 {
                assert!(
                    position[axis] >= bounding_box.min[axis] - tolerance
                        && position[axis] <= bounding_box.max[axis] + tolerance,
                    "{position:?} is outside of node {}",
                    node.name
                );
                assert_eq!(position[axis] as f32, rounded[axis]);
            }
            total += 1;
        }
    }

    assert_eq!(total, hierarchy.metadata().points);
}
