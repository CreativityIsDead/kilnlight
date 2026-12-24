//! Posing a body plan (plan 0019). An element names a body and says how its joints move; this module does the
//! geometry and returns a plain drawing, so the blueprint format and the renderer never see a joint.
//! Integer-only: rotations are fixed-point `(cos, sin)` pairs, positions are body units times [`SUB`].

use crate::blueprint::{Drawing, Part, Shape};
use crate::checks::problem;
use crate::generators::drawing::{ONE, extent, sin_cos};
use crate::generators::prims::{SUB, ellipse_pts};
use crate::research::PLANS;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, BTreeSet};

type Pt = (i64, i64);

/// What posing did, for the checks. Never written to a file.
#[derive(Debug, Clone, PartialEq)]
pub struct Rigged {
    /// Some joint has a pose.
    pub posed: bool,
    /// Parts added, or replaced with another shape.
    pub changed: usize,
    /// Parts whose joint chain was turned or reached: their size cannot be compared with research.
    pub turned: BTreeSet<String>,
    /// Height with the same sizes and no turn or reach, and height as posed.
    pub rest_height: i64,
    pub height: i64,
    /// Units of the finished drawing's grid in one unit of the body plan.
    pub fine: i64,
    pub problems: Vec<Value>,
}

/// A message and, when the fault is in a name, the valid names.
pub(crate) type Fault = String;

#[derive(Deserialize)]
struct Body {
    #[serde(default)]
    rig: Rig,
    source: BodyDrawing,
}

#[derive(Deserialize, Default)]
struct Rig {
    #[serde(default)]
    joints: Vec<Joint>,
    /// Slot (`head`, `tail`, `build`...) to named forms.
    #[serde(default)]
    variants: BTreeMap<String, BTreeMap<String, Variant>>,
}

/// A named form of one slot: the same changes an element could write itself, applied before its own.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Variant {
    #[serde(default)]
    pose: BTreeMap<String, Move>,
    #[serde(default)]
    remove: Vec<String>,
    #[serde(default)]
    parts: Vec<Map<String, Value>>,
}

#[derive(Deserialize)]
struct BodyDrawing {
    grid: u16,
    #[serde(default)]
    outline: Option<bool>,
    parts: Vec<Part>,
}

#[derive(Deserialize)]
struct Joint {
    name: String,
    #[serde(default)]
    parent: Option<String>,
    at: [i64; 2],
    end: [i64; 2],
    parts: Vec<String>,
    /// Stays flat however its parents turn: feet and paws.
    #[serde(default)]
    level: bool,
    #[serde(default)]
    limb: Option<Limb>,
}

#[derive(Deserialize)]
struct Limb {
    lower: String,
    /// 1 or -1: which side of the line from the top joint to the target the middle joint goes.
    bend: i64,
    #[serde(default)]
    foot: Option<String>,
}

#[derive(JsonSchema, Deserialize, Default, Clone)]
#[serde(deny_unknown_fields)]
pub(crate) struct Move {
    #[serde(default, deserialize_with = "crate::num::round")]
    #[schemars(with = "Option<f64>")]
    turn: Option<i64>,
    #[serde(default, deserialize_with = "crate::num::round")]
    #[schemars(with = "Option<f64>")]
    scale: Option<i64>,
    #[serde(default, deserialize_with = "crate::num::round")]
    #[schemars(with = "Option<f64>")]
    stretch: Option<i64>,
    #[serde(default, rename = "move", deserialize_with = "crate::num::round")]
    #[schemars(with = "Option<[f64; 2]>")]
    shift: Option<[i64; 2]>,
    #[serde(default, deserialize_with = "crate::num::round")]
    #[schemars(with = "Option<[f64; 2]>")]
    to: Option<[i64; 2]>,
    /// `other` bends the elbow or knee the other way.
    #[serde(default)]
    bend: Option<String>,
}

#[derive(JsonSchema, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Posed {
    #[serde(rename = "kind")]
    _kind: String,
    body: String,
    #[serde(default)]
    ramps: BTreeMap<String, String>,
    /// Slot to form, such as `{"head": "long", "tail": "tuft"}`; `scene bodies` lists them.
    #[serde(default)]
    variant: BTreeMap<String, String>,
    #[serde(default)]
    pose: BTreeMap<String, Move>,
    #[serde(default)]
    remove: Vec<String>,
    #[serde(default)]
    #[schemars(with = "Vec<Value>")]
    parts: Vec<Map<String, Value>>,
    #[serde(default)]
    outline: Option<bool>,
    #[serde(default)]
    flip: bool,
    #[serde(default, deserialize_with = "crate::num::round")]
    #[schemars(with = "Option<f64>")]
    x: Option<i32>,
    #[serde(default, deserialize_with = "crate::num::round")]
    #[schemars(with = "Option<f64>")]
    y: Option<i32>,
    #[serde(default, deserialize_with = "crate::num::round")]
    #[schemars(with = "Option<f64>")]
    h: Option<u16>,
}

