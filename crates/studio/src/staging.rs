//! Staging (plan 0019): where things stand, how big they are and what they touch, measured so that nobody has
//! to judge it by eye. Active only in scenes with a `look`. Integer-only.

use crate::blueprint::{Blueprint, BpLayer, Flags, Plane, Source};
use crate::checks::problem;
use crate::error::StudioError;
use crate::generators::{drawing, light_side};
use crate::scene::{Role, SceneItem, SceneSpec};
use kilnlight_core::color::Rgba8;
use kilnlight_core::document::Document;
use serde_json::Value;

/// The layer `plan_scene` adds under the things standing on a backdrop.
pub const SHADOW_LAYER: &str = "ground-shadows";
const MAX_LAYERS: usize = 24;
const MAX_COLORS: usize = 64;
const MAX_RAMPS: usize = 16;
const AIR: &str = "air";
/// Allowed difference from the reference pixels per centimetre, percent.
const SCALE_SLACK: i64 = 35;

fn find<'a>(spec: &'a SceneSpec, id: &str) -> Option<&'a SceneItem> {
    spec.items.iter().find(|i| i.id == id)
}

/// Names and ranges of the staging fields. Needs the whole item list, so it runs when the scene is parsed.
pub(crate) fn spec_errors(spec: &SceneSpec) -> Vec<StudioError> {
    let mut e = Vec::new();
    if spec.look.is_none() {
        return e;
    }
    let ids = || spec.items.iter().map(|i| i.id.as_str()).collect::<Vec<_>>().join(", ");
    for (i, item) in spec.items.iter().enumerate() {
        let mut bad = |field: &str, message: String, hint: &'static str| {
            e.push(StudioError::new("E_SCENE_STAGING", format!("/items/{i}/{field}"), message, hint));
        };
        if item.id == SHADOW_LAYER {
            bad("id", format!("the id {SHADOW_LAYER:?} is used by the planner"), "rename the item");
        }
        if item.real_cm.is_some_and(|c| !(1..=100_000).contains(&c)) {
            bad("real_cm", format!("item {:?}: real_cm must be 1..=100000", item.id), "give the true height in centimetres");
        }
        if let Some(on) = item.on.as_deref().filter(|&on| on != AIR) {
            if on == item.id || find(spec, on).is_none() {
                bad(
                    "on",
                    format!("item {:?}: on {on:?} is not another item; use \"air\" or one of: {}", item.id, ids()),
                    "name the item it rests on, or air",
                );
            }
        }
        for t in &item.touches {
            if t == &item.id || find(spec, t).is_none() {
                bad(
                    "touches",
                    format!("item {:?}: touches {t:?} is not another item; use one of: {}", item.id, ids()),
                    "name items it is in contact with",
                );
            }
        }
    }
    e
}

/// In a scene with a `look`, everything that is not a backdrop says how big it is and what it rests on.
pub(crate) fn missing_errors(spec: &SceneSpec) -> Vec<StudioError> {
    if spec.look.is_none() {
        return Vec::new();
    }
    spec.items
        .iter()
        .enumerate()
        .filter(|(_, i)| i.role != Role::Backdrop)
        .filter_map(|(n, item)| {
            let mut want = Vec::new();
            if item.real_cm.is_none() {
                want.push("`real_cm` (its true height in centimetres, as posed)");
            }
            if item.on.is_none() {
                want.push("`on` (the id of the item it rests on, or \"air\")");
            }
            (!want.is_empty()).then(|| {
                StudioError::new(
                    "E_SCENE_STAGING",
                    format!("/items/{n}"),
                    format!("item {:?} needs {}", item.id, want.join(" and ")),
                    "add the fields to the item in scene.json",
                )
            })
        })
        .collect()
}

/// What the checks and the shadows need to know about one item: ground point, `h` and the pixels it paints.
struct Body {
    x: i64,
    y: i64,
    h: i64,
    /// Painted height and width, and the middle of that width.
    tall: i64,
    wide: i64,
    /// Lowest painted row.
    base: i64,
    /// Width and middle of the lowest fifth: what meets the floor.
    foot: i64,
    foot_mid: i64,
}

