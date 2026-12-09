//! Print Threads with Clearance – SolidCraft plugin for 3D-printable threads.
//!
//! Automates the workaround for FDM-printed threads:
//! * custom V threads with a flat flank angle (90° by default) instead of 60°,
//! * clearance per side: internal thread major diameter + 2·c, bolt − 2·c,
//! * modeled geometry, chamfers at both free ends, optionally down to a blind-hole bottom,
//! * a check that enough flank engagement is left after the clearance,
//! * calibration test piece: one bolt and three nuts with graded clearance.

wit_bindgen::generate!({
    world: "plugin",
    path: "wit",
});

use craft::plugin::commands;
use craft::plugin::control;
use craft::plugin::types::{CommandFailure, FieldFailure, PluginError};
use exports::craft::plugin::entry::Guest;
use serde_json::{json, Value};
use std::f64::consts::PI;

struct Plugin;

impl Guest for Plugin {
    fn execute(entry: String, params: String) -> Result<String, PluginError> {
        let p: Value = if params.trim().is_empty() {
            json!({})
        } else {
            serde_json::from_str(&params).map_err(|e| invalid("params", &e.to_string()))?
        };
        let out = match entry.as_str() {
            "thread" => thread_on_face(&p)?,
            "calibration" => calibration(&p)?,
            "bolt" => bolt(&p)?,
            "nut" => nut(&p)?,
            other => return Err(invalid("entry", &format!("unknown entry `{other}`"))),
        };
        Ok(out.to_string())
    }
}

export!(Plugin);

// ---------------------------------------------------------------- helpers

fn invalid(field: &str, reason: &str) -> PluginError {
    PluginError::InvalidInput(FieldFailure { field: field.into(), reason: reason.into() })
}

fn failed(command: &str, reason: &str) -> PluginError {
    PluginError::CommandFailed(CommandFailure { command: command.into(), reason: reason.into() })
}

fn run(cmd: &str, args: Value) -> Result<Value, PluginError> {
    let out = commands::run(cmd, &args.to_string())?;
    serde_json::from_str(&out).map_err(|e| failed(cmd, &format!("unreadable reply: {e}")))
}

fn check_cancel() -> Result<(), PluginError> {
    if control::cancelled() { Err(PluginError::Cancelled) } else { Ok(()) }
}

fn err_text(e: &PluginError) -> String {
    match e {
        PluginError::CommandFailed(f) => f.reason.clone(),
        PluginError::InvalidInput(f) | PluginError::InvalidManifest(f) => f.reason.clone(),
        PluginError::PermissionDenied(s)
        | PluginError::LimitExceeded(s)
        | PluginError::Trap(s)
        | PluginError::Unsupported(s) => s.clone(),
        PluginError::Cancelled => "cancelled".into(),
    }
}

fn num(p: &Value, key: &str, default: f64) -> f64 {
    p.get(key).and_then(Value::as_f64).unwrap_or(default)
}

fn text<'a>(p: &'a Value, key: &str, default: &'a str) -> &'a str {
    p.get(key).and_then(Value::as_str).unwrap_or(default)
}

fn flag(p: &Value, key: &str, default: bool) -> bool {
    p.get(key).and_then(Value::as_bool).unwrap_or(default)
}

/// ISO coarse threads (ISO 261): nominal diameter, pitch
const ISO: &[(f64, f64)] = &[
    (3.0, 0.5), (4.0, 0.7), (5.0, 0.8), (6.0, 1.0), (8.0, 1.25), (10.0, 1.5), (12.0, 1.75),
    (16.0, 2.0), (20.0, 2.5), (24.0, 3.0), (30.0, 3.5), (36.0, 4.0), (42.0, 4.5), (48.0, 5.0),
    (56.0, 5.5), (64.0, 6.0),
];

fn iso_size(size: &str) -> Option<(f64, f64)> {
    let d: f64 = size.strip_prefix('M')?.parse().ok()?;
    ISO.iter().find(|(dd, _)| (*dd - d).abs() < 1e-9).copied()
}

/// Coarse pitch for the diameter; for flat flanks (≥ 80°) 1.5×, rounded to 0.25 mm,
/// so enough flank is left after the clearance.
fn auto_pitch(d: f64, angle: f64) -> f64 {
    let iso = ISO.iter().rev().find(|(dd, _)| d + 0.3 >= *dd).map_or(0.5, |t| t.1);
    if angle >= 80.0 {
        ((iso * 1.5) / 0.25).round().max(2.0) * 0.25
    } else {
        iso
    }
}

/// Engagement depth of the basic profile per ISO 68-1 (5/8 H) for any flank angle, radial in mm.
fn flank_depth(pitch: f64, angle_deg: f64) -> f64 {
    0.625 * pitch / (2.0 * (angle_deg.to_radians() / 2.0).tan())
}

fn flank_angle(p: &Value) -> Result<f64, PluginError> {
    let a = match p.get("flank") {
        Some(Value::Number(n)) => n.as_f64().unwrap_or(90.0),
        _ => match text(p, "flank", "90") {
            "90" => 90.0,
            "60" => 60.0,
            "custom" => num(p, "flank_angle", 90.0),
            other => return Err(invalid("flank", &format!("unknown flank angle `{other}`"))),
        },
    };
    if !(20.0..=90.0).contains(&a) {
        return Err(invalid("flank_angle", "The flank angle must be between 20° and 90°."));
    }
    Ok(a)
}

fn pitch_for(p: &Value, size: &str, d: f64, angle: f64) -> f64 {
    match p.get("pitch").and_then(Value::as_f64) {
        Some(v) if v > 0.0 => v,
        _ => match iso_size(size) {
            Some((_, iso)) if angle < 80.0 => iso,
            _ => auto_pitch(d, angle),
        },
    }
}

