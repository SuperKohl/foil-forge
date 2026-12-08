//! Operating conditions, automatic section choice and rotor blade layout.

use crate::foil::Foil;
use crate::panel::Analysis;
use crate::{dec, tr};
use std::f64::consts::PI;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Medium {
    Air,
    FreshWater,
    SeaWater,
}

impl Medium {
    pub fn parse(s: &str) -> Result<Medium, String> {
        match s {
            "air" => Ok(Medium::Air),
            "fresh_water" => Ok(Medium::FreshWater),
            "sea_water" => Ok(Medium::SeaWater),
            _ => Err(tr!(format!("unbekanntes Medium `{s}` (air, fresh_water, sea_water)"), format!("unknown medium `{s}` (air, fresh_water, sea_water)"))),
        }
    }
    pub fn is_water(self) -> bool {
        self != Medium::Air
    }
}

/// Fluid properties at a temperature (deg C), altitude (air, m) or depth (water, m).
#[derive(Clone, Copy, Debug)]
pub struct Fluid {
    pub medium: Medium,
    /// kg/m^3
    pub rho: f64,
    /// Kinematic viscosity, m^2/s
    pub nu: f64,
    /// Static pressure at the foil, Pa
    pub p: f64,
    /// Vapour pressure, Pa (water only, else 0)
    pub pv: f64,
    /// Speed of sound, m/s
    pub a: f64,
}

impl Fluid {
    pub fn new(medium: Medium, temp_c: f64, depth_or_alt_m: f64) -> Fluid {
        let tk = temp_c + 273.15;
        match medium {
            Medium::Air => {
                // ISA pressure at altitude, ideal gas density at the given temperature,
                // Sutherland's law for viscosity.
                let p = 101_325.0 * (1.0 - 2.255_77e-5 * depth_or_alt_m.max(0.0)).powf(5.255_88);
                let rho = p / (287.05 * tk);
                let mu = 1.716e-5 * (tk / 273.15).powf(1.5) * (273.15 + 110.4) / (tk + 110.4);
                Fluid { medium, rho, nu: mu / rho, p, pv: 0.0, a: (1.4 * 287.05 * tk).sqrt() }
            }
            Medium::FreshWater | Medium::SeaWater => {
                let t = temp_c;
                // Density of pure water (Tanaka et al. form), viscosity (Vogel-type fit),
                // vapour pressure (Buck).
                let mut rho = 999.974_950 * (1.0 - (t + 288.9414) / (508_929.2 * (t + 68.129_63)) * (t - 3.9863).powi(2));
                let mut mu = 2.414e-5 * 10f64.powf(247.8 / (tk - 140.0));
                let pv = 611.21 * ((18.678 - t / 234.5) * (t / (257.14 + t))).exp();
                if medium == Medium::SeaWater {
                    // Salinity about 35 g/kg.
                    rho += 27.0;
                    mu *= 1.08;
                }
                let p = 101_325.0 + rho * 9.81 * depth_or_alt_m.max(0.0);
                Fluid { medium, rho, nu: mu / rho, p, pv, a: 1480.0 }
            }
        }
    }

    pub fn reynolds(&self, speed: f64, chord_m: f64) -> f64 {
        speed * chord_m / self.nu
    }

    /// Cavitation number at `speed` (m/s); infinite in air.
    pub fn sigma(&self, speed: f64) -> f64 {
        if !self.medium.is_water() || speed <= 0.0 {
            return f64::INFINITY;
        }
        (self.p - self.pv) / (0.5 * self.rho * speed * speed)
    }
}

/// What the section is for; changes the defaults of the search.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Use {
    /// Lifting surface: wing, hydrofoil, blade section.
    Lifting,
    /// Strut, keel, rudder, mast: symmetric section.
    Symmetric,
}

#[derive(Clone, Debug)]
pub struct Requirement {
    pub use_: Use,
    pub design_cl: f64,
    pub reynolds: f64,
    pub sigma: f64,
    pub t_min: f64,
    pub t_max: f64,
}

