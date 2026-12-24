//! Scene spec v1: the agent's shot list. `plan_scene` turns it into a blueprint, `check_scene` reports
//! which subjects landed on the canvas. Deterministic: no clock, network, randomness or hash maps.

use crate::blueprint::{
    BLUEPRINT_SCHEMA, Blueprint, BpLayer, Canvas as BpCanvas, CreatureForm, Flags, Meta, Mode, Quality, Headwear, Held, Outfit, Plane, Pose, PropForm, Source,
    is_slug,
};
use crate::build::build_document;
use crate::checks::{self, problem};
use crate::error::StudioError;
use crate::generators::{drawing, light_side};
use crate::look::{Look, deepen};
use crate::research::{Research, research_errors};
use crate::rig::Rigged;
use crate::staging;
use crate::validate::validate;
use kilnlight_core::compose::{MAX_SCALE, flatten, label_grid, scale};
use kilnlight_core::color::Rgba8;
use kilnlight_core::document::Document;
use kilnlight_core::pixels::PixelBuffer;
use kilnlight_io::paths::safe_relative;
use kilnlight_light::render::render_lit;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

pub const SCENE_SCHEMA: u32 = 1;
pub const SCENE_MAX_BYTES: usize = 256 * 1024;
pub const SCENE_MAX_ITEMS: usize = 24;

/// The shot list the agent writes before any blueprint exists.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SceneSpec {
    pub schema: u32,
    pub title: String,
    pub brief: String,
    pub beat: String,
    pub items: Vec<SceneItem>,
    /// Subject words that appear in the brief but are left out on purpose, for example `sign` in "no sign of life".
    #[serde(default)]
    pub omit: Vec<String>,
    /// Colour and light recipe. With it, the palette and lighting come from here and `base` is optional.
    #[serde(default)]
    pub look: Option<Look>,
    /// Brief words that are not subjects, each with how the scene shows them: `"stormy": "dark cloud banks"`.
    #[serde(default)]
    pub expressed: BTreeMap<String, String>,
}

/// A researched feature that makes the subject recognisable, and the drawing parts that show it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Trait {
    pub name: String,
    /// Ids of parts in this item's drawing. All must be visible.
    pub parts: Vec<String>,
}

/// One subject in the scene. Catalog subjects need `at`, `h`, `ramp` and `accent`.
/// The catalog applies only when `source` is absent. A present `source` is final: if it is unusable, the item is missing.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SceneItem {
    pub id: String,
    pub subject: String,
    pub role: Role,
    pub plane: Plane,
    #[serde(default)]
    pub depth: Option<u8>,
    /// Ground contact pixel `[x, y]`.
    #[serde(default, deserialize_with = "crate::num::round")]
    #[schemars(with = "Option<[f64; 2]>")]
    pub at: Option<[u32; 2]>,
    /// Pixel height.
    #[serde(default, deserialize_with = "crate::num::round")]
    #[schemars(with = "Option<f64>")]
    pub h: Option<u16>,
    /// Main material ramp name.
    #[serde(default)]
    pub ramp: Option<String>,
    /// Second ramp name (skin, eyes, sail, flame, lettering).
    #[serde(default)]
    pub accent: Option<String>,
    /// Third ramp name for figures (vest, cuffs, hat trim, apron).
    #[serde(default)]
    pub trim: Option<String>,
    #[serde(default)]
    pub flip: bool,
    #[serde(default)]
    pub source: Option<Source>,
    /// What makes this subject recognisable. A `drawing` in a scene with a `look` needs at least 3 for a character or creature, 1 otherwise.
    #[serde(default)]
    pub traits: Vec<Trait>,
    /// What the subject should look like. Required for a `drawing` in a scene with a `look`.
    #[serde(default)]
    pub research: Option<Research>,
    #[serde(default)]
    pub flags: Flags,
    /// True height in centimetres, as posed. Needed in a scene with a `look` unless the item is a backdrop.
    #[serde(default)]
    pub real_cm: Option<u32>,
    /// What the item rests on: another item's id, or `air`. Needed like `real_cm`.
    #[serde(default)]
    pub on: Option<String>,
    /// Ids of items it must be in contact with.
    #[serde(default)]
    pub touches: Vec<String>,
    /// What posing a body did, set when the element file is read.
    #[serde(skip)]
    pub rigged: Option<Rigged>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Character,
    Creature,
    Prop,
    Backdrop,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Entry {
    Figure {
        pose: Pose,
        headwear: Headwear,
        held: Held,
        outfit: Outfit,
    },
    Creature(CreatureForm),
    Prop(PropForm),
}

/// Exact, lower-case subject names. No fuzzy matching: an unknown subject is missing.
const CATALOG: &[(&str, Entry)] = &[
    (
        "captain",
        Entry::Figure {
            pose: Pose::Stand,
            headwear: Headwear::Tricorn,
            held: Held::Cutlass,
            outfit: Outfit::Coat,
        },
    ),
    (
        "sailor",
        Entry::Figure {
            pose: Pose::Stand,
            headwear: Headwear::None,
            held: Held::None,
            outfit: Outfit::Plain,
        },
    ),
    (
        "cook",
        Entry::Figure {
            pose: Pose::Stand,
            headwear: Headwear::CookCap,
            held: Held::Ladle,
            outfit: Outfit::Apron,
        },
    ),
    (
        "customer",
        Entry::Figure {
            pose: Pose::Stand,
            headwear: Headwear::None,
            held: Held::Umbrella,
            outfit: Outfit::Plain,
        },
    ),
    (
        "wanderer",
        Entry::Figure {
            pose: Pose::Walk,
            headwear: Headwear::Hood,
            held: Held::Lantern,
            outfit: Outfit::Cloak,
        },
    ),
    (
        "seated figure",
        Entry::Figure {
            pose: Pose::Sit,
            headwear: Headwear::None,
            held: Held::None,
            outfit: Outfit::Plain,
        },
    ),
    ("wolf", Entry::Creature(CreatureForm::Wolf)),
    ("cat", Entry::Creature(CreatureForm::Cat)),
    ("parrot", Entry::Creature(CreatureForm::Bird)),
    ("bird", Entry::Creature(CreatureForm::Bird)),
    ("barrel", Entry::Prop(PropForm::Barrel)),
    ("crate", Entry::Prop(PropForm::Crate)),
    ("tent", Entry::Prop(PropForm::Tent)),
    ("pine", Entry::Prop(PropForm::Pine)),
    ("tree", Entry::Prop(PropForm::Pine)),
    ("boat", Entry::Prop(PropForm::Boat)),
    ("ship", Entry::Prop(PropForm::Ship)),
    ("lighthouse", Entry::Prop(PropForm::Lighthouse)),
    ("campfire", Entry::Prop(PropForm::Campfire)),
    ("fire", Entry::Prop(PropForm::Campfire)),
    ("sign", Entry::Prop(PropForm::Sign)),
];

