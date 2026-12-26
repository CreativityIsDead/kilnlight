//! Staging (plan 0019): where things stand, how big they are and what they touch, measured so that nobody has
//! to judge it by eye. Active only in scenes with a `look`. Integer-only.

use crate::blueprint::{Blueprint, BpLayer, Flags, GroundStyle, Plane, Source};
use crate::checks::{graded, problem, with_set};
use crate::error::StudioError;
use crate::generators::{drawing, light_side};
use crate::scene::{Contact, Role, SceneItem, SceneSpec};
use kilnlight_core::color::Rgba8;
use kilnlight_core::document::Document;
use serde_json::{Value, json};

/// The layer `plan_scene` adds under the things standing on a backdrop.
pub const SHADOW_LAYER: &str = "ground-shadows";
const MAX_LAYERS: usize = 24;
const MAX_COLORS: usize = 64;
const MAX_RAMPS: usize = 16;
const AIR: &str = "air";
/// Allowed difference from the reference pixels per centimetre, percent.
pub(crate) const SCALE_SLACK: i64 = 35;

fn find<'a>(spec: &'a SceneSpec, id: &str) -> Option<&'a SceneItem> {
    spec.items.iter().find(|i| i.id == id)
}

/// Names and ranges of the staging fields. Needs the whole item list, so it runs when the scene is parsed.
pub(crate) fn spec_errors(spec: &SceneSpec) -> Vec<StudioError> {
    let mut e = Vec::new();
    if spec.look.is_none() {
        return e;
    }
    let ids = || {
        spec.items
            .iter()
            .map(|i| i.id.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    };
    for (i, item) in spec.items.iter().enumerate() {
        let mut bad = |field: &str, message: String, hint: &'static str| {
            e.push(StudioError::new(
                "E_SCENE_STAGING",
                format!("/items/{i}/{field}"),
                message,
                hint,
            ));
        };
        if item.id == SHADOW_LAYER {
            bad(
                "id",
                format!("the id {SHADOW_LAYER:?} is used by the planner"),
                "rename the item",
            );
        }
        if item.real_cm.is_some_and(|c| !(1..=100_000).contains(&c)) {
            bad(
                "real_cm",
                format!("item {:?}: real_cm must be 1..=100000", item.id),
                "give the true height in centimetres",
            );
        }
        if let Some(on) = item.on.as_deref().filter(|&on| on != AIR) {
            if on == item.id || find(spec, on).is_none() {
                bad(
                    "on",
                    format!(
                        "item {:?}: on {on:?} is not another item; use \"air\" or one of: {}",
                        item.id,
                        ids()
                    ),
                    "name the item it rests on, or air",
                );
            }
        }
        for c in item.contacts() {
            let t = c.item;
            if t == item.id || find(spec, t).is_none() {
                bad(
                    "touches",
                    format!(
                        "item {:?}: touches {t:?} is not another item; use one of: {}",
                        item.id,
                        ids()
                    ),
                    "name items it is in contact with: \"item\", \"item.part\" or \"own-part on item.part\"",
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

/// Part names in `touches`. Needs the drawings, so it runs when the scene is planned.
pub(crate) fn contact_errors(spec: &SceneSpec) -> Vec<StudioError> {
    let mut e = Vec::new();
    if spec.look.is_none() {
        return e;
    }
    for (n, item) in spec.items.iter().enumerate() {
        for c in item.contacts() {
            for (owner, part) in [(Some(item), c.own), (find(spec, c.item), c.part)] {
                let (Some(owner), Some(part)) = (owner, part) else {
                    continue;
                };
                let ids: Vec<&str> = match &owner.source {
                    Some(Source::Drawing(d)) => d.parts.iter().map(|p| p.id.as_str()).collect(),
                    _ => Vec::new(),
                };
                if !ids.contains(&part) {
                    let have = if ids.is_empty() {
                        "it is not a drawing, so name only the item".into()
                    } else {
                        format!("use one of: {}", ids.join(", "))
                    };
                    e.push(StudioError::new(
                        "E_SCENE_STAGING",
                        format!("/items/{n}/touches"),
                        format!("item {:?}: touches names part {part:?}, which {} does not have; {have}", item.id, owner.id),
                        "write \"own-part on item.part\" with part ids of the two drawings",
                    ));
                }
            }
        }
    }
    e
}

/// What the checks and the shadows need to know about one item: ground point, `h` and the pixels it paints.
pub(crate) struct Body {
    pub x: i64,
    pub y: i64,
    pub h: i64,
    /// Middle of the painted width.
    mid: i64,
    /// Painted height and width.
    tall: i64,
    wide: i64,
    /// Lowest painted row.
    base: i64,
    /// Width and middle of the lowest fifth: what meets the floor.
    foot: i64,
    foot_mid: i64,
}

pub(crate) fn body(item: &SceneItem) -> Option<Body> {
    let (x, y, h) = match item.source.as_ref() {
        Some(Source::Drawing(d)) => (i64::from(d.x), i64::from(d.y), i64::from(d.h)),
        Some(
            Source::Figure { x, y, h, .. }
            | Source::Creature { x, y, h, .. }
            | Source::Prop { x, y, h, .. },
        ) => (i64::from(*x), i64::from(*y), i64::from(*h)),
        _ => {
            let [x, y] = item.at?;
            (i64::from(x), i64::from(y), i64::from(item.h?))
        }
    };
    let (mut tall, mut wide) = (h, h / 2);
    let (mut foot, mut foot_mid, mut base, mut mid) = (h / 2, x, y, x);
    if let Some(Source::Drawing(d)) = item.source.as_ref() {
        let (cells, w, _, x0, y0) = drawing::whole(d);
        let painted = cells
            .iter()
            .enumerate()
            .filter(|(_, c)| c.is_some_and(|c| c.body));
        let b = painted.clone().fold(None, |b: Option<[u32; 4]>, (i, _)| {
            let (px, py) = (i as u32 % w, i as u32 / w);
            let r = b.unwrap_or([px, py, px, py]);
            Some([r[0].min(px), r[1].min(py), r[2].max(px), r[3].max(py)])
        });
        if let Some([l, t, r, btm]) = b {
            tall = i64::from(btm - t + 1);
            base = i64::from(y0) + i64::from(btm);
            wide = i64::from(r - l + 1);
            mid = i64::from(x0) + i64::from(l + r) / 2;
            let low = btm.saturating_sub((btm - t) / 5);
            let xs: Vec<u32> = painted
                .filter(|(i, _)| *i as u32 / w >= low)
                .map(|(i, _)| i as u32 % w)
                .collect();
            let (a, z) = (
                xs.iter().copied().min().unwrap_or(l),
                xs.iter().copied().max().unwrap_or(r),
            );
            foot = i64::from(z - a + 1);
            foot_mid = i64::from(x0) + i64::from(a + z) / 2;
        }
    }
    Some(Body {
        x,
        y,
        h,
        mid,
        tall,
        wide,
        base,
        foot,
        foot_mid,
    })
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
        let Some(b) = body(item).filter(|_| grounded) else {
            continue;
        };
        // A high key gives a short shadow, a low key a long one, falling away from the light.
        let (len, away) = dir.map_or((0, 0), |[x, y, z]| {
            let flat = (x * x + z * z).isqrt();
            (
                (b.tall * flat / (3 * y.max(1))).clamp(0, b.tall / 2),
                -x.signum(),
            )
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
    let mut color = Rgba8 {
        r: look.shade.r / 2,
        g: look.shade.g / 2,
        b: look.shade.b / 2,
        a: 255,
    };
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
    bp.palette
        .ramps
        .insert(SHADOW_LAYER.into(), vec![index as u8, index as u8]);
    let standing = |l: &BpLayer| {
        spec.items
            .iter()
            .any(|i| i.id == l.id && i.role != Role::Backdrop)
    };
    let at = bp
        .layers
        .iter()
        .position(standing)
        .unwrap_or(bp.layers.len());
    let depth = bp.layers.get(at).map_or(1, BpLayer::effective_depth);
    bp.layers.insert(
        at,
        BpLayer {
            id: SHADOW_LAYER.into(),
            plane: Plane::MidProps,
            depth: Some(depth),
            flags: Flags {
                casts_shadow: Some(false),
                receives_shadow: Some(false),
                ..Flags::default()
            },
            source: Source::GroundShadow {
                ramp: SHADOW_LAYER.into(),
                spots,
            },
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

/// Staging problems as `(item id, problem)`: `order`, `scale`, `unsupported`, `apart`. Then the `scale` advice.
pub(crate) fn problems(
    spec: &SceneSpec,
    bp: &Blueprint,
    doc: &Document,
    soft: &[Vec<bool>],
) -> (Vec<(String, Value)>, Vec<(String, Value)>) {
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
                        && !soft[layer]
                            .get((y * doc.width + x) as usize)
                            .is_some_and(|&s| s)
                })
                .map(|(x, y)| (i64::from(x), i64::from(y)))
                .collect();
            Some(Built {
                item,
                layer,
                pixels,
            })
        })
        .collect();
    let mut out = Vec::new();
    order(spec, bp, doc, &built, &mut out);
    let mut advice = Vec::new();
    scale(
        spec,
        bp,
        (width, i64::from(doc.height)),
        &mut out,
        &mut advice,
    );
    let of = |id: &str| built.iter().find(|b| b.item.id == id);
    for b in built.iter().filter(|b| b.item.role != Role::Backdrop) {
        if let Some(support) = b.item.on.as_deref().and_then(of) {
            unsupported(b, support, &mut out);
        }
    }
    for b in &built {
        for (c, other) in b
            .item
            .contacts()
            .filter_map(|c| Some((of(c.item)?, c)).map(|(o, c)| (c, o)))
        {
            apart(
                b,
                other,
                &c,
                (width, i64::from(doc.height)),
                light_side(bp),
                &mut out,
            );
        }
    }
    (out, advice)
}

/// `sky` and `skyline` sit behind `water` and `ground`; a backdrop that fills the canvas sits behind everything
/// that is not a backdrop.
fn order(
    spec: &SceneSpec,
    bp: &Blueprint,
    doc: &Document,
    built: &[Built],
    out: &mut Vec<(String, Value)>,
) {
    let mut report = |id: &str, got: u8, want: u8, message: String, (fix, depth): (&str, u8)| {
        let p = problem("order", id, "depth", got.into(), want.into(), message);
        out.push((id.to_string(), with_set(p, fix, "depth", depth.into())));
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
            let (id, to) = if want > depth {
                (far.id.as_str(), want)
            } else {
                (floor_id, depth - 10)
            };
            report(
                &far.id,
                far.effective_depth(),
                want,
                format!(
                    "{} is drawn in front of {floor_id}, so the floor is hidden: give {id} depth {to}",
                    far.id
                ),
                (id, to),
            );
        }
    }
    let area = (doc.width * doc.height) as usize;
    for b in built
        .iter()
        .filter(|b| b.item.role == Role::Backdrop && b.pixels.len() * 100 >= area * 95)
    {
        let behind: Vec<&Built> = built[..]
            .iter()
            .filter(|o| o.item.role != Role::Backdrop && o.layer < b.layer)
            .collect();
        if behind.is_empty() {
            continue;
        }
        let (deepest, deepest_id) = spec
            .items
            .iter()
            .filter(|i| i.role != Role::Backdrop)
            .filter_map(|i| bp.layers.iter().find(|l| l.id == i.id))
            .map(|l| (l.effective_depth(), l.id.as_str()))
            .max()
            .unwrap_or((0, ""));
        let want = deepest.saturating_add(10);
        // Nothing is deeper than 255: then the thing in front of it has to come nearer.
        let (id, to) = if want > deepest {
            (b.item.id.as_str(), want)
        } else {
            (deepest_id, 230)
        };
        let names: Vec<_> = behind.iter().map(|o| o.item.id.as_str()).collect();
        report(
            &b.item.id,
            bp.layers[b.layer.min(bp.layers.len() - 1)].effective_depth(),
            want,
            format!(
                "{} fills the canvas in front of {}: give {id} depth {to}",
                b.item.id,
                names.join(", ")
            ),
            (id, to),
        );
    }
}

/// The row where flat ground ends, if the scene says so. Floor boards mean a room, whose floor line is not the
/// horizon.
fn horizon(spec: &SceneSpec) -> Option<i64> {
    let sources = || spec.items.iter().filter_map(|i| i.source.as_ref());
    if sources().any(|s| {
        matches!(
            s,
            Source::Ground {
                style: GroundStyle::Boards,
                ..
            }
        )
    }) {
        return None;
    }
    let floor = sources()
        .filter_map(|s| match s {
            Source::Ground { rect, .. } | Source::Water { rect, .. } => Some(rect[1]),
            _ => None,
        })
        .filter(|&y| y > 0)
        .min();
    let sky = || {
        sources().find_map(|s| {
            if let Source::Sky { horizon, .. } = s {
                *horizon
            } else {
                None
            }
        })
    };
    floor.or_else(sky).map(i64::from)
}

/// Far scenery: a silhouette that may have any size and one tone.
pub(crate) fn far_plane(item: &SceneItem) -> bool {
    matches!(item.plane, Plane::SkyBackdrop | Plane::FarSilhouette)
}

/// The smallest painted height that no other check calls too small.
pub(crate) fn least_height(role: Role, canvas_h: i64) -> i64 {
    match role {
        Role::Character => (canvas_h + 3) / 4 + 2,
        Role::Creature => (canvas_h + 7) / 8 + 2,
        Role::Prop | Role::Backdrop => 10,
    }
}

/// Is `item` this much deeper than another: then its small size is meant.
const FAR_BEHIND: u8 = 60;

/// Sizes are judged against the main subject only, and it is never the one to change. On flat ground a thing's
/// scale grows with its distance below the horizon, so anything between that and the main subject's own scale is
/// right. Too big, or too small beside the main subject, is a fault; what may be meant to be far away is advice.
fn scale(
    spec: &SceneSpec,
    bp: &Blueprint,
    canvas: (i64, i64),
    out: &mut Vec<(String, Value)>,
    advice: &mut Vec<(String, Value)>,
) {
    struct Sized<'a> {
        item: &'a SceneItem,
        b: Body,
        /// Ground row: that of the thing it rests on, unless that is a backdrop.
        row: i64,
        /// It stands on the scenery itself, so `row` is its own.
        free: bool,
        cm: i64,
        /// Pixels per centimetre, times 10000.
        s: i64,
        depth: u8,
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
        body(it).map(|b| (b.y, it.id == item.id))
    };
    let all: Vec<Sized> = spec
        .items
        .iter()
        .filter(|i| i.role != Role::Backdrop && !far_plane(i))
        .filter_map(|item| {
            let cm = i64::from(item.real_cm?).max(1);
            let b = body(item)?;
            let (row, free) = row_of(item)?;
            let depth = bp
                .layers
                .iter()
                .find(|l| l.id == item.id)?
                .effective_depth();
            Some(Sized {
                item,
                row,
                free,
                cm,
                s: b.tall * 10_000 / cm,
                b,
                depth,
            })
        })
        .collect();
    // The main subject: the tallest character, else the tallest creature, else the middle one of the props.
    let main = [Role::Character, Role::Creature]
        .iter()
        .find_map(|r| {
            all.iter()
                .filter(|a| a.item.role == *r)
                .max_by_key(|a| a.b.tall)
        })
        .or_else(|| {
            let mut by_scale: Vec<&Sized> = all.iter().collect();
            by_scale.sort_by_key(|a| a.s);
            by_scale.get(all.len() / 2).copied()
        });
    let Some(m) = main.filter(|m| m.s > 0) else {
        return;
    };
    let sky_line = horizon(spec).filter(|&h| h < m.row);
    let near = canvas.1 / 10;
    for a in all
        .iter()
        .filter(|a| a.item.id != m.item.id && a.b.tall > 0)
    {
        let id = a.item.id.as_str();
        // Permille of the main subject's scale that perspective gives this row.
        let seen = sky_line.map(|h| (a.row - h).max(0) * 1000 / (m.row - h));
        let (level, farther) = ((a.row - m.row).abs() <= near, a.row < m.row - near);
        let least = if a.row > m.row + near {
            1000
        } else {
            seen.unwrap_or(if farther { 0 } else { 1000 }).min(1000)
        };
        let grows = a.row > m.row + near || a.item.plane == Plane::ForegroundFrame;
        let most = if level {
            seen.unwrap_or(1000).max(1000)
        } else {
            1000
        };
        // Its height at the main subject's scale.
        let same = (m.s * a.cm + 5_000) / 10_000;
        let smallest = least_height(a.item.role, canvas.1);
        let ceiling = (same * most / 1000).max(smallest) * (100 + SCALE_SLACK);
        let floor = same * least / 1000 * (100 - SCALE_SLACK);
        let too_big = !grows && a.b.tall * 100 > ceiling;
        let too_small = a.b.tall * 100 < floor;
        // Up to 15% beyond the bound is a warning.
        let near_miss = if too_big {
            a.b.tall * 10_000 <= ceiling * 115
        } else {
            a.b.tall * 10_000 >= floor * 85
        };
        // A thing lying down is often given its length.
        let lying = a.b.wide > a.b.tall
            && (a.b.wide * 10_000 / a.cm - m.s).abs() * 100 <= m.s * SCALE_SLACK;
        if !too_big && (!too_small || lying) {
            continue;
        }
        let want = if too_big { same.max(smallest) } else { same };
        let drawn = matches!(a.item.source, Some(Source::Drawing(_)));
        let want_h = ((a.b.h * want + a.b.tall / 2) / a.b.tall).max(if drawn { 8 } else { 12 });
        let says = format!(
            "{id} ({} cm) is drawn {} px tall; at the scale of {} ({} cm, {} px) it is about {want} px",
            a.cm, a.b.tall, m.item.id, m.cm, m.b.tall
        );
        let report = |fix: String| {
            let p = problem("scale", id, "h", a.b.h, want_h, format!("{says}: {fix}"));
            graded(p, near_miss)
        };
        let set_h = || {
            with_set(
                report(format!("set h of {id} to {want_h}")),
                id,
                "h",
                want_h.into(),
            )
        };
        if too_big {
            out.push((id.into(), set_h()));
            continue;
        }
        let half = a.b.wide * want / a.b.tall / 2;
        let fits = a.b.base - want >= -1
            && a.b.mid - half >= 0
            && a.b.mid + half < canvas.0
            && want_h <= if drawn { 1024 } else { 160 };
        // Closer to the horizon there is a row where the present size is right.
        let row = sky_line
            .map(|h| h + ((m.row - h) * a.s / m.s).max(2))
            .filter(|&y| a.free && y < a.row);
        let far = format!(
            "or, if it is far scenery, set its plane to far_silhouette and its depth to {}",
            m.depth.max(140) + 60
        );
        let meant = farther || a.depth >= m.depth.saturating_add(FAR_BEHIND);
        if meant {
            let up = row.map_or_else(String::new, |y| {
                format!("move it up to row {y}, closer to the horizon, ")
            });
            let grow = if fits {
                format!("set h of {id} to {want_h}, ")
            } else {
                String::new()
            };
            advice.push((
                id.into(),
                report(format!("if it should look that near, {grow}{up}{far}")),
            ));
        } else if fits {
            out.push((id.into(), set_h()));
        } else if a.item.role != Role::Prop {
            advice.push((
                id.into(),
                report(
                    "the canvas has no room for that. Leave it, or place it farther back".into(),
                ),
            ));
        } else {
            let crop = if drawn && want_h <= 1024 {
                format!(", or set h to {want_h} and let the canvas crop it")
            } else {
                String::new()
            };
            let p = match row {
                Some(y) => with_set(
                    report(format!(
                        "it does not fit there. Set at of {id} to [{}, {y}], closer to the horizon, {far}{crop}",
                        a.b.x
                    )),
                    id,
                    "at",
                    json!([a.b.x, y]),
                ),
                None => with_set(
                    report(format!(
                        "it does not fit there. Set the plane of {id} to far_silhouette, so that it reads as far away{crop}"
                    )),
                    id,
                    "plane",
                    "far_silhouette".into(),
                ),
            };
            out.push((id.into(), p));
        }
    }
}

/// The lowest two rows of an item must be on, or within 2 px of, what it rests on.
fn unsupported(b: &Built, support: &Built, out: &mut Vec<(String, Value)>) {
    let Some(bottom) = b.pixels.iter().map(|p| p.1).max() else {
        return;
    };
    let low: Vec<(i64, i64)> = b
        .pixels
        .iter()
        .copied()
        .filter(|p| p.1 >= bottom - 1)
        .collect();
    if support.pixels.is_empty() {
        return;
    }
    // Straight down first: the nearest support pixel under a low pixel. Otherwise the nearest one anywhere.
    let below = low
        .iter()
        .flat_map(|&(x, y)| {
            support
                .pixels
                .iter()
                .filter(move |s| s.0 == x && s.1 >= y)
                .map(move |s| (0, s.1 - y))
        })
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
    let at = b
        .item
        .at
        .map(|[x, y]| (i64::from(x) + dx, i64::from(y) + dy));
    let at = at.or_else(|| body(b.item).map(|p| (p.x + dx, p.y + dy)));
    let fix = at.map_or_else(
        || "move it onto it".into(),
        |(x, y)| format!("set at to [{x}, {y}]"),
    );
    let set = at.map_or(Value::Null, |(x, y)| json!([x, y]));
    out.push((
        b.item.id.clone(),
        with_set(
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
            &b.item.id,
            "at",
            set,
        ),
    ));
}

fn part_at(item: &SceneItem, (w, h): (i64, i64), light: (i64, i64), p: (i64, i64)) -> String {
    let Some(Source::Drawing(d)) = &item.source else {
        return "it".into();
    };
    let cells = drawing::cells(w as u32, h as u32, d, light);
    cells[(p.1 * w + p.0) as usize].map_or_else(
        || "it".into(),
        |c| format!("part {}", d.parts[usize::from(c.part)].id),
    )
}

/// The pose that brings `part` of a posed body from canvas pixel `from` to `to`: the advice, the joint, its new
/// entry, and the item's own `at` when the limb is too short. `None` when no limb carries the part.
fn reach_over(
    item: &SceneItem,
    part: &str,
    from: (i64, i64),
    to: (i64, i64),
) -> Option<(String, String, Value, Option<Value>)> {
    let rig = item.rigged.as_ref()?;
    let joint = rig.follows.get(part)?;
    let end = rig
        .ends
        .iter()
        .find(|e| !e.tool && e.joints.contains(joint))?;
    let held = !end.foot && *joint == end.name && part != end.name;
    // A tool turns until its end is there; a hand or foot goes there by the same step as its nearest pixel.
    let goal = [end.at[0] + to.0 - from.0, end.at[1] + to.1 - from.1];
    let (joint, value) = if held {
        (joint, json!({"tip": part, "at": [to.0, to.1]}))
    } else {
        (&end.limb, json!({"at": goal}))
    };
    let (dx, dy) = (goal[0] - end.root[0], goal[1] - end.root[1]);
    let short = |s: i64| ((dx - s).pow(2) + dy * dy) > end.reach.pow(2);
    let body = body(item)?;
    let step = if short(0) {
        (1..=512).flat_map(|n| [n, -n]).find(|&s| !short(s))
    } else {
        Some(0)
    };
    let fix = format!(
        "set the pose of {joint} in elements/{}.json to {value}",
        item.id
    );
    Some(match step {
        Some(0) => (fix, joint.clone(), value, None),
        Some(s) => {
            let at = [body.x + s, body.y];
            (
                format!(
                    "the {} is too short from there: set at of {} to {at:?}, then {fix}",
                    if end.foot { "leg" } else { "arm" },
                    item.id
                ),
                joint.clone(),
                value,
                Some(json!(at)),
            )
        }
        None => (
            format!(
                "{fix}, and bring the shoulder or hip nearer: `move` on `hips`, `turn` on `torso`"
            ),
            joint.clone(),
            value,
            None,
        ),
    })
}

/// Two things that `touch` have at most 1 px between them: the parts that the entry names, or whole silhouettes.
fn apart(
    a: &Built,
    b: &Built,
    c: &Contact,
    canvas: (i64, i64),
    light: (i64, i64),
    out: &mut Vec<(String, Value)>,
) {
    let of = |b: &Built, part: Option<&str>| match (&b.item.source, part) {
        (Some(Source::Drawing(d)), Some(_)) => drawing::pixels(d, part),
        _ => b.pixels.clone(),
    };
    let (pa, pb) = (of(a, c.own), of(b, c.part));
    // Only rim pixels can be nearest, unless the two overlap.
    let set: std::collections::BTreeSet<(i64, i64)> = pb.iter().copied().collect();
    if pa.iter().any(|p| set.contains(p)) {
        return;
    }
    let rim = |px: &[(i64, i64)]| -> Vec<(i64, i64)> {
        let all: std::collections::BTreeSet<(i64, i64)> = px.iter().copied().collect();
        px.iter()
            .copied()
            .filter(|&(x, y)| {
                [(1, 0), (-1, 0), (0, 1), (0, -1)]
                    .iter()
                    .any(|(dx, dy)| !all.contains(&(x + dx, y + dy)))
            })
            .collect()
    };
    let (ra, rb) = (rim(&pa), rim(&pb));
    let Some((from, to_px)) = ra
        .iter()
        .flat_map(|&p| rb.iter().map(move |&q| (p, q)))
        .min_by_key(|(p, q)| (p.0 - q.0).pow(2) + (p.1 - q.1).pow(2))
    else {
        return;
    };
    let (dx, dy) = (to_px.0 - from.0, to_px.1 - from.1);
    let gap = dx.abs().max(dy.abs()) - 1;
    if gap <= 1 {
        return;
    }
    let named = |part: Option<&str>, item: &SceneItem, p: (i64, i64)| {
        part.map_or_else(|| part_at(item, canvas, light, p), |n| format!("part {n}"))
    };
    let (from_part, to_part) = (named(c.own, a.item, from), named(c.part, b.item, to_px));
    let says = format!(
        "{} does not touch {}: a {gap} px gap between {} {from_part} and {} {to_part}",
        a.item.id, b.item.id, a.item.id, b.item.id
    );
    if let Some((fix, joint, value, at)) =
        c.own.and_then(|part| reach_over(a.item, part, from, to_px))
    {
        let p = problem("apart", &b.item.id, "gap", gap, 1, format!("{says}: {fix}"));
        let mut p = graded(p, gap == 2);
        match at {
            Some(at) => p = with_set(p, &a.item.id, "at", at),
            None => p["pose"] = json!({"item": a.item.id, (joint): value}),
        }
        out.push((a.item.id.clone(), p));
        return;
    }
    // A thing keeps its footing: it moves up or down only when it rests on nothing, or on the other one.
    // Within 2 px a sideways step alone is enough.
    let dy = if dy.abs() <= 2 { 0 } else { dy };
    let loose = |i: &SceneItem, on: &SceneItem| {
        dy == 0 || i.on.as_deref().is_none_or(|s| s == AIR || s == on.id)
    };
    let living = |i: &SceneItem| matches!(i.role, Role::Character | Role::Creature);
    let mut movable = [(a.item, b.item, 1), (b.item, a.item, -1)]
        .into_iter()
        .filter(|(i, on, _)| i.role != Role::Backdrop && loose(i, on))
        .collect::<Vec<_>>();
    movable.sort_by_key(|(i, ..)| living(i));
    // Up to the neighbouring pixel, not onto it.
    let step = |d: i64| if d.abs() > gap { d - d.signum() } else { d };
    let to = movable
        .first()
        .and_then(|(i, _, sign)| Some((*i, body(i)?, *sign)));
    let fix = to.as_ref().map_or_else(
        || format!("both stand on something, so reach over with a pose or a longer part: {} px {} and {} px {}", dx.abs(), if dx < 0 { "left" } else { "right" }, dy.abs(), if dy < 0 { "up" } else { "down" }),
        |(i, p, sign)| format!("set at of {} to [{}, {}], or reach there with a pose", i.id, p.x + sign * step(dx), p.y + sign * step(dy)),
    );
    let p = problem("apart", &b.item.id, "gap", gap, 1, format!("{says}: {fix}"));
    let p = graded(p, gap == 2);
    let p = match to {
        Some((i, at, sign)) => with_set(
            p,
            &i.id,
            "at",
            json!([at.x + sign * step(dx), at.y + sign * step(dy)]),
        ),
        None => p,
    };
    out.push((a.item.id.clone(), p));
}