/// Compact number (up to 3 decimals, no trailing zeros).
fn fmt(v: f64) -> String {
    let s = format!("{:.3}", v);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.to_string() }
}

fn designation(d: f64, pitch: f64, angle: f64) -> String {
    format!("Custom {}x{}x{}", fmt(d), fmt(pitch), fmt(angle))
}

/// Checks flank engagement between the thread and its mate (mate with `other` clearance).
/// Returns the engagement in percent.
fn check_overlap(
    pitch: f64, angle: f64, clearance: f64, other: f64, field: &str, hints: &mut Vec<String>,
) -> Result<f64, PluginError> {
    let depth = flank_depth(pitch, angle);
    let overlap = depth - clearance - other;
    let pct = (overlap / depth * 100.0).round();
    if overlap <= 0.15 * depth {
        return Err(invalid(field, &format!(
            "A clearance of {} mm leaves no load-bearing flank at pitch {} mm and {}° \
             (thread depth only {} mm per side). Choose a coarser pitch or less clearance.",
            fmt(clearance + other), fmt(pitch), fmt(angle), fmt(depth)
        )));
    }
    if overlap < 0.5 * depth {
        hints.push(format!(
            "Only {pct} % flank engagement left (thread depth {} mm, clearance {} mm): \
             the thread will be weak. Consider a coarser pitch or less clearance.",
            fmt(depth), fmt(clearance + other)
        ));
    }
    Ok(pct)
}

fn general_hints(hints: &mut Vec<String>, pitch: f64, angle: f64, d: f64) {
    if flank_depth(pitch, angle) < 0.4 {
        hints.push(format!(
            "Thread depth only {} mm per side: very fine for FDM (0.4 mm nozzle). Choose a coarser pitch.",
            fmt(flank_depth(pitch, angle))
        ));
    }
    if angle < 50.0 {
        hints.push("Flank angles below 50° give steep overhangs – 90° prints much cleaner without supports.".into());
    }
    if d < 5.0 {
        hints.push("FDM threads below Ø 5 mm carry very little load.".into());
    }
}

/// Pass notes and warnings from the solid.thread reply on to the user.
fn host_warnings(result: &Value, hints: &mut Vec<String>) {
    for key in ["warning", "warnings"] {
        match result.get(key) {
            Some(Value::String(s)) if !s.is_empty() => hints.push(format!("SolidCraft: {s}")),
            Some(Value::Array(a)) => {
                for w in a.iter().filter_map(Value::as_str) {
                    hints.push(format!("SolidCraft: {w}"));
                }
            }
            _ => {}
        }
    }
}

// ---------------------------------------------------------------- vectors

type V3 = [f64; 3];

fn v3(v: &Value) -> Option<V3> {
    let a = v.as_array()?;
    if a.len() != 3 {
        return None;
    }
    Some([a[0].as_f64()?, a[1].as_f64()?, a[2].as_f64()?])
}
fn sub(a: V3, b: V3) -> V3 { [a[0] - b[0], a[1] - b[1], a[2] - b[2]] }
fn add(a: V3, b: V3) -> V3 { [a[0] + b[0], a[1] + b[1], a[2] + b[2]] }
fn mul(a: V3, s: f64) -> V3 { [a[0] * s, a[1] * s, a[2] * s] }
fn dot(a: V3, b: V3) -> f64 { a[0] * b[0] + a[1] * b[1] + a[2] * b[2] }
fn len(a: V3) -> f64 { dot(a, a).sqrt() }
fn unit(a: V3) -> V3 { let l = len(a); if l > 0.0 { mul(a, 1.0 / l) } else { a } }

// ---------------------------------------------------------------- face analysis

struct Cyl {
    origin: V3,
    axis: V3,
    radius: f64,
}

struct FaceInfo {
    body: String,
    point: V3,
    radius: f64,
    /// Some(true) = hole, Some(false) = shaft, None = ambiguous
    internal: Option<bool>,
    from_near: V3,
    from_far: V3,
    length: f64,
    partial: bool,
}

fn parse_pick(p: &Value) -> Result<(String, V3, Option<u64>), PluginError> {
    let face = p.get("face").ok_or_else(|| invalid("face", "Please pick a cylindrical face."))?;
    let pick = match face {
        Value::Array(a) => a.first().cloned().unwrap_or(Value::Null),
        other => other.clone(),
    };
    let body = pick
        .get("body")
        .and_then(Value::as_str)
        .ok_or_else(|| invalid("face", "The pick has no body – please pick the face again."))?
        .to_string();
    let point = pick
        .get("point")
        .and_then(v3)
        .ok_or_else(|| invalid("face", "The pick has no point – please pick the face again."))?;
    Ok((body, point, pick.get("index").and_then(Value::as_u64)))
}

fn cyl_of(f: &Value) -> Option<Cyl> {
    let c = f.get("cylinder")?;
    let r = c.get("radius")?.as_f64()?;
    if r <= 0.0 {
        return None;
    }
    Some(Cyl { origin: v3(c.get("origin")?)?, axis: unit(v3(c.get("axis")?)?), radius: r })
}

fn radial_dist(c: &Cyl, p: V3) -> f64 {
    let d = sub(p, c.origin);
    len(sub(d, mul(c.axis, dot(d, c.axis))))
}

/// Angular coverage of a partial cylinder face from its centroid's distance to the axis:
/// ρ/r = sin(φ/2)/(φ/2). Full cylinder (ρ = 0) → 2π, half shell (2/π) → π.
fn angular_span(rho_over_r: f64) -> f64 {
    let q = rho_over_r.clamp(0.0, 1.0);
    let (mut lo, mut hi) = (1e-6_f64, PI);
    for _ in 0..50 {
        let x = 0.5 * (lo + hi);
        if x.sin() / x > q { lo = x } else { hi = x }
    }
    lo + hi
}

