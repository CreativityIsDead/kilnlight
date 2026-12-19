# Architecture (proposed; becomes authoritative when ADR 0002 is accepted)

## Goals
Headless, deterministic, data-driven, testable; one set of typed operations for humans and agents.

## Layers (dependencies point down only)

```
 cli ─┐
 app ─┼─▶ ops ─▶ light ─▶ core
 mcp ─┘     └──▶ io ─────▶ core
 web ───────────────▶ io/light/core (WASM)
 lint ──────────────────▶ core        (lint reads pixels only; no dependency on light/ops)
```

| layer | responsibility | notes |
|---|---|---|
| `core` | pixel buffers (RGBA8), palette, colour math, seeded RNG, document types, schema | pure, no I/O |
| `light` | non-destructive lighting: derive hints, shade (integer, ADR 0005), palette snap | CPU only; implementation: `planning/implementation-plan/lighting/` |
| `io` | PNG read/write, palette formats (GPL/HEX/JSON), project load/save, Aseprite import, export (flat/per-layer PNG sheets, palette, `export.json`; pure compositing in `core::compose`; `planning/implementation-plan/export/`) | all untrusted input validated here: size limits, safe relative paths, line-numbered parse errors, byte offsets in Aseprite errors; `load_project_with` reads through a caller-provided function and `project_files` returns encoded project files |
| `ops` | typed operations on a document (+ undo), the single mutation path | each op: `type`, `params` schema, `apply`, `invert` |
| `lint` | pixel-art quality report over PNG strips or projects | `kilnlight-lint`; depends on core only |
| `cli` / `mcp` / `app` | thin adapters over `ops`, `io`, `lint` | CLI is implemented as the `kilnlight` binary over the `kilnlight-cli` library; MCP depends on that library; one function per command returns the `--json` object |
| `web` | WASM session over core, io, and light; static page | browser viewer/editor with no pixel logic in JavaScript |

## Document
A project is a directory:

```
project.kiln.json     versioned manifest: schema version, frame size, palette (inline), frames, layers, tags, lights
layers/*.png          one PNG strip per layer (all frames side by side), plus optional normal-map strips;
                      never overwritten by lighting. Paths are relative to the project folder.
out/                  derived outputs (ignored by git)
```

Rules: documents are plain JSON validated by a schema; unknown fields are preserved; every file records
`schema` and `tool` versions; migrations run once per version step.

## Operations
`{ type, params }` in, `{ ok, result | error{code,message,hint} }` out. Pure given (document, params, seed).
Used identically by CLI (`kiln <type> --json`), MCP tools, tests and any UI. Undo/redo restores whole-document snapshots (ADR 0003), so every op only needs a forward `apply`.

## Determinism
Integer or fixed-point math for pixel/lighting hot paths where feasible; seeded RNG passed explicitly; no time or
environment reads in core. Golden tests compare bytes.

## Lint report (planned contract)
`{ schema, frame_width, frame_height, frame_count, checks: [{ id, severity, status, measured, threshold, hint,
regions }], summary: { errors, warnings, infos, ok } }`. Every check is always listed in a fixed order; ids are stable
(ADR 0006). The generated contract is [`schemas/lint.v1.schema.json`](../schemas/lint.v1.schema.json); see
[`docs/LINT.md`](LINT.md).

## Agent interface
Typed ops with JSON Schemas first. `kilnlight-mcp` (stdio) calls the CLI library's command functions; tool inputs
are generated from the same Rust types as the published schemas; all paths are confined to `--root` (ADR 0007,
`planning/implementation-plan/mcp/`). The browser viewer runs Core, I/O, and Light as WebAssembly and edits through
the same typed operations (ADR 0008). Instruction files stay short; rules live as small cards under `docs/rules/`
(added when needed) and are looked up on demand.

## Testing strategy
Unit tests for core/io/ops; golden-image tests for light; calibration set (must-flag / must-pass frames) for lint;
CI on Linux/macOS/Windows; run only tests covering changed code during development.

## Risks
Normal-hint quality from flat art; palette snapping artefacts; float determinism across platforms; scope creep
toward a full editor or procedural engine.
