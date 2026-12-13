//! The vehicles' parts as block models (`assets/vehicles/models/vehicle/`),
//! made from `shapes`: `far.rs` draws them where the game leaves a vehicle
//! out. The files are made by the tests: `models_match_the_shapes` checks
//! them, and writes them again with `VEHICLES_WRITE_MODELS=1`.
//!
//! A model is in the vehicle's frame (x to its left, y up, z forward), at
//! half size so that a minibus fits in a model's -16 to 32, its origin (or
//! the part's: a door's hinge, a wheel's centre) at 8 8 8.
use crate::kind::Kind;
#[cfg(test)]
use crate::shapes::Cuboid;
use crate::shapes::Shape;
#[cfg(test)]
use mod_api::Direction;

/// Model sixteenths per texel of the vehicle.
pub const SCALE: f32 = 0.5;
/// Where the origin is in the model, in sixteenths.
pub const CENTRE: f32 = 8.0;

/// A part of a vehicle drawn on its own: they move, light up or take the
/// paint differently.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Part {
    Paint,
    Trim,
    HeadLights,
    TailLights,
    Door(usize),
    Wheel,
    Steering,
}

impl Part {
    pub fn all(shape: &Shape) -> Vec<Part> {
        let mut parts = vec![Part::Paint, Part::Trim, Part::HeadLights, Part::TailLights];
        parts.extend((0..shape.doors.len()).map(Part::Door));
        parts.extend([Part::Wheel, Part::Steering]);
        parts
    }

    /// Its model's id, `vehicles:vehicle/<name>`.
    pub fn id(self, kind: Kind) -> String {
        format!("vehicles:vehicle/{}", self.name(kind))
    }

    fn name(self, kind: Kind) -> String {
        let vehicle = kind.spec().id.trim_start_matches("vehicles:");
        let part = match self {
            Part::Paint => "paint".to_owned(),
            Part::Trim => "trim".to_owned(),
            Part::HeadLights => "head_lights".to_owned(),
            Part::TailLights => "tail_lights".to_owned(),
            Part::Door(i) => format!("door_{i}"),
            Part::Wheel => "wheel".to_owned(),
            Part::Steering => "steering".to_owned(),
        };
        format!("{vehicle}_{part}")
    }

    #[cfg(test)]
    fn cuboids(self, shape: &'static Shape) -> Vec<&'static Cuboid> {
        match self {
            Part::Paint => shape.paint.iter().collect(),
            Part::Trim => shape.trim.iter().collect(),
            Part::HeadLights => shape.head_lights.iter().collect(),
            Part::TailLights => shape.tail_lights.iter().collect(),
            Part::Door(i) => shape.doors[i].parts.iter().collect(),
            Part::Wheel => vec![&shape.wheel],
            Part::Steering => vec![&shape.steering],
        }
    }

    /// Whether the copy's colour tints it: the paint, and the tail lights
    /// dimmed while the head lights are on.
    #[cfg(test)]
    fn tinted(self) -> bool {
        matches!(self, Part::Paint | Part::Door(_) | Part::TailLights)
    }
}

/// The model file of `part`.
#[cfg(test)]
pub fn json(kind: Kind, part: Part) -> String {
    let shape = kind.spec().shape;
    let elements: Vec<String> = part
        .cuboids(shape)
        .into_iter()
        .map(|c| element(c, shape.texture_size, part.tinted()))
        .collect();
    format!(
        "{{\n  \"textures\": {{ \"t\": \"{t}\", \"particle\": \"{t}\" }},\n  \"elements\": [\n{}\n  ]\n}}\n",
        elements.join(",\n"),
        t = shape.texture,
    )
}

/// A point of the model part's frame (texels, y down, z backwards) in the
/// model's.
#[cfg(test)]
fn to_model([x, y, z]: [f32; 3]) -> [f32; 3] {
    [x, -y, -z].map(|c| c * SCALE + CENTRE)
}

/// The face of the block model a face of the model part becomes: turned
/// half round about x, up is down and backwards is forwards.
#[cfg(test)]
fn turned(face: Direction) -> Direction {
    match face {
        Direction::Down => Direction::Up,
        Direction::Up => Direction::Down,
        Direction::North => Direction::South,
        Direction::South => Direction::North,
        other => other,
    }
}

#[cfg(test)]
fn face_name(face: Direction) -> &'static str {
    match face {
        Direction::Down => "down",
        Direction::Up => "up",
        Direction::North => "north",
        Direction::South => "south",
        Direction::West => "west",
        Direction::East => "east",
    }
}

