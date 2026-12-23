//! Barrel, crate, tent, pine, boat, campfire and sign. `main` is the main material ramp, `accent` the second ramp.

use super::prims::{Anchor, Rig, outline, rect_pts, shade, tones};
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
    let body = tones(main);
    let trim = tones(accent);
    let ink = shade(main, 0, 1);
    match form {
        PropForm::Barrel => barrel(&rig, &mut buf, body, trim, ink),
        PropForm::Crate => crate_box(&rig, &mut buf, body),
        PropForm::Tent => tent(&rig, &mut buf, body, trim),
        PropForm::Pine => pine(&rig, &mut buf, body, trim),
        PropForm::Boat => boat(&rig, &mut buf, body, trim),
        PropForm::Campfire => campfire(&rig, &mut buf, body, trim),
        PropForm::Sign => sign(&rig, &mut buf, body, trim),
    }
    outline(&mut buf, ink, a.y);
    buf
}

fn barrel(rig: &Rig, buf: &mut PixelBuffer, body: [Rgba8; 3], trim: [Rgba8; 3], ink: Rgba8) {
    // Stave bulge: the outline widens in the middle.
    rig.part(
        buf,
        &[
            (-12, 4),
            (12, 4),
            (15, 16),
            (15, 34),
            (12, 48),
            (-12, 48),
            (-15, 34),
            (-15, 16),
        ],
        body,
    );
    // Two iron hoops sitting inside the bulge.
    rig.fill(buf, &rect_pts(-13, 9, 13, 12), trim[1]);
    rig.fill(buf, &rect_pts(-14, 27, 14, 30), trim[1]);
    // Lid.
    rig.part(
        buf,
        &[(-12, 4), (-8, 1), (8, 1), (12, 4), (8, 6), (-8, 6)],
        body,
    );
    rig.fill(buf, &rect_pts(-2, 2, 2, 5), ink);
}

fn crate_box(rig: &Rig, buf: &mut PixelBuffer, body: [Rgba8; 3]) {
    // Full-height box, v 1..48, u -23..23.
    rig.part(buf, &rect_pts(-23, 1, 23, 48), body);
    // Dark corner frame: top, bottom and both sides, 3 to 4 units thick.
    rig.fill(buf, &rect_pts(-23, 1, 23, 4), body[0]);
    rig.fill(buf, &rect_pts(-23, 45, 23, 48), body[0]);
    rig.fill(buf, &rect_pts(-23, 1, -20, 48), body[0]);
    rig.fill(buf, &rect_pts(20, 1, 23, 48), body[0]);
    // Horizontal planks: dark seams at v 14, 27 and 36, each 1 unit thick, across the inner face.
    rig.fill(buf, &rect_pts(-20, 13, 20, 14), body[0]);
    rig.fill(buf, &rect_pts(-20, 26, 20, 27), body[0]);
    rig.fill(buf, &rect_pts(-20, 35, 20, 36), body[0]);
    // One diagonal brace from the top-left inner corner to the bottom-right inner corner.
    // Its edges are parallel, so its horizontal width is a constant 3 units and it meets the frame at both ends.
    rig.fill(buf, &[(-20, 4), (-17, 4), (20, 45), (17, 45)], body[0]);
}

fn tent(rig: &Rig, buf: &mut PixelBuffer, body: [Rgba8; 3], trim: [Rgba8; 3]) {
    rig.part(buf, &[(-24, 48), (0, 0), (24, 48)], body);
    // Dark door opening.
    rig.fill(buf, &[(-6, 48), (0, 22), (6, 48)], body[0]);
    // Pennant at the apex.
    rig.fill(buf, &[(0, 0), (9, 2), (0, 4)], trim[1]);
}

fn pine(rig: &Rig, buf: &mut PixelBuffer, body: [Rgba8; 3], trim: [Rgba8; 3]) {
    // Trunk uses the accent ramp (bark).
    rig.fill(buf, &rect_pts(-2, 40, 2, 48), trim[0]);
    // Three stepped tiers, each wider and lower than the one above.
    rig.part(buf, &[(0, 1), (14, 22), (-14, 22)], body);
    rig.part(buf, &[(0, 12), (18, 32), (-18, 32)], body);
    rig.part(buf, &[(0, 22), (22, 42), (-22, 42)], body);
}

fn boat(rig: &Rig, buf: &mut PixelBuffer, body: [Rgba8; 3], trim: [Rgba8; 3]) {
    // Mast, then sail, then hull over the mast foot.
    rig.fill(buf, &rect_pts(-1, 0, 1, 34), body[0]);
    rig.part(buf, &[(2, 3), (2, 30), (17, 30)], trim);
    rig.part(buf, &[(-2, 6), (-2, 30), (-15, 30)], trim);
    rig.part(buf, &[(-24, 34), (24, 34), (18, 48), (-16, 48)], body);
    rig.fill(buf, &rect_pts(-24, 33, 24, 36), body[0]);
}

fn campfire(rig: &Rig, buf: &mut PixelBuffer, body: [Rgba8; 3], trim: [Rgba8; 3]) {
    // Two crossed logs.
    rig.part(buf, &[(-18, 40), (18, 46), (18, 48), (-18, 42)], body);
    rig.part(buf, &[(18, 40), (-18, 46), (-18, 48), (18, 42)], body);
    // Three-layer flame: outer, middle, core.
    rig.fill(
        buf,
        &[
            (-10, 44),
            (-6, 22),
            (-2, 10),
            (0, 0),
            (3, 14),
            (6, 24),
            (10, 44),
        ],
        trim[0],
    );
    rig.fill(
        buf,
        &[(-6, 44), (-3, 26), (0, 16), (2, 24), (5, 44)],
        trim[1],
    );
    rig.fill(
        buf,
        &[(-3, 44), (-1, 32), (0, 28), (1, 34), (2, 44)],
        trim[2],
    );
}

fn sign(rig: &Rig, buf: &mut PixelBuffer, body: [Rgba8; 3], trim: [Rgba8; 3]) {
    // Post from the board's foot to the ground, board from v 1, and two lettering bars.
    rig.fill(buf, &rect_pts(-1, 19, 1, 48), body[0]);
    rig.part(buf, &rect_pts(-14, 1, 14, 19), body);
    rig.fill(buf, &rect_pts(-10, 6, 10, 8), trim[2]);
    rig.fill(buf, &rect_pts(-8, 12, 6, 14), trim[2]);
}