/// Parses and validates a scene spec at the trust boundary: size cap, then serde, then rules.
///
/// ```
/// use kilnlight_studio::scene::parse_scene;
/// let err = parse_scene(b"{").unwrap_err();
/// assert_eq!(err[0].code, "E_SCENE_PARSE");
/// ```
pub fn parse_scene(bytes: &[u8]) -> Result<SceneSpec, Vec<StudioError>> {
    if bytes.len() > SCENE_MAX_BYTES {
        return Err(vec![StudioError::new(
            "E_SCENE_SIZE",
            "",
            format!(
                "scene spec is {} bytes; the limit is {SCENE_MAX_BYTES}",
                bytes.len()
            ),
            "shorten the brief or drop items",
        )]);
    }
    let spec: SceneSpec = serde_json::from_slice(bytes).map_err(|e| {
        vec![StudioError::new(
            "E_SCENE_PARSE",
            "",
            e.to_string(),
            "fix the JSON so it matches schemas/scene-spec.v1.schema.json",
        )]
    })?;
    let errors = validate_spec(&spec);
    if errors.is_empty() {
        Ok(spec)
    } else {
        Err(errors)
    }
}

/// Rules that do not need a blueprint: schema, text lengths, item count, slug and unique ids.
pub fn validate_spec(spec: &SceneSpec) -> Vec<StudioError> {
    let mut e = Vec::new();
    if spec.schema != SCENE_SCHEMA {
        e.push(StudioError::new(
            "E_SCENE_SPEC",
            "/schema",
            format!("schema must be {SCENE_SCHEMA}, got {}", spec.schema),
            "set schema to 1",
        ));
    }
    for (field, value, max) in [
        ("title", &spec.title, 80usize),
        ("brief", &spec.brief, 500),
        ("beat", &spec.beat, 200),
    ] {
        let n = value.chars().count();
        if !(1..=max).contains(&n) {
            e.push(StudioError::new(
                "E_SCENE_SPEC",
                format!("/{field}"),
                format!("{field} length must be 1..={max}, got {n}"),
                "shorten the text",
            ));
        }
    }
    if !(1..=SCENE_MAX_ITEMS).contains(&spec.items.len()) {
        e.push(StudioError::new(
            "E_SCENE_SPEC",
            "/items",
            format!(
                "items must be 1..={SCENE_MAX_ITEMS}, got {}",
                spec.items.len()
            ),
            "keep the shot list to 24 items or fewer",
        ));
    }
    let mut ids = BTreeSet::new();
    for (i, item) in spec.items.iter().enumerate() {
        let path = format!("/items/{i}");
        if !is_slug(&item.id) {
            e.push(StudioError::new(
                "E_SCENE_SPEC",
                format!("{path}/id"),
                format!("item id {:?} is not a slug", item.id),
                "use [a-z0-9][a-z0-9_-]{0,31}",
            ));
        } else if !ids.insert(item.id.as_str()) {
            e.push(StudioError::new(
                "E_SCENE_SPEC",
                format!("{path}/id"),
                format!("duplicate item id {:?}", item.id),
                "give each item a unique id",
            ));
        }
        let n = item.subject.chars().count();
        if !(1..=40).contains(&n) {
            e.push(StudioError::new(
                "E_SCENE_SPEC",
                format!("{path}/subject"),
                format!("subject length must be 1..=40, got {n}"),
                "name the subject in a few words",
            ));
        }
    }
    e.extend(staging::spec_errors(spec));
    e
}

/// The part of [`plan_scene`]'s verdict that needs no base blueprint: every item has a source and its traits.
pub(crate) fn unresolved(spec: &SceneSpec) -> Vec<StudioError> {
    let mut errors = Vec::new();
    for (i, item) in spec.items.iter().enumerate() {
        // Whether a raster file exists depends on `--assets`.
        if matches!(item.source, Some(Source::Raster { .. })) {
            continue;
        }
        match resolve(i, item, None) {
            Ok(Some(_)) => {}
            Ok(None) => errors.push(StudioError::new(
                "E_SCENE_NO_SOURCE",
                format!("/items/{i}"),
                format!("no source for: {}", item.subject),
                "draw it: give the item a `drawing` source",
            )),
            Err(e) => errors.push(e),
        }
    }
    errors.extend(trait_errors(spec));
    errors
}