fn surface_name(f: &Value) -> &str {
    match f.get("surface_type").and_then(Value::as_str).unwrap_or("other") {
        "plane" => "a plane",
        "cone" => "a cone (chamfer/countersink)",
        "sphere" => "a sphere",
        "torus" => "a torus (fillet)",
        "spline" => "a freeform surface",
        _ => "not a cylinder",
    }
}

fn analyse_face(body: &str, point: V3, index: Option<u64>) -> Result<FaceInfo, PluginError> {
    let faces = run("model.faces", json!({ "body": body }))?;
    let list = faces
        .get("faces")
        .and_then(Value::as_array)
        .ok_or_else(|| failed("model.faces", "no face list"))?;

    // 1. the picked face: by index, else the nearest cylinder face
    let picked = index.and_then(|i| {
        list.iter().find(|f| f.get("index").and_then(Value::as_u64) == Some(i))
    });
    let cyl = match picked {
        Some(f) => cyl_of(f).ok_or_else(|| {
            invalid("face", &format!(
                "The picked face is {} – please pick a shaft surface or a hole wall.",
                surface_name(f)
            ))
        })?,
        None => {
            let mut best: Option<(f64, Cyl)> = None;
            for f in list {
                if let Some(c) = cyl_of(f) {
                    let e = (radial_dist(&c, point) - c.radius).abs();
                    if best.as_ref().map_or(true, |(b, _)| e < *b) {
                        best = Some((e, c));
                    }
                }
            }
            let (err, c) = best.ok_or_else(|| {
                invalid("face", "Please pick a cylindrical face (shaft surface or hole wall).")
            })?;
            if err > 0.05 {
                return Err(invalid("face",
                    "The picked point is not on a plain cylindrical face (is it already threaded?); please pick again."));
            }
            c
        }
    };

    // 2. Extent along the axis: one interval per coaxial face from area and angular coverage,
    //    then merge only the intervals connected to the picked point.
    let t_p = dot(sub(point, cyl.origin), cyl.axis);
    let mut parts: Vec<(f64, f64, f64)> = Vec::new(); // (lo, hi, phi)
    for f in list {
        let Some(c) = cyl_of(f) else { continue };
        let coaxial = (c.radius - cyl.radius).abs() < 1e-4
            && dot(c.axis, cyl.axis).abs() > 0.9999
            && radial_dist(&cyl, c.origin) < 1e-4;
        if !coaxial {
            continue;
        }
        let area = f.get("area").and_then(Value::as_f64).unwrap_or(0.0);
        let Some(cen) = f.get("centroid").and_then(v3) else { continue };
        if area <= 0.0 {
            continue;
        }
        let phi = angular_span(radial_dist(&cyl, cen) / cyl.radius);
        let l = area / (cyl.radius * phi);
        let t = dot(sub(cen, cyl.origin), cyl.axis);
        parts.push((t - l / 2.0, t + l / 2.0, phi));
    }
    let eps = 1e-3;
    let Some(seed) = parts.iter().position(|(lo, hi, _)| t_p >= lo - 0.05 && t_p <= hi + 0.05) else {
        return Err(invalid("face",
            "The picked face is not a plain cylinder – is it already threaded? \
             Edit an existing thread through its feature in the timeline."));
    };
    let (mut t_lo, mut t_hi) = (parts[seed].0, parts[seed].1);
    let mut used = vec![false; parts.len()];
    used[seed] = true;
    loop {
        let mut grew = false;
        for (i, (lo, hi, _)) in parts.iter().enumerate() {
            if !used[i] && *lo <= t_hi + eps && *hi >= t_lo - eps {
                used[i] = true;
                t_lo = t_lo.min(*lo);
                t_hi = t_hi.max(*hi);
                grew = true;
            }
        }
        if !grew {
            break;
        }
    }
    // angular coverage at the picked point
    let phi_at_pick: f64 = parts
        .iter()
        .zip(&used)
        .filter(|((lo, hi, _), u)| **u && t_p >= lo - 0.05 && t_p <= hi + 0.05)
        .map(|((_, _, phi), _)| phi)
        .sum();
    let partial = phi_at_pick < 1.9 * PI;
    let length = t_hi - t_lo;

    let radial = sub(sub(point, cyl.origin), mul(cyl.axis, t_p));
    let u = unit(radial);
    let at = |t: f64| add(add(cyl.origin, mul(cyl.axis, t)), mul(u, cyl.radius));
    let (near, far) = if (t_p - t_lo).abs() <= (t_hi - t_p).abs() { (t_lo, t_hi) } else { (t_hi, t_lo) };

    // 3. Internal or external: probe both sides of the face, never guess.
    let delta = (cyl.radius * 0.1).min(0.3);
    let cls = run(
        "inspect.classify_points",
        json!({ "body": body, "points": [add(point, mul(u, delta)), sub(point, mul(u, delta))] }),
    )?;
    let class = |i: usize| {
        cls.get("results")
            .and_then(|r| r.get(i))
            .and_then(|r| r.get("class"))
            .and_then(Value::as_str)
            .unwrap_or("")
    };
    let internal = match (class(0), class(1)) {
        ("inside", "outside") => Some(true),
        ("outside", "inside") => Some(false),
        _ => None,
    };

    Ok(FaceInfo {
        body: body.to_string(),
        point,
        radius: cyl.radius,
        internal,
        from_near: at(near),
        from_far: at(far),
        length,
        partial,
    })
}

// ---------------------------------------------------------------- core thread call

struct ThreadSpec {
    body: String,
    point: V3,
    from: V3,
    from_alt: Option<V3>,
    designation: String,
    chamfer: bool,
    to_bottom: bool,
    length: f64,
    hand: String,
    starts: i64,
    name: String,
}