/// A part and the joint it follows. A `level` part moves with its joint but keeps its own angle and length.
struct Placed {
    part: Part,
    joint: Option<usize>,
    level: bool,
}

fn body(name: &str) -> Result<Body, Fault> {
    let Some((_, text)) = PLANS.iter().find(|(n, _)| *n == name) else {
        let names: Vec<_> = PLANS.iter().map(|(n, _)| *n).collect();
        return Err(format!("body {name:?} is unknown; use one of: {}", names.join(", ")));
    };
    Ok(serde_json::from_str(text).expect("body plans are tested"))
}

/// Every body with its joints, part ids and ramps, for `scene bodies`.
///
/// ```
/// let bodies = kilnlight_studio::rig::catalog();
/// assert_eq!(bodies["bodies"][0]["body"], "biped");
/// ```
pub fn catalog() -> Value {
    let rows: Vec<Value> = PLANS
        .iter()
        .map(|(name, _)| {
            let b = body(name).expect("listed");
            let ramps: BTreeSet<&str> = b.source.parts.iter().map(|p| p.ramp.as_str()).collect();
            let joints: Vec<Value> = b
                .rig
                .joints
                .iter()
                .map(|j| {
                    let mut row = json!({"joint": j.name, "parts": j.parts, "at": j.at, "end": j.end});
                    if let Some(p) = &j.parent {
                        row["parent"] = json!(p);
                    }
                    if j.limb.is_some() {
                        row["to"] = json!(true);
                    }
                    row
                })
                .collect();
            let mut row = json!({"body": name, "grid": b.source.grid, "ramps": ramps, "joints": joints});
            if b.rig.joints.is_empty() {
                row["parts"] = b.source.parts.iter().map(|p| p.id.as_str()).collect();
            }
            if !b.rig.variants.is_empty() {
                row["variants"] = b.rig.variants.iter().map(|(slot, v)| (slot.clone(), json!(v.keys().collect::<Vec<_>>()))).collect();
            }
            row
        })
        .collect();
    json!({"ok": true, "command": "scene bodies", "bodies": rows})
}