/// Turns the spec into a blueprint on top of `base`.
///
/// Every item must resolve to a source. The missing subjects are reported together in one
/// `E_SCENE_NO_SOURCE` error. Nothing is returned unless every item resolves and the result validates.
/// An item whose id matches a base layer replaces that layer in place. The result is sorted deepest first.
/// `spec.title` and `spec.brief` are copied into `meta.title` and `meta.prompt`, so the critic scores against the real brief.
///
/// ```
/// use kilnlight_studio::scene::{parse_scene, plan_scene};
/// use kilnlight_studio::validate::parse_and_validate;
/// let spec = parse_scene(include_bytes!("../../../studio/scenes/pirate-cove.scene.json")).unwrap();
/// let base = parse_and_validate(include_bytes!("../../../studio/scenes/pirate-cove.base.blueprint.json")).unwrap();
/// let bp = plan_scene(&spec, &base, None).unwrap();
/// assert!(bp.layers.len() > base.layers.len());
/// assert_eq!(bp.meta.prompt, spec.brief);
/// ```
pub fn plan_scene(
    spec: &SceneSpec,
    base: &Blueprint,
    assets: Option<&Path>,
) -> Result<Blueprint, Vec<StudioError>> {
    let mut bp = base.clone();
    if let Some(look) = &spec.look {
        let (palette, glow) = look.palette("scene-look")?;
        bp.palette = palette;
        bp.lighting = look.lights(&glow);
        bp.meta.seed = look.seed;
        bp.canvas.width = look.canvas[0];
        bp.canvas.height = look.canvas[1];
    }
    bp.meta.title = spec.title.clone();
    bp.meta.prompt = spec.brief.clone();
    let mut errors = Vec::new();
    let mut missing: Vec<&str> = Vec::new();
    for (i, item) in spec.items.iter().enumerate() {
        match resolve(i, item, assets) {
            Ok(Some(source)) => {
                let mut layer = BpLayer {
                    id: item.id.clone(),
                    plane: item.plane,
                    depth: item.depth,
                    flags: item.flags,
                    source,
                };
                // A drawn backdrop is scenery far away: it throws no shadow on the things in front of it.
                if spec.look.is_some() && item.role == Role::Backdrop && matches!(layer.source, Source::Drawing(_)) {
                    layer.flags.casts_shadow.get_or_insert(false);
                    if let Source::Drawing(d) = &mut layer.source {
                        d.quiet = true;
                    }
                }
                match bp.layers.iter().position(|l| l.id == layer.id) {
                    Some(idx) => bp.layers[idx] = layer,
                    None => bp.layers.push(layer),
                }
            }
            Ok(None) => missing.push(item.subject.as_str()),
            Err(e) => errors.push(e),
        }
    }
    errors.extend(trait_errors(spec));
    errors.extend(research_errors(spec));
    errors.extend(staging::missing_errors(spec));
    if !missing.is_empty() {
        errors.push(StudioError::new(
            "E_SCENE_NO_SOURCE",
            "/items",
            format!("no source for: {}", missing.join(", ")),
            "draw it: give the item a `drawing` source, or a usable raster under --assets",
        ));
    }
    if !errors.is_empty() {
        return Err(errors);
    }
    bp.layers
        .sort_by_key(|l| std::cmp::Reverse(l.effective_depth()));
    if let Some(look) = &spec.look {
        let subjects: BTreeSet<String> = spec
            .items
            .iter()
            .filter(|i| i.role != Role::Backdrop)
            .filter_map(|i| bp.layers.iter().find(|l| l.id == i.id))
            .flat_map(|l| l.source.ramps().into_iter().map(|(_, n)| n.to_string()))
            // A ramp that scenery also uses stays as it is: deepening it would darken the scenery.
            .filter(|name| {
                !spec
                    .items
                    .iter()
                    .filter(|i| i.role == Role::Backdrop)
                    .filter_map(|i| bp.layers.iter().find(|l| l.id == i.id))
                    .any(|l| l.source.ramps().iter().any(|(_, n)| n == name))
            })
            .collect();
        deepen(&mut bp.palette, &subjects, look.shade);
    }
    staging::add_shadows(spec, &mut bp).map_err(|e| vec![e])?;
    let errs = validate(&bp);
    if errs.is_empty() { Ok(bp) } else { Err(errs) }
}

