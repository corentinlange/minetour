//! Turns as 3x3 matrices, for the poses of the people seated.

pub type Turn = [[f64; 3]; 3];

/// About x, then y, then z (radians), as the game turns a model's parts.
pub fn euler([x, y, z]: [f64; 3]) -> Turn {
    let ((sx, cx), (sy, cy), (sz, cz)) = (x.sin_cos(), y.sin_cos(), z.sin_cos());
    let about_x = [[1.0, 0.0, 0.0], [0.0, cx, -sx], [0.0, sx, cx]];
    let about_y = [[cy, 0.0, sy], [0.0, 1.0, 0.0], [-sy, 0.0, cy]];
    let about_z = [[cz, -sz, 0.0], [sz, cz, 0.0], [0.0, 0.0, 1.0]];
    mul(&about_z, &mul(&about_y, &about_x))
}

/// The angles `euler` makes `t` from.
pub fn angles(t: &Turn) -> [f64; 3] {
    [
        t[2][1].atan2(t[2][2]),
        (-t[2][0]).clamp(-1.0, 1.0).asin(),
        t[1][0].atan2(t[0][0]),
    ]
}

/// `b` then `a`.
pub fn mul(a: &Turn, b: &Turn) -> Turn {
    std::array::from_fn(|i| std::array::from_fn(|j| (0..3).map(|k| a[i][k] * b[k][j]).sum()))
}

pub fn apply(t: &Turn, p: [f64; 3]) -> [f64; 3] {
    t.map(|row| row[0] * p[0] + row[1] * p[1] + row[2] * p[2])
}

/// The turn back.
pub fn undo(t: &Turn) -> Turn {
    std::array::from_fn(|i| std::array::from_fn(|j| t[j][i]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn angles_go_both_ways() {
        for a in [[0.1, -0.4, 0.2], [-1.4, 0.08, 0.0], [0.0, 1.3, -3.0]] {
            let back = angles(&euler(a));
            assert!((0..3).all(|i| (a[i] - back[i]).abs() < 1e-9), "{back:?}");
        }
        let t = euler([0.3, 0.7, -0.2]);
        let p = [1.0, -2.0, 0.5];
        let same = apply(&undo(&t), apply(&t, p));
        assert!((0..3).all(|i| (p[i] - same[i]).abs() < 1e-9));
    }
}