/// Turns a `source` with a `body` into a plain drawing source and what was done to it. `materials` are the
/// scene's ramp names, when it has a `look`.
pub(crate) fn expand(source: Value, materials: Option<&[&str]>) -> Result<(Drawing, Rigged), Fault> {
    let spec: Posed = serde_json::from_value(source).map_err(|e| {
        format!(
            "{e}: a `source` with `body` takes only kind, body, ramps, variant, pose, remove, parts, outline, flip; \
             a pose entry takes turn, scale, stretch, move, to, bend"
        )
    })?;
    let body = body(&spec.body)?;
    let joints = &body.rig.joints;
    let find = |name: &str| joints.iter().position(|j| j.name == name);
    let joint_names = || joints.iter().map(|j| j.name.as_str()).collect::<Vec<_>>().join(", ");
    let unknown_joint = |name: &str| {
        if joints.is_empty() {
            format!("body {:?} has no joints: remove `pose` and `on`", spec.body)
        } else {
            format!("joint {name:?} is not in body {:?}; use one of: {}", spec.body, joint_names())
        }
    };

    let chosen = chosen(&spec, &body)?;
    let mut moves: Vec<Move> = vec![Move::default(); joints.len()];
    for (name, m) in &spec.pose {
        let i = find(name).ok_or_else(|| unknown_joint(name))?;
        let bad = |what: &str| format!("pose {name:?}: {what}");
        if m.turn.is_some_and(|v| !(-360..=360).contains(&v)) {
            return Err(bad("turn is -360..360 degrees, positive is clockwise"));
        }
        if m.scale.is_some_and(|v| !(10..=400).contains(&v)) || m.stretch.is_some_and(|v| !(10..=600).contains(&v)) {
            return Err(bad("scale is 10..400 percent and stretch 10..600 percent"));
        }
        if m.shift.iter().chain(m.to.iter()).flatten().any(|v| v.abs() > 256) {
            return Err(bad("move and to are -256..256 grid units"));
        }
        if m.bend.as_deref().is_some_and(|b| b != "other") {
            return Err(bad("bend takes only \"other\""));
        }
        if m.to.is_some() {
            let Some(limb) = &joints[i].limb else {
                let limbs: Vec<_> = joints.iter().filter(|j| j.limb.is_some()).map(|j| j.name.as_str()).collect();
                return Err(bad(&format!("`to` works only on the top joint of a limb ({}); use `turn` here", limbs.join(", "))));
            };
            if m.turn.is_some() || spec.pose.get(&limb.lower).is_some_and(|l| l.turn.is_some()) {
                return Err(bad(&format!("`to` sets the angles of {name} and {}: remove their `turn`", limb.lower)));
            }
        }
        if m.to.is_some_and(|t| t[1] > i64::from(body.source.grid)) {
            return Err(bad(&format!("`to` v is below the ground; the ground is v {}", body.source.grid)));
        }
        moves[i] = m.clone();
    }
    // Sizes multiply and shifts add up over the forms; the last form to set an angle decides it.
    let mut forms: BTreeMap<&str, Move> = BTreeMap::new();
    for (name, m) in chosen.iter().flat_map(|v| &v.pose) {
        let form = forms.entry(name).or_default();
        form.turn = m.turn.or(form.turn);
        form.join(&Move { turn: None, ..m.clone() }, false, false);
    }
    for (name, form) in &forms {
        let name = *name;
        let i = find(name).ok_or_else(|| unknown_joint(name))?;
        // What the element aims or turns itself wins over the form's angles.
        let aimed = joints.iter().any(|j| {
            spec.pose.get(&j.name).is_some_and(|m| m.to.is_some())
                && (j.name == name || j.limb.as_ref().is_some_and(|l| l.lower == name))
        });
        let turned = spec.pose.get(name).is_some_and(|m| m.turn.is_some())
            || joints[i].limb.as_ref().is_some_and(|l| spec.pose.get(&l.lower).is_some_and(|m| m.turn.is_some()));
        moves[i].join(form, aimed, turned);
    }

    let placed = collect(&spec, &body, &chosen, &unknown_joint)?;
    let changed = placed
        .iter()
        .filter(|p| !body.source.parts.iter().any(|q| q.id == p.part.id && q.shape == p.part.shape))
        .count();
    let parts = recolour(&spec, &body, placed, materials)?;

    let ground = i64::from(body.source.grid) * SUB;
    // The same sizes without turns and reaches: the height research percentages are measured against.
    let rest: Vec<Move> = moves.iter().map(|m| Move { scale: m.scale, stretch: m.stretch, ..Move::default() }).collect();
    let height = |xf: &[Xf]| -> Result<(i64, i64), Fault> {
        let out = posed_parts(&parts, xf, 0, 1)?;
        Ok(extent(&out))
    };
    let (top, bottom) = height(&solve(joints, &rest, 0).0)?;
    let rest_height = bottom - top;

    // The lowest point goes on the ground. `to` points are given in that final frame, so the drop is found
    // by posing until it no longer changes.
    let mut drop = 0;
    let mut settled = false;
    for _ in 0..8 {
        let (_, bottom) = height(&solve(joints, &moves, drop).0)?;
        let next = ground - bottom;
        settled = (next - drop).abs() < SUB / 2;
        drop = next;
        if settled {
            break;
        }
    }
    if !settled {
        drop = 0;
    }
    let (xf, mut problems) = solve(joints, &moves, drop);
    if !settled {
        problems.push(problem(
            "reach",
            "pose",
            "v",
            0,
            ground / SUB,
            format!("every `to` point is in the air, so nothing stands: give one foot a `to` with v {}", ground / SUB),
        ));
    }
    let (top, bottom) = height(&xf)?;
    let tall = bottom - top;
    // A finer grid keeps turned shapes; drop to a coarser one only when the figure is very large.
    let fine = [4, 2, 1]
        .into_iter()
        .find(|f| (tall * f + SUB - 1) / SUB <= 512)
        .ok_or("the posed figure is over 512 grid units tall: use less stretch or scale")?;
    let mut out = posed_parts(&parts, &xf, 0, fine)?;
    let (top, bottom) = extent(&out);
    let up = top.div_euclid(SUB);
    let grid = ((bottom + SUB - 1).div_euclid(SUB) - up).max(8);
    for p in &mut out {
        lift(p, up)?;
    }

    let mut turned = BTreeSet::new();
    let hit: Vec<bool> = {
        let mut hit = vec![false; joints.len()];
        for (i, j) in joints.iter().enumerate() {
            let m = &moves[i];
            let parent = j.parent.as_deref().and_then(find);
            hit[i] |= m.turn.is_some_and(|t| t % 360 != 0) || m.to.is_some() || parent.is_some_and(|p| hit[p]);
            if let Some(l) = j.limb.as_ref().filter(|_| m.to.is_some()) {
                if let Some(k) = find(&l.lower) {
                    hit[k] = true;
                }
            }
        }
        hit
    };
    for p in &parts {
        if !p.level && p.joint.is_some_and(|j| hit[j]) {
            turned.insert(p.part.id.clone());
        }
    }
    let drawing = Drawing {
        x: spec.x.unwrap_or(0),
        y: spec.y.unwrap_or(0),
        h: spec.h.unwrap_or(0),
        grid: u16::try_from(grid).map_err(|_| "the posed figure is too tall")?,
        parts: out,
        outline: spec.outline.or(body.source.outline).unwrap_or(true),
        flip: spec.flip,
        quiet: false,
    };
    let posed = !spec.pose.is_empty() || !chosen.is_empty();
    Ok((drawing, Rigged { posed, changed, turned, rest_height, height: tall, fine, problems }))
}