/// Measures every spec item in the built document.
///
/// Status: `missing_layer` (no layer with that id), `empty` (no opaque pixels), `too_small` (fewer than
/// 24 opaque pixels or a bounding box under 8 rows; not applied to backdrops), `hidden` (under 40% of the
/// opaque pixels are visible over the layers drawn after it), or `ok`. `passed` is true only when every item is `ok`.
///
/// In a scene with a `look`, each item also lists all its `problems`, the geometry and picture checks
/// (`floating`, `off_canvas`, `proportions`, `unchanged_plan`, `small`, `merged`) can set the status, and
/// `composition` reports `no_focal` and `blank`.
///
/// ```
/// use kilnlight_studio::scene::{check_scene, parse_scene, plan_scene};
/// use kilnlight_studio::validate::parse_and_validate;
/// let spec = parse_scene(include_bytes!("../../../studio/scenes/pirate-cove.scene.json")).unwrap();
/// let base = parse_and_validate(include_bytes!("../../../studio/scenes/pirate-cove.base.blueprint.json")).unwrap();
/// let bp = plan_scene(&spec, &base, None).unwrap();
/// let report = check_scene(&spec, &bp, None).unwrap();
/// assert_eq!(report["items"].as_array().unwrap().len(), spec.items.len());
/// ```
pub fn check_scene(
    spec: &SceneSpec,
    bp: &Blueprint,
    assets: Option<&Path>,
) -> Result<Value, Vec<StudioError>> {
    let doc = build_document(bp, assets).map_err(|e| vec![e])?;
    let image = lit_image(&doc).map_err(|e| vec![e])?;
    let soft = soft_pixels(&doc, bp);
    let mut staged = if spec.look.is_some() { staging::problems(spec, bp, &doc, &soft) } else { Vec::new() };
    let mut passed = true;
    let mut items = Vec::new();
    let mut living = Vec::new();
    for item in &spec.items {
        let (mut visible_h, mut weak) = (0, 0);
        let (status, opaque, visible, spread) =
            match doc.layers.iter().position(|l| l.name == item.id) {
                None => ("missing_layer", 0u64, 0u64, 0u32),
                Some(idx) => {
                    let (opaque, visible, bbox_h) = measure(&doc, &soft, idx);
                    if spec.look.is_some() && item.role != Role::Backdrop {
                        visible_h = visible_height(&doc, &soft, idx);
                        weak = checks::weak_edge(
                            &image,
                            |x, y| is_opaque(&doc.layers[idx].pixels, x, y),
                            |x, y| is_visible(&doc, &soft, idx, x, y),
                        );
                    }
                    let tone = tone_of(&image, |x, y| is_visible(&doc, &soft, idx, x, y));
                    let floor = if item.role == Role::Backdrop { 10 } else { 40 };
                    let spread = tone.p90 - tone.p10;
                    let status = if opaque == 0 {
                        "empty"
                    } else if item.role != Role::Backdrop && (opaque < 24 || bbox_h < 8) {
                        "too_small"
                    } else if visible * 100 < opaque * floor {
                        "hidden"
                    } else if item.role != Role::Backdrop && spread < MIN_ITEM_SPREAD && !see_through(item) {
                        "unreadable"
                    } else {
                        "ok"
                    };
                    (status, opaque, visible, spread)
                }
            };
        let lost = lost_traits(&doc, &soft, item, bp);
        let status = if status == "ok" && !lost.is_empty() { "missing_traits" } else { status };
        let mut row = json!({
            "id": item.id,
            "subject": item.subject,
            "status": status,
            "opaque_px": opaque,
            "visible_px": visible,
            "tone_spread": spread,
            "missing_traits": lost,
        });
        if spec.look.is_some() {
            let mut problems = Vec::new();
            let floor = if item.role == Role::Backdrop { 10 } else { 40 };
            let shown = (visible * 100).checked_div(opaque).unwrap_or(0);
            match status {
                "missing_layer" => problems.push(problem(status, "item", "layers", 0, 1, "the blueprint has no layer for this item: run scene plan again".into())),
                "empty" => problems.push(problem(status, "item", "opaque_px", 0, 24, "nothing is painted on the canvas: check `at`, `h` and the parts".into())),
                "too_small" => problems.push(problem(status, "item", "opaque_px", opaque as i64, 24, format!("{opaque} pixels are painted, it needs at least 24 pixels and 8 rows: raise `h`"))),
                "hidden" => problems.push(problem(status, "item", "percent", shown as i64, floor as i64, format!("only {shown}% of it shows, it needs {floor}%: move it, or give it a smaller `depth` than what covers it"))),
                "unreadable" => problems.push(problem(status, "item", "tone_spread", spread.into(), MIN_ITEM_SPREAD.into(), format!("its luma spread is {spread}, it needs {MIN_ITEM_SPREAD}: add a lighter and a darker part"))),
                _ => {}
            }
            if !lost.is_empty() {
                let names = lost.join(", ");
                problems.push(problem("missing_traits", &names, "traits", lost.len() as i64, 0, format!("these traits do not show: {names}: uncover or enlarge their parts, or keep them on the canvas")));
            }
            problems.extend(staged.iter().filter(|(id, _)| *id == item.id).map(|(_, p)| p.clone()));
            let (faults, advice) = checks::geometry(item, (doc.width, doc.height));
            problems.extend(faults);
            row["advice"] = advice.into();
            if opaque > 0 {
                problems.extend(checks::presence(item.role, visible_h, doc.height, weak));
                if let Some(idx) = doc.layers.iter().position(|l| l.name == item.id) {
                    if item.role == Role::Backdrop {
                        problems.extend(weather(item, spec, &doc, &soft, idx));
                    } else if !see_through(item) && !doc.layers[idx].is_emissive {
                        // Inside the outline only: ink lines are not a tone of the form.
                        let lumas = inner_lumas(&doc, &soft, idx, &image);
                        problems.extend(checks::flat_tones(lumas));
                    }
                }
                if matches!(item.role, Role::Character | Role::Creature) {
                    living.push(visible_h);
                }
            }
            if status == "ok" {
                if let Some(first) = problems.first() {
                    row["status"] = first["check"].clone();
                }
            }
            row["problems"] = problems.into();
        }
        passed &= row["status"] == "ok";
        items.push(row);
    }
    let tone = tone_of(&image, |_, _| true);
    let tone_status = if tone.p95 < MIN_SCENE_P95 {
        "too_dark"
    } else if tone.p90 - tone.p10 < MIN_SCENE_SPREAD {
        "low_contrast"
    } else {
        "ok"
    };
    let (left_out, unclaimed) = brief_gaps(spec);
    let unexplained = spec.look.is_some() && !unclaimed.is_empty();
    passed &= tone_status == "ok" && left_out.is_empty() && !unexplained;
    let mut report = json!({
        "ok": true,
        "passed": passed,
        "command": "scene check",
        "title": spec.title,
        "items": items,
        "tone": {"status": tone_status, "p10": tone.p10, "p50": tone.p50, "p90": tone.p90, "p95": tone.p95},
        "brief": {
            "status": if !left_out.is_empty() { "missing_subjects" } else if unexplained { "unexplained_words" } else { "ok" },
            "missing_subjects": left_out,
            "unclaimed_words": unclaimed,
        },
    });
    if spec.look.is_some() {
        // Open sky may be flat: a `sky` source, or a drawn sky on the `sky_backdrop` plane.
        let sky: Vec<bool> = doc
            .layers
            .iter()
            .map(|l| {
                bp.layers.iter().any(|b| {
                    b.id == l.name
                        && (matches!(b.source, Source::Sky { .. })
                            || b.plane == Plane::SkyBackdrop && matches!(b.source, Source::Drawing(_)))
                })
            })
            .collect();
        let top = |x, y| doc.layers.iter().rposition(|l| l.visible && is_opaque(&l.pixels, x, y));
        let owner = |x, y| {
            let name = doc.layers[top(x, y)?].name.as_str();
            Some((name, spec.items.iter().any(|i| i.id == name && i.role == Role::Backdrop)))
        };
        let composition = checks::composition(&image, &living, |x, y| top(x, y).is_some_and(|i| sky[i]), owner);
        let mut advice: Vec<Value> = Vec::new();
        for row in report["items"].as_array().into_iter().flatten() {
            for a in row["advice"].as_array().into_iter().flatten() {
                let mut a = a.clone();
                a["item"] = row["id"].clone();
                advice.push(a);
            }
        }
        advice.extend(checks::repeats(&spec.items));
        advice.extend(checks::held(&spec.items));
        report["advice"] = advice.into();
        report["passed"] = (passed && composition["status"] == "ok").into();
        report["composition"] = composition;
        // Layers that are not items (from a base blueprint) still report their order.
        staged.retain(|(id, _)| !spec.items.iter().any(|i| &i.id == id));
        summarise(&mut report, staged);
    }
    report["next"] = next_step(&report).into();
    Ok(report)
}