fn thread_args(s: &ThreadSpec, from: Option<V3>, with_bottom: bool, with_tip: bool) -> Value {
    let mut a = json!({
        "name": s.name,
        "faces": [{ "body": s.body, "point": s.point }],
        "series": "custom",
        "designation": s.designation,
        "modeled": true,
        "hand": s.hand,
        "starts": s.starts,
        "tip": if s.chamfer && with_tip { "both" } else { "none" },
    });
    if let Some(f) = from {
        a["from"] = json!(f);
    }
    if s.length > 0.0 {
        a["extent"] = json!("length");
        a["length"] = json!(s.length);
    }
    if with_bottom {
        a["to_bottom"] = json!(true);
    }
    a
}

/// Runs solid.thread and falls back where the part or this SolidCraft version requires it:
/// to_bottom rejected → without; start end not free → other end → host chooses → no chamfer.
fn make_thread(s: &ThreadSpec, hints: &mut Vec<String>) -> Result<Value, PluginError> {
    let mut bottom = s.to_bottom;
    let mut tip = true;
    // start points in order: picked end, other end, host decides
    let mut froms: Vec<Option<V3>> = vec![Some(s.from)];
    if let Some(alt) = s.from_alt {
        froms.push(Some(alt));
    }
    froms.push(None);
    let mut fi = 0;
    for _ in 0..8 {
        check_cancel()?;
        match run("solid.thread", thread_args(s, froms[fi], bottom, tip)) {
            Ok(v) => {
                if fi > 0 {
                    hints.push("The picked end is not free: the thread starts at the other end of the face.".into());
                }
                if s.to_bottom && !bottom {
                    hints.push("\"To bottom\" was not possible: the thread ends just above the blind-hole bottom.".into());
                }
                if s.chamfer && !tip {
                    hints.push("No chamfer: neither end of the thread is free.".into());
                }
                host_warnings(&v, hints);
                return Ok(v);
            }
            Err(PluginError::Cancelled) => return Err(PluginError::Cancelled),
            Err(e) => {
                let t = err_text(&e);
                if bottom && t.contains("to_bottom") {
                    bottom = false;
                } else if t.contains("free end") && fi + 1 < froms.len() {
                    fi += 1;
                } else if t.contains("free end") && tip {
                    tip = false;
                    fi = 0;
                } else if t.contains("free end") {
                    return Err(failed("solid.thread",
                        "Neither end of the face is free (shoulder or bottom on both sides). \
                         Choose a shorter thread length or open the face at one end."));
                } else {
                    return Err(failed("solid.thread", &format!("Could not create the thread: {t}")));
                }
            }
        }
    }
    Err(failed("solid.thread", "Could not create the thread."))
}

// ---------------------------------------------------------------- entry: thread

fn thread_on_face(p: &Value) -> Result<Value, PluginError> {
    control::progress(0.1, "Measuring face");
    let (body, point, index) = parse_pick(p)?;
    let info = analyse_face(&body, point, index)?;

    if info.partial {
        return Err(invalid("face",
            "The face is not a full cylinder (fillet, slot or half shell?) – \
             please pick a complete shaft surface or hole wall."));
    }

    let internal = match (text(p, "kind", "auto"), info.internal) {
        ("auto", Some(i)) => i,
        ("auto", None) => {
            return Err(invalid("kind",
                "Could not tell whether this is an internal or external thread (thin wall?) – \
                 please set the thread type by hand."))
        }
        ("internal", Some(false)) | ("external", Some(true)) => {
            return Err(invalid("kind", &format!(
                "The picked face is {} – the thread type does not match.",
                if info.internal == Some(true) { "a hole wall" } else { "a shaft surface" }
            )))
        }
        ("internal", _) => true,
        ("external", _) => false,
        (other, _) => return Err(invalid("kind", &format!("unknown thread type `{other}`"))),
    };

    let face_d = 2.0 * info.radius;
    let size = text(p, "size", "auto");
    let d = match size {
        "auto" => face_d,
        "custom" => num(p, "diameter", face_d),
        s => iso_size(s).ok_or_else(|| invalid("size", &format!("unknown size `{s}`")))?.0,
    };
    if d < 2.0 {
        return Err(invalid("diameter", "Threads below Ø 2 mm cannot be printed usefully."));
    }
    if (d - face_d).abs() > 0.2 * face_d {
        return Err(invalid("size", &format!(
            "Ø {} mm does not match the face (Ø {} mm). Model the face at nominal size or choose \"From face\".",
            fmt(d), fmt(face_d)
        )));
    }
    let angle = flank_angle(p)?;
    let pitch = pitch_for(p, size, d, angle);
    let clearance = num(p, "clearance", 0.2);
    let length = num(p, "length", 0.0);
    let hand = text(p, "hand", "right");
    if hand != "right" && hand != "left" {
        return Err(invalid("hand", "Hand must be right or left."));
    }
    if !(-0.3..=1.0).contains(&clearance) {
        return Err(invalid("clearance", "Choose a clearance per side between −0.3 and 1.0 mm."));
    }
    if pitch < 0.2 || pitch > d / 2.0 {
        return Err(invalid("pitch", &format!("Pitch {} mm does not suit Ø {} mm (0.2 … d/2).", fmt(pitch), fmt(d))));
    }
    if length > 0.0 && length < pitch {
        return Err(invalid("length", "The thread length must be at least one pitch."));
    }
    if info.length < pitch {
        return Err(invalid("face", "The face is shorter than one pitch."));
    }

    let mut hints = Vec::new();
    // mate assumed at nominal size (clearance on one part only, see note)
    let overlap = check_overlap(pitch, angle, clearance, 0.0, "clearance", &mut hints)?;
    general_hints(&mut hints, pitch, angle, d);
    if (d - face_d).abs() > 0.01 {
        hints.push(format!("The face was Ø {} mm; it was brought to the thread size.", fmt(face_d)));
    }
    if !internal && clearance > 0.0 {
        hints.push("Clearance was taken off the bolt. If the mating part has clearance too, the two add up.".into());
    }

    let d_eff = if internal { d + 2.0 * clearance } else { d - 2.0 * clearance };
    let desig = designation(d_eff, pitch, angle);
    let spec = ThreadSpec {
        body: info.body.clone(),
        point: info.point,
        from: info.from_near,
        from_alt: Some(info.from_far),
        designation: desig.clone(),
        chamfer: flag(p, "chamfer", true),
        to_bottom: internal && length == 0.0 && flag(p, "to_bottom", true),
        length,
        hand: hand.to_string(),
        starts: p.get("starts").and_then(Value::as_f64).unwrap_or(1.0).round().clamp(1.0, 8.0) as i64,
        name: format!("Print thread {}", desig.trim_start_matches("Custom ")),
    };
    control::progress(0.4, "Cutting thread");
    let result = make_thread(&spec, &mut hints)?;

    Ok(json!({
        "summary": format!(
            "{} Ø {} × {} mm, {}°, clearance {} mm/side → {} (thread depth {} mm, engagement {} %)",
            if internal { "Internal thread" } else { "External thread" },
            fmt(d), fmt(pitch), fmt(angle), fmt(clearance), desig, fmt(flank_depth(pitch, angle)), overlap
        ),
        "internal": internal,
        "nominal_diameter": d,
        "thread_major_diameter": d_eff,
        "pitch": pitch,
        "flank_angle": angle,
        "flank_depth": flank_depth(pitch, angle),
        "clearance_per_side": clearance,
        "overlap_percent": overlap,
        "designation": desig,
        "thread": result,
        "hints": hints,
    }))
}

