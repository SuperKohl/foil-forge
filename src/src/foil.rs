//! Foil section geometry: NACA 4-digit and 5-digit families, from their published equations.
//! All coordinates are in chord units (x from 0 at the leading edge to 1 at the trailing edge).

use crate::tr;
use std::f64::consts::PI;

/// A foil section described by its family and parameters.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Foil {
    /// NACA 4-digit: max camber `m` (share of chord), its position `p`, thickness `t`.
    Naca4 { m: f64, p: f64, t: f64 },
    /// NACA 5-digit with a standard (non-reflexed) mean line: design lift coefficient `cl`,
    /// mean-line code `q` (1..=5 for 210..250) and thickness `t`.
    Naca5 { cl: f64, q: u8, t: f64 },
}

impl Foil {
    pub fn thickness(&self) -> f64 {
        match *self {
            Foil::Naca4 { t, .. } | Foil::Naca5 { t, .. } => t,
        }
    }

    /// The usual designation, e.g. "NACA 2412" or "NACA 23012".
    pub fn name(&self) -> String {
        match *self {
            Foil::Naca4 { m, p, t } => {
                let mm = (m * 100.0).round() as i64;
                let pp = if mm == 0 { 0 } else { (p * 10.0).round() as i64 };
                format!("NACA {}{}{:02}", mm, pp, (t * 100.0).round() as i64)
            }
            Foil::Naca5 { cl, q, t } => {
                let l = (cl / 0.15).round() as i64;
                format!("NACA {}{}0{:02}", l, q, (t * 100.0).round() as i64)
            }
        }
    }

    /// Parse "2412", "0012", "NACA 23012" and the like.
    pub fn parse(code: &str) -> Result<Foil, String> {
        let digits: String = code.chars().filter(|c| c.is_ascii_digit()).collect();
        let d: Vec<u32> = digits.chars().map(|c| c.to_digit(10).unwrap()).collect();
        match d.len() {
            4 => {
                let m = d[0] as f64 / 100.0;
                let p = d[1] as f64 / 10.0;
                let t = (d[2] * 10 + d[3]) as f64 / 100.0;
                if t < 0.01 {
                    return Err(tr!(format!("NACA {digits}: Dicke muss mindestens 01 sein"), format!("NACA {digits}: thickness must be at least 01")));
                }
                if m > 0.0 && p == 0.0 {
                    return Err(tr!(format!("NACA {digits}: ein gewölbtes Profil braucht eine Wölbungsrücklage (zweite Ziffer 1-9)"), format!("NACA {digits}: a cambered section needs a camber position (second digit 1-9)")));
                }
                Ok(Foil::Naca4 { m, p, t })
            }
            5 => {
                let l = d[0];
                let q = d[1] as u8;
                let reflex = d[2];
                let t = (d[3] * 10 + d[4]) as f64 / 100.0;
                if reflex != 0 {
                    return Err(tr!(format!("NACA {digits}: S-Schlag-Skelettlinien (dritte Ziffer 1) werden nicht unterstützt"), format!("NACA {digits}: reflexed mean lines (third digit 1) are not supported")));
                }
                if !(1..=5).contains(&q) || l == 0 {
                    return Err(tr!(format!("NACA {digits}: zweite Ziffer muss 1-5 und erste Ziffer mindestens 1 sein"), format!("NACA {digits}: second digit must be 1-5 and first digit at least 1")));
                }
                if t < 0.01 {
                    return Err(tr!(format!("NACA {digits}: Dicke muss mindestens 01 sein"), format!("NACA {digits}: thickness must be at least 01")));
                }
                Ok(Foil::Naca5 { cl: 0.15 * l as f64, q, t })
            }
            _ => Err(tr!(format!("`{code}` ist kein 4- oder 5-stelliger NACA-Code"), format!("`{code}` is not a 4- or 5-digit NACA code"))),
        }
    }

    /// Half thickness at x (published NACA form, slightly open trailing edge).
    fn half_thickness(t: f64, x: f64) -> f64 {
        5.0 * t * (0.2969 * x.sqrt() - 0.1260 * x - 0.3516 * x * x + 0.2843 * x.powi(3) - 0.1015 * x.powi(4))
    }

