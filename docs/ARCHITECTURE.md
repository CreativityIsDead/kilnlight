# Architecture (proposed; becomes authoritative when ADR 0002 is accepted)

## Goals
Headless, deterministic, data-driven, testable; one set of typed operations for humans and agents.

## Layers (dependencies point down only)

```
 cli ─┐
 app ─┼─▶ ops ─▶ light ─▶ core
 mcp ─┤     └──▶ io ─────▶ core
 studio ┘
 web ───────────────▶ io/light/core (WASM)
 lint ──────────────────▶ core        (lint reads pixels only; no dependency on light/ops)
```

`studio` sits beside `cli` / `mcp`. Nothing depends on studio. Engine crates contain no model, network or clock.

| layer | responsibility | notes |
|---|---|---|
| `core` | pixel buffers (RGBA8), palette, colour math, seeded RNG, document types, schema | pure, no I/O |
| `light` | non-destructive lighting: derive hints, shade (integer; ADR 0005, proposed ADR 0013), palette snap (`rgb`, `oklab`, `ramp`), Bayer dither, built-in presets (`presets.rs`) | CPU only; implementation: `planning/implementation-plan/lighting/`; M02 controls: `planning/plans/0013-m02-artist-lighting-controls/` |
| `io` | PNG read/write, palette formats (GPL/HEX/JSON; Lospec-style JSON object; 1 MiB and 256 colours), authored normal import (`normals.rs`), project load/save, Aseprite import, export (flat/per-layer PNG sheets, palette, `export.json`; pure compositing in `core::compose`; `planning/implementation-plan/export/`) | all untrusted input validated here: size limits, safe relative paths, line-numbered parse errors, byte offsets in Aseprite errors; `load_project_with` reads through a caller-provided function and `project_files` returns encoded project files |
| `ops` | typed operations on a document (+ undo), the single mutation path | each op: `type`, `params` schema, `apply`, `invert` |
| `lint` | pixel-art quality report over PNG strips or projects | `kilnlight-lint`; depends on core only |
| `cli` / `mcp` / `app` | thin adapters over `ops`, `io`, `lint` | CLI is implemented as the `kilnlight` binary over the `kilnlight-cli` library; MCP depends on that library; one function per command returns the `--json` object |
| `studio` | blueprint validate/build/quantize/run and the critic gate | `kilnlight-studio`; no AI in this crate or in the engine crates |
| `web` | WASM session over core, io, and light; static page | browser viewer/editor with no pixel logic in JavaScript |

## Document
A project is a directory:

```
project.kiln.json     versioned manifest: schema version, frame size, palette (inline), ramps, presets, frames,
                      layers (each with an optional normals path), tags, lights
layers/*.png          one PNG strip per layer (all frames side by side), plus optional authored normal-map strips
                      named layers/<layer>_normal.png; never overwritten by lighting. Paths are relative to the
                      project folder.
out/                  derived outputs (ignored by git)
```

Rules: documents are plain JSON validated by a schema; unknown fields are preserved; every file records
`schema` and `tool` versions; migrations run once per version step.

Document fields added in v1.1 (M02) are additive and default-skipped, so `schema` stays `1` and v1.0 projects load
unchanged:

- `ramps`: name → palette indices, darkest first (2 to 32 entries, all opaque). Used by `lights.snap = ramp`.
- `presets`: name → `LightingPreset` (`lights`, and optional `palette` and `ramps`). Built-in presets are code, not
  document data, and are not stored in the manifest.
- `lights` gains `snap` (`rgb` default, `oklab`, `ramp`) and `dither` (`none` default, `bayer2`, `bayer4`). `dither`
  has no effect while `bands` is 0.
- `lights.rim` (0..=255, default 0) is an optional silhouette mix. Missing `rim` loads as 0.
- A layer's `normals` path is set only while the layer has authored normals.

**Derived normals and point falloff (proposed ADR 0013).** Height seeds only from transparent pixels. A fully
opaque layer stays flat; frame edges no longer bevel. Point-light shade and shadow weights use integer quadratic
falloff `(reach − d)² / reach²`.

**Occluder shadows (plan 0014 step 02).** `depth` 0 is nearest the viewer; a caster shadows a receiver only when
`caster.depth < receiver.depth` (strict), and a caster must be visible with `casts_shadow` (its opacity is ignored).
Each receiver gets at most one mask per layer: rays run in the sprite plane toward each light, one integer step per
pixel along the dominant axis, and the mask scales the key and point light only, never the ambient term. Shadows are
hard-edged and ignore N·L and light colour when weighting lights. A receiver with no eligible caster has no mask.

**Depth haze (plan 0014 step 03).** Each layer gets one weight from its `depth`: 0 at or below `haze.near`,
`haze.max_strength` at or above `haze.far`, linear (rounded) between, then banded with `passes::band` and clamped to
`max_strength`, so the weight never exceeds it. A hazed layer's lit pixels move toward `haze.color` (alpha and
transparent pixels untouched). Haze runs on the lit colour before shafts and bloom; layers at or below `near` are
byte-identical to the render without haze.

