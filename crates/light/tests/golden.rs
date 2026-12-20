//! Lit renders must match the committed PNGs byte for byte on every OS.
//! Regenerate with `KILN_BLESS=1 cargo test -p kilnlight-light --test golden`, then look at the PNGs before committing.

use kilnlight_core::color::Rgba8;
use kilnlight_core::document::{Document, Frame};
use kilnlight_core::lights::{KeyLight, Lights, PointLight};
use kilnlight_core::ops::{Op, apply};
use kilnlight_core::palette::Palette;
use kilnlight_core::pixels::PixelBuffer;
use kilnlight_io::png::encode_png;
use kilnlight_io::project::load_project;
use kilnlight_light::render::render_lit;
use std::path::Path;

fn hex(h: &str) -> Rgba8 {
    Rgba8::parse_hex(h).unwrap()
}

/// 16 x 16 frames, one layer whose every frame holds a disc of radius 7, and a 4-colour ramp palette.
fn disc_doc(frames: usize) -> Document {
    let mut doc = Document::new(16, 16).unwrap();
    doc.frames = vec![Frame { duration_ms: 100 }; frames];
    doc = apply(
        &doc,
        &Op::AddLayer {
            name: "disc".into(),
            index: None,
        },
    )
    .unwrap();
    doc.palette = Palette::new(
        ["#1a1c2c", "#5d275d", "#b13e53", "#ef7d57"]
            .map(hex)
            .to_vec(),
    )
    .unwrap();
    let mut px = PixelBuffer::new(16 * frames as u32, 16).unwrap();
    for f in 0..frames as i32 {
        for y in 0..16i32 {
            for x in 0..16i32 {
                if (2 * x - 15).pow(2) + (2 * y - 15).pow(2) <= 15 * 15 {
                    px.set((f * 16 + x) as u32, y as u32, hex("#ef7d57"))
                        .unwrap();
                }
            }
        }
    }
    doc.layers[0].pixels = px;
    doc
}

fn check(scene: &str, doc: &Document) {
    let strip = &render_lit(doc)[0];
    let bytes = encode_png(strip).unwrap();
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("tests/golden/{scene}.png"));
    if std::env::var_os("KILN_BLESS").is_some() {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, &bytes).unwrap();
    }
    let committed = std::fs::read(&path).unwrap_or_default();
    assert!(
        committed == bytes,
        "{scene}.png differs; rerun with KILN_BLESS=1 and review the image"
    );
}

#[test]
fn disc_key_light() {
    let mut doc = disc_doc(1);
    doc.lights = Lights {
        ambient: 48,
        key: Some(KeyLight {
            direction: [-1, 1, 1],
            color: hex("#ffffff"),
            intensity: 255,
        }),
        points: Vec::new(),
        bands: 3,
        ..Lights::default()
    };
    check("disc_key_light", &doc);
}

#[test]
fn author_hint_two_points() {
    let mut doc = disc_doc(2);
    // Hand-built bevel: left half faces left, right half faces right, in both frames.
    let mut n = PixelBuffer::new(32, 16).unwrap();
    for x in 0..32 {
        for y in 0..16 {
            let c = if x % 16 < 8 { "#0180ff" } else { "#ff80ff" };
            n.set(x, y, hex(c)).unwrap();
        }
    }
    doc.layers[0].normals = Some("layers/disc.normals.png".into());
    doc.layers[0].normal_pixels = Some(n);
    doc.lights = Lights {
        ambient: 32,
        key: None,
        points: vec![
            PointLight {
                x: 2,
                y: 4,
                height: 4,
                radius: 14,
                color: hex("#ff8040"),
                intensity: 255,
            },
            PointLight {
                x: 14,
                y: 12,
                height: 3,
                radius: 10,
                color: hex("#4080ff"),
                intensity: 200,
            },
        ],
        bands: 0,
        ..Lights::default()
    };
    check("author_hint_two_points", &doc);
}

use kilnlight_core::lights::{Dither, SnapMode};

