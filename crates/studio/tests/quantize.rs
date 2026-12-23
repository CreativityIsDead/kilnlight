use kilnlight_core::color::Rgba8;
use kilnlight_core::document::{Document, Layer};
use kilnlight_core::palette::Palette;
use kilnlight_core::pixels::PixelBuffer;
use kilnlight_core::rng::SplitMix64;
use kilnlight_io::png::{decode_png, encode_png};
use kilnlight_lint::lint::lint_document;
use kilnlight_lint::report::CheckId;
use kilnlight_studio::quantize::{Confidence, Options, quantize};
use std::fs;
use std::path::PathBuf;

fn palette() -> (Palette, Vec<u8>) {
    let colors = vec![
        Rgba8::parse_hex("#1a2433").unwrap(),
        Rgba8::parse_hex("#4a6580").unwrap(),
        Rgba8::parse_hex("#7aa85a").unwrap(),
        Rgba8::parse_hex("#c4b49a").unwrap(),
        Rgba8::parse_hex("#e09040").unwrap(),
        Rgba8::parse_hex("#f8e8a0").unwrap(),
        Rgba8::parse_hex("#f4f0e4").unwrap(),
    ];
    (Palette::new(colors).unwrap(), vec![0, 2, 3, 5, 6])
}

fn opts(w: u32, h: u32) -> Options {
    Options {
        target: [w, h],
        grid: None,
        outline: false,
        clean: true,
        min_island: 4,
        snap: kilnlight_core::lights::SnapMode::Oklab,
    }
}

fn put(buf: &mut PixelBuffer, x: i32, y: i32, c: Rgba8) {
    if x >= 0 && y >= 0 {
        let _ = buf.set(x as u32, y as u32, c);
    }
}

fn ellipse(buf: &mut PixelBuffer, cx: i32, cy: i32, rx: i32, ry: i32, c: Rgba8) {
    for y in (cy - ry)..=(cy + ry) {
        for x in (cx - rx)..=(cx + rx) {
            let dx = x - cx;
            let dy = y - cy;
            if dx * dx * ry * ry + dy * dy * rx * rx <= rx * rx * ry * ry {
                put(buf, x, y, c);
            }
        }
    }
}

fn truth(seed: u64) -> PixelBuffer {
    let mut rng = SplitMix64::new(seed);
    let side = 24 + rng.below(73);
    let (pal, _) = palette();
    let cols = pal.colors();
    let mut img = PixelBuffer::new(side, side).unwrap();
    let cx = (side / 2) as i32;
    let cy = (side / 2 + 2) as i32;
    ellipse(
        &mut img,
        cx,
        cy,
        (side / 3) as i32,
        (side / 4) as i32,
        cols[3],
    );
    ellipse(
        &mut img,
        cx,
        cy - (side / 5) as i32,
        (side / 5) as i32,
        (side / 6) as i32,
        cols[4],
    );
    ellipse(
        &mut img,
        cx - (side / 6) as i32,
        cy - (side / 3) as i32,
        (side / 10).max(2) as i32,
        (side / 8).max(3) as i32,
        cols[4],
    );
    ellipse(
        &mut img,
        cx + (side / 6) as i32,
        cy - (side / 3) as i32,
        (side / 10).max(2) as i32,
        (side / 8).max(3) as i32,
        cols[4],
    );
    ellipse(&mut img, cx - 2, cy - (side / 5) as i32, 1, 1, cols[6]);
    ellipse(&mut img, cx + 2, cy - (side / 5) as i32, 1, 1, cols[6]);
    if seed % 2 == 0 {
        for i in 0..5 {
            ellipse(&mut img, cx + 8, cy + 4 - i * 2, 3, 5, cols[2]);
        }
    }
    img
}

fn upscale(src: &PixelBuffer, k: u32) -> PixelBuffer {
    let mut out = PixelBuffer::new(src.width() * k, src.height() * k).unwrap();
    for y in 0..src.height() {
        for x in 0..src.width() {
            let c = src.get(x, y).unwrap();
            for dy in 0..k {
                for dx in 0..k {
                    let _ = out.set(x * k + dx, y * k + dy, c);
                }
            }
        }
    }
    out
}

fn blur(src: &PixelBuffer) -> PixelBuffer {
    let (w, h) = (src.width(), src.height());
    let mut out = PixelBuffer::new(w, h).unwrap();
    for y in 0..h {
        for x in 0..w {
            let mut r = 0u32;
            let mut g = 0u32;
            let mut b = 0u32;
            let mut a = 0u32;
            let mut n = 0u32;
            for dy in -1i32..=1 {
                for dx in -1i32..=1 {
                    let nx = x as i32 + dx;
                    let ny = y as i32 + dy;
                    if nx < 0 || ny < 0 || nx >= w as i32 || ny >= h as i32 {
                        continue;
                    }
                    let p = src.get(nx as u32, ny as u32).unwrap();
                    r += u32::from(p.r);
                    g += u32::from(p.g);
                    b += u32::from(p.b);
                    a += u32::from(p.a);
                    n += 1;
                }
            }
            let _ = out.set(
                x,
                y,
                Rgba8 {
                    r: (r / n) as u8,
                    g: (g / n) as u8,
                    b: (b / n) as u8,
                    a: (a / n) as u8,
                },
            );
        }
    }
    out
}

