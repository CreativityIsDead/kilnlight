---
name: procedural-builder
description: Pick generator kinds, params and cinematic flags for each blueprint plane.
---

# Procedural builder

These kinds are shortcuts for common pieces, not the list of what can be drawn. For any subject, use `kind: drawing` (see the element-artist skill).

## Inputs / outputs

- In: validated blueprint.
- Out: layered `.kiln` project. Commands: `kilnlight-studio build`, `kilnlight lint`.

## Kinds by plane

| plane | kinds |
|---|---|
| sky_backdrop | sky |
| far_silhouette | skyline (hills or city), water (the sea behind a scene), tree |
| mid_architecture | brick_wall, arch_windows, window_frame, dome_ribs, stairs, alley_walls, torii, hearth |
| mid_props | pier, ground, floor_tiles, lantern, clock_face, gear, railing, raster, figure, creature, prop, foliage, bookshelf |
| lighting_fx | lantern, rain, hearth |
| foreground_frame | foreground_frame |

- `water` and `ground` take any plane that fits their depth. The pirate cove puts the sea in `far_silhouette`.
- `floor_tiles` is an interior floor only. It is not water.
- `railing` is a railing or fence. It is not a pier. Use `pier` for a pier.
- `brick_wall` is a wall. It is not a lighthouse. Use the `lighthouse` prop.

Sprite kinds are placed by `scene plan` from the catalog. Edit them by hand only for an explicit source.

- `figure`: `x`, `y`, `h` (12 to 160), `ramp`, `accent` (skin), `trim` (vest and buckle; falls back to `accent`), `pose` (`stand|walk|sit`), `headwear` (`none|hood|tricorn|cook_cap`), `held` (`none|umbrella|lantern|ladle|cutlass`), `outfit` (`plain|coat|apron|cloak`), `beard` (bool), `flip`.
- `creature`: `form` (`wolf|cat|bird`), `h` (8 to 160), `flip`.
- `prop`: `form` (`barrel|crate|tent|pine|boat|campfire|sign|ship|lighthouse`), `h` (12 to 160), `flip`. `ship` is the three-masted galleon. `boat` is the small sailboat.

The anchor `y` is the ground row. The sprite's lowest opaque row is that row.

Flags default from the kind. Override `casts_shadow`, `receives_shadow`, `is_aperture_mask` or `is_emissive` only when the scene needs it. Raster heroes stay at most 160 by 160.

`arch_windows` / `window_frame` take optional `style`: `round`, `rect`, `gothic`, `rose`. Missing `style` follows `round_top`.

## Handoff

After build, run `kilnlight lint`. Lint errors block export. Stray single pixels are warnings in lint, and the sprite generators never emit them.