#[derive(Clone, Debug)]
pub struct Choice {
    pub foil: Foil,
    pub alpha: f64,
    pub cp_min: f64,
    pub cp_min_x: f64,
    pub cavitation_free: bool,
    /// Worst suction peak (-Cp_min) over design lift coefficient ± CL_RANGE.
    pub worst_peak: f64,
    pub notes: Vec<String>,
}

/// The thickest section worth using at a Reynolds number: thin sections work better at low Re.
pub fn thickness_limit_for_re(re: f64) -> f64 {
    let lr = re.max(1.0).log10();
    // 8 % at Re 5e4 rising to 15 % at Re 2e6 and above.
    let (l0, l1) = (5e4f64.log10(), 2e6f64.log10());
    let f = ((lr - l0) / (l1 - l0)).clamp(0.0, 1.0);
    0.08 + f * 0.07
}

/// Number of panels per side used while searching (kept small for speed) and for the final check.
pub const SEARCH_N: usize = 40;
pub const FINAL_N: usize = 80;

/// Analyse one section at the design lift coefficient.
pub fn evaluate(foil: Foil, design_cl: f64, n: usize) -> (f64, f64, f64) {
    let a = Analysis::new(&foil.outline(n));
    let alpha = a.alpha_for(design_cl);
    let (cp, x) = a.cp_min(alpha);
    (alpha, cp, x)
}

/// Lift range either side of the design lift coefficient the section must handle well.
pub const CL_RANGE: f64 = 0.3;

/// Worst suction peak (-Cp_min) over the operating range around `design_cl`.
pub fn worst_peak(a: &Analysis, design_cl: f64) -> f64 {
    [-CL_RANGE, -CL_RANGE / 2.0, 0.0, CL_RANGE / 2.0, CL_RANGE]
        .iter()
        .map(|d| -a.cp_min(a.alpha_for(design_cl + d)).0)
        .fold(f64::MIN, f64::max)
}

/// Pick a NACA 4-digit section for the requirement: among the candidates the Reynolds number and
/// the strength limits allow, the one whose worst suction peak over the operating range
/// (design lift coefficient ± CL_RANGE) is lowest. A section that keeps its pressure peak low
/// over the whole range is less prone to leading-edge separation and, in water, has the widest
/// cavitation-free range (the cavitation bucket). In water the worst peak must stay below the
/// cavitation number when any candidate manages it. The search is inviscid: it does not
/// compute drag or stall.
pub fn choose(req: &Requirement) -> Choice {
    let mut notes = Vec::new();
    let t_re = thickness_limit_for_re(req.reynolds);
    let mut t_hi = req.t_max.min(t_re);
    if t_hi < req.t_min {
        let (re, tr_, tm) = (req.reynolds.round(), (t_re * 100.0).round(), (req.t_min * 100.0).round());
        notes.push(tr!(
            format!("Bei Re {re} wären höchstens {tr_} % Dicke sinnvoll; verwendet wird die eingestellte Mindestdicke {tm} %"),
            format!("At Re {re} at most {tr_} % thickness makes sense; the set minimum thickness {tm} % is used")
        ));
        t_hi = req.t_min;
    }
    let ts: Vec<f64> = {
        let lo = (req.t_min * 100.0).round() as i64;
        let hi = (t_hi * 100.0).round() as i64;
        (lo..=hi.max(lo)).map(|t| t as f64 / 100.0).collect()
    };
    let cambers: Vec<f64> = match req.use_ {
        Use::Symmetric => vec![0.0],
        // Highly cambered sections only pay off at higher lift; low Re tolerates more camber.
        Use::Lifting => (0..=6).map(|c| c as f64 / 100.0).collect(),
    };
    let positions = [0.3, 0.4, 0.5];
    let mut best: Option<(f64, Foil, f64, f64, f64)> = None; // (score, foil, alpha, cp, x)
    for &t in &ts {
        for &m in &cambers {
            for &p in positions.iter().take(if m == 0.0 { 1 } else { 3 }) {
                let foil = Foil::Naca4 { m, p: if m == 0.0 { 0.0 } else { p }, t };
                let a = Analysis::new(&foil.outline(SEARCH_N));
                let alpha = a.alpha_for(req.design_cl);
                let (cp, x) = a.cp_min(alpha);
                let peak = worst_peak(&a, req.design_cl);
                let mut score = peak;
                // Keep the angle of attack in a sensible band (no stall-prone or negative running).
                if alpha > 8.0 || alpha < -3.0 {
                    score += 10.0;
                }
                // Prefer thicker (stiffer) sections when the peaks are practically the same.
                score -= 0.5 * t;
                if req.sigma.is_finite() && peak > req.sigma {
                    score += 5.0;
                }
                if best.as_ref().is_none_or(|b| score < b.0) {
                    best = Some((score, foil, alpha, cp, x));
                }
            }
        }
    }
    let (_, foil, _, _, _) = best.expect("at least one candidate");
    finish(foil, req.design_cl, req.sigma, notes)
}

