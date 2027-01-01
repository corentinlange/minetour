//! The parts of a player the animations move, drawn by the mod with the
//! player's own skin in place of the game's (hidden in `render_player_pre`).
//!
//! Arms and legs bend at the middle: each side face is cut in two at the
//! joint, the lower half turns by the bend and the cut by half of it, so the
//! limb stays closed, as bendy-lib does.
//!
//! The draw helpers take an atlas sprite by name and texture coordinates
//! within it, and another player's skin has no name a mod can know, only its
//! place in the atlas (`player_skin`). So the faces are drawn with a sprite
//! that is always there (`SHEET`), their coordinates moved to fall on the
//! skin's place: the draw doesn't clamp them.
use crate::pose::{Bone, BonePose, rest};
use mod_api::{
    AtlasRegion, CubeDeformation, CubeListBuilder, HumanoidPart, LayerDefinition, MeshDefinition,
    ModelPart, ModelPolygon, ModelVertex, PartPose, PosedParts,
};

pub const SHEET: &str = "entity/player/wide/steve";

struct Limb {
    /// The part's box, then its outer layer's (hat, jacket, sleeve, trousers).
    polygons: [Vec<ModelPolygon>; 2],
    /// The joint's height and depth, where a bend turns the lower half.
    joint: [f32; 2],
}

pub struct Model {
    wide: Vec<Limb>,
    slim: Vec<Limb>,
}

impl Model {
    pub fn new() -> Self {
        Self {
            wide: Bone::PARTS.iter().map(|b| limb(*b, false)).collect(),
            slim: Bone::PARTS.iter().map(|b| limb(*b, true)).collect(),
        }
    }

    /// The parts of `drawn` posed by `bones`, the outer layers of `outer`
    /// with them, textured from `skin`, ready for `model_part(.., SHEET, ..)`;
    /// `sheet` is where `SHEET` lies.
    pub fn posed(
        &self,
        bones: &[BonePose; 8],
        drawn: [bool; 6],
        outer: [bool; 6],
        slim: bool,
        skin: AtlasRegion,
        sheet: AtlasRegion,
    ) -> ModelPart {
        let limbs = if slim { &self.slim } else { &self.wide };
        let poses = part_poses(bones, slim);
        let mut parts = Vec::new();
        for (i, bone) in Bone::PARTS.into_iter().enumerate() {
            if !drawn[i] {
                continue;
            }
            let limb = &limbs[i];
            let layers = if outer[i] { 2 } else { 1 };
            let faces = limb.polygons[..layers].iter().flatten();
            let mut polygons = bent_faces(faces, limb.joint, bones[bone as usize].bend);
            for v in polygons.iter_mut().flat_map(|p| &mut p.vertices) {
                retexture(v, skin, sheet);
            }
            let part = ModelPart::new(polygons, Vec::new(), poses[i]);
            parts.push((NAMES[i].to_owned(), part));
        }
        ModelPart::new(Vec::new(), parts, PartPose::ZERO)
    }
}

/// An armour piece's faces on each of the six parts, in `Bone::PARTS`' order:
/// the game's own model of it, its sleeves and legs cut where the limbs bend.
pub struct Armor([Vec<ModelPolygon>; 6]);

impl Armor {
    pub fn new(model: &ModelPart) -> Self {
        Self(std::array::from_fn(|i| {
            let mut faces = Vec::new();
            if let Some(part) = model.get_child(NAMES[i]) {
                gather(part, &mut faces);
            }
            match part_box(Bone::PARTS[i], false).2 {
                Some([y, _]) => faces.into_iter().flat_map(|p| split(p, y)).collect(),
                None => faces,
            }
        }))
    }

