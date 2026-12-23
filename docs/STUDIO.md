# Scene studio

`kilnlight-studio` turns a scene blueprint into a layered `.kiln` project. The Creative Director agent (`studio/agents/creative-director.md`) writes the blueprint; every pixel step is deterministic Rust.

## Blueprint

Schema: [`schemas/scene-blueprint.v1.schema.json`](../schemas/scene-blueprint.v1.schema.json). Limits: 32 KiB, ≤24 layers, ≤64 colours, ≤8 ramps, ≤4 variants, prompt ≤500 characters.

| field | meaning |
|---|---|
| `meta` | title, prompt, `detail`/`autopilot`, seed |
| `canvas` | width, height, export scale |
| `palette` | colours, ramps, snap, dither |
| `layers` | back to front; typed `source.kind` |
| `lighting` | the engine `Lights` object |
| `variants` | named `LightingPreset`s |
| `quality` | `max_repair_iterations` (capped at 3), `min_critic_score` |

Generator kinds: `empty`, `sky`, `skyline`, `water`, `ground`, `pier`, `brick_wall`, `arch_windows`, `window_frame`, `dome_ribs`, `floor_tiles`, `lantern`, `clock_face`, `gear`, `railing`, `foreground_frame`, `raster`, `figure`, `creature`, `prop`, `foliage`, `tree`, `stairs`, `bookshelf`, `hearth`, `rain`, `alley_walls`, `torii`.

