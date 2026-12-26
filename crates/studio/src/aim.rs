//! Aiming limbs and held tools at canvas points (plan 0019), so that nobody converts pixels to body units by hand.
//! `rig` does the joint geometry; this module turns a pose's `at`, `on` and `tip` into goals for it. Integer-only.

use crate::blueprint::Shape;
use crate::checks::{graded, problem, with_set};
use crate::generators::prims::{SUB, ellipse_pts};
use crate::rig::{Fault, Joint, Move, Placed, Pt, Xf, carried, length};
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// Where an item stands, and how to find the other elements.
pub(crate) struct Place<'a> {
    pub id: &'a str,
    pub x: i32,
    pub y: i32,
    pub h: u16,
    /// Mirrored in the picture, by the source, the item or both.
    pub flip: bool,
    pub spot: &'a dyn Fn(&str) -> Spot,
}

/// What an `on` of a pose names.
pub(crate) enum Spot {
    /// Its canvas pixels.
    Here(Vec<Pt>),
    /// The element is not drawn yet: agents work at the same time.
    Waiting(String),
    /// No such item or part.
    Wrong(String),
}

/// Body units of the finished figure (times [`SUB`], ground at `ground`) to canvas pixels and back.
pub(crate) struct Frame<'a> {
    pub place: &'a Place<'a>,
    pub tall: i64,
    pub ground: i64,
}

impl Frame<'_> {
    fn side(&self) -> i64 {
        if self.place.flip { -1 } else { 1 }
    }

    fn h(&self) -> i64 {
        i64::from(self.place.h).max(1)
    }

    fn unit(&self, (x, y): Pt) -> Pt {
        let (dx, up) = (
            x - i64::from(self.place.x),
            2 * (i64::from(self.place.y) - y) + 1,
        );
        (
            self.side() * dx * self.tall / self.h(),
            self.ground - up * self.tall / (2 * self.h()),
        )
    }

    pub(crate) fn pixel(&self, (u, v): Pt) -> [i64; 2] {
        let round = |n: i64, d: i64| (2 * n + d).div_euclid(2 * d);
        [
            i64::from(self.place.x) + self.side() * round(u * self.h(), self.tall),
            // A sole on the ground line fills the row above that line.
            i64::from(self.place.y)
                - round(
                    (self.ground - v) * 2 * self.h() - self.tall + 1,
                    2 * self.tall,
                ),
        ]
    }
}

/// One limb that has to reach a canvas point, itself or with the end of a tool in its hand.
pub(crate) struct Aim {
    /// Top joint of the limb, and the joint at its end (`usize::MAX` when it has none).
    pub limb: usize,
    pub hand: usize,
    /// The tool part, and its far end in rest units.
    pub part: Option<String>,
    pub tip: Option<Pt>,
    /// Canvas points to choose from: one, or those of another element's part.
    spots: Vec<Pt>,
    /// The chosen one.
    canvas: Pt,
    /// Where the hand should be, as far as the tool allows.
    wish: Wish,
    /// Final body units of the chosen point, and where the wrist or sole goes for it.
    pub target: Pt,
    pub goal: Pt,
    /// How far (in units) a foot was moved down to stand on the ground.
    pub lower: i64,
}

enum Wish {
    Pixel(Pt),
    Unit([i64; 2]),
}

