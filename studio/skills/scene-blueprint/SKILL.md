---
name: scene-blueprint
description: Compose and delta-edit a Kilnlight scene blueprint without rewriting the whole file.
---

# Scene blueprint

## Inputs / outputs

- In: brief, optional existing `scene-blueprint.json`.
- Out: a valid blueprint. Commands: `kilnlight-studio blueprint new`, `kilnlight-studio blueprint validate`, `kilnlight-studio blueprint patch`, `kilnlight-studio blueprint schema`.

## Composition

- Focal subject on a third.
- Three-value hierarchy: dark frame, mid architecture, bright hero, hazy backdrop.
- Hue-shifted ramps, darkest first.
- Edit deltas only. Never rewrite the whole file.
- Limits: 32 KiB, ≤24 layers, ≤64 colours, ≤8 ramps, ≤4 variants, prompt ≤500 chars.
- Kinds: empty, sky, skyline, brick_wall, arch_windows, window_frame, dome_ribs, floor_tiles, lantern, clock_face, gear, railing, foreground_frame, raster, foliage, tree, stairs, bookshelf, hearth, water, rain, alley_walls, torii.

## Handoff

Validate before `kilnlight-studio build` or `kilnlight-studio run`.
