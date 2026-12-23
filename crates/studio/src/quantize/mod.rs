pub mod clean;
pub mod grid;
pub mod pool;

use crate::error::StudioError;
use grid::GridGuess;
use kilnlight_core::lights::SnapMode;
use kilnlight_core::palette::Palette;
use kilnlight_core::pixels::PixelBuffer;
use kilnlight_light::color_oklab::{nearest_oklab, srgb_to_oklab};
use serde::Serialize;

pub type Idx = Option<u8>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Options {
    pub target: [u32; 2],
    pub grid: Option<u32>,
    pub outline: bool,
    pub clean: bool,
    pub min_island: u32,
    pub snap: SnapMode,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            target: [1, 1],
            grid: None,
            outline: false,
            clean: true,
            min_island: 4,
            snap: SnapMode::Oklab,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Confidence {
    Ok,
    Low(Vec<&'static str>),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Report {
    pub grid: GridGuess,
    pub input: [u32; 2],
    pub output: [u32; 2],
    pub snapped: u32,
    pub islands_removed: u32,
    pub speckles_fixed: u32,
    pub outline_px: u32,
    pub opaque_px: u32,
    pub stray_px: u32,
    pub confidence: Confidence,
}

/// Snap, detect the pixel grid, mode-pool, then optionally clean. Never averages colours.
///
/// ```
/// use kilnlight_core::{color::Rgba8, palette::Palette, pixels::PixelBuffer};
/// use kilnlight_studio::quantize::{quantize, Options};
/// let mut img = PixelBuffer::new(2, 2).unwrap();
/// let ink = Rgba8 { r: 20, g: 20, b: 20, a: 255 };
/// for y in 0..2 { for x in 0..2 { img.set(x, y, ink).unwrap(); } }
/// let pal = Palette::new(vec![ink, Rgba8 { r: 240, g: 240, b: 240, a: 255 }]).unwrap();
/// let (out, report) = quantize(&img, &pal, None, &Options { target: [2, 2], clean: false, ..Options::default() }).unwrap();
/// assert_eq!((out.width(), report.opaque_px), (2, 4));
/// ```
pub fn quantize(
    input: &PixelBuffer,
    palette: &Palette,
    ramp: Option<&[u8]>,
    opts: &Options,
) -> Result<(PixelBuffer, Report), StudioError> {
    let [tw, th] = opts.target;
    if tw == 0 || th == 0 {
        return Err(StudioError::new(
            "E_QUANTIZE",
            "",
            "target size must be at least 1×1",
            "pass a positive --size or a raster bbox",
        ));
    }
    if palette.colors().is_empty() {
        return Err(StudioError::new(
            "E_QUANTIZE",
            "",
            "palette is empty",
            "pass a palette with at least one opaque colour",
        ));
    }
    if let Some(k) = opts.grid {
        if k == 0 || k > 16 {
            return Err(StudioError::new(
                "E_QUANTIZE",
                "",
                format!("--grid must be 1..=16, got {k}"),
                "omit --grid to detect the block size",
            ));
        }
    }

    let (w, h) = (input.width(), input.height());
    let idx = snap_indices(input, palette, opts.snap)?;
    let snapped = idx.iter().filter(|p| p.is_some()).count() as u32;

    let (guess, clear) = match opts.grid {
        Some(k) => (grid::detect_k(&idx, w, h, k), true),
        None => grid::detect(&idx, w, h),
    };

    // Native-resolution inputs already match the target; pooling by a detected k would erase 1–2 px detail.
    let native = opts.grid.is_none() && [w, h] == [tw, th];
    let (pool_k, pool_ox, pool_oy) = if native {
        (1, 0, 0)
    } else {
        (guess.k, guess.ox, guess.oy)
    };
    let (mut cells, mut cw, mut ch) = pool::mode_pool(&idx, w, h, pool_k, pool_ox, pool_oy);
    if [cw, ch] != [tw, th] {
        cells = pool::remap(&cells, cw, ch, tw, th);
        cw = tw;
        ch = th;
    }

    let before = clean::opaque_px(&cells);
    let protect = protect_indices(palette, ramp);
    let outline = opts.outline.then(|| darkest_index(palette, ramp));
    let stats = if opts.clean {
        clean::clean(&mut cells, cw, ch, opts.min_island, outline, &protect)
    } else {
        clean::CleanStats {
            islands_removed: 0,
            speckles_fixed: 0,
            outline_px: 0,
        }
    };
    let opaque = clean::opaque_px(&cells);
    let stray = clean::stray_px(&cells, cw, ch);

    let mut reasons = Vec::new();
    if opts.grid.is_none() && !clear && !native {
        reasons.push("grid_unclear");
    }
    if stats.islands_removed >= 8 {
        reasons.push("many_islands");
    }
    if opaque < 16 || (tw * th > 0 && opaque * 20 < tw * th) {
        reasons.push("tiny_subject");
    }
    if before > 0 && opaque * 10 < before * 9 {
        reasons.push("silhouette_shrunk");
    }
    let confidence = if reasons.is_empty() {
        Confidence::Ok
    } else {
        Confidence::Low(reasons)
    };

    let pixels = pool::to_pixels(&cells, cw, ch, palette.colors());
    Ok((
        pixels,
        Report {
            grid: guess,
            input: [w, h],
            output: [cw, ch],
            snapped,
            islands_removed: stats.islands_removed,
            speckles_fixed: stats.speckles_fixed,
            outline_px: stats.outline_px,
            opaque_px: opaque,
            stray_px: stray,
            confidence,
        },
    ))
}

pub fn report_json(report: &Report) -> String {
    let mut s = serde_json::to_string_pretty(report).unwrap();
    s.push('\n');
    s
}

fn snap_indices(
    input: &PixelBuffer,
    palette: &Palette,
    snap: SnapMode,
) -> Result<Vec<Idx>, StudioError> {
    let (w, h) = (input.width(), input.height());
    let mut idx = vec![None; (w * h) as usize];
    for y in 0..h {
        for x in 0..w {
            let p = input.get(x, y).unwrap();
            if p.a < 128 {
                continue;
            }
            let i = match snap {
                SnapMode::Rgb => palette.nearest(p),
                SnapMode::Oklab | SnapMode::Ramp => nearest_oklab(palette, p),
            }
            .ok_or_else(|| {
                StudioError::new(
                    "E_QUANTIZE",
                    "",
                    "palette has no opaque colour to snap to",
                    "add an opaque palette entry",
                )
            })?;
            idx[(y * w + x) as usize] = Some(i);
        }
    }
    Ok(idx)
}

fn protect_indices(palette: &Palette, ramp: Option<&[u8]>) -> Vec<u8> {
    if let Some(r) = ramp.filter(|r| !r.is_empty()) {
        let mut v = vec![r[0]];
        if let Some(&last) = r.last() {
            if last != r[0] {
                v.push(last);
            }
        }
        return v;
    }
    vec![darkest_index(palette, None), lightest_index(palette)]
}

fn darkest_index(palette: &Palette, ramp: Option<&[u8]>) -> u8 {
    if let Some(r) = ramp.filter(|r| !r.is_empty()) {
        return r[0];
    }
    lightest_or_darkest(palette, false)
}

fn lightest_index(palette: &Palette) -> u8 {
    lightest_or_darkest(palette, true)
}

fn lightest_or_darkest(palette: &Palette, lightest: bool) -> u8 {
    let mut best_i = 0u8;
    let mut best_l = if lightest { i32::MIN } else { i32::MAX };
    for (i, c) in palette.colors().iter().enumerate() {
        if c.a == 0 {
            continue;
        }
        let l = srgb_to_oklab(*c).l;
        let take = if lightest { l > best_l } else { l < best_l };
        if take {
            best_i = i as u8;
            best_l = l;
        }
    }
    best_i
}