/// What to do after this check, for the agent that just read it.
fn next_step(report: &Value) -> String {
    if report["passed"] == true {
        return "PASSED. Run preview, have a new stranger name the picture, then critic gate.".into();
    }
    let first = report["problems"][0]["check"].as_str().map_or_else(
        || "the statuses that are not `ok`".to_string(),
        |check| format!("problem 1 ({check} of {})", report["problems"][0]["item"].as_str().unwrap_or("scene")),
    );
    format!("NOT FINISHED. Fix {first}, then scene plan, run preview and scene check again.")
}

/// One element alone, without the rest of the scene: its sheet, its `status` and its `problems`. `small`,
/// `merged` and the composition checks are left out, since they need the full scene.
pub fn check_item(spec: &SceneSpec) -> Result<(PixelBuffer, Value), Vec<StudioError>> {
    let base = match &spec.look {
        Some(look) => {
            look.palette("scene-look")?;
            base_from_look(spec).expect("the look was just checked")
        }
        None => {
            return Err(vec![StudioError::new("E_SCENE_LOOK", "/look", "one item can only be planned from a `look`", "add `look` to the scene, or pass --blueprint instead of --item")]);
        }
    };
    let bp = plan_scene(spec, &base, None)?;
    let sheet = element_sheet(spec, &bp).map_err(|e| vec![e])?;
    let mut row = check_scene(spec, &bp, None)?["items"][0].take();
    let problems: Vec<Value> = row["problems"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|p| p["check"] != "small" && p["check"] != "merged")
        .cloned()
        .collect();
    row["status"] = problems.first().map_or(json!("ok"), |p| p["check"].clone());
    row["problems"] = problems.into();
    if let Some(advice) = row["advice"].as_array_mut() {
        advice.extend(checks::repeats(&spec.items));
    }
    Ok((sheet, row))
}

/// Every problem of the report in one list, most important first, and a one-line count.
fn summarise(report: &mut Value, loose: Vec<(String, Value)>) {
    const RANK: &[&str] = &["composition", "order", "scale", "unsupported", "apart", "drawing"];
    let mut all: Vec<(usize, Value)> = Vec::new();
    let mut add = |id: &str, mut p: Value| {
        let rank = match p["check"].as_str().unwrap_or_default() {
            "no_focal" | "blank" | "uncovered" | "tone" | "brief" => 0,
            "order" => 1,
            "scale" => 2,
            "unsupported" => 3,
            "apart" => 4,
            _ => 5,
        };
        p["item"] = id.into();
        all.push((rank, p));
    };
    for p in report["composition"]["problems"].as_array().into_iter().flatten() {
        add("scene", p.clone());
    }
    let brief = &report["brief"];
    let words = |v: &Value| v.as_array().into_iter().flatten().filter_map(Value::as_str).collect::<Vec<_>>().join(", ");
    match brief["status"].as_str() {
        Some("missing_subjects") => add("scene", json!({"check": "brief", "message": format!(
            "the brief names {} and no item shows it: add the item, or list the word in `omit`", words(&brief["missing_subjects"]))})),
        Some("unexplained_words") => add("scene", json!({"check": "brief", "message": format!(
            "no item covers the brief words {}: add an item, or say in `expressed` how the scene shows each", words(&brief["unclaimed_words"]))})),
        _ => {}
    }
    match report["tone"]["status"].as_str() {
        Some("too_dark") => add("scene", json!({"check": "tone", "message": "the picture is too dark: raise look.lighting.ambient, or use lighter materials"})),
        Some("low_contrast") => add("scene", json!({"check": "tone", "message": "the picture has too little contrast: give the subject a much lighter or darker material than what is behind it"})),
        _ => {}
    }
    for (id, p) in loose {
        add(&id, p);
    }
    for row in report["items"].as_array().into_iter().flatten() {
        for p in row["problems"].as_array().into_iter().flatten() {
            add(row["id"].as_str().unwrap_or_default(), p.clone());
        }
    }
    all.sort_by_key(|(rank, _)| *rank);
    let counts: Vec<String> = RANK
        .iter()
        .enumerate()
        .filter_map(|(r, name)| {
            let n = all.iter().filter(|(rank, _)| *rank == r).count();
            (n > 0).then(|| format!("{n} {name}"))
        })
        .collect();
    let summary = match all.len() {
        0 => "0 problems".to_string(),
        n => format!("{n} problems: {}", counts.join(", ")),
    };
    if !all.is_empty() {
        report["passed"] = false.into();
    }
    report["summary"] = summary.into();
    report["problems"] = all.into_iter().map(|(_, p)| p).collect::<Vec<_>>().into();
}

/// Per document layer, the pixels painted by `cover` parts (empty for layers without any). They hide nothing.
fn soft_pixels(doc: &Document, bp: &Blueprint) -> Vec<Vec<bool>> {
    doc.layers
        .iter()
        .map(|l| match bp.layers.iter().find(|b| b.id == l.name).map(|b| &b.source) {
            // A shadow is translucent: it hides nothing.
            Some(Source::GroundShadow { .. }) => vec![true; (doc.width * doc.height) as usize],
            Some(Source::Drawing(d)) if d.parts.iter().any(|p| p.cover.is_some()) => {
                drawing::cells(doc.width, doc.height, d, light_side(bp)).iter().map(|c| c.is_some_and(|c| c.soft)).collect()
            }
            _ => Vec::new(),
        })
        .collect()
}

/// A drawing made only of `cover` parts.
fn see_through(item: &SceneItem) -> bool {
    matches!(&item.source, Some(Source::Drawing(d)) if d.all_cover())
}

/// Luma of the lit picture at every visible pixel of layer `idx` that is not on its silhouette edge.
fn inner_lumas(doc: &Document, soft: &[Vec<bool>], idx: usize, image: &PixelBuffer) -> Vec<u32> {
    let own = &doc.layers[idx].pixels;
    let inner = |x: u32, y: u32| {
        x > 0 && y > 0 && [(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)].iter().all(|&(x, y)| is_opaque(own, x, y))
    };
    (0..doc.height)
        .flat_map(|y| (0..doc.width).map(move |x| (x, y)))
        .filter(|&(x, y)| is_visible(doc, soft, idx, x, y) && inner(x, y))
        .filter_map(|(x, y)| image.get(x, y).map(checks::luma))
        .collect()
}

