//! Foil Forge: a SolidCraft command plugin that designs and inserts foil sections, wings, struts
//! and rotor blades. Geometry is drawn with ordinary SolidCraft commands (sketch, fit point spline,
//! line, loft, cylinder), so the result stays editable and rebuilds without the plugin.

/// Language of every text the plugin writes: German by default, English when built with
/// `--features en`. SolidCraft gives plugins no way to read its UI language, so each language
/// ships as its own package.
pub const EN: bool = cfg!(feature = "en");

/// `tr!(german, english)`: the text for the build's language.
#[macro_export]
macro_rules! tr {
    ($de:expr, $en:expr) => {
        if $crate::EN { $en } else { $de }
    };
}

/// A decimal number with `digits` places, with the build language's decimal separator.
pub fn dec(v: f64, digits: usize) -> String {
    let s = format!("{:.*}", digits, v + 0.0);
    if EN { s } else { s.replace('.', ",") }
}

pub mod design;
pub mod foil;
pub mod panel;

use design::{Choice, Fluid, Medium, Requirement, Station, Use};
use foil::Foil;
use serde_json::{json, Value};

/// What went wrong, in the user's words; mapped to the host's error type at the boundary.
#[derive(Debug)]
pub enum Fail {
    Input(String, String),
    Host(String),
}

/// The part of the host the builders need; a recorder implements it in tests.
pub trait Cad {
    fn run(&mut self, command: &str, args: &Value) -> Result<Value, Fail>;
    fn progress(&mut self, _fraction: f32, _message: &str) {}
}

fn bad(field: &str, reason: impl Into<String>) -> Fail {
    Fail::Input(field.into(), reason.into())
}

// ---------------------------------------------------------------------------------------------
// Parameters

struct P<'a>(&'a Value);

impl P<'_> {
    fn num(&self, k: &str, default: f64) -> Result<f64, Fail> {
        match self.0.get(k) {
            None | Some(Value::Null) => Ok(default),
            Some(v) => v.as_f64().filter(|x| x.is_finite()).ok_or_else(|| bad(k, tr!("muss eine Zahl sein", "must be a number"))),
        }
    }
    fn pos(&self, k: &str, default: f64) -> Result<f64, Fail> {
        let v = self.num(k, default)?;
        if v > 0.0 { Ok(v) } else { Err(bad(k, tr!("muss größer als 0 sein", "must be greater than 0"))) }
    }
    fn int(&self, k: &str, default: i64, lo: i64, hi: i64) -> Result<i64, Fail> {
        let v = self.num(k, default as f64)?;
        if v.fract() != 0.0 || v < lo as f64 || v > hi as f64 {
            return Err(bad(k, tr!(format!("muss eine ganze Zahl von {lo} bis {hi} sein"), format!("must be a whole number from {lo} to {hi}"))));
        }
        Ok(v as i64)
    }
    fn text<'b>(&'b self, k: &str, default: &'b str) -> Result<&'b str, Fail> {
        match self.0.get(k) {
            None | Some(Value::Null) => Ok(default),
            Some(Value::String(s)) => Ok(s.as_str()),
            Some(_) => Err(bad(k, tr!("muss Text sein", "must be text"))),
        }
    }
    fn flag(&self, k: &str, default: bool) -> Result<bool, Fail> {
        match self.0.get(k) {
            None | Some(Value::Null) => Ok(default),
            Some(Value::Bool(b)) => Ok(*b),
            Some(_) => Err(bad(k, tr!("muss ja oder nein sein", "must be yes or no"))),
        }
    }
}

/// Operating conditions from the form.
fn fluid(p: &P) -> Result<(Fluid, f64), Fail> {
    let medium = Medium::parse(p.text("medium", "air")?).map_err(|e| bad("medium", e))?;
    let temp = p.num("temperature", 15.0)?;
    if !(-40.0..=60.0).contains(&temp) || (medium.is_water() && temp < 0.0) {
        return Err(bad("temperature", tr!("muss zwischen -40 und 60 °C liegen (Wasser: 0 bis 60 °C)", "must be between -40 and 60 °C (water: 0 to 60 °C)")));
    }
    let level = if medium.is_water() { p.num("depth", 0.5)? } else { p.num("altitude", 0.0)? };
    if level < 0.0 {
        return Err(bad(if medium.is_water() { "depth" } else { "altitude" }, tr!("darf nicht negativ sein", "must not be negative")));
    }
    let speed = p.pos("speed", 15.0)?;
    Ok((Fluid::new(medium, temp, level), speed))
}

/// How the section is chosen: a NACA code, or automatically for the conditions.
enum Source {
    Code(Foil),
    Auto { use_: Use, design_cl: f64, t_min: f64, t_max: f64 },
}

