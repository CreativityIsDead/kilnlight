use kilnlight_core::color::Rgba8;
use kilnlight_core::document::{Document, Frame, Layer};
use kilnlight_core::lights::{DepthHaze, LightShaft, Lights};
use kilnlight_core::pixels::PixelBuffer;
use kilnlight_light::passes::Pipeline;
use kilnlight_light::passes::band;
use kilnlight_light::render::render_lit;
use kilnlight_light::shafts::{Shafts, energy, tan_1024, weight};
use std::collections::BTreeSet;

fn rgb(r: u8, g: u8, b: u8) -> Rgba8 {
    Rgba8 { r, g, b, a: 255 }
}

/// Horizontal beam entering at the left edge of row 8 of a 16×16 frame, white, full intensity.
fn shaft() -> LightShaft {
    LightShaft {
        origin: [0, 8],
        direction: [1, 0],
        spread: 0,
        length: 12,
        color: rgb(255, 255, 255),
        intensity: 255,
        bands: 0,
        depth_range: [50, 200],
    }
}

fn at(e: &[u8], x: usize, y: usize) -> u8 {
    e[y * 16 + x]
}

fn grid(on: &[(usize, usize)]) -> Vec<bool> {
    let mut g = vec![false; 256];
    for &(x, y) in on {
        g[y * 16 + x] = true;
    }
    g
}

// ---- pure geometry (`energy`) ----

#[test]
fn spread_zero_is_a_straight_beam_that_stops_at_length() {
    let e = energy(
        &LightShaft {
            length: 4,
            ..shaft()
        },
        16,
        16,
        None,
        None,
    );
    for y in 0..16 {
        for x in 0..16 {
            let want = if y == 8 {
                [0, 204, 153, 102, 51].get(x).copied().unwrap_or(0)
            } else {
                0
            };
            assert_eq!(at(&e, x, y), want, "({x},{y})");
        }
    }
}

#[test]
fn the_cone_widens_with_spread_and_is_zero_behind_the_origin() {
    let e = energy(
        &LightShaft {
            spread: 45,
            length: 8,
            ..shaft()
        },
        16,
        16,
        None,
        None,
    );
    assert!(at(&e, 4, 12) > 0 && at(&e, 4, 4) > 0);
    assert_eq!(
        (at(&e, 4, 13), at(&e, 4, 3)),
        (0, 0),
        "outside 45 degrees plus half a pixel"
    );
    assert!(at(&e, 1, 9) > 0);
    assert_eq!(at(&e, 1, 10), 0);
    assert_eq!(
        (at(&e, 8, 8), at(&e, 9, 8)),
        (28, 0),
        "r = 8 is the last pixel; 9 is beyond length"
    );
    assert!(
        (0..16).all(|y| at(&e, 0, y) == 0),
        "column of the origin: along = 0"
    );
    let half = energy(
        &LightShaft {
            spread: 90,
            length: 5,
            ..shaft()
        },
        16,
        16,
        None,
        None,
    );
    assert!(at(&half, 1, 12) > 0 && (0..16).all(|y| at(&half, 0, y) == 0));
    assert_eq!(at(&half, 1, 13), 0, "|v|^2 = 26 > 25");
}

#[test]
fn a_slanted_direction_gives_a_connected_diagonal() {
    let s = LightShaft {
        origin: [0, 0],
        direction: [1, 1],
        length: 6,
        ..shaft()
    };
    let e = energy(&s, 16, 16, None, None);
    assert!(at(&e, 1, 1) > 0 && at(&e, 3, 3) > 0 && at(&e, 4, 4) > 0);
    assert_eq!(
        (at(&e, 0, 0), at(&e, 3, 2), at(&e, 4, 3), at(&e, 5, 5)),
        (0, 0, 0, 0)
    );
}

#[test]
fn the_slope_table_is_round_tan_times_1024() {
    for a in 0..90u8 {
        let want = (f64::from(a).to_radians().tan() * 1024.0).round() as u32;
        assert_eq!(tan_1024(a), Some(want), "{a} degrees");
    }
    assert_eq!(tan_1024(90), None);
}

