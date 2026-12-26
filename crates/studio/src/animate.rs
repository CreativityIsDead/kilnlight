//! `animate`: a seamless loop of a finished scene. Every frame is the blueprint with some parts, layers or lamps
//! moved by a closed formula of the frame number, built and lit like a still. No frame depends on another, and
//! each formula comes back to its start after the last frame.

use crate::blueprint::{Blueprint, Drawing, Source, Sway};
use crate::build::{build_document, core_err};
use crate::error::StudioError;
use crate::generators::drawing::{ONE, sin_cos};
use crate::generators::prims::SUB;
use crate::hash::fnv1a64;
use kilnlight_core::compose::{crop_frame, flatten, scale};
use kilnlight_core::document::{Document, Frame};
use kilnlight_core::pixels::PixelBuffer;
use kilnlight_io::export::{ExportOptions, export};
use kilnlight_io::gif::encode_gif;
use kilnlight_io::png::MAX_SIDE;
use kilnlight_io::project::{MANIFEST, write_atomic};
use kilnlight_light::render::render_lit;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};
use std::path::Path;

const MAX_BYTES: usize = 64 * 1024;
/// Most pixels held at once: the upscaled frames of the GIF, and the layers of all frames.
const MAX_PIXELS: u64 = 1 << 27;

/// A loop over one blueprint.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Animation {
    /// 1.
    pub schema: u32,
    /// 8..=24.
    pub frames: u8,
    /// How long each frame shows: 20..=1000, a multiple of 10.
    pub duration_ms: u32,
    /// 1..=32.
    pub motions: Vec<Motion>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Motion {
    /// Parts of a drawing swing to one side, back, and to the other side: arms, tails, branches, boats. Sways of
    /// the same part add up in file order: the hand before the arm, the arm before the whole figure.
    Sway {
        /// Id of a layer with a `drawing` source.
        layer: String,
        /// Part ids; parts clipped to them come along. Empty: the whole drawing.
        #[serde(default)]
        parts: Vec<String>,
        /// Degrees at the far end of the swing, -45..=45; positive starts clockwise.
        #[serde(default)]
        turn: i8,
        /// Canvas pixel the turn is about, such as a shoulder. Needed with `turn`.
        #[serde(default)]
        about: Option<[i16; 2]>,
        /// Canvas pixels `[x, y]` moved at the far end, -64..=64.
        #[serde(default, rename = "move")]
        shift: [i8; 2],
        /// Swings per loop, at most a quarter of the frames.
        #[serde(default = "one")]
        cycles: u8,
        /// Head start in degrees, 0..360, so that things do not move in step.
        #[serde(default)]
        phase: u16,
    },
    /// A whole layer runs through the canvas and comes in again on the other side: rain.
    Scroll {
        layer: String,
        /// Canvas widths and heights per loop, -8..=8.
        turns: [i8; 2],
    },
    /// A lamp or fire burns unevenly.
    Flicker {
        /// Place in `lighting.points`, from 0.
        light: usize,
        /// Most the light's `intensity` rises or falls.
        amount: u8,
    },
}

fn one() -> u8 {
    1
}

fn fault(path: String, message: String) -> StudioError {
    StudioError::new(
        "E_MOTION",
        path,
        message,
        "fix the motion file; see docs/STUDIO.md, Loops",
    )
}

