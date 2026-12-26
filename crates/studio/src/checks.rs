// Portions ported from Pixelcore (https://github.com/xikhar/pixelcore, v0.3.0, commit 8c77ab4)
// Source: skills/pixelcore/assets/engine/anim/readable.js
// Original work Copyright (c) 2026 Shikhar, licensed under the MIT License (see THIRD_PARTY_NOTICES.md).

//! Geometry and picture checks for scenes with a `look` (plan 0019). Each problem states the measured value,
//! the wanted value and the fix, so a small model can act without judging the picture. Integer-only.

use crate::blueprint::{Drawing, Part, Plane, Shape, Source};
use crate::generators::drawing::{Cell, whole};
use crate::research::{PLANS, Proportion, Research, View};
use crate::rig::Rigged;
use crate::scene::{Role, SceneItem};
use crate::staging::{body, far_plane, least_height};
use kilnlight_core::color::Rgba8;
use kilnlight_core::pixels::PixelBuffer;
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// One entry of an item's `problems`.
pub(crate) fn problem(
    check: &str,
    name: &str,
    measure: &str,
    got: i64,
    want: i64,
    message: String,
) -> Value {
    json!({"check": check, "name": name, "measure": measure, "got": got, "want": want, "message": message, "severity": "error"})
}

/// The fix of a problem in a form a program can apply: set `field` of `item` in `scene.json` to `value`.
pub(crate) fn with_set(mut p: Value, item: &str, field: &str, value: Value) -> Value {
    if !value.is_null() {
        p["set"] = json!({"item": item, (field): value});
    }
    p
}

/// Turns a problem into a warning, which is shown but fails nothing.
pub(crate) fn graded(mut p: Value, warning: bool) -> Value {
    if warning {
        p["severity"] = "warning".into();
    }
    p
}

pub(crate) fn is_error(p: &Value) -> bool {
    p["severity"] == "error"
}

/// The check of the first error, or `ok`.
pub(crate) fn status_of(problems: &[Value]) -> Value {
    problems
        .iter()
        .find(|p| is_error(p))
        .map_or(json!("ok"), |p| p["check"].clone())
}

const MAX_OFF_CANVAS: i64 = 10;
/// A near thing on the `foreground_frame` plane is there to be cropped.
const MAX_OFF_CANVAS_FRAME: i64 = 60;
const MAX_SAME_AS_PLAN: i64 = 60;
const MIN_GROUP: usize = 4;
const EDGE_LUMA: u32 = 16;
const MAX_WEAK_EDGE: i64 = 60;
const MAX_FLAT: i64 = 15;
/// Luma levels within which pixels read as one value, and the share of a subject that may do so.
const ONE_VALUE: u32 = 24;
const MAX_ONE_VALUE: i64 = 75;
/// Solid weather may cover this much of the lower half of the canvas, or of one subject, percent.
const MAX_WEATHER: usize = 6;
const MAX_WEATHER_ON_SUBJECT: usize = 15;

/// `floating`, `off_canvas`, `proportions` and `unchanged_plan` of one drawing, then its advice, which fails
/// nothing. Only `unchanged_plan` applies to backdrops.
pub(crate) fn geometry(item: &SceneItem, canvas: (u32, u32)) -> (Vec<Value>, Vec<Value>) {
    let (Some(Source::Drawing(d)), Some(r)) = (&item.source, &item.research) else {
        return Default::default();
    };
    let rig = item.rigged.as_ref();
    let mut advice = Vec::new();
    let mut out = rig.map_or_else(Vec::new, |g| g.problems.clone());
    if item.role != Role::Backdrop {
        let (cells, w, h, x0, y0) = whole(d);
        // See-through pixels join nothing and float nowhere.
        let solid: Vec<Option<Cell>> = cells.iter().map(|c| c.filter(|c| !c.soft)).collect();
        floating(
            &mut out,
            d,
            r,
            rig.map_or(1, |g| g.fine.max(1)),
            &solid,
            w as usize,
            h as usize,
        );
        off_canvas(&mut out, item, d, &cells, w, (x0, y0), canvas);
        match rig {
            // A posed or restyled body need not match guessed numbers.
            Some(_) => advice.extend(proportions(d, r, rig).into_iter().map(|m| m.problem)),
            None => out.extend(clearly_wrong(proportions(d, r, rig))),
        }
    }
    advice.extend(small_head(item, d, r));
    match rig {
        Some(g) => unchanged_body(&mut out, g, r),
        None => unchanged_plan(&mut out, d, r),
    }
    (out, advice)
}

/// A face needs 7 px of head. Only for a character at least 24 px tall: a smaller one is read by its outline.
const FACE_FIGURE: i64 = 24;
const FACE_HEAD: i64 = 7;

/// `face_small`, advice: the head of a character with a face is too small to show it.
fn small_head(item: &SceneItem, d: &Drawing, r: &Research) -> Option<Value> {
    if item.role != Role::Character || far_plane(item) || r.view == View::Top {
        return None;
    }
    // No eyes and no face drawn: seen from behind, or masked.
    let faced = |p: &Part| p.id.starts_with("eye") || p.id.starts_with("face");
    let head = d.parts.iter().find(|p| p.id == "head")?;
    d.parts.iter().find(|p| faced(p))?;
    let (_, tall) = size(d, None);
    let (_, face) = size(d, Some(std::slice::from_ref(&head.id)));
    (tall >= FACE_FIGURE && face < FACE_HEAD).then(|| {
        let h = (i64::from(d.h) * FACE_HEAD + face - 1) / face.max(1);
        problem(
            "face_small",
            "head",
            "h",
            face,
            FACE_HEAD,
            format!("the head is {face} px tall and a face needs {FACE_HEAD}: set h to {h}, or `scale` the head"),
        )
    })
}

