//! Barrel, crate, tent, pine, boat, campfire and sign. `main` is the main material ramp, `accent` the second ramp.

use super::prims::{Anchor, Rig, ellipse_pts, outline, rect_pts, shade, shift, tones, tones4};
use crate::blueprint::PropForm;
use kilnlight_core::color::Rgba8;
use kilnlight_core::pixels::PixelBuffer;

/// Draws one prop on a `w` x `h` canvas.
pub fn draw(
    w: u32,
    h: u32,
    main: &[Rgba8],
    accent: &[Rgba8],
    a: &Anchor,
    form: PropForm,
) -> PixelBuffer {
    let mut buf = PixelBuffer::new(w, h).expect("canvas size");
    let rig = Rig::new(a);
    let ink = shade(main, 0, 1);
    match form {
        PropForm::Barrel => barrel(&rig, &mut buf, tones4(main), tones4(accent)),
        PropForm::Crate => crate_box(&Rig::with_grid(a, 96), &mut buf, tones4(main)),
        PropForm::Tent => tent(
            &Rig::with_grid(a, 96),
            &mut buf,
            tones4(main),
            tones4(accent),
        ),
        PropForm::Pine => pine(
            &Rig::with_grid(a, 96),
            &mut buf,
            tones4(main),
            tones4(accent),
        ),
        PropForm::Boat => boat(
            &Rig::with_grid(a, 96),
            &mut buf,
            tones4(main),
            tones4(accent),
        ),
        PropForm::Campfire => campfire(&rig, &mut buf, tones4(main), tones4(accent)),
        PropForm::Sign => sign(
            &Rig::with_grid(a, 96),
            &mut buf,
            tones4(main),
            tones4(accent),
        ),
        PropForm::Ship => ship(
            &Rig::with_grid(a, 96),
            &mut buf,
            tones4(main),
            tones4(accent),
        ),
        PropForm::Lighthouse => lighthouse(
            &Rig::with_grid(a, 96),
            &mut buf,
            tones4(main),
            tones4(accent),
        ),
    }
    outline(&mut buf, ink, a.y);
    buf
}

fn barrel(rig: &Rig, buf: &mut PixelBuffer, body: [Rgba8; 4], trim: [Rgba8; 4]) {
    let [ink, dark, mid, light] = body;
    // Stave bulge, lit from the left and darkest on the right.
    let hull = [
        (-12, 4),
        (12, 4),
        (15, 14),
        (16, 26),
        (15, 38),
        (12, 48),
        (-12, 48),
        (-15, 38),
        (-16, 26),
        (-15, 14),
    ];
    rig.form(buf, &hull, [dark, mid, light], 3, 9);
    // Stave seams follow the bulge.
    for u in [-7, 0, 7] {
        rig.stroke(buf, (u * 4 / 5, 6), (u, 26), 1, dark);
        rig.stroke(buf, (u, 26), (u * 4 / 5, 48), 1, dark);
    }
    // Iron hoops: a lit left third, a dark lower edge.
    for (v, half) in [(10, 14), (20, 16), (35, 15), (44, 13)] {
        rig.form(
            buf,
            &rect_pts(-half, v, half, v + 3),
            [trim[0], trim[1], trim[2]],
            0,
            6,
        );
        rig.fill(buf, &rect_pts(-half + 3, v, -half + 8, v + 1), trim[2]);
    }
    // Open top seen slightly from above.
    rig.fill(buf, &ellipse_pts(0, 4, 13, 4), light);
    rig.fill(buf, &ellipse_pts(0, 4, 11, 3), dark);
    rig.fill(buf, &ellipse_pts(0, 5, 9, 2), ink);
}

