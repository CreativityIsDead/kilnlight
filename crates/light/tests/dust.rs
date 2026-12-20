use kilnlight_core::color::Rgba8;
use kilnlight_core::document::{Document, Layer};
use kilnlight_core::lights::DustMotes;
use kilnlight_core::pixels::PixelBuffer;
use kilnlight_light::dust::mote_positions;
use kilnlight_light::render::render_lit;

#[test]
fn positions_are_bounded_and_counted() {
    let cfg = DustMotes {
        count: 25,
        ..DustMotes::default()
    };
    let p = mote_positions(&cfg, 3, 16, 10, None);
    assert_eq!(p.len(), 25);
    assert!(p.iter().all(|&(x, y)| x < 16 && y < 10));
}

#[test]
fn positions_drop_after_eight_rejections() {
    let cfg = DustMotes {
        count: 2048,
        seed: 7,
        ..DustMotes::default()
    };
    let mut energy = vec![0u8; 16 * 10];
    energy[7 * 16 + 3] = 255;
    let p = mote_positions(&cfg, 3, 16, 10, Some(&energy));
    assert!(p.len() < 2048);
    assert!(p.iter().all(|&(x, y)| energy[(y * 16 + x) as usize] != 0));
}

#[test]
fn frame_and_seed_change_positions() {
    let mut cfg = DustMotes {
        count: 25,
        seed: 1,
        ..DustMotes::default()
    };
    assert_ne!(
        mote_positions(&cfg, 0, 16, 10, None),
        mote_positions(&cfg, 1, 16, 10, None)
    );
    cfg.seed = 2;
    assert_ne!(
        mote_positions(
            &DustMotes {
                count: 25,
                seed: 1,
                ..DustMotes::default()
            },
            0,
            16,
            10,
            None
        ),
        mote_positions(&cfg, 0, 16, 10, None)
    );
}

fn scene(cfg: DustMotes) -> Document {
    let mut doc = Document::new(3, 2).unwrap();
    let mut bottom = Layer::new(
        "bottom".into(),
        "layers/bottom.png".into(),
        PixelBuffer::from_raw(3, 2, [255, 0, 0, 255].repeat(6)).unwrap(),
    );
    bottom.depth = 100;
    let mut top = Layer::new(
        "top".into(),
        "layers/top.png".into(),
        PixelBuffer::from_raw(3, 2, [0, 0, 255, 255].repeat(6)).unwrap(),
    );
    top.depth = 200;
    top.visible = true;
    doc.layers = vec![bottom, top];
    doc.lights.dust = cfg;
    doc.validate().unwrap();
    doc
}

#[test]
fn motes_mix_only_topmost_opaque_pixels() {
    let cfg = DustMotes {
        count: 1,
        seed: 0,
        color: Rgba8 {
            r: 255,
            g: 255,
            b: 255,
            a: 128,
        },
        depth_range: [0, 255],
        size: 1,
        enabled: true,
    };
    let mut doc = scene(cfg.clone());
    let (x, y) = mote_positions(&cfg, 0, doc.width, doc.height, None)[0];
    doc.layers[1]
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
    let mut off = doc.clone();
    off.lights.dust.enabled = false;
    let (on, off) = (render_lit(&doc), render_lit(&off));
    for (layer_index, (actual, baseline)) in on.iter().zip(&off).enumerate() {
        for py in 0..doc.height {
            for px in 0..doc.width {
                let changed_target = (px, py) == (x, y) && layer_index == 0;
                let offset = ((py * doc.width + px) * 4) as usize;
                let actual = &actual.as_bytes()[offset..offset + 4];
                let baseline = &baseline.as_bytes()[offset..offset + 4];
                if changed_target {
                    assert_ne!(&actual[..3], &baseline[..3]);
                } else {
                    assert_eq!(actual, baseline);
                }
                assert_eq!(actual[3], baseline[3]);
            }
        }
    }
}

#[test]
fn motes_do_not_change_alpha_or_transparent_pixels() {
    let mut doc = Document::new(2, 1).unwrap();
    let bytes = vec![10, 20, 30, 0, 40, 50, 60, 255];
    let mut layer = Layer::new(
        "a".into(),
        "a.png".into(),
        PixelBuffer::from_raw(2, 1, bytes.clone()).unwrap(),
    );
    layer.depth = 128;
    doc.layers.push(layer);
    doc.lights.dust = DustMotes {
        enabled: true,
        count: 1,
        color: Rgba8 {
            r: 255,
            g: 255,
            b: 255,
            a: 64,
        },
        ..DustMotes::default()
    };
    doc.validate().unwrap();
    let out = render_lit(&doc);
    let src = doc.layers[0].pixels.as_bytes();
    let dst = out[0].as_bytes();
    for i in (0..dst.len()).step_by(4) {
        assert_eq!(dst[i + 3], src[i + 3]);
        if src[i + 3] == 0 {
            assert_eq!(&dst[i..i + 4], &src[i..i + 4]);
        }
    }
}

#[test]
fn dust_is_disabled_without_count_or_energy() {
    let mut doc = scene(DustMotes {
        enabled: false,
        count: 25,
        ..DustMotes::default()
    });
    let base = render_lit(&doc);
    doc.lights.dust.enabled = true;
    doc.lights.dust.count = 0;
    assert_eq!(render_lit(&doc), base);
}