fn source(p: &P, default_cl: f64) -> Result<Source, Fail> {
    match p.text("section_source", "auto")? {
        "naca" => Ok(Source::Code(Foil::parse(p.text("naca", "2412")?).map_err(|e| bad("naca", e))?)),
        "auto" => {
            let use_ = match p.text("purpose", "lifting")? {
                "lifting" => Use::Lifting,
                "symmetric" => Use::Symmetric,
                other => return Err(bad("purpose", tr!(format!("unbekannte Verwendung `{other}`"), format!("unknown purpose `{other}`")))),
            };
            let design_cl = if use_ == Use::Symmetric { 0.0 } else { p.num("design_cl", default_cl)? };
            if !(-0.5..=1.6).contains(&design_cl) {
                return Err(bad("design_cl", tr!("muss zwischen -0,5 und 1,6 liegen", "must be between -0.5 and 1.6")));
            }
            let t_min = p.num("t_min", 8.0)? / 100.0;
            let t_max = p.num("t_max", 15.0)? / 100.0;
            if !(0.03..=0.30).contains(&t_min) || !(0.03..=0.30).contains(&t_max) || t_min > t_max {
                return Err(bad("t_max", tr!("Dickengrenzen müssen 3 bis 30 % sein, Minimum ≤ Maximum", "thickness limits must be 3 to 30 %, minimum ≤ maximum")));
            }
            Ok(Source::Auto { use_, design_cl, t_min, t_max })
        }
        other => Err(bad("section_source", tr!(format!("unbekannte Auswahl `{other}`"), format!("unknown choice `{other}`")))),
    }
}

/// The section and its analysis at the operating point.
struct Section {
    foil: Foil,
    choice: Choice,
    auto: bool,
    design_cl: f64,
}

fn resolve(src: &Source, design_cl_for_code: f64, re: f64, sigma: f64) -> Section {
    match *src {
        Source::Code(f) => Section {
            foil: f,
            choice: design::finish(f, design_cl_for_code, sigma, Vec::new()),
            auto: false,
            design_cl: design_cl_for_code,
        },
        Source::Auto { use_, design_cl, t_min, t_max } => {
            let choice = design::choose(&Requirement { use_, design_cl, reynolds: re, sigma, t_min, t_max });
            Section { foil: choice.foil, choice, auto: true, design_cl }
        }
    }
}

/// `flow_speed`: the fastest relative flow the section sees (for a rotor the blade tip), used for
/// the Mach number.
fn report(sec: &Section, fl: &Fluid, flow_speed: f64, re: f64, sigma: f64) -> Value {
    let mach = flow_speed / fl.a;
    let mut notes = sec.choice.notes.clone();
    if fl.medium == Medium::Air && mach > 0.3 {
        notes.push(tr!(
            format!("Mach {}: ab etwa 0,3 spielt Kompressibilität eine Rolle; gerechnet wird inkompressibel.", dec(mach, 2)),
            format!("Mach {}: from about 0.3 compressibility matters; the analysis is incompressible.", dec(mach, 2))
        ));
    }
    if re < 1e5 {
        notes.push(tr!("Kleine Reynoldszahl: laminare Ablöseblasen wahrscheinlich; dünne, gewölbte Profile und Turbulatoren helfen.", "Low Reynolds number: laminar separation bubbles are likely; thin, cambered sections and turbulators help.").into());
    }
    json!({
        "section": sec.foil.name(),
        "chosen_automatically": sec.auto,
        "design_cl": round(sec.design_cl, 3),
        "alpha_at_design_cl_deg": round(sec.choice.alpha, 2),
        "cp_min": round(sec.choice.cp_min, 3),
        "cp_min_at_x_c": round(sec.choice.cp_min_x, 3),
        "reynolds": re.round(),
        "mach": round(mach, 3),
        "cavitation_number": if sigma.is_finite() { json!(round(sigma, 3)) } else { Value::Null },
        "cavitation_free": sec.choice.cavitation_free,
        "worst_peak_in_range": round(sec.choice.worst_peak, 3),
        "fluid": {"density_kg_m3": round(fl.rho, 2), "kinematic_viscosity_m2_s": fl.nu},
        "notes": notes,
        "method": tr!("Reibungsfreies Hess-Smith-Panelverfahren; keine Widerstands- oder Abrissberechnung.", "Inviscid Hess-Smith panel method; no drag or stall prediction."),
    })
}

fn round(v: f64, d: i32) -> f64 {
    let f = 10f64.powi(d);
    // `+ 0.0` turns a rounded -0.0 into 0.0, so reports never show "-0".
    (v * f).round() / f + 0.0
}

// ---------------------------------------------------------------------------------------------
// Sketches

fn plane(origin: [f64; 3], x: [f64; 3], y: [f64; 3]) -> Value {
    let r = |v: [f64; 3]| json!([round(v[0], 6), round(v[1], 6), round(v[2], 6)]);
    json!({"origin": r(origin), "x_dir": r(x), "y_dir": r(y)})
}