/// Final analysis of a chosen or given section at the design point, with cavitation notes.
pub fn finish(foil: Foil, design_cl: f64, sigma: f64, mut notes: Vec<String>) -> Choice {
    let a = Analysis::new(&foil.outline(FINAL_N));
    let alpha = a.alpha_for(design_cl);
    let (cp_min, cp_min_x) = a.cp_min(alpha);
    let worst = worst_peak(&a, design_cl);
    let cavitation_free = !sigma.is_finite() || -cp_min < sigma;
    if !cavitation_free {
        let (peak, sig) = (dec(-cp_min, 2), dec(sigma, 2));
        notes.push(tr!(
            format!("Kavitation im Auslegungspunkt wahrscheinlich: Saugspitze -Cp {peak} > Kavitationszahl {sig}. Geschwindigkeit oder Auftriebsbeiwert senken oder tiefer fahren."),
            format!("Cavitation likely at the design point: suction peak -Cp {peak} > cavitation number {sig}. Lower the speed or lift coefficient, or run deeper.")
        ));
    } else if sigma.is_finite() && worst > sigma {
        let (range, peak, sig) = (dec(CL_RANGE, 1), dec(worst, 2), dec(sigma, 2));
        notes.push(tr!(
            format!("Kavitationsfrei im Auslegungspunkt, aber nicht im ganzen Bereich Ca ±{range}: Saugspitze bis -Cp {peak} bei Kavitationszahl {sig}."),
            format!("Cavitation-free at the design point, but not over the whole range Cl ±{range}: suction peak up to -Cp {peak} at cavitation number {sig}.")
        ));
    }
    if alpha > 8.0 {
        let a = dec(alpha, 1);
        notes.push(tr!(
            format!("Anstellwinkel {a}° ist hoch: Abrissgefahr, mehr Wölbung oder kleineren Auftriebsbeiwert wählen."),
            format!("Angle of attack {a}° is high: risk of stall; choose more camber or a lower lift coefficient.")
        ));
    }
    Choice { foil, alpha, cp_min, cp_min_x, cavitation_free, worst_peak: worst, notes }
}

/// One spanwise station of a rotor blade.
#[derive(Clone, Copy, Debug)]
pub struct Station {
    /// Radius, mm
    pub r: f64,
    /// Chord, mm
    pub chord: f64,
    /// Inflow angle against the rotor plane, deg
    pub phi: f64,
    /// Chord angle against the rotor plane (pitch), deg
    pub beta: f64,
}

/// Turbine blade after Schmitz (optimum with wake rotation, no tip loss):
/// phi = 2/3 atan(R / (lambda r)), c = 16 pi r / (B cl) sin^2(phi / 2), beta = phi - alpha.
pub fn turbine_stations(radius: f64, hub: f64, blades: u32, tsr: f64, cl: f64, alpha: f64, n: usize) -> Vec<Station> {
    stations(hub, radius, n)
        .into_iter()
        .map(|r| {
            let phi = 2.0 / 3.0 * (radius / (tsr * r)).atan();
            let chord = 16.0 * PI * r / (blades as f64 * cl) * (phi / 2.0).sin().powi(2);
            Station { r, chord, phi: phi.to_degrees(), beta: phi.to_degrees() - alpha }
        })
        .collect()
}

