//! `scene validate`: every fault of a scene and its element files at once, without drawing. The shape of the
//! JSON is checked against the generated schemas, so each unknown, missing or mistyped field is its own fault;
//! what parses then goes through the same rules as `scene plan`. The verdict itself is the loader's: what
//! [`load_scene`] and `plan` accept has no faults, and what they reject has at least one.

use crate::blueprint::{Flags, Part, is_slug};
use crate::error::StudioError;
use crate::look::Look;
use crate::research::{ELEMENT_MAX_BYTES, Element, Research, load_among, merge, spot};
use crate::rig::{Move, Posed};
use crate::scene::{
    SCENE_MAX_BYTES, SceneItem, SceneSpec, base_from_look, parse_scene, plan_scene, unresolved,
    validate_spec,
};
use crate::staging;
use schemars::schema_for;
use serde_json::{Value, json};
use std::fs;
use std::io::Read;
use std::path::Path;

/// The scene spec with its element files merged in: what `scene plan`, `sheet` and `check` work on. With
/// `item`, only that item and its file are read.
///
/// ```
/// use kilnlight_studio::validate_scene::load_scene;
/// use std::path::Path;
/// let scene = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../studio/scenes/pirate-cove.scene.json");
/// assert_eq!(load_scene(&scene, Some("ship")).unwrap().items.len(), 1);
/// ```
pub fn load_scene(scene: &Path, item: Option<&str>) -> Result<SceneSpec, Vec<StudioError>> {
    let bytes = fs::read(scene).map_err(|e| vec![io_error(scene, &e)])?;
    let mut spec = parse_scene(&bytes)?;
    let all = spec.clone();
    if let Some(id) = item {
        spec.items.retain(|i| i.id == id);
        if spec.items.is_empty() {
            return Err(vec![no_item(id)]);
        }
    }
    load_among(&mut spec, &all, scene.parent().unwrap_or(Path::new(".")))?;
    Ok(spec)
}

fn io_error(scene: &Path, e: &std::io::Error) -> StudioError {
    StudioError::new(
        "E_BUILD_IO",
        "",
        format!("{}: {e}", scene.display()),
        "check the file path",
    )
}

fn no_item(id: &str) -> StudioError {
    StudioError::new(
        "E_CLI_USAGE",
        "",
        format!("no item {id:?} in the scene"),
        "name one of the item ids",
    )
}

/// Loads and plans as `scene plan` does. Without a `look` there is no base to plan on, so only the rules
/// that need none run.
fn accept(scene: &Path, item: Option<&str>) -> Result<(), Vec<StudioError>> {
    let spec = load_scene(scene, item)?;
    let errors = match &spec.look {
        Some(look) => {
            look.palette("scene-look")?;
            let base = base_from_look(&spec).expect("the look was just checked");
            plan_scene(&spec, &base, None).err().unwrap_or_default()
        }
        None => unresolved(&spec),
    };
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}

