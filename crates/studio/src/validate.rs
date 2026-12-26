use crate::blueprint::*;
use crate::error::StudioError;
use kilnlight_core::document::Document;
use kilnlight_core::palette::Palette;
use std::collections::BTreeSet;

/// Parse at the trust boundary: size cap first, then serde (`E_BP_PARSE`), then semantic rules.
///
/// ```
/// use kilnlight_studio::validate::parse_and_validate;
/// let err = parse_and_validate(b"{").unwrap_err();
/// assert_eq!(err[0].code, "E_BP_PARSE");
/// ```
pub fn parse_and_validate(bytes: &[u8]) -> Result<Blueprint, Vec<StudioError>> {
    if bytes.len() > MAX_BYTES {
        return Err(vec![StudioError::new(
            "E_BP_SIZE",
            "",
            format!(
                "blueprint is {} bytes; the limit is {MAX_BYTES}",
                bytes.len()
            ),
            "remove unused layers or shorten the prompt",
        )]);
    }
    let bp: Blueprint = serde_json::from_slice(bytes).map_err(|e| {
        vec![StudioError::new(
            "E_BP_PARSE",
            "",
            e.to_string(),
            "fix the JSON so it matches schemas/scene-blueprint.v1.schema.json",
        )]
    })?;
    let errors = validate(&bp);
    if errors.is_empty() {
        Ok(bp)
    } else {
        Err(errors)
    }
}

/// Limits of one `drawing` source.
pub const MAX_PARTS: usize = 160;
pub const MAX_POINTS: usize = 48;