/// One sketch holding a closed foil outline: a fit point spline around the section and a line
/// across the trailing edge, tied to the spline's ends. Returns the sketch id for lofts.
fn section_sketch(cad: &mut dyn Cad, plane: Value, pts: &[[f64; 2]], name: Option<&str>) -> Result<Value, Fail> {
    let mut args = json!({"plane": plane, "project_edges": false});
    if let Some(n) = name {
        args["name"] = json!(n);
    }
    let r = cad.run("sketch.create", &args)?;
    let id = sketch_id(&r).ok_or_else(|| Fail::Host(tr!(format!("sketch.create: keine Skizzen-ID in der Antwort {}", short(&r)), format!("sketch.create: no sketch id in the reply {}", short(&r)))))?;
    let points: Vec<Value> = pts.iter().map(|q| json!([round(q[0], 5), round(q[1], 5)])).collect();
    // Creating commands answer `created: {points, curves, constraints, dimensions}`. Tie the
    // trailing-edge line to the spline's two ends, so the outline is one closed profile. Should
    // the reply name no curve, draw the line through the very same coordinates instead: the app
    // joins a new point landing exactly on an existing one (`connect`, default true).
    let r = cad.run("sketch.spline.fit_point", &json!({"points": points}))?;
    let ends = match first_curve(&r) {
        Some(curve) => json!([format!("{curve}.end"), format!("{curve}.start")]),
        None => json!([points[points.len() - 1], points[0]]),
    };
    cad.run("sketch.line", &json!({"points": ends}))?;
    cad.run("sketch.finish", &json!({}))?;
    Ok(id)
}

/// The new sketch's id from a `sketch.create` reply: `{"sketch": 3}`, `{"sketch": {"id": 3}}`,
/// `{"id": 3}` or inside `created`.
fn sketch_id(r: &Value) -> Option<Value> {
    let pick = |v: &Value| -> Option<Value> {
        match v {
            Value::Number(_) | Value::String(_) => Some(v.clone()),
            Value::Object(o) => o.get("id").filter(|x| x.is_number() || x.is_string()).cloned(),
            _ => None,
        }
    };
    r.get("sketch")
        .and_then(pick)
        .or_else(|| r.get("created").and_then(|c| c.get("sketch")).and_then(pick))
        .or_else(|| r.get("id").and_then(pick))
}

/// The first curve id a creating sketch command added, from `created.curves` (or `curves`).
fn first_curve(r: &Value) -> Option<String> {
    let list = r.get("created").and_then(|c| c.get("curves")).or_else(|| r.get("curves"))?;
    match list.as_array()?.first()? {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        Value::Object(o) => o.get("id").and_then(|v| v.as_str().map(String::from).or_else(|| v.as_i64().map(|n| n.to_string()))),
        _ => None,
    }
}

fn short(v: &Value) -> String {
    let s = v.to_string();
    if s.chars().count() > 200 { format!("{}…", s.chars().take(200).collect::<String>()) } else { s }
}

fn points_per_side(p: &P) -> Result<usize, Fail> {
    Ok(p.int("points", 60, 20, 200)? as usize)
}

// ---------------------------------------------------------------------------------------------
// Entries