// ---------------------------------------------------------------- entry: calibration

/// Name of the newly created body from a feature command's reply (fallback: requested name).
fn created_body(v: &Value, wanted: &str) -> String {
    v.get("created_bodies")
        .and_then(Value::as_array)
        .and_then(|a| a.first())
        .and_then(Value::as_str)
        .unwrap_or(wanted)
        .to_string()
}

/// n full-height notches in the outer rim – marking and grip at once.
fn edge_notches(
    target: &str, label: &str, cx: f64, cy: f64, r_out: f64, h: f64, n: usize, start_deg: f64,
    step_deg: f64, dia: f64,
) -> Result<(), PluginError> {
    for k in 0..n {
        let a = (start_deg + step_deg * k as f64).to_radians();
        run("solid.cylinder", json!({
            "name": format!("{label} {}", k + 1), "operation": "cut", "targets": [target],
            "diameter": dia, "height": h + 2.0,
            "base": [cx + r_out * a.cos(), cy + r_out * a.sin(), -1.0],
        }))?;
    }
    Ok(())
}

fn calibration(p: &Value) -> Result<Value, PluginError> {
    let size = text(p, "size", "M10");
    let d = match size {
        "custom" => num(p, "diameter", 10.0),
        s => iso_size(s).ok_or_else(|| invalid("size", "unknown size"))?.0,
    };
    if d < 2.0 {
        return Err(invalid("diameter", "Threads below Ø 2 mm cannot be printed usefully."));
    }
    let angle = flank_angle(p)?;
    let pitch = pitch_for(p, size, d, angle);
    if pitch < 0.2 || pitch > d / 2.0 {
        return Err(invalid("pitch", "The pitch does not suit the diameter (0.2 … d/2)."));
    }
    let bolt_c = num(p, "bolt_clearance", 0.0);
    let clearances = [
        num(p, "clearance_1", 0.1),
        num(p, "clearance_2", 0.2),
        num(p, "clearance_3", 0.3),
    ];
    let mut hints = Vec::new();
    for (i, c) in clearances.iter().enumerate() {
        check_overlap(pitch, angle, *c, bolt_c, &format!("clearance_{}", i + 1), &mut hints).map_err(|e| {
            invalid(&format!("clearance_{}", i + 1), &format!(
                "Nut {}: {} For small threads, lower the test nut clearances.",
                i + 1, err_text(&e)
            ))
        })?;
    }
    general_hints(&mut hints, pitch, angle, d);

    let outer = (1.8 * d).max(d + 6.0);
    let head_h = (0.6 * d).max(4.0);
    let nut_h = (0.8 * d).max(5.0);
    let bolt_len = match num(p, "bolt_length", 0.0) {
        l if l > 0.0 => l,
        _ => (nut_h + 6.0 * pitch).max(12.0),
    };
    let x0 = num(p, "x", 0.0);
    let y0 = num(p, "y", 0.0);
    let r = d / 2.0;
    let tag = format!("M{}x{}", fmt(d), fmt(pitch));
    let preview = run("plugin.preview", json!({}))
        .ok()
        .and_then(|v| v.get("preview").and_then(Value::as_bool))
        .unwrap_or(false);
    let notch = (0.12 * outer).clamp(1.6, 3.0);

    // ---- bolt
    control::progress(0.05, "Bolt");
    let head = run("solid.cylinder", json!({
        "name": format!("Calibration bolt {tag} head"), "body_name": format!("Calibration bolt {tag}"),
        "operation": "new_body", "diameter": outer, "height": head_h, "base": [x0, y0, 0.0],
    }))?;
    let bolt = created_body(&head, &format!("Calibration bolt {tag}"));
    edge_notches(&bolt, "Head grip notch", x0, y0, outer / 2.0, head_h, 6, 0.0, 60.0, notch)?;
    run("solid.cylinder", json!({
        "name": format!("Calibration bolt {tag} shank"), "operation": "join", "targets": [bolt],
        "diameter": d, "height": bolt_len, "base": [x0, y0, head_h],
    }))?;
    let bolt_desig = designation(d - 2.0 * bolt_c, pitch, angle);
    if !preview {
        control::progress(0.15, "Bolt thread");
        make_thread(&ThreadSpec {
            body: bolt.clone(),
            point: [x0 + r, y0, head_h + 0.7 * bolt_len],
            from: [x0 + r, y0, head_h + bolt_len],
            from_alt: None,
            designation: bolt_desig.clone(),
            chamfer: true,
            to_bottom: false,
            length: 0.0,
            hand: "right".into(),
            starts: 1,
            name: format!("Bolt thread {}", bolt_desig.trim_start_matches("Custom ")),
        }, &mut hints)?;
    }

    // ---- test nuts: nut n has n notches in its rim
    let mut nuts = Vec::new();
    let step = (1.8 * notch / (outer / 2.0)).to_degrees();
    for (i, c) in clearances.iter().enumerate() {
        check_cancel()?;
        let n = i + 1;
        let cx = x0 + (n as f64) * (outer + 6.0);
        let wanted = format!("Test nut {n} {tag} (clearance {} mm)", fmt(*c));
        control::progress(0.25 + 0.25 * i as f32, &format!("Test nut {n}"));
        let made = run("solid.cylinder", json!({
            "name": wanted, "body_name": wanted, "operation": "new_body",
            "diameter": outer, "height": nut_h, "base": [cx, y0, 0.0],
        }))?;
        let name = created_body(&made, &wanted);
        run("solid.cylinder", json!({
            "name": format!("{wanted} bore"), "operation": "cut", "targets": [name],
            "diameter": d, "height": nut_h + 2.0, "base": [cx, y0, -1.0],
        }))?;
        edge_notches(&name, &format!("{wanted} mark"), cx, y0, outer / 2.0, nut_h, n, 90.0, step, notch)?;
        let desig = designation(d + 2.0 * c, pitch, angle);
        if !preview {
            make_thread(&ThreadSpec {
                body: name.clone(),
                point: [cx + r, y0, 0.5 * nut_h],
                from: [cx + r, y0, nut_h],
                from_alt: Some([cx + r, y0, 0.0]),
                designation: desig.clone(),
                chamfer: true,
                to_bottom: false,
                length: 0.0,
                hand: "right".into(),
                starts: 1,
                name: format!("Nut thread {}", desig.trim_start_matches("Custom ")),
            }, &mut hints)?;
        }
        nuts.push(json!({ "body": name, "marks": n, "clearance_per_side": c, "designation": desig }));
    }
    if !preview {
        let _ = run("view.fit", json!({}));
    }

    Ok(json!({
        "summary": format!(
            "Calibration piece {tag}, {}° (thread depth {} mm): bolt + 3 test nuts with {} / {} / {} mm clearance",
            fmt(angle), fmt(flank_depth(pitch, angle)), fmt(clearances[0]), fmt(clearances[1]), fmt(clearances[2])
        ),
        "bolt": { "body": bolt, "designation": bolt_desig, "clearance_per_side": bolt_c },
        "nuts": nuts,
        "note": "Nut n has n notches in its rim. Print upright with the material, nozzle and layer height of the real part. \
                 Take the nut with the smallest clearance that turns on easily by hand and enter its clearance \
                 in \"Print thread on face\" – on one of the two parts only (usually the internal thread), the other at 0.",
        "hints": hints,
    }))
}

