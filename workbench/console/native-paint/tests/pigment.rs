use arachne_paint::part_scene::{write_pigment, Part};
use serde_json::{json, Value};
use std::collections::BTreeMap;

#[test]
fn rigid_export_bakes_offsets_and_rotation_without_merging_moving_parts() {
    let parts: Vec<Part> = serde_json::from_value(json!([
        {"name":"Arm__shaft","shape":"cube","position":[3,0,0],"size":[4,2,2],"rotation":[0,0,90]},
        {"name":"Arm__tip","shape":"cube","position":[3,3,0],"material":{"name":"tip","color":"#ff0000","metallic":0,"roughness":0.5}},
        {"name":"Cargo__item","shape":"sphere"}
    ])).unwrap();
    let joints = BTreeMap::from([("Arm".into(), [2., 0., 0.]), ("Cargo".into(), [0.; 3])]);
    let mut bytes = Vec::new();
    write_pigment(&parts, &joints, &mut bytes).unwrap();
    let len = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
    let glb: Value = serde_json::from_slice(&bytes[20..20 + len]).unwrap();
    let nodes = glb["nodes"].as_array().unwrap();
    let arm = nodes.iter().find(|n| n["name"] == "Arm").unwrap();
    let cargo = nodes.iter().find(|n| n["name"] == "Cargo").unwrap();
    assert_ne!(arm["mesh"], cargo["mesh"]);
    assert_eq!(arm["translation"], json!([2., 0., 0.]));
    let surfaces = glb["meshes"][arm["mesh"].as_u64().unwrap() as usize]["primitives"]
        .as_array()
        .unwrap();
    assert_eq!(surfaces.len(), 1);
    let attrs = &surfaces[0]["attributes"];
    assert!(attrs["COLOR_0"].is_number());
    let positions = &glb["accessors"][attrs["POSITION"].as_u64().unwrap() as usize];
    for (key, expected) in [("min", [0., -2., -1.]), ("max", [2., 3.5, 1.])] {
        for (i, v) in expected.into_iter().enumerate() {
            assert!((positions[key][i].as_f64().unwrap() - v).abs() < 1e-6);
        }
    }
}