impl Move {
    /// Adds a form's move: angles and shifts add up, sizes multiply. `aimed`: the element gives this limb a `to`,
    /// so the form's angles are dropped; `turned`: it turns the limb, so the form's `to` is.
    fn join(&mut self, form: &Move, aimed: bool, turned: bool) {
        let percent = |a: Option<i64>, b: Option<i64>| b.map_or(a, |b| Some(a.unwrap_or(100) * b / 100));
        self.scale = percent(self.scale, form.scale);
        self.stretch = percent(self.stretch, form.stretch);
        if let Some([du, dv]) = form.shift {
            let [u, v] = self.shift.unwrap_or([0, 0]);
            self.shift = Some([u + du, v + dv]);
        }
        if !aimed {
            if let Some(t) = form.turn {
                self.turn = Some(self.turn.unwrap_or(0) + t);
            }
            if !turned && self.to.is_none() && form.to.is_some() {
                self.to = form.to;
                self.bend = self.bend.take().or_else(|| form.bend.clone());
            }
        }
    }
}

/// The forms named in `variant`, in slot order, with `rest` last: it has the final word on angles and legs.
fn chosen<'a>(spec: &Posed, body: &'a Body) -> Result<Vec<&'a Variant>, Fault> {
    let mut picks: Vec<_> = spec.variant.iter().collect();
    picks.sort_by_key(|(slot, _)| *slot == "rest");
    picks
        .into_iter()
        .map(|(slot, name)| {
            let slots = &body.rig.variants;
            let list = |names: Vec<&String>| names.into_iter().map(String::as_str).collect::<Vec<_>>().join(", ");
            let forms = slots.get(slot).ok_or_else(|| {
                if slots.is_empty() {
                    format!("body {:?} has no variants: remove `variant`", spec.body)
                } else {
                    format!("variant {slot:?} is not in body {:?}; use one of: {}", spec.body, list(slots.keys().collect()))
                }
            })?;
            forms.get(name).ok_or_else(|| format!("variant {slot:?}: {name:?} is unknown; use one of: {}", list(forms.keys().collect())))
        })
        .collect()
}

/// The body's parts with the chosen forms and then the element's own `remove` and `parts` applied, in paint
/// order, each with its joint.
fn collect(spec: &Posed, body: &Body, chosen: &[&Variant], unknown_joint: &dyn Fn(&str) -> String) -> Result<Vec<Placed>, Fault> {
    let joints = &body.rig.joints;
    let joint_of = |id: &str| joints.iter().position(|j| j.parts.iter().any(|p| p == id));
    let root = (!joints.is_empty()).then_some(0);
    let mut out: Vec<Placed> = body
        .source
        .parts
        .iter()
        .map(|p| Placed { part: p.clone(), joint: joint_of(&p.id).or(root), level: false })
        .collect();
    let mut gone = BTreeSet::new();
    for v in chosen {
        change(&mut out, &mut gone, &v.remove, &v.parts, body, spec, unknown_joint)?;
    }
    change(&mut out, &mut gone, &spec.remove, &spec.parts, body, spec, unknown_joint)?;
    // A part clipped to a removed part goes with it.
    let mut kept = BTreeSet::new();
    out.retain(|p| {
        let keep = p.part.clip.as_ref().is_none_or(|c| kept.contains(c) || !gone.contains(c));
        if keep {
            kept.insert(p.part.id.clone());
        }
        keep
    });
    Ok(out)
}