/// Semantic rules only (used after `patch`).
pub fn validate(bp: &Blueprint) -> Vec<StudioError> {
    let mut e = Vec::new();
    limit(
        &mut e,
        bp.schema != BLUEPRINT_SCHEMA,
        "/schema",
        format!("schema must be {BLUEPRINT_SCHEMA}, got {}", bp.schema),
        "set schema to 1",
    );
    limit(
        &mut e,
        !(32..=1024).contains(&bp.canvas.width),
        "/canvas/width",
        format!("canvas width must be 32..=1024, got {}", bp.canvas.width),
        "pick a width in 32..=1024",
    );
    limit(
        &mut e,
        !(32..=1024).contains(&bp.canvas.height),
        "/canvas/height",
        format!("canvas height must be 32..=1024, got {}", bp.canvas.height),
        "pick a height in 32..=1024",
    );
    limit(
        &mut e,
        !(1..=16).contains(&bp.canvas.export_scale),
        "/canvas/export_scale",
        format!(
            "export_scale must be 1..=16, got {}",
            bp.canvas.export_scale
        ),
        "pick a scale in 1..=16",
    );
    let title_len = bp.meta.title.chars().count();
    limit(
        &mut e,
        !(1..=80).contains(&title_len),
        "/meta/title",
        format!("title length must be 1..=80, got {title_len}"),
        "shorten or fill in meta.title",
    );
    let prompt_len = bp.meta.prompt.chars().count();
    limit(
        &mut e,
        !(1..=500).contains(&prompt_len),
        "/meta/prompt",
        format!("prompt length must be 1..=500, got {prompt_len}"),
        "shorten or fill in meta.prompt",
    );
    limit(
        &mut e,
        bp.meta.seed > MAX_SEED,
        "/meta/seed",
        format!("seed must be <= {MAX_SEED} so JSON keeps it exact"),
        "use a smaller seed",
    );
    limit(
        &mut e,
        bp.layers.len() > MAX_LAYERS,
        "/layers",
        format!("at most {MAX_LAYERS} layers, got {}", bp.layers.len()),
        "merge or drop layers",
    );
    let ncolors = bp.palette.colors.len();
    limit(
        &mut e,
        !(4..=MAX_COLORS).contains(&ncolors),
        "/palette/colors",
        format!("palette needs 4..={MAX_COLORS} colours, got {ncolors}"),
        "add or remove palette colours",
    );
    let mut seen_colors = BTreeSet::new();
    for (i, c) in bp.palette.colors.iter().enumerate() {
        if c.a != 255 {
            e.push(StudioError::new(
                "E_BP_LIMIT",
                format!("/palette/colors/{i}"),
                "palette colours must be opaque",
                "drop the alpha or set it to ff",
            ));
        }
        if !seen_colors.insert((c.r, c.g, c.b, c.a)) {
            e.push(StudioError::new(
                "E_BP_LIMIT",
                format!("/palette/colors/{i}"),
                "duplicate palette colour",
                "remove the duplicate",
            ));
        }
    }
    limit(
        &mut e,
        bp.palette.ramps.len() > MAX_RAMPS,
        "/palette/ramps",
        format!("at most {MAX_RAMPS} ramps, got {}", bp.palette.ramps.len()),
        "drop unused ramps",
    );
    limit(
        &mut e,
        bp.variants.len() > MAX_VARIANTS,
        "/variants",
        format!("at most {MAX_VARIANTS} variants, got {}", bp.variants.len()),
        "drop extra mood presets",
    );
    limit(
        &mut e,
        bp.quality.max_repair_iterations > HARD_MAX_ITERATIONS,
        "/quality/max_repair_iterations",
        format!(
            "max_repair_iterations must be 0..={HARD_MAX_ITERATIONS}, got {}",
            bp.quality.max_repair_iterations
        ),
        "lower the critic loop cap",
    );
    limit(
        &mut e,
        !(1..=5).contains(&bp.quality.min_critic_score),
        "/quality/min_critic_score",
        format!(
            "min_critic_score must be 1..=5, got {}",
            bp.quality.min_critic_score
        ),
        "pick a score in 1..=5",
    );

    for (name, idx) in &bp.palette.ramps {
        let path = format!("/palette/ramps/{name}");
        if !is_slug(name) {
            e.push(StudioError::new(
                "E_BP_RAMP",
                &path,
                format!("ramp name {name:?} is not a slug"),
                "use [a-z0-9][a-z0-9_-]{0,31}",
            ));
        }
        if idx.len() < 2 {
            e.push(StudioError::new(
                "E_BP_RAMP",
                &path,
                format!("ramp {name:?} needs at least 2 indices, has {}", idx.len()),
                "add a second palette index, darkest first",
            ));
        }
        for (j, &i) in idx.iter().enumerate() {
            if usize::from(i) >= ncolors {
                e.push(StudioError::new(
                    "E_BP_RAMP",
                    format!("{path}/{j}"),
                    format!("ramp {name:?} index {i} is outside the {ncolors}-colour palette"),
                    "use an index into palette.colors",
                ));
            }
        }
    }

    for (j, &i) in bp.lighting.bloom.emissive_indices.iter().enumerate() {
        if usize::from(i) >= ncolors {
            e.push(StudioError::new(
                "E_BP_RAMP",
                format!("/lighting/bloom/emissive_indices/{j}"),
                format!("emissive index {i} is outside the {ncolors}-colour palette"),
                "use an index into palette.colors",
            ));
        }
    }

    let mut ids = BTreeSet::new();
    let (w, h) = (bp.canvas.width, bp.canvas.height);
    for (i, layer) in bp.layers.iter().enumerate() {
        if !is_slug(&layer.id) {
            e.push(StudioError::new(
                "E_BP_LAYER_ID",
                format!("/layers/{i}/id"),
                format!("layer id {:?} is not a slug", layer.id),
                "use [a-z0-9][a-z0-9_-]{0,31}",
            ));
        } else if !ids.insert(layer.id.as_str()) {
            e.push(StudioError::new(
                "E_BP_LAYER_ID",
                format!("/layers/{i}/id"),
                format!("duplicate layer id {:?}", layer.id),
                "rename one of the layers",
            ));
        }
        for (field, name) in layer.source.ramps() {
            if !bp.palette.ramps.contains_key(name) {
                e.push(StudioError::new(
                    "E_BP_RAMP",
                    format!("/layers/{i}/source/{field}"),
                    format!("layer {:?} names missing ramp {name:?}", layer.id),
                    "add the ramp or point the layer at an existing one",
                ));
            }
        }
        check_bbox(&mut e, i, layer, w, h);
        if i + 1 < bp.layers.len() {
            let next = &bp.layers[i + 1];
            if next.effective_depth() > layer.effective_depth() {
                e.push(StudioError::new(
                    "E_BP_DEPTH_ORDER",
                    format!("/layers/{}/depth", i + 1),
                    format!(
                        "layer `{}` depth {} is farther than the layer above it (`{}` depth {}); list deeper layers first or lower its depth",
                        next.id,
                        next.effective_depth(),
                        layer.id,
                        layer.effective_depth()
                    ),
                    "list deeper layers first",
                ));
            }
        }
    }

    if !bp.lighting.shafts.is_empty() && !bp.layers.iter().any(|l| l.effective_flags().2) {
        e.push(StudioError::new(
            "E_BP_APERTURE",
            "/lighting/shafts",
            "shafts need at least one layer with is_aperture_mask",
            "set flags.is_aperture_mask on the layer that is the opening, or clear lighting.shafts",
        ));
    }

    if let Ok(mut doc) = Document::new(bp.canvas.width.max(1), bp.canvas.height.max(1)) {
        if let Ok(palette) = Palette::new(bp.palette.colors.clone()) {
            doc.palette = palette;
            doc.ramps = bp.palette.ramps.clone();
            doc.lights = bp.lighting.clone();
            doc.presets = bp.variants.clone();
            if let Err(err) = doc.validate() {
                e.push(StudioError::new(
                    "E_BP_LIMIT",
                    "/lighting",
                    err.to_string(),
                    "fix lighting, ramps or variant presets so the engine accepts them",
                ));
            }
        }
    }
    e
}

