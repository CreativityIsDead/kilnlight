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

Generator kinds: `empty`, `sky`, `skyline`, `brick_wall`, `arch_windows`, `window_frame`, `dome_ribs`, `floor_tiles`, `lantern`, `clock_face`, `gear`, `railing`, `foreground_frame`, `raster`, `figure`, `creature`, `prop`.

Sprite kinds (`figure`, `creature`, `prop`) take `x`, `y` (ground contact pixel, bottom centre), `h` (pixel height, 12..=160; creatures 8..=160), `ramp` (main material) and `accent` (second ramp). `figure` takes `pose` (`stand|walk|sit`), `headwear` (`none|hood|tricorn|cook_cap`) and `held` (`none|umbrella|lantern|ladle`). `creature` takes `form` (`wolf|cat|bird`). `prop` takes `form` (`barrel|crate|tent|pine|boat|campfire|sign`). All three take `flip`. The sprite is drawn on a 48-unit design grid scaled to `h`, and its lowest opaque row is `y`. Flags default to shadow casters, except `campfire`, which is emissive.

Depth convention: `depth` 0 is nearest the viewer and 255 is farthest. A blueprint lists layers deepest first, so depth never increases down the list. `scene plan` sorts for you.

Default flags follow the kind (aperture on windows/dome glass, emissive on lanterns, shadow casters on clock/gear/frame). Layer `flags` override per field.

## Scene spec

Schema: [`schemas/scene-spec.v1.schema.json`](../schemas/scene-spec.v1.schema.json). 32 KiB, 1 to 24 items, ids are slugs and unique.

`{schema: 1, title, brief, beat, items: [{id, subject, role, plane, depth?, at?, h?, ramp?, accent?, flip?, source?}]}`

Resolution per item: if `source` is present it is final. It is used when usable. An `empty` source, or a raster whose file is missing under `--assets`, makes the item missing, with no catalog fallback, so a mistyped file name cannot be hidden. If `source` is absent, the lower-case subject is looked up in the catalog (exact name, no fuzzy match). Catalog subjects need `at`, `h`, `ramp` and `accent`. A missing field is `E_SCENE_ITEM` and names the field. A subject found nowhere is reported in one `E_SCENE_NO_SOURCE` error that lists every missing subject, and nothing is written.

Catalog: `captain`, `sailor`, `cook`, `customer`, `wanderer`, `seated figure`, `wolf`, `cat`, `parrot`, `bird`, `barrel`, `crate`, `tent`, `pine`, `tree`, `boat`, `ship`, `campfire`, `fire`, `sign`. Anything else needs an explicit source (for example `railing` for a pier or `brick_wall` for a tower).

`scene check` reports each item as `ok`, `missing_layer`, `empty`, `too_small` (under 24 opaque pixels or a bounding box under 8 rows; backdrops are exempt), or `hidden` (under 40% of its pixels visible). `passed` is true only when every item is `ok`. Exit code 3 otherwise.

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

`run` writes `<out>/project`, `<out>/preview`, `<out>/export` and `<out>/run-log.json`. `--stage export` requires a preview of the same blueprint digest (`E_RUN_STALE` otherwise). Two runs of the same blueprint produce byte-equal logs and exports.

Exit codes match `kilnlight`: 0 ok, 1 failed, 2 bad arguments, 3 lint/validation found errors.

## Critic loop

```
run preview → agent scores PNG → critic gate → repair/patch → preview
                 │
                 └─ pass / stop (max 3, repeat, no progress) → restore best
```

Lint numbers come from the engine. The model only supplies scores, notes and ≤8 critic-whitelisted patches. Schema: [`schemas/critic-report.v1.schema.json`](../schemas/critic-report.v1.schema.json).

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