fn parse(bytes: &[u8], bp: &Blueprint) -> Result<Animation, Vec<StudioError>> {
    if bytes.len() > MAX_BYTES {
        return Err(vec![fault(
            String::new(),
            format!("the file is over {MAX_BYTES} bytes"),
        )]);
    }
    let anim: Animation =
        serde_json::from_slice(bytes).map_err(|e| vec![fault(String::new(), e.to_string())])?;
    let mut errors = Vec::new();
    let mut check = |ok: bool, path: String, message: &str| {
        if !ok {
            errors.push(fault(path, message.into()));
        }
    };
    check(anim.schema == 1, "/schema".into(), "schema must be 1");
    check(
        (8..=24).contains(&anim.frames),
        "/frames".into(),
        "frames must be 8..=24",
    );
    let canvas = &bp.canvas;
    let area = u64::from(canvas.width).saturating_mul(canvas.height.into());
    let pixels = area.saturating_mul(anim.frames.into());
    let scale2 = u64::from(canvas.export_scale).saturating_pow(2);
    check(
        pixels.saturating_mul(scale2) <= MAX_PIXELS,
        "/frames".into(),
        "width * height * export_scale^2 * frames is over 134217728: lower export_scale, frames or the canvas",
    );
    check(
        pixels.saturating_mul(bp.layers.len() as u64) <= MAX_PIXELS,
        "/frames".into(),
        "width * height * layers * frames is over 134217728: use fewer layers or frames, or a smaller canvas",
    );
    check(
        (20..=1000).contains(&anim.duration_ms) && anim.duration_ms % 10 == 0,
        "/duration_ms".into(),
        "duration_ms must be 20..=1000 and a multiple of 10",
    );
    check(
        (1..=32).contains(&anim.motions.len()),
        "/motions".into(),
        "give 1 to 32 motions",
    );
    for (i, motion) in anim.motions.iter().enumerate() {
        let at = |field: &str| format!("/motions/{i}/{field}");
        let source = |id: &str| bp.layers.iter().find(|l| l.id == id).map(|l| &l.source);
        match motion {
            Motion::Sway {
                layer,
                parts,
                turn,
                about,
                shift,
                cycles,
                phase,
            } => {
                if let Some(Source::Drawing(d)) = source(layer) {
                    for p in parts
                        .iter()
                        .filter(|p| !d.parts.iter().any(|q| q.id == **p))
                    {
                        let ids: Vec<_> = d.parts.iter().map(|q| q.id.as_str()).collect();
                        check(
                            false,
                            at("parts"),
                            &format!("{layer} has no part {p:?}; use: {}", ids.join(", ")),
                        );
                    }
                } else {
                    check(
                        false,
                        at("layer"),
                        &format!("no layer {layer:?} with a drawing"),
                    );
                }
                check(
                    (-45..=45).contains(turn),
                    at("turn"),
                    "turn must be -45..=45",
                );
                check(
                    *turn == 0 || about.is_some(),
                    at("about"),
                    "a turn needs about [x, y]",
                );
                check(
                    shift.iter().all(|v| (-64..=64).contains(v)),
                    at("move"),
                    "move must be -64..=64",
                );
                check(
                    *turn != 0 || *shift != [0, 0],
                    at("turn"),
                    "give turn or move",
                );
                check(
                    *cycles > 0 && u32::from(*cycles) * 4 <= u32::from(anim.frames),
                    at("cycles"),
                    "cycles must be 1 to a quarter of the frames",
                );
                check(*phase < 360, at("phase"), "phase must be 0..360");
            }
            Motion::Scroll { layer, turns } => {
                // Shadows and see-through parts are mixed with what lies under them where they stand.
                let free = match source(layer) {
                    None | Some(Source::GroundShadow { .. }) => false,
                    Some(Source::Drawing(d)) => d.parts.iter().all(|p| p.cover.is_none()),
                    Some(_) => true,
                };
                check(
                    free,
                    at("layer"),
                    &format!("no layer {layer:?} without see-through parts"),
                );
                check(
                    *turns != [0, 0] && turns.iter().all(|v| (-8..=8).contains(v)),
                    at("turns"),
                    "turns must be -8..=8 and not both 0",
                );
            }
            Motion::Flicker { light, amount } => {
                let n = bp.lighting.points.len();
                check(
                    *light < n,
                    at("light"),
                    &format!("the blueprint has {n} point lights"),
                );
                check(*amount > 0, at("amount"), "amount must be at least 1");
            }
        }
    }
    if errors.is_empty() {
        Ok(anim)
    } else {
        Err(errors)
    }
}

/// `amount` times the sine of `degrees`, rounded.
fn wave(amount: i64, degrees: i64) -> i64 {
    (amount * sin_cos(degrees.rem_euclid(360) * 100).0 + ONE / 2).div_euclid(ONE)
}

fn sway(d: &mut Drawing, parts: &[String], sway: Sway) {
    let mut moved = parts.to_vec();
    for p in &mut d.parts {
        // A clip names an earlier part, so one pass finds them all.
        if parts.is_empty()
            || moved.contains(&p.id)
            || p.clip.as_ref().is_some_and(|c| moved.contains(c))
        {
            moved.push(p.id.clone());
            p.sway.push(sway);
        }
    }
}

