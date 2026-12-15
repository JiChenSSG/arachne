//! Bake rigid parts into joint-local coordinates. A material boundary is needed
//! only when metallic/roughness differ; tint travels with the vertices.
use super::{template, unit, write_glb_stream, Mesh};
use crate::part_scene::{color, rotation, validate, Part};
use indexmap::IndexMap;
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, HashMap},
    error::Error,
    io::Write,
};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

/// Indexed triangles in model space, +Y up, counter-clockwise seen from outside.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Geometry {
    pub joint: String,
    pub vertices: Vec<[f64; 3]>,
    pub triangles: Vec<[usize; 3]>,
    pub colors: Vec<String>,
}

type Groups<'a> = HashMap<&'a str, IndexMap<usize, Batch>>;

/// Preserve hard edges and split only vertices with distinct normals or colors.
pub fn write_geometry(
    geometry: &[Geometry],
    joints: &BTreeMap<String, [f64; 3]>,
    out: &mut impl Write,
) -> Result<()> {
    if geometry.is_empty() {
        return Err("empty scene".into());
    }
    let mut groups = Groups::new();
    for g in geometry {
        let name = &g.joint;
        let pivot = joints
            .get(name)
            .ok_or_else(|| format!("unknown joint: {name}"))?;
        if g.triangles.is_empty() || g.triangles.len() != g.colors.len() {
            return Err(format!("{name}: expected one color per triangle").into());
        }
        let batch = groups.entry(name).or_default().entry(0).or_default();
        let mut seen = HashMap::new();
        for (face, (ids, tint)) in g.triangles.iter().zip(&g.colors).enumerate() {
            if ids.iter().any(|&i| i >= g.vertices.len()) {
                return Err(format!("{name} triangle {face}: invalid index").into());
            }
            let points = ids
                .map(|i| std::array::from_fn::<_, 3, _>(|k| (g.vertices[i][k] - pivot[k]) as f32));
            let delta = |j: usize| {
                std::array::from_fn(|k| f64::from(points[j][k]) - f64::from(points[0][k]))
            };
            let [a, b, c] = delta(1);
            let [x, y, z] = delta(2);
            let n = unit([b * z - c * y, c * x - a * z, a * y - b * x]).map(|v| v as f32);
            if !n.iter().all(|v| v.is_finite()) {
                return Err(format!("{name} triangle {face}: degenerate geometry").into());
            }
            let rgba = color(tint)?.map(|v| (v * 65535.).round() as u16);
            for (i, p) in ids.iter().zip(points) {
                let key = (*i, n.map(|v| if v == 0. { 0 } else { v.to_bits() }), rgba);
                let next = u32::try_from(batch.positions.len())?;
                let index = seen.entry(key).or_insert_with(|| {
                    batch.positions.push(p);
                    batch.normals.push(n);
                    batch.colors.push(rgba);
                    next
                });
                batch.indices.push(*index);
            }
        }
    }
    finish(
        groups,
        joints,
        vec![json!({"pbrMetallicRoughness":{"metallicFactor":0,"roughnessFactor":0.82}})],
        out,
    )
}

fn rotate([x, y, z, w]: [f64; 4], v: [f64; 3]) -> [f64; 3] {
    let cross = |[a, b, c]: [f64; 3]| [y * c - z * b, z * a - x * c, x * b - y * a];
    let a = cross(v);
    let b = cross(a);
    std::array::from_fn(|i| v[i] + 2.0 * (w * a[i] + b[i]))
}

#[derive(Default)]
struct Batch {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    colors: Vec<[u16; 4]>,
    indices: Vec<u32>,
}

impl Batch {
    fn append(&mut self, mesh: &Mesh, part: &Part, pivot: [f64; 3]) -> Result<()> {
        let (min, max) = bounds(&mesh.positions);
        let scale: [f64; 3] = std::array::from_fn(|i| {
            let span = f64::from(max[i] - min[i]);
            if span == 0.0 {
                1.0
            } else {
                part.size[i] / span
            }
        });
        let q = rotation(part.rotation);
        let rgba = color(&part.material.color)?.map(|v| (v * 65535.).round() as u16);
        let base = u32::try_from(self.positions.len())?;
        for (&p, &n) in mesh.positions.iter().zip(&mesh.normals) {
            let r = rotate(q, std::array::from_fn(|i| f64::from(p[i]) * scale[i]));
            let local = std::array::from_fn(|i| (r[i] + (part.position[i] - pivot[i])) as f32);
            // Normals use the inverse transpose for nonuniformly scaled parts.
            let normal = unit(rotate(
                q,
                std::array::from_fn(|i| f64::from(n[i]) / scale[i]),
            ))
            .map(|v| v as f32);
            if !local.iter().chain(&normal).all(|v| v.is_finite()) {
                return Err(format!("invalid transform: {}", part.name).into());
            }
            self.positions.push(local);
            self.normals.push(normal);
            self.colors.push(rgba);
        }
        for &i in &mesh.indices {
            self.indices
                .push(base.checked_add(u32::from(i)).ok_or("too many vertices")?);
        }
        Ok(())
    }
}

