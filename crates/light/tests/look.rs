//! The opt-in fields that scenes with a `look` set: `soft_pools`, `shade_floor` and `air_lift`.

use kilnlight_core::{
    color::Rgba8,
    document::Document,
    lights::{DustMotes, KeyLight, LightShaft, Lights, PointLight, RampTint, SnapMode},
    palette::Palette,
    pixels::PixelBuffer,
};
use kilnlight_light::render::render_lit;

const TONES: [u8; 5] = [30, 70, 110, 170, 230];

/// Five columns, one per ramp tone, `width` pixels each, on one layer.
fn doc(width: u32, lights: Lights) -> Document {
    let mut doc = Document::new(width * 5, 32).unwrap();
    doc.palette = Palette::new(
        TONES
            .map(|v| Rgba8 {
                r: v,
                g: v,
                b: v,
                a: 255,
            })
            .to_vec(),
    )
    .unwrap();
    doc.ramps.insert("grey".into(), vec![0, 1, 2, 3, 4]);
    let mut px = PixelBuffer::new(width * 5, 32).unwrap();
    for y in 0..32 {
        for x in 0..width * 5 {
            let v = TONES[(x / width) as usize];
            px.set(
                x,
                y,
                Rgba8 {
                    r: v,
                    g: v,
                    b: v,
                    a: 255,
                },
            )
            .unwrap();
        }
    }
    let mut layer = kilnlight_core::document::Layer::new("a".into(), "layers/a.png".into(), px);
    layer.casts_shadow = true;
    layer.normal_pixels = Some(flat(width * 5, 32));
    doc.layers = vec![layer];
    doc.lights = lights;
    doc
}

fn flat(w: u32, h: u32) -> PixelBuffer {
    let mut n = PixelBuffer::new(w, h).unwrap();
    for y in 0..h {
        for x in 0..w {
            n.set(x, y, kilnlight_light::normals::FLAT).unwrap();
        }
    }
    n
}

fn lights(ambient: u8, key: Option<u8>) -> Lights {
    let white = Rgba8 {
        r: 255,
        g: 255,
        b: 255,
        a: 255,
    };
    Lights {
        ambient,
        key: key.map(|intensity| KeyLight {
            direction: [0, 0, 1],
            color: white,
            intensity,
        }),
        snap: SnapMode::Ramp,
        ..Lights::default()
    }
}

/// The lit tone of each column in row 0.
fn columns(width: u32, lights: Lights) -> Vec<u8> {
    let lit = render_lit(&doc(width, lights));
    (0..5)
        .map(|i| lit[0].get(i * width + width / 2, 0).unwrap().r)
        .collect()
}

#[test]
fn shade_floor_keeps_three_tones_in_the_dark() {
    let off = columns(4, lights(40, None));
    assert_eq!(off, [30, 30, 30, 30, 70]);
    let on = columns(
        4,
        Lights {
            shade_floor: true,
            ..lights(40, None)
        },
    );
    assert_eq!(on, [30, 70, 70, 110, 110]);
}

#[test]
fn with_shade_floor_the_key_sets_the_highlights() {
    let at = |key| {
        columns(
            4,
            Lights {
                shade_floor: true,
                ..lights(255 - key, Some(key))
            },
        )
    };
    let (weak, strong) = (at(40), at(200));
    assert!(weak[4] < strong[4], "{weak:?} {strong:?}");
}

#[test]
fn a_soft_pool_fades_without_a_ring() {
    let pool = PointLight {
        x: 128,
        y: 16,
        height: 40,
        radius: 120,
        color: Rgba8 {
            r: 255,
            g: 255,
            b: 255,
            a: 255,
        },
        intensity: 255,
    };
    // One tone, 256 wide, in the dark: every change of tone is the light's.
    let mut wall = doc(
        52,
        Lights {
            points: vec![pool],
            bands: 2,
            soft_pools: true,
            ..lights(100, None)
        },
    );
    let (w, h) = (wall.layers[0].pixels.width(), 32);
    for y in 0..h {
        for x in 0..w {
            wall.layers[0]
                .pixels
                .set(
                    x,
                    y,
                    Rgba8 {
                        r: 110,
                        g: 110,
                        b: 110,
                        a: 255,
                    },
                )
                .unwrap();
        }
    }
    wall.layers[0].casts_shadow = false;
    let lit = render_lit(&wall);
    let mean = |x0: u32| {
        (0..8)
            .flat_map(|y| (0..8).map(move |x| (x0 + x, 12 + y)))
            .map(|(x, y)| u32::from(lit[0].get(x, y).unwrap().r))
            .sum::<u32>()
            / 64
    };
    let fall: Vec<u32> = (16..=31).map(|i| mean(i * 8)).collect();
    // Brighter at the heart than painted, never brighter further out, and no jump of a whole ramp step.
    assert!(fall[0] > 110, "{fall:?}");
    assert!(
        fall.windows(2).all(|p| p[1] <= p[0] && p[0] - p[1] < 40),
        "{fall:?}"
    );
    assert!(fall[15] < fall[0] / 2, "{fall:?}");
    // The opt-in only: without it the same light keeps its bands.
    wall.lights.soft_pools = false;
    let hard = render_lit(&wall);
    let tones: std::collections::BTreeSet<u8> =
        (128..248).map(|x| hard[0].get(x, 16).unwrap().r).collect();
    assert!(tones.len() <= 3);
}