    /// The piece on a person posed by `bones`, its sleeves and legs bending
    /// with theirs.
    pub fn posed(&self, bones: &[BonePose; 8], slim: bool) -> ModelPart {
        let poses = part_poses(bones, slim);
        let worn = (0..6).filter(|i| !self.0[*i].is_empty());
        let parts = worn.map(|i| {
            let bone = Bone::PARTS[i];
            let polygons = match part_box(bone, slim).2 {
                Some(joint) => bent_faces(&self.0[i], joint, bones[bone as usize].bend),
                None => self.0[i].clone(),
            };
            let part = ModelPart::new(polygons, Vec::new(), poses[i]);
            (NAMES[i].to_owned(), part)
        });
        ModelPart::new(Vec::new(), parts.collect(), PartPose::ZERO)
    }
}

/// The faces of `part` and of the parts on it (a helmet's outer layer), which
/// armour has at the same place.
fn gather(part: &ModelPart, out: &mut Vec<ModelPolygon>) {
    out.extend(&part.polygons);
    for (_, child) in part.children() {
        gather(child, out);
    }
}

fn bent_faces<'a>(
    faces: impl IntoIterator<Item = &'a ModelPolygon>,
    joint: [f32; 2],
    bend: f32,
) -> Vec<ModelPolygon> {
    let mut faces: Vec<ModelPolygon> = faces.into_iter().copied().collect();
    for v in faces.iter_mut().flat_map(|p| &mut p.vertices) {
        bent(v, joint, bend);
    }
    faces
}

/// The parts' names, as the game's player model has them.
pub const NAMES: [&str; 6] = [
    "head",
    "body",
    "right_arm",
    "left_arm",
    "right_leg",
    "left_leg",
];

type Matrix = [[f32; 3]; 3];

/// `ModelPart`'s turn: about z, then y, then x.
fn turn([x, y, z]: [f32; 3]) -> Matrix {
    let (sx, cx) = x.sin_cos();
    let (sy, cy) = y.sin_cos();
    let (sz, cz) = z.sin_cos();
    let rx = [[1.0, 0.0, 0.0], [0.0, cx, -sx], [0.0, sx, cx]];
    let ry = [[cy, 0.0, sy], [0.0, 1.0, 0.0], [-sy, 0.0, cy]];
    let rz = [[cz, -sz, 0.0], [sz, cz, 0.0], [0.0, 0.0, 1.0]];
    mul(rz, mul(ry, rx))
}

fn mul(a: Matrix, b: Matrix) -> Matrix {
    std::array::from_fn(|i| std::array::from_fn(|j| (0..3).map(|k| a[i][k] * b[k][j]).sum()))
}

fn apply(m: Matrix, v: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|i| (0..3).map(|k| m[i][k] * v[k]).sum())
}

/// The angles `turn` takes to give `m`.
fn angles(m: Matrix) -> [f32; 3] {
    let y = asin(-m[2][0]);
    if y.cos() > 1e-4 {
        [atan2(m[2][1], m[2][2]), y, atan2(m[1][0], m[0][0])]
    } else {
        [0.0, y, atan2(-m[0][1], m[1][1])]
    }
}

// In f64: the f32 asinf and atan2f of a recent glibc (2.43) won't load on the
// server's Debian 13 (2.41).
fn asin(x: f32) -> f32 {
    f64::from(x.clamp(-1.0, 1.0)).asin() as f32
}

fn atan2(y: f32, x: f32) -> f32 {
    f64::from(y).atan2(f64::from(x)) as f32
}

