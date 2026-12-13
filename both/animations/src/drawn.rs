//! The pose each person was drawn in last, in the world: for another mod to
//! rebuild the parts as they were drawn (a shadow, a reflection).
use crate::model::{bent_point, part_box, part_poses};
use crate::pose::{Bone, BonePose};

/// One of the six parts as drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DrawnPart {
    /// Its box from its pivot, in texels: corner and size (+x the person's
    /// left, +y down, -z its front, as the model's parts).
    pub from: [f32; 3],
    pub size: [f32; 3],
    /// How far the lower half of an arm or a leg is folded about x
    /// (`BonePose::bend`), at `joint` (height and depth from the pivot); 0
    /// for the head and the body.
    pub bend: f32,
    pub joint: [f32; 2],
    /// From the part's frame (texels from its pivot) to the world (blocks):
    /// three rows of a matrix taking `[x, y, z, 1]`. Its turn, its pivot
    /// and where the person stands and faces are all in it.
    pub to_world: [[f64; 4]; 3],
}

impl DrawnPart {
    /// Where a point of the part's box (texels from its pivot, as the box is
    /// before the bend) was drawn in the world. A corner of the box comes
    /// out as the model drew it: below the joint turned by the bend, on it
    /// by half.
    pub fn point(&self, p: [f32; 3]) -> [f64; 3] {
        let p = if self.bend == 0.0 {
            p
        } else {
            bent_point(p, self.joint, self.bend)
        };
        self.to_world.map(|r| {
            r[0] * f64::from(p[0]) + r[1] * f64::from(p[1]) + r[2] * f64::from(p[2]) + r[3]
        })
    }
}

/// A person as drawn: its six parts in `Bone::PARTS`' order (head, body,
/// right arm, left arm, right leg, left leg), and the bones they came from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DrawnPose {
    pub parts: [DrawnPart; 6],
    pub bones: [BonePose; 8],
    pub slim: bool,
}

type Matrix = [[f64; 4]; 3];

fn mul(a: &Matrix, b: &Matrix) -> Matrix {
    std::array::from_fn(|i| {
        std::array::from_fn(|j| {
            let own = if j == 3 { a[i][3] } else { 0.0 };
            (0..3).map(|k| a[i][k] * b[k][j]).sum::<f64>() + own
        })
    })
}

/// The model's frame as `LivingEntityRenderer` places it: standing at `at`,
/// facing `yaw` (degrees, 0 south), `scale` its size, the model turned to
/// face its way, flipped (+y down) and drawn at 15/16, its texels sixteenths.
fn placed(at: [f64; 3], yaw: f32, scale: f32) -> Matrix {
    let (sin, cos) = f64::from(180.0 - yaw).to_radians().sin_cos();
    let s = f64::from(scale) * 0.9375 / 16.0;
    // Turned about y, then scaled by (-s, -s, s), the feet 1.501 blocks down.
    [
        [-cos * s, 0.0, sin * s, at[0]],
        [0.0, -s, 0.0, at[1] + f64::from(scale) * 0.9375 * 1.501],
        [sin * s, 0.0, cos * s, at[2]],
    ]
}

/// The pose of `bones`, drawn standing at `at` facing `yaw`.
pub fn drawn(bones: &[BonePose; 8], slim: bool, at: [f64; 3], yaw: f32, scale: f32) -> DrawnPose {
    let world = placed(at, yaw, scale);
    let poses = part_poses(bones, slim);
    let parts = std::array::from_fn(|i| {
        let bone = Bone::PARTS[i];
        let p = poses[i];
        let (from, size, joint) = part_box(bone, slim);
        let r = turn([p.x_rot, p.y_rot, p.z_rot]);
        let own: Matrix = std::array::from_fn(|k| {
            let at = [p.x, p.y, p.z][k];
            [r[k][0], r[k][1], r[k][2], f64::from(at)]
        });
        DrawnPart {
            from,
            size,
            bend: if joint.is_some() {
                bones[bone as usize].bend
            } else {
                0.0
            },
            joint: joint.unwrap_or_default(),
            to_world: mul(&world, &own),
        }
    });
    DrawnPose {
        parts,
        bones: *bones,
        slim,
    }
}

/// `ModelPart`'s turn: about z, then y, then x.
fn turn([x, y, z]: [f32; 3]) -> [[f64; 3]; 3] {
    let (sx, cx) = f64::from(x).sin_cos();
    let (sy, cy) = f64::from(y).sin_cos();
    let (sz, cz) = f64::from(z).sin_cos();
    [
        [cz * cy, cz * sy * sx - sz * cx, cz * sy * cx + sz * sx],
        [sz * cy, sz * sy * sx + cz * cx, sz * sy * cx - cz * sx],
        [-sy, cy * sx, cy * cx],
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_person_at_rest_stands_on_its_feet_facing_its_way() {
        let rest = drawn(
            &[BonePose::default(); 8],
            false,
            [10.0, 64.0, -3.0],
            0.0,
            1.0,
        );
        let leg = rest.parts[4];
        // The right foot's sole, on the ground.
        let sole = leg.point([0.0, 12.0, 0.0]);
        assert!((sole[1] - 64.0).abs() < 0.01, "{sole:?}");
        // Facing south (+z): the face, at -z in the model, is south of the head's middle.
        let head = rest.parts[0];
        let face = head.point([0.0, -4.0, -4.0]);
        let middle = head.point([0.0, -4.0, 0.0]);
        assert!(face[2] > middle[2] + 0.2);
        // The right arm on the person's right: west (-x) when facing south.
        let arm = rest.parts[2].point([0.0, 0.0, 0.0]);
        assert!(arm[0] < 10.0 - 0.2, "{arm:?}");
        // Head top: 32 texels up at 15/16.
        let top = head.point([0.0, -8.0, 0.0]);
        assert!((top[1] - 64.0 - 32.0 * 0.9375 / 16.0).abs() < 0.01);
    }

    #[test]
    fn a_bent_knee_folds_the_foot_back() {
        let mut bones = [BonePose::default(); 8];
        bones[Bone::RightLeg as usize].bend = std::f32::consts::FRAC_PI_2;
        let pose = drawn(&bones, false, [0.0; 3], 0.0, 1.0);
        let foot = pose.parts[4].point([0.0, 12.0, 0.0]);
        // Back is north (-z) for a person facing south, the foot at knee height.
        // The knee: 18 texels down the model, 6 below the hip.
        let knee = 0.9375 * (1.501 - 18.0 / 16.0);
        assert!(foot[2] < -0.3 && (foot[1] - knee).abs() < 0.01, "{foot:?}");
    }
}