/// A hand-drawn size further than this from research, in percent of the smaller, is a fault: 1.6 times.
const CLEARLY_WRONG: i64 = 160;

struct Miss {
    /// The larger of the two sizes in percent of the smaller.
    ratio: i64,
    /// More than 15% beyond the allowed range.
    error: bool,
    problem: Value,
}

/// One problem for the drawing, if any measure is clearly wrong: the worst one, then the others.
fn clearly_wrong(mut misses: Vec<Miss>) -> Option<Value> {
    misses.retain(|m| m.ratio > CLEARLY_WRONG);
    misses.sort_by_key(|m| std::cmp::Reverse((m.error, m.ratio)));
    let error = misses.first()?.error;
    let mut misses = misses.into_iter();
    let mut first = misses.next()?.problem;
    let rest: Vec<String> = misses
        .filter_map(|m| m.problem["message"].as_str().map(str::to_string))
        .collect();
    if !rest.is_empty() {
        let text = format!(
            "{}. Also: {}",
            first["message"].as_str().unwrap_or_default(),
            rest.join("; ")
        );
        first["message"] = text.into();
    }
    Some(graded(first, !error))
}

/// Connected groups (8-way) of painted pixels, as lists of `(x, y)`, largest first.
fn groups(cells: &[Option<Cell>], w: usize, h: usize) -> Vec<Vec<(i64, i64)>> {
    let mut seen = vec![false; cells.len()];
    let mut out = Vec::new();
    for start in 0..cells.len() {
        if seen[start] || cells[start].is_none() {
            continue;
        }
        seen[start] = true;
        let mut stack = vec![start];
        let mut group = Vec::new();
        while let Some(i) = stack.pop() {
            let (x, y) = (i % w, i / w);
            group.push((x as i64, y as i64));
            for ny in y.saturating_sub(1)..=(y + 1).min(h - 1) {
                for nx in x.saturating_sub(1)..=(x + 1).min(w - 1) {
                    let n = ny * w + nx;
                    if !seen[n] && cells[n].is_some() {
                        seen[n] = true;
                        stack.push(n);
                    }
                }
            }
        }
        out.push(group);
    }
    out.sort_by_key(|g| std::cmp::Reverse(g.len()));
    out
}

fn floating(
    out: &mut Vec<Value>,
    d: &Drawing,
    r: &Research,
    fine: i64,
    cells: &[Option<Cell>],
    w: usize,
    h: usize,
) {
    let groups = groups(cells, w, h);
    let Some((main, rest)) = groups.split_first() else {
        return;
    };
    let part = |(x, y): (i64, i64)| {
        let cell = cells[y as usize * w + x as usize].expect("painted");
        d.parts[usize::from(cell.part)].id.as_str()
    };
    // Only rim pixels can be nearest.
    let rim = |g: &[(i64, i64)]| -> Vec<(i64, i64)> {
        g.iter()
            .copied()
            .filter(|&(x, y)| {
                [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|(dx, dy)| {
                    let (nx, ny) = (x + dx, y + dy);
                    nx < 0
                        || ny < 0
                        || nx >= w as i64
                        || ny >= h as i64
                        || cells[ny as usize * w + nx as usize].is_none()
                })
            })
            .collect()
    };
    let main_rim = rim(main);
    for group in rest.iter().filter(|g| g.len() >= MIN_GROUP) {
        let mut ids: Vec<&str> = group
            .iter()
            .map(|&p| part(p))
            .filter(|id| !r.loose.iter().any(|l| l == id))
            .collect();
        ids.sort_unstable();
        ids.dedup();
        if ids.is_empty() {
            continue;
        }
        let (from, to) = rim(group)
            .iter()
            .flat_map(|&a| main_rim.iter().map(move |&b| (a, b)))
            .min_by_key(|(a, b)| (a.0 - b.0).pow(2) + (a.1 - b.1).pow(2))
            .expect("both groups have a rim");
        let (dx, dy) = (to.0 - from.0, to.1 - from.1);
        let gap = (dx.abs().max(dy.abs()) - 1).max(1);
        let side = |v: i64, other: i64, neg: &'static str, pos: &'static str| {
            // A direction counts when it is at least half of the other one.
            if v == 0 || v.abs() * 2 < other.abs() {
                ""
            } else if v < 0 {
                neg
            } else {
                pos
            }
        };
        let mut way = [side(dy, dx, "up", "down"), side(dx, dy, "left", "right")]
            .join(" ")
            .trim()
            .to_string();
        if way.is_empty() {
            way = "away".into();
        }
        let units = (gap * i64::from(d.grid) / fine + i64::from(d.h) - 1) / i64::from(d.h.max(1));
        let names = ids.join(", ");
        out.push(problem(
            "floating",
            &names,
            "gap",
            gap,
            0,
            format!(
                "part {names} is detached: the main shape (part {}) is {gap} px ({units} grid units) {way} of it: move or extend it that way until they touch, or list it in research.loose",
                part(to)
            ),
        ));
    }
}

