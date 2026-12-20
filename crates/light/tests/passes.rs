use kilnlight_core::color::Rgba8;
use kilnlight_core::document::{Document, Frame, Layer};
use kilnlight_core::lights::SnapMode;
use kilnlight_core::palette::Palette;
use kilnlight_core::pixels::PixelBuffer;
use kilnlight_light::passes::{FramePass, Pipeline, Scene, band};
use kilnlight_light::render::{render_lit, render_lit_with};
use kilnlight_light::shade::FULL;
use std::cell::RefCell;
use std::rc::Rc;

/// Three 2×2 frames; a visible opaque layer below a hidden layer. Transparent pixels every fifth position.
fn doc3() -> Document {
    let mut doc = Document::new(2, 2).unwrap();
    doc.frames = vec![Frame { duration_ms: 100 }; 3];
    let strip = |seed: u8| {
        let mut px = Vec::new();
        for i in 0..12u8 {
            let a = if i % 5 == 4 { 0 } else { 255 };
            px.extend_from_slice(&[seed.wrapping_add(i * 20), 90, 40, a]);
        }
        PixelBuffer::from_raw(6, 2, px).unwrap()
    };
    doc.layers.push(Layer::new(
        "bottom".into(),
        "layers/bottom.png".into(),
        strip(30),
    ));
    let mut top = Layer::new("top".into(), "layers/top.png".into(), strip(200));
    top.visible = false;
    doc.layers.push(top);
    doc
}

fn pipe(passes: Vec<Box<dyn FramePass>>) -> Pipeline {
    Pipeline {
        shadows: None,
        passes,
    }
}

type FrameLog = Rc<RefCell<Vec<(usize, Vec<bool>)>>>;

struct Record(FrameLog);

impl FramePass for Record {
    fn apply(&self, s: &mut Scene) {
        let visible = s.layers().iter().map(|l| l.meta.visible).collect();
        self.0.borrow_mut().push((s.frame, visible));
    }
}

struct Invert(Option<usize>);

impl FramePass for Invert {
    fn apply(&self, s: &mut Scene) {
        if self.0.is_some_and(|f| f != s.frame) {
            return;
        }
        let (w, h) = (s.width, s.height);
        for l in s.layers_mut() {
            for y in 0..h {
                for x in 0..w {
                    if let (true, Some(c)) = (l.opaque(x, y), l.lit_at(x, y)) {
                        let inv = Rgba8 {
                            r: 255 - c.r,
                            g: 255 - c.g,
                            b: 255 - c.b,
                            a: 255,
                        };
                        l.mix(x, y, inv, 255);
                    }
                }
            }
        }
    }
}

struct Noop;

impl FramePass for Noop {
    fn apply(&self, _: &mut Scene) {}
}

struct Probe {
    mix: Option<(Rgba8, u8)>,
    seen: Rc<RefCell<Vec<(Rgba8, u32)>>>,
}

impl FramePass for Probe {
    fn apply(&self, s: &mut Scene) {
        if s.frame != 0 {
            return;
        }
        let l = &mut s.layers_mut()[0];
        if let Some((c, t)) = self.mix {
            l.mix(0, 0, c, t);
        }
        let px = l.lit_at(0, 0).unwrap();
        let f = l.factor_at(0, 0).unwrap();
        self.seen.borrow_mut().push((px, f));
    }
}

struct Blacken;

impl FramePass for Blacken {
    fn apply(&self, s: &mut Scene) {
        let (w, h) = (s.width, s.height);
        let black = Rgba8 {
            r: 0,
            g: 0,
            b: 0,
            a: 255,
        };
        for l in s.layers_mut() {
            for y in 0..h {
                for x in 0..w {
                    l.mix(x, y, black, 255);
                }
            }
        }
    }
}

#[test]
fn passes_run_once_per_frame_in_order_and_see_hidden_layers() {
    let seen = Rc::new(RefCell::new(Vec::new()));
    let p = pipe(vec![Box::new(Record(seen.clone()))]);
    render_lit_with(&doc3(), &p);
    assert_eq!(
        *seen.borrow(),
        vec![
            (0, vec![true, false]),
            (1, vec![true, false]),
            (2, vec![true, false]),
        ]
    );
}

#[test]
fn a_no_op_pass_keeps_a_multi_frame_render_byte_identical() {
    let doc = doc3();
    assert_eq!(
        render_lit_with(&doc, &pipe(vec![Box::new(Noop)])),
        render_lit(&doc)
    );
}

#[test]
fn invert_changes_only_opaque_pixels_of_its_own_frame() {
    let doc = doc3();
    let plain = render_lit(&doc);
    let out = render_lit_with(&doc, &pipe(vec![Box::new(Invert(Some(1)))]));
    let width = doc.width as usize;
    let strip = doc.strip_width() as usize;
    for (layer, (o, b)) in doc.layers.iter().zip(out.iter().zip(&plain)) {
        let (ob, bb) = (o.as_bytes(), b.as_bytes());
        for y in 0..doc.height as usize {
            for x in 0..strip {
                let i = (y * strip + x) * 4;
                assert_eq!(ob[i + 3], bb[i + 3], "alpha must not change");
                let frame = x / width;
                if frame != 1 || layer.pixels.as_bytes()[i + 3] == 0 {
                    assert_eq!(
                        &ob[i..i + 4],
                        &bb[i..i + 4],
                        "pixel ({x},{y}) must not change"
                    );
                }
            }
        }
    }
    assert_ne!(out, plain);
}

#[test]
fn mix_with_zero_changes_nothing_and_full_white_sets_full_light() {
    let run = |mix: Option<(Rgba8, u8)>| {
        let seen = Rc::new(RefCell::new(Vec::new()));
        let p = pipe(vec![Box::new(Probe {
            mix,
            seen: seen.clone(),
        })]);
        render_lit_with(&doc3(), &p);
        seen.borrow()[0]
    };
    let base = run(None);
    let white = Rgba8 {
        r: 255,
        g: 255,
        b: 255,
        a: 255,
    };
    assert_eq!(run(Some((white, 0))), base);
    let (px, f) = run(Some((white, 255)));
    assert_eq!((px.r, px.g, px.b), (255, 255, 255));
    assert_eq!(f, FULL as u32);
}

#[test]
fn band_zero_is_identity_and_bands_quantise() {
    assert_eq!(band(77, 0), 77);
    assert_eq!(band(100, 2), 128);
}

#[test]
fn ramp_snapping_sees_the_factor_a_pass_changed() {
    let mut doc = Document::new(1, 1).unwrap();
    doc.palette = Palette::new(vec![
        Rgba8 {
            r: 0,
            g: 0,
            b: 0,
            a: 255,
        },
        Rgba8 {
            r: 255,
            g: 255,
            b: 255,
            a: 255,
        },
    ])
    .unwrap();
    doc.ramps.insert("tone".into(), vec![0, 1]);
    doc.lights.snap = SnapMode::Ramp;
    doc.lights.ambient = 255;
    doc.layers.push(Layer::new(
        "a".into(),
        "layers/a.png".into(),
        PixelBuffer::from_raw(1, 1, vec![200, 200, 200, 255]).unwrap(),
    ));
    let plain = render_lit(&doc);
    assert_ne!(plain[0].as_bytes()[..3], [0, 0, 0]);
    let out = render_lit_with(&doc, &pipe(vec![Box::new(Blacken)]));
    assert_eq!(out[0].as_bytes(), &[0, 0, 0, 255]);
}
