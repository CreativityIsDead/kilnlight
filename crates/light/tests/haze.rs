use kilnlight_core::document::{Document, Frame, Layer};
use kilnlight_core::lights::{DepthHaze, Lights};
use kilnlight_core::pixels::PixelBuffer;
use kilnlight_light::haze::{Haze, weight};
use kilnlight_light::passes::Pipeline;
use kilnlight_light::render::render_lit;
use std::collections::BTreeSet;

fn cfg() -> DepthHaze {
    DepthHaze {
        enabled: true,
        ..DepthHaze::default()
    }
}

fn all(c: &DepthHaze) -> Vec<u8> {
    (0..=255u8).map(|d| weight(c, d)).collect()
}

#[test]
fn weight_is_zero_at_near_max_at_far_and_monotone() {
    let c = cfg();
    let at = |d| weight(&c, d);
    assert_eq!(
        (at(0), at(64), at(144), at(224), at(255)),
        (0, 0, 80, 160, 160)
    );
    assert!(all(&c).windows(2).all(|p| p[0] <= p[1]));
    assert_eq!(Haze::new(&c).weight_at(144), 80);
}

#[test]
fn degenerate_ranges_do_not_panic() {
    let step = DepthHaze {
        near: 100,
        far: 100,
        ..cfg()
    };
    assert_eq!(
        (weight(&step, 99), weight(&step, 100), weight(&step, 101)),
        (0, 0, 160)
    );
    let full = DepthHaze {
        near: 0,
        far: 255,
        max_strength: 255,
        ..cfg()
    };
    assert_eq!(
        (weight(&full, 0), weight(&full, 128), weight(&full, 255)),
        (0, 128, 255)
    );
    let none = DepthHaze {
        max_strength: 0,
        ..cfg()
    };
    assert!(all(&none).iter().all(|&w| w == 0));
    let inverted = DepthHaze {
        near: 200,
        far: 100,
        ..cfg()
    };
    let _ = all(&inverted); // invalid document, but the function must not panic
}

#[test]
fn bands_limit_the_distinct_weights_and_never_exceed_max_strength() {
    let three = DepthHaze { bands: 3, ..cfg() };
    let w = all(&three);
    assert!(w.windows(2).all(|p| p[0] <= p[1]));
    assert!(w.iter().all(|&v| v <= three.max_strength));
    let distinct: BTreeSet<u8> = w.iter().copied().filter(|&v| v > 0).collect();
    assert_eq!(distinct, BTreeSet::from([85, 160]));
    let one = DepthHaze { bands: 1, ..cfg() };
    assert_eq!((weight(&one, 100), weight(&one, 224)), (0, 160));
    assert!(all(&one).iter().all(|&v| v <= one.max_strength));
}

/// 2x2 frames (`frames` of them), one layer per entry of `depths`. Per pixel: alpha 255, except every 4th pixel
/// (strip order) 128 and 0. Ambient-only light, so lit == base before haze.
fn doc(depths: &[u8], frames: usize) -> Document {
    let mut d = Document::new(2, 2).unwrap();
    d.frames = vec![Frame { duration_ms: 100 }; frames];
    let strip = 2 * frames as u32;
    for (i, &depth) in depths.iter().enumerate() {
        let px: Vec<u8> = (0..strip * 2)
            .flat_map(|n| {
                let a = match n % 4 {
                    3 => 0,
                    2 => 128,
                    _ => 255,
                };
                [200, 100, 0, a]
            })
            .collect();
        let mut l = Layer::new(
            format!("l{i}"),
            format!("layers/l{i}.png"),
            PixelBuffer::from_raw(strip, 2, px).unwrap(),
        );
        l.depth = depth;
        d.layers.push(l);
    }
    d.lights = Lights {
        ambient: 255,
        key: None,
        haze: cfg(),
        ..Lights::default()
    };
    d.validate().unwrap();
    d
}

fn off(d: &Document) -> Document {
    let mut o = d.clone();
    o.lights.haze.enabled = false;
    o
}

fn mixed(o: u8, c: u8, w: u8) -> u8 {
    ((i64::from(o) * (255 - i64::from(w)) + i64::from(c) * i64::from(w) + 127) / 255) as u8
}

#[test]
fn far_layers_move_toward_the_haze_colour_and_near_layers_do_not() {
    let d = doc(&[40, 144, 224], 1);
    let (on, plain) = (render_lit(&d), render_lit(&off(&d)));
    let hz = d.lights.haze.color;
    assert_eq!(on[0], plain[0]);
    for (layer, w) in [(1usize, 80u8), (2, 160)] {
        for (p, q) in on[layer]
            .as_bytes()
            .chunks(4)
            .zip(plain[layer].as_bytes().chunks(4))
        {
            assert_eq!(p[3], q[3], "alpha must not change");
            if q[3] == 0 {
                assert_eq!(p, q, "transparent pixels stay as they were");
                continue;
            }
            for (k, c) in [hz.r, hz.g, hz.b].into_iter().enumerate() {
                assert_eq!(p[k], mixed(q[k], c, w));
            }
        }
    }
    // hand-computed: (200,100,0) toward (128,144,168)
    let px = |l: usize| {
        let p = on[l].get(0, 0).unwrap();
        (p.r, p.g, p.b, p.a)
    };
    assert_eq!(px(1), (177, 114, 53, 255));
    assert_eq!(px(2), (155, 128, 105, 255));
}

#[test]
fn hidden_layers_and_every_frame_are_hazed_alike() {
    let mut d = doc(&[224, 224], 2);
    d.layers[1].visible = false;
    let (on, plain) = (render_lit(&d), render_lit(&off(&d)));
    assert_eq!(on[0], on[1]);
    let (a, b) = (on[0].get(2, 1).unwrap(), plain[0].get(2, 1).unwrap()); // frame 1, alpha 128
    assert_eq!(a.a, 128);
    assert_eq!(b.a, 128);
    assert_ne!((a.r, a.g, a.b), (b.r, b.g, b.b));
    assert_eq!(render_lit(&d), on);
}

#[test]
fn registers_one_pass_only_when_it_can_change_something() {
    let with = |haze| {
        Pipeline::from_lights(&Lights {
            haze,
            ..Lights::default()
        })
    };
    assert!(Pipeline::from_lights(&Lights::default()).is_empty());
    assert!(
        with(DepthHaze {
            enabled: false,
            ..cfg()
        })
        .is_empty()
    );
    assert!(
        with(DepthHaze {
            max_strength: 0,
            ..cfg()
        })
        .is_empty()
    );
    assert_eq!(with(cfg()).passes.len(), 1);
}