fn snap_lights(snap: SnapMode, dither: Dither, bands: u8) -> Lights {
    Lights {
        ambient: 48,
        key: Some(KeyLight {
            direction: [-1, 1, 1],
            color: hex("#ffffff"),
            intensity: 255,
        }),
        bands,
        snap,
        dither,
        ..Lights::default()
    }
}

#[test]
fn disc_oklab() {
    let mut doc = disc_doc(1);
    doc.lights = snap_lights(SnapMode::Oklab, Dither::None, 3);
    check("disc_oklab", &doc);
}

#[test]
fn disc_ramp_bayer4() {
    let mut doc = disc_doc(1);
    doc.ramps.insert("ember".into(), vec![0, 1, 2, 3]);
    doc.lights = snap_lights(SnapMode::Ramp, Dither::Bayer4, 4);
    check("disc_ramp_bayer4", &doc);
}

/// 16x16: "wall" (layer 0, opaque, depth 200) and a 3x8 "post" (depth 40, caster) at x 10..=12, y 4..=11; key from +x.
fn shadow_doc() -> Document {
    let mut doc = Document::new(16, 16).unwrap();
    for name in ["wall", "post"] {
        doc = apply(
            &doc,
            &Op::AddLayer {
                name: name.into(),
                index: None,
            },
        )
        .unwrap();
    }
    doc.palette = Palette::new(
        ["#1a1c2c", "#5d275d", "#b13e53", "#ef7d57"]
            .map(hex)
            .to_vec(),
    )
    .unwrap();
    doc.layers[0].pixels =
        PixelBuffer::from_raw(16, 16, [0xef, 0x7d, 0x57, 255].repeat(256)).unwrap();
    let mut post = PixelBuffer::new(16, 16).unwrap();
    for y in 4..=11 {
        for x in 10..=12 {
            post.set(x, y, hex("#1a1c2c")).unwrap();
        }
    }
    doc.layers[1].pixels = post;
    doc.layers[0].depth = 200;
    doc.layers[1].depth = 40;
    doc.layers[1].casts_shadow = true;
    doc.lights = Lights {
        ambient: 64,
        bands: 4,
        key: Some(KeyLight {
            direction: [127, 0, 64],
            color: hex("#ffffff"),
            intensity: 255,
        }),
        shadows: kilnlight_core::lights::ShadowConfig {
            enabled: true,
            max_distance: 64,
            strength: 255,
        },
        ..Lights::default()
    };
    doc
}

#[test]
fn shadows_on() {
    let doc = shadow_doc();
    doc.validate().unwrap();
    check("shadows_on", &doc);
}

/// 16x16 disc on a far layer (depth 240, hazed, the layer the PNG shows) plus a small near square (depth 10).
fn haze_doc() -> Document {
    let mut doc = disc_doc(1);
    doc = apply(
        &doc,
        &Op::AddLayer {
            name: "near".into(),
            index: None,
        },
    )
    .unwrap();
    let mut sq = PixelBuffer::new(16, 16).unwrap();
    for y in 6..10 {
        for x in 6..10 {
            sq.set(x, y, hex("#b13e53")).unwrap();
        }
    }
    doc.layers[1].pixels = sq;
    doc.layers[0].depth = 240;
    doc.layers[1].depth = 10;
    doc.lights = Lights {
        ambient: 48,
        bands: 3,
        key: Some(KeyLight {
            direction: [-1, 1, 1],
            color: hex("#ffffff"),
            intensity: 255,
        }),
        haze: kilnlight_core::lights::DepthHaze {
            enabled: true,
            color: hex("#5d275d"),
            near: 64,
            far: 224,
            max_strength: 200,
            bands: 3,
        },
        ..Lights::default()
    };
    doc
}

#[test]
fn haze_on() {
    let doc = haze_doc();
    doc.validate().unwrap();
    check("haze_on", &doc);
    let mut plain = doc.clone();
    plain.lights.haze.enabled = false;
    let (on, off) = (render_lit(&doc), render_lit(&plain));
    assert_eq!(on[1], off[1], "the near layer is not hazed");
    assert_ne!(on[0], off[0], "the far layer is hazed");
}

