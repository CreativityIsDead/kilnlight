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

Generator kinds: `empty`, `sky`, `skyline`, `brick_wall`, `arch_windows`, `window_frame`, `dome_ribs`, `floor_tiles`, `lantern`, `clock_face`, `gear`, `railing`, `foreground_frame`, `raster`, `foliage`, `tree`, `stairs`, `bookshelf`, `hearth`, `water`, `rain`, `alley_walls`, `torii`.

`arch_windows` / `window_frame` take optional `style`: `round`, `rect`, `gothic`, `rose`. Missing `style` follows `round_top`.

Default flags follow the kind (aperture on windows/dome glass, emissive on lanterns and hearth, shadow casters on clock/gear/tree/alley walls/frame). Layer `flags` override per field.

## Commands

```text
kilnlight-studio blueprint validate|schema|new|patch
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

`E_BP_*` blueprint/patch, `E_QUANTIZE`, `E_BUILD_*`, `E_RUN`, `E_RUN_STALE`, `E_CRITIC_REPORT`.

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