/// Takes parts out, then adds or replaces parts.
fn change(
    out: &mut Vec<Placed>,
    gone: &mut BTreeSet<String>,
    remove: &[String],
    parts: &[Map<String, Value>],
    body: &Body,
    spec: &Posed,
    unknown_joint: &dyn Fn(&str) -> String,
) -> Result<(), Fault> {
    let joints = &body.rig.joints;
    let root = (!joints.is_empty()).then_some(0);
    for name in remove {
        let ids: Vec<String> = if out.iter().any(|p| &p.part.id == name) || body.source.parts.iter().any(|p| &p.id == name) {
            vec![name.clone()]
        } else if let Some(j) = joints.iter().position(|j| &j.name == name) {
            out.iter().filter(|p| p.joint == Some(j)).map(|p| p.part.id.clone()).collect()
        } else {
            let ids: Vec<_> = out.iter().map(|p| p.part.id.as_str()).collect();
            let names: Vec<_> = joints.iter().map(|j| j.name.as_str()).collect();
            return Err(format!(
                "remove {name:?}: body {:?} has no such part or joint; parts: {}; joints: {}",
                spec.body,
                ids.join(", "),
                names.join(", ")
            ));
        };
        out.retain(|p| !ids.contains(&p.part.id));
        gone.extend(ids);
    }

    for entry in parts {
        let mut entry = entry.clone();
        let on = entry.remove("on");
        let behind = entry.remove("behind");
        let level = match entry.remove("level") {
            None => None,
            Some(Value::Bool(v)) => Some(v),
            Some(_) => return Err("`level` on a part is true or false".into()),
        };
        let part: Part = serde_json::from_value(Value::Object(entry.clone())).map_err(|e| {
            format!(
                "part {}: {e}: a part takes id, ramp, shape, tone, texture, clip, mirror, repeat, spin, cover, on, behind, level",
                entry.get("id").map_or_else(|| "without id".into(), Value::to_string)
            )
        })?;
        let joint = match &on {
            None => None,
            Some(v) => {
                let name = v.as_str().unwrap_or_default();
                Some(joints.iter().position(|j| j.name == name).ok_or_else(|| unknown_joint(name))?)
            }
        };
        let old = out.iter().position(|p| p.part.id == part.id);
        let joint = joint.or_else(|| old.and_then(|i| out[i].joint)).or(root);
        let level = level.unwrap_or_else(|| old.is_some_and(|i| out[i].level));
        let new = Placed { part, joint, level };
        let at = match behind {
            None | Some(Value::Bool(false)) => None,
            Some(Value::Bool(true)) => Some(0),
            Some(Value::String(id)) => {
                Some(out.iter().position(|p| p.part.id == id).ok_or_else(|| {
                    let ids: Vec<_> = out.iter().map(|p| p.part.id.as_str()).collect();
                    format!("part {:?}: behind {id:?} is not a part; use true or one of: {}", new.part.id, ids.join(", "))
                })?)
            }
            Some(_) => return Err(format!("part {:?}: `behind` is true or a part id", new.part.id)),
        };
        match (old, at) {
            (Some(i), None) => out[i] = new,
            (Some(i), Some(mut at)) => {
                out.remove(i);
                if i < at {
                    at -= 1;
                }
                out.insert(at, new);
            }
            // Several parts behind the whole body keep the order they were written in.
            (None, Some(0)) => {
                let first = out.iter().take_while(|p| behind_all(parts, &p.part.id)).count();
                out.insert(first, new);
            }
            (None, Some(at)) => out.insert(at, new),
            (None, None) => out.push(new),
        }
    }
    Ok(())
}

fn behind_all(parts: &[Map<String, Value>], id: &str) -> bool {
    parts.iter().any(|p| p.get("id").and_then(Value::as_str) == Some(id) && p.get("behind") == Some(&Value::Bool(true)))
}

/// Renames ramps and checks that every part ends up with a material of the scene.
fn recolour(spec: &Posed, body: &Body, mut parts: Vec<Placed>, materials: Option<&[&str]>) -> Result<Vec<Placed>, Fault> {
    let mut used: BTreeSet<String> = parts.iter().map(|p| p.part.ramp.clone()).collect();
    let listed = materials.map(|m| m.join(", ")).unwrap_or_default();
    used.extend(body.source.parts.iter().map(|p| p.ramp.clone()));
    // Ramps of forms that were not chosen are fine too: a list copied from `scene bodies` must load.
    let forms = body.rig.variants.values().flat_map(BTreeMap::values).flat_map(|v| &v.parts);
    used.extend(forms.filter_map(|p| p.get("ramp").and_then(Value::as_str)).map(String::from));
    for (from, to) in &spec.ramps {
        if !used.contains(from) {
            let names: Vec<_> = used.iter().map(String::as_str).collect();
            return Err(format!("ramps {from:?}: no part uses it; the ramps to rename are: {}", names.join(", ")));
        }
        if materials.is_some_and(|m| !m.contains(&to.as_str())) {
            return Err(format!("ramps {from:?}: {to:?} is not a material of the scene; use one of: {listed}"));
        }
    }
    for p in &mut parts {
        if let Some(to) = spec.ramps.get(&p.part.ramp) {
            p.part.ramp.clone_from(to);
        } else if materials.is_some_and(|m| !m.contains(&p.part.ramp.as_str())) {
            return Err(format!(
                "part {:?} uses ramp {:?}, which is not a material of the scene: add it to `ramps`, like {{{:?}: \"<material>\"}}; materials: {listed}",
                p.part.id, p.part.ramp, p.part.ramp
            ));
        }
    }
    Ok(parts)
}