/// 16×16, three layers: l0 "back" (depth 200, opaque #b13e53), l1 "mask" (depth 0, hidden, aperture: opening x = 4,
/// y 6..=9), l2 "bar" (depth 10, caster: x = 10, y 5..=7). A banded beam from the left edge of row 8.
fn shafts_doc() -> Document {
    let mut doc = Document::new(16, 16).unwrap();
    for name in ["back", "mask", "bar"] {
        doc = apply(
            &doc,
            &Op::AddLayer {
                name: name.into(),
                index: None,
            },
        )
        .unwrap();
    }
    doc.palette = Palette::new(
        ["#1a1c2c", "#5d275d", "#b13e53", "#ef7d57"]
            .map(hex)
            .to_vec(),
    )
    .unwrap();
    let fill = |f: &dyn Fn(u32, u32) -> Option<Rgba8>| {
        let mut p = PixelBuffer::new(16, 16).unwrap();
        for y in 0..16 {
            for x in 0..16 {
                if let Some(c) = f(x, y) {
                    p.set(x, y, c).unwrap();
                }
            }
        }
        p
    };
    doc.layers[0].pixels = fill(&|_, _| Some(hex("#b13e53")));
    doc.layers[1].pixels = fill(&|x, y| (x == 4 && (6..=9).contains(&y)).then(|| hex("#ffffff")));
    doc.layers[2].pixels = fill(&|x, y| (x == 10 && (5..=7).contains(&y)).then(|| hex("#1a1c2c")));
    doc.layers[0].depth = 200;
    doc.layers[1].depth = 0;
    doc.layers[1].is_aperture_mask = true;
    doc.layers[1].visible = false;
    doc.layers[2].depth = 10;
    doc.layers[2].casts_shadow = true;
    doc.lights = Lights {
        ambient: 48,
        bands: 3,
        shafts: vec![kilnlight_core::lights::LightShaft {
            origin: [0, 8],
            direction: [1, 0],
            spread: 25,
            length: 15,
            color: hex("#ef7d57"),
            intensity: 255,
            bands: 3,
            depth_range: [100, 255],
        }],
        ..Lights::default()
    };
    doc
}

#[test]
fn shafts_on() {
    let doc = shafts_doc();
    doc.validate().unwrap();
    check("shafts_on", &doc);
    let mut plain = doc.clone();
    plain.lights.shafts.clear();
    let (on, off) = (render_lit(&doc), render_lit(&plain));
    assert_ne!(on[0], off[0], "the back layer carries the beam");
    assert_eq!(
        (&on[1], &on[2]),
        (&off[1], &off[2]),
        "mask and bar are outside the range"
    );
}