/// Checks `scene` and the element files beside it (only `item`'s, when given) and returns the faults, each
/// `{file, path, code, message, fix}` and, for a wrong name or type, `allowed`.
///
/// ```
/// use kilnlight_studio::validate_scene::validate_scene;
/// use std::path::Path;
/// let scene = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../studio/scenes/pirate-cove.scene.json");
/// assert!(validate_scene(&scene, None).unwrap().is_empty());
/// ```
pub fn validate_scene(scene: &Path, item: Option<&str>) -> Result<Vec<Value>, StudioError> {
    let file = scene
        .file_name()
        .map_or_else(|| "scene.json".into(), |n| n.to_string_lossy().into_owned());
    let bytes = read_capped(scene, SCENE_MAX_BYTES as u64).map_err(|e| io_error(scene, &e))?;
    let Err(rejected) = accept(scene, item) else {
        return Ok(Vec::new());
    };
    let mut faults = Faults::default();
    let Some(mut value) = faults.json(&file, &bytes, SCENE_MAX_BYTES as u64) else {
        return Ok(faults.0);
    };
    let ids: Vec<String> = value["items"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|i| i["id"].as_str().unwrap_or_default().to_string())
        .collect();
    if let Some(id) = item.filter(|id| !ids.iter().any(|i| i == id)) {
        return Err(no_item(id));
    }
    let wanted = |i: usize| item.is_none_or(|id| ids[i] == id);
    let schema = schema_for!(SceneSpec).to_value();
    faults.shape(&file, "", &mut value, &schema, &schema);

    // Items that parse take part in the rules; `index` is each one's place in the file.
    let raw = value
        .get_mut("items")
        .and_then(Value::as_array_mut)
        .map(std::mem::take)
        .unwrap_or_default();
    // One that does not parse is stood in for by its id, so that no other item seems to name a stranger.
    let (mut items, mut stub) = (Vec::new(), Vec::new());
    for (i, v) in raw.into_iter().enumerate() {
        let parsed = serde_json::from_value::<SceneItem>(v).map_err(|e| {
            faults.fallback(&file, &format!("/items/{i}"), &e.to_string());
        });
        stub.push(parsed.is_err());
        let stand_in = || {
            let v = json!({"id": ids[i], "subject": "unread", "role": "backdrop", "plane": "mid_props"});
            serde_json::from_value(v).expect("a minimal item")
        };
        items.push(parsed.unwrap_or_else(|()| stand_in()));
    }
    let index: Vec<usize> = (0..items.len()).collect();
    let spec = match serde_json::from_value::<SceneSpec>(value) {
        Ok(spec) => Some(spec),
        Err(e) => {
            faults.fallback(&file, "", &e.to_string());
            None
        }
    };
    let look = spec.as_ref().and_then(|s| s.look.clone());
    let dir = scene.parent().unwrap_or(Path::new("."));
    let mut in_element = vec![false; items.len()];
    let mut broken = stub.clone();
    let materials: Option<Vec<&str>> = look
        .as_ref()
        .map(|l: &Look| l.materials.keys().map(String::as_str).collect());
    let mut spec = spec.map(|mut s| {
        s.items = items.clone();
        s
    });
    if let Some(s) = &spec {
        for e in validate_spec(s)
            .into_iter()
            .chain(staging::missing_errors(s))
        {
            let of_stub = stub
                .iter()
                .enumerate()
                .any(|(i, &x)| x && e.path.starts_with(&format!("/items/{i}/")));
            if !of_stub {
                faults.rule(&file, &e, &index, &[], &ids, item);
            }
        }
    }
    let all = items.clone();
    let look_at = |name: &str| spot(&all, dir, materials.as_deref(), name);
    for (n, parsed) in items.iter_mut().enumerate() {
        if stub[n] || !wanted(n) || parsed.source.is_some() || !is_slug(&parsed.id) {
            continue;
        }
        let name = format!("elements/{}.json", parsed.id);
        let path = dir.join(&name);
        if !path.exists() {
            continue;
        }
        in_element[n] = true;
        // Unknown fields are removed before the merge, so only other faults can explain its failure.
        let explains = |f: &&Value| {
            f["file"] == name.as_str()
                && !f["message"]
                    .as_str()
                    .is_some_and(|m| m.starts_with("unknown field"))
        };
        let bytes = match read_capped(&path, ELEMENT_MAX_BYTES) {
            Ok(b) => b,
            Err(e) => {
                faults.add(
                    &name,
                    "",
                    "E_SCENE_ELEMENT",
                    format!("cannot read: {e}"),
                    None,
                    "check the file".into(),
                );
                broken[n] = true;
                continue;
            }
        };
        let Some(mut element) = faults.json(&name, &bytes, ELEMENT_MAX_BYTES) else {
            broken[n] = true;
            continue;
        };
        faults.element(&name, &mut element);
        let cleaned = serde_json::to_vec(&element).expect("json");
        if let Err(e) = merge(parsed, &cleaned, materials.as_deref(), &look_at) {
            // A shape fault already reported says the same thing more exactly.
            if !faults.0.iter().any(|f| explains(&f)) {
                faults.add(&name, "", e.code, e.message, None, e.hint.into());
            }
            broken[n] = true;
        }
    }
    if let Some(s) = spec.as_mut().filter(|s| s.look.is_some()) {
        let keep: Vec<usize> = (0..items.len())
            .filter(|&n| !broken[n] && wanted(n))
            .collect();
        s.items = keep.iter().map(|&n| items[n].clone()).collect();
        let index = keep.clone();
        let in_element: Vec<bool> = keep.iter().map(|&n| in_element[n]).collect();
        let planned = match base_from_look(s) {
            Some(base) => plan_scene(s, &base, None).err(),
            None => s.look.as_ref().and_then(|l| l.palette("scene-look").err()),
        };
        let told = staging::missing_errors(s);
        for e in planned
            .into_iter()
            .flatten()
            .filter(|e| !s.items.is_empty() && !told.contains(e))
        {
            faults.rule(&file, &e, &index, &in_element, &ids, item);
        }
    }
    // The loader says no and nothing above explains why: report what it said.
    if faults.0.is_empty() {
        for e in &rejected {
            faults.add(
                &file,
                &e.path,
                e.code,
                e.message.clone(),
                None,
                e.hint.into(),
            );
        }
    }
    Ok(faults.0)
}

