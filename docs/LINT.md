# Pixel-art lint

`kilnlight-lint` checks a frame strip or a project with fixed, renderer-independent rules. Project checks flatten
visible layers with their opacity and compare the result with the document palette. PNG input can contain frames
side by side; set `--frame-width` to split the strip.

## Checks

| check | severity | what it measures |
|---|---|---|
| `palette_fit` | error | visible pixels whose RGB is absent from the palette; skipped without visible palette colours |
| `stray_pixel` | warning | visible pixels with no visible neighbour among the eight adjacent pixels |
| `flat_region` | info | single-colour 4-connected areas at least 64 pixels with a bounding box at least 8 × 8 |
| `pixel_scale` | warning | whether at least 90% of 16 or more interior runs fit a common 2×–8× block size |
| `off_grid` | warning | interior runs that do not fit the detected block size |

Neighbour and region checks stay within each frame. Findings contain at most 32 regions per check; `measured` counts
all findings. Thresholds are fixed in v1; see [ADR 0006](../planning/decisions/0006-lint-checks-and-report.md).

## Commands

```sh
kilnlight lint --project <dir>
kilnlight lint --png <file.png> [--frame-width N] [--palette <file.gpl|.hex|.json>]
```

The PNG command treats the whole image as one frame unless `--frame-width` is provided. A palette may be supplied
for either input via the project document or PNG option, respectively. Lint does not write or modify files.

## Report

For example, `kilnlight --json lint --project crates/io/tests/fixtures/aseprite/generated-rgba` returns:

```json
{"command":"lint","ok":true,"passed":false,"report":{"checks":[{"hint":"recolour the listed pixels with palette colours, or add the colours to the palette","id":"palette_fit","measured":2,"regions":[{"frame":0,"h":1,"w":1,"x":2,"y":2},{"frame":1,"h":1,"w":1,"x":3,"y":3}],"severity":"error","status":"fail","threshold":0},{"hint":"remove the listed pixels or connect them to nearby shapes","id":"stray_pixel","measured":0,"regions":[],"severity":"warning","status":"pass","threshold":0},{"hint":"add shading or texture to the listed areas, or light the sprite","id":"flat_region","measured":0,"regions":[],"severity":"info","status":"pass","threshold":0},{"hint":"downscale the art by `measured` so one image pixel is one art pixel","id":"pixel_scale","measured":1,"regions":[],"severity":"warning","status":"pass","threshold":1},{"hint":"snap the listed runs to the block grid, or redraw the art at 1x","id":"off_grid","measured":0,"regions":[],"severity":"warning","status":"skipped","threshold":0}],"frame_count":2,"frame_height":6,"frame_width":6,"schema":1,"summary":{"errors":1,"infos":0,"ok":false,"warnings":0}}}
```

The five checks always appear in stable order. `passed` is the lint verdict; `ok` means the command ran successfully.
`summary.ok` is false only when an error-severity check fails. The schema is
[`schemas/lint.v1.schema.json`](../schemas/lint.v1.schema.json).

## Exit codes and CI

| code | meaning |
|---|---|
| `0` | lint ran and passed, or another command succeeded |
| `1` | file or domain failure |
| `2` | invalid command arguments or operation JSON |
| `3` | lint ran and an error-severity check failed |

Use the process exit code to gate CI without interpreting the report:

```sh
kilnlight --json lint --project assets/hero || test "$?" -eq 3
```

The CLI always emits the JSON report when lint completes, including when it exits `3`.