/// Each part's pose in the model, in `Bone::PARTS`' order, the waist's and
/// the root's turns folded in: legs hang from the root, the rest from the
/// waist, and the head keeps looking where it did when the waist turns.
pub fn part_poses(bones: &[BonePose; 8], slim: bool) -> [PartPose; 6] {
    let place = |bone: Bone| {
        let at = rest(bone, slim);
        std::array::from_fn(|i| at[i] + bones[bone as usize].offset[i])
    };
    let joint = |at: [f32; 3], turned: Matrix, bone: Bone, from: [f32; 3]| {
        let local: [f32; 3] = std::array::from_fn(|i| place(bone)[i] - from[i]);
        let moved = apply(turned, local);
        std::array::from_fn::<f32, 3, _>(|i| at[i] + moved[i])
    };
    let root = bones[Bone::Root as usize];
    let root_at = place(Bone::Root);
    let root_turn = turn(root.rotation);
    let waist_at = joint(root_at, root_turn, Bone::Torso, rest(Bone::Root, slim));
    let waist_turn = mul(root_turn, turn(bones[Bone::Torso as usize].rotation));
    Bone::PARTS.map(|bone| {
        let own = turn(bones[bone as usize].rotation);
        let (at, turned) = match bone {
            Bone::RightLeg | Bone::LeftLeg => (
                joint(root_at, root_turn, bone, rest(Bone::Root, slim)),
                mul(root_turn, own),
            ),
            Bone::Head => (
                joint(waist_at, waist_turn, bone, rest(Bone::Torso, slim)),
                mul(root_turn, own),
            ),
            _ => (
                joint(waist_at, waist_turn, bone, rest(Bone::Torso, slim)),
                mul(waist_turn, own),
            ),
        };
        let [xr, yr, zr] = angles(turned);
        PartPose::offset_and_rotation(at[0], at[1], at[2], xr, yr, zr)
    })
}

/// Where a part's texture and its outer layer's start, its box from its
/// pivot (corner, size, in texels) and how much the outer layer grows, as
/// the game's player model has them.
type Shape = ([i32; 2], [i32; 2], [f32; 3], [f32; 3], f32);

fn shape(bone: Bone, slim: bool) -> Shape {
    let arm = if slim { 3.0 } else { 4.0 };
    match bone {
        Bone::Head => ([0, 0], [32, 0], [-4.0, -8.0, -4.0], [8.0, 8.0, 8.0], 0.5),
        Bone::Body => (
            [16, 16],
            [16, 32],
            [-4.0, 0.0, -2.0],
            [8.0, 12.0, 4.0],
            0.25,
        ),
        Bone::RightArm => (
            [40, 16],
            [40, 32],
            [1.0 - arm, -2.0, -2.0],
            [arm, 12.0, 4.0],
            0.25,
        ),
        Bone::LeftArm => (
            [32, 48],
            [48, 48],
            [-1.0, -2.0, -2.0],
            [arm, 12.0, 4.0],
            0.25,
        ),
        Bone::RightLeg => ([0, 16], [0, 32], [-2.0, 0.0, -2.0], [4.0, 12.0, 4.0], 0.25),
        Bone::LeftLeg => ([16, 48], [0, 48], [-2.0, 0.0, -2.0], [4.0, 12.0, 4.0], 0.25),
        Bone::Torso | Bone::Root => unreachable!("not a part"),
    }
}

/// A part's box from its pivot (corner, size), and the height and depth of
/// the joint an arm or a leg bends at (none for the head and body).
pub fn part_box(bone: Bone, slim: bool) -> ([f32; 3], [f32; 3], Option<[f32; 2]>) {
    let (_, _, origin, size, _) = shape(bone, slim);
    let bends = !matches!(bone, Bone::Head | Bone::Body);
    let joint = [origin[1] + size[1] / 2.0, origin[2] + size[2] / 2.0];
    (origin, size, bends.then_some(joint))
}