/// Profil einfügen: one section in a sketch on a main plane.
pub fn entry_profile(cad: &mut dyn Cad, params: &Value) -> Result<Value, Fail> {
    let p = P(params);
    let (fl, speed) = fluid(&p)?;
    let chord = p.pos("chord", 100.0)?;
    let src = source(&p, 0.4)?;
    let re = fl.reynolds(speed, chord / 1000.0);
    let sigma = fl.sigma(speed);
    let sec = resolve(&src, p.num("design_cl", 0.4)?, re, sigma);
    let offset = p.num("offset", 0.0)?;
    let pl = match p.text("plane", "XZ")? {
        "XY" => plane([0.0, 0.0, offset], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
        "XZ" => plane([0.0, offset, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]),
        "YZ" => plane([offset, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]),
        other => return Err(bad("plane", tr!(format!("unbekannte Ebene `{other}`"), format!("unknown plane `{other}`")))),
    };
    let pivot = p.num("pivot", 25.0)? / 100.0;
    let angle = p.num("angle", 0.0)?;
    let flip = p.flag("flip", false)?;
    let pts = foil::place(&sec.foil.outline(points_per_side(&p)?), chord, pivot, angle, flip, [0.0, 0.0]);
    let name = format!("{} c{}", sec.foil.name(), round(chord, 1));
    let sketch = section_sketch(cad, pl, &pts, Some(&name))?;
    let mut out = report(&sec, &fl, speed, re, sigma);
    out["sketch"] = sketch;
    out["chord_mm"] = json!(chord);
    Ok(out)
}

/// Flügel / Finne / Strebe: sections along the span (+Y), lofted into a body.
pub fn entry_wing(cad: &mut dyn Cad, params: &Value) -> Result<Value, Fail> {
    let p = P(params);
    let (fl, speed) = fluid(&p)?;
    let root = p.pos("root_chord", 200.0)?;
    let tip = p.pos("tip_chord", 120.0)?;
    let span = p.pos("span", 600.0)?;
    let elliptic = match p.text("planform", "tapered")? {
        "tapered" => false,
        "elliptic" => true,
        other => return Err(bad("planform", tr!(format!("unbekannter Grundriss `{other}`"), format!("unknown planform `{other}`")))),
    };
    let sweep = p.num("sweep", 0.0)?;
    let washout = p.num("washout", 0.0)?;
    let dihedral = p.num("dihedral", 0.0)?;
    if sweep.abs() >= 60.0 || dihedral.abs() >= 45.0 || washout.abs() > 15.0 {
        return Err(bad("sweep", tr!("Pfeilung höchstens ±60°, V-Form ±45°, Schränkung ±15°", "sweep at most ±60°, dihedral ±45°, washout ±15°")));
    }
    if elliptic && tip > root {
        return Err(bad("tip_chord", tr!("beim elliptischen Grundriss darf die Randtiefe nicht größer als die Wurzeltiefe sein", "with an elliptic planform the tip chord must not exceed the root chord")));
    }
    let n = p.int("sections", 5, 2, 12)? as usize;
    let mirror = p.flag("mirror", false)?;
    let body = p.text("body_name", tr!("Flügel", "Wing"))?.trim().to_string();
    if body.is_empty() {
        return Err(bad("body_name", tr!("darf nicht leer sein", "must not be empty")));
    }

    let chord_at = |y: f64| -> f64 {
        let s = y / span;
        if elliptic { (root * (1.0 - s * s).max(0.0).sqrt()).max(tip) } else { root + (tip - root) * s }
    };
    let ys: Vec<f64> = (0..n)
        .map(|i| {
            let s = i as f64 / (n - 1) as f64;
            span * if elliptic { (s * std::f64::consts::PI / 2.0).sin() } else { s }
        })
        .collect();
    let mean_chord: f64 = ys.iter().map(|&y| chord_at(y)).sum::<f64>() / n as f64;
    let re = fl.reynolds(speed, mean_chord / 1000.0);
    let sigma = fl.sigma(speed);
    let src = source(&p, 0.4)?;
    let sec = resolve(&src, p.num("design_cl", 0.4)?, re, sigma);
    let outline = sec.foil.outline(points_per_side(&p)?);

    let side = |sign: f64, cad: &mut dyn Cad, skip_root: bool| -> Result<Vec<Value>, Fail> {
        let mut ids = Vec::new();
        for (i, &y) in ys.iter().enumerate() {
            if skip_root && i == 0 {
                continue;
            }
            cad.progress(i as f32 / n as f32, tr!("Profilschnitte", "Sections"));
            let c = chord_at(y);
            let x_qc = y * sweep.to_radians().tan();
            let z = y * dihedral.to_radians().tan();
            let twist = washout * y / span;
            let pts = foil::place(&outline, c, 0.25, twist, false, [x_qc, z]);
            let pl = plane([0.0, sign * y, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
            ids.push(section_sketch(cad, pl, &pts, None)?);
        }
        Ok(ids)
    };
    let right = side(1.0, cad, false)?;
    let sections: Vec<Value> = right.iter().map(|id| json!({"sketch": id})).collect();
    cad.run("solid.loft", &json!({"sections": sections, "operation": "new", "body_name": body, "name": body}))?;
    if mirror {
        let left = side(-1.0, cad, true)?;
        let mut sections = vec![json!({"sketch": right[0]})];
        sections.extend(left.iter().map(|id| json!({"sketch": id})));
        cad.run(
            "solid.loft",
            &json!({"sections": sections, "operation": "join", "targets": [body], "name": tr!(format!("{body} links"), format!("{body} left"))}),
        )?;
    }
    let area_half: f64 = ys.windows(2).map(|w| 0.5 * (chord_at(w[0]) + chord_at(w[1])) * (w[1] - w[0])).sum();
    let area = area_half * if mirror { 2.0 } else { 1.0 };
    let full_span = span * if mirror { 2.0 } else { 1.0 };
    let q = 0.5 * fl.rho * speed * speed;
    let mut out = report(&sec, &fl, speed, re, sigma);
    out["body"] = json!(body);
    out["area_mm2"] = json!(area.round());
    out["aspect_ratio"] = json!(round(full_span * full_span / area, 2));
    out["mean_chord_mm"] = json!(round(mean_chord, 1));
    // Section lift at the design lift coefficient over the planform area (no 3D correction).
    out["lift_estimate_n"] = json!(round(q * area / 1e6 * sec.design_cl, 1));
    out["lift_estimate_note"] = json!(tr!("2D-Profilauftrieb × Fläche; ein endlicher Flügel trägt beim gleichen Winkel weniger.", "2D section lift × area; a finite wing lifts less at the same angle."));
    Ok(out)
}

/// Rotorblatt: turbine (Schmitz optimum) or propeller blades about the Z axis, with a hub.
pub fn entry_rotor(cad: &mut dyn Cad, params: &Value) -> Result<Value, Fail> {
    let p = P(params);
    let (fl, speed) = fluid(&p)?;
    let turbine = match p.text("kind", "turbine")? {
        "turbine" => true,
        "propeller" => false,
        other => return Err(bad("kind", tr!(format!("unbekannte Art `{other}`"), format!("unknown kind `{other}`")))),
    };
    let blades = p.int("blades", 3, 1, 6)? as u32;
    let radius = p.pos("radius", 500.0)?;
    let hub_r = p.pos("hub_radius", 50.0)?;
    if hub_r >= 0.6 * radius {
        return Err(bad("hub_radius", tr!("muss kleiner als 60 % des Radius sein", "must be less than 60 % of the radius")));
    }
    let n = p.int("sections", 8, 3, 10)? as usize;
    let with_hub = p.flag("hub", true)?;
    let body = p.text("body_name", if turbine { "Rotor" } else { "Propeller" })?.trim().to_string();
    if body.is_empty() {
        return Err(bad("body_name", tr!("darf nicht leer sein", "must not be empty")));
    }
    // Each section is four host calls; the default host budget is 256 calls per run.
    if blades as usize * (4 * n + 1) + 4 > 256 {
        return Err(bad("sections", tr!(format!("{blades} Blätter × {n} Schnitte sind mehr, als ein Aufruf zeichnen darf; weniger Schnitte wählen"), format!("{blades} blades × {n} sections is more than one run may draw; choose fewer sections"))));
    }
    let design_cl = p.num("design_cl", 0.8)?;
    if !(0.2..=1.4).contains(&design_cl) {
        return Err(bad("design_cl", tr!("muss für ein Blatt zwischen 0,2 und 1,4 liegen", "must be between 0.2 and 1.4 for a blade")));
    }
    // The blade starts inside the hub so the loft joins it.
    let root_r = if with_hub { hub_r * 0.8 } else { hub_r };
    let (omega, tsr, rpm, max_chord) = if turbine {
        let tsr = p.pos("tsr", 6.0)?;
        if !(1.0..=12.0).contains(&tsr) {
            return Err(bad("tsr", tr!("muss zwischen 1 und 12 liegen", "must be between 1 and 12")));
        }
        let omega = tsr * speed / (radius / 1000.0);
        (omega, tsr, omega * 60.0 / (2.0 * std::f64::consts::PI), 0.0)
    } else {
        let rpm = p.pos("rpm", 3000.0)?;
        let omega = rpm * 2.0 * std::f64::consts::PI / 60.0;
        (omega, omega * radius / 1000.0 / speed, rpm, p.pos("max_chord", 60.0)?)
    };
    let stations_for = |alpha: f64| -> Vec<Station> {
        if turbine {
            design::turbine_stations(radius, root_r, blades, tsr, design_cl, alpha, n)
        } else {
            design::propeller_stations(radius, root_r, rpm, speed, max_chord, alpha, n)
        }
    };
    // Reynolds number at 75 % radius with the relative speed there; cavitation at the tip.
    let pre = stations_for(0.0);
    let r75 = 0.75 * radius;
    let c75 = interp(&pre, r75);
    let w75 = (speed * speed + (omega * r75 / 1000.0).powi(2)).sqrt();
    let w_tip = (speed * speed + (omega * radius / 1000.0).powi(2)).sqrt();
    let re = fl.reynolds(w75, c75 / 1000.0);
    let sigma = fl.sigma(w_tip);
    let src = match source(&p, design_cl)? {
        Source::Auto { use_: Use::Symmetric, .. } => return Err(bad("purpose", tr!("ein Rotorblatt braucht ein tragendes Profil", "a rotor blade needs a lifting section"))),
        Source::Auto { t_min, t_max, .. } => Source::Auto { use_: Use::Lifting, design_cl, t_min, t_max },
        s => s,
    };
    let sec = resolve(&src, design_cl, re, sigma);
    let st = stations_for(sec.choice.alpha);
    let outline = sec.foil.outline(points_per_side(&p)?);

    if with_hub {
        let axial: f64 = st.iter().map(|s| s.chord * s.beta.to_radians().sin().abs()).fold(0.0, f64::max);
        let len = (axial * 1.3).max(hub_r);
        cad.run(
            "solid.cylinder",
            &json!({"radius": round(hub_r, 4), "height": round(len, 4), "base": [0, 0, round(-len / 2.0, 4)], "axis": "Z",
                    "operation": "new", "body_name": body, "name": tr!(format!("{body} Nabe"), format!("{body} hub"))}),
        )?;
    }
    let mut bodies = Vec::new();
    for k in 0..blades {
        let th = 2.0 * std::f64::consts::PI * k as f64 / blades as f64;
        let (s, c) = th.sin_cos();
        let mut ids = Vec::new();
        for (i, stn) in st.iter().enumerate() {
            cad.progress((k as f32 + i as f32 / n as f32) / blades as f32, tr!("Blattschnitte", "Blade sections"));
            // Section plane at radius r on the blade axis (+Y turned by th about Z):
            // sketch x = direction of travel reversed (tangential), sketch y = +Z (axial).
            let pl = plane([-stn.r * s, stn.r * c, 0.0], [c, s, 0.0], [0.0, 0.0, 1.0]);
            let angle = if turbine { stn.beta } else { -stn.beta };
            let pts = foil::place(&outline, stn.chord, 0.3, angle, false, [0.0, 0.0]);
            ids.push(section_sketch(cad, pl, &pts, None)?);
        }
        let sections: Vec<Value> = ids.iter().map(|id| json!({"sketch": id})).collect();
        let name = tr!(format!("{body} Blatt {}", k + 1), format!("{body} blade {}", k + 1));
        let args = if with_hub {
            json!({"sections": sections, "operation": "join", "targets": [body], "name": name})
        } else {
            bodies.push(name.clone());
            json!({"sections": sections, "operation": "new", "body_name": name, "name": name})
        };
        cad.run("solid.loft", &args)?;
    }
    let mut out = report(&sec, &fl, w_tip, re, sigma);
    if !turbine && st.iter().any(|s| s.beta <= 0.0) {
        out["notes"].as_array_mut().unwrap().push(json!(tr!(
            "Steigung außen null oder negativ: Die Fahrt ist für diese Drehzahl sehr klein. Ohne induzierte Geschwindigkeit wird der Standschub-Fall nicht sinnvoll ausgelegt; eine realistische Fahrt eingeben.",
            "Pitch near the tip is zero or negative: the advance speed is very low for this rpm. Without induced velocity the static-thrust case is not designed sensibly; enter a realistic advance speed."
        )));
    }
    out["kind"] = json!(if turbine { "turbine" } else { "propeller" });
    out["bodies"] = if with_hub { json!([body]) } else { json!(bodies) };
    out["rpm"] = json!(round(rpm, 1));
    out["tip_speed_ratio"] = json!(round(tsr, 2));
    out["tip_speed_m_s"] = json!(round(omega * radius / 1000.0, 2));
    out["stations"] = json!(st
        .iter()
        .map(|s| json!({"r_mm": round(s.r, 1), "chord_mm": round(s.chord, 2), "inflow_deg": round(s.phi, 2), "pitch_deg": round(s.beta, 2)}))
        .collect::<Vec<_>>());
    if turbine {
        let area = std::f64::consts::PI * (radius / 1000.0).powi(2);
        out["power_available_w"] = json!(round(0.5 * fl.rho * area * speed.powi(3), 1));
        out["power_betz_limit_w"] = json!(round(0.5 * fl.rho * area * speed.powi(3) * 16.0 / 27.0, 1));
        out["rotation"] = json!(tr!("gegen den Uhrzeigersinn von +Z gesehen; Anströmung in +Z-Richtung", "counter-clockwise seen from +Z; flow in +Z direction"));
    } else {
        out["rotation"] = json!(tr!("gegen den Uhrzeigersinn von +Z gesehen; Schub in +Z-Richtung", "counter-clockwise seen from +Z; thrust in +Z direction"));
        out["geometric_pitch_mm_at_75pct"] = json!(round(2.0 * std::f64::consts::PI * r75 * interp_beta(&st, r75).to_radians().tan(), 1));
    }
    Ok(out)
}

fn interp(st: &[Station], r: f64) -> f64 {
    for w in st.windows(2) {
        if r >= w[0].r && r <= w[1].r {
            let f = (r - w[0].r) / (w[1].r - w[0].r);
            return w[0].chord + f * (w[1].chord - w[0].chord);
        }
    }
    st.last().map(|s| s.chord).unwrap_or(0.0)
}

fn interp_beta(st: &[Station], r: f64) -> f64 {
    for w in st.windows(2) {
        if r >= w[0].r && r <= w[1].r {
            let f = (r - w[0].r) / (w[1].r - w[0].r);
            return w[0].beta + f * (w[1].beta - w[0].beta);
        }
    }
    st.last().map(|s| s.beta).unwrap_or(0.0)
}

/// Profil analysieren: the report alone, no geometry.
pub fn entry_analyze(params: &Value) -> Result<Value, Fail> {
    let p = P(params);
    let (fl, speed) = fluid(&p)?;
    let chord = p.pos("chord", 100.0)?;
    let src = source(&p, 0.4)?;
    let re = fl.reynolds(speed, chord / 1000.0);
    let sigma = fl.sigma(speed);
    let sec = resolve(&src, p.num("design_cl", 0.4)?, re, sigma);
    let a = panel::Analysis::new(&sec.foil.outline(design::FINAL_N));
    let polar: Vec<Value> = (-4..=10)
        .step_by(2)
        .map(|al| {
            let al = al as f64;
            let (cp, _) = a.cp_min(al);
            json!({"alpha_deg": al, "cl": round(a.cl(al), 3), "cp_min": round(cp, 3)})
        })
        .collect();
    let mut out = report(&sec, &fl, speed, re, sigma);
    out["chord_mm"] = json!(chord);
    out["inviscid_polar"] = json!(polar);
    Ok(out)
}

pub fn dispatch(cad: &mut dyn Cad, entry: &str, params: &Value) -> Result<Value, Fail> {
    match entry {
        "profile" => entry_profile(cad, params),
        "wing" => entry_wing(cad, params),
        "rotor" => entry_rotor(cad, params),
        "analyze" => entry_analyze(params),
        _ => Err(bad("entry", tr!(format!("kein Eintrag `{entry}`"), format!("no entry `{entry}`")))),
    }
}

// ---------------------------------------------------------------------------------------------
// WebAssembly component boundary

#[cfg(target_arch = "wasm32")]
mod component {
    wit_bindgen::generate!({ path: "wit", world: "command-plugin" });

    use super::{Cad, Fail};
    use craft::plugin::types::{CommandFailure, FieldFailure, PluginError};
    use craft::plugin::{commands, control};
    use exports::craft::plugin::entry::Guest;
    use serde_json::Value;

    struct Host;

    impl Cad for Host {
        fn run(&mut self, command: &str, args: &Value) -> Result<Value, Fail> {
            let reply = commands::run(command, &args.to_string()).map_err(|e| Fail::Host(describe(command, e)))?;
            Ok(serde_json::from_str(&reply).unwrap_or(Value::Null))
        }
        fn progress(&mut self, fraction: f32, message: &str) {
            control::progress(fraction, message);
        }
    }

    fn describe(command: &str, e: PluginError) -> String {
        match e {
            PluginError::CommandFailed(f) => format!("{}: {}", f.command, f.reason),
            other => format!("{command}: {other:?}"),
        }
    }

    struct Plugin;

    impl Guest for Plugin {
        fn execute(entry: String, params: String) -> Result<String, PluginError> {
            let params: Value = serde_json::from_str(&params).map_err(|e| {
                PluginError::InvalidInput(FieldFailure { field: "params".into(), reason: e.to_string() })
            })?;
            match super::dispatch(&mut Host, &entry, &params) {
                Ok(v) => Ok(v.to_string()),
                Err(Fail::Input(field, reason)) => Err(PluginError::InvalidInput(FieldFailure { field, reason })),
                Err(Fail::Host(reason)) => {
                    Err(PluginError::CommandFailed(CommandFailure { command: "foil-forge".into(), reason }))
                }
            }
        }
    }

    export!(Plugin);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Records every command and answers like the host would for the ones the builders read.
    #[derive(Default)]
    struct Recorder {
        calls: Vec<(String, Value)>,
        next_sketch: u64,
    }

    impl Cad for Recorder {
        fn run(&mut self, command: &str, args: &Value) -> Result<Value, Fail> {
            self.calls.push((command.to_string(), args.clone()));
            if command == "sketch.create" {
                self.next_sketch += 1;
                return Ok(json!({"sketch": self.next_sketch}));
            }
            if command == "sketch.spline.fit_point" {
                // As documented: `created: {points, curves, constraints, dimensions}`.
                let c = format!("c{}", self.calls.len());
                return Ok(json!({"created": {"points": [], "curves": [c], "constraints": [], "dimensions": []}}));
            }
            Ok(json!({}))
        }
    }

    fn count(r: &Recorder, cmd: &str) -> usize {
        r.calls.iter().filter(|(c, _)| c == cmd).count()
    }

    #[test]
    fn profile_draws_one_closed_outline() {
        let mut r = Recorder::default();
        let out = entry_profile(&mut r, &json!({"section_source": "naca", "naca": "2412", "chord": 150, "medium": "air", "speed": 20})).unwrap();
        assert_eq!(out["section"], "NACA 2412");
        assert_eq!(count(&r, "sketch.create"), 1);
        assert_eq!(count(&r, "sketch.spline.fit_point"), 1);
        assert_eq!(count(&r, "sketch.line"), 1);
        let pts = r.calls[1].1["points"].as_array().unwrap();
        assert_eq!(pts.len(), 121);
        // Chord 150 mm from pivot 25 %: leading edge at -37.5, trailing edge at +112.5.
        let xs: Vec<f64> = pts.iter().map(|p| p[0].as_f64().unwrap()).collect();
        let min = xs.iter().cloned().fold(f64::MAX, f64::min);
        let max = xs.iter().cloned().fold(f64::MIN, f64::max);
        assert!((min + 37.5).abs() < 0.05 && (max - 112.5).abs() < 0.05, "{min} {max}");
        assert_eq!(r.calls[2].1["points"], json!(["c2.end", "c2.start"]));
        // Reynolds number for 20 m/s, 0.15 m in air at 15 °C: about 2.05e5.
        let re = out["reynolds"].as_f64().unwrap();
        assert!((re - 2.05e5).abs() < 0.05e5, "{re}");
    }

    #[test]
    fn texts_follow_the_build_language() {
        let mut r = Recorder::default();
        let out = entry_wing(&mut r, &json!({"section_source": "naca", "naca": "0012", "sections": 2, "mirror": true})).unwrap();
        let e = entry_wing(&mut Recorder::default(), &json!({"body_name": " "})).unwrap_err();
        let Fail::Input(_, reason) = e else { panic!() };
        let left = &r.calls.iter().filter(|(c, _)| c == "solid.loft").last().unwrap().1["name"];
        if EN {
            assert_eq!(out["body"], "Wing");
            assert_eq!(reason, "must not be empty");
            assert_eq!(left, "Wing left");
            assert_eq!(dec(0.25, 2), "0.25");
        } else {
            assert_eq!(out["body"], "Flügel");
            assert_eq!(reason, "darf nicht leer sein");
            assert_eq!(left, "Flügel links");
            assert_eq!(dec(0.25, 2), "0,25");
        }
    }

    #[test]
    fn replies_are_read_in_every_documented_shape() {
        assert_eq!(sketch_id(&json!({"sketch": 4})), Some(json!(4)));
        assert_eq!(sketch_id(&json!({"sketch": {"id": 5, "name": "Skizze5"}})), Some(json!(5)));
        assert_eq!(sketch_id(&json!({"created": {"sketch": 6}})), Some(json!(6)));
        assert_eq!(sketch_id(&json!({"id": "7"})), Some(json!("7")));
        assert_eq!(sketch_id(&json!({"ok": true})), None);
        assert_eq!(first_curve(&json!({"created": {"curves": ["s3"]}})).as_deref(), Some("s3"));
        assert_eq!(first_curve(&json!({"curves": [12]})).as_deref(), Some("12"));
        assert_eq!(first_curve(&json!({"created": {"curves": []}})), None);
    }

    /// A host whose spline reply names no curve: the trailing-edge line goes through the spline's
    /// own end coordinates, so the app joins it to them.
    struct NoCurveIds(Vec<(String, Value)>);
    impl Cad for NoCurveIds {
        fn run(&mut self, command: &str, args: &Value) -> Result<Value, Fail> {
            self.0.push((command.to_string(), args.clone()));
            Ok(if command == "sketch.create" { json!({"sketch": {"id": 1}}) } else { json!({}) })
        }
    }

    #[test]
    fn trailing_edge_closes_by_coordinates_without_curve_ids() {
        let mut h = NoCurveIds(Vec::new());
        entry_profile(&mut h, &json!({"section_source": "naca", "naca": "0012"})).unwrap();
        let spline = &h.0[1].1["points"];
        let line = &h.0[2].1["points"];
        let n = spline.as_array().unwrap().len();
        assert_eq!(line[0], spline[n - 1]);
        assert_eq!(line[1], spline[0]);
    }

    #[test]
    fn missing_sketch_id_is_a_clear_error() {
        struct Empty;
        impl Cad for Empty {
            fn run(&mut self, _c: &str, _a: &Value) -> Result<Value, Fail> {
                Ok(json!({}))
            }
        }
        let e = entry_profile(&mut Empty, &json!({"section_source": "naca", "naca": "0012"})).unwrap_err();
        assert!(matches!(e, Fail::Host(m) if m.contains("sketch.create")));
    }

    #[test]
    fn wing_mirrored_lofts_share_the_root() {
        let mut r = Recorder::default();
        let out = entry_wing(
            &mut r,
            &json!({"section_source": "auto", "purpose": "lifting", "design_cl": 0.5, "medium": "air", "speed": 12,
                    "root_chord": 180, "tip_chord": 100, "span": 500, "sections": 4, "mirror": true, "washout": 2, "sweep": 5}),
        )
        .unwrap();
        assert_eq!(count(&r, "sketch.create"), 7);
        assert_eq!(count(&r, "solid.loft"), 2);
        let lofts: Vec<&Value> = r.calls.iter().filter(|(c, _)| c == "solid.loft").map(|(_, a)| a).collect();
        assert_eq!(lofts[0]["sections"][0]["sketch"], lofts[1]["sections"][0]["sketch"]);
        assert_eq!(lofts[1]["operation"], "join");
        assert!(out["aspect_ratio"].as_f64().unwrap() > 5.0);
        // Tip section plane at -500 on the left side.
        let last_plane = &r.calls.iter().filter(|(c, _)| c == "sketch.create").last().unwrap().1["plane"];
        assert_eq!(last_plane["origin"][1].as_f64().unwrap(), -500.0);
    }

    #[test]
    fn rotor_with_hub_joins_every_blade() {
        let mut r = Recorder::default();
        let out = entry_rotor(
            &mut r,
            &json!({"kind": "turbine", "blades": 3, "radius": 600, "hub_radius": 60, "sections": 6, "tsr": 6,
                    "design_cl": 0.9, "medium": "air", "speed": 8, "section_source": "auto"}),
        )
        .unwrap();
        assert_eq!(count(&r, "solid.cylinder"), 1);
        assert_eq!(count(&r, "solid.loft"), 3);
        assert_eq!(count(&r, "sketch.create"), 18);
        assert!(r.calls.len() <= 256);
        let rpm = out["rpm"].as_f64().unwrap();
        // 6 * 8 m/s / 0.6 m = 80 rad/s = 764 rpm.
        assert!((rpm - 763.9).abs() < 1.0, "{rpm}");
    }

    #[test]
    fn rotor_refuses_too_many_host_calls() {
        let mut r = Recorder::default();
        let e = entry_rotor(&mut r, &json!({"blades": 6, "sections": 11})).unwrap_err();
        assert!(matches!(e, Fail::Input(f, _) if f == "sections"));
    }

    #[test]
    fn propeller_pitch_is_negative_in_sketch() {
        let mut r = Recorder::default();
        let out = entry_rotor(
            &mut r,
            &json!({"kind": "propeller", "blades": 2, "radius": 120, "hub_radius": 15, "sections": 5, "rpm": 6000,
                    "speed": 10, "max_chord": 25, "medium": "air", "section_source": "naca", "naca": "4412", "design_cl": 0.6}),
        )
        .unwrap();
        let p = out["geometric_pitch_mm_at_75pct"].as_f64().unwrap();
        // Advance per turn 10 m/s / 100 rev/s = 100 mm; pitch is a bit more with the angle of attack.
        assert!(p > 100.0 && p < 250.0, "{p}");
        // Mach from the blade tip's relative speed (75.4 m/s at the tip, 10 m/s forward), not the 10 m/s fahrt.
        let mach = out["mach"].as_f64().unwrap();
        assert!((mach - 0.223).abs() < 0.005, "{mach}");
    }

    #[test]
    fn analyze_returns_polar() {
        let out = entry_analyze(&json!({"section_source": "naca", "naca": "0012", "medium": "fresh_water", "speed": 5, "depth": 1})).unwrap();
        assert_eq!(out["inviscid_polar"].as_array().unwrap().len(), 8);
        assert!(out["cavitation_number"].as_f64().unwrap() > 5.0);
    }
}