/// The corners of a block model's face, in the order its UVs go to them:
/// the first gets the UV's first corner, the third its second.
#[cfg(test)]
fn block_corners(from: [f32; 3], to: [f32; 3], face: Direction) -> [[f32; 3]; 4] {
    let picks = match face {
        Direction::Down => [[0, 0, 1], [0, 0, 0], [1, 0, 0], [1, 0, 1]],
        Direction::Up => [[0, 1, 0], [0, 1, 1], [1, 1, 1], [1, 1, 0]],
        Direction::North => [[1, 1, 0], [1, 0, 0], [0, 0, 0], [0, 1, 0]],
        Direction::South => [[0, 1, 1], [0, 0, 1], [1, 0, 1], [1, 1, 1]],
        Direction::West => [[0, 1, 0], [0, 0, 0], [0, 0, 1], [0, 1, 1]],
        Direction::East => [[1, 1, 1], [1, 0, 1], [1, 0, 0], [1, 1, 0]],
    };
    picks.map(|p| std::array::from_fn(|i| if p[i] == 0 { from[i] } else { to[i] }))
}

/// A corner of a face, and its texel.
#[cfg(test)]
type Corner = ([f32; 3], [f32; 2]);

/// A model part's box, faces and texture as the game lays them out
/// (`ModelPart.Cube`): each face's corners with their texels.
#[cfg(test)]
fn box_faces(c: &Cuboid) -> Vec<(Direction, [Corner; 4])> {
    let [x0, y0, z0] = c.origin;
    let [w, h, d] = c.size;
    let (x1, y1, z1) = (x0 + w, y0 + h, z0 + d);
    let corner = [
        [x0, y0, z0],
        [x1, y0, z0],
        [x1, y1, z0],
        [x0, y1, z0],
        [x0, y0, z1],
        [x1, y0, z1],
        [x1, y1, z1],
        [x0, y1, z1],
    ];
    let [u, v] = c.uv.map(|t| t as f32);
    let (u1, u2, u3) = (u + d, u + d + w, u + d + w + w);
    let (u4, u5) = (u + d + w + d, u + d + w + d + w);
    let (v1, v2) = (v + d, v + d + h);
    let faces = [
        (Direction::Down, [5, 4, 0, 1], [u1, v, u2, v1]),
        (Direction::Up, [2, 3, 7, 6], [u2, v1, u3, v]),
        (Direction::West, [0, 4, 7, 3], [u, v1, u1, v2]),
        (Direction::North, [1, 0, 3, 2], [u1, v1, u2, v2]),
        (Direction::East, [5, 1, 2, 6], [u2, v1, u4, v2]),
        (Direction::South, [4, 5, 6, 7], [u4, v1, u5, v2]),
    ];
    faces
        .into_iter()
        .filter(|(face, ..)| c.faces.contains(face))
        .map(|(face, at, [ua, va, ub, vb])| {
            // Right top, left top, left bottom, right bottom.
            let uv = [[ub, va], [ua, va], [ua, vb], [ub, vb]];
            (face, std::array::from_fn(|k| (corner[at[k]], uv[k])))
        })
        .collect()
}

