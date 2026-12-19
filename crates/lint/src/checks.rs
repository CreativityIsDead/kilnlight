//! Integer-only pixel-art checks; grid detection rescans runs to avoid retaining an unbounded region list.

use crate::report::{CheckId, CheckResult, MAX_REGIONS, Region};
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

#[derive(Default)]
struct Findings {
    measured: u64,
    regions: Vec<Region>,
}

impl Findings {
    fn record(&mut self, region: Region) {
        self.measured += 1;
        let key = (region.frame, region.y, region.x);
        if self.regions.len() == MAX_REGIONS
            && self
                .regions
                .last()
                .is_some_and(|last| key >= (last.frame, last.y, last.x))
        {
            return;
        }
        let index = self.regions.partition_point(|r| (r.frame, r.y, r.x) <= key);
        self.regions.insert(index, region);
        self.regions.truncate(MAX_REGIONS);
    }

    fn result(self, id: CheckId, threshold: u64) -> CheckResult {
        CheckResult::measured(id, self.measured, threshold, self.regions)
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
    let mut bad = Findings::default();
    for (f, x, y) in frames.cells() {
        let pixel = frames.px(f, x, y);
        if pixel[3] != 0 && !rgb.contains(&[pixel[0], pixel[1], pixel[2]]) {
            bad.record(dot(f, x, y));
        }
    }
    bad.result(CheckId::PaletteFit, 0)
}

/// Visible pixels whose eight neighbours inside the frame are all transparent.
pub(crate) fn stray_pixel(frames: Frames) -> CheckResult {
    let lonely = |f: usize, x: u32, y: u32| {
        (y.saturating_sub(1)..=(y + 1).min(frames.height - 1)).all(|ny| {
            (x.saturating_sub(1)..=(x + 1).min(frames.width - 1))
                .all(|nx| (nx, ny) == (x, y) || !frames.visible(f, nx, ny))
        })
    };
    let mut bad = Findings::default();
    for (f, x, y) in frames.cells() {
        if frames.visible(f, x, y) && lonely(f, x, y) {
            bad.record(dot(f, x, y));
        }
    }
    bad.result(CheckId::StrayPixel, 0)
}

/// 4-connected areas of one visible RGBA colour with at least [`FLAT_MIN_AREA`] pixels and a bounding box of at
/// least [`FLAT_MIN_SIDE`] on each side. O(pixels) per frame with one reused visited buffer.
pub(crate) fn flat_region(frames: Frames) -> CheckResult {
    let (w, h) = (frames.width, frames.height);
    let mut seen = vec![false; w as usize * h as usize];
    let mut stack = Vec::new();
    let mut found = Findings::default();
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
                found.record(Region {
                    frame: f,
                    x: x0,
                    y: y0,
                    w: bw,
                    h: bh,
                });
            }
        }
    }
    found.result(CheckId::FlatRegion, 0)
}

/// Runs of one RGBA colour along rows and columns that touch neither frame edge (edge runs depend on where the
/// sprite sits, not on its pixel size).
fn for_each_interior_run(frames: Frames, mut visit: impl FnMut(u32, Region)) {
    for f in 0..frames.count {
        for y in 0..frames.height {
            let mut start = 0;
            for x in 1..=frames.width {
                if x == frames.width || frames.px(f, x, y) != frames.px(f, start, y) {
                    if start > 0 && x < frames.width {
                        visit(
                            x - start,
                            Region {
                                frame: f,
                                x: start,
                                y,
                                w: x - start,
                                h: 1,
                            },
                        );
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
                        visit(
                            y - start,
                            Region {
                                frame: f,
                                x,
                                y: start,
                                w: 1,
                                h: y - start,
                            },
                        );
                    }
                    start = y;
                }
            }
        }
    }
}

/// `[pixel_scale, off_grid]`. The block size is the largest k in 2..=[`GRID_MAX_SCALE`] that divides at least
/// [`GRID_SHARE_PERCENT`]% of interior runs; `pixel_scale` measures it (1 if none). `off_grid` counts runs k does
/// not divide and is skipped when k = 1. Both are skipped with fewer than [`GRID_MIN_RUNS`] interior runs.
pub(crate) fn pixel_grid(frames: Frames) -> [CheckResult; 2] {
    let mut run_count = 0;
    let mut fits = [0usize; GRID_MAX_SCALE as usize - 1];
    for_each_interior_run(frames, |length, _| {
        run_count += 1;
        for k in 2..=GRID_MAX_SCALE {
            if length % k == 0 {
                fits[(k - 2) as usize] += 1;
            }
        }
    });
    if run_count < GRID_MIN_RUNS {
        return [
            CheckResult::skipped(CheckId::PixelScale),
            CheckResult::skipped(CheckId::OffGrid),
        ];
    }
    let block = (2..=GRID_MAX_SCALE)
        .rev()
        .find(|k| fits[(k - 2) as usize] * 100 >= run_count * GRID_SHARE_PERCENT);
    let scale = CheckResult::measured(
        CheckId::PixelScale,
        u64::from(block.unwrap_or(1)),
        1,
        Vec::new(),
    );
    let Some(k) = block else {
        return [scale, CheckResult::skipped(CheckId::OffGrid)];
    };
    let mut off = Findings::default();
    for_each_interior_run(frames, |length, region| {
        if length % k != 0 {
            off.record(region);
        }
    });
    [scale, off.result(CheckId::OffGrid, 0)]
}
