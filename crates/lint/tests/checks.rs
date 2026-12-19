//! Calibration set: each case must flag or must pass one check. Frames are drawn as text so the intent is visible.

use kilnlight_core::color::Rgba8;
use kilnlight_core::compose::scale;
use kilnlight_core::palette::Palette;
use kilnlight_core::pixels::PixelBuffer;
use kilnlight_lint::lint::lint;
use kilnlight_lint::report::{CheckId, CheckResult, LintReport, MAX_REGIONS, Region, Status};

const INK: [u8; 4] = [20, 20, 40, 255];
const SKIN: [u8; 4] = [230, 180, 140, 255];
const ODD: [u8; 4] = [1, 2, 3, 255];

/// `.` is transparent, `#` ink, `s` skin, `x` a colour outside the palette. Rows must be equal length.
fn art(rows: &[&str]) -> PixelBuffer {
    let data = rows
        .iter()
        .flat_map(|r| r.chars())
        .flat_map(|c| match c {
            '#' => INK,
            's' => SKIN,
            'x' => ODD,
            _ => [0; 4],
        })
        .collect();
    PixelBuffer::from_raw(rows[0].len() as u32, rows.len() as u32, data).unwrap()
}

fn palette() -> Palette {
    Palette::new(
        [INK, SKIN]
            .map(|[r, g, b, a]| Rgba8 { r, g, b, a })
            .to_vec(),
    )
    .unwrap()
}

fn check(report: &LintReport, id: CheckId) -> &CheckResult {
    report.checks.iter().find(|c| c.id == id).unwrap()
}

/// 16 x 16 with no two neighbours alike: every interior run is one pixel long.
fn busy_sprite() -> PixelBuffer {
    let colours = [INK, SKIN, ODD, [90, 30, 30, 255], [30, 90, 30, 255]];
    let data = (0..16u32)
        .flat_map(|y| (0..16u32).flat_map(move |x| colours[((x * 7 + y * 3) % 5) as usize]))
        .collect();
    PixelBuffer::from_raw(16, 16, data).unwrap()
}

#[test]
fn palette_fit_flags_pixels_outside_the_palette() {
    let r = lint(&art(&["#x", "s."]), 2, Some(&palette())).unwrap();
    let c = check(&r, CheckId::PaletteFit);
    assert_eq!((c.status, c.measured), (Status::Fail, 1));
    assert_eq!(
        c.regions,
        [Region {
            frame: 0,
            x: 1,
            y: 0,
            w: 1,
            h: 1
        }]
    );
    assert!(!r.summary.ok);
}

#[test]
fn palette_fit_ignores_transparent_pixels_and_alpha() {
    let mut img = art(&["#.", "s."]);
    img.set(
        0,
        0,
        Rgba8 {
            r: INK[0],
            g: INK[1],
            b: INK[2],
            a: 128,
        },
    )
    .unwrap();
    let c = lint(&img, 2, Some(&palette())).unwrap();
    assert_eq!(check(&c, CheckId::PaletteFit).status, Status::Pass);
}

#[test]
fn palette_fit_is_skipped_without_a_palette() {
    let r = lint(&art(&["x"]), 1, None).unwrap();
    assert_eq!(check(&r, CheckId::PaletteFit).status, Status::Skipped);
}

#[test]
fn palette_fit_caps_regions_but_counts_all_pixels() {
    let row: String = (0..100)
        .map(|x| if x % 2 == 0 { 'x' } else { '.' })
        .collect();
    let report = lint(&art(&[&row]), 100, Some(&palette())).unwrap();
    let result = check(&report, CheckId::PaletteFit);
    assert_eq!(result.measured, 50);
    assert_eq!(result.regions.len(), MAX_REGIONS);
    assert_eq!(result.regions.first().unwrap().x, 0);
    assert_eq!(result.regions.last().unwrap().x, 62);
}