fn rgb(r: u8, g: u8, b: u8) -> Rgba8 {
    Rgba8 { r, g, b, a: 255 }
}

/// A 256 wide blue wall with a red lamp at the left and a green one at the right, and ramps in their colours.
fn two_lamps() -> Document {
    let lamp = |x, color| PointLight {
        x,
        y: 16,
        height: 30,
        radius: 90,
        color,
        intensity: 255,
    };
    let (red, green) = (rgb(255, 60, 40), rgb(60, 255, 80));
    let mut wall = doc(
        52,
        Lights {
            points: vec![lamp(20, red), lamp(236, green)],
            soft_pools: true,
            shade_floor: true,
            ..lights(200, None)
        },
    );
    let tone = |k: usize| {
        [40u8, 80, 120].map(|v| {
            [
                rgb(0, 0, v),
                rgb(v, 0, 20),
                rgb(v / 2, 0, 60),
                rgb(0, v, 20),
                rgb(0, v / 2, 60),
            ][k]
        })
    };
    wall.palette = Palette::new((0..5).flat_map(tone).collect()).unwrap();
    wall.ramps = [("wall".to_string(), vec![0, 1, 2])].into();
    let tint = |light, n: u8| RampTint {
        ramp: "wall".into(),
        light,
        near: vec![n, n + 1, n + 2],
        far: vec![n + 3, n + 4, n + 5],
    };
    wall.lights.tints = vec![tint(red, 3), tint(green, 9)];
    for y in 0..32 {
        for x in 0..wall.width {
            wall.layers[0].pixels.set(x, y, rgb(0, 0, 80)).unwrap();
        }
    }
    wall.layers[0].casts_shadow = false;
    wall
}

#[test]
fn a_surface_takes_the_colour_of_the_lamp_beside_it() {
    let wall = two_lamps();
    let lit = render_lit(&wall);
    let at = |x| lit[0].get(x, 16).unwrap();
    assert!(at(20).r > 60 && at(20).b == 20, "{:?}", at(20));
    assert!(at(236).g > 60 && at(236).b == 20, "{:?}", at(236));
    assert!(
        at(128).r == 0 && at(128).g == 0,
        "between them the wall keeps its own colour: {:?}",
        at(128)
    );
    for x in 0..wall.width {
        assert!(wall.palette.colors().contains(&at(x)));
    }
}

#[test]
fn a_subject_is_lit_on_the_side_of_the_lamp_without_dither() {
    let mut wall = two_lamps();
    wall.lights.points.truncate(1);
    wall.lights.points[0].x = 128;
    let (w, layer) = (wall.width, &mut wall.layers[0]);
    layer.casts_shadow = true;
    layer.painted_form = true;
    // A post right of the lamp: its left half faces left, its right half faces right.
    let mut normals = flat(w, 32);
    for y in 0..32 {
        for x in 0..w {
            let on = (150..170).contains(&x);
            if !on {
                layer
                    .pixels
                    .set(
                        x,
                        y,
                        Rgba8 {
                            r: 0,
                            g: 0,
                            b: 0,
                            a: 0,
                        },
                    )
                    .unwrap();
            }
            normals
                .set(
                    x,
                    y,
                    Rgba8 {
                        r: if x < 160 { 20 } else { 235 },
                        g: 128,
                        b: 170,
                        a: 255,
                    },
                )
                .unwrap();
        }
    }
    layer.normal_pixels = Some(normals);
    let lit = render_lit(&wall);
    let row = |y| {
        (150..170)
            .map(|x| lit[0].get(x, y).unwrap())
            .collect::<Vec<_>>()
    };
    assert!(row(16)[..10].iter().all(|c| c.r > 0), "{:?}", row(16));
    assert_eq!(
        row(16)[10..],
        [rgb(0, 0, 80); 10],
        "the far side stays as painted"
    );
    assert!(
        row(16).windows(2).filter(|p| p[0] != p[1]).count() <= 3,
        "no dither: {:?}",
        row(16)
    );
}

#[test]
fn fire_shows_as_painted() {
    let mut wall = two_lamps();
    wall.layers[0].is_emissive = true;
    let lit = render_lit(&wall);
    assert!((0..wall.width).all(|x| lit[0].get(x, 16) == Some(rgb(0, 0, 80))));
}

