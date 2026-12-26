---
name: cinematic-relight
description: Map a mood complaint onto lighting, variant and cinematic-flag patches.
---

# Cinematic relight

## Inputs / outputs

- In: preview PNG, lint line, current blueprint.
- Out: a lighting/variant/flag patch. Commands: `kilnlight-studio blueprint patch`, `kilnlight-studio run --stage preview`, `kilnlight light`, `kilnlight preset`, `mcp:apply_preset`, `mcp:set_layer_cinematic`.

## Which edit fixes which complaint

| complaint | patch |
|---|---|
| shafts miss the room | raise `lighting.shafts` length/intensity; keep an aperture layer |
| shafts or dust set but not seen | a blueprint without `look`: set `lighting.air_lift` to `true`. With a `look` it is on: aim at a surface below its lightest tone |
| bloom missing | set `lighting.bloom.emissive_indices` and mark the source `is_emissive` |
| no contact shadow | set `casts_shadow` on the caster and enable `lighting.shadows` |
| hero lost in haze | lower far-layer depth or `lighting.haze.max_strength` |
| mood variant | edit `/variants/<name>` rather than the base lights |

Shafts need one layer that is the opening: set `flags.is_aperture_mask` on it. They start at `origin`, travel along `direction` (`y` down), and light only layers inside `depth_range`.

## Handoff

Preview with `kilnlight-studio run --stage preview`. Do not edit `project.kiln.json`.
