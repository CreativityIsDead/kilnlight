//! Wolf, cat and perched parrot. `main` is the fur or plumage ramp, `accent` the eyes, beak and paws.

use super::prims::{Anchor, Rig, ellipse_pts, outline, rect_pts, shade, tones4};
use crate::blueprint::CreatureForm;
use kilnlight_core::color::Rgba8;
use kilnlight_core::pixels::PixelBuffer;

/// Draws one creature on a `w` x `h` canvas.
pub fn draw(
    w: u32,
    h: u32,
    main: &[Rgba8],
    accent: &[Rgba8],
    a: &Anchor,
    form: CreatureForm,
) -> PixelBuffer {
    let mut buf = PixelBuffer::new(w, h).expect("canvas size");
    let rig = Rig::new(a);
    let ink = shade(main, 0, 1);
    let big = a.h >= 32;
    match form {
        CreatureForm::Wolf => wolf(
            &Rig::with_grid(a, 96),
            &mut buf,
            tones4(main),
            tones4(accent)[2],
            big,
        ),
        CreatureForm::Cat => cat(
            &Rig::with_grid(a, 96),
            &mut buf,
            tones4(main),
            tones4(accent)[2],
            big,
        ),
        CreatureForm::Bird => bird(&rig, &mut buf, tones4(main), tones4(accent), ink, a.h >= 24),
    }
    outline(&mut buf, ink, a.y);
    buf
}

/// Wolf in profile facing right, head carried low in front of the withers. Grid 96.
fn wolf(rig: &Rig, buf: &mut PixelBuffer, fur: [Rgba8; 4], eye: Rgba8, big: bool) {
    let [ink, dark, mid, light] = fur;
    // Far legs in the darkest tone, so the near legs and body stand in front of them.
    rig.fill(
        buf,
        &[
            (-20, 46),
            (-8, 46),
            (-15, 70),
            (-9, 79),
            (-10, 91),
            (-4, 93),
            (-4, 96),
            (-16, 96),
            (-17, 80),
            (-25, 70),
        ],
        ink,
    );
    rig.fill(
        buf,
        &[
            (30, 46),
            (39, 46),
            (37, 72),
            (40, 90),
            (46, 93),
            (46, 96),
            (34, 96),
            (31, 76),
        ],
        ink,
    );
    // Bushy tail, hanging from the rump with a ragged two-point tip. Drawn before the body to hide its root.
    rig.form(
        buf,
        &[
            (-30, 23),
            (-42, 26),
            (-51, 37),
            (-57, 52),
            (-60, 68),
            (-58, 82),
            (-53, 73),
            (-49, 79),
            (-44, 66),
            (-41, 50),
            (-34, 40),
            (-26, 36),
        ],
        [ink, dark, mid],
        3,
        6,
    );
    // Trunk: back rising to high withers, deep chest, tucked belly.
    rig.form(
        buf,
        &[
            (-36, 28),
            (-28, 22),
            (-10, 22),
            (6, 17),
            (18, 9),
            (28, 8),
            (40, 24),
            (43, 44),
            (38, 57),
            (28, 63),
            (16, 60),
            (2, 49),
            (-12, 44),
            (-26, 49),
            (-37, 42),
        ],
        [ink, dark, mid],
        3,
        5,
    );
    // Near hind leg: full thigh, stifle forward, hock back, narrow shank, small paw.
    rig.form(
        buf,
        &[
            (-34, 34),
            (-23, 30),
            (-14, 42),
            (-16, 55),
            (-24, 65),
            (-31, 75),
            (-29, 90),
            (-22, 92),
            (-22, 96),
            (-36, 96),
            (-36, 80),
            (-41, 72),
            (-35, 62),
            (-38, 48),
        ],
        [ink, dark, dark],
        0,
        4,
    );
    rig.stroke(buf, (-39, 72), (-34, 91), 3, mid);
    // Near front leg.
    rig.form(
        buf,
        &[
            (19, 42),
            (33, 42),
            (31, 56),
            (27, 68),
            (27, 89),
            (33, 92),
            (33, 96),
            (20, 96),
            (19, 72),
            (16, 56),
        ],
        [ink, dark, dark],
        0,
        3,
    );
    rig.stroke(buf, (20, 64), (21, 92), 3, mid);
    // Far ear behind the skull.
    rig.fill(buf, &[(49, 24), (58, 7), (59, 30)], ink);
    // Skull and a long muzzle that tapers to the nose, held below the line of the withers.
    rig.form(
        buf,
        &[
            (32, 25),
            (42, 19),
            (52, 21),
            (59, 30),
            (74, 39),
            (76, 43),
            (73, 47),
            (58, 48),
            (48, 52),
            (38, 46),
        ],
        [ink, dark, mid],
        3,
        3,
    );
    // Pale lower jaw and cheek.
    rig.fill(
        buf,
        &[(46, 41), (60, 43), (74, 44), (72, 47), (57, 48), (47, 52)],
        light,
    );
    // Neck ruff: a jagged collar of long fur from behind the ear down over the chest.
    rig.form(
        buf,
        &[
            (31, 18),
            (37, 28),
            (44, 46),
            (39, 46),
            (43, 59),
            (36, 54),
            (34, 66),
            (30, 54),
            (24, 56),
            (27, 44),
            (21, 40),
            (27, 33),
        ],
        [dark, mid, mid],
        0,
        4,
    );
    // Near ear, upright and pointed.
    rig.form(buf, &[(34, 26), (39, 0), (50, 22)], [ink, dark, mid], 3, 0);
    rig.fill(buf, &[(39, 21), (40, 8), (46, 21)], ink);
    rig.fill(buf, &[(71, 38), (77, 42), (75, 45), (71, 44)], ink);
    if big {
        rig.fill(buf, &[(49, 30), (56, 33), (55, 36), (49, 35)], ink);
        rig.fill(buf, &rect_pts(51, 31, 55, 35), eye);
    }
}