fn body(item: &SceneItem) -> Option<Body> {
    let (x, y, h) = match item.source.as_ref() {
        Some(Source::Drawing(d)) => (i64::from(d.x), i64::from(d.y), i64::from(d.h)),
        Some(Source::Figure { x, y, h, .. } | Source::Creature { x, y, h, .. } | Source::Prop { x, y, h, .. }) => {
            (i64::from(*x), i64::from(*y), i64::from(*h))
        }
        _ => {
            let [x, y] = item.at?;
            (i64::from(x), i64::from(y), i64::from(item.h?))
        }
    };
    let (mut tall, mut wide) = (h, h / 2);
    let (mut foot, mut foot_mid, mut base) = (h / 2, x, y);
    if let Some(Source::Drawing(d)) = item.source.as_ref() {
        let (cells, w, _, x0, y0) = drawing::whole(d);
        let painted = cells.iter().enumerate().filter(|(_, c)| c.is_some_and(|c| c.body));
        let b = painted.clone().fold(None, |b: Option<[u32; 4]>, (i, _)| {
            let (px, py) = (i as u32 % w, i as u32 / w);
            let r = b.unwrap_or([px, py, px, py]);
            Some([r[0].min(px), r[1].min(py), r[2].max(px), r[3].max(py)])
        });
        if let Some([l, t, r, btm]) = b {
            tall = i64::from(btm - t + 1);
            base = i64::from(y0) + i64::from(btm);
            wide = i64::from(r - l + 1);
            let low = btm.saturating_sub((btm - t) / 5);
            let xs: Vec<u32> = painted.filter(|(i, _)| *i as u32 / w >= low).map(|(i, _)| i as u32 % w).collect();
            let (a, z) = (xs.iter().copied().min().unwrap_or(l), xs.iter().copied().max().unwrap_or(r));
            foot = i64::from(z - a + 1);
            foot_mid = i64::from(x0) + i64::from(a + z) / 2;
        }
    }
    Some(Body { x, y, h, tall, wide, base, foot, foot_mid })
}

/// Adds the shadow layer behind the items and in front of what they stand on. `bp.layers` is already sorted.
pub(crate) fn add_shadows(spec: &SceneSpec, bp: &mut Blueprint) -> Result<(), StudioError> {
    let Some(look) = spec.look.as_ref().filter(|l| l.ground_shadows) else {
        return Ok(());
    };
    let dir = bp.lighting.key.as_ref().map(|k| k.direction.map(i64::from));
    let mut spots = Vec::new();
    for item in spec.items.iter().filter(|i| i.role != Role::Backdrop) {
        let grounded = item
            .on
            .as_deref()
            .and_then(|on| find(spec, on))
            .is_some_and(|s| s.role == Role::Backdrop);
        let Some(b) = body(item).filter(|_| grounded) else { continue };
        // A high key gives a short shadow, a low key a long one, falling away from the light.
        let (len, away) = dir.map_or((0, 0), |[x, y, z]| {
            let flat = (x * x + z * z).isqrt();
            ((b.tall * flat / (3 * y.max(1))).clamp(0, b.tall / 2), -x.signum())
        });
        // As wide as what meets the floor, but never a sliver under a subject on one leg.
        let ru = (b.foot / 2).max(b.wide / 4) + len / 2 + 2;
        let rv = (ru / 8).clamp(2, 6);
        let cu = b.foot_mid + away * len / 2;
        spots.push([cu, b.base + 1, ru, rv].map(|v| v.clamp(-4096, 4096) as i32));
    }
    if spots.is_empty() {
        return Ok(());
    }
    let full = |what: &str| {
        StudioError::new(
            "E_SCENE_SHADOWS",
            "/look/ground_shadows",
            format!("ground shadows need one more {what} and the scene is at the limit"),
            "drop an item or share a material, or set look.ground_shadows to false",
        )
    };
    if bp.layers.len() >= MAX_LAYERS {
        return Err(full("layer (24)"));
    }
    if bp.palette.ramps.len() >= MAX_RAMPS {
        return Err(full("ramp (16)"));
    }
    // The shade, halved, in a colour no material uses: ramp snapping must leave it alone.
    let mut color = Rgba8 { r: look.shade.r / 2, g: look.shade.g / 2, b: look.shade.b / 2, a: 255 };
    while bp.palette.colors.contains(&color) {
        color.b ^= 1;
        color.g = color.g.wrapping_add(u8::from(color.b & 1 == 0));
    }
    if bp.palette.colors.len() >= MAX_COLORS {
        return Err(full("colour (64)"));
    }
    bp.palette.colors.push(color);
    let index = bp.palette.colors.len() - 1;
    // A ramp needs two indices (validation). Only the first is used, so the shade is listed twice.
    bp.palette.ramps.insert(SHADOW_LAYER.into(), vec![index as u8, index as u8]);
    let standing = |l: &BpLayer| spec.items.iter().any(|i| i.id == l.id && i.role != Role::Backdrop);
    let at = bp.layers.iter().position(standing).unwrap_or(bp.layers.len());
    let depth = bp.layers.get(at).map_or(1, BpLayer::effective_depth);
    bp.layers.insert(
        at,
        BpLayer {
            id: SHADOW_LAYER.into(),
            plane: Plane::MidProps,
            depth: Some(depth),
            flags: Flags { casts_shadow: Some(false), receives_shadow: Some(false), ..Flags::default() },
            source: Source::GroundShadow { ramp: SHADOW_LAYER.into(), spots },
        },
    );
    Ok(())
}

