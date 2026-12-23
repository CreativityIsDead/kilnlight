use kilnlight_core::color::Rgba8;
use kilnlight_core::pixels::PixelBuffer;
use kilnlight_io::png::encode_png;
use kilnlight_lint::lint::lint;
use kilnlight_lint::report::CheckId;
use kilnlight_studio::blueprint::{CreatureForm, Headwear, Held, Pose, PropForm};
use kilnlight_studio::generators::prims::Anchor;
use kilnlight_studio::generators::{creature, figure, props_scene};
use std::fs;
use std::path::PathBuf;

const CANVAS: u32 = 96;
const ANCHOR_X: u32 = 48;
const ANCHOR_Y: u32 = 90;

#[derive(Clone, Copy, Debug)]
enum Kind {
    Fig(Pose, Headwear, Held),
    Creature(CreatureForm),
    Prop(PropForm),
}

fn all_kinds() -> Vec<Kind> {
    vec![
        Kind::Fig(Pose::Stand, Headwear::None, Held::None),
        Kind::Fig(Pose::Walk, Headwear::None, Held::None),
        Kind::Fig(Pose::Sit, Headwear::None, Held::None),
        Kind::Fig(Pose::Stand, Headwear::Hood, Held::None),
        Kind::Fig(Pose::Stand, Headwear::Tricorn, Held::None),
        Kind::Fig(Pose::Stand, Headwear::CookCap, Held::Ladle),
        Kind::Fig(Pose::Stand, Headwear::None, Held::Umbrella),
        Kind::Fig(Pose::Walk, Headwear::Hood, Held::Lantern),
        Kind::Creature(CreatureForm::Wolf),
        Kind::Creature(CreatureForm::Cat),
        Kind::Creature(CreatureForm::Bird),
        Kind::Prop(PropForm::Barrel),
        Kind::Prop(PropForm::Crate),
        Kind::Prop(PropForm::Tent),
        Kind::Prop(PropForm::Pine),
        Kind::Prop(PropForm::Boat),
        Kind::Prop(PropForm::Campfire),
        Kind::Prop(PropForm::Sign),
    ]
}

fn main_ramp() -> Vec<Rgba8> {
    ["#1a1a2a", "#3a4a6a", "#6a8ab0", "#b0c8e0"]
        .iter()
        .map(|h| Rgba8::parse_hex(h).unwrap())
        .collect()
}

fn accent_ramp() -> Vec<Rgba8> {
    ["#4a1a10", "#8a3020", "#d07040", "#f0c080"]
        .iter()
        .map(|h| Rgba8::parse_hex(h).unwrap())
        .collect()
}

fn render(kind: Kind, h: u16, flip: bool) -> PixelBuffer {
    let a = Anchor {
        x: ANCHOR_X,
        y: ANCHOR_Y,
        h,
        flip,
    };
    let (main, accent) = (main_ramp(), accent_ramp());
    match kind {
        Kind::Fig(p, hw, hd) => figure::draw(CANVAS, CANVAS, &main, &accent, &a, p, hw, hd),
        Kind::Creature(f) => creature::draw(CANVAS, CANVAS, &main, &accent, &a, f),
        Kind::Prop(f) => props_scene::draw(CANVAS, CANVAS, &main, &accent, &a, f),
    }
}

fn opaque_rows(buf: &PixelBuffer) -> Option<(u32, u32)> {
    let mut rows = (u32::MAX, 0u32);
    let mut any = false;
    for y in 0..buf.height() {
        for x in 0..buf.width() {
            if buf.get(x, y).is_some_and(|p| p.a != 0) {
                any = true;
                rows = (rows.0.min(y), rows.1.max(y));
            }
        }
    }
    any.then_some(rows)
}

#[test]
fn every_variant_is_deterministic() {
    for kind in all_kinds() {
        assert_eq!(render(kind, 40, false), render(kind, 40, false), "{kind:?}");
    }
}