/// Painted pixels of one drawing that the canvas cuts off. Repair never raises it, even within the check's limit.
pub(crate) fn cut_off(item: &SceneItem, (cw, ch): (u32, u32)) -> usize {
    let Some(Source::Drawing(d)) = &item.source else {
        return 0;
    };
    let (cells, w, _, x0, y0) = whole(d);
    let outside = |i: usize| {
        let (x, y) = (i64::from(x0) + (i as u32 % w) as i64, i64::from(y0) + (i as u32 / w) as i64);
        x < 0 || y < 0 || x >= i64::from(cw) || y >= i64::from(ch)
    };
    cells.iter().enumerate().filter(|(i, c)| c.is_some() && outside(*i)).count()
}

fn off_canvas(
    out: &mut Vec<Value>,
    item: &SceneItem,
    d: &Drawing,
    cells: &[Option<Cell>],
    w: u32,
    (x0, y0): (i32, i32),
    (cw, ch): (u32, u32),
) {
    let (cw, ch) = (i64::from(cw), i64::from(ch));
    let painted: Vec<(i64, i64)> = cells
        .iter()
        .enumerate()
        .filter(|(_, c)| c.is_some())
        .map(|(i, _)| {
            (
                i64::from(x0) + i64::from(i as u32 % w),
                i64::from(y0) + i64::from(i as u32 / w),
            )
        })
        .collect();
    let all = painted.len() as i64;
    let outside = |dx: i64, dy: i64| {
        painted
            .iter()
            .filter(|(x, y)| x + dx < 0 || y + dy < 0 || x + dx >= cw || y + dy >= ch)
            .count() as i64
    };
    // Pixels past each edge: left, right, top, bottom.
    let past = painted.iter().fold([0i64; 4], |p, &(x, y)| {
        [
            p[0].max(-x),
            p[1].max(x + 1 - cw),
            p[2].max(-y),
            p[3].max(y + 1 - ch),
        ]
    });
    let (Some(l), Some(r), Some(t), Some(b)) = (
        painted.iter().map(|p| p.0).min(),
        painted.iter().map(|p| p.0).max(),
        painted.iter().map(|p| p.1).min(),
        painted.iter().map(|p| p.1).max(),
    ) else {
        return;
    };
    let (wide, tall) = (r - l + 1, b - t + 1);
    let prop = item.role == Role::Prop;
    let limit = if prop && item.plane == Plane::ForegroundFrame {
        MAX_OFF_CANVAS_FRAME
    } else {
        MAX_OFF_CANVAS
    };
    let gone = outside(0, 0);
    // A thing taller than the picture is meant to be cropped by it.
    if gone * 100 <= all * limit || prop && tall > ch {
        return;
    }
    let got = (gone * 100 + all / 2) / all;
    let edges: Vec<String> = ["left", "right", "top", "bottom"]
        .iter()
        .zip(past)
        .filter(|(_, v)| *v > 0)
        .map(|(edge, v)| format!("{v} px past the {edge} edge"))
        .collect();
    let (dx, dy) = (past[0] - past[1], past[2] - past[3]);
    // Sideways first: that keeps it on its ground.
    let shift = [(dx, 0), (0, dy), (dx, dy)]
        .into_iter()
        .find(|&(x, y)| outside(x, y) * 100 <= all * limit);
    let (field, value, fix) = match shift.filter(|_| wide <= cw && tall <= ch) {
        Some((x, y)) => {
            let at = [i64::from(d.x) + x, i64::from(d.y) + y];
            ("at", json!(at), format!("set at to [{}, {}]", at[0], at[1]))
        }
        None => {
            let h = (i64::from(d.h) * cw / wide)
                .min(i64::from(d.h) * ch / tall)
                .max(8);
            // A figure made that small would no longer be the main subject.
            if !prop && tall * h / i64::from(d.h).max(1) < (ch + 2) / 3 {
                let fix = format!(
                    "it is larger than the canvas: keep `h` and draw it narrower, at most {cw} px wide, turned or curled up"
                );
                ("h", Value::Null, fix)
            } else {
                (
                    "h",
                    json!(h),
                    format!("it is larger than the canvas: set h to {h} and `at` to the middle"),
                )
            }
        }
    };
    let p = problem(
        "off_canvas",
        "drawing",
        "percent",
        got,
        limit,
        format!(
            "{got}% of the drawing is outside the {cw}x{ch} canvas, limit {limit}% ({}): {fix}",
            edges.join(", ")
        ),
    );
    let p = graded(p, gone * 10_000 <= all * limit * 115);
    out.push(with_set(p, &item.id, field, value));
}

/// Width and height of the parts `ids` (all when `None`) drawn alone, without clip or outline.
fn size(d: &Drawing, ids: Option<&[String]>) -> (i64, i64) {
    let mut alone = d.clone();
    alone.outline = false;
    if let Some(ids) = ids {
        alone.parts = d
            .parts
            .iter()
            .filter(|p| ids.contains(&p.id))
            .map(|p| Part {
                clip: None,
                ..p.clone()
            })
            .collect();
    }
    let (cells, w, ..) = whole(&alone);
    let mut b: Option<(u32, u32, u32, u32)> = None;
    for (i, _) in cells.iter().enumerate().filter(|(_, c)| c.is_some()) {
        let (x, y) = (i as u32 % w, i as u32 / w);
        let r = b.get_or_insert((x, y, x, y));
        *r = (r.0.min(x), r.1.min(y), r.2.max(x), r.3.max(y));
    }
    b.map_or((0, 0), |(x0, y0, x1, y1)| {
        (i64::from(x1 - x0 + 1), i64::from(y1 - y0 + 1))
    })
}