/// A wall of one tone (110) in full light, 260 by 32, with a wide beam from its left edge.
fn beam_wall(air_lift: bool, casts_shadow: bool) -> PixelBuffer {
    dusty_beam_wall(air_lift, casts_shadow, DustMotes::default())
}

/// [`beam_wall`] with `dust` in the air.
fn dusty_beam_wall(air_lift: bool, casts_shadow: bool, dust: DustMotes) -> PixelBuffer {
    let shaft = LightShaft {
        origin: [0, 16],
        direction: [1, 0],
        spread: 60,
        length: 256,
        intensity: 255,
        bands: 3,
        ..LightShaft::default()
    };
    let mut wall = doc(
        52,
        Lights {
            shafts: vec![shaft],
            dust,
            air_lift,
            ..lights(255, None)
        },
    );
    for y in 0..32 {
        for x in 0..260 {
            wall.layers[0].pixels.set(x, y, rgb(110, 110, 110)).unwrap();
        }
    }
    wall.layers[0].casts_shadow = casts_shadow;
    render_lit(&wall).remove(0)
}

#[test]
fn a_shaft_lifts_a_fully_lit_surface_only_with_air_lift() {
    let brighter = |on| {
        beam_wall(on, false)
            .as_bytes()
            .chunks(4)
            .filter(|p| p[0] > 110)
            .count()
    };
    assert_eq!(brighter(false), 0);
    assert!(brighter(true) > 260 * 32 / 2, "{}", brighter(true));
}

#[test]
fn a_shaft_fades_without_arcs() {
    let lit = beam_wall(true, false);
    // Mean tone, in ramp steps times 64, of 8 by 8 blocks along the middle of the beam.
    let fall: Vec<usize> = (4..32)
        .map(|i| {
            (0..64)
                .map(|n| lit.get(i * 8 + n % 8, 12 + n / 8).unwrap().r)
                .map(|v| TONES.iter().position(|t| *t == v).unwrap())
                .sum()
        })
        .collect();
    // Never brighter further out, and nowhere a jump of half a ramp step: `bands` is 3 and draws no arc.
    assert!(
        fall.windows(2).all(|p| p[1] <= p[0] && p[0] - p[1] < 32),
        "{fall:?}"
    );
    assert!(fall[0] >= 64 * 3 && fall[27] == 64 * 2, "{fall:?}");
}

#[test]
fn a_shaft_on_a_subject_has_one_clean_border() {
    let lit = beam_wall(true, true);
    let row: Vec<u8> = (8..256).map(|x| lit.get(x, 16).unwrap().r).collect();
    assert_eq!((row[0], row[row.len() - 1]), (170, 110));
    assert_eq!(
        row.windows(2).filter(|p| p[0] != p[1]).count(),
        1,
        "{row:?}"
    );
}

#[test]
fn dust_is_lighter_than_what_it_floats_before_with_air_lift() {
    let motes = |air_lift| {
        let dust = DustMotes {
            enabled: true,
            count: 40,
            ..DustMotes::default()
        };
        let lit = render_lit(&doc(
            52,
            Lights {
                dust,
                air_lift,
                ..lights(200, None)
            },
        ));
        let plain = render_lit(&doc(52, lights(200, None)));
        let pairs: Vec<(u8, u8)> = lit[0]
            .as_bytes()
            .chunks(4)
            .zip(plain[0].as_bytes().chunks(4))
            .map(|(a, b)| (a[0], b[0]))
            .collect();
        let lighter = pairs.iter().filter(|(a, b)| a > b).count();
        (lighter, pairs.iter().filter(|(a, b)| a < b).count())
    };
    let (on, off) = (motes(true), motes(false));
    assert!(on.1 == 0 && on.0 >= 24 && on.0 > off.0, "{on:?} {off:?}");
}

#[test]
fn dust_shows_inside_a_beam_with_air_lift() {
    // A subject, so the beam lifts one clean step and leaves the top tone to the motes.
    let beam = beam_wall(true, true);
    let dust = DustMotes {
        enabled: true,
        count: 40,
        ..DustMotes::default()
    };
    let dusty = dusty_beam_wall(true, true, dust);
    let pairs = || {
        dusty
            .as_bytes()
            .chunks(4)
            .zip(beam.as_bytes().chunks(4))
            .map(|(a, b)| (a[0], b[0]))
    };
    assert!(pairs().all(|(a, b)| a >= b));
    let shown = pairs().filter(|(a, b)| a > b).count();
    let in_beam = pairs().filter(|p| *p == (230, 170)).count();
    assert!(shown >= 32 && in_beam >= 16, "{shown} {in_beam}");
}

#[test]
fn transparent_dust_lifts_nothing_with_air_lift() {
    let mut dust = DustMotes {
        enabled: true,
        count: 40,
        ..DustMotes::default()
    };
    dust.color.a = 0;
    assert_eq!(
        dusty_beam_wall(true, true, dust).as_bytes(),
        beam_wall(true, true).as_bytes()
    );
}