pub(crate) fn read_capped(path: &Path, max: u64) -> std::io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    fs::File::open(path)?
        .take(max + 1)
        .read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// A `parts` entry under a `body`: a [`Part`] plus the fields `rig` takes out before reading it. Each entry
/// overrides or adds a part, so no field is required.
fn body_part() -> Value {
    let mut part = schema_for!(Part).to_value();
    if let Some(map) = part.as_object_mut() {
        map.remove("required");
    }
    part["properties"]["on"] = json!({"type": "string"});
    part["properties"]["behind"] = json!({"type": ["boolean", "string"]});
    part["properties"]["level"] = json!({"type": "boolean"});
    // `rig` checks what is inside.
    part["properties"]["cloth"] = json!({"type": "object"});
    part
}

/// Where a field of each object may be written, for "it belongs there".
fn homes() -> Vec<(&'static str, Vec<String>)> {
    let keys = |schema: &Value| -> Vec<String> {
        schema["properties"]
            .as_object()
            .map(|p| p.keys().cloned().collect())
            .unwrap_or_default()
    };
    let scene = schema_for!(SceneSpec).to_value();
    let drawing = scene["$defs"]["Source"]["oneOf"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|b| b["properties"]["kind"]["const"] == "drawing")
        .map(&keys)
        .unwrap_or_default();
    vec![
        ("`source` in elements/<id>.json", drawing),
        (
            "an item in scene.json",
            keys(&schema_for!(SceneItem).to_value()),
        ),
        (
            "a part in `source.parts`",
            keys(&schema_for!(Part).to_value()),
        ),
        (
            "a part in `source.parts` of a `source` with `body`",
            keys(&body_part()),
        ),
        (
            "`source` with a `body`",
            keys(&schema_for!(Posed).to_value()),
        ),
        ("`source.pose.<joint>`", keys(&schema_for!(Move).to_value())),
        (
            "`research` in elements/<id>.json",
            keys(&schema_for!(Research).to_value()),
        ),
        (
            "the top of elements/<id>.json",
            keys(&schema_for!(Element).to_value()),
        ),
        ("`look` in scene.json", keys(&schema_for!(Look).to_value())),
        ("the top of scene.json", keys(&scene)),
        ("an item's `flags`", keys(&schema_for!(Flags).to_value())),
    ]
}

#[derive(Default)]
struct Faults(Vec<Value>);

impl Faults {
    fn add(
        &mut self,
        file: &str,
        path: &str,
        code: &str,
        message: String,
        allowed: Option<String>,
        fix: String,
    ) {
        let mut row =
            json!({"file": file, "path": path, "code": code, "message": message, "fix": fix});
        if let Some(allowed) = allowed {
            row["allowed"] = allowed.into();
        }
        self.0.push(row);
    }

    fn json(&mut self, file: &str, bytes: &[u8], max: u64) -> Option<Value> {
        if bytes.len() as u64 > max {
            self.add(
                file,
                "",
                "E_SCENE_PARSE",
                format!("the file is over {max} bytes"),
                None,
                "shorten it".into(),
            );
            return None;
        }
        serde_json::from_slice(bytes)
            .map_err(|e| {
                self.add(
                    file,
                    "",
                    "E_SCENE_PARSE",
                    format!("not JSON: {e}"),
                    None,
                    "fix the syntax at that line and column".into(),
                )
            })
            .ok()
    }

    /// A parse error that no shape fault under `path` explains.
    fn fallback(&mut self, file: &str, path: &str, message: &str) {
        let told = self
            .0
            .iter()
            .any(|f| f["file"] == file && f["path"].as_str().is_some_and(|p| p.starts_with(path)));
        if !told {
            self.add(
                file,
                path,
                "E_SCENE_PARSE",
                message.into(),
                None,
                "fix the value at this path".into(),
            );
        }
    }