/// One item as it was built: its painted, solid pixels.
struct Built<'a> {
    item: &'a SceneItem,
    layer: usize,
    pixels: Vec<(i64, i64)>,
}

/// Staging problems as `(item id, problem)`: `order`, `scale`, `unsupported`, `apart`.
pub(crate) fn problems(spec: &SceneSpec, bp: &Blueprint, doc: &Document, soft: &[Vec<bool>]) -> Vec<(String, Value)> {
    let width = i64::from(doc.width);
    let built: Vec<Built> = spec
        .items
        .iter()
        .filter_map(|item| {
            let layer = doc.layers.iter().position(|l| l.name == item.id)?;
            let pixels = (0..doc.height)
                .flat_map(|y| (0..doc.width).map(move |x| (x, y)))
                .filter(|&(x, y)| {
                    doc.layers[layer].pixels.get(x, y).is_some_and(|p| p.a != 0)
                        && !soft[layer].get((y * doc.width + x) as usize).is_some_and(|&s| s)
                })
                .map(|(x, y)| (i64::from(x), i64::from(y)))
                .collect();
            Some(Built { item, layer, pixels })
        })
        .collect();
    let mut out = Vec::new();
    order(spec, bp, doc, &built, &mut out);
    scale(spec, i64::from(doc.height), &mut out);
    let of = |id: &str| built.iter().find(|b| b.item.id == id);
    for b in built.iter().filter(|b| b.item.role != Role::Backdrop) {
        if let Some(support) = b.item.on.as_deref().and_then(of) {
            unsupported(b, support, &mut out);
        }
    }
    for b in &built {
        for other in b.item.touches.iter().filter_map(|t| of(t)) {
            apart(b, other, (width, i64::from(doc.height)), light_side(bp), &mut out);
        }
    }
    out
}

/// `sky` and `skyline` sit behind `water` and `ground`; a backdrop that fills the canvas sits behind everything
/// that is not a backdrop.
fn order(spec: &SceneSpec, bp: &Blueprint, doc: &Document, built: &[Built], out: &mut Vec<(String, Value)>) {
    let mut report = |id: &str, got: u8, want: u8, message: String| {
        out.push((id.to_string(), problem("order", id, "depth", got.into(), want.into(), message)));
    };
    for (i, far) in bp.layers.iter().enumerate() {
        if !matches!(far.source, Source::Sky { .. } | Source::Skyline { .. }) {
            continue;
        }
        // Layers are sorted deepest first, so an earlier floor is behind this sky.
        let floor = bp.layers[..i]
            .iter()
            .filter(|l| matches!(l.source, Source::Water { .. } | Source::Ground { .. }))
            .map(|l| (l.effective_depth(), l.id.as_str()))
            .max();
        if let Some((depth, floor_id)) = floor {
            let want = depth.saturating_add(10);
            let fix = if want > depth {
                format!("give {} depth {want}", far.id)
            } else {
                format!("give {floor_id} depth {}", depth - 10)
            };
            report(&far.id, far.effective_depth(), want, format!("{} is drawn in front of {floor_id}, so the floor is hidden: {fix}", far.id));
        }
    }
    let area = (doc.width * doc.height) as usize;
    for b in built.iter().filter(|b| b.item.role == Role::Backdrop && b.pixels.len() * 100 >= area * 95) {
        let behind: Vec<&Built> = built[..]
            .iter()
            .filter(|o| o.item.role != Role::Backdrop && o.layer < b.layer)
            .collect();
        if behind.is_empty() {
            continue;
        }
        let deepest = spec
            .items
            .iter()
            .filter(|i| i.role != Role::Backdrop)
            .filter_map(|i| bp.layers.iter().find(|l| l.id == i.id))
            .map(BpLayer::effective_depth)
            .max()
            .unwrap_or(0);
        let want = deepest.saturating_add(10);
        let names: Vec<_> = behind.iter().map(|o| o.item.id.as_str()).collect();
        report(
            &b.item.id,
            bp.layers[b.layer.min(bp.layers.len() - 1)].effective_depth(),
            want,
            format!("{} fills the canvas in front of {}: give {} depth {want}", b.item.id, names.join(", "), b.item.id),
        );
    }
}

