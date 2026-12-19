//! The individual checks. Each scans every frame of a strip once; all maths is integer.

use crate::report::{CheckId, CheckResult, Region};
use kilnlight_core::palette::Palette;
use kilnlight_core::pixels::PixelBuffer;
use std::collections::BTreeSet;

/// A flat region needs at least this many pixels.
pub const FLAT_MIN_AREA: u32 = 64;
/// A flat region's bounding box must be at least this wide and this tall.
pub const FLAT_MIN_SIDE: u32 = 8;
/// Fewer interior runs than this is too little evidence for the grid checks.
pub const GRID_MIN_RUNS: usize = 16;
/// Share of interior runs (percent) that must be multiples of a block size for it to count as the grid.
pub const GRID_SHARE_PERCENT: usize = 90;
/// Largest block size the grid checks look for.
pub const GRID_MAX_SCALE: u32 = 8;

/// A strip of `count` frames, each `width` x `height`, laid side by side.
#[derive(Clone, Copy)]
pub(crate) struct Frames<'a> {
    pub(crate) strip: &'a PixelBuffer,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) count: usize,
}

impl Frames<'_> {
    fn px(&self, frame: usize, x: u32, y: u32) -> [u8; 4] {
        let i =
            (y as usize * self.strip.width() as usize + frame * self.width as usize + x as usize)
                * 4;
        let b = &self.strip.as_bytes()[i..i + 4];
        [b[0], b[1], b[2], b[3]]
    }

    fn visible(&self, frame: usize, x: u32, y: u32) -> bool {
        self.px(frame, x, y)[3] != 0
    }

    fn cells(&self) -> impl Iterator<Item = (usize, u32, u32)> + '_ {
        (0..self.count).flat_map(move |f| {
            (0..self.height).flat_map(move |y| (0..self.width).map(move |x| (f, x, y)))
        })
    }
}

fn dot(frame: usize, x: u32, y: u32) -> Region {
    Region {
        frame,
        x,
        y,
        w: 1,
        h: 1,
    }
}

/// Visible pixels whose RGB matches no visible palette entry. Skipped without a visible palette colour.
pub(crate) fn palette_fit(frames: Frames, palette: Option<&Palette>) -> CheckResult {
    let rgb: BTreeSet<[u8; 3]> = palette
        .into_iter()
        .flat_map(|p| p.colors())
        .filter(|c| c.a != 0)
        .map(|c| [c.r, c.g, c.b])
        .collect();
    if rgb.is_empty() {
        return CheckResult::skipped(CheckId::PaletteFit);
    }
    let bad: Vec<Region> = frames
        .cells()
        .filter(|&(f, x, y)| {
            let p = frames.px(f, x, y);
            p[3] != 0 && !rgb.contains(&[p[0], p[1], p[2]])
        })
        .map(|(f, x, y)| dot(f, x, y))
        .collect();
    CheckResult::measured(CheckId::PaletteFit, bad.len() as u64, 0, bad)
}

/// Visible pixels whose eight neighbours inside the frame are all transparent.
pub(crate) fn stray_pixel(frames: Frames) -> CheckResult {
    let lonely = |f: usize, x: u32, y: u32| {
        (y.saturating_sub(1)..=(y + 1).min(frames.height - 1)).all(|ny| {
            (x.saturating_sub(1)..=(x + 1).min(frames.width - 1))
                .all(|nx| (nx, ny) == (x, y) || !frames.visible(f, nx, ny))
        })
    };
    let bad: Vec<Region> = frames
        .cells()
        .filter(|&(f, x, y)| frames.visible(f, x, y) && lonely(f, x, y))
        .map(|(f, x, y)| dot(f, x, y))
        .collect();
    CheckResult::measured(CheckId::StrayPixel, bad.len() as u64, 0, bad)
}