/// With a body, the pose changes the height, so sizes are compared with the unposed height, turned and reached
/// parts are not measured, and the width of the whole is not either.
fn proportions(d: &Drawing, r: &Research, rig: Option<&Rigged>) -> Vec<Miss> {
    let mut out = Vec::new();
    let (width, mut height) = size(d, None);
    if let Some(g) = rig.filter(|g| g.height > 0) {
        height = (height * g.rest_height + g.height / 2) / g.height;
    }
    if height == 0 {
        return out;
    }
    let pct = |v: i64| (v * 100 + height / 2) / height;
    let slack = |want: u32| (i64::from(want) * 30 / 100).max(6);
    let off = |got: i64, want: u32| (got - i64::from(want)).abs() > slack(want);
    // Up to 15% beyond the allowed range is a warning.
    let far = |got: i64, want: u32| {
        let (want, slack) = (i64::from(want), slack(want));
        got * 100 > (want + slack) * 115 || got * 100 < (want - slack).max(0) * 85
    };
    let allowed = |want: u32| {
        format!(
            "{}..{}%",
            (i64::from(want) - slack(want)).max(0),
            i64::from(want) + slack(want)
        )
    };
    let ratio = |got: i64, want: u32| {
        let (a, b) = (got.max(i64::from(want)), got.min(i64::from(want)));
        a * 100 / b.max(1)
    };
    let got = pct(width);
    if rig.is_none() && off(got, r.aspect) {
        let want = i64::from(r.aspect);
        let fix = if got < want {
            "widen it or make it shorter"
        } else {
            "narrow it or make it taller"
        };
        out.push(Miss { ratio: ratio(got, r.aspect), error: far(got, r.aspect), problem: problem(
            "proportions",
            "drawing",
            "aspect",
            got,
            want,
            format!("the whole drawing is {got}% as wide as it is tall, research says {want}% (allowed {}): {fix}", allowed(r.aspect)),
        ) });
    }
    let turned =
        |p: &&Proportion| rig.is_none_or(|g| !p.parts.iter().any(|id| g.turned.contains(id)));
    for p in r.proportions.iter().filter(turned) {
        let (w, h) = size(d, Some(&p.parts));
        for (measure, label, got, want, grow, shrink) in [
            (
                "h",
                "height",
                pct(h),
                p.h,
                "make it taller",
                "make it shorter",
            ),
            ("w", "width", pct(w), p.w, "widen it", "narrow it"),
        ] {
            if off(got, want) {
                let fix = if got < i64::from(want) { grow } else { shrink };
                out.push(Miss { ratio: ratio(got, want), error: far(got, want), problem: problem(
                    "proportions",
                    &p.name,
                    measure,
                    got,
                    i64::from(want),
                    format!(
                        "{} {label} is {got}% of the drawing's height, research says {want}% (allowed {}): {fix} by changing parts {}",
                        p.name,
                        allowed(want),
                        p.parts.join(", ")
                    ),
                ) });
            }
        }
    }
    out
}

fn unchanged_plan(out: &mut Vec<Value>, d: &Drawing, r: &Research) {
    let Some((_, text)) = PLANS.iter().find(|(n, _)| *n == r.plan) else {
        return;
    };
    let plan: Value = serde_json::from_str(text).expect("body plans are tested");
    let parts = plan["source"]["parts"]
        .as_array()
        .expect("body plans are tested");
    let same: Vec<&str> = d
        .parts
        .iter()
        .filter(|p| {
            parts.iter().any(|q| {
                q["id"] == p.id.as_str()
                    && q["shape"] == serde_json::to_value(&p.shape).expect("shape")
            })
        })
        .map(|p| p.id.as_str())
        .collect();
    let (same_n, all) = (same.len() as i64, d.parts.len() as i64);
    if same_n * 100 > all * MAX_SAME_AS_PLAN {
        let got = same_n * 100 / all;
        out.push(problem(
            "unchanged_plan",
            &r.plan,
            "percent",
            got,
            MAX_SAME_AS_PLAN,
            format!(
                "{same_n} of {all} parts ({got}%) are still the {} body plan, limit {MAX_SAME_AS_PLAN}%: write `source` with `\"body\": \"{}\"` and pose it, or change the points of parts {} to fit this subject's research",
                r.plan,
                r.plan,
                same.join(", ")
            ),
        ));
    }
}

/// A named body is a change in itself once it is posed or has a few parts of its own.
fn unchanged_body(out: &mut Vec<Value>, g: &Rigged, r: &Research) {
    const MIN_CHANGED: usize = 3;
    if !g.posed && g.changed < MIN_CHANGED {
        out.push(problem(
            "unchanged_plan",
            &r.plan,
            "parts",
            g.changed as i64,
            MIN_CHANGED as i64,
            format!(
                "the body has no pose and only {} added or replaced parts: add a `pose`, or add or replace at least {MIN_CHANGED} parts",
                g.changed
            ),
        ));
    }
}

pub(crate) fn luma(p: Rgba8) -> u32 {
    (u32::from(p.r) * 54 + u32::from(p.g) * 183 + u32::from(p.b) * 19) / 256
}