/// Pixels per centimetre agree among things on about the same ground row, and do not grow farther away.
fn scale(spec: &SceneSpec, canvas_h: i64, out: &mut Vec<(String, Value)>) {
    struct Sized<'a> {
        item: &'a SceneItem,
        /// Ground row: that of the thing it rests on, unless that is a backdrop.
        row: i64,
        h: i64,
        tall: i64,
        cm: i64,
        /// Pixels per centimetre, times 10000.
        s: i64,
    }
    let row_of = |item: &SceneItem| {
        let mut it = item;
        for _ in 0..spec.items.len() {
            match it.on.as_deref() {
                Some(AIR) => return None,
                Some(on) => match find(spec, on).filter(|s| s.role != Role::Backdrop) {
                    Some(s) => it = s,
                    None => break,
                },
                None => break,
            }
        }
        body(it).map(|b| b.y)
    };
    let all: Vec<Sized> = spec
        .items
        .iter()
        .filter(|i| i.role != Role::Backdrop)
        .filter_map(|item| {
            let cm = i64::from(item.real_cm?);
            let b = body(item)?;
            Some(Sized { item, row: row_of(item)?, h: b.h, tall: b.tall, cm, s: b.tall * 10_000 / cm.max(1) })
        })
        .collect();
    // The main subject: the tallest character, else the tallest creature.
    let main = [Role::Character, Role::Creature]
        .iter()
        .find_map(|r| all.iter().filter(|a| a.item.role == *r).max_by_key(|a| a.tall));
    let near = canvas_h / 10;
    let reference = |group: &[&Sized]| -> Option<i64> {
        if let Some(m) = group.iter().find(|a| main.is_some_and(|m| m.item.id == a.item.id)) {
            return Some(m.s);
        }
        let mut s: Vec<i64> = group.iter().map(|a| a.s).collect();
        s.sort_unstable();
        (!s.is_empty()).then(|| (s[(s.len() - 1) / 2] + s[s.len() / 2]) / 2)
    };
    for a in &all {
        let level: Vec<&Sized> = all.iter().filter(|o| (o.row - a.row).abs() <= near).collect();
        let nearer: Vec<&Sized> = all.iter().filter(|o| o.row - a.row > near).collect();
        let off = |r: i64| (a.s - r).abs() * 100 > r * SCALE_SLACK;
        let beside = (level.len() > 1).then(|| reference(&level)).flatten().filter(|&r| off(r));
        let farther = reference(&nearer).filter(|&r| a.s * 100 > r * (100 + SCALE_SLACK));
        let Some(r) = beside.or(farther).filter(|&r| r > 0) else { continue };
        let drawn_cm = a.tall * 10_000 / r;
        let want_px = (r * a.cm + 5_000) / 10_000;
        let want_h = ((a.h * want_px + a.tall / 2) / a.tall.max(1)).clamp(8, 1024);
        let why = if beside.is_some() { "like the things beside it" } else { "it stands farther away than larger-scaled things" };
        out.push((
            a.item.id.clone(),
            problem(
                "scale",
                &a.item.id,
                "h",
                a.h,
                want_h,
                format!(
                    "{} is drawn for a {drawn_cm} cm tall thing, it is {} cm ({why}): set h to {want_h}",
                    a.item.id, a.cm
                ),
            ),
        ));
    }
}