/// A weather or dust backdrop on `lighting_fx` painted solid over much of the picture or of a subject.
fn weather(item: &SceneItem, spec: &SceneSpec, doc: &Document, soft: &[Vec<bool>], idx: usize) -> Option<Value> {
    if item.plane != Plane::LightingFx || !matches!(item.source, Some(Source::Drawing(_))) {
        return None;
    }
    let solid = |x: u32, y: u32| {
        is_opaque(&doc.layers[idx].pixels, x, y) && !soft[idx].get((y * doc.width + x) as usize).is_some_and(|&s| s)
    };
    let pixels = || (0..doc.height).flat_map(|y| (0..doc.width).map(move |x| (x, y)));
    let low = pixels().filter(|&(x, y)| y >= doc.height / 2 && solid(x, y)).count();
    let lower = low * 100 / (doc.width * (doc.height - doc.height / 2)) as usize;
    let hidden = spec
        .items
        .iter()
        .filter(|i| i.role != Role::Backdrop)
        .filter_map(|i| doc.layers.iter().position(|l| l.name == i.id).filter(|&l| l < idx).map(|l| (i, l)))
        .map(|(i, l)| {
            let own: Vec<(u32, u32)> = pixels().filter(|&(x, y)| is_opaque(&doc.layers[l].pixels, x, y)).collect();
            (own.iter().filter(|&&(x, y)| solid(x, y)).count() * 100 / own.len().max(1), i.id.as_str())
        })
        .max()
        .unwrap_or((0, ""));
    checks::opaque_weather(&item.id, lower, hidden)
}

fn visible_height(doc: &Document, soft: &[Vec<bool>], idx: usize) -> u32 {
    let rows: Vec<u32> = (0..doc.height)
        .filter(|&y| (0..doc.width).any(|x| is_visible(doc, soft, idx, x, y)))
        .collect();
    match (rows.first(), rows.last()) {
        (Some(a), Some(b)) => b - a + 1,
        _ => 0,
    }
}

/// An empty blueprint carrying the look, for scenes planned without a base file.
pub fn base_from_look(spec: &SceneSpec) -> Option<Blueprint> {
    let look = spec.look.as_ref()?;
    let (palette, glow) = look.palette("scene-look").ok()?;
    Some(Blueprint {
        schema: BLUEPRINT_SCHEMA,
        meta: Meta { title: spec.title.clone(), prompt: spec.brief.clone(), mode: Mode::Autopilot, seed: look.seed },
        canvas: BpCanvas { width: look.canvas[0], height: look.canvas[1], export_scale: 3 },
        palette,
        layers: Vec::new(),
        lighting: look.lights(&glow),
        variants: BTreeMap::new(),
        quality: Quality::default(),
    })
}

/// Element sheet: every drawn item alone, lit tone and solid silhouette side by side, before composition.
/// Tiles share one square size; each drawing is scaled by a whole number to fill it.
pub fn element_sheet(spec: &SceneSpec, bp: &Blueprint) -> Result<PixelBuffer, StudioError> {
    // Wide enough for a full-canvas drawing, so nothing is cut off on ordinary canvases.
    let side = bp.canvas.width.max(bp.canvas.height).clamp(200, 480);
    let fail = |e: String| StudioError::new("E_SCENE_SHEET", "", e, "shrink `look.canvas` or the drawing, and report this message: the sheet itself could not be laid out");
    let doc = build_document(bp, None)?;
    let mut tiles = Vec::new();
    for item in &spec.items {
        if !matches!(item.source, Some(Source::Drawing(_))) {
            continue;
        }
        let Some(layer) = doc.layers.iter().find(|l| l.name == item.id) else { continue };
        let Some((x0, y0, x1, y1)) = opaque_box(&layer.pixels) else { continue };
        let (w, h) = (x1 - x0 + 1, y1 - y0 + 1);
        // Never shrunk: shrinking would hide pixel faults. Only canvases over 480 pixels can crop.
        let (cw, ch) = (w.min(side), h.min(side));
        let k = (side / cw.max(ch)).clamp(1, MAX_SCALE);
        for solid in [false, true] {
            let mut crop = PixelBuffer::new(cw, ch).map_err(|e| fail(e.to_string()))?;
            for y in 0..ch {
                for x in 0..cw {
                    if let Some(p) = layer.pixels.get(x0 + x, y0 + y).filter(|p| p.a != 0) {
                        let p = if solid { Rgba8 { r: 240, g: 240, b: 240, a: 255 } } else { p };
                        let _ = crop.set(x, y, p);
                    }
                }
            }
            let big = scale(&crop, k).map_err(|e| fail(e.to_string()))?;
            let mut tile = PixelBuffer::new(side, side).map_err(|e| fail(e.to_string()))?;
            let (ox, oy) = ((side - big.width()) / 2, side - big.height());
            for y in 0..big.height() {
                for x in 0..big.width() {
                    if let Some(p) = big.get(x, y) {
                        let _ = tile.set(ox + x, oy + y, p);
                    }
                }
            }
            tiles.push((if solid { "SHAPE".to_string() } else { item.id.clone() }, tile));
        }
    }
    if tiles.is_empty() {
        return Err(StudioError::new("E_SCENE_SHEET", "", "no item has a drawing with a painted pixel", "give at least one item a `drawing` source with parts inside the canvas"));
    }
    label_grid(&tiles, 4).map_err(|e| fail(e.to_string()))
}

fn opaque_box(buf: &PixelBuffer) -> Option<(u32, u32, u32, u32)> {
    let mut b: Option<(u32, u32, u32, u32)> = None;
    for y in 0..buf.height() {
        for x in 0..buf.width() {
            if is_opaque(buf, x, y) {
                let r = b.get_or_insert((x, y, x, y));
                *r = (r.0.min(x), r.1.min(y), r.2.max(x), r.3.max(y));
            }
        }
    }
    b
}