/// Where one joint takes its parts.
#[derive(Clone, Copy)]
struct Xf {
    /// Pivot in rest pose and posed, body units times [`SUB`].
    from: Pt,
    to: Pt,
    /// The rest bone, `end - at`, in the same units.
    axis: Pt,
    stretch: i64,
    /// Ten thousandths.
    scale: i64,
    /// `(cos, sin)` times [`ONE`]; positive turns clockwise on screen.
    rot: Pt,
}

impl Xf {
    /// Stretch, scale and turn of an offset from the pivot.
    fn vector(&self, (mut x, mut y): Pt) -> Pt {
        if self.stretch != 100 {
            let (ax, ay) = self.axis;
            let len = (ax * ax + ay * ay).max(1);
            let dot = x * ax + y * ay;
            x += ax * dot / len * (self.stretch - 100) / 100;
            y += ay * dot / len * (self.stretch - 100) / 100;
        }
        let (x, y) = (x * self.scale / 10_000, y * self.scale / 10_000);
        turn(self.rot, (x, y))
    }

    fn point(&self, p: Pt) -> Pt {
        let (x, y) = self.vector((p.0 - self.from.0, p.1 - self.from.1));
        (self.to.0 + x, self.to.1 + y)
    }

    fn straight(&self) -> bool {
        self.rot == (ONE, 0) && self.stretch == 100
    }
}

fn turn((c, s): Pt, (x, y): Pt) -> Pt {
    (div(x * c - y * s), div(x * s + y * c))
}

fn div(v: i64) -> i64 {
    (v + ONE / 2).div_euclid(ONE)
}

fn length((x, y): Pt) -> i64 {
    (x * x + y * y).isqrt()
}

/// The turn that takes the direction of `a` to the direction of `b`.
fn between(a: Pt, b: Pt) -> Pt {
    let n = (length(a) * length(b)).max(1);
    ((a.0 * b.0 + a.1 * b.1) * ONE / n, (a.0 * b.1 - a.1 * b.0) * ONE / n)
}