#[test]
fn light_only_passes_through_aperture_pixels() {
    let open = grid(&[(4, 7), (4, 8)]);
    let e = energy(
        &LightShaft {
            spread: 45,
            length: 12,
            ..shaft()
        },
        16,
        16,
        Some(&open),
        None,
    );
    assert_eq!(at(&e, 3, 8), 0, "before the opening");
    assert!(at(&e, 4, 8) > 0, "the opening itself");
    assert!(at(&e, 8, 8) > 0, "through the opening");
    assert_eq!(
        at(&e, 8, 12),
        0,
        "inside the cone but not through the opening"
    );
    assert_eq!(at(&e, 4, 9), 0, "beside the opening");
    let closed = energy(
        &LightShaft {
            spread: 45,
            ..shaft()
        },
        16,
        16,
        Some(&vec![false; 256]),
        None,
    );
    assert!(
        closed.iter().all(|&v| v == 0),
        "an aperture layer with no opaque pixel is closed"
    );
}

#[test]
fn a_blocker_stops_the_beam_but_not_its_own_pixel() {
    let block = grid(&[(6, 8)]);
    let e = energy(&shaft(), 16, 16, None, Some(&block));
    assert!(at(&e, 5, 8) > 0 && at(&e, 6, 8) > 0);
    assert_eq!((at(&e, 7, 8), at(&e, 10, 8)), (0, 0));
}

#[test]
fn bands_quantise_the_energy() {
    let e = energy(
        &LightShaft {
            spread: 45,
            length: 20,
            bands: 2,
            ..shaft()
        },
        16,
        16,
        None,
        None,
    );
    let distinct: BTreeSet<u8> = e.iter().copied().collect();
    assert!(
        distinct.is_subset(&BTreeSet::from([0, 128, 255])),
        "{distinct:?}"
    );
    assert!(distinct.len() >= 2);
    assert_eq!(
        (weight(255, 128), weight(100, 0), weight(191, 255)),
        (128, 0, 191)
    );
}

#[test]
fn huge_coordinates_do_not_overflow_or_stall() {
    let far = LightShaft {
        origin: [-1_000_000, 1_000_000],
        direction: [1_000_000, -1_000_000],
        spread: 90,
        length: u16::MAX,
        ..shaft()
    };
    assert!(energy(&far, 16, 16, None, None).iter().all(|&v| v == 0));
    let long = LightShaft {
        origin: [-100, 8],
        spread: 5,
        length: u16::MAX,
        ..shaft()
    };
    assert!(at(&energy(&long, 16, 16, None, None), 3, 8) > 0);
}

// ---- the pass inside `render_lit` ----

const CLEAR: [u8; 4] = [0; 4];

fn layer(name: &str, strip_w: u32, depth: u8, f: impl Fn(u32, u32) -> [u8; 4]) -> Layer {
    let mut data = Vec::new();
    for y in 0..16 {
        for x in 0..strip_w {
            data.extend_from_slice(&f(x, y));
        }
    }
    let px = PixelBuffer::from_raw(strip_w, 16, data).unwrap();
    let mut l = Layer::new(name.into(), format!("layers/{name}.png"), px);
    l.depth = depth;
    l
}

fn px(b: &PixelBuffer, x: u32, y: u32) -> [u8; 4] {
    let i = (y as usize * b.width() as usize + x as usize) * 4;
    b.as_bytes()[i..i + 4].try_into().unwrap()
}

/// 16×16. l0 "scene" depth 100: opaque (200,100,0), (0,0) clear, (1,0) alpha 128. l1 "mask" depth 0, hidden, aperture:
/// opaque (4,7),(4,8). l2 "bar" depth 20, caster: opaque x = 8, y 6..=10. Ambient only, so lit == base.
fn scene_doc(shafts: Vec<LightShaft>) -> Document {
    let mut d = Document::new(16, 16).unwrap();
    let scene = layer("scene", 16, 100, |x, y| match (x, y) {
        (0, 0) => CLEAR,
        (1, 0) => [60, 200, 90, 128],
        _ => [200, 100, 0, 255],
    });
    let mut mask = layer("mask", 16, 0, |x, y| {
        if x == 4 && (y == 7 || y == 8) {
            [255; 4]
        } else {
            CLEAR
        }
    });
    mask.is_aperture_mask = true;
    mask.visible = false;
    let mut bar = layer("bar", 16, 20, |x, y| {
        if x == 8 && (6..=10).contains(&y) {
            [30, 30, 30, 255]
        } else {
            CLEAR
        }
    });
    bar.casts_shadow = true;
    d.layers.extend([scene, mask, bar]);
    d.lights = Lights {
        ambient: 255,
        key: None,
        shafts,
        ..Lights::default()
    };
    d.validate().unwrap();
    d
}