fn conservatory_doc() -> Document {
    let mut doc = Document::new(32, 20).unwrap();
    for name in ["far-wall", "roof", "plants", "aperture"] {
        doc = apply(
            &doc,
            &Op::AddLayer {
                name: name.into(),
                index: None,
            },
        )
        .unwrap();
    }
    let mut wall = PixelBuffer::new(32, 20).unwrap();
    let mut roof = PixelBuffer::new(32, 20).unwrap();
    let mut plants = PixelBuffer::new(32, 20).unwrap();
    for y in 0..20 {
        for x in 0..32 {
            wall.set(x, y, hex("#20354a")).unwrap();
            if y == 1 || y == 2 {
                roof.set(x, y, hex("#7da6b8")).unwrap();
            }
            if (5..=14).contains(&y) && ((6..=11).contains(&x) || (20..=25).contains(&x)) {
                plants.set(x, y, hex("#88a96a")).unwrap();
            }
        }
    }
    doc.layers[0].pixels = wall;
    doc.layers[1].pixels = roof;
    doc.layers[2].pixels = plants;
    doc.layers[3].pixels = PixelBuffer::new(32, 20).unwrap();
    doc.layers[0].depth = 220;
    doc.layers[1].depth = 120;
    doc.layers[1].is_aperture_mask = true;
    doc.layers[1].casts_shadow = true;
    doc.layers[2].depth = 40;
    doc.layers[2].casts_shadow = true;
    doc.lights = Lights {
        ambient: 64,
        bands: 3,
        key: Some(KeyLight {
            direction: [-1, 1, 1],
            color: hex("#edf1df"),
            intensity: 220,
        }),
        shadows: kilnlight_core::lights::ShadowConfig {
            enabled: true,
            max_distance: 64,
            strength: 160,
        },
        haze: kilnlight_core::lights::DepthHaze {
            enabled: true,
            color: hex("#7da6b8"),
            near: 80,
            far: 220,
            max_strength: 100,
            bands: 2,
        },
        shafts: vec![kilnlight_core::lights::LightShaft {
            origin: [0, 2],
            direction: [1, 1],
            spread: 18,
            length: 300,
            color: hex("#edf1df"),
            intensity: 160,
            bands: 3,
            depth_range: [80, 255],
        }],
        dust: kilnlight_core::lights::DustMotes {
            enabled: true,
            count: 48,
            seed: 1405,
            color: hex("#edf1df"),
            size: 1,
            depth_range: [80, 255],
        },
        ..Lights::default()
    };
    doc.validate().unwrap();
    doc
}

fn clocktower_doc() -> Document {
    let mut doc = Document::new(32, 24).unwrap();
    for name in ["far-roofs", "tower", "clock", "gears"] {
        doc = apply(
            &doc,
            &Op::AddLayer {
                name: name.into(),
                index: None,
            },
        )
        .unwrap();
    }
    for y in 7..24 {
        for x in 0..32 {
            doc.layers[0].pixels.set(x, y, hex("#26324a")).unwrap();
        }
    }
    for y in 2..22 {
        let half_width = match y {
            2 => 3,
            3..=4 => 5,
            5..=6 => 7,
            7..=20 => 9,
            _ => 6,
        };
        for x in (16 - half_width)..(16 + half_width) {
            if x >= 0 && x < 32 {
                doc.layers[1]
                    .pixels
                    .set(x as u32, y, hex("#8a4d3f"))
                    .unwrap();
            }
        }
    }
    for y in 2..22 {
        let left = match y {
            2 => 13,
            3 => 12,
            4 => 11,
            5 => 10,
            6 => 9,
            7..=20 => 8,
            _ => 10,
        };
        let right = match y {
            2 => 18,
            3 => 19,
            4 => 20,
            5 => 21,
            6 => 22,
            7..=20 => 23,
            _ => 21,
        };
        doc.layers[1].pixels.set(left, y, hex("#26324a")).unwrap();
        doc.layers[1].pixels.set(right, y, hex("#26324a")).unwrap();
    }
    for y in 6..18 {
        for x in 8..24 {
            let dx = x as i32 - 15;
            let dy = y as i32 - 12;
            if dx * dx + dy * dy <= 42 {
                doc.layers[2].pixels.set(x, y, hex("#f6e8a3")).unwrap();
            }
        }
    }
    for y in 7..17 {
        for x in 9..23 {
            let dx = x as i32 - 15;
            let dy = y as i32 - 12;
            if dx.abs() == 0 || dy == 0 {
                doc.layers[2].pixels.set(x, y, hex("#26324a")).unwrap();
            }
            if dy.abs() == dx.abs() && dy > 0 && dx > 0 {
                doc.layers[2].pixels.set(x, y, hex("#26324a")).unwrap();
            }
        }
    }
    doc.layers[2].pixels.set(15, 7, hex("#26324a")).unwrap();
    doc.layers[2].pixels.set(15, 8, hex("#26324a")).unwrap();
    doc.layers[2].pixels.set(16, 9, hex("#26324a")).unwrap();
    doc.layers[2].pixels.set(17, 10, hex("#26324a")).unwrap();
    doc.layers[2].pixels.set(18, 11, hex("#26324a")).unwrap();
    doc.layers[2].pixels.set(19, 11, hex("#26324a")).unwrap();
    for y in 17..20 {
        for x in 6..26 {
            let dx = x as i32 - 16;
            let dy = y as i32 - 18;
            if dx * dx + dy * dy <= 16 {
                doc.layers[3].pixels.set(x, y, hex("#4a6f88")).unwrap();
            }
        }
    }
    doc.layers[0].depth = 220;
    doc.layers[1].depth = 150;
    doc.layers[1].casts_shadow = true;
    doc.layers[2].depth = 100;
    doc.layers[2].is_emissive = true;
    doc.layers[3].depth = 90;
    doc.lights = Lights {
        ambient: 64,
        bands: 3,
        key: Some(KeyLight {
            direction: [-1, 1, 1],
            color: hex("#f6e8a3"),
            intensity: 220,
        }),
        haze: kilnlight_core::lights::DepthHaze {
            enabled: true,
            color: hex("#7f8fa3"),
            near: 80,
            far: 220,
            max_strength: 100,
            bands: 2,
        },
        bloom: kilnlight_core::lights::BloomConfig {
            enabled: true,
            radius: 5,
            intensity: 180,
            bands: 3,
            threshold: 120,
            emissive_indices: vec![],
        },
        shadows: kilnlight_core::lights::ShadowConfig {
            enabled: true,
            max_distance: 64,
            strength: 160,
        },
        ..Lights::default()
    };
    doc.validate().unwrap();
    doc
}

