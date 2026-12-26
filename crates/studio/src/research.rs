//! Element files and research records (plan 0019). A researcher states what a subject looks like, an artist
//! draws it, and the checks compare the two.

use crate::aim::{Place, Spot};
use crate::blueprint::{Source, is_slug};
use crate::error::StudioError;
use crate::generators::drawing;
use crate::rig;
use crate::scene::{Role, SceneItem, SceneSpec, Trait};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::io::Read;
use std::path::Path;

pub const ELEMENT_MAX_BYTES: u64 = 64 * 1024;

/// Body plans a `research.plan` may name, with their skeleton element files.
pub const PLANS: &[(&str, &str)] = &[
    ("biped", include_str!("../../../studio/bodies/biped.json")),
    (
        "seated-biped",
        include_str!("../../../studio/bodies/seated-biped.json"),
    ),
    (
        "quadruped",
        include_str!("../../../studio/bodies/quadruped.json"),
    ),
    ("bird", include_str!("../../../studio/bodies/bird.json")),
    ("fish", include_str!("../../../studio/bodies/fish.json")),
    (
        "many-legged",
        include_str!("../../../studio/bodies/many-legged.json"),
    ),
    (
        "wheeled-vehicle",
        include_str!("../../../studio/bodies/wheeled-vehicle.json"),
    ),
    (
        "building",
        include_str!("../../../studio/bodies/building.json"),
    ),
    ("tree", include_str!("../../../studio/bodies/tree.json")),
    ("room", include_str!("../../../studio/bodies/room.json")),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum View {
    Side,
    Front,
    ThreeQuarter,
    Top,
}

/// What the subject should look like. `aspect`, `h` and `w` are percents of the drawing's height.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Research {
    pub view: View,
    /// A body plan name, or `none`.
    pub plan: String,
    /// Width of the whole drawing as a percent of its height.
    pub aspect: u32,
    pub proportions: Vec<Proportion>,
    /// Part ids allowed to be detached from the rest.
    #[serde(default)]
    pub loose: Vec<String>,
    pub facts: Vec<Fact>,
}

/// Size of the named parts together.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Proportion {
    pub name: String,
    pub parts: Vec<String>,
    pub h: u32,
    pub w: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Fact {
    pub fact: String,
    /// `own knowledge`, or the `https://` address it was read at.
    pub source: String,
}

/// The shape of `elements/<id>.json`.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Element {
    #[serde(default)]
    research: Option<Research>,
    #[serde(default)]
    traits: Vec<Trait>,
    #[serde(default)]
    source: Option<Value>,
    /// Joints, when the file is a copy of a body plan: they must be the plan's. `source.body` uses the built-in
    /// ones.
    #[serde(default)]
    rig: Option<Value>,
}

/// Fills every item without a `source` from `<dir>/elements/<id>.json`, when that file exists. The item's
/// `at`, `h` and `flip` place a drawing. All problems of all items are returned together.
///
/// ```
/// use kilnlight_studio::research::load_elements;
/// use kilnlight_studio::scene::parse_scene;
/// let mut spec = parse_scene(include_bytes!("../../../studio/scenes/pirate-cove.scene.json")).unwrap();
/// let before = spec.clone();
/// load_elements(&mut spec, std::path::Path::new("no-such-dir")).unwrap();
/// assert_eq!(spec, before);
/// ```
pub fn load_elements(spec: &mut SceneSpec, dir: &Path) -> Result<(), Vec<StudioError>> {
    let all = spec.clone();
    load_among(spec, &all, dir)
}

/// [`load_elements`] for some of the items of a scene: `all` holds the others too, which poses may aim at.
pub(crate) fn load_among(
    spec: &mut SceneSpec,
    all: &SceneSpec,
    dir: &Path,
) -> Result<(), Vec<StudioError>> {
    let materials: Option<Vec<&str>> = spec
        .look
        .as_ref()
        .map(|l| l.materials.keys().map(String::as_str).collect());
    let spot = |name: &str| spot(&all.items, dir, materials.as_deref(), name);
    let errors: Vec<_> = spec
        .items
        .iter_mut()
        .filter(|item| item.source.is_none() && is_slug(&item.id))
        .filter_map(|item| load(item, dir, materials.as_deref(), &spot).err())
        .collect();
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}

