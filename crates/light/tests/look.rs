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
fn a_soft_pool_fades_without_a_ring() {
    let pool = PointLight { x: 128, y: 16, height: 40, radius: 120, color: Rgba8 { r: 255, g: 255, b: 255, a: 255 }, intensity: 255 };
    // One tone, 256 wide, in the dark: every change of tone is the light's.
    let mut wall = doc(52, Lights { points: vec![pool], bands: 2, soft_pools: true, ..lights(100, None) });
    let (w, h) = (wall.layers[0].pixels.width(), 32);
    for y in 0..h {
        for x in 0..w {
            wall.layers[0].pixels.set(x, y, Rgba8 { r: 110, g: 110, b: 110, a: 255 }).unwrap();
        }
    }
    wall.layers[0].casts_shadow = false;
    let lit = render_lit(&wall);
    let mean = |x0: u32| (0..8).flat_map(|y| (0..8).map(move |x| (x0 + x, 12 + y))).map(|(x, y)| u32::from(lit[0].get(x, y).unwrap().r)).sum::<u32>() / 64;
    let fall: Vec<u32> = (16..=31).map(|i| mean(i * 8)).collect();
    // Brighter at the heart than painted, never brighter further out, and no jump of a whole ramp step.
    assert!(fall[0] > 110, "{fall:?}");
    assert!(fall.windows(2).all(|p| p[1] <= p[0] && p[0] - p[1] < 40), "{fall:?}");
    assert!(fall[15] < fall[0] / 2, "{fall:?}");
    // The opt-in only: without it the same light keeps its bands.
    wall.lights.soft_pools = false;
    let hard = render_lit(&wall);
    let tones: std::collections::BTreeSet<u8> = (128..248).map(|x| hard[0].get(x, 16).unwrap().r).collect();
    assert!(tones.len() <= 3);
}
