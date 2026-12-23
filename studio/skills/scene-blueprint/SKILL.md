---
name: scene-blueprint
description: Compose and delta-edit a Kilnlight scene blueprint without rewriting the whole file.
---

# Scene blueprint

## Inputs / outputs

- In: the user's brief, optional existing `scene.json` or `scene-blueprint.json`.
- Out: `scene.json` (the scene spec) and a valid `scene-blueprint.json`.
- Commands: `kilnlight-studio blueprint new|patch|validate`, `kilnlight-studio scene plan|check|schema`.

## Base file

- Coast (sea, shore, hills, sun): `--template dusk-coast`. It is a 320 by 180 backdrop with sky, far coast and sea. Plan onto it.
- Anything else: `--template blank`. It is 64 by 64 with one sky layer. Patch the canvas size to 320 by 180 (or what the brief needs), then the palette, ramps, lighting and backdrop.
- Never plan onto greenhouse, clocktower, tavern, shrine or alley. Their layers stay in the scene.

Patch files are a JSON array of `{op, path, value}`. Only `replace` and `add` are allowed. `replace` needs the key to exist. `add` inserts an object key, or appends with `/layers/-`. Use `add` for keys the base lacks, such as `sun` on the blank sky. A failed patch leaves the file unchanged.

## Minimal example (tested)

`base-ops.json`:

```json
[
  {"op": "replace", "path": "/layers/0/source/sun", "value": [60, 90, 12]},
  {"op": "replace", "path": "/layers/0/source/horizon", "value": 120}
]
```

`scene.json`:

```json
{
  "schema": 1,
  "title": "Captain on the quay",
  "brief": "A captain stands on the quay at dusk with the sun low over the sea.",
  "beat": "The captain has just come ashore and looks out over the water.",
  "items": [
    {
      "id": "captain",
      "subject": "captain",
      "role": "character",
      "plane": "mid_props",
      "depth": 30,
      "at": [160, 150],
      "h": 64,
      "ramp": "coat",
      "accent": "skin",
      "trim": "gold"
    }
  ]
}
```

Commands, in order:

```text
kilnlight-studio blueprint new --template dusk-coast --seed 7 --prompt "A captain stands on the quay at dusk with the sun low over the sea." --out base.json
kilnlight-studio blueprint patch --in base.json --patch base-ops.json --out base.json
kilnlight-studio scene plan --scene scene.json --base base.json --out scene-blueprint.json
kilnlight-studio blueprint validate --in scene-blueprint.json
kilnlight-studio scene check --scene scene.json --blueprint scene-blueprint.json
```

Each prints `"ok":true`. `scene check` prints `"passed":true` and exits 0. The item fields:

- `at` `[160, 150]` is the ground contact pixel. The sprite's lowest row is row 150.
- `h` `64` is the pixel height. Figures take 12 to 160.
- `trim` `gold` is the vest, cuffs and buckle ramp. Set it on every figure. Without it the trim falls back to `accent`, which is skin.

## Scene spec

- `brief` is copied from the user's words exactly, not reworded. `scene plan` writes it to the blueprint prompt, and `scene check` compares the items with it. A reworded brief can hide a missing subject.
- `title` 1 to 80 characters, `beat` 1 to 200, `brief` 1 to 500, 1 to 24 items, ids are unique slugs.
- Subject names are matched exactly, lower-cased, against the catalog. There is no fuzzy match.
- Catalog: `captain`, `sailor`, `cook`, `customer`, `wanderer`, `seated figure`, `wolf`, `cat`, `parrot`, `bird`, `barrel`, `crate`, `tent`, `pine`, `tree`, `boat`, `ship`, `lighthouse`, `campfire`, `fire`, `sign`.
- Catalog items need `at`, `h`, `ramp` and `accent`. Missing ones fail with `E_SCENE_ITEM`, which names the field.
- `ship` is a three-masted galleon, about 1.45 times as wide as `h`. Use `boat` for a small sailboat.
- Catalog figure looks: `captain` (tricorn, cutlass, coat), `cook` (cook cap, ladle, apron), `wanderer` (hood, lantern, cloak, walks), `customer` (umbrella), `seated figure` (sits), `sailor` (plain).
- Not in the catalog: a pier, a tower, a stall, a table. Give these an explicit `source`, for example `{"kind": "pier", "ramp": "wood", "x0": 0, "x1": 319, "y": 146, "deck": 18, "base": 179}`. A present `source` is final. If it is unusable (`empty`, or a raster file missing under `--assets`), the item is missing. The catalog is not used as a fallback.
- If a subject has no catalog entry and no usable source, the plan fails with `E_SCENE_NO_SOURCE`. Tell the owner in the final summary. Do not swap in a different shape silently.
- `omit` lists subject words that appear in the brief but are left out on purpose, for example `["sign"]` for "no sign of life". Use it only for false hits or agreed exclusions, and report each use.

## Backdrop recipe (coast)

- `sky`: ramp of 5 to 7 entries, night colour first, horizon colour last. Set `horizon` (16 to canvas height), `sun` `[cx, cy, r]` (r 3 to 40) and 3 to 5 `clouds` (0 to 8). `stars` 0 to 80. `accent` is the sun and cloud edge ramp.
- `skyline` with `"style": "hills"` for the far coast. Keep the default `city` for towns.
- `water` or `ground` starts 2 to 8 rows above the hill base. `water` takes `rect` (height 8 or more), `glint` (the sun's column) and `accent`.
- Never use `floor_tiles` as water. Never use `skyline` city behind a natural scene.

## Ramps, lighting and composition

- Ramps have 4 entries, darkest first. A gold ramp of red, red, amber, pale yellow works for the lighthouse, trim, sun and fire.
- Lighting start point: ambient 110, key direction `[-1, 1, 1]` at intensity 150, `bands` 2. Get mood from the palette, not by lowering ambient.
- Hero 64 to 80 px high at 320 by 180, on a third. Put the sun or its glint in the open gap beside it.
- Largest prop on the other third, partly behind the pier. One small lit accent far away.
- Feet on rows `y + 2` to `y + deck` of the pier.
- Also available: `foliage`, `tree`, `stairs`, `bookshelf`, `hearth`, `rain`, `alley_walls`, `torii`; windows take `style` (`round|rect|gothic|rose`).

## Handoff

1. `scene plan` writes the blueprint. Make deltas with `blueprint patch`, then `blueprint validate`.
2. Run `scene check` last, before `kilnlight-studio run`.
3. Fix every `missing_subjects` entry. Read `unclaimed_words` and add an item for each word that is a subject. Those words are advice, so a passing check does not prove the scene is complete.
4. `tone.status` `too_dark` or `low_contrast`: change palette or key, not ambient. Item `unreadable`: change its ramp or accent, or move it.
5. Do not run the preview while `passed` is false.

Limits: scene spec 32 KiB. Blueprint 32 KiB, 24 layers, 64 colours, 8 ramps, 4 variants, prompt at most 500 characters.