/// Three-masted galleon, bow to the right. Grid 96, feet row = waterline.
fn ship(rig: &Rig, buf: &mut PixelBuffer, body: [Rgba8; 4], sail: [Rgba8; 4]) {
    let [ink, dark, mid, light] = body;
    // Bowsprit and masts behind the hull and sails.
    rig.stroke(buf, (44, 68), (76, 50), 2, dark);
    for (u, top) in [(-34, 22), (0, 4), (32, 16)] {
        rig.form(
            buf,
            &rect_pts(u - 1, top, u + 2, 74),
            [ink, dark, mid],
            1,
            1,
        );
    }
    // Rigging: thin lines from mastheads to the rails and the bowsprit.
    for (p, q) in [
        ((-34, 24), (-56, 60)),
        ((0, 8), (-34, 44)),
        ((0, 8), (32, 40)),
        ((32, 18), (74, 51)),
        ((32, 40), (60, 58)),
    ] {
        rig.stroke(buf, p, q, 1, dark);
    }
    // Square sails: (mast u, top v, half width at the yard, height). Lower edge bows upwards; sides belly out.
    for (u, v, half, tall) in [
        (-34, 28, 11, 12),
        (-34, 42, 14, 17),
        (0, 9, 11, 13),
        (0, 24, 15, 16),
        (0, 42, 19, 20),
        (32, 20, 10, 13),
        (32, 35, 14, 22),
    ] {
        let sheet = [
            (u - half, v),
            (u + half, v),
            (u + half + 3, v + tall / 2),
            (u + half + 1, v + tall),
            (u + half / 2, v + tall - 3),
            (u - half / 2, v + tall - 3),
            (u - half - 1, v + tall),
            (u - half + 2, v + tall / 2),
        ];
        rig.form(
            buf,
            &sheet,
            [sail[1], sail[2], sail[3]],
            half / 2,
            half * 2 / 3,
        );
        rig.fill(
            buf,
            &rect_pts(u - half - 2, v - 1, u + half + 2, v + 1),
            ink,
        );
    }
    // Jolly roger: ink flag, light skull and bones reduced to a blob over a bar.
    rig.fill(buf, &[(1, 0), (22, 1), (19, 5), (22, 10), (1, 9)], ink);
    rig.fill(buf, &rect_pts(8, 2, 13, 5), sail[3]);
    rig.fill(buf, &rect_pts(9, 6, 12, 8), sail[3]);
    // Hull: high stern castle on the left, low waist, raised bow.
    let hull = [
        (-62, 54),
        (-40, 56),
        (-38, 66),
        (22, 68),
        (26, 60),
        (50, 60),
        (56, 64),
        (50, 78),
        (40, 90),
        (30, 96),
        (-46, 96),
        (-54, 84),
    ];
    rig.form(buf, &hull, [ink, dark, mid], 2, 6);
    // Wales: long light strakes that follow the sheer.
    for (d, c) in [(0, light), (8, ink), (9, mid), (18, ink)] {
        rig.stroke(buf, (-58 + d / 4, 69 + d), (-20, 72 + d), 1, c);
        rig.stroke(buf, (-20, 72 + d), (20, 72 + d), 1, c);
        rig.stroke(buf, (20, 72 + d), (53 - d / 2, 66 + d), 1, c);
    }
    // Rails, gunports and lit stern windows.
    rig.stroke(buf, (-63, 54), (-39, 56), 2, light);
    rig.stroke(buf, (-38, 66), (22, 68), 2, light);
    rig.stroke(buf, (25, 60), (51, 60), 2, light);
    for u in [-28, -14, 0, 14, 28] {
        rig.fill(buf, &rect_pts(u - 3, 75, u + 3, 80), ink);
        rig.fill(buf, &rect_pts(u - 3, 75, u + 3, 76), mid);
    }
    for u in [-56, -49, -42] {
        rig.fill(buf, &rect_pts(u, 59, u + 4, 65), sail[3]);
        rig.fill(buf, &rect_pts(u, 64, u + 4, 65), sail[2]);
    }
}

/// Striped tower with a gallery and a lit lamp room. `lamp` ramp: entries 0 and 1 paint the bands, 2 and 3 the light.
fn lighthouse(rig: &Rig, buf: &mut PixelBuffer, body: [Rgba8; 4], lamp: [Rgba8; 4]) {
    let [ink, dark, mid, light] = body;
    // Rock the tower stands on.
    rig.form(
        buf,
        &[
            (-30, 96),
            (-26, 88),
            (-18, 86),
            (-12, 82),
            (12, 82),
            (17, 87),
            (25, 89),
            (31, 96),
        ],
        [ink, dark, mid],
        2,
        8,
    );
    // Tower half width at row v: 8 at the gallery (26), 13 at the rock (84).
    let half = |v: i64| 8 + (v - 26) * 5 / 58;
    let band = |v0: i64, v1: i64| {
        [
            (-half(v0), v0),
            (half(v0), v0),
            (half(v1), v1),
            (-half(v1), v1),
        ]
    };
    rig.form(buf, &band(26, 84), [dark, mid, light], 7, 6);
    for (v0, v1) in [(35, 45), (55, 65), (75, 84)] {
        rig.form(buf, &band(v0, v1), [lamp[0], lamp[1], lamp[1]], 0, 7);
    }
    // Door and two windows.
    rig.fill(buf, &[(-3, 84), (-3, 77), (0, 74), (3, 77), (3, 84)], ink);
    rig.fill(buf, &rect_pts(-1, 48, 2, 53), ink);
    rig.fill(buf, &rect_pts(-1, 67, 2, 72), ink);
    // Gallery, lamp room with bright glass and mullions, domed cap with a finial.
    rig.form(buf, &rect_pts(-12, 24, 12, 28), [ink, dark, mid], 1, 4);
    rig.fill(buf, &rect_pts(-7, 12, 7, 24), lamp[2]);
    rig.fill(buf, &rect_pts(-4, 13, 4, 23), lamp[3]);
    for u in [-7, 6] {
        rig.fill(buf, &rect_pts(u, 12, u + 1, 24), ink);
    }
    rig.form(
        buf,
        &[(-9, 12), (-7, 7), (-2, 3), (2, 3), (7, 7), (9, 12)],
        [lamp[0], lamp[1], lamp[1]],
        0,
        6,
    );
    rig.fill(buf, &rect_pts(-1, 0, 1, 4), ink);
}

