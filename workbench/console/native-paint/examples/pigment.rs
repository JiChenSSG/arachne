//! Export a measured part scene with rigid joints and linear vertex colors.
use arachne_paint::part_scene::{write_pigment, Part};
use serde::Deserialize;
use std::{env, error::Error, fs, io::Write};

#[derive(Deserialize)]
struct Scene {
    format: String,
    parts: Vec<Part>,
}

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    let [scene, joints, output] = args.as_slice() else {
        return Err("pigment scene.json joints.json output.glb".into());
    };
    let scene: Scene = serde_json::from_slice(&fs::read(scene)?)?;
    if scene.format != "arachne-part-scene-v2" {
        return Err("expected measured v2 scene".into());
    }
    let mut bytes = Vec::new();
    write_pigment(
        &scene.parts,
        &serde_json::from_slice(&fs::read(joints)?)?,
        &mut bytes,
    )?;
    fs::File::create_new(output)?.write_all(&bytes)?;
    Ok(())
}
