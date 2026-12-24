//! The opt-in fields that scenes with a `look` set: `soft_pools` and `shade_floor`.

use kilnlight_core::{
    color::Rgba8,
    document::Document,
    lights::{KeyLight, Lights, PointLight, SnapMode},
    palette::Palette,
    pixels::PixelBuffer,
};
use kilnlight_light::render::render_lit;

const TONES: [u8; 5] = [30, 70, 110, 170, 230];

/// Five columns, one per ramp tone, `width` pixels each, on one layer.
fn doc(width: u32, lights: Lights) -> Document {
    let mut doc = Document::new(width * 5, 32).unwrap();
    doc.palette = Palette::new(TONES.map(|v| Rgba8 { r: v, g: v, b: v, a: 255 }).to_vec()).unwrap();
    doc.ramps.insert("grey".into(), vec![0, 1, 2, 3, 4]);
    let mut px = PixelBuffer::new(width * 5, 32).unwrap();
    for y in 0..32 {
        for x in 0..width * 5 {
            let v = TONES[(x / width) as usize];
            px.set(x, y, Rgba8 { r: v, g: v, b: v, a: 255 }).unwrap();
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
    let white = Rgba8 { r: 255, g: 255, b: 255, a: 255 };
    Lights {
        ambient,
        key: key.map(|intensity| KeyLight { direction: [0, 0, 1], color: white, intensity }),
        snap: SnapMode::Ramp,
        ..Lights::default()
    }
}

/// The lit tone of each column in row 0.
fn columns(width: u32, lights: Lights) -> Vec<u8> {
    let lit = render_lit(&doc(width, lights));
    (0..5).map(|i| lit[0].get(i * width + width / 2, 0).unwrap().r).collect()
}

#[test]
fn shade_floor_keeps_three_tones_in_the_dark() {
    let off = columns(4, lights(40, None));
    assert_eq!(off, [30, 30, 30, 30, 70]);
    let on = columns(4, Lights { shade_floor: true, ..lights(40, None) });
    assert_eq!(on, [30, 70, 70, 110, 110]);
}

#[test]
fn with_shade_floor_the_key_sets_the_highlights() {
    let at = |key| columns(4, Lights { shade_floor: true, ..lights(255 - key, Some(key)) });
    let (weak, strong) = (at(40), at(200));
    assert!(weak[4] < strong[4], "{weak:?} {strong:?}");
}

#[test]
fn a_soft_pool_has_a_broken_edge_and_lifts_its_heart() {
    let pool = PointLight { x: 40, y: 16, height: 20, radius: 40, color: Rgba8 { r: 255, g: 255, b: 255, a: 255 }, intensity: 255 };
    let base = Lights { points: vec![pool], ..lights(120, None) };
    let hard = render_lit(&doc(16, base.clone()));
    let soft = render_lit(&doc(16, Lights { soft_pools: true, ..base }));
    // The heart is one step above what the light alone gives.
    assert!(soft[0].get(40, 16).unwrap().r > hard[0].get(40, 16).unwrap().r);
    // Far from the light nothing changes.
    assert_eq!(soft[0].get(79, 0), hard[0].get(79, 0));
    // The edge is broken: inside one material's column, some row changes tone more than once.
    let broken = (0..32).any(|y| {
        (0..5).any(|c| {
            let row: Vec<u8> = (c * 16..c * 16 + 16).map(|x| soft[0].get(x, y).unwrap().r).collect();
            row.windows(2).filter(|w| w[0] != w[1]).count() >= 2
        })
    });
    assert!(broken);
}