fn load(
    item: &mut SceneItem,
    dir: &Path,
    materials: Option<&[&str]>,
    spot: &dyn Fn(&str) -> Spot,
) -> Result<(), StudioError> {
    let name = format!("elements/{}.json", item.id);
    let path = dir.join(&name);
    if !path.exists() {
        return Ok(());
    }
    let mut bytes = Vec::new();
    std::fs::File::open(&path)
        .and_then(|f| f.take(ELEMENT_MAX_BYTES + 1).read_to_end(&mut bytes))
        .map_err(|e| {
            let message = format!("item {:?}: cannot read {name}: {e}", item.id);
            StudioError::new("E_SCENE_ELEMENT", &name, message, "check the file")
        })?;
    merge(item, &bytes, materials, spot)
}

/// The canvas pixels of `item.part` (or of a whole `item`), for a pose that aims there. The other element is read
/// with its own `at` targets only, so two elements may aim at each other.
pub(crate) fn spot(
    items: &[SceneItem],
    dir: &Path,
    materials: Option<&[&str]>,
    name: &str,
) -> Spot {
    let (id, part) = name
        .split_once('.')
        .map_or((name, None), |(i, p)| (i, Some(p)));
    let Some(mut item) = items.iter().find(|i| i.id == id).cloned() else {
        let ids: Vec<_> = items.iter().map(|i| i.id.as_str()).collect();
        return Spot::Wrong(format!(
            "on {name:?}: there is no item {id:?}; write \"item.part\" with one of: {}",
            ids.join(", ")
        ));
    };
    let file = format!("elements/{id}.json");
    if item.source.is_none() {
        let later = |_: &str| Spot::Waiting("it aims elsewhere itself".into());
        if !dir.join(&file).exists() {
            return Spot::Waiting(format!("{file} is not written"));
        }
        if load(&mut item, dir, materials, &later).is_err() {
            return Spot::Waiting(format!("{file} has faults"));
        }
    }
    match &item.source {
        Some(Source::Drawing(d)) => match part {
            Some(p) if !d.parts.iter().any(|q| q.id == p) => {
                let ids: Vec<_> = d.parts.iter().map(|q| q.id.as_str()).collect();
                Spot::Wrong(format!(
                    "on {name:?}: {id} has no part {p:?}; use one of: {}",
                    ids.join(", ")
                ))
            }
            _ => Spot::Here(drawing::pixels(d, part)),
        },
        None | Some(Source::Empty) => Spot::Waiting(format!("{file} has no `source`")),
        Some(_) => Spot::Wrong(format!(
            "on {name:?}: {id} is not a drawing; give `at` [x, y] instead"
        )),
    }
}

/// Puts the contents of an element file into its item.
pub(crate) fn merge(
    item: &mut SceneItem,
    bytes: &[u8],
    materials: Option<&[&str]>,
    spot: &dyn Fn(&str) -> Spot,
) -> Result<(), StudioError> {
    let name = format!("elements/{}.json", item.id);
    let fail = |message: String, hint: &'static str| {
        StudioError::new(
            "E_SCENE_ELEMENT",
            &name,
            format!("item {:?}: {message}", item.id),
            hint,
        )
    };
    if !item.traits.is_empty() || item.research.is_some() {
        return Err(fail(
            format!("`traits` or `research` is in scene.json and {name} exists too"),
            "remove `traits` and `research` from the item in scene.json; the element file holds them",
        ));
    }
    if bytes.len() as u64 > ELEMENT_MAX_BYTES {
        return Err(fail(
            format!("{name} is over {ELEMENT_MAX_BYTES} bytes"),
            "draw with fewer parts or points",
        ));
    }
    let parse = |e: serde_json::Error| {
        fail(
            format!("{name}: {e}"),
            "fix the JSON: an object with `research`, `traits` and `source`",
        )
    };
    let element: Element = serde_json::from_slice(bytes).map_err(parse)?;
    if let Some(rig) = &element.rig {
        let plan = element
            .source
            .as_ref()
            .and_then(|s| s["body"].as_str())
            .or(element.research.as_ref().map(|r| r.plan.as_str()));
        let same = PLANS
            .iter()
            .find(|(name, _)| Some(*name) == plan)
            .and_then(|(_, text)| serde_json::from_str::<Value>(text).ok())
            .is_some_and(|body| body["rig"] == *rig);
        if !same {
            return Err(StudioError::new(
                "E_ELEMENT_RIG",
                &name,
                format!("item {:?}: `rig` is not that of its body plan", item.id),
                "remove `rig`: joints come from `source.body`; move them with `source.pose`",
            ));
        }
    }
    // A file without a drawing yet leaves the item missing; the catalog must not stand in for it.
    let mut source = Source::Empty;
    if let Some(mut value) = element.source {
        if let Some(map) = value
            .as_object_mut()
            .filter(|m| m.get("kind").is_some_and(|k| k == "drawing"))
        {
            if let Some([x, y]) = item.at {
                map.insert("x".into(), x.into());
                map.insert("y".into(), y.into());
            }
            if let Some(h) = item.h {
                map.insert("h".into(), h.into());
            }
            if ["x", "y", "h"].iter().any(|k| !map.contains_key(*k)) {
                return Err(fail(
                    "the drawing has no place".into(),
                    "give the item `at` [x, y] (ground point) and `h` (pixel height) in scene.json",
                ));
            }
        }
        source = if value.get("body").is_some() {
            if value.get("kind").is_none_or(|k| k != "drawing") {
                return Err(fail(
                    "a source with `body` needs kind drawing".into(),
                    "set \"kind\": \"drawing\"",
                ));
            }
            let number = |k: &str| value[k].as_f64().unwrap_or(0.0).round();
            let place = Place {
                id: &item.id,
                x: number("x") as i32,
                y: number("y") as i32,
                h: number("h") as u16,
                flip: item.flip ^ (value["flip"] == true),
                spot,
            };
            let (drawing, rigged) = rig::expand(value.clone(), materials, &place)
                .map_err(|m| fail(m, "change `source` as the message says; `kilnlight-studio scene bodies` lists joints, parts and ramps"))?;
            item.rigged = Some(rigged);
            Source::Drawing(drawing)
        } else {
            serde_json::from_value(value).map_err(parse)?
        };
        if let Source::Drawing(d) = &mut source {
            d.flip ^= item.flip;
        }
    }
    item.source = Some(source);
    item.traits = element.traits;
    item.research = element.research;
    Ok(())
}

