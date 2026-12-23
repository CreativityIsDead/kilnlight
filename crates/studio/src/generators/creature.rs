//! Wolf, cat and perched parrot. `main` is the fur or plumage ramp, `accent` the eyes, beak and paws.

use super::prims::{Anchor, Rig, ellipse_pts, outline, rect_pts, shade, tones};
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
    let fur = tones(main);
    let acc = tones(accent);
    let ink = shade(main, 0, 1);
    let big = a.h >= 32;
    match form {
        CreatureForm::Wolf => wolf(&rig, &mut buf, fur, acc, ink, big),
        CreatureForm::Cat => cat(&rig, &mut buf, fur, acc, ink, big),
        CreatureForm::Bird => bird(&rig, &mut buf, fur, acc, ink, big),
    }
    outline(&mut buf, ink, a.y);
    buf
}

fn wolf(rig: &Rig, buf: &mut PixelBuffer, fur: [Rgba8; 3], acc: [Rgba8; 3], ink: Rgba8, big: bool) {
    // Far legs first, in the dark tone, so the near legs and body overlap them.
    rig.fill(
        buf,
        &[
            (-14, 26),
            (-6, 26),
            (-8, 36),
            (-7, 48),
            (-11, 48),
            (-12, 37),
        ],
        fur[0],
    );
    rig.fill(buf, &rect_pts(16, 28, 19, 48), fur[0]);
    // Tail hangs down and back from the rump.
    rig.part(
        buf,
        &[
            (-18, 15),
            (-24, 18),
            (-29, 32),
            (-26, 35),
            (-22, 28),
            (-17, 23),
        ],
        fur,
    );
    // Near hind leg and near front leg in the mid tone, with dark paws.
    rig.fill(
        buf,
        &[
            (-20, 24),
            (-10, 24),
            (-13, 36),
            (-12, 48),
            (-16, 48),
            (-18, 37),
        ],
        fur[1],
    );
    rig.fill(buf, &rect_pts(-16, 46, -11, 48), ink);
    rig.fill(buf, &rect_pts(9, 26, 13, 48), fur[1]);
    rig.fill(buf, &rect_pts(9, 46, 13, 48), ink);
    // Deep body with a heavy chest at the front.
    rig.part(
        buf,
        &[
            (-20, 14),
            (-6, 13),
            (10, 11),
            (20, 9),
            (24, 20),
            (18, 32),
            (4, 28),
            (-10, 27),
            (-20, 30),
        ],
        fur,
    );
    // Broad head on a short neck, blocky muzzle, dark nose at the tip.
    rig.part(
        buf,
        &[
            (18, 6),
            (28, 5),
            (34, 9),
            (44, 13),
            (44, 17),
            (33, 19),
            (22, 20),
        ],
        fur,
    );
    rig.fill(buf, &rect_pts(42, 14, 44, 17), ink);
    if big {
        rig.fill(buf, &rect_pts(29, 9, 31, 11), acc[2]);
    }
    // Short ears.
    rig.fill(buf, &[(19, 8), (21, 1), (25, 6)], fur[1]);
    rig.fill(buf, &[(25, 6), (28, 1), (30, 7)], fur[1]);
}

fn cat(rig: &Rig, buf: &mut PixelBuffer, fur: [Rgba8; 3], acc: [Rgba8; 3], ink: Rgba8, big: bool) {
    // Tail grows out of the base of the body at the lower right and curls up on the right side.
    // Its root sits inside the body outline, so the two parts overlap and read as one animal.
    rig.part(
        buf,
        &[
            (3, 40),
            (9, 42),
            (14, 42),
            (17, 38),
            (18, 30),
            (16, 24),
            (13, 25),
            (14, 31),
            (13, 36),
            (9, 37),
            (4, 36),
        ],
        fur,
    );
    // Front legs under the body, body, and a tall round head.
    rig.fill(buf, &rect_pts(-5, 36, -1, 48), ink);
    rig.fill(buf, &rect_pts(1, 36, 5, 48), ink);
    rig.part(buf, &ellipse_pts(0, 30, 10, 14), fur);
    rig.part(buf, &ellipse_pts(0, 9, 8, 7), fur);
    // Triangular ears.
    rig.fill(buf, &[(-7, 5), (-5, 0), (-1, 3)], fur[1]);
    rig.fill(buf, &[(1, 3), (5, 0), (7, 5)], fur[1]);
    if big {
        rig.fill(buf, &rect_pts(-4, 8, -2, 10), acc[2]);
        rig.fill(buf, &rect_pts(2, 8, 4, 10), acc[2]);
    }
}

fn bird(rig: &Rig, buf: &mut PixelBuffer, fur: [Rgba8; 3], acc: [Rgba8; 3], ink: Rgba8, big: bool) {
    // Long tail streams down and behind to the bottom row. Legs are short stubs on the perch row (v 42..48).
    rig.fill(
        buf,
        &[(-4, 34), (-9, 42), (-13, 48), (-8, 48), (0, 38)],
        fur[0],
    );
    rig.fill(buf, &rect_pts(-3, 42, -1, 48), acc[0]);
    rig.fill(buf, &rect_pts(1, 42, 3, 48), acc[0]);
    // Upright body (radius 9 by 15, v 13..43). Short neck, then a larger round head (radius 9, top at v = 0).
    rig.part(buf, &ellipse_pts(0, 28, 9, 15), fur);
    rig.part(buf, &ellipse_pts(3, 9, 9, 9), fur);
    // Wing in a contrasting light tone, folded along the side of the body.
    rig.fill(
        buf,
        &[(-8, 18), (1, 19), (1, 36), (-6, 40), (-8, 30)],
        fur[2],
    );
    // Hooked beak: a broad base that curves down to a tip below the beak line.
    rig.part(
        buf,
        &[(10, 5), (18, 7), (21, 12), (19, 17), (16, 13), (11, 12)],
        acc,
    );
    if big {
        rig.fill(buf, &rect_pts(5, 6, 7, 8), ink);
    }
}
