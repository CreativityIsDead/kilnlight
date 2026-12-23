use kilnlight_core::color::Rgba8;
use kilnlight_core::pixels::PixelBuffer;
use kilnlight_io::png::encode_png;
use kilnlight_lint::lint::lint;
use kilnlight_lint::report::CheckId;
use kilnlight_studio::blueprint::{CreatureForm, Headwear, Held, Outfit, Pose, PropForm};
use kilnlight_studio::generators::figure::Look;
use kilnlight_studio::generators::prims::Anchor;
use kilnlight_studio::generators::{creature, figure, props_scene};
use std::fs;
use std::path::PathBuf;

const CANVAS: u32 = 192;
const ANCHOR_X: u32 = 96;
const ANCHOR_Y: u32 = 90;

#[derive(Clone, Copy, Debug)]
enum Kind {
    Fig(Look),
    Creature(CreatureForm),
    Prop(PropForm),
}

fn fig(pose: Pose, headwear: Headwear, held: Held, outfit: Outfit) -> Kind {
    Kind::Fig(Look {
        pose,
        headwear,
        held,
        outfit,
        beard: headwear == Headwear::Tricorn,
    })
}

fn all_kinds() -> Vec<Kind> {
    vec![
        fig(Pose::Stand, Headwear::None, Held::None, Outfit::Plain),
        fig(Pose::Walk, Headwear::None, Held::None, Outfit::Plain),
        fig(Pose::Sit, Headwear::None, Held::None, Outfit::Plain),
        fig(Pose::Stand, Headwear::Hood, Held::None, Outfit::Plain),
        fig(Pose::Stand, Headwear::Tricorn, Held::Cutlass, Outfit::Coat),
        fig(Pose::Stand, Headwear::CookCap, Held::Ladle, Outfit::Apron),
        fig(Pose::Stand, Headwear::None, Held::Umbrella, Outfit::Plain),
        fig(Pose::Walk, Headwear::Hood, Held::Lantern, Outfit::Cloak),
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
        Kind::Prop(PropForm::Ship),
        Kind::Prop(PropForm::Lighthouse),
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

fn trim_ramp() -> Vec<Rgba8> {
    ["#5a1020", "#c03020", "#f0a030", "#fff0b0"]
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
        Kind::Fig(look) => figure::draw(CANVAS, CANVAS, &main, &accent, &trim_ramp(), &a, &look),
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
    let allowed: Vec<Rgba8> = main_ramp()
        .into_iter()
        .chain(accent_ramp())
        .chain(trim_ramp())
        .collect();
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
fn extreme_heights_and_every_look_keep_feet_on_the_anchor_row() {
    let mut kinds = all_kinds();
    for pose in [Pose::Stand, Pose::Walk, Pose::Sit] {
        for headwear in [
            Headwear::None,
            Headwear::Hood,
            Headwear::Tricorn,
            Headwear::CookCap,
        ] {
            for held in [
                Held::None,
                Held::Umbrella,
                Held::Lantern,
                Held::Ladle,
                Held::Cutlass,
            ] {
                for outfit in [Outfit::Plain, Outfit::Coat, Outfit::Apron, Outfit::Cloak] {
                    kinds.push(fig(pose, headwear, held, outfit));
                }
            }
        }
    }
    // A canvas smaller than the sprite at h = 160 also proves that clipping is safe.
    let (size, x, y) = (192u32, 96u32, 170u32);
    let (main, accent, trim) = (main_ramp(), accent_ramp(), trim_ramp());
    for kind in kinds {
        for h in [12u16, 160] {
            for flip in [false, true] {
                for x in [0, x, size - 1] {
                    let a = Anchor { x, y, h, flip };
                    let buf = match kind {
                        Kind::Fig(look) => {
                            figure::draw(size, size, &main, &accent, &trim, &a, &look)
                        }
                        Kind::Creature(f) => creature::draw(size, size, &main, &accent, &a, f),
                        Kind::Prop(f) => props_scene::draw(size, size, &main, &accent, &a, f),
                    };
                    // At a canvas edge part of the sprite is cut off; only the centred one is measured.
                    if x == 96 {
                        let bottom = opaque_rows(&buf).map(|r| r.1);
                        assert_eq!(bottom, Some(y), "{kind:?} h={h} flip={flip}");
                    }
                }
            }
        }
    }
}

#[test]
fn contact_sheet_golden() {
    // Ten columns, two rows, each cell 96 by 72 cut from the canvas around the sprite, all at h = 48.
    let (cols, cell) = (10u32, 96u32);
    let mut sheet = PixelBuffer::new(cols * cell, 2 * 72).unwrap();
    for (i, kind) in all_kinds().into_iter().enumerate() {
        let buf = render(kind, 48, false);
        let (ox, oy) = ((i as u32 % cols) * cell, (i as u32 / cols) * 72);
        for y in 0..72 {
            for x in 0..cell {
                if let Some(p) = buf
                    .get(x + ANCHOR_X - 48, y + ANCHOR_Y - 68)
                    .filter(|p| p.a != 0)
                {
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

#[test]
fn captain_hat_is_widest_at_its_tips() {
    // The brim is folded up: the widest hat row sits in the top 12% of the sprite, above the eyes.
    // A sun hat has its widest row lower down.
    let buf = render(
        fig(Pose::Stand, Headwear::Tricorn, Held::None, Outfit::Coat),
        64,
        false,
    );
    let width = |y: u32| {
        let xs: Vec<u32> = (0..CANVAS)
            .filter(|&x| buf.get(x, y).unwrap().a != 0)
            .collect();
        xs.last().map_or(0, |l| l - xs[0] + 1)
    };
    let top = ANCHOR_Y + 1 - 64;
    let widest = (top..top + 20)
        .max_by_key(|&y| (width(y), u32::MAX - y))
        .unwrap();
    assert!(
        widest - top <= 7,
        "widest hat row is {} below the top",
        widest - top
    );
    assert!(width(widest) >= 28, "hat is only {} wide", width(widest));
}