fn degrade(clean: &PixelBuffer, seed: u64) -> PixelBuffer {
    let mut rng = SplitMix64::new(seed ^ 0x9e37);
    let up = upscale(clean, 4);
    let blurred = blur(&up);
    let (w, h) = (blurred.width(), blurred.height());
    let mut noisy = PixelBuffer::new(w, h).unwrap();
    for y in 0..h {
        for x in 0..w {
            let p = blurred.get(x, y).unwrap();
            let n = |v: u8, rng: &mut SplitMix64| {
                let d = rng.below(25) as i32 - 12;
                (i32::from(v) + d).clamp(0, 255) as u8
            };
            let mut q = Rgba8 {
                r: n(p.r, &mut rng),
                g: n(p.g, &mut rng),
                b: n(p.b, &mut rng),
                a: p.a,
            };
            if rng.below(100) == 0 {
                q.a = if q.a >= 128 { 0 } else { 255 };
            }
            let _ = noisy.set(x, y, q);
        }
    }
    let mut shifted = PixelBuffer::new(w + 1, h + 1).unwrap();
    for y in 0..h {
        for x in 0..w {
            let _ = shifted.set(x + 1, y + 1, noisy.get(x, y).unwrap());
        }
    }
    shifted
}

fn fixtures() -> Vec<(PixelBuffer, PixelBuffer)> {
    (0..10)
        .map(|i| {
            let t = truth(100 + i);
            let d = degrade(&t, 100 + i);
            (t, d)
        })
        .collect()
}

fn run(
    clean: &PixelBuffer,
    noisy: &PixelBuffer,
) -> (PixelBuffer, kilnlight_studio::quantize::Report) {
    let (pal, ramp) = palette();
    quantize(
        noisy,
        &pal,
        Some(&ramp),
        &opts(clean.width(), clean.height()),
    )
    .unwrap()
}

fn index_of(pal: &Palette, c: Rgba8) -> Option<u8> {
    if c.a < 128 {
        return None;
    }
    pal.colors()
        .iter()
        .position(|p| p.r == c.r && p.g == c.g && p.b == c.b)
        .map(|i| i as u8)
}

#[test]
fn grid_detected() {
    let mut ok = 0;
    for (clean, noisy) in fixtures() {
        let (_, report) = run(&clean, &noisy);
        if report.grid.k == 4 && report.grid.score >= 850 {
            ok += 1;
        }
    }
    assert!(ok >= 9, "k=4 recovered on {ok}/10");
}

#[test]
fn fits_palette_and_alpha() {
    let (pal, _) = palette();
    for (clean, noisy) in fixtures() {
        let (out, _) = run(&clean, &noisy);
        for y in 0..out.height() {
            for x in 0..out.width() {
                let a = out.get(x, y).unwrap().a;
                assert!(a == 0 || a == 255);
            }
        }
        let mut doc = Document::new(out.width(), out.height()).unwrap();
        doc.palette = pal.clone();
        doc.layers
            .push(Layer::new("q".into(), "layers/q.png".into(), out));
        let report = lint_document(&doc).unwrap();
        let pal_fit = report
            .checks
            .iter()
            .find(|c| c.id == CheckId::PaletteFit)
            .unwrap();
        let stray = report
            .checks
            .iter()
            .find(|c| c.id == CheckId::StrayPixel)
            .unwrap();
        assert_eq!(pal_fit.measured, 0);
        assert_eq!(stray.measured, 0);
    }
}

#[test]
fn silhouette_iou() {
    let (pal, _) = palette();
    for (clean, noisy) in fixtures() {
        let (out, _) = run(&clean, &noisy);
        let mut inter = 0u32;
        let mut union = 0u32;
        for y in 0..clean.height() {
            for x in 0..clean.width() {
                let a = clean.get(x, y).unwrap().a >= 128;
                let b = out.get(x, y).unwrap().a >= 128;
                if a && b {
                    inter += 1;
                }
                if a || b {
                    union += 1;
                }
            }
        }
        let iou = if union == 0 {
            1.0
        } else {
            inter as f64 / union as f64
        };
        assert!(iou >= 0.90, "IoU {iou} seed size {}", clean.width());
        let _ = pal;
    }
}

#[test]
fn index_agreement() {
    let (pal, _) = palette();
    for (clean, noisy) in fixtures() {
        let (out, _) = run(&clean, &noisy);
        let mut same = 0u32;
        let mut opaque = 0u32;
        for y in 0..clean.height() {
            for x in 0..clean.width() {
                let t = index_of(&pal, clean.get(x, y).unwrap());
                let o = index_of(&pal, out.get(x, y).unwrap());
                if t.is_some() {
                    opaque += 1;
                    if t == o {
                        same += 1;
                    }
                }
            }
        }
        assert!(
            opaque > 0 && same * 100 >= opaque * 85,
            "agreement {same}/{opaque}"
        );
    }
}