/// Trait rules: names of real parts, and enough traits for a drawing in a scene with a `look`.
fn trait_errors(spec: &SceneSpec) -> Vec<StudioError> {
    let mut e = Vec::new();
    for (i, item) in spec.items.iter().enumerate() {
        let path = format!("/items/{i}/traits");
        let parts: &[crate::blueprint::Part] = match &item.source {
            Some(Source::Drawing(d)) => &d.parts,
            _ => &[],
        };
        let need = match (&spec.look, parts.is_empty(), item.role) {
            (None, _, _) | (_, true, _) => 0,
            (_, _, Role::Character | Role::Creature) => 3,
            _ => 1,
        };
        if item.traits.len() < need {
            e.push(StudioError::new(
                "E_SCENE_TRAITS",
                &path,
                format!("item {:?} lists {} traits; it needs {need}", item.id, item.traits.len()),
                "list the researched features that make the subject recognisable, each with the parts that show it",
            ));
        }
        for t in &item.traits {
            let unknown: Vec<&str> = t.parts.iter().filter(|p| !parts.iter().any(|q| &q.id == *p)).map(String::as_str).collect();
            if t.parts.is_empty() || !unknown.is_empty() {
                e.push(StudioError::new(
                    "E_SCENE_TRAITS",
                    &path,
                    format!("trait {:?} of {:?} needs parts that exist in its drawing; unknown: {:?}", t.name, item.id, unknown),
                    "name part ids from this item's drawing",
                ));
            }
        }
    }
    e
}

/// Traits with a part that shows fewer than 3 pixels in the finished scene.
fn lost_traits(doc: &Document, soft: &[Vec<bool>], item: &SceneItem, bp: &Blueprint) -> Vec<String> {
    let (Some(Source::Drawing(d)), Some(idx)) =
        (&item.source, doc.layers.iter().position(|l| l.name == item.id))
    else {
        return Vec::new();
    };
    let mut seen = vec![0u32; d.parts.len()];
    for (i, c) in drawing::cells(doc.width, doc.height, d, light_side(bp)).iter().enumerate() {
        if let Some(c) = c.filter(|c| c.body) {
            if is_visible(doc, soft, idx, i as u32 % doc.width, i as u32 / doc.width) {
                seen[usize::from(c.part)] += 1;
            }
        }
    }
    let shown = |id: &String| d.parts.iter().position(|p| &p.id == id).is_some_and(|i| seen[i] >= 3);
    item.traits.iter().filter(|t| !t.parts.iter().all(shown)).map(|t| t.name.clone()).collect()
}

/// Resolves one item to a source. `Ok(None)` means missing. `Err` means the catalog needs a field.
/// A present `source` never falls back to the catalog, so a mistyped file name shows up as missing.
fn resolve(
    i: usize,
    item: &SceneItem,
    assets: Option<&Path>,
) -> Result<Option<Source>, StudioError> {
    if let Some(source) = &item.source {
        return Ok(source_usable(source, assets).then(|| source.clone()));
    }
    let Some(entry) = catalog_entry(&item.subject) else {
        return Ok(None);
    };
    let field_error = |field: &str| {
        StudioError::new(
            "E_SCENE_ITEM",
            format!("/items/{i}/{field}"),
            format!(
                "catalog subject {:?} needs `{field}` on item {:?}",
                item.subject, item.id
            ),
            "set the field, or give the item an explicit source",
        )
    };
    let at = item.at.ok_or_else(|| field_error("at"))?;
    let h = item.h.ok_or_else(|| field_error("h"))?;
    let ramp = item.ramp.as_deref().ok_or_else(|| field_error("ramp"))?;
    let accent = item
        .accent
        .as_deref()
        .ok_or_else(|| field_error("accent"))?;
    if item.trim.is_some() && !matches!(entry, Entry::Figure { .. }) {
        return Err(StudioError::new(
            "E_SCENE_ITEM",
            format!("/items/{i}/trim"),
            format!(
                "catalog subject {:?} on item {:?} is not a figure and has no `trim`",
                item.subject, item.id
            ),
            "remove `trim`; only figures use it",
        ));
    }
    Ok(Some(build_source(entry, item, at, h, ramp, accent)))
}

fn catalog_entry(subject: &str) -> Option<Entry> {
    let key = subject.to_ascii_lowercase();
    CATALOG
        .iter()
        .find(|(name, _)| *name == key.as_str())
        .map(|(_, entry)| *entry)
}

fn build_source(
    entry: Entry,
    item: &SceneItem,
    at: [u32; 2],
    h: u16,
    ramp: &str,
    accent: &str,
) -> Source {
    let (x, y) = (at[0], at[1]);
    let ramp = ramp.to_string();
    let accent = accent.to_string();
    match entry {
        Entry::Figure {
            pose,
            headwear,
            held,
            outfit,
        } => Source::Figure {
            ramp,
            accent,
            x,
            y,
            h,
            pose,
            headwear,
            held,
            trim: item.trim.clone(),
            outfit,
            beard: headwear == Headwear::Tricorn,
            flip: item.flip,
        },
        Entry::Creature(form) => Source::Creature {
            ramp,
            accent,
            x,
            y,
            h,
            form,
            flip: item.flip,
        },
        Entry::Prop(form) => Source::Prop {
            ramp,
            accent,
            x,
            y,
            h,
            form,
            flip: item.flip,
        },
    }
}

/// An explicit source counts only if it is not `empty` and a raster's file exists under `assets`.
fn source_usable(source: &Source, assets: Option<&Path>) -> bool {
    match source {
        Source::Empty => false,
        Source::Raster { file, .. } => match (assets, safe_relative(file)) {
            (Some(dir), Ok(rel)) => dir.join(rel).is_file(),
            _ => false,
        },
        _ => true,
    }
}

/// `(opaque pixels, visible pixels, opaque bounding-box height)` for the layer at `idx`.
/// Visible means not covered by an opaque pixel of a layer drawn after it.
fn measure(doc: &Document, soft: &[Vec<bool>], idx: usize) -> (u64, u64, u32) {
    let layer = &doc.layers[idx];
    let (mut opaque, mut visible) = (0u64, 0u64);
    let (mut top, mut bottom) = (u32::MAX, 0u32);
    for y in 0..doc.height {
        for x in 0..doc.width {
            if !is_opaque(&layer.pixels, x, y) {
                continue;
            }
            opaque += 1;
            top = top.min(y);
            bottom = bottom.max(y);
            if is_visible(doc, soft, idx, x, y) {
                visible += 1;
            }
        }
    }
    let bbox_h = if opaque == 0 { 0 } else { bottom - top + 1 };
    (opaque, visible, bbox_h)
}