/// Takes `at`, `on` and `tip` out of a pose. Each aimed limb keeps a stand-in `to`, so the rules for `to` apply
/// to it. Then the problems of targets that are not drawn yet.
pub(crate) fn take_aims(
    pose: &mut BTreeMap<String, Move>,
    joints: &[Joint],
    place: &Place,
) -> Result<(Vec<Aim>, Vec<Value>), Fault> {
    let find = |name: &str| joints.iter().position(|j| j.name == name);
    // The limb a joint belongs to: its own, or that of the forearm or shin it is or hangs on.
    let limb_of = |i: usize| -> Option<usize> {
        let of_lower = |name: &str| {
            joints
                .iter()
                .position(|j| j.limb.as_ref().is_some_and(|l| l.lower == name))
        };
        joints[i]
            .limb
            .as_ref()
            .map(|_| i)
            .or_else(|| of_lower(&joints[i].name))
            .or_else(|| of_lower(joints[i].parent.as_deref()?))
    };
    let names: Vec<String> = pose
        .iter()
        .filter(|(_, m)| m.at.is_some() || m.on.is_some() || m.tip.is_some())
        .map(|(n, _)| n.clone())
        .collect();
    let (mut aims, mut waiting): (Vec<Aim>, Vec<Value>) = Default::default();
    for name in names {
        let bad = |what: &str| format!("pose {name:?}: {what}");
        let Some(i) = find(&name) else { continue };
        let m = pose.get_mut(&name).expect("listed");
        let (at, on, part) = (m.at.take(), m.on.take(), m.tip.take());
        let Some(limb) = limb_of(i) else {
            let limbs: Vec<_> = joints
                .iter()
                .filter(|j| j.limb.is_some())
                .map(|j| j.name.as_str())
                .collect();
            return Err(bad(&format!(
                "`at`, `on` and `tip` work only on a limb ({}); use `turn` or `move` here",
                limbs.join(", ")
            )));
        };
        if m.to.is_some() {
            return Err(bad(
                "give `to` (body units) or `at` (canvas pixels), not both",
            ));
        }
        if part.is_some() && m.turn.is_some() {
            return Err(bad("`tip` turns the hand: remove `turn`"));
        }
        if at.iter().flatten().any(|v| !(-4096..=4096).contains(v)) {
            return Err(bad("`at` is a canvas pixel [x, y]"));
        }
        if at.is_none() && on.is_none() {
            return Err(bad(
                "`tip` needs `at` [x, y] or `on` \"item.part\": where the tool's end has to be",
            ));
        }
        let mut spots: Vec<Pt> = at.iter().map(|p| (p[0], p[1])).collect();
        match on.as_deref().map(|on| (on, (place.spot)(on))) {
            Some((_, Spot::Here(px))) if !px.is_empty() => spots = px,
            Some((on, Spot::Here(_))) => return Err(bad(&format!("on {on:?} paints no pixel"))),
            Some((_, Spot::Wrong(why))) => return Err(bad(&why)),
            Some((on, Spot::Waiting(why))) if spots.is_empty() => {
                let text = format!(
                    "{name}: on {on:?} has no place yet, because {why}: add `at` [x, y] from the TOUCH line of plan.txt, which counts until then"
                );
                waiting.push(problem("reach", &name, "targets", 0, 1, text));
                continue;
            }
            _ => {}
        }
        let hand = joints
            .iter()
            .position(|j| {
                j.parent.as_deref() == joints[limb].limb.as_ref().map(|l| l.lower.as_str())
            })
            .unwrap_or(usize::MAX);
        let top = pose.entry(joints[limb].name.clone()).or_default();
        // One aim for each limb. With a tool, the arm's own target only says where the hand would like to be.
        let before = aims
            .iter()
            .position(|a| a.limb == limb)
            .map(|n| aims.remove(n));
        if part.is_none() && (before.is_some() || i != limb && top.to.is_some())
            || before.as_ref().is_some_and(|b| b.part.is_some())
        {
            return Err(bad(&format!(
                "{} has a target too: give one of them, or name the held part in `tip`",
                joints[limb].name
            )));
        }
        let rest = joints.get(hand).map_or([0, 0], |j| j.at);
        let wish = match (&before, top.to) {
            (Some(b), _) => Wish::Pixel(b.canvas),
            (None, to) => Wish::Unit(to.unwrap_or(rest)),
        };
        top.to = Some([0, 0]);
        aims.push(Aim {
            limb,
            hand: if part.is_some() { hand } else { usize::MAX },
            part,
            tip: None,
            canvas: spots[0],
            spots,
            wish,
            target: (0, 0),
            goal: (0, 0),
            lower: 0,
        });
    }
    Ok((aims, waiting))
}