// ---------------------------------------------------------------- entries: bolt and nut

/// ISO 4017 / ISO 4032: d, width across flats s, head height k, nut height m
const HEX: &[(f64, f64, f64, f64)] = &[
    (3.0, 5.5, 2.0, 2.4), (4.0, 7.0, 2.8, 3.2), (5.0, 8.0, 3.5, 4.7), (6.0, 10.0, 4.0, 5.2),
    (8.0, 13.0, 5.3, 6.8), (10.0, 16.0, 6.4, 8.4), (12.0, 18.0, 7.5, 10.8), (16.0, 24.0, 10.0, 14.8),
    (20.0, 30.0, 12.5, 18.0), (24.0, 36.0, 15.0, 21.5),
];

/// (width across flats, head height, nut height) for a diameter: ISO where listed, else scaled.
fn hex_dims(d: f64) -> (f64, f64, f64) {
    HEX.iter()
        .find(|t| (t.0 - d).abs() < 1e-9)
        .map(|t| (t.1, t.2, t.3))
        .unwrap_or(((1.6 * d).max(d + 3.0), (0.65 * d).max(2.0), (0.85 * d).max(2.4)))
}

/// The thread parameters every generator shares: size, diameter, pitch and flank angle.
fn thread_basics(p: &Value, default_size: &str) -> Result<(String, f64, f64, f64), PluginError> {
    let size = text(p, "size", default_size).to_string();
    let d = match size.as_str() {
        "custom" => num(p, "diameter", 10.0),
        s => iso_size(s).ok_or_else(|| invalid("size", &format!("unknown size `{s}`")))?.0,
    };
    if d < 2.0 {
        return Err(invalid("diameter", "Threads below Ø 2 mm cannot be printed usefully."));
    }
    let angle = flank_angle(p)?;
    let pitch = pitch_for(p, &size, d, angle);
    if pitch < 0.2 || pitch > d / 2.0 {
        return Err(invalid("pitch", &format!("Pitch {} mm does not suit Ø {} mm (0.2 … d/2).", fmt(pitch), fmt(d))));
    }
    Ok((size, d, pitch, angle))
}