/// Sitting cat: body turned to the right, face to the viewer, tail swept out behind and curled up. Grid 96.
fn cat(rig: &Rig, buf: &mut PixelBuffer, fur: [Rgba8; 4], eye: Rgba8, big: bool) {
    let [ink, dark, mid, light] = fur;
    // Tail: leaves the rump along the ground, sweeps out and rises free of the body, tip hooked.
    let tail = [
        (-14, 82),
        (-28, 83),
        (-35, 77),
        (-36, 68),
        (-31, 58),
        (-26, 48),
        (-27, 38),
        (-34, 32),
        (-43, 35),
        (-45, 43),
        (-39, 45),
        (-37, 41),
        (-35, 46),
        (-40, 56),
        (-47, 66),
        (-47, 80),
        (-41, 90),
        (-30, 96),
        (-12, 96),
    ];
    rig.form(buf, &tail, [ink, dark, mid], 3, 4);
    // Rings across the tail.
    for (p, q) in [((-35, 50), (-27, 54)), ((-48, 72), (-35, 72))] {
        rig.stroke(buf, p, q, 3, ink);
    }
    // Upright chest and a wide round haunch: narrow shoulders over broad hips.
    rig.form(
        buf,
        &[
            (-6, 36),
            (16, 38),
            (21, 52),
            (19, 70),
            (18, 92),
            (-4, 96),
            (-22, 96),
            (-25, 84),
            (-23, 70),
            (-16, 56),
        ],
        [ink, dark, mid],
        3,
        4,
    );
    rig.form(
        buf,
        &[
            (-20, 72),
            (-12, 62),
            (0, 62),
            (7, 72),
            (8, 86),
            (4, 90),
            (14, 92),
            (14, 96),
            (-20, 96),
            (-26, 86),
        ],
        [ink, dark, mid],
        3,
        3,
    );
    // Chest bib.
    rig.fill(
        buf,
        &[
            (2, 40),
            (18, 40),
            (17, 50),
            (14, 48),
            (12, 60),
            (8, 50),
            (5, 53),
        ],
        light,
    );
    // Two straight front legs with a shadowed gap between them; the far one stands a little to the right.
    rig.fill(buf, &rect_pts(12, 60, 18, 96), ink);
    rig.form(
        buf,
        &[(18, 56), (24, 56), (23, 90), (28, 92), (28, 96), (18, 96)],
        [ink, dark, dark],
        0,
        2,
    );
    rig.form(
        buf,
        &[
            (3, 62),
            (13, 58),
            (12, 89),
            (15, 91),
            (15, 96),
            (2, 96),
            (4, 90),
        ],
        [ink, dark, mid],
        3,
        2,
    );
    rig.fill(buf, &[(4, 92), (14, 92), (14, 96), (3, 96)], light);
    rig.fill(buf, &[(19, 92), (27, 92), (27, 96), (19, 96)], mid);
    // Ears, then a broad face with cheek points.
    rig.form(buf, &[(-13, 22), (-12, 0), (3, 12)], [ink, dark, mid], 3, 0);
    rig.form(buf, &[(11, 12), (25, 0), (27, 22)], [ink, dark, mid], 3, 0);
    rig.fill(buf, &[(-8, 16), (-8, 7), (-1, 13)], ink);
    rig.fill(buf, &[(15, 13), (21, 7), (22, 17)], ink);
    rig.form(
        buf,
        &[
            (-10, 14),
            (0, 9),
            (13, 9),
            (24, 14),
            (28, 26),
            (32, 33),
            (24, 35),
            (16, 41),
            (-1, 41),
            (-9, 35),
            (-18, 33),
            (-13, 26),
        ],
        [ink, dark, mid],
        3,
        3,
    );
    // Forehead stripes, muzzle patch, nose, then eyes with slit pupils.
    for u in [1, 7, 13] {
        rig.stroke(buf, (u, 11), (u, 17), 2, ink);
    }
    rig.fill(buf, &ellipse_pts(7, 33, 10, 7), light);
    rig.fill(buf, &[(4, 29), (11, 29), (7, 33)], ink);
    rig.stroke(buf, (7, 32), (7, 35), 2, ink);
    if big {
        for u in [-3, 17] {
            rig.fill(buf, &ellipse_pts(u, 24, 5, 4), eye);
            rig.fill(buf, &rect_pts(u - 1, 21, u + 1, 27), ink);
        }
    }
}