/// Percent of silhouette edge points where the picture 2 px inside and 2 px outside has almost the same luma,
/// and the mean luma outside.
/// `own` says whether a pixel belongs to the item, `seen` whether it also shows.
pub(crate) fn weak_edge(
    image: &PixelBuffer,
    own: impl Fn(u32, u32) -> bool,
    seen: impl Fn(u32, u32) -> bool,
) -> (i64, i64) {
    let (w, h) = (i64::from(image.width()), i64::from(image.height()));
    let inside_canvas = |x: i64, y: i64| x >= 0 && y >= 0 && x < w && y < h;
    let lum = |x: i64, y: i64| luma(image.get(x as u32, y as u32).expect("inside"));
    let shows = |x: i64, y: i64| inside_canvas(x, y) && seen(x as u32, y as u32);
    let (mut all, mut weak, mut behind) = (0i64, 0i64, 0i64);
    for y in 0..h {
        for x in 0..w {
            if !shows(x, y) {
                continue;
            }
            for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                let (ox, oy) = (x + 2 * dx, y + 2 * dy);
                let out = |x: i64, y: i64| inside_canvas(x, y) && !own(x as u32, y as u32);
                if !out(x + dx, y + dy) || !out(ox, oy) {
                    continue;
                }
                // As deep as the item goes, up to 2 px: thin limbs are measured at their own colour.
                let deep = (1..=2)
                    .take_while(|&k| shows(x - k * dx, y - k * dy))
                    .count() as i64;
                all += 1;
                behind += i64::from(lum(ox, oy));
                weak +=
                    i64::from(lum(x - deep * dx, y - deep * dy).abs_diff(lum(ox, oy)) < EDGE_LUMA);
            }
        }
    }
    if all == 0 {
        (0, 0)
    } else {
        (weak * 100 / all, behind / all)
    }
}

/// `small` for a character or creature, `merged` for those and props. `visible_h` is the height of what shows,
/// `painted_h` that of all of it on the canvas, and `behind` the mean luma around it.
pub(crate) fn presence(
    item: &SceneItem,
    (visible_h, painted_h): (u32, u32),
    canvas_h: u32,
    (weak, behind): (i64, i64),
) -> Vec<Value> {
    let div = match item.role {
        // Far scenery may hold a tiny figure. The main subject has `no_focal`.
        Role::Character | Role::Creature if far_plane(item) => None,
        Role::Character => Some(4),
        Role::Creature => Some(8),
        Role::Prop => None,
        Role::Backdrop => return Vec::new(),
    };
    let mut out = Vec::new();
    if let Some((div, need)) = div
        .map(|d| (d, canvas_h.div_ceil(d)))
        .filter(|&(_, need)| visible_h < need)
    {
        let whole = visible_h * 10 >= painted_h * 9;
        let h = body(item).map(|b| {
            (b.h * least_height(item.role, canvas_h.into())).div_euclid(i64::from(visible_h.max(1)))
                + 1
        });
        let (fix, value) = match h.filter(|_| whole) {
            Some(h) => (format!("set h to {h}"), json!(h)),
            None => (
                "most of it is hidden: move it out from behind what covers it".into(),
                Value::Null,
            ),
        };
        let p = problem(
            "small",
            "item",
            "visible_h",
            visible_h.into(),
            need.into(),
            format!(
                "only {visible_h} px of its height shows, it needs {need} px (1/{div} of the {canvas_h} px canvas): {fix}"
            ),
        );
        let p = graded(p, visible_h * 100 >= need * 85);
        out.push(with_set(p, &item.id, "h", value));
    }
    if weak > MAX_WEAK_EDGE {
        let way = if behind < 110 { "lighter" } else { "darker" };
        let p = problem(
            "merged",
            "item",
            "percent",
            weak,
            MAX_WEAK_EDGE,
            format!(
                "{weak}% of its outline is almost as light or dark as what is behind it (luma {behind}), limit {MAX_WEAK_EDGE}%: use a {way} material for it, one at least 40 levels away from {behind}, or change what is behind it"
            ),
        );
        out.push(graded(p, weak <= 70));
    }
    out
}

/// `flat_tones`: nearly all of a subject's inner pixels lie in one narrow luma window, dark or bright.
/// `behind` says that the item stands well behind the main subject.
pub(crate) fn flat_tones(item: &SceneItem, behind: bool, mut lumas: Vec<u32>) -> Option<Value> {
    // A far silhouette is one tone by design.
    if lumas.len() < 40 || far_plane(item) {
        return None;
    }
    lumas.sort_unstable();
    let (mut most, mut low, mut from) = (0, 0, 0);
    for (to, &v) in lumas.iter().enumerate() {
        while v - lumas[from] > ONE_VALUE {
            from += 1;
        }
        if to + 1 - from > most {
            (most, low) = (to + 1 - from, lumas[from]);
        }
    }
    let got = (most * 100 / lumas.len()) as i64;
    (got > MAX_ONE_VALUE).then(|| {
        let drawn = matches!(item.source, Some(Source::Drawing(_)));
        let fix = match (low < 128, drawn) {
            (true, true) => "it is one dark mass: add lighter parts (`tone` 3 or 4), use a lighter material, or raise the key intensity",
            (true, false) => "it is one dark mass: use a lighter material, or give the material 5 colours from dark to light",
            (false, true) => "it is one bright mass: give the material a darker shadow colour (or one local colour), add shaded parts (`tone` 1), or raise the key intensity",
            (false, false) => "it is one bright mass: give the material 5 colours from dark to light",
        };
        let far = item.role == Role::Prop && behind;
        let also = if far { ". It stands far back: with its plane set to far_silhouette it may be one tone" } else { "" };
        let p = problem(
            "flat_tones",
            "item",
            "percent",
            got,
            MAX_ONE_VALUE,
            format!("{got}% of it lies between luma {low} and {}, limit {MAX_ONE_VALUE}%: {fix}{also}", low + ONE_VALUE),
        );
        let p = graded(p, got <= 82);
        with_set(p, &item.id, "plane", if far { "far_silhouette".into() } else { Value::Null })
    })
}