/// The lowest two rows of an item must be on, or within 2 px of, what it rests on.
fn unsupported(b: &Built, support: &Built, out: &mut Vec<(String, Value)>) {
    let Some(bottom) = b.pixels.iter().map(|p| p.1).max() else { return };
    let low: Vec<(i64, i64)> = b.pixels.iter().copied().filter(|p| p.1 >= bottom - 1).collect();
    if support.pixels.is_empty() {
        return;
    }
    // Straight down first: the nearest support pixel under a low pixel. Otherwise the nearest one anywhere.
    let below = low
        .iter()
        .flat_map(|&(x, y)| support.pixels.iter().filter(move |s| s.0 == x && s.1 >= y).map(move |s| (0, s.1 - y)))
        .min_by_key(|d| d.1);
    let any = low
        .iter()
        .flat_map(|&(x, y)| support.pixels.iter().map(move |s| (s.0 - x, s.1 - y)))
        .min_by_key(|d| (d.0.abs().max(d.1.abs()), d.0.abs() + d.1.abs()))
        .expect("both have pixels");
    let near = any.0.abs().max(any.1.abs());
    if near <= 2 {
        return;
    }
    let (dx, dy) = below.unwrap_or(any);
    let gap = dx.abs().max(dy.abs());
    let at = b.item.at.map(|[x, y]| (i64::from(x) + dx, i64::from(y) + dy));
    let at = at.or_else(|| body(b.item).map(|p| (p.x + dx, p.y + dy)));
    let fix = at.map_or_else(|| "move it onto it".into(), |(x, y)| format!("set at to [{x}, {y}]"));
    out.push((
        b.item.id.clone(),
        problem(
            "unsupported",
            &b.item.id,
            "gap",
            gap,
            0,
            format!(
                "{} is {gap} px from {}, which it is `on`: {fix}, or change `on`",
                b.item.id, support.item.id
            ),
        ),
    ));
}

fn part_at(item: &SceneItem, (w, h): (i64, i64), light: (i64, i64), p: (i64, i64)) -> String {
    let Some(Source::Drawing(d)) = &item.source else { return "it".into() };
    let cells = drawing::cells(w as u32, h as u32, d, light);
    cells[(p.1 * w + p.0) as usize].map_or_else(|| "it".into(), |c| format!("part {}", d.parts[usize::from(c.part)].id))
}

/// Two items that `touch` have at most 1 px between their silhouettes.
fn apart(a: &Built, b: &Built, canvas: (i64, i64), light: (i64, i64), out: &mut Vec<(String, Value)>) {
    // Only rim pixels can be nearest, unless the two overlap.
    let set: std::collections::BTreeSet<(i64, i64)> = b.pixels.iter().copied().collect();
    if a.pixels.iter().any(|p| set.contains(p)) {
        return;
    }
    let rim = |px: &[(i64, i64)]| -> Vec<(i64, i64)> {
        let all: std::collections::BTreeSet<(i64, i64)> = px.iter().copied().collect();
        px.iter()
            .copied()
            .filter(|&(x, y)| [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|(dx, dy)| !all.contains(&(x + dx, y + dy))))
            .collect()
    };
    let (ra, rb) = (rim(&a.pixels), rim(&b.pixels));
    let Some((from, to)) = ra
        .iter()
        .flat_map(|&p| rb.iter().map(move |&q| (p, q)))
        .min_by_key(|(p, q)| (p.0 - q.0).pow(2) + (p.1 - q.1).pow(2))
    else {
        return;
    };
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    let gap = dx.abs().max(dy.abs()) - 1;
    if gap <= 1 {
        return;
    }
    let mut way = Vec::new();
    if dy != 0 {
        way.push(format!("{} px {}", dy.abs(), if dy < 0 { "up" } else { "down" }));
    }
    if dx != 0 {
        way.push(format!("{} px {}", dx.abs(), if dx < 0 { "left" } else { "right" }));
    }
    let way = way.join(" and ");
    out.push((
        a.item.id.clone(),
        problem(
            "apart",
            &b.item.id,
            "gap",
            gap,
            1,
            format!(
                "{} does not touch {}: a {gap} px gap between {} {} and {} {}; move {} {way}, or reach there with a pose",
                a.item.id,
                b.item.id,
                a.item.id,
                part_at(a.item, canvas, light, from),
                b.item.id,
                part_at(b.item, canvas, light, to),
                a.item.id,
            ),
        ),
    ));
}
