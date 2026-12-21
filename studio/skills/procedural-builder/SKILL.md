---
name: procedural-builder
description: Pick generator kinds, params and cinematic flags for each blueprint plane.
---

# Procedural builder

## Inputs / outputs

- In: validated blueprint.
- Out: layered `.kiln` project. Commands: `kilnlight-studio build`, `kilnlight lint`.

## Kinds by plane

| plane | kinds |
|---|---|
| sky_backdrop | sky |
| far_silhouette | skyline, tree |
| mid_architecture | brick_wall, arch_windows, window_frame, dome_ribs, stairs, alley_walls, torii, hearth |
| mid_props | floor_tiles, lantern, clock_face, gear, railing, raster, foliage, bookshelf, water |
| lighting_fx | lantern, rain, hearth |
| foreground_frame | foreground_frame |

`arch_windows` / `window_frame` take optional `style`: `round`, `rect`, `gothic`, `rose`. Missing `style` follows `round_top`.

Flags default from the kind. Override only `casts_shadow`, `receives_shadow`, `is_aperture_mask`, `is_emissive` when the scene needs it. Raster heroes stay ≤160×160.

## Handoff

After build, run `kilnlight lint`. Lint errors block export.