/// Every pixel moved by `dx, dy`, coming in again on the other side.
fn roll(img: &PixelBuffer, dx: i64, dy: i64) -> PixelBuffer {
    let (w, h) = (img.width() as usize, img.height() as usize);
    let (dx, dy) = (
        dx.rem_euclid(w as i64) as usize,
        dy.rem_euclid(h as i64) as usize,
    );
    let mut data = Vec::with_capacity(w * h * 4);
    for y in 0..h {
        let row = &img.as_bytes()[(y + h - dy) % h * w * 4..][..w * 4];
        let (left, right) = row.split_at((w - dx) * 4);
        data.extend(right);
        data.extend(left);
    }
    PixelBuffer::from_raw(img.width(), img.height(), data).expect("same size")
}

/// Frame `i` as a one-frame document, unlit.
fn frame(
    bp: &Blueprint,
    anim: &Animation,
    i: u8,
    assets: Option<&Path>,
) -> Result<Document, StudioError> {
    let (i, n) = (i64::from(i), i64::from(anim.frames));
    let mut bp = bp.clone();
    for motion in &anim.motions {
        match motion {
            Motion::Sway {
                layer,
                parts,
                turn,
                about,
                shift,
                cycles,
                phase,
            } => {
                let at = 360 * i * i64::from(*cycles) / n + i64::from(*phase);
                let turned = wave(i64::from(*turn) * 100, at);
                let by = shift.map(|v| wave(v.into(), at) * SUB);
                let about = about
                    .unwrap_or([0, 0])
                    .map(|v| i64::from(v) * SUB + SUB / 2);
                let found = bp.layers.iter_mut().find(|l| l.id == *layer);
                if let Some(Source::Drawing(d)) = found.map(|l| &mut l.source) {
                    if turned != 0 || by != [0, 0] {
                        let sin_cos = sin_cos(turned.rem_euclid(36_000));
                        sway(
                            d,
                            parts,
                            Sway {
                                sin_cos,
                                about: about.into(),
                                by: by.into(),
                            },
                        );
                    }
                }
            }
            Motion::Flicker { light, amount } => {
                let at = 360 * i / n;
                let point = &mut bp.lighting.points[*light];
                // Two waves that do not fit into each other look uneven and still loop.
                let by = wave(i64::from(*amount), 2 * at) + wave(i64::from(*amount), 5 * at);
                point.intensity = (i64::from(point.intensity) + by / 2).clamp(0, 255) as u8;
            }
            Motion::Scroll { .. } => {}
        }
    }
    let mut doc = build_document(&bp, assets)?;
    for motion in &anim.motions {
        if let Motion::Scroll { layer, turns } = motion {
            let (dx, dy) = (
                i64::from(turns[0]) * i64::from(doc.width) * i / n,
                i64::from(turns[1]) * i64::from(doc.height) * i / n,
            );
            for l in doc.layers.iter_mut().filter(|l| l.name == *layer) {
                l.pixels = roll(&l.pixels, dx, dy);
                l.normal_pixels = l.normal_pixels.as_ref().map(|p| roll(p, dx, dy));
            }
        }
    }
    Ok(doc)
}

/// Frames of equal size side by side.
fn strip(frames: &[PixelBuffer]) -> Result<PixelBuffer, StudioError> {
    let (w, h) = (frames[0].width(), frames[0].height());
    let row = w as usize * 4;
    let data = (0..h as usize)
        .flat_map(|y| {
            frames
                .iter()
                .flat_map(move |f| &f.as_bytes()[y * row..(y + 1) * row])
        })
        .copied()
        .collect();
    PixelBuffer::from_raw(w * frames.len() as u32, h, data).map_err(core_err)
}

