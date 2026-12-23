//! Scene spec v1: the agent's shot list. `plan_scene` turns it into a blueprint, `check_scene` reports
//! which subjects landed on the canvas. Deterministic: no clock, network, randomness or hash maps.

use crate::blueprint::{
    Blueprint, BpLayer, CreatureForm, Flags, Headwear, Held, Plane, Pose, PropForm, Source, is_slug,
};
use crate::build::build_document;
use crate::error::StudioError;
use crate::validate::validate;
use kilnlight_core::document::Document;
use kilnlight_core::pixels::PixelBuffer;
use kilnlight_io::paths::safe_relative;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::path::Path;

pub const SCENE_SCHEMA: u32 = 1;
pub const SCENE_MAX_BYTES: usize = 32 * 1024;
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
    #[serde(default)]
    pub at: Option<[u32; 2]>,
    /// Pixel height.
    #[serde(default)]
    pub h: Option<u16>,
    /// Main material ramp name.
    #[serde(default)]
    pub ramp: Option<String>,
    /// Second ramp name (skin, eyes, sail, flame, lettering).
    #[serde(default)]
    pub accent: Option<String>,
    #[serde(default)]
    pub flip: bool,
    #[serde(default)]
    pub source: Option<Source>,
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
            held: Held::None,
        },
    ),
    (
        "sailor",
        Entry::Figure {
            pose: Pose::Stand,
            headwear: Headwear::None,
            held: Held::None,
        },
    ),
    (
        "cook",
        Entry::Figure {
            pose: Pose::Stand,
            headwear: Headwear::CookCap,
            held: Held::Ladle,
        },
    ),
    (
        "customer",
        Entry::Figure {
            pose: Pose::Stand,
            headwear: Headwear::None,
            held: Held::Umbrella,
        },
    ),
    (
        "wanderer",
        Entry::Figure {
            pose: Pose::Walk,
            headwear: Headwear::Hood,
            held: Held::Lantern,
        },
    ),
    (
        "seated figure",
        Entry::Figure {
            pose: Pose::Sit,
            headwear: Headwear::None,
            held: Held::None,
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
    ("ship", Entry::Prop(PropForm::Boat)),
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
    e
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
    bp.meta.title = spec.title.clone();
    bp.meta.prompt = spec.brief.clone();
    let mut errors = Vec::new();
    let mut missing: Vec<&str> = Vec::new();
    for (i, item) in spec.items.iter().enumerate() {
        match resolve(i, item, assets) {
            Ok(Some(source)) => {
                let layer = BpLayer {
                    id: item.id.clone(),
                    plane: item.plane,
                    depth: item.depth,
                    flags: Flags::default(),
                    source,
                };
                match bp.layers.iter().position(|l| l.id == layer.id) {
                    Some(idx) => bp.layers[idx] = layer,
                    None => bp.layers.push(layer),
                }
            }
            Ok(None) => missing.push(item.subject.as_str()),
            Err(e) => errors.push(e),
        }
    }
    if !missing.is_empty() {
        errors.push(StudioError::new(
            "E_SCENE_NO_SOURCE",
            "/items",
            format!("no source for: {}", missing.join(", ")),
            "add a usable raster under --assets, give the item an explicit source, or use a catalog subject",
        ));
    }
    if !errors.is_empty() {
        return Err(errors);
    }
    bp.layers
        .sort_by_key(|l| std::cmp::Reverse(l.effective_depth()));
    let errs = validate(&bp);
    if errs.is_empty() { Ok(bp) } else { Err(errs) }
}

/// Measures every spec item in the built document.
///
/// Status: `missing_layer` (no layer with that id), `empty` (no opaque pixels), `too_small` (fewer than
/// 24 opaque pixels or a bounding box under 8 rows; not applied to backdrops), `hidden` (under 40% of the
/// opaque pixels are visible over the layers drawn after it), or `ok`. `passed` is true only when every item is `ok`.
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
    let mut passed = true;
    let mut items = Vec::new();
    for item in &spec.items {
        let (status, opaque, visible) = match doc.layers.iter().position(|l| l.name == item.id) {
            None => ("missing_layer", 0u64, 0u64),
            Some(idx) => {
                let (opaque, visible, bbox_h) = measure(&doc, idx);
                let status = if opaque == 0 {
                    "empty"
                } else if item.role != Role::Backdrop && (opaque < 24 || bbox_h < 8) {
                    "too_small"
                } else if visible * 5 < opaque * 2 {
                    "hidden"
                } else {
                    "ok"
                };
                (status, opaque, visible)
            }
        };
        passed &= status == "ok";
        items.push(json!({
            "id": item.id,
            "subject": item.subject,
            "status": status,
            "opaque_px": opaque,
            "visible_px": visible,
        }));
    }
    Ok(json!({
        "ok": true,
        "passed": passed,
        "command": "scene check",
        "title": spec.title,
        "items": items,
    }))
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
        } => Source::Figure {
            ramp,
            accent,
            x,
            y,
            h,
            pose,
            headwear,
            held,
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
fn measure(doc: &Document, idx: usize) -> (u64, u64, u32) {
    let layer = &doc.layers[idx];
    let nearer = &doc.layers[idx + 1..];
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
            if !nearer
                .iter()
                .any(|l| l.visible && is_opaque(&l.pixels, x, y))
            {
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
