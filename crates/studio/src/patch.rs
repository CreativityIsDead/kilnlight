use crate::blueprint::Blueprint;
use crate::error::StudioError;
use crate::validate::validate;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PatchKind {
    Replace,
    Add,
    Remove,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PatchOp {
    pub op: PatchKind,
    pub path: String,
    #[serde(default)]
    pub value: Value,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Whitelist {
    Author,
    Critic,
}

/// RFC 6902 subset: `replace`, `add`, and `remove`. Atomic: nothing is returned unless every op applies AND the result validates.
///
/// ```
/// use kilnlight_studio::patch::{apply_patch, PatchKind, PatchOp, Whitelist};
/// use kilnlight_studio::validate::parse_and_validate;
/// let raw = include_bytes!("../../../studio/blueprints/victorian-greenhouse.blueprint.json");
/// let bp = parse_and_validate(raw).unwrap();
/// let ops = [PatchOp { op: PatchKind::Replace, path: "/meta/title".into(), value: "Night glass".into() }];
/// assert_eq!(apply_patch(&bp, &ops, Whitelist::Author).unwrap().meta.title, "Night glass");
/// ```
pub fn apply_patch(
    bp: &Blueprint,
    ops: &[PatchOp],
    whitelist: Whitelist,
) -> Result<Blueprint, Vec<StudioError>> {
    if whitelist == Whitelist::Critic && ops.len() > 8 {
        return Err(vec![StudioError::new(
            "E_BP_PATCH_LIMIT",
            "",
            format!("critic patches may have at most 8 ops, got {}", ops.len()),
            "split the patch or drop ops",
        )]);
    }
    let mut value = serde_json::to_value(bp).expect("blueprint serialises");
    for (i, op) in ops.iter().enumerate() {
        if !path_allowed(&op.path, whitelist) {
            return Err(vec![StudioError::new(
                "E_BP_PATCH_PATH",
                &op.path,
                format!("patch op {i} path {} is not allowed", op.path),
                "use a whitelisted JSON pointer",
            )]);
        }
        if let Err(err) = apply_one(&mut value, op) {
            return Err(vec![err]);
        }
    }
    let next: Blueprint = serde_json::from_value(value).map_err(|e| {
        vec![StudioError::new(
            "E_BP_PARSE",
            "",
            e.to_string(),
            "the patched JSON must still match the blueprint schema",
        )]
    })?;
    let errors = validate(&next);
    if errors.is_empty() {
        Ok(next)
    } else {
        Err(errors)
    }
}

fn path_allowed(path: &str, whitelist: Whitelist) -> bool {
    if !path.starts_with('/') {
        return false;
    }
    match whitelist {
        Whitelist::Author => !matches!(path, "/schema" | "/meta" | "/meta/seed"),
        Whitelist::Critic => critic_path(path),
    }
}

fn critic_path(path: &str) -> bool {
    if path == "/lighting" || path.starts_with("/lighting/") {
        return true;
    }
    if path == "/variants" || path.starts_with("/variants/") {
        return true;
    }
    if path == "/palette/name" || path == "/palette/colors" || path.starts_with("/palette/colors/")
    {
        return true;
    }
    if path == "/layers/-" {
        return true;
    }
    let parts: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
    if parts.len() == 2 && parts[0] == "layers" && parts[1].parse::<usize>().is_ok() {
        return true;
    }
    if parts.len() >= 3 && parts[0] == "layers" && parts[1].parse::<usize>().is_ok() {
        if parts.len() == 3 && (parts[2] == "depth" || parts[2] == "source") {
            return true;
        }
        if parts.len() >= 4 && parts[2] == "flags" {
            return true;
        }
        if parts.len() == 4 && parts[2] == "source" {
            return matches!(
                parts[3],
                "ramp"
                    | "bands"
                    | "count"
                    | "spacing"
                    | "teeth"
                    | "r"
                    | "beam"
                    | "corners"
                    | "outline"
                    | "style"
                    | "form"
                    | "spiral"
                    | "density"
                    | "h"
                    | "rect"
                    | "x"
                    | "y"
                    | "cx"
                    | "cy"
                    | "bbox"
                    | "kind"
            );
        }
    }
    false
}

fn apply_one(root: &mut Value, op: &PatchOp) -> Result<(), StudioError> {
    let parts: Vec<&str> = op.path.split('/').skip(1).collect();
    if parts.is_empty() || parts.iter().any(|p| p.is_empty()) {
        return Err(StudioError::new(
            "E_BP_PATCH_PATH",
            &op.path,
            "patch path must be a non-empty JSON pointer",
            "use a path such as /layers/0/depth",
        ));
    }
    let (last, parents) = parts.split_last().unwrap();
    let mut cur = root;
    for p in parents {
        cur = child_mut(cur, p).ok_or_else(|| {
            StudioError::new(
                "E_BP_PATCH_PATH",
                &op.path,
                format!("path {} does not exist", op.path),
                "point at an existing field",
            )
        })?;
    }
    match op.op {
        PatchKind::Replace => {
            let slot = child_mut(cur, last).ok_or_else(|| {
                StudioError::new(
                    "E_BP_PATCH_PATH",
                    &op.path,
                    format!("path {} does not exist", op.path),
                    "replace an existing field, or use add",
                )
            })?;
            *slot = op.value.clone();
        }
        PatchKind::Add => match cur {
            Value::Object(map) => {
                map.insert((*last).to_string(), op.value.clone());
            }
            Value::Array(arr) => {
                if *last == "-" {
                    arr.push(op.value.clone());
                } else {
                    let i: usize = last.parse().map_err(|_| {
                        StudioError::new(
                            "E_BP_PATCH_PATH",
                            &op.path,
                            "array add needs an index or '-'",
                            "use /layers/- to append",
                        )
                    })?;
                    if i > arr.len() {
                        return Err(StudioError::new(
                            "E_BP_PATCH_PATH",
                            &op.path,
                            "array index is past the end",
                            "use an existing index or '-'",
                        ));
                    }
                    arr.insert(i, op.value.clone());
                }
            }
            _ => {
                return Err(StudioError::new(
                    "E_BP_PATCH_PATH",
                    &op.path,
                    "add needs an object or array parent",
                    "point at a field that can hold the value",
                ));
            }
        },
        PatchKind::Remove => match cur {
            Value::Object(map) => {
                if map.remove(*last).is_none() {
                    return Err(StudioError::new(
                        "E_BP_PATCH_PATH",
                        &op.path,
                        format!("path {} does not exist", op.path),
                        "remove an existing field",
                    ));
                }
            }
            Value::Array(arr) => {
                let i: usize = last.parse().map_err(|_| {
                    StudioError::new(
                        "E_BP_PATCH_PATH",
                        &op.path,
                        "array remove needs an index",
                        "use /layers/N",
                    )
                })?;
                if i >= arr.len() {
                    return Err(StudioError::new(
                        "E_BP_PATCH_PATH",
                        &op.path,
                        "array index is past the end",
                        "use an existing index",
                    ));
                }
                arr.remove(i);
            }
            _ => {
                return Err(StudioError::new(
                    "E_BP_PATCH_PATH",
                    &op.path,
                    "remove needs an object or array parent",
                    "point at a field that can hold the value",
                ));
            }
        },
    }
    Ok(())
}

fn child_mut<'a>(value: &'a mut Value, key: &str) -> Option<&'a mut Value> {
    match value {
        Value::Object(map) => map.get_mut(key),
        Value::Array(arr) => key.parse::<usize>().ok().and_then(|i| arr.get_mut(i)),
        _ => None,
    }
}