/// One transform per joint, and the `to` points that could not be reached. `drop` is how far the posed figure
/// moves down to stand on the ground. Parents are listed before their children.
fn solve(joints: &[Joint], moves: &[Move], drop: i64) -> (Vec<Xf>, Vec<Value>) {
    let find = |name: &str| joints.iter().position(|j| j.name == name);
    let sub = |p: [i64; 2]| (p[0] * SUB, p[1] * SUB);
    let mut out: Vec<Xf> = Vec::with_capacity(joints.len());
    // World turns set by a reach, for the two joints of the limb.
    let mut aimed: BTreeMap<usize, Pt> = BTreeMap::new();
    let mut problems = Vec::new();
    for (i, j) in joints.iter().enumerate() {
        let parent = j.parent.as_deref().and_then(find).map(|p| out[p]);
        let m = &moves[i];
        let (sin, cos) = sin_cos((m.turn.unwrap_or(0) * 100).rem_euclid(36_000));
        let own = (cos, sin);
        let (up_rot, up_scale) = parent.map_or(((ONE, 0), 10_000), |p| (p.rot, p.scale));
        let at = sub(j.at);
        let mut pivot = parent.map_or(at, |p| p.point(at));
        if let Some([du, dv]) = m.shift {
            let (x, y) = turn(up_rot, (du * SUB * up_scale / 10_000, dv * SUB * up_scale / 10_000));
            pivot = (pivot.0 + x, pivot.1 + y);
        }
        let end = sub(j.end);
        let mut xf = Xf {
            from: at,
            to: pivot,
            axis: (end.0 - at.0, end.1 - at.1),
            stretch: m.stretch.unwrap_or(100),
            scale: up_scale * m.scale.unwrap_or(100) / 100,
            rot: match aimed.get(&i) {
                Some(&r) => r,
                None if j.level => own,
                None => turn(up_rot, own),
            },
        };
        if let (Some(target), Some(limb)) = (m.to, &j.limb) {
            if let Some(k) = find(&limb.lower) {
                let low = &joints[k];
                let lm = &moves[k];
                // The lower joint as it would hang with no turn of its own.
                let elbow = xf.point(sub(low.at));
                let lower = Xf {
                    from: sub(low.at),
                    to: elbow,
                    axis: (sub(low.end).0 - sub(low.at).0, sub(low.end).1 - sub(low.at).1),
                    stretch: lm.stretch.unwrap_or(100),
                    scale: xf.scale * lm.scale.unwrap_or(100) / 100,
                    rot: xf.rot,
                };
                let tip = lower.point(sub(low.end));
                let upper_bone = (elbow.0 - pivot.0, elbow.1 - pivot.1);
                let lower_bone = (tip.0 - elbow.0, tip.1 - elbow.1);
                // A level foot keeps its shape, so the ankle aims a fixed step short of the sole.
                let foot = limb.foot.as_deref().and_then(find).map(|f| {
                    let (fj, fm) = (&joints[f], &moves[f]);
                    let (sin, cos) = sin_cos((fm.turn.unwrap_or(0) * 100).rem_euclid(36_000));
                    let foot = Xf {
                        from: sub(fj.at),
                        to: (0, 0),
                        axis: (sub(fj.end).0 - sub(fj.at).0, sub(fj.end).1 - sub(fj.at).1),
                        stretch: fm.stretch.unwrap_or(100),
                        scale: lower.scale * fm.scale.unwrap_or(100) / 100,
                        rot: (cos, sin),
                    };
                    foot.point(sub(fj.end))
                });
                let off = foot.unwrap_or((0, 0));
                let goal = (target[0] * SUB - off.0, target[1] * SUB - drop - off.1);
                let (a, b) = (length(upper_bone).max(1), length(lower_bone).max(1));
                let away = (goal.0 - pivot.0, goal.1 - pivot.1);
                let want = length(away).max(1);
                let d = want.clamp((a - b).abs().max(1), a + b);
                let along = (a * a - b * b + d * d) / (2 * d);
                let high = (a * a - along * along).max(0).isqrt();
                let side = if m.bend.is_some() { -limb.bend } else { limb.bend };
                let unit = |v: i64| v * ONE / want;
                let (dx, dy) = (unit(away.0), unit(away.1));
                let mid = (
                    pivot.0 + div(dx * along + dy * side * high),
                    pivot.1 + div(dy * along - dx * side * high),
                );
                let hand = (pivot.0 + div(dx * d), pivot.1 + div(dy * d));
                xf.rot = turn(between(upper_bone, (mid.0 - pivot.0, mid.1 - pivot.1)), xf.rot);
                let lower_turn = between(lower_bone, (hand.0 - mid.0, hand.1 - mid.1));
                aimed.insert(k, turn(lower_turn, lower.rot));
                let unit_of = |v: i64| (v + SUB / 2).div_euclid(SUB);
                let got = [unit_of(hand.0 + off.0), unit_of(hand.1 + off.1 + drop)];
                // A miss that rounds to the point asked for is no miss.
                if (want - d).abs() > SUB / 2 && got != target {
                    let top = [unit_of(pivot.0), unit_of(pivot.1 + drop)];
                    let (side_word, reach) = if want > d { ("far", a + b) } else { ("near", (a - b).abs()) };
                    problems.push(problem(
                        "reach",
                        &j.name,
                        "units",
                        unit_of(want),
                        unit_of(reach),
                        format!(
                            "{}: to [{}, {}] is too {side_word}: {} units from its top joint at {top:?}, it reaches {} there: use to {got:?}, or bring the joint closer with `move` on a parent",
                            j.name,
                            target[0],
                            target[1],
                            unit_of(want),
                            unit_of(reach)
                        ),
                    ));
                }
            }
        }
        out.push(xf);
    }
    (out, problems)
}

/// The parts moved by their joints, in a grid `fine` times the body's, `drop` not applied to `v`.
fn posed_parts(parts: &[Placed], xf: &[Xf], drop: i64, fine: i64) -> Result<Vec<Part>, Fault> {
    let still = Xf { from: (0, 0), to: (0, 0), axis: (0, 1), stretch: 100, scale: 10_000, rot: (ONE, 0) };
    let mut out = Vec::with_capacity(parts.len());
    for p in parts {
        let mut t = p.joint.map_or(still, |j| xf[j]);
        if p.level {
            // Held at the middle of the bone: something carried hangs or stands as drawn, however the arm turns.
            let grip = (t.from.0 + t.axis.0 / 2, t.from.1 + t.axis.1 / 2);
            t = Xf { from: grip, to: t.point(grip), stretch: 100, rot: (ONE, 0), ..t };
        }
        let part = &p.part;
        let mut copies = vec![part.clone()];
        // A turned mirror is no longer a mirror: write both halves out.
        if let (Some(axis), false) = (part.mirror, t.straight()) {
            copies[0].mirror = None;
            let mut other = copies[0].clone();
            other.id = format!("{}-mirror", part.id);
            flip_about(&mut other, axis);
            copies.push(other);
        }
        for mut c in copies {
            place(&mut c, &t, drop, fine)?;
            out.push(c);
        }
    }
    Ok(out)
}