#[test]
fn conservatory_golden() {
    check("conservatory", &conservatory_doc());
}

#[test]
fn clocktower_golden() {
    check("clocktower", &clocktower_doc());
}

fn demo_project(name: &str) -> Document {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../web/demos")
        .join(name);
    load_project(&path).unwrap()
}

#[test]
fn conservatory_demo_matches_golden() {
    check("conservatory-demo", &demo_project("conservatory"));
}

#[test]
fn clocktower_demo_matches_golden() {
    check("clocktower-demo", &demo_project("clocktower"));
}

/// 16×16 wall with a 4×4 emissive block; bloom is visible on the farther wall layer.
fn bloom_doc() -> Document {
    let mut doc = Document::new(16, 16).unwrap();
    for name in ["wall", "lamp"] {
        doc = apply(
            &doc,
            &Op::AddLayer {
                name: name.into(),
                index: None,
            },
        )
        .unwrap();
    }
    doc.palette = Palette::new(
        ["#1a1c2c", "#5d275d", "#b13e53", "#ef7d57"]
            .map(hex)
            .to_vec(),
    )
    .unwrap();
    let mut wall = PixelBuffer::new(16, 16).unwrap();
    let mut lamp = PixelBuffer::new(16, 16).unwrap();
    for y in 0..16 {
        for x in 0..16 {
            wall.set(x, y, hex("#5d275d")).unwrap();
            if (6..=9).contains(&x) && (6..=9).contains(&y) {
                lamp.set(x, y, hex("#ef7d57")).unwrap();
            }
        }
    }
    doc.layers[0].pixels = wall;
    doc.layers[1].pixels = lamp;
    doc.layers[0].depth = 200;
    doc.layers[1].depth = 100;
    doc.layers[1].is_emissive = true;
    doc.lights = Lights {
        ambient: 255,
        bloom: kilnlight_core::lights::BloomConfig {
            enabled: true,
            radius: 2,
            intensity: 255,
            bands: 3,
            threshold: 0,
            emissive_indices: vec![],
        },
        ..Lights::default()
    };
    doc
}

#[test]
fn bloom_on() {
    let doc = bloom_doc();
    doc.validate().unwrap();
    check("bloom_on", &doc);
    let mut plain = doc.clone();
    plain.lights.bloom.enabled = false;
    let (on, off) = (render_lit(&doc), render_lit(&plain));
    assert_ne!(on[0], off[0], "the wall carries the glow");
    assert_eq!(on[1], off[1], "the lamp layer is unchanged");
}