/// Propeller blade for a design point: inflow angle from advance speed and rotation (induced
/// speed neglected), pitch = phi + alpha, chord from a fixed planform shape scaled to `max_chord`.
pub fn propeller_stations(radius: f64, hub: f64, rpm: f64, speed: f64, max_chord: f64, alpha: f64, n: usize) -> Vec<Station> {
    let omega = rpm * 2.0 * PI / 60.0;
    stations(hub, radius, n)
        .into_iter()
        .map(|r| {
            let x = r / radius;
            let phi = (speed / (omega * r / 1000.0)).atan();
            let shape = (1.0 - ((x - 0.55) / 0.47).powi(2)).max(0.0).sqrt().max(0.35);
            Station { r, chord: max_chord * shape, phi: phi.to_degrees(), beta: phi.to_degrees() + alpha }
        })
        .collect()
}

/// Radii from the hub to the tip, closer together towards the tip where twist changes fastest.
fn stations(hub: f64, radius: f64, n: usize) -> Vec<f64> {
    let n = n.max(2);
    (0..n)
        .map(|i| {
            let s = i as f64 / (n - 1) as f64;
            let s = (s * PI / 2.0).sin(); // denser near the tip
            hub + (radius - hub) * s
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fluid_properties() {
        let air = Fluid::new(Medium::Air, 15.0, 0.0);
        assert!((air.rho - 1.225).abs() < 0.005, "{}", air.rho);
        assert!((air.nu - 1.46e-5).abs() < 0.05e-5, "{}", air.nu);
        let w = Fluid::new(Medium::FreshWater, 20.0, 0.0);
        assert!((w.rho - 998.2).abs() < 0.5, "{}", w.rho);
        assert!((w.nu - 1.004e-6).abs() < 0.03e-6, "{}", w.nu);
        assert!((w.pv - 2339.0).abs() < 30.0, "{}", w.pv);
    }

    #[test]
    fn choice_for_model_aircraft_is_thin_and_cambered() {
        let air = Fluid::new(Medium::Air, 15.0, 0.0);
        let req = Requirement {
            use_: Use::Lifting,
            design_cl: 0.5,
            reynolds: air.reynolds(12.0, 0.15),
            sigma: f64::INFINITY,
            t_min: 0.06,
            t_max: 0.18,
        };
        let c = choose(&req);
        assert!(c.foil.thickness() <= 0.10, "{:?}", c);
        assert!(matches!(c.foil, Foil::Naca4 { m, .. } if m > 0.0), "{:?}", c);
        assert!(c.alpha > -2.0 && c.alpha < 8.0);
    }

    #[test]
    fn hydrofoil_at_high_speed_reports_cavitation() {
        let w = Fluid::new(Medium::SeaWater, 15.0, 0.3);
        let req = Requirement {
            use_: Use::Lifting,
            design_cl: 0.6,
            reynolds: w.reynolds(25.0, 0.12),
            sigma: w.sigma(25.0),
            t_min: 0.10,
            t_max: 0.14,
        };
        let c = choose(&req);
        assert!(!c.cavitation_free, "{:?} sigma {}", c, req.sigma);
    }

    #[test]
    fn schmitz_blade_tapers_and_untwists_outwards() {
        let st = turbine_stations(1000.0, 150.0, 3, 6.0, 0.9, 5.0, 8);
        assert_eq!(st.len(), 8);
        assert!((st[7].r - 1000.0).abs() < 1e-9);
        assert!(st[0].chord > st[7].chord);
        assert!(st[0].beta > st[7].beta);
        // Tip inflow angle for lambda 6: 2/3 atan(1/6) = 6.3 deg.
        assert!((st[7].phi - 6.32).abs() < 0.05, "{}", st[7].phi);
    }
}