/// Perched parrot facing right: tail behind the perch, barrel chest, folded wing with coloured flight feathers.
fn bird(rig: &Rig, buf: &mut PixelBuffer, fur: [Rgba8; 4], acc: [Rgba8; 4], ink: Rgba8, big: bool) {
    // Tail: long feathers down to the bottom row, one accent feather on top.
    rig.fill(
        buf,
        &[(-5, 32), (-11, 42), (-14, 48), (-8, 48), (0, 38)],
        fur[0],
    );
    rig.fill(buf, &[(-6, 34), (-12, 45), (-9, 46), (-2, 37)], acc[1]);
    rig.fill(buf, &rect_pts(-3, 42, -1, 48), acc[1]);
    rig.fill(buf, &rect_pts(2, 42, 4, 48), acc[1]);
    // Chest leans forward; head overlaps it.
    rig.form(
        buf,
        &[
            (-6, 14),
            (6, 12),
            (11, 20),
            (11, 30),
            (7, 39),
            (1, 43),
            (-5, 40),
            (-9, 30),
            (-9, 20),
        ],
        [fur[1], fur[2], fur[3]],
        1,
        4,
    );
    rig.form(
        buf,
        &ellipse_pts(3, 9, 9, 9),
        [fur[1], fur[2], fur[3]],
        2,
        5,
    );
    // Folded wing: shoulder in the dark tone, then two rows of flight feathers.
    rig.form(
        buf,
        &[
            (-8, 17),
            (-2, 15),
            (3, 20),
            (3, 29),
            (-3, 39),
            (-11, 43),
            (-10, 28),
        ],
        [fur[0], fur[1], fur[2]],
        2,
        2,
    );
    rig.fill(buf, &[(-10, 29), (2, 27), (2, 30), (-10, 34)], acc[2]);
    rig.fill(buf, &[(-10, 34), (0, 31), (-2, 36), (-11, 40)], acc[1]);
    // Pale cheek, eye, hooked beak.
    rig.fill(buf, &ellipse_pts(7, 9, 4, 4), acc[3]);
    if big {
        rig.fill(buf, &rect_pts(6, 7, 8, 9), ink);
    }
    rig.form(
        buf,
        &[(10, 4), (16, 5), (19, 9), (18, 15), (15, 12), (10, 12)],
        [acc[0], acc[1], acc[2]],
        2,
        0,
    );
}
