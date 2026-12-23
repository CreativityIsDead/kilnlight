//! Standing, walking or seated figures with optional headwear and a held item.
//! Design grid: 48 units tall, feet on v = 48, u centred on 0, mirrored by `Anchor::flip`.

use super::prims::{Anchor, Rig, ellipse_pts, outline, rect_pts, shade, shift, tones};
use crate::blueprint::{Headwear, Held, Pose};
use kilnlight_core::color::Rgba8;
use kilnlight_core::pixels::PixelBuffer;

/// How far the upper body leans back in the seated pose, in design units along u.
/// Offsets are applied in design space before `Rig` mirrors them, so flipped sprites lean the same way.
const SIT_BACK: i64 = -5;

/// Draws one figure on a `w` x `h` canvas. `main` is the clothing ramp, `skin` the face, hands and eyes ramp.
#[allow(clippy::too_many_arguments)]
pub fn draw(
    w: u32,
    h: u32,
    main: &[Rgba8],
    skin: &[Rgba8],
    a: &Anchor,
    pose: Pose,
    headwear: Headwear,
    held: Held,
) -> PixelBuffer {
    let mut buf = PixelBuffer::new(w, h).expect("canvas size");
    let full = Rig::new(a);
    // With an umbrella the body is drawn at 4/5 height, so the canopy fits above the head inside `h`.
    let rig = if held == Held::Umbrella {
        Rig::new(&Anchor {
            h: a.h * 4 / 5,
            ..*a
        })
    } else {
        full
    };
    let cloth = tones(main);
    let flesh = tones(skin);
    let ink = shade(main, 0, 1);
    let sitting = pose == Pose::Sit;
    // Head, hat, torso, arms, hand and held items share one offset; the legs stay put.
    let ox = if sitting { SIT_BACK } else { 0 };
    let up = |p: &[(i64, i64)]| shift(p, ox, 0);
    let (hx, hy) = (
        6 + ox + if sitting { 2 } else { 0 },
        if sitting { 27 } else { 28 },
    );

    // Seated: a stool under the hips (seat plus two legs), with clear space between its legs and the shin.
    if sitting {
        rig.part(&mut buf, &rect_pts(-10, 34, -1, 37), cloth);
        rig.fill(&mut buf, &rect_pts(-9, 37, -7, 48), cloth[0]);
        rig.fill(&mut buf, &rect_pts(-3, 37, -1, 48), cloth[0]);
    }

    // Trousers are a flat mid tone; each foot is a dark block on the ground.
    match pose {
        Pose::Stand => {
            rig.fill(&mut buf, &rect_pts(-4, 28, -1, 46), cloth[1]);
            rig.fill(&mut buf, &rect_pts(1, 28, 4, 46), cloth[1]);
            rig.fill(&mut buf, &rect_pts(-5, 46, -1, 48), ink);
            rig.fill(&mut buf, &rect_pts(1, 46, 5, 48), ink);
        }
        Pose::Walk => {
            rig.fill(
                &mut buf,
                &[(-4, 28), (-1, 28), (-7, 46), (-10, 46)],
                cloth[1],
            );
            rig.fill(&mut buf, &[(1, 28), (4, 28), (9, 46), (6, 46)], cloth[1]);
            rig.fill(&mut buf, &rect_pts(-12, 46, -7, 48), ink);
            rig.fill(&mut buf, &rect_pts(6, 46, 11, 48), ink);
        }
        Pose::Sit => {
            // Long horizontal thigh from behind the hips to the knee, then the vertical shin and foot.
            rig.fill(&mut buf, &rect_pts(-8, 29, 12, 34), cloth[1]);
            rig.fill(&mut buf, &rect_pts(8, 34, 12, 46), cloth[1]);
            rig.fill(&mut buf, &rect_pts(8, 46, 15, 48), ink);
        }
    }

    // Back arm, torso, front arm, hand. The arms stand one unit off the torso so they read apart.
    rig.part(&mut buf, &up(&rect_pts(-8, 13, -6, 27)), cloth);
    rig.part(
        &mut buf,
        &up(&[(-5, 11), (5, 11), (5, 20), (4, 28), (-4, 28), (-5, 20)]),
        cloth,
    );
    rig.part(&mut buf, &up(&rect_pts(6, 13, 8, 27)), cloth);
    rig.fill(&mut buf, &ellipse_pts(hx, hy, 2, 2), flesh[1]);

    // Head.
    rig.part(&mut buf, &up(&ellipse_pts(0, 6, 4, 5)), flesh);

    match headwear {
        Headwear::None => {
            rig.fill(&mut buf, &up(&ellipse_pts(0, 3, 4, 2)), ink);
        }
        Headwear::Hood => {
            rig.part(
                &mut buf,
                &up(&[(-6, 11), (-4, 4), (-1, 0), (1, 0), (4, 4), (6, 11)]),
                cloth,
            );
        }
        Headwear::Tricorn => {
            // One solid low cocked hat: a triangle with turned-up corners and a centre peak.
            // A 1-unit trim in the accent ramp runs along the lower brim edge.
            rig.part(
                &mut buf,
                &up(&[(-10, 7), (-8, 3), (0, 0), (8, 3), (10, 7), (4, 5), (-4, 5)]),
                cloth,
            );
            rig.fill(
                &mut buf,
                &up(&[
                    (-10, 7),
                    (-9, 6),
                    (-4, 4),
                    (4, 4),
                    (9, 6),
                    (10, 7),
                    (4, 5),
                    (-4, 5),
                ]),
                flesh[2],
            );
        }
        Headwear::CookCap => {
            rig.part(&mut buf, &up(&ellipse_pts(0, 3, 5, 3)), cloth);
            rig.fill(&mut buf, &up(&rect_pts(-4, 4, 4, 6)), cloth[0]);
        }
    }

    // Face last, so no hat or hood hides it. Drawn in the light skin tone over the brim or hood edge.
    rig.fill(&mut buf, &up(&ellipse_pts(1, 8, 3, 3)), flesh[2]);

    match held {
        Held::None => {}
        Held::Umbrella => {
            // Pole and canopy use the full-height rig. Canopy centre is u = 2, pole runs from v = 4 to the hand.
            full.fill(&mut buf, &rect_pts(4, 4, 6, 32), ink);
            full.part(
                &mut buf,
                &[
                    (-9, 8),
                    (-5, 3),
                    (-1, 1),
                    (5, 1),
                    (9, 3),
                    (13, 8),
                    (9, 6),
                    (5, 5),
                    (-1, 5),
                    (-5, 6),
                ],
                cloth,
            );
        }
        Held::Lantern => {
            rig.fill(&mut buf, &rect_pts(hx - 1, hy - 6, hx + 1, hy), ink);
            rig.fill(&mut buf, &rect_pts(hx - 2, hy, hx + 2, hy + 9), ink);
            rig.fill(
                &mut buf,
                &rect_pts(hx - 1, hy + 2, hx + 1, hy + 7),
                flesh[2],
            );
        }
        Held::Ladle => {
            // Handle rises from the hand to the bowl; the bowl uses a light main tone, not ink.
            rig.fill(
                &mut buf,
                &[(hx - 1, hy), (hx + 1, hy), (13 + ox, 15), (11 + ox, 14)],
                ink,
            );
            rig.fill(&mut buf, &ellipse_pts(13 + ox, 12, 3, 3), cloth[2]);
        }
    }

    // Eye only where it survives the scale.
    if a.h >= 32 {
        rig.fill(&mut buf, &up(&rect_pts(2, 7, 3, 9)), ink);
    }

    outline(&mut buf, ink, a.y);
    buf
}