    /// Mean line height and slope at x.
    fn camber(&self, x: f64) -> (f64, f64) {
        match *self {
            Foil::Naca4 { m, p, .. } => {
                if m == 0.0 || p <= 0.0 {
                    (0.0, 0.0)
                } else if x < p {
                    (m / (p * p) * (2.0 * p * x - x * x), 2.0 * m / (p * p) * (p - x))
                } else {
                    let d = (1.0 - p) * (1.0 - p);
                    (m / d * ((1.0 - 2.0 * p) + 2.0 * p * x - x * x), 2.0 * m / d * (p - x))
                }
            }
            Foil::Naca5 { cl, q, .. } => {
                // Standard mean lines 210..250 (r, k1), tabulated for a design lift coefficient of 0.3.
                let (r, k1) = match q {
                    1 => (0.0580, 361.400),
                    2 => (0.1260, 51.640),
                    3 => (0.2025, 15.957),
                    4 => (0.2900, 6.643),
                    _ => (0.3910, 3.230),
                };
                let s = cl / 0.3;
                if x < r {
                    (
                        s * k1 / 6.0 * (x.powi(3) - 3.0 * r * x * x + r * r * (3.0 - r) * x),
                        s * k1 / 6.0 * (3.0 * x * x - 6.0 * r * x + r * r * (3.0 - r)),
                    )
                } else {
                    (s * k1 * r.powi(3) / 6.0 * (1.0 - x), -s * k1 * r.powi(3) / 6.0)
                }
            }
        }
    }

    /// Outline in Selig order: from the trailing edge over the upper side to the leading edge and
    /// back along the lower side to the trailing edge. `n` intervals per side with cosine spacing,
    /// so 2n+1 points. The trailing edge is slightly open (about 0.25 % of the chord at 12 %
    /// thickness); a straight line closes it in the sketch.
    pub fn outline(&self, n: usize) -> Vec<[f64; 2]> {
        let n = n.max(8);
        let t = self.thickness();
        let side = |upper: bool| -> Vec<[f64; 2]> {
            (0..=n)
                .map(|i| {
                    let x = 0.5 * (1.0 - (PI * i as f64 / n as f64).cos());
                    let yt = Self::half_thickness(t, x);
                    let (yc, dy) = self.camber(x);
                    let th = dy.atan();
                    if upper {
                        [x - yt * th.sin(), yc + yt * th.cos()]
                    } else {
                        [x + yt * th.sin(), yc - yt * th.cos()]
                    }
                })
                .collect()
        };
        let upper = side(true); // LE -> TE
        let lower = side(false); // LE -> TE
        let mut pts: Vec<[f64; 2]> = upper.into_iter().rev().collect(); // TE -> LE
        pts.extend(lower.into_iter().skip(1)); // LE -> TE, leading edge once
        pts
    }
}

/// Scale, rotate and place an outline in a sketch plane.
/// `pivot`: share of the chord about which the section turns and which lands at `at`.
/// `angle_deg`: counter-clockwise turn in the sketch plane. `flip`: mirror across the chord line.
pub fn place(pts: &[[f64; 2]], chord: f64, pivot: f64, angle_deg: f64, flip: bool, at: [f64; 2]) -> Vec<[f64; 2]> {
    let (s, c) = angle_deg.to_radians().sin_cos();
    pts.iter()
        .map(|q| {
            let x = (q[0] - pivot) * chord;
            let y = if flip { -q[1] } else { q[1] } * chord;
            [at[0] + c * x - s * y, at[1] + s * x + c * y]
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_and_name_round_trip() {
        for code in ["2412", "0012", "4415", "23012", "23015", "44012"] {
            let f = Foil::parse(code).unwrap();
            assert_eq!(f.name(), format!("NACA {code}"));
        }
        assert!(Foil::parse("23112").is_err());
        assert!(Foil::parse("123").is_err());
    }

    #[test]
    fn outline_has_small_te_gap_and_right_thickness() {
        let f = Foil::parse("0012").unwrap();
        let p = f.outline(80);
        assert_eq!(p.len(), 161);
        let gap = p[0][1] - p[160][1];
        assert!(gap > 0.002 && gap < 0.003, "{gap}");
        let max_y = p.iter().map(|q| q[1]).fold(f64::MIN, f64::max);
        assert!((max_y - 0.06).abs() < 0.001, "{max_y}");
        // Leading edge at x=0.
        assert!(p[80][0].abs() < 1e-12);
    }

    #[test]
    fn naca5_max_camber_position() {
        // 230xx: max camber at 15 % chord.
        let f = Foil::parse("23012").unwrap();
        let (mut best, mut bx) = (f64::MIN, 0.0);
        for i in 0..1000 {
            let x = i as f64 / 1000.0;
            let (yc, _) = f.camber(x);
            if yc > best {
                best = yc;
                bx = x;
            }
        }
        assert!((bx - 0.15).abs() < 0.01, "{bx}");
    }
}
