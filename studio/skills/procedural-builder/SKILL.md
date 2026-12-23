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
| far_silhouette | skyline |
| mid_architecture | brick_wall, arch_windows, window_frame, dome_ribs |
| mid_props | floor_tiles, lantern, clock_face, gear, railing, raster, figure, creature, prop |
| lighting_fx | lantern |
| foreground_frame | foreground_frame |

Sprite kinds are placed with `scene plan` from the catalog. Edit them by hand only for an explicit source. Figure, creature and prop take `x`, `y`, `h`, `ramp`, `accent` and `flip`. Figure also takes `pose`, `headwear` and `held`. Creature takes `form` (`wolf`, `cat`, `bird`). Prop takes `form` (`barrel`, `crate`, `tent`, `pine`, `boat`, `campfire`, `sign`). Anchor `y` is the ground row, and the sprite's lowest opaque row is that row.

Flags default from the kind. Override only `casts_shadow`, `receives_shadow`, `is_aperture_mask`, `is_emissive` when the scene needs it. Raster heroes stay at most 160 by 160.

## Handoff

After build, run `kilnlight lint`. Lint errors block export. Stray single pixels are warnings in lint, and the sprite generators never emit them.