/// `opaque_weather`: a solid `lighting_fx` backdrop. `lower` and `hidden` are percentages.
pub(crate) fn opaque_weather(
    id: &str,
    lower: usize,
    (hidden, subject): (usize, &str),
) -> Option<Value> {
    let (got, limit, what) = if hidden > MAX_WEATHER_ON_SUBJECT {
        (hidden, MAX_WEATHER_ON_SUBJECT, subject.to_string())
    } else if lower > MAX_WEATHER {
        (
            lower,
            MAX_WEATHER,
            "the lower half of the canvas".to_string(),
        )
    } else {
        return None;
    };
    Some(problem(
        "opaque_weather",
        id,
        "percent",
        got as i64,
        limit as i64,
        format!(
            "{id} is solid and covers {got}% of {what}, limit {limit}%: give its parts `cover` (30..=60) so it reads as dust or mist"
        ),
    ))
}

/// The largest 4-connected area of one exact colour, leaving out the pixels `skip` accepts:
/// `(pixels, colour, [x0, y0, x1, y1], one of its pixels)`.
fn flattest(
    image: &PixelBuffer,
    skip: impl Fn(u32, u32) -> bool,
) -> (usize, Rgba8, [usize; 4], usize) {
    let (w, h) = (image.width() as usize, image.height() as usize);
    let color = |i: usize| image.get((i % w) as u32, (i / w) as u32).expect("inside");
    let mut seen: Vec<bool> = (0..w * h)
        .map(|i| skip((i % w) as u32, (i / w) as u32))
        .collect();
    let mut best = (
        0,
        Rgba8 {
            r: 0,
            g: 0,
            b: 0,
            a: 0,
        },
        [0; 4],
        0,
    );
    for start in 0..w * h {
        if seen[start] {
            continue;
        }
        seen[start] = true;
        let c = color(start);
        let (mut stack, mut n) = (vec![start], 0);
        let mut b = [w, h, 0, 0];
        while let Some(i) = stack.pop() {
            n += 1;
            let (x, y) = (i % w, i / w);
            b = [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)];
            let next = [
                (x > 0).then(|| i - 1),
                (x + 1 < w).then(|| i + 1),
                (y > 0).then(|| i - w),
                (y + 1 < h).then(|| i + w),
            ];
            for j in next.into_iter().flatten() {
                if !seen[j] && color(j) == c {
                    seen[j] = true;
                    stack.push(j);
                }
            }
        }
        if n > best.0 {
            best = (n, c, b, start);
        }
    }
    best
}

