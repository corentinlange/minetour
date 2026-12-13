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
    /// `sheet` is where `SHEET` lies. The parts hang from the waist (head,
    /// body, arms) or the root (the waist, legs), as `bones` turns them.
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
        let joint = |bone: Bone, parent: Bone| {
            let mut pose = bones[bone as usize];
            // The head keeps looking where it did when the waist turns.
            if bone == Bone::Head {
                let waist = bones[Bone::Torso as usize].rotation;
                pose.rotation = std::array::from_fn(|i| pose.rotation[i] - waist[i]);
            }
            let at = rest(bone, slim);
            let from = rest(parent, slim);
            let [x, y, z] = std::array::from_fn(|i| at[i] + pose.offset[i] - from[i]);
            let [xr, yr, zr] = pose.rotation;
            PartPose::offset_and_rotation(x, y, z, xr, yr, zr)
        };
        let mut upper = Vec::new();
        let mut lower = Vec::new();
        for (i, bone) in Bone::PARTS.into_iter().enumerate() {
            if !drawn[i] {
                continue;
            }
            let limb = &limbs[i];
            let layers = if outer[i] { 2 } else { 1 };
            let bend = bones[bone as usize].bend;
            let polygons = limb.polygons[..layers]
                .iter()
                .flatten()
                .map(|p| {
                    let mut p = *p;
                    for v in &mut p.vertices {
                        bent(v, limb.joint, bend);
                        retexture(v, skin, sheet);
                    }
                    p
                })
                .collect();
            let legs = matches!(bone, Bone::RightLeg | Bone::LeftLeg);
            let parent = if legs { Bone::Root } else { Bone::Torso };
            let part = ModelPart::new(polygons, Vec::new(), joint(bone, parent));
            let name = format!("{bone:?}");
            if legs { &mut lower } else { &mut upper }.push((name, part));
        }
        let waist = ModelPart::new(Vec::new(), upper, joint(Bone::Torso, Bone::Root));
        lower.push(("Torso".to_owned(), waist));
        let root = ModelPart::new(Vec::new(), lower, joint(Bone::Root, Bone::Head));
        ModelPart::new(Vec::new(), vec![("Root".to_owned(), root)], PartPose::ZERO)
    }
}

/// A part's box and its outer layer's, as the game's player model has them.
fn limb(bone: Bone, slim: bool) -> Limb {
    let arm = if slim { 3.0 } else { 4.0 };
    let (base, outer, origin, size, grow) = match bone {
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
    };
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
fn bent(v: &mut ModelVertex, [jy, jz]: [f32; 2], bend: f32) {
    let angle = if v.pos[1] > jy + 1e-3 {
        bend
    } else if v.pos[1] > jy - 1e-3 {
        bend / 2.0
    } else {
        return;
    };
    let (sin, cos) = angle.sin_cos();
    let (y, z) = (v.pos[1] - jy, v.pos[2] - jz);
    v.pos[1] = jy + y * cos - z * sin;
    v.pos[2] = jz + y * sin + z * cos;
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
        let model = Model::new();
        let skin = region(0.0, 0.0, 1.0);
        let mut moved = bones;
        moved[Bone::Torso as usize].rotation[0] = 0.5;
        let root = model.posed(&moved, [true; 6], [true; 6], false, skin, skin);
        let (_, root) = root.children().next().unwrap();
        let waist = root.children().find(|(n, _)| *n == "Torso").unwrap().1;
        // The waist hangs at the hips, 12 texels over the feet.
        assert_eq!((waist.y, waist.x_rot), (-12.0, 0.5));
        let arm = waist.children().find(|(n, _)| *n == "RightArm").unwrap().1;
        assert_eq!([arm.x, arm.y], [-5.0, -10.0]);
    }
}
