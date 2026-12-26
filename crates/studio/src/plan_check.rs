//! `scene plan-check`: faults of a layout that can be told from its numbers, before anything is drawn.
//! Boxes are `[x0, y0, x1, y1]`; `x1` and `y1` are the first column and row outside. `y1` is the foot row.

use crate::checks::{graded, is_error, problem};
use crate::error::StudioError;
use crate::scene::{FILLER, Role, SCENE_MAX_BYTES, names, words};
use crate::staging::{self, SCALE_SLACK};
use crate::validate_scene::read_capped;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::Path;

pub const LAYOUT_SCHEMA: u32 = 1;
pub type Bbox = [i32; 4];

/// Largest coordinate and `real_cm` accepted, so that no sum or product can overflow.
const MAX_COORD: i32 = 10_000;
const MAX_REAL_CM: u32 = 100_000;
/// Largest share of the canvas, in percent, that may hold no declared content.
const MAX_BLANK: usize = 25;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Size {
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TimeOfDay {
    Day,
    Golden,
    Dusk,
    Night,
    IndoorDay,
    IndoorFire,
    Overcast,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Weather {
    None,
    Rain,
    Snow,
    Fog,
    Mist,
    Wind,
    Dust,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Tone {
    Dark,
    Mid,
    Light,
}

/// What an element is to the layout.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Part {
    Backdrop,
    Subject,
    Secondary,
    Prop,
    Near,
    Detail,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ValuePlanes {
    pub background: Tone,
    pub main_subject: Tone,
    pub foreground: Tone,
    #[serde(default)]
    pub accent_color: Option<String>,
    #[serde(default)]
    pub accent_item: Option<String>,
}

/// The area kept quiet around the focal point.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Zone {
    pub x0: i32,
    pub y0: i32,
    pub x1: i32,
    pub y1: i32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Surface {
    pub id: String,
    pub top_y: i32,
    pub x0: i32,
    pub x1: i32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Element {
    pub id: String,
    pub role: Part,
    pub bbox: Bbox,
    pub depth: u8,
    #[serde(default)]
    pub supported_by: Option<String>,
    pub covers_words: Vec<String>,
    #[serde(default)]
    pub full_bleed: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Touch {
    pub from_item: String,
    pub from_part: String,
    pub to_item: String,
    pub to_part: String,
    pub point: [i32; 2],
    #[serde(default)]
    pub z_order: Vec<String>,
}

/// A box of the far item that the near item must not cover.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Visible {
    pub name: String,
    pub bbox: Bbox,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Hide {
    pub near_item: String,
    pub far_item: String,
    pub below_y: i32,
    pub must_stay_visible: Vec<Visible>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Group {
    pub name: String,
    pub items: Vec<String>,
}

/// `layout-plan.json`: where everything will be drawn.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LayoutPlan {
    pub schema: u32,
    pub brief: String,
    pub canvas: Size,
    pub horizon_y: i32,
    #[serde(default)]
    pub time_of_day: Option<TimeOfDay>,
    #[serde(default)]
    pub weather: Option<Weather>,
    pub value_planes: ValuePlanes,
    pub calm_zone: Zone,
    pub surfaces: Vec<Surface>,
    pub elements: Vec<Element>,
    pub touches: Vec<Touch>,
    #[serde(default)]
    pub hides: Vec<Hide>,
    pub groups: Vec<Group>,
    #[serde(default)]
    pub omit_words: Vec<String>,
    #[serde(default)]
    pub expressed_words: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ScaleEntry {
    pub id: String,
    pub role: Role,
    pub real_cm: u32,
    pub foot_y: i32,
    pub target_h_px: i32,
}

/// `scale-table.json`: the true size of each element.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ScaleTable {
    pub schema: u32,
    pub horizon_y: i32,
    pub canvas_height: u32,
    pub reference_item: String,
    pub entries: Vec<ScaleEntry>,
}

fn fault(path: &Path, message: String) -> Vec<StudioError> {
    vec![StudioError::new(
        "E_SCENE_LAYOUT",
        path.display().to_string(),
        message,
        "compare with the two example files of the scene-blueprint skill",
    )]
}

fn load<T: DeserializeOwned>(path: &Path) -> Result<T, Vec<StudioError>> {
    let bytes = read_capped(path, SCENE_MAX_BYTES as u64)
        .map_err(|e| fault(path, format!("cannot read {}: {e}", path.display())))?;
    if bytes.len() > SCENE_MAX_BYTES {
        let message = format!("{} is over {SCENE_MAX_BYTES} bytes", path.display());
        return Err(fault(path, message));
    }
    serde_json::from_slice(&bytes).map_err(|e| fault(path, format!("{}: {e}", path.display())))
}

/// Reads both files and checks them.
///
/// ```
/// let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../studio/skills/scene-blueprint");
/// let report = kilnlight_studio::plan_check::check_files(
///     &dir.join("layout-plan.example.json"),
///     &dir.join("scale-table.example.json"),
/// )
/// .unwrap();
/// assert_eq!(report["passed"], true);
/// ```
pub fn check_files(layout: &Path, scale: &Path) -> Result<Value, Vec<StudioError>> {
    let plan: LayoutPlan = load(layout)?;
    let table: ScaleTable = load(scale)?;
    if plan.schema != LAYOUT_SCHEMA {
        return Err(fault(
            layout,
            format!("schema is {}, not {LAYOUT_SCHEMA}", plan.schema),
        ));
    }
    if table.schema != LAYOUT_SCHEMA {
        return Err(fault(
            scale,
            format!("schema is {}, not {LAYOUT_SCHEMA}", table.schema),
        ));
    }
    let Size { width, height } = plan.canvas;
    if !(64..=1920).contains(&width) || !(64..=1080).contains(&height) {
        return Err(fault(
            layout,
            format!("canvas {width}x{height} is outside 64..=1920 x 64..=1080"),
        ));
    }
    let near = |v: i32| (-MAX_COORD..=MAX_COORD).contains(&v);
    let z = &plan.calm_zone;
    let calm = [z.x0, z.y0, z.x1, z.y1];
    let seen = plan.hides.iter().flat_map(|h| {
        h.must_stay_visible
            .iter()
            .map(|v| (v.name.as_str(), v.bbox))
    });
    let boxes = plan
        .elements
        .iter()
        .map(|e| (e.id.as_str(), e.bbox))
        .chain(seen)
        .chain([("calm_zone", calm)]);
    for (name, b) in boxes {
        if b[0] >= b[2] || b[1] >= b[3] || !b.iter().all(|v| near(*v)) {
            let message =
                format!("box of {name} is {b:?}: need x0 < x1 and y0 < y1, within {MAX_COORD}");
            return Err(fault(layout, message));
        }
    }
    if !near(plan.horizon_y) {
        return Err(fault(
            layout,
            format!("horizon_y {} is out of range", plan.horizon_y),
        ));
    }
    if let Some(h) = plan.hides.iter().find(|h| !near(h.below_y)) {
        return Err(fault(
            layout,
            format!("below_y {} is out of range", h.below_y),
        ));
    }
    if let Some(e) = table.entries.iter().find(|e| e.real_cm > MAX_REAL_CM) {
        return Err(fault(
            scale,
            format!("real_cm of {} is over {MAX_REAL_CM}", e.id),
        ));
    }
    Ok(plan_check(&plan, &table))
}

fn say(check: &str, item: &str, (got, want): (i64, i64), warning: bool, message: String) -> Value {
    let mut p = graded(problem(check, item, "plan", got, want, message), warning);
    p["item"] = item.into();
    p
}

fn find<'a>(plan: &'a LayoutPlan, id: &str) -> Option<&'a Element> {
    plan.elements.iter().find(|e| e.id == id)
}

/// The row an element stands on: its own, or that of what carries it, short of the backdrop.
fn foot_row(plan: &LayoutPlan, element: &Element) -> i32 {
    let mut at = element;
    for _ in 0..plan.elements.len() {
        let carrier = at.supported_by.as_deref().and_then(|id| find(plan, id));
        match carrier.filter(|c| c.role != Part::Backdrop) {
            Some(c) => at = c,
            None => break,
        }
    }
    at.bbox[3]
}

/// Largest rectangle of the rows from `top` that no box covers: its area and its box.
fn largest_open(w: usize, h: usize, top: usize, boxes: &[Bbox]) -> (usize, [usize; 4]) {
    let covers = |b: &Bbox, x: usize, y: usize| {
        let (x, y) = (x as i32, y as i32);
        b[0] <= x && x < b[2] && b[1] <= y && y < b[3]
    };
    let mut best = (0, [0; 4]);
    let mut tall = vec![0usize; w];
    for y in top..h {
        for (x, t) in tall.iter_mut().enumerate() {
            *t = if boxes.iter().any(|b| covers(b, x, y)) {
                0
            } else {
                *t + 1
            };
        }
        let mut open: Vec<(usize, usize)> = Vec::new();
        for x in 0..=w {
            let t = tall.get(x).copied().unwrap_or(0);
            let mut start = x;
            while let Some((s, high)) = open.last().copied().filter(|o| o.1 >= t) {
                open.pop();
                if high * (x - s) > best.0 {
                    best = (high * (x - s), [s, y + 1 - high, x, y + 1]);
                }
                start = s;
            }
            open.push((start, t));
        }
    }
    best
}

fn unknown_ids(plan: &LayoutPlan, table: &ScaleTable, out: &mut Vec<Value>) {
    let mut named: Vec<(&str, &str)> = Vec::new();
    for e in &plan.elements {
        if let Some(s) = e.supported_by.as_deref() {
            if s != "air" && !plan.surfaces.iter().any(|x| x.id == s) {
                named.push((s, "supported_by"));
            }
        }
    }
    named.extend(plan.touches.iter().flat_map(|t| {
        [
            (t.from_item.as_str(), "touches"),
            (t.to_item.as_str(), "touches"),
        ]
    }));
    named.extend(plan.hides.iter().flat_map(|h| {
        [
            (h.near_item.as_str(), "hides"),
            (h.far_item.as_str(), "hides"),
        ]
    }));
    named.extend(
        plan.groups
            .iter()
            .flat_map(|g| g.items.iter().map(|i| (i.as_str(), "groups"))),
    );
    named.extend(
        table
            .entries
            .iter()
            .map(|e| (e.id.as_str(), "the scale table")),
    );
    named.push((table.reference_item.as_str(), "reference_item"));
    let mut told: Vec<&str> = Vec::new();
    for (id, place) in named {
        if find(plan, id).is_none() && !told.contains(&id) {
            told.push(id);
            let message = format!("{place} names {id}, which is not an element of the layout");
            out.push(say("unknown_id", id, (0, 1), false, message));
        }
    }
}

fn table_faults(plan: &LayoutPlan, table: &ScaleTable, out: &mut Vec<Value>) {
    if table.horizon_y != plan.horizon_y {
        let message = format!(
            "the scale table has horizon_y {}, the layout {}",
            table.horizon_y, plan.horizon_y
        );
        out.push(say(
            "mismatch",
            "scene",
            (table.horizon_y.into(), plan.horizon_y.into()),
            false,
            message,
        ));
    }
    if table.canvas_height != plan.canvas.height {
        let message = format!(
            "the scale table has canvas_height {}, the layout {}",
            table.canvas_height, plan.canvas.height
        );
        out.push(say(
            "mismatch",
            "scene",
            (table.canvas_height.into(), plan.canvas.height.into()),
            false,
            message,
        ));
    }
    for entry in &table.entries {
        let Some(e) = find(plan, &entry.id) else {
            continue;
        };
        let pairs = [
            ("foot_y", entry.foot_y, i64::from(e.bbox[3])),
            (
                "target_h_px",
                entry.target_h_px,
                i64::from(e.bbox[3] - e.bbox[1]),
            ),
        ];
        for (field, told, boxed) in pairs {
            if (i64::from(told) - boxed).abs() > 2 {
                let message = format!(
                    "{} has {field} {told} in the scale table, but its box gives {boxed}",
                    e.id
                );
                out.push(say("mismatch", &e.id, (told.into(), boxed), false, message));
            }
        }
    }
    let has = |id: &str| table.entries.iter().any(|x| x.id == id);
    for e in &plan.elements {
        let sized = matches!(e.role, Part::Subject | Part::Secondary | Part::Prop);
        if (sized || e.id == table.reference_item) && !has(&e.id) {
            let message = format!("{} has no entry in the scale table", e.id);
            out.push(say("scale_missing", &e.id, (0, 1), false, message));
        }
    }
}

fn cover_faults(plan: &LayoutPlan, out: &mut Vec<Value>) {
    let (w, h) = (plan.canvas.width as usize, plan.canvas.height as usize);
    let boxes: Vec<Bbox> = plan
        .elements
        .iter()
        .filter(|e| e.role == Part::Backdrop)
        .map(|e| e.bbox)
        .collect();
    let mut gap = largest_open(w, h, 0, &boxes);
    let mut who = "the backdrop boxes together leave".to_string();
    for e in plan.elements.iter().filter(|e| e.full_bleed) {
        if gap.0 == 0 {
            gap = largest_open(w, h, 0, &[e.bbox]);
            who = format!("{} is full_bleed but leaves", e.id);
        }
    }
    if gap.0 > 0 {
        let message = format!(
            "{who} canvas pixels open, at {:?}; widen to 0,0,{w},{h}",
            gap.1
        );
        out.push(say(
            "backdrop_edges",
            "scene",
            (gap.0 as i64, 0),
            false,
            message,
        ));
    }

    let indoor = matches!(
        plan.time_of_day,
        Some(TimeOfDay::IndoorDay | TimeOfDay::IndoorFire)
    );
    let z = &plan.calm_zone;
    let mut content: Vec<Bbox> = plan
        .elements
        .iter()
        .filter(|e| e.role != Part::Backdrop)
        .map(|e| e.bbox)
        .collect();
    content.push([z.x0, z.y0, z.x1, z.y1]);
    // Open sky may be flat.
    let top = if indoor {
        0
    } else {
        (plan.horizon_y.max(0) as usize).min(h)
    };
    let (area, at) = largest_open(w, h, top, &content);
    let percent = area * 100 / (w * h);
    if percent > MAX_BLANK {
        let message = format!(
            "{percent}% of the canvas holds nothing, at {at:?} (at most {MAX_BLANK}%); add or move content there"
        );
        out.push(say(
            "blank_area",
            "scene",
            (percent as i64, MAX_BLANK as i64),
            !indoor,
            message,
        ));
    }
}

fn brief_faults(plan: &LayoutPlan, out: &mut Vec<Value>) {
    let told: Vec<String> = plan
        .elements
        .iter()
        .flat_map(|e| e.covers_words.iter())
        .chain(&plan.omit_words)
        .chain(plan.expressed_words.keys())
        .flat_map(|t| words(t))
        .collect();
    let mut left: Vec<String> = Vec::new();
    for w in words(&plan.brief) {
        if w.len() > 2
            && !FILLER.contains(&w.as_str())
            && !told.iter().any(|t| names(&w, t))
            && !left.contains(&w)
        {
            left.push(w);
        }
    }
    if !left.is_empty() {
        let message = format!(
            "no element covers these words of the brief: {}; add each to covers_words, omit_words or expressed_words",
            left.join(", ")
        );
        out.push(say(
            "brief_words",
            "scene",
            (left.len() as i64, 0),
            false,
            message,
        ));
    }
}

/// Hidden parts, depth order, touch points and the calm zone.
fn contact_faults(plan: &LayoutPlan, out: &mut Vec<Value>) {
    for hide in &plan.hides {
        let (Some(near), Some(far)) = (find(plan, &hide.near_item), find(plan, &hide.far_item))
        else {
            continue;
        };
        if near.depth >= far.depth {
            let message = format!(
                "{} hides {}, so its depth {} must be less than {}",
                near.id, far.id, near.depth, far.depth
            );
            out.push(say(
                "order",
                &near.id,
                (near.depth.into(), far.depth.into()),
                false,
                message,
            ));
        }
        for v in &hide.must_stay_visible {
            let (b, n) = (v.bbox, near.bbox);
            let span = |lo: i32, hi: i32| i64::from(hi - lo).max(0);
            let all = span(b[0], b[2]) * span(b[1], b[3]);
            let covered = span(b[0].max(n[0]), b[2].min(n[2]))
                * span(b[1].max(n[1]).max(hide.below_y), b[3].min(n[3]));
            if covered * 2 >= all {
                let percent = covered * 100 / all.max(1);
                let message = format!(
                    "{percent}% of \"{}\" is behind {}; move it clear of {n:?}",
                    v.name, near.id
                );
                out.push(say("hidden_part", &far.id, (percent, 50), false, message));
            }
        }
    }
    for t in &plan.touches {
        let (Some(from), Some(to)) = (find(plan, &t.from_item), find(plan, &t.to_item)) else {
            continue;
        };
        let [x, y] = t.point;
        let holds = |b: Bbox| x >= b[0] - 1 && x <= b[2] && y >= b[1] - 1 && y <= b[3];
        for e in [from, to] {
            if !holds(e.bbox) {
                let message = format!("the touch point {x},{y} is outside the box of {}", e.id);
                out.push(say("touch_outside", &from.id, (0, 1), false, message));
            }
        }
    }
    let Some(subject) = plan.elements.iter().find(|e| e.role == Part::Subject) else {
        return;
    };
    let z = &plan.calm_zone;
    for e in &plan.elements {
        let b = e.bbox;
        let over = b[0] < z.x1 && z.x0 < b[2] && b[1] < z.y1 && z.y0 < b[3];
        if over && !matches!(e.role, Part::Backdrop | Part::Subject) && e.depth > subject.depth {
            let message = format!(
                "{} is behind {} and inside the calm zone; move it out",
                e.id, subject.id
            );
            out.push(say(
                "calm_zone",
                &e.id,
                (e.depth.into(), subject.depth.into()),
                false,
                message,
            ));
        }
    }
}

/// Box heights against the reference item. Returns the allowed `[low, most]` of each element judged.
fn scale_faults(
    plan: &LayoutPlan,
    table: &ScaleTable,
    out: &mut Vec<Value>,
) -> BTreeMap<String, [i64; 2]> {
    let mut allowed = BTreeMap::new();
    let entry_of = |id: &str| table.entries.iter().find(|x| x.id == id);
    let (Some(m), Some(m_entry)) = (
        find(plan, &table.reference_item),
        entry_of(&table.reference_item),
    ) else {
        return allowed;
    };
    let m_row = foot_row(plan, m);
    for e in &plan.elements {
        let sized = matches!(e.role, Part::Subject | Part::Secondary | Part::Prop);
        if !sized || e.id == m.id || e.supported_by.as_deref() == Some("air") {
            continue;
        }
        let Some(entry) = entry_of(&e.id) else {
            continue;
        };
        let row = foot_row(plan, e);
        let high = |b: &Bbox| i64::from(b[3] - b[1]);
        let cm = i64::from(m_entry.real_cm.max(1));
        let same = (high(&m.bbox) * i64::from(entry.real_cm) + cm / 2) / cm;
        let deep = i64::from(m_row - plan.horizon_y);
        let seen = if deep > 0 {
            i64::from(row - plan.horizon_y).max(0) * 1000 / deep
        } else {
            1000
        };
        let low = same * seen.min(1000) / 1000;
        let most = (same * seen.max(1000) / 1000)
            .max(staging::least_height(entry.role, plan.canvas.height.into()));
        allowed.insert(e.id.clone(), [low, most]);
        let got = high(&e.bbox);
        let (big, little) = (
            got * 100 > most * (100 + SCALE_SLACK),
            got * 100 < low * (100 - SCALE_SLACK),
        );
        if big || little {
            let near_miss = if big {
                got * 10_000 <= most * (100 + SCALE_SLACK) * 115
            } else {
                got * 10_000 >= low * (100 - SCALE_SLACK) * 85
            };
            let want = if big { most } else { low };
            let message = format!(
                "{} is {got} px high; at {} cm beside {} it should be {low} to {most} px",
                e.id, entry.real_cm, m.id
            );
            out.push(say("scale", &e.id, (got, want), near_miss, message));
        }
    }
    allowed
}

/// Every fault of the plan: `{ok, passed, command, summary, errors, warnings, problems, allowed_heights}`.
///
/// ```
/// use kilnlight_studio::plan_check::{LayoutPlan, ScaleTable, plan_check};
/// let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../studio/skills/scene-blueprint");
/// let read = |name: &str| std::fs::read(dir.join(name)).unwrap();
/// let plan: LayoutPlan = serde_json::from_slice(&read("layout-plan.example.json")).unwrap();
/// let table: ScaleTable = serde_json::from_slice(&read("scale-table.example.json")).unwrap();
/// let report = plan_check(&plan, &table);
/// assert_eq!(report["errors"], 0);
/// assert_eq!(report["warnings"], 0);
/// ```
pub fn plan_check(plan: &LayoutPlan, table: &ScaleTable) -> Value {
    let mut problems = Vec::new();
    unknown_ids(plan, table, &mut problems);
    table_faults(plan, table, &mut problems);
    cover_faults(plan, &mut problems);
    brief_faults(plan, &mut problems);
    contact_faults(plan, &mut problems);
    let allowed = scale_faults(plan, table, &mut problems);
    problems.sort_by_key(|p| !is_error(p));
    let errors = problems.iter().filter(|p| is_error(p)).count();
    let warnings = problems.len() - errors;
    let mut summary = format!("{} problems", problems.len());
    if warnings > 0 {
        summary = format!("{summary} ({warnings} warnings)");
    }
    json!({"ok": true, "passed": errors == 0, "command": "scene plan-check", "summary": summary,
        "errors": errors, "warnings": warnings, "problems": problems, "allowed_heights": allowed})
}