Backdrop kinds: `sky` takes `ramp`, `bands`, and optional `accent` (sun glow and cloud edges), `horizon` (16..=canvas height), `sun` `[cx, cy, r]` (r 3..=40), `clouds` (0..=8) and `stars` (0..=80). With none of the optional fields it draws plain bands. `skyline` takes `style` (`city` default, or `hills`). `water` takes `ramp`, `rect` (height at least 8), `glint` (column of the sun's reflection) and `accent`. `ground` takes `ramp` and `rect`. `pier` takes `ramp`, `x0 < x1`, `y` (far edge of the deck), `deck` (at least 6 rows), `base` (at least `y + deck + 5`). Put sprite feet on rows `y + 2` to `y + deck`.

Sprite kinds (`figure`, `creature`, `prop`) take `x`, `y` (ground contact pixel, bottom centre), `h` (pixel height, 12..=160; creatures 8..=160), `ramp` (main material) and `accent` (second ramp). `figure` takes `trim` (third ramp, falls back to `accent`), `outfit` (`plain|coat|apron|cloak`), `beard` (bool), `pose` (`stand|walk|sit`), `headwear` (`none|hood|tricorn|cook_cap`) and `held` (`none|umbrella|lantern|ladle|cutlass`). `creature` takes `form` (`wolf|cat|bird`). `prop` takes `form` (`barrel|crate|tent|pine|boat|campfire|sign|ship|lighthouse`): `ship` is a three-masted galleon, `boat` is a small sailboat. All three take `flip`. The sprite is drawn on a 48-unit design grid scaled to `h`, and its lowest opaque row is `y`. Flags default to shadow casters, except `campfire`, which is emissive.

Painted kinds: `sky`, `skyline`, `water`, `ground`, `pier`, `floor_tiles`, `figure`, `creature` and `prop` paint their own light and shade. The studio gives them flat, viewer-facing normals, so the engine does not add a second, silhouette-based shading. Without this, the canvas edge gets a dark bevel and slanted outlines get hatching. Trade-off: these layers no longer change shape with the key direction. Ambient, key colour and strength, point-light falloff, cast shadows, haze and bloom still act on them. The other kinds keep silhouette normals.

Depth convention: `depth` 0 is nearest the viewer and 255 is farthest. A blueprint lists layers deepest first, so depth never increases down the list. `scene plan` sorts for you.

`arch_windows` / `window_frame` take optional `style`: `round`, `rect`, `gothic`, `rose`. Missing `style` follows `round_top`.

Default flags follow the kind (aperture on windows/dome glass, emissive on lanterns and hearth, shadow casters on clock/gear/tree/alley walls/frame). Layer `flags` override per field.

## Scene spec

Schema: [`schemas/scene-spec.v1.schema.json`](../schemas/scene-spec.v1.schema.json). 32 KiB, 1 to 24 items, ids are slugs and unique.

`{schema: 1, title, brief, beat, items: [{id, subject, role, plane, depth?, at?, h?, ramp?, accent?, trim?, flip?, source?}], omit?: [words]}`

Limits: title 1..=80 characters, brief 1..=500, beat 1..=200, 1 to 24 items, subject 1..=40, ids are unique slugs. `brief` is copied from the user's words exactly. `plan` writes it to the blueprint prompt, and `scene check` compares the items with it, so a reworded brief can hide a missing subject. `omit` lists subject words that appear in the brief but are left out on purpose (for example `["sign"]` for "no sign of life"). Use it only for false hits or agreed exclusions.

Resolution per item: if `source` is present it is final. It is used when usable. An `empty` source, or a raster whose file is missing under `--assets`, makes the item missing, with no catalog fallback, so a mistyped file name cannot be hidden. If `source` is absent, the lower-case subject is looked up in the catalog (exact name, no fuzzy match). Catalog subjects need `at`, `h`, `ramp` and `accent`. A missing field is `E_SCENE_ITEM` and names the field. A subject found nowhere is reported in one `E_SCENE_NO_SOURCE` error that lists every missing subject, and nothing is written.

Catalog: `captain`, `sailor`, `cook`, `customer`, `wanderer`, `seated figure`, `wolf`, `cat`, `parrot`, `bird`, `barrel`, `crate`, `tent`, `pine`, `tree`, `boat`, `ship`, `lighthouse`, `campfire`, `fire`, `sign`. The catalog sets the figure's pose, headwear, held item and outfit. `captain` has a tricorn, cutlass and coat. Anything else needs an explicit source. A pier has `kind: pier`, not `railing`. A lighthouse is the `lighthouse` prop. `brick_wall` is a wall, not a tower.

Base templates: `blueprint new --template dusk-coast` is a 320 by 180 coast backdrop (sky, far coast, sea). `blank` is 64 by 64 with one sky layer. Plan onto these two only. The other templates keep their layers in the scene.

`scene check` renders the lit first frame, the same image the preview shows, and reports:

- `items[].status`: `ok`, `missing_layer`, `empty`, `too_small` (under 24 opaque pixels or a bounding box under 8 rows; backdrops exempt), `hidden` (under 40% of its pixels visible), or `unreadable` (the item's luma p90 minus p10 is under 16; backdrops exempt).
- `tone.status`: `ok`, `too_dark` (scene luma p95 under 44) or `low_contrast` (p90 minus p10 under 20). Luma is `(54 r + 183 g + 19 b) / 256`. The p95 limit is a floor against black scenes, not a taste judgement.
- `brief.status`: `missing_subjects` lists each catalog name, or `pier`, found in the brief with no item covering it. Matching is whole-word, with plurals in `s` or `es`, and four synonym groups: ship/boat, pine/tree, parrot/bird, campfire/fire.
- `brief.unclaimed_words`: advice only. The checker cannot tell whether an unknown noun is a subject, so "octopus" never fails the check. The author must read this list.

`passed` is true only when every item is `ok`, `tone.status` is `ok` and `missing_subjects` is empty. Exit code 3 otherwise.

## Commands

```text
kilnlight-studio blueprint validate|schema|new|patch
kilnlight-studio scene plan --scene <s.json> --base <bp.json> --out <bp.json> [--assets <dir>]
kilnlight-studio scene check --scene <s.json> --blueprint <bp.json> [--assets <dir>]
kilnlight-studio scene schema
kilnlight-studio build --blueprint <bp.json> --out <dir> [--assets <dir>] [--force]
kilnlight-studio quantize --in <png> --blueprint <bp.json> --layer <id> --out <png>
kilnlight-studio run --blueprint <bp.json> --out <dir> [--assets <dir>] --stage preview|export|all
kilnlight-studio critic gate|repair|diff|restore
```

`run` writes `<out>/project`, `<out>/preview`, `<out>/export` and `<out>/run-log.json`. `--stage export` requires a preview of the same blueprint digest (`E_RUN_STALE` otherwise). Two runs of the same blueprint produce byte-equal logs and exports. Variant export uses the blueprint mood names; if the blueprint has none, `run` exports `moonlight`, `torch`, and `overcast`. Engine `kilnlight export --variants all` is unchanged.

Exit codes match `kilnlight`: 0 ok, 1 failed, 2 bad arguments, 3 lint/validation found errors.

## Critic loop

```
run preview → agent scores PNG → critic gate → repair/patch → preview
                 │
                 └─ pass / stop (max 3, repeat, no progress) → restore best
```

Lint numbers come from the engine. The model only supplies scores, notes and ≤8 critic-whitelisted patches (`replace`, `add`, `remove`). Scores `>= 4` need a short evidence note. The gate also checks that requested shafts change the lit preview and that emissive bloom changes a neighbourhood around glow pixels. Schema: [`schemas/critic-report.v1.schema.json`](../schemas/critic-report.v1.schema.json).

## Error codes

`E_BP_*` blueprint/patch, `E_QUANTIZE`, `E_BUILD_*`, `E_RUN`, `E_RUN_STALE`, `E_CRITIC_REPORT`, `E_SCENE_*` (spec, item, missing source, size, parse).

## Agent install

See [`studio/README.md`](../studio/README.md).

## CLI / MCP map

| action | CLI | MCP |
|---|---|---|
| inspect | `kilnlight inspect` | `inspect` |
| ops / flags | `kilnlight op` | `apply_op`, `set_layer_cinematic`, `set_layer_normals` |
| relight | `kilnlight light`, `preset apply` | `light`, `apply_preset`, `list_presets` |
| export | `kilnlight export` | `export`, `export_variants` |
| lint | `kilnlight lint` | `lint` |