fn hand_of(p: &Value) -> Result<String, PluginError> {
    match text(p, "hand", "right") {
        h @ ("right" | "left") => Ok(h.to_string()),
        _ => Err(invalid("hand", "Hand must be right or left.")),
    }
}

fn clearance_of(p: &Value, default: f64) -> Result<f64, PluginError> {
    let c = num(p, "clearance", default);
    if !(-0.3..=1.0).contains(&c) {
        return Err(invalid("clearance", "Choose a clearance per side between −0.3 and 1.0 mm."));
    }
    Ok(c)
}

fn is_preview() -> bool {
    run("plugin.preview", json!({}))
        .ok()
        .and_then(|v| v.get("preview").and_then(Value::as_bool))
        .unwrap_or(false)
}

/// A regular hexagon (width across flats `s`) standing on z = `z0`, `h` high, as a new body.
fn hex_prism(name: &str, body: &str, cx: f64, cy: f64, z0: f64, s: f64, h: f64) -> Result<String, PluginError> {
    run("sketch.create", json!({
        "name": format!("{name} sketch"),
        "plane": { "origin": [cx, cy, z0], "x_dir": [1.0, 0.0, 0.0], "y_dir": [0.0, 1.0, 0.0] },
    }))?;
    let drawn = run("sketch.polygon.circumscribed", json!({ "center": [0.0, 0.0], "diameter": s, "sides": 6 }));
    run("sketch.finish", json!({}))?;
    drawn?;
    let made = run("solid.extrude", json!({
        "name": name, "body_name": body, "operation": "new", "distance": h,
    }))?;
    Ok(created_body(&made, body))
}

/// Round knurled disc: a cylinder with `n` full-height grip notches, as a new body.
fn knurled_disc(name: &str, body: &str, cx: f64, cy: f64, dia: f64, h: f64, n: usize) -> Result<String, PluginError> {
    let made = run("solid.cylinder", json!({
        "name": name, "body_name": body, "operation": "new_body",
        "diameter": dia, "height": h, "base": [cx, cy, 0.0],
    }))?;
    let b = created_body(&made, body);
    let notch = (0.12 * dia).clamp(1.6, 3.0);
    edge_notches(&b, &format!("{name} grip"), cx, cy, dia / 2.0, h, n, 0.0, 360.0 / n as f64, notch)?;
    Ok(b)
}

fn bolt(p: &Value) -> Result<Value, PluginError> {
    let (_, d, pitch, angle) = thread_basics(p, "M8")?;
    let clearance = clearance_of(p, 0.0)?;
    let hand = hand_of(p)?;
    let length = num(p, "length", 20.0);
    if !(pitch..=1000.0).contains(&length) {
        return Err(invalid("length", "The shank must be at least one pitch long."));
    }
    let mut thread_len = num(p, "thread_length", 0.0);
    if thread_len <= 0.0 || thread_len >= length {
        thread_len = 0.0;
    } else if thread_len < pitch {
        return Err(invalid("thread_length", "The thread length must be at least one pitch."));
    }
    let head = text(p, "head", "hex");
    let (s_iso, k_iso, _) = hex_dims(d);
    let width = match num(p, "head_width", 0.0) {
        w if w > 0.0 => w,
        _ if head == "knurled" => (1.8 * d).max(d + 6.0),
        _ => s_iso,
    };
    let head_h = match num(p, "head_height", 0.0) {
        h if h > 0.0 => h,
        _ if head == "knurled" => (0.6 * d).max(4.0),
        _ => k_iso,
    };
    if head != "none" && width < d + 1.0 {
        return Err(invalid("head_width", "The head must be at least 1 mm wider than the thread."));
    }
    let x0 = num(p, "x", 0.0);
    let y0 = num(p, "y", 0.0);
    let starts = p.get("starts").and_then(Value::as_f64).unwrap_or(1.0).round().clamp(1.0, 8.0) as i64;

    let mut hints = Vec::new();
    let overlap = check_overlap(pitch, angle, clearance, 0.0, "clearance", &mut hints)?;
    general_hints(&mut hints, pitch, angle, d);

    let tag = format!("M{}x{}", fmt(d), fmt(pitch));
    let kind = match head { "hex" => "Hex bolt", "knurled" => "Knurled bolt", _ => "Threaded rod" };
    let wanted = format!("{kind} {tag}x{}", fmt(length));
    control::progress(0.1, "Head");
    let (body, z_shank) = match head {
        "hex" => (hex_prism(&format!("{wanted} head"), &wanted, x0, y0, 0.0, width, head_h)?, head_h),
        "knurled" => (knurled_disc(&format!("{wanted} head"), &wanted, x0, y0, width, head_h, 6)?, head_h),
        "none" => {
            let made = run("solid.cylinder", json!({
                "name": format!("{wanted} shank"), "body_name": wanted, "operation": "new_body",
                "diameter": d, "height": length, "base": [x0, y0, 0.0],
            }))?;
            (created_body(&made, &wanted), 0.0)
        }
        other => return Err(invalid("head", &format!("unknown head `{other}`"))),
    };
    if head != "none" {
        run("solid.cylinder", json!({
            "name": format!("{wanted} shank"), "operation": "join", "targets": [body],
            "diameter": d, "height": length, "base": [x0, y0, z_shank],
        }))?;
    }
    let tip = z_shank + length;
    let desig = designation(d - 2.0 * clearance, pitch, angle);
    if !is_preview() {
        control::progress(0.4, "Cutting thread");
        let r = d / 2.0;
        let t_len = if thread_len > 0.0 { thread_len } else { length };
        make_thread(&ThreadSpec {
            body: body.clone(),
            point: [x0 + r, y0, tip - 0.5 * t_len.min(length)],
            from: [x0 + r, y0, tip],
            from_alt: if head == "none" { Some([x0 + r, y0, 0.0]) } else { None },
            designation: desig.clone(),
            chamfer: flag(p, "chamfer", true),
            to_bottom: false,
            length: thread_len,
            hand,
            starts,
            name: format!("Bolt thread {}", desig.trim_start_matches("Custom ")),
        }, &mut hints)?;
        let _ = run("view.fit", json!({}));
    }
    Ok(json!({
        "summary": format!(
            "Bolt {tag}, {} mm long, {}, {}°, clearance {} mm/side → {} (engagement {} % against a nominal nut)",
            fmt(length),
            match head { "hex" => "hex head", "knurled" => "knurled head", _ => "no head" },
            fmt(angle), fmt(clearance), desig, overlap
        ),
        "body": body,
        "designation": desig,
        "pitch": pitch,
        "flank_angle": angle,
        "clearance_per_side": clearance,
        "hints": hints,
    }))
}