#[test]
fn protects_highlights() {
    let (pal, ramp) = palette();
    let mut img = PixelBuffer::new(16, 16).unwrap();
    let mid = pal.colors()[3];
    let eye = pal.colors()[6];
    for y in 4..12 {
        for x in 4..12 {
            img.set(x, y, mid).unwrap();
        }
    }
    img.set(7, 7, eye).unwrap();
    img.set(8, 7, eye).unwrap();
    img.set(7, 8, eye).unwrap();
    img.set(8, 8, eye).unwrap();
    img.set(2, 2, mid).unwrap();
    let (out, report) = quantize(&img, &pal, Some(&ramp), &opts(16, 16)).unwrap();
    assert_eq!(out.get(7, 7).unwrap(), eye);
    assert_eq!(out.get(8, 8).unwrap(), eye);
    assert_eq!(out.get(2, 2).unwrap().a, 0);
    assert!(report.speckles_fixed + report.islands_removed >= 1);
}

#[test]
fn outline_stays_in_bbox() {
    let (pal, ramp) = palette();
    let mut img = PixelBuffer::new(8, 8).unwrap();
    img.set(0, 0, pal.colors()[3]).unwrap();
    img.set(7, 7, pal.colors()[3]).unwrap();
    let mut o = opts(8, 8);
    o.outline = true;
    o.clean = true;
    let (out, report) = quantize(&img, &pal, Some(&ramp), &o).unwrap();
    assert_eq!((out.width(), out.height()), (8, 8));
    assert!(report.outline_px > 0);
    for y in 0..8 {
        for x in 0..8 {
            let _ = out.get(x, y).unwrap();
        }
    }
}

fn opaque_count(buf: &PixelBuffer) -> u32 {
    let mut n = 0;
    for y in 0..buf.height() {
        for x in 0..buf.width() {
            if buf.get(x, y).unwrap().a >= 128 {
                n += 1;
            }
        }
    }
    n
}

#[test]
fn outline_is_idempotent() {
    let (pal, ramp) = palette();
    let mut img = PixelBuffer::new(16, 16).unwrap();
    let fill = pal.colors()[3];
    for y in 4..12 {
        for x in 4..12 {
            img.set(x, y, fill).unwrap();
        }
    }
    let mut o = opts(16, 16);
    o.outline = true;
    let (first, r1) = quantize(&img, &pal, Some(&ramp), &o).unwrap();
    assert!(r1.outline_px > 0);
    let (second, r2) = quantize(&first, &pal, Some(&ramp), &o).unwrap();
    assert_eq!(r2.outline_px, 0);
    assert_eq!(opaque_count(&first), opaque_count(&second));
}

#[test]
fn native_1x_auto_grid_is_ok() {
    let (pal, ramp) = palette();
    let mut img = PixelBuffer::new(16, 16).unwrap();
    let fill = pal.colors()[3];
    for y in 3..13 {
        for x in 3..13 {
            img.set(x, y, fill).unwrap();
        }
    }
    let (_, report) = quantize(&img, &pal, Some(&ramp), &opts(16, 16)).unwrap();
    match report.confidence {
        Confidence::Ok => {}
        Confidence::Low(reasons) => {
            assert!(!reasons.contains(&"grid_unclear"), "{reasons:?}");
        }
    }
}

#[test]
fn low_confidence_flagged() {
    let (pal, ramp) = palette();
    let mut rng = SplitMix64::new(7);
    let mut img = PixelBuffer::new(32, 32).unwrap();
    for y in 0..32 {
        for x in 0..32 {
            let i = rng.below(pal.colors().len() as u32) as usize;
            img.set(x, y, pal.colors()[i]).unwrap();
        }
    }
    // Non-native target: native 1× auto-grid no longer flags grid_unclear.
    let (_, report) = quantize(&img, &pal, Some(&ramp), &opts(16, 16)).unwrap();
    match report.confidence {
        Confidence::Low(reasons) => assert!(reasons.contains(&"grid_unclear"), "{reasons:?}"),
        Confidence::Ok => panic!("noise should be low confidence"),
    }
}

#[test]
fn deterministic() {
    let (clean, noisy) = fixtures().into_iter().next().unwrap();
    let a = run(&clean, &noisy);
    let b = run(&clean, &noisy);
    assert_eq!(a.0, b.0);
    assert_eq!(a.1, b.1);
}

#[test]
fn golden_organic() {
    let (clean, noisy) = fixtures().into_iter().next().unwrap();
    let (out, _) = run(&clean, &noisy);
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden/organic-clean.png");
    let bytes = encode_png(&out).unwrap();
    if std::env::var_os("KILN_BLESS").is_some() {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, &bytes).unwrap();
    }
    let committed = fs::read(&path).unwrap_or_default();
    assert_eq!(
        committed, bytes,
        "organic-clean.png differs; rerun with KILN_BLESS=1"
    );
    let _ = decode_png(&bytes).unwrap();
}
