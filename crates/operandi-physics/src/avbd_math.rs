//! Small maths for the AVBD solver: rotations as 3-vectors and the 6x6
//! solve each body does per iteration.
//!
//! Ported from avbd-demo3d (`maths.h`, `solve` and the quaternion
//! operators) by Chris Giles, MIT licence; its notice is in
//! LICENSES/MIT-avbd-demo3d.txt. The LDL solve here is a loop over a full
//! 6x6 matrix instead of the unrolled original, in the same order, and in
//! f64.

use parry3d::math::{Matrix, Rotation, Vector};

/// `q` turned further by the small rotation vector `w` (radians), the
/// first-order update the solver uses for every angular step.
pub(crate) fn turned(q: Rotation, w: Vector) -> Rotation {
    let dq = Rotation::from_xyzw(w.x, w.y, w.z, 0.0) * q;
    Rotation::from_xyzw(
        q.x + 0.5 * dq.x,
        q.y + 0.5 * dq.y,
        q.z + 0.5 * dq.z,
        q.w + 0.5 * dq.w,
    )
    .normalize()
}

/// The small rotation vector that turns `from` into `to`: the inverse of
/// [`turned`] to first order. Takes the short way round.
pub(crate) fn rotation_between(from: Rotation, to: Rotation) -> Vector {
    let d = to * from.conjugate();
    let sign = if d.w < 0.0 { -2.0 } else { 2.0 };
    Vector::new(d.x, d.y, d.z) * sign
}

/// `a bᵀ`.
pub(crate) fn outer(a: Vector, b: Vector) -> Matrix {
    Matrix::from_cols(a * b.x, a * b.y, a * b.z)
}

/// A body's 6x6 system, in three 3x3 blocks: linear, angular, and the
/// angular rows against the linear columns (the matrix is symmetric).
#[derive(Clone, Copy, Debug)]
pub(crate) struct System6 {
    pub lin: Matrix,
    pub ang: Matrix,
    pub cross: Matrix,
}

impl System6 {
    fn full(&self) -> [[f64; 6]; 6] {
        let mut a = [[0.0; 6]; 6];
        for row in 0..3 {
            for col in 0..3 {
                a[row][col] = f64::from(self.lin.col(col)[row]);
                a[row + 3][col + 3] = f64::from(self.ang.col(col)[row]);
                a[row + 3][col] = f64::from(self.cross.col(col)[row]);
                a[col][row + 3] = f64::from(self.cross.col(col)[row]);
            }
        }
        a
    }

    /// Solves `A x = b` by LDLᵀ, in f64: a stiff contact makes the matrix
    /// span ten orders of magnitude, too many for f32. `None` when it isn't
    /// positive definite (it always is for a body with mass; this only
    /// guards NaNs).
    pub fn solve(&self, b_lin: Vector, b_ang: Vector) -> Option<(Vector, Vector)> {
        let a = self.full();
        let mut l = [[0.0f64; 6]; 6];
        let mut d = [0.0f64; 6];
        for j in 0..6 {
            let mut dj = a[j][j];
            for k in 0..j {
                dj -= l[j][k] * l[j][k] * d[k];
            }
            if !(dj.is_finite() && dj > 0.0) {
                return None;
            }
            d[j] = dj;
            for i in j + 1..6 {
                let mut lij = a[i][j];
                for k in 0..j {
                    lij -= l[i][k] * l[j][k] * d[k];
                }
                l[i][j] = lij / dj;
            }
        }
        let b = [b_lin.x, b_lin.y, b_lin.z, b_ang.x, b_ang.y, b_ang.z].map(f64::from);
        let mut y = [0.0f64; 6];
        for i in 0..6 {
            let mut yi = b[i];
            for k in 0..i {
                yi -= l[i][k] * y[k];
            }
            y[i] = yi;
        }
        let mut x = [0.0f64; 6];
        for i in (0..6).rev() {
            let mut xi = y[i] / d[i];
            for k in i + 1..6 {
                xi -= l[k][i] * x[k];
            }
            x[i] = xi;
        }
        let x = x.map(|v| v as f32);
        let ok = x.iter().all(|v| v.is_finite());
        ok.then(|| (Vector::new(x[0], x[1], x[2]), Vector::new(x[3], x[4], x[5])))
    }
}

/// Two unit vectors at right angles to `n` and to each other, the same for
/// the same `n` on every machine.
pub(crate) fn tangents(n: Vector) -> (Vector, Vector) {
    // 1/sqrt(3): some component is at least this big.
    const BIG_COMPONENT: f32 = 0.577_350_3;
    let t1 = if n.x.abs() >= BIG_COMPONENT {
        Vector::new(n.y, -n.x, 0.0)
    } else {
        Vector::new(0.0, n.z, -n.y)
    }
    .normalize();
    (t1, n.cross(t1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_turn_and_its_difference_undo_each_other() {
        let q = Rotation::from_xyzw(0.1, 0.2, 0.3, 0.9).normalize();
        let w = Vector::new(0.01, -0.02, 0.005);
        let back = rotation_between(q, turned(q, w));
        assert!((back - w).length() < 1e-5, "{back:?}");
    }

    #[test]
    fn the_solve_inverts_the_system() {
        let s = System6 {
            lin: Matrix::from_diagonal(Vector::new(4.0, 5.0, 6.0)),
            ang: Matrix::from_diagonal(Vector::new(2.0, 3.0, 4.0)),
            cross: outer(Vector::new(0.5, 0.1, 0.0), Vector::new(0.2, 0.0, 0.3)),
        };
        let (bl, ba) = (Vector::new(1.0, 2.0, 3.0), Vector::new(-1.0, 0.5, 2.0));
        let (xl, xa) = s.solve(bl, ba).unwrap();
        let rl = s.lin * xl + s.cross.transpose() * xa;
        let ra = s.cross * xl + s.ang * xa;
        assert!((rl - bl).length() < 1e-5 && (ra - ba).length() < 1e-5);
    }

    #[test]
    fn tangents_are_at_right_angles() {
        for n in [Vector::X, Vector::Y, Vector::new(0.6, 0.0, 0.8)] {
            let (a, b) = tangents(n);
            assert!(a.dot(n).abs() < 1e-6 && b.dot(n).abs() < 1e-6 && a.dot(b).abs() < 1e-6);
            assert!((a.length() - 1.0).abs() < 1e-6 && (b.length() - 1.0).abs() < 1e-6);
        }
    }
}