fn beam() -> LightShaft {
    LightShaft {
        spread: 20,
        length: 14,
        ..shaft()
    }
}

fn changed(on: &PixelBuffer, off: &PixelBuffer, x: u32, y: u32) -> bool {
    px(on, x, y) != px(off, x, y)
}

#[test]
fn off_or_zero_intensity_changes_no_byte_and_registers_nothing() {
    let plain = render_lit(&scene_doc(vec![]));
    for list in [
        vec![],
        vec![LightShaft {
            intensity: 0,
            ..beam()
        }],
    ] {
        let d = scene_doc(list);
        assert!(Pipeline::from_lights(&d.lights).is_empty());
        assert_eq!(render_lit(&d), plain);
    }
    let on = scene_doc(vec![beam()]);
    assert_eq!(Pipeline::from_lights(&on.lights).passes.len(), 1);
    let mut both = on.clone();
    both.lights.haze = DepthHaze {
        enabled: true,
        ..DepthHaze::default()
    };
    assert_eq!(Pipeline::from_lights(&both.lights).passes.len(), 2);
    assert!(!Shafts::new(&on.lights.shafts).is_empty());
}

#[test]
fn the_beam_enters_through_the_aperture_and_is_blocked_by_the_nearer_caster() {
    let (on, plain) = (
        render_lit(&scene_doc(vec![beam()])),
        render_lit(&scene_doc(vec![])),
    );
    let (a, b) = (&on[0], &plain[0]);
    for x in 1..=3 {
        assert!(!changed(a, b, x, 8), "({x},8) is before the opening");
    }
    // r = 4, E = round(255*11/15) = 187, weight min(187, 160) = 160; white over (200,100,0)
    assert_eq!(px(a, 4, 8), [235, 197, 160, 255]);
    for x in 4..=8 {
        assert!(changed(a, b, x, 8), "({x},8) is lit");
    }
    for x in 9..=14 {
        assert!(!changed(a, b, x, 8), "({x},8) is behind the bar");
    }
    assert!(
        !changed(a, b, 8, 12),
        "inside the cone, but not through the opening"
    );
    assert_eq!(
        (on[1].clone(), on[2].clone()),
        (plain[1].clone(), plain[2].clone()),
        "mask and bar are outside the range"
    );
}

#[test]
fn without_an_aperture_layer_the_whole_cone_is_open() {
    let mut d = scene_doc(vec![beam()]);
    d.layers[1].is_aperture_mask = false;
    let (on, plain) = (render_lit(&d), render_lit(&scene_doc(vec![])));
    for x in 1..=8 {
        assert!(changed(&on[0], &plain[0], x, 8), "({x},8)");
    }
    assert!(!changed(&on[0], &plain[0], 9, 8), "the bar still blocks");
    assert!(
        !changed(&on[0], &plain[0], 0, 8),
        "the origin pixel is never lit"
    );
}

#[test]
fn only_casters_nearer_than_the_range_and_visible_block() {
    let plain = render_lit(&scene_doc(vec![]));
    let mut inside = scene_doc(vec![beam()]);
    inside.layers[2].depth = 60; // inside [50, 200]: it receives the shaft instead of blocking it
    let on = render_lit(&inside);
    assert!(changed(&on[0], &plain[0], 9, 8), "no longer blocked");
    assert!(
        changed(&on[2], &plain[2], 8, 8),
        "the caster is now a receiver"
    );
    let mut hidden = scene_doc(vec![beam()]);
    hidden.layers[2].visible = false;
    let on = render_lit(&hidden);
    assert!(
        changed(&on[0], &plain[0], 9, 8),
        "hidden casters do not block"
    );
    assert_eq!(on[2], plain[2]);
}