/// Plank crate seen slightly from above: lid, boarded front, framed edges, one brace and corner nails. Grid 96.
fn crate_box(rig: &Rig, buf: &mut PixelBuffer, body: [Rgba8; 4]) {
    let [ink, dark, mid, light] = body;
    let board = [dark, mid, light];
    // Lid: a lit top face, narrower at the back.
    rig.form(
        buf,
        &[(-38, 0), (38, 0), (45, 16), (-45, 16)],
        [mid, light, light],
        0,
        0,
    );
    for u in [-15, 15] {
        rig.stroke(buf, (u * 6 / 7, 1), (u, 15), 2, mid);
    }
    // Front: upright planks with dark gaps.
    rig.fill(buf, &rect_pts(-45, 16, 45, 96), dark);
    for u in [-33, -16, 1, 18] {
        rig.form(buf, &rect_pts(u, 27, u + 15, 85), [dark, mid, mid], 0, 3);
    }
    // Brace with the shadow it throws on the planks.
    rig.fill(buf, &[(-33, 74), (20, 27), (33, 33), (-20, 85)], ink);
    rig.form(
        buf,
        &[
            (-33, 72),
            (18, 27),
            (33, 27),
            (33, 29),
            (-18, 85),
            (-33, 85),
        ],
        board,
        3,
        3,
    );
    // Frame boards, proud of the planks.
    for r in [
        rect_pts(-45, 27, -33, 85),
        rect_pts(33, 27, 45, 85),
        rect_pts(-45, 16, 45, 28),
        rect_pts(-45, 84, 45, 96),
    ] {
        rig.form(buf, &r, board, 3, 3);
    }
    rig.fill(buf, &rect_pts(-33, 28, 33, 31), ink);
    // Nail heads in the corners.
    for (u, v) in [(-41, 20), (37, 20), (-41, 88), (37, 88)] {
        rig.fill(buf, &rect_pts(u, v, u + 4, v + 4), ink);
    }
}

/// Ridge tent at three-quarter view: long side wall to the left, lit gable with a tied-back door to the right,
/// crossed poles and guy ropes. Grid 96.
fn tent(rig: &Rig, buf: &mut PixelBuffer, body: [Rgba8; 4], warm: [Rgba8; 4]) {
    let [ink, dark, mid, light] = body;
    // Guy ropes and pegs behind the cloth.
    for (p, q) in [((-34, 18), (-66, 94)), ((18, 9), (60, 94))] {
        rig.stroke(buf, p, q, 2, light);
        rig.stroke(buf, (q.0, 89), (q.0 + q.0.signum() * 3, 96), 4, ink);
    }
    // Side wall, sagging a little between the ridge ends.
    let side = [
        (-34, 18),
        (-10, 14),
        (18, 8),
        (-6, 96),
        (-54, 90),
        (-44, 52),
    ];
    rig.form(buf, &side, [ink, dark, mid], 3, 0);
    for (p, q) in [((-18, 19), (-37, 91)), ((0, 16), (-21, 93))] {
        rig.stroke(buf, p, q, 2, ink);
    }
    // Gable front.
    let gable = [(18, 8), (30, 40), (46, 96), (-8, 96), (6, 50)];
    rig.form(buf, &gable, [dark, mid, light], 3, 6);
    // Door: a lamp-lit interior with a bedroll on the floor, and both flaps drawn aside.
    rig.fill(buf, &[(18, 26), (34, 96), (2, 96)], warm[2]);
    rig.fill(buf, &ellipse_pts(19, 90, 12, 6), warm[0]);
    rig.fill(buf, &rect_pts(9, 84, 17, 89), warm[3]);
    rig.form(
        buf,
        &[(18, 26), (13, 56), (7, 72), (2, 96), (-6, 96), (7, 56)],
        [dark, mid, light],
        3,
        0,
    );
    rig.form(
        buf,
        &[(18, 26), (30, 54), (30, 72), (34, 96), (42, 96), (29, 52)],
        [ink, dark, mid],
        3,
        0,
    );
    // Ridge line and the poles poking out past it.
    rig.stroke(buf, (-34, 18), (-10, 14), 3, light);
    rig.stroke(buf, (-10, 14), (18, 8), 3, light);
    rig.stroke(buf, (13, 0), (21, 14), 3, ink);
    rig.stroke(buf, (23, 0), (15, 14), 3, ink);
}