/// The far end of a held part, seen from the hand, in rest units: the middle of its outermost side.
pub(crate) fn tip_of(
    id: &str,
    hand: usize,
    joints: &[Joint],
    parts: &[Placed],
) -> Result<Pt, Fault> {
    let name = joints.get(hand).map_or("the hand", |j| j.name.as_str());
    let held = || {
        let ids: Vec<&str> = parts
            .iter()
            .filter(|p| p.joint == Some(hand) && p.part.id != name)
            .map(|p| p.part.id.as_str())
            .collect();
        if ids.is_empty() {
            format!("add the tool as a part with \"on\": \"{name}\"")
        } else {
            format!("use one of: {}", ids.join(", "))
        }
    };
    let Some(p) = parts
        .iter()
        .find(|p| p.part.id == id && p.joint == Some(hand))
    else {
        return Err(format!(
            "pose {name:?}: tip {id:?} is not a part held `on` {name}; {}",
            held()
        ));
    };
    let pts: Vec<Pt> = match &p.part.shape {
        Shape::Ellipse(e) => {
            let [cu, cv, ru, rv] = e.map(|v| i64::from(v) * SUB);
            ellipse_pts(cu, cv, ru, rv)
        }
        s => s
            .points()
            .iter()
            .map(|p| (i64::from(p[0]) * SUB, i64::from(p[1]) * SUB))
            .collect(),
    };
    let grip = (joints[hand].at[0] * SUB, joints[hand].at[1] * SUB);
    let n = pts.len().max(1) as i64;
    let mid = (
        pts.iter().map(|p| p.0).sum::<i64>() / n,
        pts.iter().map(|p| p.1).sum::<i64>() / n,
    );
    let far = pts
        .iter()
        .copied()
        .max_by_key(|p| length((p.0 - grip.0, p.1 - grip.1)))
        .unwrap_or(grip);
    let axis = (mid.0 - grip.0, mid.1 - grip.1);
    let len = length(axis);
    if len < SUB {
        return Ok(far);
    }
    let out = pts
        .iter()
        .map(|p| ((p.0 - grip.0) * axis.0 + (p.1 - grip.1) * axis.1) / len)
        .max()
        .unwrap_or(len);
    Ok((grip.0 + axis.0 * out / len, grip.1 + axis.1 * out / len))
}

impl Aim {
    /// First guess, before the figure has a pose.
    pub(crate) fn start(&mut self, frame: &Frame) -> Pt {
        self.target = frame.unit(self.canvas);
        match self.wish {
            _ if self.part.is_none() => self.target,
            Wish::Pixel(p) => frame.unit(p),
            Wish::Unit([u, v]) => (u * SUB, v * SUB),
        }
    }

    /// Where the tool's end is now, in the figure's units before it is dropped on the ground.
    pub(crate) fn tip_now(&self, xf: &[Xf], parts: &[Placed]) -> Option<Pt> {
        let p = parts
            .iter()
            .find(|p| Some(&p.part.id) == self.part.as_ref() && p.joint == Some(self.hand))?;
        Some(carried(p, xf).point(self.tip?))
    }

    /// The next goal of the wrist or sole, from how the last pose came out.
    pub(crate) fn goal_after(
        &mut self,
        frame: &Frame,
        joints: &[Joint],
        xf: &[Xf],
        parts: &[Placed],
        drop: i64,
    ) -> Pt {
        if self.spots.len() > 1 {
            self.canvas = nearest(
                &self.spots,
                frame.pixel((xf[self.limb].to.0, xf[self.limb].to.1 + drop)),
            );
        }
        self.target = frame.unit(self.canvas);
        self.target.1 += self.lower;
        let Some(tip) = self.tip_now(xf, parts) else {
            return self.target;
        };
        let low = joints[self.limb]
            .limb
            .as_ref()
            .and_then(|l| joints.iter().position(|j| j.name == l.lower))
            .unwrap_or(self.hand);
        let wrist = xf[low].end();
        (
            wrist.0 + self.target.0 - tip.0,
            wrist.1 + self.target.1 - tip.1,
        )
    }