/// 4-connected areas of one visible RGBA colour with at least [`FLAT_MIN_AREA`] pixels and a bounding box of at
/// least [`FLAT_MIN_SIDE`] on each side. O(pixels) per frame with one reused visited buffer.
pub(crate) fn flat_region(frames: Frames) -> CheckResult {
    let (w, h) = (frames.width, frames.height);
    let mut seen = vec![false; w as usize * h as usize];
    let mut stack = Vec::new();
    let mut found = Vec::new();
    for f in 0..frames.count {
        seen.fill(false);
        for (sy, sx) in (0..h).flat_map(|y| (0..w).map(move |x| (y, x))) {
            let colour = frames.px(f, sx, sy);
            if colour[3] == 0 || seen[(sy * w + sx) as usize] {
                continue;
            }
            seen[(sy * w + sx) as usize] = true;
            stack.push((sx, sy));
            let (mut area, mut x0, mut y0, mut x1, mut y1) = (0u32, sx, sy, sx, sy);
            while let Some((x, y)) = stack.pop() {
                area += 1;
                (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
                let next = [
                    (x.wrapping_sub(1), y),
                    (x + 1, y),
                    (x, y.wrapping_sub(1)),
                    (x, y + 1),
                ];
                for (nx, ny) in next {
                    if nx < w
                        && ny < h
                        && !seen[(ny * w + nx) as usize]
                        && frames.px(f, nx, ny) == colour
                    {
                        seen[(ny * w + nx) as usize] = true;
                        stack.push((nx, ny));
                    }
                }
            }
            let (bw, bh) = (x1 - x0 + 1, y1 - y0 + 1);
            if area >= FLAT_MIN_AREA && bw >= FLAT_MIN_SIDE && bh >= FLAT_MIN_SIDE {
                found.push(Region {
                    frame: f,
                    x: x0,
                    y: y0,
                    w: bw,
                    h: bh,
                });
            }
        }
    }
    CheckResult::measured(CheckId::FlatRegion, found.len() as u64, 0, found)
}

/// Runs of one RGBA colour along rows and columns that touch neither frame edge (edge runs depend on where the
/// sprite sits, not on its pixel size).
fn interior_runs(frames: Frames) -> Vec<(u32, Region)> {
    let mut runs = Vec::new();
    for f in 0..frames.count {
        for y in 0..frames.height {
            let mut start = 0;
            for x in 1..=frames.width {
                if x == frames.width || frames.px(f, x, y) != frames.px(f, start, y) {
                    if start > 0 && x < frames.width {
                        runs.push((
                            x - start,
                            Region {
                                frame: f,
                                x: start,
                                y,
                                w: x - start,
                                h: 1,
                            },
                        ));
                    }
                    start = x;
                }
            }
        }
        for x in 0..frames.width {
            let mut start = 0;
            for y in 1..=frames.height {
                if y == frames.height || frames.px(f, x, y) != frames.px(f, x, start) {
                    if start > 0 && y < frames.height {
                        runs.push((
                            y - start,
                            Region {
                                frame: f,
                                x,
                                y: start,
                                w: 1,
                                h: y - start,
                            },
                        ));
                    }
                    start = y;
                }
            }
        }
    }
    runs
}

/// `[pixel_scale, off_grid]`. The block size is the largest k in 2..=[`GRID_MAX_SCALE`] that divides at least
/// [`GRID_SHARE_PERCENT`]% of interior runs; `pixel_scale` measures it (1 if none). `off_grid` counts runs k does
/// not divide and is skipped when k = 1. Both are skipped with fewer than [`GRID_MIN_RUNS`] interior runs.
pub(crate) fn pixel_grid(frames: Frames) -> [CheckResult; 2] {
    let runs = interior_runs(frames);
    if runs.len() < GRID_MIN_RUNS {
        return [
            CheckResult::skipped(CheckId::PixelScale),
            CheckResult::skipped(CheckId::OffGrid),
        ];
    }
    let block = (2..=GRID_MAX_SCALE).rev().find(|k| {
        let fits = runs.iter().filter(|(len, _)| len % k == 0).count();
        fits * 100 >= runs.len() * GRID_SHARE_PERCENT
    });
    let scale = CheckResult::measured(
        CheckId::PixelScale,
        u64::from(block.unwrap_or(1)),
        1,
        Vec::new(),
    );
    let Some(k) = block else {
        return [scale, CheckResult::skipped(CheckId::OffGrid)];
    };
    let off: Vec<Region> = runs
        .into_iter()
        .filter(|(len, _)| len % k != 0)
        .map(|(_, r)| r)
        .collect();
    [
        scale,
        CheckResult::measured(CheckId::OffGrid, off.len() as u64, 0, off),
    ]
}