fn limit(e: &mut Vec<StudioError>, bad: bool, path: &str, message: String, hint: &'static str) {
    if bad {
        e.push(StudioError::new("E_BP_LIMIT", path, message, hint));
    }
}

fn outside_rect(rect: [u32; 4], w: u32, h: u32) -> bool {
    let [x, y, rw, rh] = rect;
    rw == 0 || rh == 0 || x.saturating_add(rw) > w || y.saturating_add(rh) > h
}

fn check_bbox(e: &mut Vec<StudioError>, i: usize, layer: &BpLayer, w: u32, h: u32) {
    let bad = |e: &mut Vec<StudioError>, field: &str, msg: String| {
        e.push(StudioError::new(
            "E_BP_BBOX",
            format!("/layers/{i}/source/{field}"),
            msg,
            "use the values the message allows; positions and sizes are canvas pixels",
        ));
    };
    match &layer.source {
        Source::BrickWall {
            rect,
            course_h,
            brick_w,
            ..
        } => {
            if outside_rect(*rect, w, h) {
                bad(
                    e,
                    "rect",
                    format!("rect {rect:?} is outside the {w}x{h} canvas"),
                );
            }
            if *course_h < 2 || *brick_w < 2 {
                bad(
                    e,
                    "course_h",
                    "course_h and brick_w must be at least 2".into(),
                );
            }
        }
        Source::ArchWindows {
            rect, cols, rows, ..
        }
        | Source::WindowFrame {
            rect, cols, rows, ..
        } => {
            if outside_rect(*rect, w, h) {
                bad(
                    e,
                    "rect",
                    format!("rect {rect:?} is outside the {w}x{h} canvas"),
                );
            }
            if *cols == 0 || *rows == 0 {
                bad(e, "cols", "cols and rows must be at least 1".into());
            }
        }
        Source::DomeRibs { rect, ribs, .. } => {
            if outside_rect(*rect, w, h) {
                bad(
                    e,
                    "rect",
                    format!("rect {rect:?} is outside the {w}x{h} canvas"),
                );
            }
            if *ribs == 0 {
                bad(e, "ribs", "ribs must be at least 1".into());
            }
        }
        Source::FloorTiles { rect, tile, .. } => {
            if outside_rect(*rect, w, h) {
                bad(
                    e,
                    "rect",
                    format!("rect {rect:?} is outside the {w}x{h} canvas"),
                );
            }
            if *tile < 2 {
                bad(e, "tile", "tile must be at least 2".into());
            }
        }
        Source::Lantern {
            x,
            y,
            count,
            spacing,
            ..
        } => {
            if *x >= w || *y >= h {
                bad(
                    e,
                    "x",
                    format!("lantern origin ({x},{y}) is outside the canvas"),
                );
            }
            if *count == 0 {
                bad(e, "count", "lantern count must be at least 1".into());
            }
            let last = x.saturating_add(u32::from(count.saturating_sub(1)) * u32::from(*spacing));
            if last >= w {
                bad(
                    e,
                    "spacing",
                    "the last lantern falls outside the canvas".into(),
                );
            }
        }
        Source::ClockFace { cx, cy, r, .. } | Source::Gear { cx, cy, r, .. } => {
            let r = u32::from(*r);
            if r == 0
                || cx.saturating_sub(r) >= w
                || cy.saturating_sub(r) >= h
                || cx + r >= w
                || cy + r >= h
            {
                // allow partial clip? plan says cx±r outside canvas is bbox error
                if *cx < r || *cy < r || cx + r >= w || cy + r >= h {
                    bad(
                        e,
                        "r",
                        format!("circle at ({cx},{cy}) r={r} leaves the {w}x{h} canvas"),
                    );
                }
            }
        }
        Source::Railing {
            y,
            x0,
            x1,
            post_gap,
            ..
        } => {
            if *y >= h || *x0 >= w || *x1 >= w || x0 > x1 {
                bad(e, "y", "railing is outside the canvas or x0 > x1".into());
            }
            if *post_gap < 2 {
                bad(e, "post_gap", "post_gap must be at least 2".into());
            }
        }
        Source::Water { rect, .. } | Source::Ground { rect, .. } => {
            if let Source::Water {
                glint: Some(gx), ..
            } = layer.source
            {
                if gx >= w {
                    bad(
                        e,
                        "glint",
                        format!("glint column {gx} is outside the {w}-pixel canvas"),
                    );
                }
            }
            if outside_rect(*rect, w, h) || rect[3] < 8 {
                bad(
                    e,
                    "rect",
                    format!("rect {rect:?} must fit the {w}x{h} canvas and be at least 8 rows"),
                );
            }
        }
        Source::Pier {
            x0,
            x1,
            y,
            deck,
            base,
            ..
        } => {
            if *x1 >= w || x0 >= x1 || *base >= h {
                bad(
                    e,
                    "x0",
                    "pier needs x0 < x1 and base inside the canvas".into(),
                );
            }
            if *deck < 6 || y.saturating_add(u32::from(*deck) + 5) > *base {
                bad(
                    e,
                    "deck",
                    "pier needs deck >= 6 and base >= y + deck + 5".into(),
                );
            }
        }
        Source::Sky {
            bands,
            horizon,
            sun,
            clouds,
            stars,
            ..
        } => {
            if horizon.is_some_and(|v| v < 16 || v > h) {
                bad(e, "horizon", format!("horizon must be 16..={h}"));
            }
            if sun.is_some_and(|[x, y, r]| x >= w || y >= h || !(3..=40).contains(&r)) {
                bad(
                    e,
                    "sun",
                    "sun centre must be on the canvas and r 3..=40".into(),
                );
            }
            if *clouds > 8 || *stars > 80 {
                bad(e, "clouds", "clouds must be 0..=8 and stars 0..=80".into());
            }
            if *bands == 0 {
                bad(e, "bands", "sky bands must be at least 1".into());
            }
        }
        Source::Skyline { min_h, max_h, .. } => {
            if min_h > max_h || u32::from(*max_h) > h {
                bad(
                    e,
                    "max_h",
                    "skyline heights must satisfy min_h <= max_h <= canvas height".into(),
                );
            }
        }
        Source::ForegroundFrame { corners, .. } => {
            if *corners > 4 {
                bad(e, "corners", "corners must be 0..=4".into());
            }
        }
        Source::Raster { bbox, .. } => {
            if outside_rect(*bbox, w, h) {
                bad(
                    e,
                    "bbox",
                    format!("bbox {bbox:?} is outside the {w}x{h} canvas"),
                );
            }
            if bbox[2] > 160 || bbox[3] > 160 {
                bad(e, "bbox", "hero bbox side must be <= 160".into());
            }
        }
        Source::Figure { x, y, h: sh, .. }
        | Source::Creature { x, y, h: sh, .. }
        | Source::Prop { x, y, h: sh, .. } => {
            let min_h: u16 = if matches!(layer.source, Source::Creature { .. }) {
                8
            } else {
                12
            };
            if *x >= w {
                bad(
                    e,
                    "x",
                    format!("anchor x {x} is outside the {w}-pixel canvas"),
                );
            }
            if *y >= h {
                bad(
                    e,
                    "y",
                    format!("anchor y {y} is outside the {h}-pixel canvas"),
                );
            }
            if !(min_h..=160).contains(sh) {
                bad(e, "h", format!("h must be {min_h}..=160, got {sh}"));
            }
            if u32::from(*sh) > y.saturating_add(1) {
                bad(
                    e,
                    "h",
                    format!("h {sh} runs above the top of the canvas from y {y}"),
                );
            }
        }
        Source::Drawing(d) => {
            if !(8..=1024).contains(&d.h) || !(8..=512).contains(&d.grid) {
                bad(e, "h", format!("h must be 8..=1024 and grid 8..=512, got {} and {}", d.h, d.grid));
            }
            if !(-512..=1536).contains(&d.x) || !(-512..=1536).contains(&d.y) {
                bad(e, "x", "the anchor must be within 512 pixels of the canvas".into());
            }
            if !(1..=MAX_PARTS).contains(&d.parts.len()) {
                bad(e, "parts", format!("a drawing needs 1..={MAX_PARTS} parts, got {}", d.parts.len()));
            }
            for (j, p) in d.parts.iter().enumerate() {
                let n = p.shape.points().len();
                let min = match p.shape {
                    Shape::Ellipse(_) => 0,
                    Shape::Poly(_) | Shape::Blob(_) => 3,
                    Shape::Line { .. } | Shape::Curve { .. } => 2,
                };
                let mut fail = |field: &str, msg: String| bad(e, &format!("parts/{j}/{field}"), format!("part {:?}: {msg}", p.id));
                if !is_slug(&p.id) || d.parts[..j].iter().any(|q| q.id == p.id) {
                    fail("id", "ids must be unique slugs".into());
                }
                if n < min || n > MAX_POINTS {
                    fail("shape", format!("needs {min}..={MAX_POINTS} points, got {n}"));
                }
                if p.shape.points().iter().flatten().any(|v| v.unsigned_abs() > 1024) {
                    fail("shape", "coordinates must be -1024..=1024".into());
                }
                if let Shape::Ellipse(v) = p.shape {
                    if v[2] < 1 || v[3] < 1 || v.iter().any(|c| c.unsigned_abs() > 1024) {
                        fail("shape", "ellipse is [cu, cv, ru, rv] with radii 1..=1024".into());
                    }
                }
                if let Shape::Line { width, .. } | Shape::Curve { width, .. } = p.shape {
                    if width.iter().any(|w| *w > 512) {
                        fail("shape", "stroke widths must be 0..=512".into());
                    }
                }
                if p.cover.is_some_and(|c| !(5..=95).contains(&c)) {
                    fail("cover", "cover must be 5..=95 percent".into());
                }
                if p.tone.is_some_and(|t| t > 4) {
                    fail("tone", "tone must be 0..=4".into());
                }
                if p.texture.is_some_and(|t| !(2..=64).contains(&t.size())) {
                    fail("texture", "texture size must be 2..=64 pixels".into());
                }
                if p.repeat.is_some_and(|[n, du, dv]| !(1..=64).contains(&n) || du.unsigned_abs() > 512 || dv.unsigned_abs() > 512) {
                    fail("repeat", "repeat is [count 1..=64, du, dv]".into());
                }
                if p.spin.is_some_and(|[n, cu, cv]| !(2..=64).contains(&n) || cu.unsigned_abs() > 1024 || cv.unsigned_abs() > 1024) {
                    fail("spin", "spin is [count 2..=64, cu, cv]".into());
                }
                if p.mirror.is_some_and(|m| m.unsigned_abs() > 512) {
                    fail("mirror", "mirror axis must be -512..=512".into());
                }
                if p.clip.as_ref().is_some_and(|c| !d.parts[..j].iter().any(|q| &q.id == c)) {
                    fail("clip", "clip must name an earlier part".into());
                }
                if p.join.as_ref().is_some_and(|c| !d.parts.iter().any(|q| &q.id == c)) {
                    fail("join", "join must name a part of this drawing".into());
                }
            }
        }
        Source::Empty => {}
        Source::GroundShadow { spots, .. } => {
            if !(1..=24).contains(&spots.len()) || spots.iter().flatten().any(|v| !(-4096..=4096).contains(v)) {
                bad(e, "spots", "spots must be 1..=24 ellipses with values in -4096..=4096".into());
            }
        }
        Source::Foliage { rect, .. }
        | Source::Stairs { rect, .. }
        | Source::Bookshelf { rect, .. }
        | Source::Hearth { rect, .. }
        | Source::AlleyWalls { rect, .. }
        | Source::Torii { rect, .. } => {
            if outside_rect(*rect, w, h) {
                bad(
                    e,
                    "rect",
                    format!("rect {rect:?} is outside the {w}x{h} canvas"),
                );
            }
        }
        Source::Tree { x, y, h: th, .. } => {
            if *x >= w || *y >= h || *th < 8 {
                bad(
                    e,
                    "h",
                    "tree needs h >= 8 with the base on the canvas".into(),
                );
            }
        }
        Source::Rain { density, .. } => {
            if *density == 0 || *density > 32 {
                bad(e, "density", "rain density must be 1..=32".into());
            }
        }
    }
}
