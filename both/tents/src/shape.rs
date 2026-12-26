//! The open tent, as faces: a low dome of arches one behind the other over
//! two mats, a door with its flap rolled aside, guy lines and pegs. In
//! blocks, from the middle of its floor: +z to the back, +y up, +x to the
//! left as one comes in.

type Point = [f32; 3];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sprite {
    Fabric,
    Band,
    Pole,
    Floor,
    Mat,
    Lamp,
}

impl Sprite {
    pub fn id(self) -> &'static str {
        match self {
            Sprite::Fabric => "tents:entity/fabric",
            Sprite::Band => "tents:entity/band",
            Sprite::Pole => "tents:entity/pole",
            Sprite::Floor => "tents:entity/floor",
            Sprite::Mat => "tents:entity/mat",
            Sprite::Lamp => "tents:entity/lamp",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Paint {
    /// The tent's colour.
    Dyed,
    /// The same, seen from inside.
    Lining,
    Plain,
    /// Lit by itself.
    Bright,
}

/// Corners as the game takes them: top left, bottom left, bottom right, top
/// right, seen from the front. `uv` is in texels of a 16 by 16 sprite.
#[derive(Clone, Copy, Debug)]
pub struct Face {
    pub sprite: Sprite,
    pub paint: Paint,
    pub corners: [Point; 4],
    pub uv: [f32; 4],
}

/// One arch: how far back, half its width, its height.
struct Arch {
    z: f32,
    half: f32,
    height: f32,
}

const fn arch(z: f32, half: f32, height: f32) -> Arch {
    Arch { z, half, height }
}

/// From the door to the back.
const ARCHES: [Arch; 6] = [
    arch(-1.0, 0.93, 1.02),
    arch(-0.64, 1.01, 1.27),
    arch(-0.12, 1.03, 1.38),
    arch(0.38, 1.02, 1.24),
    arch(0.76, 0.93, 0.96),
    arch(1.0, 0.8, 0.56),
];
/// The strip between these two arches is the pale band.
const BAND: usize = 2;
/// The arches a pole runs along.
const POLES: [usize; 2] = [1, 4];
const DOOR: Arch = arch(-1.0, 0.76, 0.8);
/// Faces across an arch.
const STEPS: usize = 10;

pub const TOP: f32 = 1.38;

impl Arch {
    /// Its outline, from the left foot over the top to the right one. Its
    /// sides stand straighter than a circle's: there are shoulders to house.
    fn point(&self, step: usize) -> Point {
        let angle = std::f32::consts::PI * step as f32 / STEPS as f32;
        let across = angle.cos();
        let x = across.signum() * across.abs().powf(0.85);
        // `sin` of a half turn is a hair under 0, and that has no power.
        let y = angle.sin().max(0.0).powf(0.7);
        [x * self.half, y * self.height, self.z]
    }

    /// The same arch a little further in (or out).
    fn grown(&self, by: f32) -> Arch {
        arch(self.z, self.half + by, self.height + by)
    }
}

#[derive(Default)]
struct Mesh(Vec<Face>);

impl Mesh {
    fn face(&mut self, sprite: Sprite, paint: Paint, corners: [Point; 4], uv: [f32; 4]) {
        self.0.push(Face {
            sprite,
            paint,
            corners,
            uv,
        });
    }

    /// A box, its texture at a texel a sixteenth of a block.
    fn cuboid(&mut self, sprite: Sprite, paint: Paint, from: Point, to: Point) {
        let [x0, y0, z0] = from;
        let [x1, y1, z1] = to;
        let texels = |length: f32| (length * 16.0).clamp(1.0, 16.0);
        let (w, h, d) = (texels(x1 - x0), texels(y1 - y0), texels(z1 - z0));
        let faces = [
            (
                [[x0, y1, z0], [x0, y1, z1], [x1, y1, z1], [x1, y1, z0]],
                w,
                d,
            ),
            (
                [[x0, y0, z1], [x0, y0, z0], [x1, y0, z0], [x1, y0, z1]],
                w,
                d,
            ),
            (
                [[x1, y1, z0], [x1, y0, z0], [x0, y0, z0], [x0, y1, z0]],
                w,
                h,
            ),
            (
                [[x0, y1, z1], [x0, y0, z1], [x1, y0, z1], [x1, y1, z1]],
                w,
                h,
            ),
            (
                [[x0, y1, z0], [x0, y0, z0], [x0, y0, z1], [x0, y1, z1]],
                d,
                h,
            ),
            (
                [[x1, y1, z1], [x1, y0, z1], [x1, y0, z0], [x1, y1, z0]],
                d,
                h,
            ),
        ];
        for (corners, u, v) in faces {
            self.face(sprite, paint, corners, [0.0, 0.0, u, v]);
        }
    }

    /// The cloth between two arches, seen from outside.
    fn cloth(&mut self, sprite: Sprite, paint: Paint, near: &Arch, far: &Arch, row: usize) {
        for i in 0..STEPS {
            let corners = [
                far.point(i + 1),
                far.point(i),
                near.point(i),
                near.point(i + 1),
            ];
            let u = if row.is_multiple_of(2) { 0.0 } else { 8.0 };
            let v = if i.is_multiple_of(2) { 8.0 } else { 0.0 };
            self.face(sprite, paint, corners, [u, v, u + 8.0, v + 8.0]);
        }
    }

    /// The same from inside.
    fn lining(&mut self, near: &Arch, far: &Arch) {
        for i in 0..STEPS {
            let corners = [
                near.point(i + 1),
                near.point(i),
                far.point(i),
                far.point(i + 1),
            ];
            self.face(Sprite::Fabric, Paint::Lining, corners, [0.0, 0.0, 8.0, 8.0]);
        }
    }

    /// The flat cloth around the door, and its back.
    fn front(&mut self) {
        let edge = &ARCHES[0];
        for i in 0..STEPS {
            let (out0, out1) = (edge.point(i), edge.point(i + 1));
            let (in0, in1) = (DOOR.point(i), DOOR.point(i + 1));
            let uv = [0.0, 0.0, 6.0, 8.0];
            self.face(Sprite::Fabric, Paint::Dyed, [out1, out0, in0, in1], uv);
            let back = [in1, in0, out0, out1].map(|[x, y, z]| [x, y, z + 0.01]);
            self.face(Sprite::Fabric, Paint::Lining, back, uv);
        }
        // The door's edging.
        let (inner, outer) = (DOOR.grown(-0.01), DOOR.grown(0.045));
        for i in 0..STEPS {
            let corners = [
                outer.point(i + 1),
                outer.point(i),
                inner.point(i),
                inner.point(i + 1),
            ];
            let corners = corners.map(|[x, y, z]| [x, y, z - 0.008]);
            self.face(Sprite::Pole, Paint::Plain, corners, [0.0, 0.0, 1.0, 8.0]);
        }
    }

    fn back(&mut self) {
        let edge = &ARCHES[ARCHES.len() - 1];
        for i in 0..STEPS {
            let (left, right) = (edge.point(i + 1), edge.point(i));
            let down = |[x, _, z]: Point| [x, 0.0, z];
            let u = if i.is_multiple_of(2) { 0.0 } else { 3.0 };
            let uv = [u, 0.0, u + 3.0, 9.0];
            let corners = [left, down(left), down(right), right];
            self.face(Sprite::Fabric, Paint::Dyed, corners, uv);
            let inside = [right, down(right), down(left), left];
            let inside = inside.map(|[x, y, z]| [x, y, z - 0.01]);
            self.face(Sprite::Fabric, Paint::Lining, inside, uv);
        }
    }

    /// The sleeve a pole runs in, along an arch.
    fn pole(&mut self, over: &Arch) {
        let out = over.grown(0.02);
        for i in 0..STEPS {
            let at = |step: usize, by: f32| {
                let [x, y, z] = out.point(step);
                [x, y, z + by]
            };
            let corners = [at(i + 1, 0.03), at(i, 0.03), at(i, -0.03), at(i + 1, -0.03)];
            self.face(Sprite::Pole, Paint::Plain, corners, [0.0, 0.0, 1.0, 8.0]);
        }
    }

    /// A cord from the cloth down to a peg.
    fn guy_line(&mut self, from: Point, to: Point) {
        let thick = 0.012;
        let corners = [
            [from[0], from[1] + thick, from[2]],
            [from[0], from[1] - thick, from[2]],
            [to[0], to[1] - thick, to[2]],
            [to[0], to[1] + thick, to[2]],
        ];
        let uv = [4.0, 0.0, 12.0, 1.0];
        self.face(Sprite::Band, Paint::Plain, corners, uv);
        let [a, b, c, d] = corners;
        self.face(Sprite::Band, Paint::Plain, [d, c, b, a], uv);
        let [x, _, z] = to;
        self.cuboid(
            Sprite::Pole,
            Paint::Plain,
            [x - 0.02, 0.0, z - 0.02],
            [x + 0.02, to[1] + 0.04, z + 0.02],
        );
    }
}

/// The whole tent.
pub fn tent() -> Vec<Face> {
    let mut mesh = Mesh::default();
    for (row, pair) in ARCHES.windows(2).enumerate() {
        let (sprite, paint) = if row == BAND {
            (Sprite::Band, Paint::Plain)
        } else {
            (Sprite::Fabric, Paint::Dyed)
        };
        mesh.cloth(sprite, paint, &pair[0], &pair[1], row);
        mesh.lining(&pair[0].grown(-0.02), &pair[1].grown(-0.02));
    }
    mesh.front();
    mesh.back();
    for n in POLES {
        mesh.pole(&ARCHES[n]);
    }

    let (from, to) = ([-0.93, 0.0, -1.06], [0.93, 0.02, 0.7]);
    mesh.cuboid(Sprite::Floor, Paint::Plain, from, to);
    let (from, to) = ([-0.79, 0.0, 0.7], [0.79, 0.02, 0.99]);
    mesh.cuboid(Sprite::Floor, Paint::Plain, from, to);
    for x in [-0.5, 0.5] {
        let (from, to) = ([x - 0.32, 0.02, -0.9], [x + 0.32, 0.12, 0.9]);
        mat(&mut mesh, from, to);
    }

    // The flap, rolled up beside the door and tied twice.
    let (from, to) = ([0.77, 0.03, -1.1], [0.88, 0.62, -1.0]);
    mesh.cuboid(Sprite::Fabric, Paint::Lining, from, to);
    for y in [0.16, 0.44] {
        let (from, to) = ([0.76, y, -1.11], [0.89, y + 0.04, -0.99]);
        mesh.cuboid(Sprite::Band, Paint::Plain, from, to);
    }

    // The lamp, hung from the top.
    let (from, to) = ([-0.01, 1.2, 0.02], [0.01, 1.32, 0.04]);
    mesh.cuboid(Sprite::Pole, Paint::Plain, from, to);
    let (from, to) = ([-0.06, 1.05, -0.03], [0.06, 1.2, 0.09]);
    mesh.cuboid(Sprite::Lamp, Paint::Bright, from, to);

    for side in [-1.0, 1.0] {
        mesh.guy_line([side * 0.95, 0.62, -0.64], [side * 1.2, 0.05, -0.92]);
        mesh.guy_line([side * 0.88, 0.5, 0.76], [side * 1.18, 0.05, 1.02]);
    }
    mesh.0
}

/// A sleeping mat, its pillow at the back.
fn mat(mesh: &mut Mesh, from: Point, to: Point) {
    let [x0, y0, z0] = from;
    let [x1, y1, z1] = to;
    let pillow = z1 - 0.36;
    // In two lengths, for the texture not to stretch.
    let middle = (z0 + pillow) / 2.0;
    mesh.cuboid(Sprite::Mat, Paint::Plain, from, [x1, y1, middle]);
    mesh.cuboid(
        Sprite::Mat,
        Paint::Plain,
        [x0, y0, middle],
        [x1, y1, pillow],
    );
    mesh.cuboid(
        Sprite::Band,
        Paint::Plain,
        [x0, y0, pillow],
        [x1, y1 + 0.02, z1],
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn normal(c: &[Point; 4]) -> Point {
        let sub = |a: Point, b: Point| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
        let (a, b) = (sub(c[2], c[0]), sub(c[3], c[1]));
        [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
    }

    #[test]
    fn it_stays_over_its_blocks() {
        for face in tent() {
            for [x, y, z] in face.corners {
                assert!(x.is_finite() && y.is_finite() && z.is_finite());
                assert!((-0.05..=TOP + 0.03).contains(&y), "{face:?}");
                assert!(x.abs() <= 1.25 && z.abs() <= 1.15, "{face:?}");
            }
            assert!(face.uv.iter().all(|c| (0.0..=16.0).contains(c)), "{face:?}");
        }
    }

    #[test]
    fn the_cloth_faces_out_and_the_lining_in() {
        let middle = [0.0, 0.3, 0.0];
        for face in tent() {
            let out: f32 = match face.paint {
                Paint::Dyed => 1.0,
                Paint::Lining if face.corners[0][2] > -0.9 => -1.0,
                _ => continue,
            };
            let n = normal(&face.corners);
            let from_middle: f32 = (0..3)
                .map(|i| n[i] * (face.corners.iter().map(|c| c[i]).sum::<f32>() / 4.0 - middle[i]))
                .sum();
            assert!(from_middle * out > 0.0, "{face:?}");
        }
    }
}