/// `uncovered`: canvas pixels that nothing paints, as edge strips and the three largest other holes, each with
/// the backdrop that borders it most. `owner` gives the top layer of a pixel and whether it is a backdrop.
fn uncovered<'a>(
    image: &PixelBuffer,
    owner: &impl Fn(u32, u32) -> Option<(&'a str, bool)>,
) -> Option<Value> {
    let (w, h) = (image.width() as usize, image.height() as usize);
    let open = |x: usize, y: usize| image.get(x as u32, y as u32).is_some_and(|p| p.a < 255);
    let total = (0..h)
        .flat_map(|y| (0..w).map(move |x| (x, y)))
        .filter(|&(x, y)| open(x, y))
        .count();
    if total == 0 {
        return None;
    }
    let column = |x: usize| (0..h).all(|y| open(x, y));
    let row = |y: usize| (0..w).all(|x| open(x, y));
    let left = (0..w).take_while(|&x| column(x)).count();
    let right = (0..w - left).take_while(|&n| column(w - 1 - n)).count();
    let top = (0..h).take_while(|&y| row(y)).count();
    let bottom = (0..h - top).take_while(|&n| row(h - 1 - n)).count();
    let told = |x: usize, y: usize| x < left || x >= w - right || y < top || y >= h - bottom;
    // The backdrop painting most of the given pixels is the one to widen.
    let widen = |beside: &[(usize, usize)]| {
        let mut n: BTreeMap<&str, usize> = BTreeMap::new();
        for &(x, y) in beside.iter().filter(|&&(x, y)| !open(x, y)) {
            if let Some((id, true)) = owner(x as u32, y as u32) {
                *n.entry(id).or_default() += 1;
            }
        }
        let id = n.into_iter().max_by_key(|&(_, n)| n).map(|(id, _)| id);
        id.map_or_else(
            || "add a backdrop behind it".into(),
            |id| format!("widen {id}"),
        )
    };
    let mut places = Vec::new();
    if left > 0 {
        let line: Vec<_> = (0..h).map(|y| (left.min(w - 1), y)).collect();
        places.push(format!("left edge, x 0..{}: {}", left - 1, widen(&line)));
    }
    if right > 0 {
        let line: Vec<_> = (0..h).map(|y| (w - 1 - right, y)).collect();
        places.push(format!(
            "right edge, x {}..{}: {}",
            w - right,
            w - 1,
            widen(&line)
        ));
    }
    if top > 0 {
        let line: Vec<_> = (0..w).map(|x| (x, top.min(h - 1))).collect();
        places.push(format!("top edge, y 0..{}: {}", top - 1, widen(&line)));
    }
    if bottom > 0 && top < h {
        let line: Vec<_> = (0..w).map(|x| (x, h - 1 - bottom)).collect();
        places.push(format!(
            "bottom edge, y {}..{}: {}",
            h - bottom,
            h - 1,
            widen(&line)
        ));
    }
    // What the strips do not cover: the three largest holes.
    let mut seen = vec![false; w * h];
    let mut holes = Vec::new();
    for start in 0..w * h {
        if seen[start] || !open(start % w, start / w) || told(start % w, start / w) {
            continue;
        }
        seen[start] = true;
        let (mut stack, mut n) = (vec![start], 0usize);
        let mut b = [w, h, 0, 0];
        let mut beside = Vec::new();
        while let Some(i) = stack.pop() {
            n += 1;
            let (x, y) = (i % w, i / w);
            b = [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)];
            let next = [
                (x > 0).then(|| i - 1),
                (x + 1 < w).then(|| i + 1),
                (y > 0).then(|| i - w),
                (y + 1 < h).then(|| i + w),
            ];
            for j in next.into_iter().flatten() {
                if !open(j % w, j / w) {
                    beside.push((j % w, j / w));
                } else if !seen[j] && !told(j % w, j / w) {
                    seen[j] = true;
                    stack.push(j);
                }
            }
        }
        holes.push((n, b, widen(&beside)));
    }
    holes.sort_by_key(|h| std::cmp::Reverse(h.0));
    places.extend(
        holes
            .into_iter()
            .take(3)
            .map(|(_, [x0, y0, x1, y1], fix)| format!("x {x0}..{x1}, y {y0}..{y1}: {fix}")),
    );
    Some(problem(
        "uncovered",
        "scene",
        "pixels",
        total as i64,
        0,
        format!(
            "{total} canvas pixels are not painted ({}). A backdrop must reach past all four edges of the {w}x{h} canvas",
            places.join("; ")
        ),
    ))
}

/// Scene level: `uncovered`, `no_focal` and `blank`. `focal` is the character or creature
/// that shows most: its visible height, id and `h`.
/// `sky` marks the pixels where open sky shows: it may be flat.
pub(crate) fn composition<'a>(
    image: &PixelBuffer,
    focal: Option<(u32, &str, i64)>,
    sky: impl Fn(u32, u32) -> bool,
    owner: impl Fn(u32, u32) -> Option<(&'a str, bool)>,
) -> Value {
    let canvas_h = image.height();
    let mut problems: Vec<Value> = uncovered(image, &owner).into_iter().collect();
    let need = canvas_h.div_ceil(3);
    if let Some((tall, id, h)) = focal.filter(|f| f.0 < need) {
        // Half of the canvas, not just the limit: nothing that comes later should bring it under again.
        let want = h * i64::from(canvas_h / 2) / i64::from(tall.max(1));
        let p = problem(
            "no_focal",
            "scene",
            "visible_h",
            tall.into(),
            need.into(),
            format!(
                "the tallest character or creature shows {tall} px, one needs {need} px (1/3 of the {canvas_h} px canvas): set h of the main subject, {id}, to {want}, and enlarge what stands beside it by the same factor"
            ),
        );
        problems.push(with_set(p, id, "h", want.into()));
    }
    // Unpainted pixels are `uncovered`, not a flat area.
    let (n, c, [x0, y0, x1, y1], at) = flattest(image, |x, y| {
        sky(x, y) || image.get(x, y).is_some_and(|p| p.a == 0)
    });
    let total = image.width() as usize * canvas_h as usize;
    let flat = (n * 100 / total) as i64;
    if n * 100 > total * MAX_FLAT as usize {
        let w = image.width() as usize;
        let item = owner((at % w) as u32, (at / w) as u32).map_or("the background", |(id, _)| id);
        // That many cuts leave pieces under the limit.
        let cuts = (n * 100).div_ceil(total * MAX_FLAT as usize).max(3) - 1;
        let p = problem(
            "blank",
            "scene",
            "percent",
            flat,
            MAX_FLAT,
            format!(
                "one flat area of colour {} covers {flat}% of the picture (painted by {item}, inside x {x0}..{x1}, y {y0}..{y1}), limit {MAX_FLAT}%. Draw {cuts} or more shapes of another material across x {x0}..{x1}, y {y0}..{y1}, spread out (beam, post, shelf, hanging cloth; not right behind the main subject), so that no piece left between them is over {MAX_FLAT}%",
                c.to_hex()
            ),
        );
        problems.push(graded(p, flat <= 22));
    }
    let status = status_of(&problems);
    json!({"status": status, "flat_percent": flat, "problems": problems})
}