/// Conifer: seven drooping tiers with sawtooth hems. Each tier's hem is dark, so the one below reads as shaded.
fn pine(rig: &Rig, buf: &mut PixelBuffer, body: [Rgba8; 4], bark: [Rgba8; 4]) {
    let [ink, dark, mid, light] = body;
    rig.form(
        buf,
        &rect_pts(-3, 82, 4, 96),
        [bark[0], bark[1], bark[2]],
        1,
        3,
    );
    // Bottom tier first; upper tiers overlap it. (top v, hem v, half width)
    for (i, (top, hem, half)) in [
        (56, 86, 32),
        (45, 74, 28),
        (35, 62, 24),
        (25, 50, 19),
        (16, 38, 14),
        (8, 26, 10),
        (0, 15, 6),
    ]
    .into_iter()
    .enumerate()
    {
        // Hem teeth, left to right; the outer tips droop and every tooth differs a little.
        let teeth = 6i64;
        let mut tier = vec![(0, top)];
        for k in 0..=teeth {
            let u: i64 = half - 2 * half * k / teeth;
            let sag = (u.abs() * 5 / half) + (k * 3 + i as i64) % 3;
            tier.push((u, hem - 3 + sag));
            if k < teeth {
                tier.push((u - half / teeth, hem - 6 + sag));
            }
        }
        let under = shift(&tier, 0, 2);
        rig.fill(buf, &under, ink);
        rig.form(buf, &tier, [dark, dark, mid], half / 4, 0);
        // Lit boughs on the left half: short strokes along the slope.
        for k in 1..4 {
            let (u, v) = (-half * k / 7, top + (hem - top) * (k + 1) / 5);
            rig.stroke(
                buf,
                (u, v),
                (u - half / 7, v + 4),
                2,
                if k == 3 { light } else { mid },
            );
        }
    }
}

/// Small sloop, bow to the right: planked hull with a rising sheer, boomed mainsail, jib and pennant. Grid 96.
fn boat(rig: &Rig, buf: &mut PixelBuffer, body: [Rgba8; 4], sail: [Rgba8; 4]) {
    let [ink, dark, mid, light] = body;
    let cloth = [sail[1], sail[2], sail[3]];
    // Mast and pennant.
    rig.fill(buf, &rect_pts(-2, 0, 2, 74), dark);
    rig.fill(buf, &[(-2, 0), (-22, 4), (-14, 6), (-20, 11), (-2, 9)], ink);
    // Mainsail aft of the mast and jib ahead of it, both filled by wind from astern.
    let main = [
        (-3, 8),
        (-13, 17),
        (-28, 35),
        (-37, 50),
        (-42, 63),
        (-22, 59),
        (-3, 61),
    ];
    rig.form(buf, &main, cloth, 4, 8);
    let jib = [
        (4, 8),
        (20, 21),
        (32, 37),
        (41, 54),
        (50, 63),
        (26, 59),
        (6, 61),
    ];
    rig.form(buf, &jib, cloth, 4, 12);
    // Sail seams.
    for (p, q) in [
        ((-20, 27), (-3, 29)),
        ((-33, 45), (-3, 45)),
        ((5, 27), (25, 28)),
        ((5, 45), (36, 46)),
    ] {
        rig.stroke(buf, p, q, 2, sail[1]);
    }
    // Forestay to the bow and the boom.
    rig.stroke(buf, (1, 3), (60, 64), 2, ink);
    rig.stroke(buf, (-45, 65), (1, 65), 4, dark);
    // Hull, with a transom at the stern and a raked stem.
    let hull = [
        (-52, 67),
        (-24, 73),
        (6, 75),
        (34, 71),
        (64, 61),
        (54, 79),
        (40, 92),
        (28, 96),
        (-32, 96),
        (-44, 91),
        (-50, 80),
    ];
    rig.form(buf, &hull, [dark, mid, mid], 0, 7);
    // Plank seams follow the sheer; the rail on top catches the light.
    for (a, b, c) in [
        ((-49, 77), (4, 83), (55, 74)),
        ((-45, 86), (4, 90), (44, 85)),
    ] {
        rig.stroke(buf, a, b, 2, ink);
        rig.stroke(buf, b, c, 2, ink);
    }
    rig.stroke(buf, (-52, 68), (-24, 74), 4, light);
    rig.stroke(buf, (-24, 74), (6, 76), 4, light);
    rig.stroke(buf, (6, 76), (34, 72), 4, light);
    rig.stroke(buf, (34, 72), (63, 62), 4, light);
}