#[test]
fn depth_range_selects_the_receiving_layers_inclusively() {
    let plain = render_lit(&scene_doc(vec![]));
    for (range, lit) in [
        ([0, 50], false),
        ([101, 200], false),
        ([100, 100], true),
        ([0, 255], true),
    ] {
        let on = render_lit(&scene_doc(vec![LightShaft {
            depth_range: range,
            ..beam()
        }]));
        assert_eq!(on[0] != plain[0], lit, "{range:?}");
        assert_eq!(
            on[1], plain[1],
            "aperture layers never receive a shaft, whatever their depth"
        );
    }
}

#[test]
fn two_shafts_compose_in_list_order() {
    let a = LightShaft {
        color: rgb(255, 0, 0),
        ..beam()
    };
    let b = LightShaft {
        color: rgb(0, 0, 255),
        ..beam()
    };
    // (5,8): r = 5, E = round(255*10/15) = 170, mix weight min(170, 160) = 160, base (200,100,0)
    let ab = render_lit(&scene_doc(vec![a.clone(), b.clone()]));
    let ba = render_lit(&scene_doc(vec![b, a]));
    assert_eq!(px(&ab[0], 5, 8), [88, 14, 160, 255]);
    assert_eq!(px(&ba[0], 5, 8), [188, 14, 60, 255]);
}

#[test]
fn deterministic_and_alpha_untouched() {
    let d = scene_doc(vec![
        beam(),
        LightShaft {
            color: rgb(0, 0, 255),
            ..beam()
        },
    ]);
    let (one, two, plain) = (
        render_lit(&d),
        render_lit(&d),
        render_lit(&scene_doc(vec![])),
    );
    assert_eq!(one, two);
    for (o, p) in one.iter().zip(&plain) {
        for (po, pp) in o.as_bytes().chunks(4).zip(p.as_bytes().chunks(4)) {
            assert_eq!(po[3], pp[3], "alpha must not change");
            if pp[3] == 0 {
                assert_eq!(po, pp, "transparent pixels stay as they were");
            }
        }
    }
}

#[test]
fn an_opening_exists_per_frame() {
    let mut d = Document::new(16, 16).unwrap();
    d.frames = vec![Frame { duration_ms: 100 }; 2];
    let scene = layer("scene", 32, 100, |_, _| [200, 100, 0, 255]);
    let mut mask = layer("mask", 32, 0, |x, y| {
        if x == 20 && (y == 7 || y == 8) {
            [255; 4]
        } else {
            CLEAR
        }
    });
    mask.is_aperture_mask = true; // the opening exists in frame 1 only; frame 0 is closed
    d.layers.extend([scene, mask]);
    d.lights = Lights {
        ambient: 255,
        key: None,
        shafts: vec![beam()],
        ..Lights::default()
    };
    d.validate().unwrap();
    let on = render_lit(&d);
    let mut plain = d.clone();
    plain.lights.shafts.clear();
    let off = render_lit(&plain);
    assert!(
        (0..16).all(|x| !changed(&on[0], &off[0], x, 8)),
        "frame 0 is closed"
    );
    assert!(
        changed(&on[0], &off[0], 16 + 5, 8),
        "frame 1 is lit (coordinates are frame-local)"
    );
}

// ---- equivalence with the naive walk (plan 0014 04a) ----

/// The pre-04a occlusion walk, copied from `shadow.rs`: `len` samples from `from` (exclusive) along `v`.
fn naive_hits(occ: &[bool], w: usize, h: usize, from: (i64, i64), v: (i64, i64), len: i64) -> bool {
    let n = v.0.abs().max(v.1.abs());
    for k in 1..=len {
        let x = from.0 + (2 * v.0 * k + n).div_euclid(2 * n);
        let y = from.1 + (2 * v.1 * k + n).div_euclid(2 * n);
        if x < 0 || y < 0 || x >= w as i64 || y >= h as i64 {
            return false;
        }
        if occ[y as usize * w + x as usize] {
            return true;
        }
    }
    false
}

