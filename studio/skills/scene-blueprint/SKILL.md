---
name: scene-blueprint
description: Compose and delta-edit a Kilnlight scene blueprint without rewriting the whole file.
---

# Scene blueprint

## Inputs / outputs

- In: brief, optional existing `scene.json` or `scene-blueprint.json`.
- Out: `scene.json` (the scene spec) and a valid `scene-blueprint.json`. Commands: `kilnlight-studio blueprint new`, `kilnlight-studio blueprint patch`, `kilnlight-studio blueprint validate`, `kilnlight-studio scene plan`, `kilnlight-studio scene check`, `kilnlight-studio scene schema`.

## Base file

Do not plan onto a full template such as greenhouse or tavern, because its layers would stay in the scene. Start from the blank template (64 by 64, one sky layer):

1. `kilnlight-studio blueprint new --template blank --seed <n> --prompt "<brief>" --out base.json`
2. `kilnlight-studio blueprint patch --in base.json --patch base-ops.json --out base.json`, where `base-ops.json` sets the canvas size (`/canvas/width`, `/canvas/height`), the palette (`/palette/colors`, `/palette/ramps`), the lighting (`/lighting`) and the backdrop layers (`/layers`, for example sky, far coast and ground). Patches are atomic. A failed patch leaves the file unchanged.
3. Then plan the scene onto that base (see "Scene spec first").

## Scene spec first

Write one item per subject in the brief, in this shape:

`{"id": "captain", "subject": "captain", "role": "character", "plane": "mid_props", "depth": 30, "at": [200, 150], "h": 52, "ramp": "coat", "accent": "skin"}`

- `id` is a slug and unique. `subject` is matched exactly, lower-cased, against the catalog.
- `role` is `character`, `creature`, `prop` or `backdrop`. Backdrops are exempt from the size rule.
- `at` is the ground contact pixel (bottom centre). The sprite's lowest row is `at[1]`. Keep `at[1] + 1 >= h`.
- `h` is the pixel height: 12..=160 for characters and props, 8..=160 for creatures. From 24 to 64 px reads best.
- `ramp` is the main material (clothes, fur, wood, foliage). `accent` is the second ramp (skin, eyes or beak, sail, flame, lettering).
- Use an explicit `source` only for things the catalog does not cover, such as a pier (`railing`) or a tower (`brick_wall`). A present `source` is final. If it is unusable (an `empty` source, or a raster file that is missing under `--assets`), the item is reported missing. The catalog is not used as a fallback, so fix the file name or the source.

Catalog: `captain`, `sailor`, `cook`, `customer`, `wanderer`, `seated figure`, `wolf`, `cat`, `parrot`, `bird`, `barrel`, `crate`, `tent`, `pine`, `tree`, `boat`, `ship`, `campfire`, `fire`, `sign`.

Figure extras: `pose` (`stand`, `walk`, `sit`), `headwear` (`none`, `hood`, `tricorn`, `cook_cap`), `held` (`none`, `umbrella`, `lantern`, `ladle`). These are set by the catalog, and you can override them only through an explicit `source`.

Example: `studio/scenes/pirate-cove.scene.json`.

## Composition

- Focal subject on a third. Put the captain or the creature where the eye lands.
- Depth: give each item a `depth` (0 nearest, 255 farthest). Items with no depth use the plane default. Keep at least three planes.
- Three-value hierarchy: dark frame, mid architecture, bright hero, hazy backdrop.
- Hue-shifted ramps, darkest first.
- Edit deltas only. Never rewrite the whole file.
- Limits: scene spec 32 KiB, at most 24 items. Blueprint 32 KiB, at most 24 layers, 64 colours, 8 ramps, 4 variants, prompt at most 500 characters.

## Handoff

Order of work: `scene plan` writes the blueprint, then make any deltas with `blueprint patch`, then `blueprint validate`, then `scene check` as the last check before `kilnlight-studio run`. Any item that is not `ok` means the scene is not finished. Do not run the preview on a scene whose check has not passed.