fn flip_about(p: &mut Part, axis: i16) {
    let m = |u: &mut i16| *u = axis.saturating_mul(2).saturating_sub(*u);
    match &mut p.shape {
        Shape::Poly(v) | Shape::Blob(v) => v.iter_mut().for_each(|q| m(&mut q[0])),
        Shape::Line { pts, .. } | Shape::Curve { pts, .. } => pts.iter_mut().for_each(|q| m(&mut q[0])),
        Shape::Ellipse(e) => m(&mut e[0]),
    }
    if let Some(r) = &mut p.repeat {
        r[1] = -r[1];
    }
    if let Some(s) = &mut p.spin {
        m(&mut s[1]);
    }
}

fn small(v: i64) -> Result<i16, Fault> {
    i16::try_from(v)
        .ok()
        .filter(|v| v.unsigned_abs() <= 1024)
        .ok_or_else(|| "a posed point falls outside -256..256 grid units: use less stretch, scale or move".into())
}

fn place(p: &mut Part, t: &Xf, drop: i64, fine: i64) -> Result<(), Fault> {
    let round = |v: i64| (v * fine + SUB / 2).div_euclid(SUB);
    let point = |q: &[i16; 2]| -> Result<[i16; 2], Fault> {
        let (x, y) = t.point((i64::from(q[0]) * SUB, i64::from(q[1]) * SUB));
        Ok([small(round(x))?, small(round(y + drop))?])
    };
    let size = |v: i64| (v * fine * t.scale + 5_000) / 10_000;
    let width = |w: [u16; 2]| w.map(|w| size(i64::from(w)).clamp(0, 512) as u16);
    let axis_u = p.mirror.map(|m| point(&[m, 0]));
    let spin = p.spin;
    let repeat = p.repeat;
    p.shape = match &p.shape {
        Shape::Poly(v) => Shape::Poly(v.iter().map(point).collect::<Result<_, _>>()?),
        Shape::Blob(v) => Shape::Blob(v.iter().map(point).collect::<Result<_, _>>()?),
        Shape::Line { pts, width: w } => Shape::Line { pts: pts.iter().map(point).collect::<Result<_, _>>()?, width: width(*w) },
        Shape::Curve { pts, width: w } => Shape::Curve { pts: pts.iter().map(point).collect::<Result<_, _>>()?, width: width(*w) },
        Shape::Ellipse([cu, cv, ru, rv]) => {
            let [cu, cv, ru, rv] = [*cu, *cv, *ru, *rv].map(|v| i64::from(v) * SUB);
            if t.straight() {
                let [u, v] = point(&[(cu / SUB) as i16, (cv / SUB) as i16])?;
                Shape::Ellipse([u, v, small(size(ru / SUB).max(1))?, small(size(rv / SUB).max(1))?])
            } else {
                let ring = ellipse_pts(cu, cv, ru, rv)
                    .into_iter()
                    .map(|q| {
                        let (x, y) = t.point(q);
                        Ok([small(round(x))?, small(round(y + drop))?])
                    })
                    .collect::<Result<_, Fault>>()?;
                Shape::Blob(ring)
            }
        }
    };
    if let Some(Ok([u, _])) = axis_u {
        p.mirror = Some(u);
    }
    if let Some([n, du, dv]) = repeat {
        let (x, y) = t.vector((i64::from(du) * SUB, i64::from(dv) * SUB));
        p.repeat = Some([n, small(round(x))?, small(round(y))?]);
    }
    if let Some([n, cu, cv]) = spin {
        let [u, v] = point(&[cu, cv])?;
        p.spin = Some([n, u, v]);
    }
    Ok(())
}

/// Moves a placed part so that the topmost row of the figure is `v = 0`.
fn lift(p: &mut Part, up: i64) -> Result<(), Fault> {
    let shift = |v: &mut i16| -> Result<(), Fault> {
        *v = small(i64::from(*v) - up)?;
        Ok(())
    };
    match &mut p.shape {
        Shape::Poly(v) | Shape::Blob(v) => v.iter_mut().try_for_each(|q| shift(&mut q[1]))?,
        Shape::Line { pts, .. } | Shape::Curve { pts, .. } => pts.iter_mut().try_for_each(|q| shift(&mut q[1]))?,
        Shape::Ellipse(e) => shift(&mut e[1])?,
    }
    if let Some(s) = &mut p.spin {
        shift(&mut s[2])?;
    }
    Ok(())
}