    /// The limb is too short, or too long, for its target.
    pub(crate) fn miss(
        &self,
        frame: &Frame,
        joints: &[Joint],
        xf: &[Xf],
        parts: &[Placed],
        drop: i64,
    ) -> Option<Value> {
        let limb = &joints[self.limb];
        let of = |name: &str| joints.iter().position(|j| j.name == name);
        let low = limb.limb.as_ref().and_then(|l| of(&l.lower))?;
        let foot = limb
            .limb
            .as_ref()
            .and_then(|l| l.foot.as_deref())
            .and_then(of);
        let end = self
            .tip_now(xf, parts)
            .unwrap_or_else(|| xf[foot.unwrap_or(low)].end());
        let got = frame.pixel((end.0, end.1 + drop));
        let sink = self.lower * i64::from(frame.place.h) / frame.tall.max(1);
        if sink.abs() > 3 {
            let (x, y) = (frame.place.x, i64::from(frame.place.y));
            let text = format!(
                "{}: the lowest foot stands on the ground line of {}, y {y}, not {} px {}: set at of {} to [{x}, {}] in scene.json, or aim the lowest foot at y {y}",
                limb.name,
                frame.place.id,
                sink.abs(),
                if sink > 0 { "above" } else { "below" },
                frame.place.id,
                y - sink
            );
            return Some(with_set(
                problem("reach", &limb.name, "px", sink.abs(), 3, text),
                frame.place.id,
                "at",
                json!([x, y - sink]),
            ));
        }
        let want = [self.canvas.0, self.canvas.1 + sink];
        let off = [want[0] - got[0], want[1] - got[1]];
        let gap = length((off[0], off[1]));
        // The lowest foot sets the ground for both, so a foot may be one more pixel off.
        if gap <= if foot.is_some() { 2 } else { 1 } {
            return None;
        }
        // Sideways is best: it keeps the footing. Within reach is what the limb and tool span now, or less.
        let root = frame.pixel((xf[self.limb].to.0, xf[self.limb].to.1 + drop));
        let span = length((got[0] - root[0], got[1] - root[1]));
        let away = length((want[0] - root[0], want[1] - root[1]));
        let (dx, dy) = (want[0] - root[0], want[1] - root[1]);
        let fits = |s: i64| {
            let d = length((dx - s, dy));
            if away > span { d < span } else { d > span }
        };
        let step = (1..=512)
            .flat_map(|n| [n, -n])
            .find(|&s| fits(s))
            .filter(|_| away <= span || dy.abs() < span);
        let what = self.part.as_deref().unwrap_or(&limb.name);
        let word = if away > span { "far" } else { "near" };
        let at = step.map(|s| [i64::from(frame.place.x) + s, i64::from(frame.place.y)]);
        let fix = match at {
            Some(at) => format!(
                "set at of {} to {at:?} in scene.json, or lean the body with `torso` `turn`, or aim at {got:?}",
                frame.place.id
            ),
            None => format!(
                "aim at {got:?}, or bring the body closer with `move` on `hips` or `turn` on `torso`"
            ),
        };
        let text = format!(
            "{}: {want:?} is too {word}, {what} stops at {got:?}, {gap} px short: {fix}",
            limb.name
        );
        Some(with_set(
            graded(problem("reach", &limb.name, "px", gap, 1, text), gap <= 2),
            frame.place.id,
            "at",
            at.map_or(Value::Null, |a| json!(a)),
        ))
    }
}

/// The spot of a surface nearest to the shoulder or hip, a little inside its edge.
fn nearest(spots: &[Pt], from: [i64; 2]) -> Pt {
    let near = |to: Pt| {
        spots
            .iter()
            .copied()
            .min_by_key(|p| ((p.0 - to.0).pow(2) + (p.1 - to.1).pow(2), *p))
            .expect("not empty")
    };
    let p = near((from[0], from[1]));
    let n = spots.len() as i64;
    let mid = (
        spots.iter().map(|p| p.0).sum::<i64>() / n,
        spots.iter().map(|p| p.1).sum::<i64>() / n,
    );
    let (dx, dy) = (mid.0 - p.0, mid.1 - p.1);
    // At most 3 pixels: enough to be on it, not across it.
    let len = length((dx, dy)).max(1);
    let k = (len / 4).min(3);
    near((p.0 + dx * k / len, p.1 + dy * k / len))
}
