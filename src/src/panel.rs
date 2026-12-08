//! Inviscid 2D analysis with the Hess-Smith panel method (constant-strength source panels plus
//! one uniform vortex strength, Kutta condition at the trailing edge).
//!
//! The solution is linear in the free stream, so one factorisation gives the flow for every
//! angle of attack: the flow at alpha is cos(alpha) * (flow at 0 deg) + sin(alpha) * (flow at 90 deg).

use std::f64::consts::PI;

pub struct Analysis {
    /// Tangential surface speed per panel (unit free stream) for alpha = 0 and 90 deg.
    vt0: Vec<f64>,
    vt90: Vec<f64>,
    /// Lift coefficient for alpha = 0 and 90 deg (per unit chord).
    cl0: f64,
    cl90: f64,
    /// Panel midpoints x (chord units), for reporting where the suction peak sits.
    xm: Vec<f64>,
}

impl Analysis {
    /// `selig`: outline in Selig order (TE -> upper -> LE -> lower -> TE), chord 0..1. A small
    /// trailing-edge gap is left open, as usual for this method.
    pub fn new(selig: &[[f64; 2]]) -> Analysis {
        // Hess-Smith wants the clockwise order: TE -> lower -> LE -> upper -> TE.
        let pts: Vec<[f64; 2]> = selig.iter().rev().copied().collect();
        let n = pts.len() - 1;
        let mut th = vec![0.0; n];
        let mut xm = vec![0.0; n];
        let mut ym = vec![0.0; n];
        let mut len = vec![0.0; n];
        for i in 0..n {
            let (dx, dy) = (pts[i + 1][0] - pts[i][0], pts[i + 1][1] - pts[i][1]);
            th[i] = dy.atan2(dx);
            xm[i] = 0.5 * (pts[i][0] + pts[i + 1][0]);
            ym[i] = 0.5 * (pts[i][1] + pts[i + 1][1]);
            len[i] = (dx * dx + dy * dy).sqrt();
        }
        // Influence terms: ln(r_{i,j+1} / r_{i,j}) and the angle beta_ij panel j subtends at i.
        let mut lg = vec![0.0; n * n];
        let mut be = vec![0.0; n * n];
        for i in 0..n {
            for j in 0..n {
                if i == j {
                    lg[i * n + j] = 0.0;
                    be[i * n + j] = PI;
                    continue;
                }
                let (ax, ay) = (xm[i] - pts[j][0], ym[i] - pts[j][1]);
                let (bx, by) = (xm[i] - pts[j + 1][0], ym[i] - pts[j + 1][1]);
                let r1 = (ax * ax + ay * ay).sqrt();
                let r2 = (bx * bx + by * by).sqrt();
                lg[i * n + j] = (r2 / r1).ln();
                be[i * n + j] = (by * ax - bx * ay).atan2(bx * ax + by * ay);
            }
        }
        // Unknowns: q_0..q_{n-1}, gamma. Rows 0..n-1: flow tangency; row n: Kutta condition.
        let m = n + 1;
        let mut a = vec![0.0; m * m];
        for i in 0..n {
            for j in 0..n {
                let (s, c) = (th[i] - th[j]).sin_cos();
                let (l, b) = (lg[i * n + j], be[i * n + j]);
                a[i * m + j] = (s * l + c * b) / (2.0 * PI);
                a[i * m + n] += (c * l - s * b) / (2.0 * PI);
            }
        }
        // Tangential speed coefficients at panel k: vt_k = sum_j T[k][j] x_j + free-stream part.
        let tan_row = |k: usize| -> Vec<f64> {
            let mut r = vec![0.0; m];
            for j in 0..n {
                let (s, c) = (th[k] - th[j]).sin_cos();
                let (l, b) = (lg[k * n + j], be[k * n + j]);
                r[j] = (s * b - c * l) / (2.0 * PI);
                r[n] += (s * l + c * b) / (2.0 * PI);
            }
            r
        };
        let (t0, tn) = (tan_row(0), tan_row(n - 1));
        for j in 0..m {
            a[n * m + j] = t0[j] + tn[j];
        }
        let lu = Lu::new(a, m);
        let solve = |alpha: f64| -> (Vec<f64>, f64) {
            let mut rhs = vec![0.0; m];
            for i in 0..n {
                rhs[i] = (th[i] - alpha).sin();
            }
            rhs[n] = -((th[0] - alpha).cos() + (th[n - 1] - alpha).cos());
            let x = lu.solve(&rhs);
            let mut vt = vec![0.0; n];
            for k in 0..n {
                let row = tan_row(k);
                let mut v = (th[k] - alpha).cos();
                for j in 0..m {
                    v += row[j] * x[j];
                }
                vt[k] = v;
            }
            // Lift from the circulation: Gamma = gamma * perimeter, cl = 2 Gamma / (V c).
            let per: f64 = len.iter().sum();
            (vt, 2.0 * x[n] * per)
        };
        let (vt0, cl0) = solve(0.0);
        let (vt90, cl90) = solve(PI / 2.0);
        Analysis { vt0, vt90, cl0, cl90, xm }
    }