#[cfg(test)]
fn element(c: &Cuboid, texture: [u32; 2], tinted: bool) -> String {
    let [a, b] = [c.origin, std::array::from_fn(|i| c.origin[i] + c.size[i])].map(to_model);
    let from: [f32; 3] = std::array::from_fn(|i| a[i].min(b[i]));
    let to: [f32; 3] = std::array::from_fn(|i| a[i].max(b[i]));
    let texel = [texture[0] as f32, texture[1] as f32].map(|size| 16.0 / size);
    let mut faces = Vec::new();
    for (face, corners) in box_faces(c) {
        let face = turned(face);
        // The texel of the corner of the model part's face at that point.
        let at = |p: [f32; 3]| {
            corners
                .iter()
                .find(|(q, _)| to_model(*q) == p)
                .map(|(_, uv)| *uv)
                .unwrap_or([0.0; 2])
        };
        let ends = block_corners(from, to, face);
        let [u0, v0] = at(ends[0]);
        let [u1, v1] = at(ends[2]);
        let uv = [u0 * texel[0], v0 * texel[1], u1 * texel[0], v1 * texel[1]];
        let tint = if tinted { ", \"tintindex\": 0" } else { "" };
        faces.push(format!(
            "        \"{}\": {{ \"uv\": {}, \"texture\": \"#t\"{tint} }}",
            face_name(face),
            list(&uv),
        ));
    }
    format!(
        "    {{\n      \"from\": {}, \"to\": {},\n      \"faces\": {{\n{}\n      }}\n    }}",
        list(&from),
        list(&to),
        faces.join(",\n"),
    )
}

#[cfg(test)]
fn list(values: &[f32]) -> String {
    let values: Vec<String> = values.iter().map(|v| format!("{}", v + 0.0)).collect();
    format!("[{}]", values.join(", "))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn file(kind: Kind, part: Part) -> PathBuf {
        let id = part.id(kind);
        let name = id.trim_start_matches("vehicles:");
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("assets/vehicles/models")
            .join(format!("{name}.json"))
    }

    #[test]
    fn models_match_the_shapes() {
        let write = std::env::var_os("VEHICLES_WRITE_MODELS").is_some();
        for kind in Kind::ALL {
            for part in Part::all(kind.spec().shape) {
                let (path, json) = (file(kind, part), json(kind, part));
                if write {
                    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                    std::fs::write(&path, &json).unwrap();
                }
                let saved = std::fs::read_to_string(&path).unwrap_or_default();
                assert!(
                    saved == json,
                    "{} is out of date: VEHICLES_WRITE_MODELS=1 cargo test",
                    path.display()
                );
            }
        }
    }

    /// A model's boxes stay within -16 to 32, or the game refuses it.
    #[test]
    fn every_box_fits_in_a_model() {
        for kind in Kind::ALL {
            let shape = kind.spec().shape;
            for part in Part::all(shape) {
                for c in part.cuboids(shape) {
                    let end = std::array::from_fn(|i| c.origin[i] + c.size[i]);
                    for p in [to_model(c.origin), to_model(end)] {
                        assert!(
                            p.iter().all(|v| (-16.0..=32.0).contains(v)),
                            "{part:?} of {kind:?}: {p:?}"
                        );
                    }
                }
            }
        }
    }

    /// Each face of the block model shows the texels the model part's face
    /// shows, the same way round: its other two corners get the texels the
    /// UV gives them.
    #[test]
    fn faces_keep_their_texels() {
        for kind in Kind::ALL {
            let shape = kind.spec().shape;
            for part in Part::all(shape) {
                for c in part.cuboids(shape) {
                    let end = std::array::from_fn(|i| c.origin[i] + c.size[i]);
                    let [a, b] = [c.origin, end].map(to_model);
                    let from = std::array::from_fn(|i| a[i].min(b[i]));
                    let to = std::array::from_fn(|i| a[i].max(b[i]));
                    for (face, corners) in box_faces(c) {
                        let ends = block_corners(from, to, turned(face));
                        let at = |p: [f32; 3]| {
                            let found = corners.iter().find(|(q, _)| to_model(*q) == p);
                            found.map(|(_, uv)| *uv)
                        };
                        let [c0, c1, c2, c3] =
                            ends.map(|p| at(p).expect("each corner of the face is the part's"));
                        let ([u0, v0], [u1, v1]) = (c0, c2);
                        assert_eq!(c1, [u0, v1], "{part:?} {face:?}");
                        assert_eq!(c3, [u1, v0], "{part:?} {face:?}");
                    }
                }
            }
        }
    }
}
