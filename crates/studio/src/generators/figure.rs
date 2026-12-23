//! Standing, walking or seated figures with an outfit, optional headwear, beard and a held item.
//! Design grid: 48 units tall, feet on v = 48, u centred on 0, facing screen right, mirrored by `Anchor::flip`.

use super::prims::{Anchor, Rig, ellipse_pts, outline, rect_pts, shift, tones4};
use crate::blueprint::{Headwear, Held, Outfit, Pose};
use kilnlight_core::color::Rgba8;
use kilnlight_core::pixels::PixelBuffer;

/// How far the upper body leans back in the seated pose, in design units along u.
const SIT_BACK: i64 = -5;

/// Everything that varies between figures besides size and colour.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Look {
    pub pose: Pose,
    pub headwear: Headwear,
    pub held: Held,
    pub outfit: Outfit,
    pub beard: bool,
}

/// Draws one figure on a `w` x `h` canvas. `main` is the clothing ramp, `skin` the face, hands and hair ramp,
/// `trim` the vest, cuffs, buckle, hat edge and apron ramp.
pub fn draw(
    w: u32,
    h: u32,
    main: &[Rgba8],
    skin: &[Rgba8],
    trim: &[Rgba8],
    a: &Anchor,
    look: &Look,
) -> PixelBuffer {
    let mut buf = PixelBuffer::new(w, h).expect("canvas size");
    let b = &mut buf;
    let full = Rig::new(a);
    // With an umbrella the body is drawn at 4/5 height, so the canopy fits above the head inside `h`.
    let rig = if look.held == Held::Umbrella {
        Rig::new(&Anchor {
            h: a.h * 4 / 5,
            ..*a
        })
    } else {
        full
    };
    let c = tones4(main);
    let f = tones4(skin);
    let t = tones4(trim);
    let ink = c[0];
    let cloth = [c[0], c[1], c[2]];
    let flesh = [f[1], f[2], f[3]];
    let sitting = look.pose == Pose::Sit;
    let ox = if sitting { SIT_BACK } else { 0 };
    let up = |p: &[(i64, i64)]| shift(p, ox, 0);
    let (hx, hy) = if sitting { (3, 28) } else { (9, 28) };

    if sitting {
        rig.form(b, &rect_pts(-11, 34, -1, 37), [f[0], f[0], f[1]], 1, 0);
        rig.fill(b, &rect_pts(-10, 37, -8, 48), f[0]);
        rig.fill(b, &rect_pts(-4, 37, -2, 48), f[0]);
    }

    // Legs, then boots with a lit shin and a turned-out toe.
    let boot = [ink, ink, f[0]];
    match look.pose {
        Pose::Stand => {
            rig.form(b, &[(-5, 28), (0, 28), (-1, 40), (-5, 40)], cloth, 0, 1);
            rig.form(b, &[(0, 28), (5, 28), (5, 40), (1, 40)], cloth, 1, 2);
            rig.form(b, &[(-6, 38), (-1, 38), (-1, 48), (-6, 48)], boot, 1, 0);
            rig.form(
                b,
                &[(1, 38), (6, 38), (6, 45), (8, 46), (8, 48), (1, 48)],
                boot,
                1,
                0,
            );
        }
        Pose::Walk => {
            rig.form(
                b,
                &[(-5, 27), (0, 27), (-5, 40), (-9, 39)],
                [c[0], c[0], c[1]],
                1,
                0,
            );
            rig.form(b, &[(-9, 38), (-5, 39), (-8, 48), (-12, 46)], boot, 1, 0);
            rig.form(b, &[(-1, 27), (5, 27), (9, 40), (5, 40)], cloth, 1, 2);
            rig.form(
                b,
                &[(5, 38), (9, 38), (9, 45), (12, 46), (12, 48), (6, 48)],
                boot,
                1,
                0,
            );
        }
        Pose::Sit => {
            rig.form(
                b,
                &[(-9, 28), (10, 28), (13, 31), (13, 34), (-9, 34)],
                cloth,
                1,
                2,
            );
            rig.form(b, &rect_pts(8, 33, 13, 41), cloth, 1, 1);
            rig.form(
                b,
                &[(8, 39), (13, 39), (13, 45), (16, 46), (16, 48), (8, 48)],
                boot,
                1,
                0,
            );
        }
    }

    // Far arm sits behind the torso, one tone darker.
    let far = [c[0], c[0], c[1]];
    rig.form(
        b,
        &up(&[(-6, 15), (-3, 16), (-5, 23), (-6, 28), (-9, 28), (-9, 21)]),
        far,
        1,
        0,
    );
    if !sitting {
        rig.fill(b, &ellipse_pts(-7 + ox, 29, 2, 2), f[1]);
    }

    let skirt = if sitting { 33 } else { 41 };
    match look.outfit {
        Outfit::Plain | Outfit::Apron => {
            rig.form(
                b,
                &up(&[(-6, 15), (6, 15), (6, 21), (5, 29), (-5, 29), (-6, 21)]),
                cloth,
                1,
                3,
            );
            rig.fill(b, &up(&rect_pts(-5, 27, 5, 29)), ink);
            // Open collar.
            rig.fill(b, &up(&[(-1, 15), (4, 15), (2, 18)]), f[2]);
            if look.outfit == Outfit::Apron {
                rig.form(
                    b,
                    &up(&[
                        (-2, 18),
                        (5, 18),
                        (6, 27),
                        (6, skirt - 3),
                        (-4, skirt - 3),
                        (-4, 27),
                    ]),
                    [t[1], t[3], t[3]],
                    0,
                    2,
                );
                rig.fill(b, &up(&rect_pts(-4, 26, 6, 27)), t[1]);
            }
        }
        Outfit::Coat => {
            // Skirt flares from the waist. The front hangs open over a vest and one leg.
            rig.form(
                b,
                &up(&[
                    (-5, 25),
                    (6, 25),
                    (8, 34),
                    (9, skirt),
                    (4, skirt - 1),
                    (1, 28),
                    (-1, skirt),
                    (-9, skirt),
                    (-8, 34),
                ]),
                cloth,
                1,
                2,
            );
            rig.form(
                b,
                &up(&[(-7, 15), (7, 15), (6, 21), (6, 28), (-5, 28), (-6, 21)]),
                cloth,
                1,
                2,
            );
            rig.form(
                b,
                &up(&[(0, 15), (5, 15), (4, 22), (4, 27), (0, 27)]),
                [t[0], t[0], t[1]],
                1,
                0,
            );
            // Lapel and skirt edges in the light cloth tone, belt, buckle.
            rig.stroke(b, (ox, 15), (ox, 26), 1, c[3]);
            rig.stroke(b, (1 + ox, 28), (-1 + ox, skirt), 1, c[3]);
            rig.fill(b, &up(&rect_pts(-5, 25, 6, 28)), ink);
            rig.fill(b, &up(&rect_pts(1, 25, 4, 28)), t[2]);
        }
        Outfit::Cloak => {
            rig.form(
                b,
                &up(&[
                    (-5, 13),
                    (5, 13),
                    (8, 22),
                    (9, 32),
                    (10, skirt + 2),
                    (5, skirt + 1),
                    (1, skirt + 3),
                    (-5, skirt + 1),
                    (-10, skirt + 2),
                    (-9, 30),
                    (-7, 20),
                ]),
                cloth,
                2,
                4,
            );
            // Fold lines and a clasp.
            rig.stroke(b, (-2 + ox, 22), (-4 + ox, skirt), 1, c[0]);
            rig.stroke(b, (3 + ox, 24), (4 + ox, skirt), 1, c[0]);
            rig.fill(b, &up(&rect_pts(-1, 14, 2, 16)), t[2]);
        }
    }

    // Near arm: sleeve bent slightly forward, cuff, hand.
    let arm = if sitting {
        [(4, 15), (8, 17), (8, 23), (9, 27), (6, 28), (4, 23)]
    } else {
        [(4, 15), (8, 16), (9, 21), (11, 27), (7, 28), (5, 22)]
    };
    rig.form(b, &up(&arm), [c[0], c[2], c[3]], 1, 1);
    if look.outfit == Outfit::Coat {
        rig.fill(
            b,
            &up(&[
                (arm[3].0, 25),
                (arm[3].0, 28),
                (arm[4].0, 28),
                (arm[4].0 - 1, 25),
            ]),
            t[2],
        );
        rig.fill(b, &up(&rect_pts(4, 15, 9, 17)), t[2]);
    }
    rig.fill(b, &ellipse_pts(hx, hy + 1, 2, 2), f[2]);

    // Neck, head in three-quarter view, nose, ear, eye.
    rig.fill(b, &up(&rect_pts(-1, 12, 3, 16)), f[1]);
    rig.form(
        b,
        &up(&[(-4, 4), (4, 4), (5, 8), (5, 11), (3, 14), (0, 14), (-4, 11)]),
        flesh,
        0,
        1,
    );
    rig.form(
        b,
        &up(&[(-4, 4), (4, 4), (5, 8), (5, 11), (3, 14), (0, 14), (-4, 11)]),
        [f[3], f[3], f[2]],
        3,
        0,
    );
    rig.fill(b, &up(&rect_pts(5, 9, 6, 11)), f[3]);
    if look.beard {
        rig.form(
            b,
            &up(&[
                (-4, 9),
                (-2, 9),
                (0, 11),
                (5, 11),
                (5, 14),
                (3, 18),
                (1, 19),
                (-3, 15),
            ]),
            [f[0], f[0], f[1]],
            1,
            0,
        );
        rig.fill(b, &up(&rect_pts(2, 12, 5, 13)), f[1]);
    }
    match look.headwear {
        Headwear::None => {
            // Hair: cap, fringe and nape.
            rig.form(
                b,
                &up(&[
                    (-5, 11),
                    (-5, 4),
                    (-3, 1),
                    (1, 0),
                    (4, 1),
                    (5, 5),
                    (1, 5),
                    (-1, 7),
                    (-2, 11),
                ]),
                [f[0], f[0], f[1]],
                1,
                0,
            );
        }
        Headwear::Hood => {
            rig.form(
                b,
                &up(&[
                    (-7, 16),
                    (-7, 6),
                    (-4, 1),
                    (0, 0),
                    (4, 2),
                    (6, 6),
                    (4, 5),
                    (1, 5),
                    (0, 9),
                    (1, 14),
                    (4, 16),
                ]),
                cloth,
                1,
                2,
            );
            rig.fill(
                b,
                &up(&[(1, 5), (4, 5), (4, 8), (2, 9), (1, 14), (0, 9)]),
                ink,
            );
        }
        Headwear::Tricorn => tricorn(&rig, b, ox, c, t),
        Headwear::CookCap => {
            rig.form(
                b,
                &up(&[
                    (-5, 5),
                    (-7, 3),
                    (-6, 1),
                    (-3, 0),
                    (3, 0),
                    (6, 1),
                    (7, 3),
                    (5, 5),
                ]),
                [t[1], t[3], t[3]],
                0,
                2,
            );
            rig.fill(b, &up(&rect_pts(-4, 5, 5, 7)), t[1]);
        }
    }
    if a.h >= 32 {
        rig.fill(b, &up(&rect_pts(2, 8, 4, 10)), ink);
    }

    match look.held {
        Held::None => {}
        Held::Umbrella => {
            full.fill(b, &rect_pts(8, 4, 9, 34), ink);
            full.form(
                b,
                &[
                    (-7, 9),
                    (-5, 5),
                    (-1, 2),
                    (5, 0),
                    (11, 1),
                    (17, 4),
                    (21, 9),
                    (17, 8),
                    (13, 9),
                    (8, 8),
                    (3, 9),
                    (-2, 8),
                ],
                [t[0], t[1], t[2]],
                1,
                4,
            );
        }
        Held::Lantern => {
            rig.fill(b, &rect_pts(hx - 1, hy, hx + 1, hy + 3), ink);
            rig.fill(b, &rect_pts(hx - 3, hy + 3, hx + 3, hy + 13), ink);
            rig.fill(b, &rect_pts(hx - 2, hy + 5, hx + 2, hy + 11), t[2]);
            rig.fill(b, &rect_pts(hx - 1, hy + 6, hx + 1, hy + 10), t[3]);
        }
        Held::Ladle => {
            rig.stroke(b, (hx, hy + 1), (hx + 5, 16), 1, f[0]);
            rig.form(b, &ellipse_pts(hx + 6, 14, 3, 3), [c[0], c[2], c[3]], 1, 1);
        }
        Held::Cutlass => {
            // Point down and outwards, resting beside the boot: blade, guard, grip.
            rig.fill(
                b,
                &[
                    (hx, hy + 2),
                    (hx + 3, hy + 2),
                    (hx + 7, hy + 11),
                    (hx + 8, hy + 18),
                    (hx + 4, hy + 11),
                ],
                t[3],
            );
            rig.stroke(b, (hx - 2, hy + 3), (hx + 4, hy + 1), 1, t[2]);
        }
    }
    outline(&mut buf, ink, a.y);
    buf
}

/// Cocked hat: the brim is folded up, so its trimmed edge is the TOP outline, the tips are the highest and widest
/// points, and the lower edge sits straight on the brow. A brim edge below the crown reads as a sun hat.
fn tricorn(rig: &Rig, b: &mut PixelBuffer, ox: i64, c: [Rgba8; 4], t: [Rgba8; 4]) {
    let hat = [
        (-12, 1),
        (-7, 2),
        (1, 0),
        (8, 2),
        (13, 1),
        (9, 6),
        (5, 7),
        (1, 5),
        (-4, 7),
        (-8, 6),
    ];
    rig.fill(b, &shift(&hat, ox, 0), c[0]);
    for w in hat[..5].windows(2) {
        rig.stroke(
            b,
            (w[0].0 + ox, w[0].1 + 1),
            (w[1].0 + ox, w[1].1 + 1),
            1,
            t[2],
        );
    }
    // Badge on the front fold.
    rig.fill(b, &shift(&rect_pts(0, 3, 3, 5), ox, 0), t[3]);
}