fn is_opaque(buf: &PixelBuffer, x: u32, y: u32) -> bool {
    buf.get(x, y).is_some_and(|p| p.a != 0)
}

/// Opaque in layer `idx` and not covered by a solid pixel of a layer drawn after it. See-through (`cover`)
/// pixels cover nothing.
fn is_visible(doc: &Document, soft: &[Vec<bool>], idx: usize, x: u32, y: u32) -> bool {
    let i = (y * doc.width + x) as usize;
    is_opaque(&doc.layers[idx].pixels, x, y)
        && !doc.layers[idx + 1..]
            .iter()
            .zip(&soft[idx + 1..])
            .any(|(l, s)| l.visible && is_opaque(&l.pixels, x, y) && !s.get(i).is_some_and(|&s| s))
}

/// Luma levels (0..=255) under which a scene or an item cannot be read. Measured on the shipped blueprints.
const MIN_SCENE_P95: u32 = 44;
const MIN_SCENE_SPREAD: u32 = 20;
const MIN_ITEM_SPREAD: u32 = 16;

#[derive(Default)]
struct Tone {
    p10: u32,
    p50: u32,
    p90: u32,
    p95: u32,
}

/// Luma percentiles of the pixels `keep` accepts. No pixels gives zeros.
fn tone_of(img: &PixelBuffer, keep: impl Fn(u32, u32) -> bool) -> Tone {
    let mut luma: Vec<u32> = (0..img.height())
        .flat_map(|y| (0..img.width()).map(move |x| (x, y)))
        .filter(|&(x, y)| keep(x, y))
        .filter_map(|(x, y)| img.get(x, y))
        .map(|p| (u32::from(p.r) * 54 + u32::from(p.g) * 183 + u32::from(p.b) * 19) / 256)
        .collect();
    if luma.is_empty() {
        return Tone::default();
    }
    luma.sort_unstable();
    let at = |k: usize| luma[(luma.len() - 1) * k / 100];
    Tone {
        p10: at(10),
        p50: at(50),
        p90: at(90),
        p95: at(95),
    }
}

/// The first frame as the preview shows it: lit, snapped and flattened.
fn lit_image(doc: &Document) -> Result<PixelBuffer, StudioError> {
    let lit = render_lit(doc);
    let layers: Vec<_> = doc
        .layers
        .iter()
        .zip(&lit)
        .filter(|(l, _)| l.visible)
        .map(|(l, p)| (p, l.opacity))
        .collect();
    flatten(doc.width, doc.height, &layers)
        .map_err(|e| StudioError::new("E_BP_LIMIT", "", e.to_string(), "fix the canvas size"))
}

/// Subject words the checker knows besides the catalog. They are drawn from an explicit source.
const SCENERY: &[&str] = &["pier"];
/// Names that stand for each other when the brief is compared with the items.
const SAME: &[&[&str]] = &[
    &["ship", "boat"],
    &["pine", "tree"],
    &["parrot", "bird"],
    &["campfire", "fire"],
];
/// Words that never name a subject. Only used to keep `unclaimed_words` short.
const FILLER: &[&str] = &[
    "the", "and", "with", "from", "into", "onto", "over", "above", "below", "under", "near",
    "behind", "beside", "between", "its", "his", "her", "their", "for", "that", "this", "has",
    "have", "are", "scene",
];

fn words(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(|w| w.to_lowercase())
        .collect()
}

/// `word` equals `name`, or is its plural in `s` or `es`.
fn names(word: &str, name: &str) -> bool {
    word.strip_prefix(name)
        .is_some_and(|rest| matches!(rest, "" | "s" | "es"))
}

/// `(known subjects in the brief that no item covers, other brief words that no item covers)`.
/// The first list fails the check. The second is advice: the checker cannot know which words are subjects.
fn brief_gaps(spec: &SceneSpec) -> (Vec<String>, Vec<String>) {
    let brief = words(&spec.brief);
    // `omit` entries claim words the same way item subjects do, so synonyms and plurals apply to both.
    let subjects: Vec<Vec<String>> = spec
        .items
        .iter()
        .map(|i| words(&i.subject))
        .chain(spec.omit.iter().map(|o| words(o)))
        .chain(spec.expressed.keys().map(|k| words(k)))
        .collect();
    // A phrase such as "seated figure" matches consecutive words; only the last word may be plural.
    let has = |text: &[String], phrase: &str| {
        let want: Vec<&str> = phrase.split(' ').collect();
        text.windows(want.len()).any(|w| {
            w.iter()
                .zip(&want)
                .enumerate()
                .all(|(i, (a, b))| a == b || (i + 1 == want.len() && names(a, b)))
        })
    };
    let covered = |name: &str| {
        let group = SAME.iter().find(|g| g.contains(&name)).copied();
        subjects.iter().any(|s| match group {
            Some(g) => g.iter().any(|n| has(s, n)),
            None => has(s, name),
        })
    };
    let known = || {
        CATALOG
            .iter()
            .map(|(n, _)| *n)
            .chain(SCENERY.iter().copied())
    };
    let left_out = known()
        .filter(|n| has(&brief, n) && !covered(n))
        .map(str::to_string)
        .collect();
    // A word of a phrase ("figure" of "seated figure") is known only when the whole phrase is in the brief.
    let named: Vec<&str> = known()
        .filter(|n| !n.contains(' ') || has(&brief, n))
        .flat_map(|n| n.split(' '))
        .collect();
    let mut unclaimed: Vec<String> = brief
        .into_iter()
        .filter(|w| w.len() > 2 && !FILLER.contains(&w.as_str()))
        .filter(|w| !named.iter().any(|n| names(w, n)))
        .filter(|w| !subjects.iter().flatten().any(|s| names(w, s)))
        .collect();
    unclaimed.sort();
    unclaimed.dedup();
    (left_out, unclaimed)
}