fn nut(p: &Value) -> Result<Value, PluginError> {
    let (_, d, pitch, angle) = thread_basics(p, "M8")?;
    let clearance = clearance_of(p, 0.2)?;
    let hand = hand_of(p)?;
    let shape = text(p, "shape", "hex");
    let (s_iso, _, m_iso) = hex_dims(d);
    let width = match num(p, "width", 0.0) {
        w if w > 0.0 => w,
        _ if shape == "knurled" => (1.8 * d).max(d + 6.0),
        _ => s_iso,
    };
    let height = match num(p, "height", 0.0) {
        h if h > 0.0 => h,
        _ => m_iso.max(2.0 * pitch),
    };
    if width < d + 2.0 {
        return Err(invalid("width", "The nut must be at least 2 mm wider than the thread."));
    }
    if height < pitch {
        return Err(invalid("height", "The nut must be at least one pitch high."));
    }
    let x0 = num(p, "x", 0.0);
    let y0 = num(p, "y", 0.0);
    let starts = p.get("starts").and_then(Value::as_f64).unwrap_or(1.0).round().clamp(1.0, 8.0) as i64;

    let mut hints = Vec::new();
    let overlap = check_overlap(pitch, angle, clearance, 0.0, "clearance", &mut hints)?;
    general_hints(&mut hints, pitch, angle, d);

    let tag = format!("M{}x{}", fmt(d), fmt(pitch));
    let kind = if shape == "knurled" { "Knurled nut" } else { "Hex nut" };
    let wanted = format!("{kind} {tag} (clearance {} mm)", fmt(clearance));
    control::progress(0.1, "Nut body");
    let body = match shape {
        "hex" => hex_prism(&wanted, &wanted, x0, y0, 0.0, width, height)?,
        "knurled" => knurled_disc(&wanted, &wanted, x0, y0, width, height, 8)?,
        other => return Err(invalid("shape", &format!("unknown shape `{other}`"))),
    };
    run("solid.cylinder", json!({
        "name": format!("{wanted} bore"), "operation": "cut", "targets": [body],
        "diameter": d, "height": height + 2.0, "base": [x0, y0, -1.0],
    }))?;
    let desig = designation(d + 2.0 * clearance, pitch, angle);
    if !is_preview() {
        control::progress(0.4, "Cutting thread");
        let r = d / 2.0;
        make_thread(&ThreadSpec {
            body: body.clone(),
            point: [x0 + r, y0, 0.5 * height],
            from: [x0 + r, y0, height],
            from_alt: Some([x0 + r, y0, 0.0]),
            designation: desig.clone(),
            chamfer: flag(p, "chamfer", true),
            to_bottom: false,
            length: 0.0,
            hand,
            starts,
            name: format!("Nut thread {}", desig.trim_start_matches("Custom ")),
        }, &mut hints)?;
        let _ = run("view.fit", json!({}));
    }
    Ok(json!({
        "summary": format!(
            "Nut {tag}, {} {} mm, {} mm high, {}°, clearance {} mm/side → {} (engagement {} % against a nominal bolt)",
            shape, fmt(width), fmt(height), fmt(angle), fmt(clearance), desig, overlap
        ),
        "body": body,
        "designation": desig,
        "pitch": pitch,
        "flank_angle": angle,
        "clearance_per_side": clearance,
        "hints": hints,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formatting() {
        assert_eq!(fmt(10.5), "10.5");
        assert_eq!(fmt(8.0), "8");
        assert_eq!(fmt(-0.0), "0");
        assert_eq!(designation(10.4, 1.5, 90.0), "Custom 10.4x1.5x90");
    }

    #[test]
    fn depth() {
        assert!((flank_depth(1.5, 90.0) - 0.46875).abs() < 1e-9);
        assert!((flank_depth(1.0, 60.0) - 0.5413).abs() < 1e-3);
    }

    #[test]
    fn pitches() {
        assert_eq!(auto_pitch(10.0, 60.0), 1.5);
        assert_eq!(auto_pitch(10.0, 90.0), 2.25);
        assert_eq!(auto_pitch(8.0, 90.0), 2.0);
        assert_eq!(auto_pitch(3.0, 90.0), 0.75);
        assert_eq!(iso_size("M12"), Some((12.0, 1.75)));
        assert_eq!(iso_size("M7"), None);
    }

    #[test]
    fn span() {
        assert!((angular_span(0.0) - 2.0 * PI).abs() < 1e-6);
        assert!((angular_span(2.0 / PI) - PI).abs() < 1e-6);
    }

    #[test]
    fn overlap_guard() {
        let mut h = Vec::new();
        // M10x1.5 @90°: depth 0.469 → 0.5 clearance leaves nothing
        assert!(check_overlap(1.5, 90.0, 0.5, 0.0, "c", &mut h).is_err());
        assert!(check_overlap(1.5, 90.0, 0.2, 0.0, "c", &mut h).is_ok());
    }
}