fn bounds(points: &[[f32; 3]]) -> ([f32; 3], [f32; 3]) {
    let mut lo = points[0];
    let mut hi = lo;
    for p in points {
        for i in 0..3 {
            lo[i] = lo[i].min(p[i]);
            hi[i] = hi[i].max(p[i]);
        }
    }
    (lo, hi)
}

#[derive(Default)]
struct Buffer {
    bytes: Vec<u8>,
    views: Vec<Value>,
    accessors: Vec<Value>,
}

impl Buffer {
    fn add(&mut self, data: impl Iterator<Item = u8>, mut accessor: Value, target: u32) -> usize {
        let offset = self.bytes.len();
        self.bytes.extend(data);
        accessor["bufferView"] = json!(self.views.len());
        self.views.push(json!({"buffer":0,"byteOffset":offset,"byteLength":self.bytes.len()-offset,"target":target}));
        while self.bytes.len() % 4 != 0 {
            self.bytes.push(0);
        }
        self.accessors.push(accessor);
        self.accessors.len() - 1
    }

    fn primitive(&mut self, batch: Batch, material: usize) -> Value {
        let count = batch.positions.len();
        let (min, max) = bounds(&batch.positions);
        let pos = self.add(
            batch
                .positions
                .into_iter()
                .flatten()
                .flat_map(f32::to_le_bytes),
            json!({"componentType":5126,"count":count,"type":"VEC3","min":min,"max":max}),
            34962,
        );
        let normal = self.add(
            batch
                .normals
                .into_iter()
                .flatten()
                .flat_map(f32::to_le_bytes),
            json!({"componentType":5126,"count":count,"type":"VEC3"}),
            34962,
        );
        let color = self.add(
            batch
                .colors
                .into_iter()
                .flatten()
                .flat_map(u16::to_le_bytes),
            json!({"componentType":5123,"count":count,"type":"VEC4","normalized":true}),
            34962,
        );
        let len = batch.indices.len();
        let indices = if count <= u16::MAX as usize {
            self.add(
                batch
                    .indices
                    .into_iter()
                    .flat_map(|i| (i as u16).to_le_bytes()),
                json!({"componentType":5123,"count":len,"type":"SCALAR"}),
                34963,
            )
        } else {
            self.add(
                batch.indices.into_iter().flat_map(u32::to_le_bytes),
                json!({"componentType":5125,"count":len,"type":"SCALAR"}),
                34963,
            )
        };
        json!({"attributes":{"POSITION":pos,"NORMAL":normal,"COLOR_0":color},"indices":indices,"material":material})
    }
}

pub(crate) fn write(
    parts: &[Part],
    joints: &BTreeMap<String, [f64; 3]>,
    out: &mut impl Write,
) -> Result<()> {
    validate(parts)?;
    if parts.is_empty() {
        return Err("empty scene".into());
    }
    let mut templates = HashMap::new();
    let mut groups = Groups::new();
    let mut materials = IndexMap::new();
    for part in parts {
        let (name, _) = part.name.split_once("__").ok_or("missing joint prefix")?;
        let pivot = joints
            .get(name)
            .ok_or_else(|| format!("unknown joint: {name}"))?;
        if let std::collections::hash_map::Entry::Vacant(e) = templates.entry(part.shape) {
            e.insert(template(part.shape.name(), false, true)?);
        }
        let m = &part.material;
        let key = (m.metallic.to_bits(), m.roughness.to_bits());
        let entry = materials.entry(key);
        let slot = entry.index();
        entry.or_insert_with(|| {
            json!({"pbrMetallicRoughness":{
                "metallicFactor":m.metallic,"roughnessFactor":m.roughness
            }})
        });
        groups
            .entry(name)
            .or_default()
            .entry(slot)
            .or_default()
            .append(&templates[&part.shape], part, *pivot)?;
    }
    finish(groups, joints, materials.into_values().collect(), out)
}

fn finish(
    mut groups: Groups<'_>,
    joints: &BTreeMap<String, [f64; 3]>,
    materials: Vec<Value>,
    out: &mut impl Write,
) -> Result<()> {
    let mut buffer = Buffer::default();
    let mut nodes = Vec::new();
    let mut meshes = Vec::new();
    for (name, pivot) in joints {
        if name.trim().is_empty() || !pivot.iter().all(|v| (*v as f32).is_finite()) {
            return Err(format!("invalid joint: {name}").into());
        }
        let batches = groups
            .remove(name.as_str())
            .ok_or_else(|| format!("empty joint: {name}"))?;
        let primitives: Vec<_> = batches
            .into_iter()
            .map(|(slot, batch)| buffer.primitive(batch, slot))
            .collect();
        nodes.push(json!({"name":name,"translation":pivot,"mesh":meshes.len()}));
        meshes.push(json!({"name":name,"primitives":primitives}));
    }
    let doc = json!({"asset":{"version":"2.0","generator":"Arachne Pigment"},"scene":0,
        "scenes":[{"nodes":(0..nodes.len()).collect::<Vec<_>>()}],"nodes":nodes,"meshes":meshes,
        "materials":materials,"accessors":buffer.accessors,
        "bufferViews":buffer.views,"buffers":[{"byteLength":buffer.bytes.len()}]});
    write_glb_stream(out, &serde_json::to_vec(&doc)?, &buffer.bytes)?;
    Ok(())
}