#[test]
fn only_ramp_colours_are_used() {
    let allowed: Vec<Rgba8> = main_ramp().into_iter().chain(accent_ramp()).collect();
    for kind in all_kinds() {
        let buf = render(kind, 40, false);
        for y in 0..CANVAS {
            for x in 0..CANVAS {
                let p = buf.get(x, y).unwrap();
                if p.a != 0 {
                    assert!(
                        allowed.contains(&Rgba8 { a: 255, ..p }),
                        "{kind:?} colour {p:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn feet_sit_on_the_anchor_row_and_height_matches() {
    for kind in all_kinds() {
        for h in [24u16, 32, 48, 64] {
            let buf = render(kind, h, false);
            let (top, bottom) =
                opaque_rows(&buf).unwrap_or_else(|| panic!("{kind:?} h={h} is empty"));
            assert_eq!(bottom, ANCHOR_Y, "{kind:?} h={h} lowest row");
            let oh = bottom - top + 1;
            assert!(
                oh + 2 >= u32::from(h) && oh <= u32::from(h) + 2,
                "{kind:?} h={h} opaque height {oh}"
            );
        }
    }
}

#[test]
fn no_stray_pixels_at_small_sizes() {
    for kind in all_kinds() {
        for h in [24u16, 32] {
            let buf = render(kind, h, false);
            let report = lint(&buf, CANVAS, None).unwrap();
            let stray = report
                .checks
                .iter()
                .find(|c| c.id == CheckId::StrayPixel)
                .unwrap();
            assert_eq!(stray.measured, 0, "{kind:?} h={h} stray pixels");
        }
    }
}

#[test]
fn flip_mirrors_the_render() {
    // The mirror axis is the centre of the anchor column, so pixel column x maps to CANVAS - x.
    // Exact ties on span boundaries can differ, so allow 2% of the opaque pixels to disagree.
    for kind in all_kinds() {
        let plain = render(kind, 40, false);
        let flipped = render(kind, 40, true);
        let (mut bad, mut total) = (0u64, 0u64);
        for y in 0..CANVAS {
            for x in 1..CANVAS {
                let a = plain.get(x, y).is_some_and(|p| p.a != 0);
                let b = flipped.get(CANVAS - x, y).is_some_and(|p| p.a != 0);
                if a {
                    total += 1;
                }
                if a != b {
                    bad += 1;
                }
            }
        }
        assert!(
            bad * 50 <= total,
            "{kind:?} mirror mismatch {bad} of {total}"
        );
    }
}

#[test]
fn silhouettes_are_distinct_at_h32() {
    let masks: Vec<(Kind, Vec<bool>)> = all_kinds()
        .into_iter()
        .map(|k| {
            let buf = render(k, 32, false);
            let mask = (0..CANVAS)
                .flat_map(|y| (0..CANVAS).map(move |x| (x, y)))
                .map(|(x, y)| buf.get(x, y).is_some_and(|p| p.a != 0))
                .collect();
            (k, mask)
        })
        .collect();
    for (i, a) in masks.iter().enumerate() {
        for b in &masks[i + 1..] {
            assert!(a.1 != b.1, "{:?} and {:?} look the same", a.0, b.0);
        }
    }
}

#[test]
fn fill_poly_square_paints_sixteen_pixels() {
    use kilnlight_studio::generators::prims::{SUB, fill_poly};
    let mut buf = PixelBuffer::new(4, 4).unwrap();
    let c = Rgba8 {
        r: 1,
        g: 2,
        b: 3,
        a: 255,
    };
    fill_poly(
        &mut buf,
        &[(0, 0), (4 * SUB, 0), (4 * SUB, 4 * SUB), (0, 4 * SUB)],
        c,
    );
    let painted = (0..4)
        .flat_map(|y| (0..4).map(move |x| (x, y)))
        .filter(|&(x, y)| buf.get(x, y).unwrap().a != 0)
        .count();
    assert_eq!(painted, 16);
}

#[test]
fn contact_sheet_golden() {
    // Nine columns, two rows, each cell 96 by 96, all at h = 48.
    let (cols, cell) = (9u32, CANVAS);
    let mut sheet = PixelBuffer::new(cols * cell, 2 * cell).unwrap();
    for (i, kind) in all_kinds().into_iter().enumerate() {
        let buf = render(kind, 48, false);
        let (ox, oy) = ((i as u32 % cols) * cell, (i as u32 / cols) * cell);
        for y in 0..cell {
            for x in 0..cell {
                if let Some(p) = buf.get(x, y).filter(|p| p.a != 0) {
                    sheet.set(ox + x, oy + y, p).unwrap();
                }
            }
        }
    }
    let bytes = encode_png(&sheet).unwrap();
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden/sprites-contact.png");
    if std::env::var_os("KILN_BLESS").is_some() {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, &bytes).unwrap();
    }
    let committed = fs::read(&path).unwrap_or_default();
    assert_eq!(
        committed, bytes,
        "sprites-contact.png differs; rerun with KILN_BLESS=1 and review the image"
    );
}