/// A part's box and its outer layer's, as the game's player model has them.
fn limb(bone: Bone, slim: bool) -> Limb {
    let (base, outer, origin, size, grow) = shape(bone, slim);
    let joint = [origin[1] + size[1] / 2.0, origin[2] + size[2] / 2.0];
    let layer = |tex: [i32; 2], grow: f32| {
        let mut mesh = MeshDefinition::new();
        let root = mesh.root();
        let cubes = CubeListBuilder::create()
            .tex_offs(tex[0], tex[1])
            .add_box_with(origin, size, CubeDeformation::new(grow));
        mesh.add_or_replace_child(root, "box", cubes, PartPose::ZERO);
        let baked = LayerDefinition::create(mesh, 64, 64).bake_root();
        let polygons = baked
            .children()
            .flat_map(|(_, p)| p.polygons.iter().copied());
        match bone {
            Bone::Head | Bone::Body => polygons.collect(),
            _ => polygons.flat_map(|p| split(p, joint[0])).collect(),
        }
    };
    Limb {
        polygons: [layer(base, 0.0), layer(outer, grow)],
        joint,
    }
}

/// A face crossing height `y` cut in two there.
fn split(p: ModelPolygon, y: f32) -> Vec<ModelPolygon> {
    let above = p.vertices.iter().filter(|v| v.pos[1] < y).count();
    if above == 0 || above == 4 {
        return vec![p];
    }
    // Each corner's partner is the one straight above or below it.
    let cut = |v: ModelVertex| {
        let other = p
            .vertices
            .iter()
            .filter(|o| (o.pos[1] < y) != (v.pos[1] < y))
            .min_by(|a, b| flat(a, &v).total_cmp(&flat(b, &v)))
            .copied()
            .unwrap_or(v);
        let t = (y - v.pos[1]) / (other.pos[1] - v.pos[1]);
        let pos = std::array::from_fn(|i| v.pos[i] + (other.pos[i] - v.pos[i]) * t);
        ModelVertex::new(pos, v.u + (other.u - v.u) * t, v.v + (other.v - v.v) * t)
    };
    let upper = p.vertices.map(|v| if v.pos[1] < y { v } else { cut(v) });
    let lower = p.vertices.map(|v| if v.pos[1] < y { cut(v) } else { v });
    vec![
        ModelPolygon::new(upper, p.normal),
        ModelPolygon::new(lower, p.normal),
    ]
}

fn flat(a: &ModelVertex, b: &ModelVertex) -> f32 {
    (a.pos[0] - b.pos[0]).abs() + (a.pos[2] - b.pos[2]).abs()
}

/// Turns a corner below the joint by `bend` about x, one on it by half.
fn bent(v: &mut ModelVertex, joint: [f32; 2], bend: f32) {
    v.pos = bent_point(v.pos, joint, bend);
}

/// Where a corner of a limb's box goes, bent: below the joint turned by
/// `bend` about x, on it by half.
pub fn bent_point(p: [f32; 3], [jy, jz]: [f32; 2], bend: f32) -> [f32; 3] {
    let angle = if p[1] > jy + 1e-3 {
        bend
    } else if p[1] > jy - 1e-3 {
        bend / 2.0
    } else {
        return p;
    };
    let (sin, cos) = angle.sin_cos();
    let (y, z) = (p[1] - jy, p[2] - jz);
    [p[0], jy + y * cos - z * sin, jz + y * sin + z * cos]
}

fn retexture(v: &mut ModelVertex, skin: AtlasRegion, sheet: AtlasRegion) {
    let [su0, sv0, su1, sv1] = skin.uv;
    let [u0, v0, u1, v1] = sheet.uv;
    v.u = (su0 + v.u * (su1 - su0) - u0) / (u1 - u0);
    v.v = (sv0 + v.v * (sv1 - sv0) - v0) / (v1 - v0);
}

/// The game's part for `bone`, and its outer layer.
pub fn parts(bone: Bone) -> [HumanoidPart; 2] {
    use HumanoidPart as P;
    match bone {
        Bone::Head => [P::Head, P::Hat],
        Bone::Body => [P::Body, P::Jacket],
        Bone::RightArm => [P::RightArm, P::RightSleeve],
        Bone::LeftArm => [P::LeftArm, P::LeftSleeve],
        Bone::RightLeg => [P::RightLeg, P::RightPants],
        Bone::LeftLeg => [P::LeftLeg, P::LeftPants],
        Bone::Torso | Bone::Root => unreachable!("not a part"),
    }
}