/// Every drawing in a scene with a `look` needs complete research. One error per item, listing all faults.
pub(crate) fn research_errors(spec: &SceneSpec) -> Vec<StudioError> {
    if spec.look.is_none() {
        return Vec::new();
    }
    let mut errors = Vec::new();
    for (i, item) in spec.items.iter().enumerate() {
        let Some(Source::Drawing(d)) = &item.source else {
            continue;
        };
        let mut bad = Vec::new();
        match &item.research {
            None => bad.push("`research` is missing".to_string()),
            Some(r) => {
                let living = matches!(item.role, Role::Character | Role::Creature);
                let min = if living { 2 } else { 1 };
                if r.plan != "none" && !PLANS.iter().any(|(n, _)| *n == r.plan) {
                    let names: Vec<_> = PLANS.iter().map(|(n, _)| *n).collect();
                    bad.push(format!(
                        "research.plan {:?} is unknown; use none or one of: {}",
                        r.plan,
                        names.join(", ")
                    ));
                }
                if !(1..=2000).contains(&r.aspect) {
                    bad.push(format!(
                        "research.aspect is {}; want 1..=2000 (width as a percent of height)",
                        r.aspect
                    ));
                }
                if !(min..=8).contains(&r.proportions.len()) {
                    bad.push(format!(
                        "research.proportions has {} entries; want {min} to 8",
                        r.proportions.len()
                    ));
                }
                for p in &r.proportions {
                    if !(1..=2000).contains(&p.h) || !(1..=2000).contains(&p.w) {
                        bad.push(format!(
                            "research.proportions {:?}: h and w must be 1..=2000",
                            p.name
                        ));
                    }
                    let unknown: Vec<&str> = p
                        .parts
                        .iter()
                        .filter(|id| !d.parts.iter().any(|q| &q.id == *id))
                        .map(String::as_str)
                        .collect();
                    if p.parts.is_empty() {
                        bad.push(format!("research.proportions {:?} names no parts", p.name));
                    } else if !unknown.is_empty() {
                        bad.push(format!(
                            "research.proportions {:?} names parts that the drawing does not have: {}; give parts these ids",
                            p.name,
                            unknown.join(", ")
                        ));
                    }
                }
                if !(min..=12).contains(&r.facts.len()) {
                    bad.push(format!(
                        "research.facts has {} entries; want {min} to 12",
                        r.facts.len()
                    ));
                }
                for (n, f) in r.facts.iter().enumerate() {
                    let web = f
                        .source
                        .strip_prefix("https://")
                        .is_some_and(|rest| !rest.is_empty());
                    if f.fact.trim().is_empty() || !(web || f.source == "own knowledge") {
                        bad.push(format!("research.facts[{n}] needs a fact and a source that is \"own knowledge\" or an https:// address"));
                    }
                }
            }
        }
        if !bad.is_empty() {
            errors.push(StudioError::new(
                "E_SCENE_RESEARCH",
                format!("/items/{i}/research"),
                format!("item {:?}: {}", item.id, bad.join("; ")),
                "write `research` in elements/<id>.json (or on the item when its source is inline)",
            ));
        }
    }
    errors
}