/// Renders the loop that `motion` (the bytes of a motion file) describes and writes into `out`: `loop.gif` at the
/// blueprint's `export_scale`, the lit sprite sheets of `kilnlight export` at scale 1 (`flat.png`, `layers/`,
/// `export.json`), and `loop.json` with a hash of every frame's RGBA bytes and the pixels that change from each
/// frame to the next, the last one being the step back to the first frame. A loop in which nothing changes is an
/// error, and so is an `out` that holds a project.
pub fn animate(
    bp: &Blueprint,
    motion: &[u8],
    assets: Option<&Path>,
    out: &Path,
) -> Result<Value, Vec<StudioError>> {
    let anim = parse(motion, bp)?;
    render(bp, &anim, assets, out).map_err(|e| vec![e])
}

fn render(
    bp: &Blueprint,
    anim: &Animation,
    assets: Option<&Path>,
    out: &Path,
) -> Result<Value, StudioError> {
    if out.join(MANIFEST).is_file() {
        return Err(StudioError::new(
            "E_BUILD_OUT_EXISTS",
            "",
            format!("{} holds a project", out.display()),
            "choose another folder for the loop",
        ));
    }
    let mut sheet = frame(bp, anim, 0, assets)?;
    let mut lit: Vec<Vec<PixelBuffer>> = vec![Vec::new(); sheet.layers.len()];
    for i in 0..anim.frames {
        let doc = frame(bp, anim, i, assets)?;
        for (frames, image) in lit.iter_mut().zip(render_lit(&doc)) {
            frames.push(image);
        }
    }
    let strips = lit
        .iter()
        .map(|f| strip(f))
        .collect::<Result<Vec<_>, _>>()?;
    drop(lit);
    sheet.frames = vec![
        Frame {
            duration_ms: anim.duration_ms
        };
        anim.frames.into()
    ];
    for (layer, strip) in sheet.layers.iter_mut().zip(&strips) {
        layer.pixels = strip.clone();
        (layer.normals, layer.normal_pixels) = (None, None);
    }

    let visible: Vec<_> = strips
        .iter()
        .zip(&sheet.layers)
        .map(|(s, l)| (s, l.opacity))
        .collect();
    let flat = flatten(sheet.strip_width(), sheet.height, &visible).map_err(core_err)?;
    let frames = (0..anim.frames.into())
        .map(|i| crop_frame(&flat, sheet.width, i).map_err(core_err))
        .collect::<Result<Vec<_>, _>>()?;
    let hashes: Vec<String> = frames
        .iter()
        .map(|f| format!("{:016x}", fnv1a64(&[f.as_bytes()])))
        .collect();
    let changed: Vec<usize> = (0..frames.len())
        .map(|i| {
            let (a, b) = (&frames[i], &frames[(i + 1) % frames.len()]);
            a.as_bytes()
                .chunks_exact(4)
                .zip(b.as_bytes().chunks_exact(4))
                .filter(|(a, b)| a != b)
                .count()
        })
        .collect();
    if changed.iter().all(|&n| n == 0) {
        return Err(fault(
            "/motions".into(),
            "no pixel changes: move or turn further, or more parts".into(),
        ));
    }

    let big = frames
        .iter()
        .map(|f| scale(f, bp.canvas.export_scale).map_err(core_err))
        .collect::<Result<Vec<_>, _>>()?;
    let gif = encode_gif(&big, anim.duration_ms).map_err(io_err)?;
    let columns = MAX_SIDE / sheet.width;
    export(
        &sheet,
        &strips,
        out,
        &ExportOptions {
            columns,
            ..Default::default()
        },
    )
    .map_err(io_err)?;
    write_atomic(&out.join("loop.gif"), &gif).map_err(io_err)?;
    let report = json!({
        "schema": 1,
        "frames": anim.frames,
        "duration_ms": anim.duration_ms,
        "frame_hashes": hashes,
        "changed_px": changed,
    });
    let mut text = serde_json::to_string_pretty(&report).expect("json");
    text.push('\n');
    write_atomic(&out.join("loop.json"), text.as_bytes()).map_err(io_err)?;
    let mut value = json!({
        "ok": true,
        "command": "animate",
        "output": out.display().to_string(),
        "gif": "loop.gif",
        "sheet": "flat.png",
    });
    value
        .as_object_mut()
        .expect("object")
        .extend(report.as_object().expect("object").clone());
    Ok(value)
}

fn io_err(e: kilnlight_io::error::Error) -> StudioError {
    StudioError::new("E_BUILD_IO", "", e.to_string(), e.hint())
}