/// Where the game posed the bones this frame (the waist and root unmoved),
/// or where they stand at rest without `parts`.
pub fn vanilla(parts: Option<&PosedParts>, slim: bool) -> [BonePose; 8] {
    let mut out = [BonePose::default(); 8];
    for bone in Bone::PARTS {
        let Some(posed) = parts.and_then(|p| p.get(parts_of(bone))) else {
            continue;
        };
        let p = posed.pose;
        let at = rest(bone, slim);
        out[bone as usize] = BonePose {
            rotation: [p.x_rot, p.y_rot, p.z_rot],
            offset: [p.x - at[0], p.y - at[1], p.z - at[2]],
            bend: 0.0,
        };
    }
    out
}

fn parts_of(bone: Bone) -> HumanoidPart {
    parts(bone)[0]
}

/// Whether the game draws `bone`'s outer layer (the player's Skin
/// Customization).
pub fn outer(parts: Option<&PosedParts>, bone: Bone) -> bool {
    parts
        .and_then(|p| p.get(self::parts(bone)[1]))
        .is_none_or(|p| p.visible)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn region(u0: f32, v0: f32, size: f32) -> AtlasRegion {
        AtlasRegion::new([u0, v0, u0 + size, v0 + size], [64, 64])
    }

    #[test]
    fn limbs_are_cut_at_the_joint_and_heads_are_not() {
        let model = Model::new();
        let head = &model.wide[Bone::Head as usize];
        // A box of six faces.
        assert_eq!(head.polygons[0].len(), 6);
        let leg = &model.wide[Bone::RightLeg as usize];
        // Its four sides each cut in two.
        assert_eq!(leg.polygons[1].len(), 2 + 4 * 2);
        assert_eq!(leg.joint, [6.0, 0.0]);
        for p in leg.polygons.iter().flatten() {
            let above = p.vertices.iter().any(|v| v.pos[1] < 6.0 - 1e-3);
            let below = p.vertices.iter().any(|v| v.pos[1] > 6.0 + 1e-3);
            assert!(!(above && below));
        }
    }

    #[test]
    fn armour_bends_around_the_limb_it_covers() {
        let (from, size, _) = part_box(Bone::RightLeg, false);
        let mut mesh = MeshDefinition::new();
        let boot = CubeListBuilder::create().add_box_with(from, size, CubeDeformation::new(0.9));
        mesh.add_or_replace_child(mesh.root(), "right_leg", boot, PartPose::ZERO);
        let boots = Armor::new(&LayerDefinition::create(mesh, 64, 32).bake_root());
        let mut bones = [BonePose::default(); 8];
        bones[Bone::RightLeg as usize].bend = 1.0;
        let skin = region(0.0, 0.0, 1.0);
        let leg = Model::new().posed(&bones, [true; 6], [false; 6], false, skin, skin);
        let leg = leg.get_child("right_leg").unwrap();
        let worn = boots.posed(&bones, false);
        assert_eq!(worn.children().count(), 1);
        let worn = worn.get_child("right_leg").unwrap();
        assert_eq!(worn.y, leg.y);
        assert_eq!(worn.polygons.len(), leg.polygons.len());
        // Each corner of the boot stands just off the leg's own.
        for (b, l) in worn.polygons.iter().zip(&leg.polygons) {
            for (b, l) in b.vertices.iter().zip(&l.vertices) {
                let off: f32 = (0..3).map(|i| (b.pos[i] - l.pos[i]).powi(2)).sum();
                assert!(off.sqrt() > 0.8 && off.sqrt() < 1.6, "{}", off.sqrt());
            }
        }
    }

    #[test]
    fn a_cut_keeps_the_texture_continuous() {
        let model = Model::new();
        let leg = &model.wide[Bone::RightLeg as usize];
        // The base box's front: u 4..8, v 20..32 on the 64-pixel skin.
        let front: Vec<_> = leg.polygons[0]
            .iter()
            .filter(|p| p.vertices.iter().all(|v| v.pos[2] == -2.0))
            .collect();
        assert_eq!(front.len(), 2);
        let vs: Vec<f32> = front
            .iter()
            .flat_map(|p| p.vertices.iter().map(|v| v.v * 64.0))
            .collect();
        assert!(vs.iter().any(|v| (v - 26.0).abs() < 1e-3), "{vs:?}");
    }

    #[test]
    fn a_bend_moves_the_lower_half_only() {
        let joint = [6.0, 0.0];
        let mut foot = ModelVertex::new([0.0, 12.0, 0.0], 0.0, 0.0);
        bent(&mut foot, joint, std::f32::consts::FRAC_PI_2);
        assert!((foot.pos[1] - 6.0).abs() < 1e-4 && (foot.pos[2] - 6.0).abs() < 1e-4);
        let mut hip = ModelVertex::new([0.0, 0.0, 0.0], 0.0, 0.0);
        bent(&mut hip, joint, 1.0);
        assert_eq!(hip.pos, [0.0, 0.0, 0.0]);
    }

    #[test]
    fn coordinates_are_moved_onto_the_skin() {
        let mut v = ModelVertex::new([0.0; 3], 0.5, 0.25);
        retexture(&mut v, region(0.5, 0.5, 0.25), region(0.0, 0.0, 0.125));
        // On the atlas: 0.5 + 0.5 * 0.25 = 0.625, the sheet's 5 widths along.
        assert!((v.u - 5.0).abs() < 1e-5 && (v.v - 4.5).abs() < 1e-5);
    }

    #[test]
    fn the_game_pose_is_read_from_rest() {
        let bones = vanilla(None, false);
        assert_eq!(bones[Bone::RightArm as usize], BonePose::default());
        let poses = part_poses(&bones, false);
        assert_eq!([poses[2].x, poses[2].y, poses[2].z], [-5.0, 2.0, 0.0]);
        assert_eq!(poses[4].y, 12.0);
    }

    #[test]
    fn the_waist_carries_the_arms_and_not_the_look() {
        let mut bones = [BonePose::default(); 8];
        bones[Bone::Torso as usize].rotation[0] = 0.5;
        bones[Bone::Head as usize].rotation = [0.2, 0.3, 0.0];
        let poses = part_poses(&bones, false);
        let arm = poses[2];
        // Ten texels over the hips, leaning forward (-z) with the waist.
        assert!((arm.y - (12.0 - 10.0 * 0.5f32.cos())).abs() < 1e-4);
        assert!((arm.z + 10.0 * 0.5f32.sin()).abs() < 1e-4);
        assert!((arm.x_rot - 0.5).abs() < 1e-5);
        let head = poses[0];
        assert!((head.x_rot - 0.2).abs() < 1e-5 && (head.y_rot - 0.3).abs() < 1e-5);
        assert!(head.z < -5.0);
    }

    #[test]
    fn angles_come_back_from_a_turn() {
        for a in [[0.3, -0.4, 0.5], [-1.2, 0.9, 2.0], [0.0, 0.0, -3.0]] {
            let back = angles(turn(a));
            let again = turn(back);
            let want = turn(a);
            for i in 0..3 {
                for j in 0..3 {
                    assert!((again[i][j] - want[i][j]).abs() < 1e-4, "{a:?} {back:?}");
                }
            }
        }
    }

    #[test]
    fn a_root_turn_turns_every_part() {
        let mut bones = [BonePose::default(); 8];
        bones[Bone::Root as usize].rotation[1] = std::f32::consts::PI;
        let poses = part_poses(&bones, false);
        // The right arm comes round to the left.
        assert!((poses[2].x - 5.0).abs() < 1e-4);
    }
}