**Light shafts (plan 0014 step 04).** Each shaft is a cone from `origin` along `direction`, tested with an integer
slope table (`shafts::tan_1024`, `round(tan(a°)·1024)`) plus a half-pixel widening, and limited to `length` by straight
distance. Energy fades across the cone and along `length`, then bands with `passes::band`. Mix weight stays
translucent after snap. Light enters
only through the opaque pixels of `is_aperture_mask` layers (or everywhere in the cone when no layer is tagged), and
a visible `casts_shadow` layer nearer than `depth_range[0]` blocks the beam behind it. The shaft tints the lit colour of
layers in `depth_range` (inclusive), except aperture layers; shafts apply in list order, after haze and before bloom,
and alpha is untouched. No shaft with `intensity > 0` means no pass, so output is byte-identical to step 03.
Ramp snapping keeps only the light factor, and full light is the painted tone, so there a shaft can only undo shading.
`lights.air_lift` (default off; the scene planner sets it when a `look` has shafts or dust) makes shafts lift ramp
positions: up to two steps on scenery, dithered and without `bands`; one step with a clean border on `casts_shadow`
layers. Each dust mote then lifts one step. Colours stay in their own ramp, so a beam is lighter, not tinted.

**Emissive bloom, dust and adapter gate (plan 0014 steps 05–07).** Effects run after shading in fixed order:
shadow masks → haze → shafts → bloom → rim → dust → dither → snap. Bloom reads only visible emissive sources,
combines box weights at inner, mid, and outer radii, then mixes RGB on farther receiving layers. When `lights.rim`
is greater than 0, silhouette-edge pixels mix toward the key or nearest point colour. Dust uses a seeded SplitMix64 generator; positions are frame-local, and shaft
energy can constrain them to at most eight attempts per mote. Dust paints the topmost visible opaque pixel in its
depth range, with `color.a` as strength. Every cinematic pass preserves source alpha and transparent pixels.
Adapters may disable the cinematic pass gate with an effects-off render option; shading, dither and snapping remain
unchanged. This gate is render-only for CLI, MCP and viewer runs and does not mutate documents.

## Operations
`{ type, params }` in, `{ ok, result | error{code,message,hint} }` out. Pure given (document, params, seed).

Operations (`schemas/op.v1.schema.json`): `add_layer`, `remove_layer`, `rename_layer`, `set_layer_visible`,
`set_layer_opacity`, `set_palette`, `set_pixels`, `set_lights`, `set_layer_normals`, `clear_layer_normals`, `set_ramp`,
`delete_ramp`, `set_preset`, `delete_preset`, `apply_preset`. Layers are addressed by name, not by id. Normal edits are
sparse per-pixel lists keyed by layer name.
Used identically by CLI (`kiln <type> --json`), MCP tools, tests and any UI. Undo/redo restores whole-document snapshots (ADR 0003), so every op only needs a forward `apply`.

## Determinism
Integer or fixed-point math for pixel/lighting hot paths where feasible; seeded RNG passed explicitly; no time or
environment reads in core. Golden tests compare bytes.

## Lint report (planned contract)
`{ schema, frame_width, frame_height, frame_count, checks: [{ id, severity, status, measured, threshold, hint,
regions }], summary: { errors, warnings, infos, ok } }`. Every check is always listed in a fixed order; ids are stable
(ADR 0006). The generated contract is [`schemas/lint.v1.schema.json`](../schemas/lint.v1.schema.json); see
[`docs/LINT.md`](LINT.md).

## Severity
`scene check` grades each problem of a scene with a `look` as a warning or an error. Near misses of a limit warn;
structural faults are always errors. The scene passes when it has no errors, and warnings are still listed, errors
first. Scenes without a `look` have no severity and keep their earlier status, tone and brief failures.

## Plan-check
`kilnlight-studio scene plan-check --layout layout-plan.json --scale scale-table.json` finds faults of a layout before
anything is drawn. The layout holds the drawn boxes, depths, contacts, hidden parts, calm zone and covered words; the
scale table holds true sizes against one reference item. The two are joined by element id, and `next` runs the check
whenever `layout-plan.json` exists. It trusts the declared boxes, so a wrong box is only caught later by `scene check`.

## Repair
`kilnlight-studio scene repair --scene scene.json [--assets <dir>] [--apply]` works on a failed check of a scene with a
`look`. It tries the exact fixes the check spells out, one at a time, keeps only those that lower the number of errors,
and lists the rest in `repair-plan.json` as agent tasks. A later round that does not lower the count puts the better
version back. After three rounds, or at the third failed check of a repaired version that nobody changed, the loop
closes and the critic goes on with the failure named. Without `--apply`
the scene and repair records are not changed.

## Agent interface
Typed ops with JSON Schemas first. `kilnlight-mcp` (stdio) calls the CLI library's command functions; tool inputs
are generated from the same Rust types as the published schemas; all paths are confined to `--root` (ADR 0007,
`planning/implementation-plan/mcp/`). The browser viewer runs Core, I/O, and Light as WebAssembly, imports
`.aseprite`/PNG/palette bytes and exports PNGs in memory, and edits through the same typed operations (ADRs 0008,
0010). Instruction files stay short; rules live as small cards under `docs/rules/`
(added when needed) and are looked up on demand.

## Testing strategy
Unit tests for core/io/ops; golden-image tests for light; calibration set (must-flag / must-pass frames) for lint;
CI on Linux/macOS/Windows; run only tests covering changed code during development.

## Risks
Normal-hint quality from flat art; palette snapping artefacts; float determinism across platforms; scope creep
toward a full editor or procedural engine.