fn campfire(rig: &Rig, buf: &mut PixelBuffer, body: [Rgba8; 4], fire: [Rgba8; 4]) {
    // Leaning tongues of flame, each colour smaller and lower than the last.
    rig.fill(
        buf,
        &[
            (-14, 42),
            (-15, 31),
            (-11, 20),
            (-9, 27),
            (-5, 14),
            (1, 0),
            (2, 11),
            (7, 18),
            (9, 12),
            (13, 24),
            (14, 34),
            (11, 43),
        ],
        fire[1],
    );
    rig.fill(
        buf,
        &[
            (-10, 43),
            (-10, 33),
            (-7, 27),
            (-5, 31),
            (-1, 14),
            (3, 24),
            (6, 27),
            (8, 23),
            (9, 34),
            (7, 43),
        ],
        fire[2],
    );
    rig.fill(
        buf,
        &[(-5, 43), (-5, 36), (-1, 27), (2, 34), (4, 36), (4, 43)],
        fire[3],
    );
    // Crossed logs with a lit upper edge, in front of the flames.
    let log = [body[0], body[1], body[3]];
    rig.form(buf, &[(-22, 38), (20, 44), (20, 48), (-22, 43)], log, 1, 1);
    rig.form(buf, &[(22, 38), (-20, 44), (-20, 48), (22, 43)], log, 1, 1);
}

/// Wooden signpost: an arrow board pointing right over a shorter one pointing left, with grain, lettering,
/// nails and stones at the foot. Grid 96.
fn sign(rig: &Rig, buf: &mut PixelBuffer, body: [Rgba8; 4], paint: [Rgba8; 4]) {
    let [ink, dark, mid, light] = body;
    // Post: lit left face, shaded right face, pointed cap.
    rig.fill(buf, &[(-6, 6), (0, 0), (6, 6), (6, 96), (-6, 96)], dark);
    rig.fill(buf, &[(-6, 6), (0, 0), (0, 96), (-6, 96)], mid);
    let upper = [
        (-32, 10),
        (24, 10),
        (40, 26),
        (24, 42),
        (-32, 42),
        (-28, 26),
    ];
    let lower = [(-38, 58), (-24, 46), (24, 46), (24, 70), (-24, 70)];
    for pts in [&upper[..], &lower[..]] {
        rig.fill(buf, &shift(pts, 0, 3), ink);
        rig.form(buf, pts, [dark, mid, light], 3, 4);
    }
    // Grain.
    for (p, q) in [
        ((12, 31), (28, 31)),
        ((-26, 38), (-8, 38)),
        ((-24, 64), (-6, 64)),
    ] {
        rig.stroke(buf, p, q, 2, dark);
    }
    // Painted lettering: two words above, one below.
    for (u0, u1, v) in [(-22, -4, 19), (4, 22, 19), (-22, 8, 30), (-20, 14, 55)] {
        rig.fill(buf, &rect_pts(u0, v, u1, v + 4), paint[3]);
    }
    for (u, v) in [(-2, 12), (-2, 36), (-2, 62)] {
        rig.fill(buf, &rect_pts(u, v, u + 4, v + 4), ink);
    }
    // Stones holding the post.
    let stone = tones(&body);
    rig.part(buf, &[(-20, 96), (-16, 88), (-7, 86), (-2, 96)], stone);
    rig.part(buf, &[(0, 96), (5, 89), (14, 90), (19, 96)], stone);
}