/// The pre-04a `energy`, copied verbatim apart from calling `naive_hits` and a local `div_round` (crate-private).
fn naive_energy(
    shaft: &LightShaft,
    w: u32,
    h: u32,
    open: Option<&[bool]>,
    block: Option<&[bool]>,
) -> Vec<u8> {
    let (wu, hu) = (w as usize, h as usize);
    let mut out = vec![0u8; wu * hu];
    let (ox, oy) = (i64::from(shaft.origin[0]), i64::from(shaft.origin[1]));
    let (dx, dy) = (i64::from(shaft.direction[0]), i64::from(shaft.direction[1]));
    if (dx, dy) == (0, 0) {
        return out;
    }
    let nd = (dx * dx + dy * dy).isqrt();
    let tan = tan_1024(shaft.spread).map(i64::from);
    let len = i64::from(shaft.length);
    for y in 0..hu {
        for x in 0..wu {
            let (vx, vy) = (x as i64 - ox, y as i64 - oy);
            let r2 = vx * vx + vy * vy;
            if r2 == 0 || r2 > len * len {
                continue;
            }
            let along = dx * vx + dy * vy;
            if along <= 0 {
                continue;
            }
            if let Some(t) = tan {
                if (dx * vy - dy * vx).abs() * 1024 > along * t + nd * 512 {
                    continue;
                }
            }
            let (from, back, n) = ((x as i64, y as i64), (-vx, -vy), vx.abs().max(vy.abs()));
            let i = y * wu + x;
            if let Some(o) = open {
                if !(o[i] || naive_hits(o, wu, hu, from, back, n)) {
                    continue;
                }
            }
            if let Some(b) = block {
                if naive_hits(b, wu, hu, from, back, n) {
                    continue;
                }
            }
            let r = r2.isqrt();
            let d = len + 1;
            let mut e = ((255 * (d - r)).abs() + d / 2) / d * (255 * (d - r)).signum();
            if let Some(t) = tan {
                let cross = (dx * vy - dy * vx).abs();
                let edge = 1024 - (cross * 1024 / (along * t).max(1));
                e = e * edge.max(0) / 1024;
            }
            out[i] = band(e as u8, shaft.bands);
        }
    }
    out
}

struct XorShift(u32);

impl XorShift {
    fn next(&mut self) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0
    }

    fn below(&mut self, n: u32) -> u32 {
        self.next() % n
    }
}

#[test]
fn energy_matches_naive_walk() {
    const W: u32 = 37;
    const H: u32 = 29;
    const DIRECTIONS: [[i32; 2]; 7] = [[1, 0], [-1, 0], [0, 1], [0, -1], [3, -2], [-5, 7], [1, 1]];
    const SPREADS: [u8; 5] = [0, 10, 45, 80, 90];
    const LENGTHS: [u16; 3] = [5, 30, 80];
    const DENSITIES: [u32; 4] = [0, 20, 100, 500]; // per mille
    let mut rng = XorShift(0x2545_f491);
    let random_grid = |rng: &mut XorShift| -> Vec<bool> {
        let density = DENSITIES[rng.below(DENSITIES.len() as u32) as usize];
        (0..W * H).map(|_| rng.below(1000) < density).collect()
    };
    let mut lit = 0usize;
    for case in 0..200 {
        let open = (rng.below(2) == 0).then(|| random_grid(&mut rng));
        let block = (rng.below(2) == 0).then(|| random_grid(&mut rng));
        let shaft = LightShaft {
            origin: [-10 + rng.below(58) as i32, -10 + rng.below(50) as i32],
            direction: DIRECTIONS[rng.below(DIRECTIONS.len() as u32) as usize],
            spread: SPREADS[rng.below(SPREADS.len() as u32) as usize],
            length: LENGTHS[rng.below(LENGTHS.len() as u32) as usize],
            bands: [0, 3][rng.below(2) as usize],
            intensity: 255,
            ..LightShaft::default()
        };
        let (o, b) = (open.as_deref(), block.as_deref());
        let fast = energy(&shaft, W, H, o, b);
        assert_eq!(
            fast,
            naive_energy(&shaft, W, H, o, b),
            "case {case}: {shaft:?}"
        );
        lit += fast.iter().filter(|&&v| v != 0).count();
    }
    assert!(lit > 0, "the cases must light something to prove anything");
}
