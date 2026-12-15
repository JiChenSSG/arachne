//! Export a measured part scene with rigid joints and linear vertex colors.
use arachne_paint::part_scene::{
    write_geometry, write_pigment, write_pigment_separate, Geometry, Part,
};
use serde::Deserialize;
use std::{env, error::Error, fs, io::Write};

#[derive(Deserialize)]
#[serde(tag = "format")]
enum Scene {
    #[serde(rename = "arachne-part-scene-v2")]
    Parts { parts: Vec<Part> },
    #[serde(rename = "pigment-geometry-v1")]
    Geometry { meshes: Vec<Geometry> },
}

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    let (separate, files) = match args.as_slice() {
        [flag, rest @ ..] if flag == "--separate" => (true, rest),
        files => (false, files),
    };
    let [scene, joints, output] = files else {
        return Err("pigment [--separate] scene.json joints.json output.glb".into());
    };
    let scene: Scene = serde_json::from_slice(&fs::read(scene)?)?;
    let mut bytes = Vec::new();
    let joints = serde_json::from_slice(&fs::read(joints)?)?;
    match scene {
        Scene::Parts { parts } if separate => write_pigment_separate(&parts, &joints, &mut bytes)?,
        Scene::Parts { parts } => write_pigment(&parts, &joints, &mut bytes)?,
        Scene::Geometry { .. } if separate => {
            return Err("--separate requires a v2 part scene".into())
        }
        Scene::Geometry { meshes } => write_geometry(&meshes, &joints, &mut bytes)?,
    }
    fs::File::create_new(output)?.write_all(&bytes)?;
    Ok(())
}