/// Advice `held`: a prop that touches a character and neither stands on anything nor carries anything is
/// probably in its hand. Containers come as `x-back` and `x-front` and are not tools.
pub(crate) fn held(items: &[SceneItem]) -> Vec<Value> {
    let find = |id: &str| items.iter().find(|i| i.id == id);
    let mut out = Vec::new();
    for prop in items.iter().filter(|i| i.role == Role::Prop) {
        let Some(holder) = items.iter().find(|c| {
            c.role == Role::Character && (c.touches_item(&prop.id) || prop.touches_item(&c.id))
        }) else {
            continue;
        };
        let resting = prop
            .on
            .as_deref()
            .is_some_and(|on| on != holder.id && find(on).is_some());
        let carries = items
            .iter()
            .any(|i| i.on.as_deref() == Some(prop.id.as_str()));
        if resting || carries || prop.id.ends_with("-front") || prop.id.ends_with("-back") {
            continue;
        }
        out.push(json!({"check": "held", "severity": "advice", "item": prop.id, "message": format!(
            "{} touches {}: held things belong in the holder's element, as parts of {}", prop.id, holder.id, holder.id)}));
    }
    out
}

/// Copies of one shape from which an even row reads as stamped, and the size from which each copy is noticed.
const REPEATS: usize = 4;
const REPEAT_SIZE: i64 = 40;

/// Advice `repeats`: 4 or more identical shapes, each over 40 pixels wide or tall, stand in an even row.
pub(crate) fn repeats(items: &[SceneItem]) -> Vec<Value> {
    // What the copy looks like and its row -> where each copy stands and whose it is.
    let mut rows: BTreeMap<(String, i64), Vec<(i64, &str)>> = BTreeMap::new();
    for item in items {
        let Some(Source::Drawing(d)) = &item.source else {
            continue;
        };
        if d.grid == 0 {
            continue;
        }
        let px =
            |v: i64| (v * i64::from(d.h) + i64::from(d.grid) / 2).div_euclid(i64::from(d.grid));
        for part in &d.parts {
            let (shape, u, v, w, h) = normalised(&part.shape);
            if px(w).max(px(h)) <= REPEAT_SIZE {
                continue;
            }
            let [count, du, dv] = part.repeat.unwrap_or([1, 0, 0]).map(i64::from);
            for n in 0..count.clamp(1, 64) {
                let flip = if d.flip { -1 } else { 1 };
                let x = i64::from(d.x) + flip * px(u + du * n);
                let y = i64::from(d.y) - px(i64::from(d.grid) - (v + dv * n));
                rows.entry((format!("{shape} {} {} {:?}", d.h, d.grid, part.ramp), y))
                    .or_default()
                    .push((x, item.id.as_str()));
            }
        }
    }
    let mut out: Vec<Value> = Vec::new();
    for mut copies in rows.into_values() {
        copies.sort_unstable();
        copies.dedup_by_key(|c| c.0);
        let n = longest_even_row(&copies);
        if n.len() < REPEATS {
            continue;
        }
        let mut ids: Vec<&str> = n.iter().map(|&i| copies[i].1).collect();
        ids.sort_unstable();
        ids.dedup();
        let ids = ids.join(", ");
        if out.iter().any(|p| p["item"] == ids.as_str()) {
            continue;
        }
        out.push(json!({"check": "repeats", "severity": "advice", "item": ids, "count": n.len(), "message": format!(
            "{} identical shapes stand in an even row ({ids}): vary their size, spacing, shape or colour", n.len())}));
    }
    out
}

/// The shape moved to start at the origin (as text), where it started, and its width and height.
fn normalised(shape: &Shape) -> (String, i64, i64, i64, i64) {
    if let Shape::Ellipse([u, v, ru, rv]) = *shape {
        return (
            format!("e {ru} {rv}"),
            u.into(),
            v.into(),
            2 * i64::from(ru),
            2 * i64::from(rv),
        );
    }
    let pts: Vec<(i64, i64)> = shape
        .points()
        .iter()
        .map(|p| (p[0].into(), p[1].into()))
        .collect();
    let low = |f: fn(&(i64, i64)) -> i64| pts.iter().map(f).min().unwrap_or(0);
    let high = |f: fn(&(i64, i64)) -> i64| pts.iter().map(f).max().unwrap_or(0);
    let (u, v) = (low(|p| p.0), low(|p| p.1));
    let moved: Vec<(i64, i64)> = pts.iter().map(|p| (p.0 - u, p.1 - v)).collect();
    let (kind, width) = match shape {
        Shape::Poly(_) => ("p", [0, 0]),
        Shape::Blob(_) => ("b", [0, 0]),
        Shape::Line { width, .. } => ("l", *width),
        Shape::Curve { width, .. } => ("c", *width),
        Shape::Ellipse(_) => unreachable!("handled above"),
    };
    let thick = i64::from(width[0].max(width[1]));
    (
        format!("{kind} {moved:?} {width:?}"),
        u,
        v,
        high(|p| p.0) - u + thick,
        high(|p| p.1) - v + thick,
    )
}

/// Indices of the longest run of equally spaced positions (a pixel of rounding allowed). `at` is sorted.
fn longest_even_row(at: &[(i64, &str)]) -> Vec<usize> {
    let mut best = Vec::new();
    for a in 0..at.len() {
        for b in a + 1..at.len() {
            let step = at[b].0 - at[a].0;
            let mut row = vec![a, b];
            let mut next = at[b].0 + step;
            for (i, p) in at.iter().enumerate().skip(b + 1) {
                if (p.0 - next).abs() <= 1 {
                    row.push(i);
                    next = p.0 + step;
                }
            }
            if row.len() > best.len() {
                best = row;
            }
        }
    }
    best
}