    /// A fault of the shared rules, moved to the file and path where it is written.
    fn rule(
        &mut self,
        file: &str,
        e: &StudioError,
        index: &[usize],
        in_element: &[bool],
        ids: &[String],
        item: Option<&str>,
    ) {
        let (mut file, mut path) = (file.to_string(), e.path.clone());
        if let Some(rest) = e.path.strip_prefix("/items/") {
            let (n, field) = rest
                .split_once('/')
                .map_or((rest, None), |(n, f)| (n, Some(f)));
            if let Some((n, &i)) = n
                .parse::<usize>()
                .ok()
                .and_then(|n| Some((n, index.get(n)?)))
            {
                if item.is_some_and(|id| ids[i] != id) {
                    return;
                }
                path = format!("/items/{i}");
                if let Some(field) = field {
                    path = format!("{path}/{field}");
                    if in_element.get(n) == Some(&true)
                        && (field.starts_with("research") || field.starts_with("traits"))
                    {
                        (file, path) = (format!("elements/{}.json", ids[i]), format!("/{field}"));
                    }
                }
            }
        }
        self.add(&file, &path, e.code, e.message.clone(), None, e.hint.into());
    }

    /// The top of an element file, then its `source`, whose shape depends on whether it poses a body.
    fn element(&mut self, file: &str, value: &mut Value) {
        let schema = schema_for!(Element).to_value();
        self.shape(file, "", value, &schema, &schema);
        let Some(source) = value.get_mut("source").filter(|s| s.is_object()) else {
            return;
        };
        if source.get("body").is_some() {
            let schema = schema_for!(Posed).to_value();
            self.shape(file, "/source", source, &schema, &schema);
            let part = body_part();
            for (i, p) in source
                .get_mut("parts")
                .and_then(Value::as_array_mut)
                .into_iter()
                .flatten()
                .enumerate()
            {
                self.shape(file, &format!("/source/parts/{i}"), p, &part, &part);
            }
        } else {
            // `x`, `y` and `h` come from the item in scene.json.
            let mut schema = schema_for!(crate::blueprint::Source).to_value();
            for branch in schema["oneOf"].as_array_mut().into_iter().flatten() {
                if branch["properties"]["kind"]["const"] == "drawing" {
                    if let Some(required) = branch["required"].as_array_mut() {
                        required.retain(|r| !["x", "y", "h"].iter().any(|k| r == k));
                    }
                }
            }
            self.shape(file, "/source", source, &schema, &schema);
        }
    }