#[test]
fn stray_pixel_flags_an_isolated_dot() {
    let r = lint(&art(&["....", ".#..", "....", "..##"]), 4, None).unwrap();
    let c = check(&r, CheckId::StrayPixel);
    assert_eq!((c.status, c.measured), (Status::Fail, 1));
    assert_eq!(
        c.regions[0],
        Region {
            frame: 0,
            x: 1,
            y: 1,
            w: 1,
            h: 1
        }
    );
}

#[test]
fn stray_pixel_accepts_diagonal_neighbours() {
    let r = lint(&art(&["#..", ".#.", "..#"]), 3, None).unwrap();
    assert_eq!(check(&r, CheckId::StrayPixel).status, Status::Pass);
}

#[test]
fn stray_pixel_does_not_see_across_frame_edges() {
    // Two 2-pixel frames; the pixels touch in the strip but not inside either frame.
    let r = lint(&art(&[".##."]), 2, None).unwrap();
    let c = check(&r, CheckId::StrayPixel);
    assert_eq!(c.measured, 2);
    assert_eq!(
        c.regions[1],
        Region {
            frame: 1,
            x: 0,
            y: 0,
            w: 1,
            h: 1
        }
    );
}

#[test]
fn flat_region_flags_a_large_single_colour_block() {
    let mut rows = vec!["..........".to_string()];
    rows.extend((0..8).map(|_| ".########.".to_string()));
    let rows: Vec<&str> = rows.iter().map(String::as_str).collect();
    let r = lint(&art(&rows), 10, None).unwrap();
    let c = check(&r, CheckId::FlatRegion);
    assert_eq!((c.status, c.measured), (Status::Fail, 1));
    assert_eq!(
        c.regions[0],
        Region {
            frame: 0,
            x: 1,
            y: 1,
            w: 8,
            h: 8
        }
    );
    assert!(r.summary.ok, "info findings do not fail the report");
}

#[test]
fn flat_region_ignores_long_thin_shapes() {
    let line = "#".repeat(64);
    let r = lint(&art(&[&line, &line]), 64, None).unwrap();
    assert_eq!(check(&r, CheckId::FlatRegion).status, Status::Pass);
}

#[test]
fn pixel_scale_detects_upscaled_art() {
    let r = lint(&scale(&busy_sprite(), 2).unwrap(), 32, None).unwrap();
    let c = check(&r, CheckId::PixelScale);
    assert_eq!((c.status, c.measured), (Status::Fail, 2));
    assert_eq!(check(&r, CheckId::OffGrid).status, Status::Pass);
}

#[test]
fn pixel_scale_passes_native_art_and_skips_off_grid() {
    let r = lint(&busy_sprite(), 16, None).unwrap();
    assert_eq!(
        (
            check(&r, CheckId::PixelScale).status,
            check(&r, CheckId::PixelScale).measured
        ),
        (Status::Pass, 1)
    );
    assert_eq!(check(&r, CheckId::OffGrid).status, Status::Skipped);
}

#[test]
fn off_grid_flags_runs_that_break_the_block_size() {
    let mut img = scale(&busy_sprite(), 3).unwrap();
    img.set(
        10,
        10,
        Rgba8 {
            r: 255,
            g: 0,
            b: 255,
            a: 255,
        },
    )
    .unwrap();
    let r = lint(&img, 48, None).unwrap();
    assert_eq!(check(&r, CheckId::PixelScale).measured, 3);
    let c = check(&r, CheckId::OffGrid);
    assert_eq!(c.status, Status::Fail);
    assert!(
        c.regions
            .iter()
            .all(|g| g.x.abs_diff(10) <= 3 && g.y.abs_diff(10) <= 3),
        "{:?}",
        c.regions
    );
}

#[test]
fn grid_checks_are_skipped_with_too_few_runs() {
    let r = lint(&art(&["..", ".#"]), 2, None).unwrap();
    assert_eq!(check(&r, CheckId::PixelScale).status, Status::Skipped);
    assert_eq!(check(&r, CheckId::OffGrid).status, Status::Skipped);
}