    pub fn cl(&self, alpha_deg: f64) -> f64 {
        let (s, c) = alpha_deg.to_radians().sin_cos();
        c * self.cl0 + s * self.cl90
    }

    /// Angle of attack (deg) giving the lift coefficient `cl`.
    pub fn alpha_for(&self, cl: f64) -> f64 {
        // cl = A cos a + B sin a = R cos(a - phi)
        let r = (self.cl0 * self.cl0 + self.cl90 * self.cl90).sqrt();
        let phi = self.cl90.atan2(self.cl0);
        let v = (cl / r).clamp(-1.0, 1.0);
        let a = phi - v.acos();
        a.to_degrees()
    }

    /// Lowest pressure coefficient and where (x/c) it occurs, at `alpha_deg`.
    pub fn cp_min(&self, alpha_deg: f64) -> (f64, f64) {
        let (s, c) = alpha_deg.to_radians().sin_cos();
        let mut best = (f64::MAX, 0.0);
        for k in 0..self.vt0.len() {
            let v = c * self.vt0[k] + s * self.vt90[k];
            let cp = 1.0 - v * v;
            if cp < best.0 {
                best = (cp, self.xm[k]);
            }
        }
        best
    }
}

/// Dense LU factorisation with partial pivoting.
struct Lu {
    a: Vec<f64>,
    piv: Vec<usize>,
    n: usize,
}

impl Lu {
    fn new(mut a: Vec<f64>, n: usize) -> Lu {
        let mut piv: Vec<usize> = (0..n).collect();
        for k in 0..n {
            let mut p = k;
            let mut big = a[k * n + k].abs();
            for i in k + 1..n {
                let v = a[i * n + k].abs();
                if v > big {
                    big = v;
                    p = i;
                }
            }
            if p != k {
                for j in 0..n {
                    a.swap(k * n + j, p * n + j);
                }
                piv.swap(k, p);
            }
            let d = a[k * n + k];
            for i in k + 1..n {
                let f = a[i * n + k] / d;
                a[i * n + k] = f;
                if f != 0.0 {
                    for j in k + 1..n {
                        a[i * n + j] -= f * a[k * n + j];
                    }
                }
            }
        }
        Lu { a, piv, n }
    }

    fn solve(&self, b: &[f64]) -> Vec<f64> {
        let n = self.n;
        let mut x: Vec<f64> = self.piv.iter().map(|&p| b[p]).collect();
        for i in 0..n {
            for j in 0..i {
                x[i] -= self.a[i * n + j] * x[j];
            }
        }
        for i in (0..n).rev() {
            for j in i + 1..n {
                x[i] -= self.a[i * n + j] * x[j];
            }
            x[i] /= self.a[i * n + i];
        }
        x
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::foil::Foil;

    #[test]
    fn symmetric_foil_lift_slope() {
        let a = Analysis::new(&Foil::parse("0012").unwrap().outline(80));
        assert!(a.cl(0.0).abs() < 1e-6, "{}", a.cl(0.0));
        // Inviscid lift slope of a 12 % foil is a bit above 2 pi per radian: ~0.12 per degree.
        let slope = a.cl(4.0) / 4.0;
        assert!(slope > 0.11 && slope < 0.13, "{slope}");
    }

    #[test]
    fn cambered_foil_zero_lift_angle() {
        // NACA 2412: zero-lift angle about -2.1 deg (thin airfoil theory -2.08).
        let a = Analysis::new(&Foil::parse("2412").unwrap().outline(80));
        let a0 = a.alpha_for(0.0);
        assert!(a0 > -2.6 && a0 < -1.8, "{a0}");
        assert!(a.cl(0.0) > 0.2, "{}", a.cl(0.0));
    }

    #[test]
    fn cp_min_of_0012_at_zero() {
        // Published inviscid value for NACA 0012 at 0 deg: Cp_min about -0.41.
        let a = Analysis::new(&Foil::parse("0012").unwrap().outline(100));
        let (cp, x) = a.cp_min(0.0);
        assert!(cp > -0.46 && cp < -0.36, "{cp}");
        assert!(x > 0.05 && x < 0.25, "{x}");
    }
}