    /// Walks `value` along `schema`, reporting every mismatch. Unknown fields are removed, so that the rules
    /// can still run on the rest. Covers what the generated schemas use.
    fn shape(&mut self, file: &str, path: &str, value: &mut Value, schema: &Value, root: &Value) {
        if let Some(name) = schema["$ref"]
            .as_str()
            .and_then(|r| r.strip_prefix("#/$defs/"))
        {
            return self.shape(file, path, value, &root["$defs"][name], root);
        }
        if let Some(any) = schema["anyOf"].as_array() {
            if !value.is_null() {
                if let Some(branch) = any.iter().find(|b| b["type"] != "null") {
                    self.shape(file, path, value, branch, root);
                }
            }
            return;
        }
        if let Some(one) = schema["oneOf"].as_array() {
            let tag = |b: &Value| -> Option<String> {
                b["properties"]["kind"]["const"]
                    .as_str()
                    .or_else(|| b["required"][0].as_str())
                    .map(str::to_string)
            };
            let fits = one.iter().find(|b| {
                b["const"] == *value && !value.is_null()
                    || b["enum"].as_array().is_some_and(|e| e.contains(value))
                    || b["properties"]["kind"]["const"]
                        .as_str()
                        .is_some_and(|k| value["kind"] == k)
                    || b["properties"]["kind"].is_null()
                        && b["required"][0]
                            .as_str()
                            .is_some_and(|k| value.get(k).is_some())
            });
            match fits {
                Some(branch) => self.shape(file, path, value, branch, root),
                None => {
                    let names: Vec<String> = one
                        .iter()
                        .flat_map(|b| {
                            let words = b["enum"]
                                .as_array()
                                .into_iter()
                                .flatten()
                                .chain([&b["const"]]);
                            words
                                .filter_map(Value::as_str)
                                .map(str::to_string)
                                .chain(tag(b))
                        })
                        .collect();
                    let allowed = names.join(", ");
                    // A listed name written bare: it takes a value.
                    let bare = value.as_str().filter(|v| names.iter().any(|n| n == v));
                    let (message, fix) = match bare {
                        Some(n) => (
                            format!("\"{n}\" needs a value"),
                            format!("write it as an object, {{\"{n}\": <value>}}, for example \"texture\": {{\"speckle\": 5}}"),
                        ),
                        None => (format!("{} is not one of the allowed forms", brief(value)), "use one of the allowed names".into()),
                    };
                    self.add(file, path, "E_SCENE_PARSE", message, Some(allowed), fix);
                }
            }
            return;
        }
        if let Some(words) = schema["enum"].as_array() {
            if !words.contains(value) {
                let allowed = words
                    .iter()
                    .filter_map(Value::as_str)
                    .collect::<Vec<_>>()
                    .join(", ");
                self.add(
                    file,
                    path,
                    "E_SCENE_PARSE",
                    format!("{} is not allowed", brief(value)),
                    Some(allowed),
                    "use one of the allowed names".into(),
                );
            }
            return;
        }
        let types: Vec<&str> = match &schema["type"] {
            Value::String(t) => vec![t],
            Value::Array(t) => t.iter().filter_map(Value::as_str).collect(),
            _ => Vec::new(),
        };
        let is = |t: &str| match t {
            "object" => value.is_object(),
            "array" => value.is_array(),
            "string" => value.is_string(),
            "boolean" => value.is_boolean(),
            "null" => value.is_null(),
            "integer" => value.is_i64() || value.is_u64(),
            "number" => value.is_number(),
            _ => true,
        };
        if !types.is_empty() && !types.iter().any(|t| is(t)) {
            let allowed = types
                .iter()
                .filter(|&&t| t != "null")
                .copied()
                .collect::<Vec<_>>()
                .join(" or ");
            let fix = format!("write a value of type: {allowed}");
            self.add(
                file,
                path,
                "E_SCENE_PARSE",
                format!("{} has the wrong type", brief(value)),
                Some(allowed),
                fix,
            );
            return;
        }
        if let Some(n) = value.as_f64() {
            let (low, high) = (schema["minimum"].as_f64(), schema["maximum"].as_f64());
            if low.is_some_and(|l| n < l) || high.is_some_and(|h| n > h) {
                let range = format!("{}..{}", schema["minimum"], schema["maximum"]);
                self.add(
                    file,
                    path,
                    "E_SCENE_PARSE",
                    format!("{n} is out of range"),
                    Some(range),
                    "use a number in the range".into(),
                );
            }
        }
        if let Some(list) = value.as_array_mut() {
            let (low, high) = (schema["minItems"].as_u64(), schema["maxItems"].as_u64());
            if low.is_some_and(|l| (list.len() as u64) < l)
                || high.is_some_and(|h| list.len() as u64 > h)
            {
                let range = format!("{}..{} entries", schema["minItems"], schema["maxItems"]);
                self.add(
                    file,
                    path,
                    "E_SCENE_PARSE",
                    format!("the list has {} entries", list.len()),
                    Some(range),
                    "add or remove entries".into(),
                );
            }
            for (i, v) in list.iter_mut().enumerate() {
                let item = schema["prefixItems"].get(i).unwrap_or(&schema["items"]);
                self.shape(file, &format!("{path}/{i}"), v, item, root);
            }
        }
        let Some(map) = value.as_object_mut() else {
            return;
        };
        for key in schema["required"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
        {
            if !map.contains_key(key) {
                self.add(
                    file,
                    path,
                    "E_SCENE_PARSE",
                    format!("field `{key}` is missing"),
                    None,
                    format!("add `{key}`"),
                );
            }
        }
        let known = schema["properties"].as_object();
        let extra = &schema["additionalProperties"];
        let mut unknown = Vec::new();
        for (key, v) in map.iter_mut() {
            let at = format!("{path}/{key}");
            match known.and_then(|k| k.get(key)) {
                Some(s) => self.shape(file, &at, v, s, root),
                None if extra.is_object() => self.shape(file, &at, v, extra, root),
                None if *extra == Value::Bool(false) => unknown.push(key.clone()),
                None => {}
            }
        }
        for key in unknown {
            map.remove(&key);
            let allowed = known.map(|k| k.keys().cloned().collect::<Vec<_>>().join(", "));
            let found: Vec<&str> = homes()
                .into_iter()
                .filter(|(_, keys)| keys.contains(&key))
                .map(|(home, _)| home)
                .collect();
            let fix = if found.is_empty() {
                format!("remove `{key}` or rename it to an allowed field")
            } else {
                format!(
                    "`{key}` does not go here; it belongs in {}",
                    found.join(" or ")
                )
            };
            self.add(
                file,
                &format!("{path}/{key}"),
                "E_SCENE_PARSE",
                format!("unknown field `{key}`"),
                allowed,
                fix,
            );
        }
    }
}

/// A value, short enough to quote.
fn brief(value: &Value) -> String {
    let text = value.to_string();
    match text.char_indices().nth(40) {
        Some((i, _)) => format!("{}...", &text[..i]),
        None => text,
    }
}
