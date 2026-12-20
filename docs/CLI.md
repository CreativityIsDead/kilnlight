# Command-line interface

Build the executable with `cargo build --release -p kilnlight-cli`. It is written to
`target/release/kilnlight`.

## Commands

```text
usage: kilnlight [--json] <command> [options]
commands:
  import-aseprite --in <file.aseprite> --out <dir> [--auto-normal-layers]
  import-png      --in <file.png> [--palette <file.gpl|.hex|.json>] --out <dir>
  normals set     --project <dir> --layer <name> --file <normals.png>
  normals clear   --project <dir> --layer <name>
  palette import  --project <dir> --file <palette.gpl|.hex|.json>   (Lospec JSON download works; local file only)
  op              --project <dir> --json-op '<{"type":...,"params":{...}}>'
  op              --project <dir> --ops-file <ops.json>   (a JSON array of ops; all or nothing)
  preset list     --project <dir>
  preset set      --project <dir> --name <n> (--from-current | --json <file>)
  preset apply    --project <dir> --name <n>
  preset delete   --project <dir> --name <n>
  light           --project <dir> --out <dir> [--preset <n>] [--snap rgb|oklab|ramp] [--dither none|bayer2|bayer4] [--effects on|off]
  export          --project <dir> --out <dir> [--lit [--preset <n>] [--snap rgb|oklab|ramp] [--dither none|bayer2|bayer4] [--effects on|off]]
                  [--scale 1..16] [--columns N] [--palette gpl|hex|json]...
                  [--padding 0..16 [--extrude]] [--normals [--normal-y up|down]]
  export          --project <dir> --out <dir> --variants all|<name>[,<name>...] [--variant-grid] [--effects on|off]
                  [--scale 1..16] [--columns N] [--palette gpl|hex|json]...
  lint            --project <dir>
  inspect         --project <dir>
  lint            --png <file.png> [--frame-width N] [--palette <file.gpl|.hex|.json>]
--json prints one JSON object on stdout.
Exit codes: 0 ok, 1 failed, 2 bad arguments or op JSON, 3 lint ran and an error-severity check failed.
Operations: schemas/op.v1.schema.json. Export files: docs/EXPORT.md.
```

`--json` must precede the command. An operation is one typed JSON value matching
[`schemas/op.v1.schema.json`](../schemas/op.v1.schema.json).
`--ops-file` accepts a JSON array of operations. It cannot be combined with `--json-op`; the operations are applied
in order and the project is saved only if the entire list succeeds.

## Import, edit, and export

Run this from the repository root. The fixture is included in the repository; the output folders are under Cargo's
ignored `target/` directory.

```sh
cargo build -p kilnlight-cli
target/debug/kilnlight --json import-aseprite \
  --in crates/io/tests/fixtures/aseprite/generated-rgba.aseprite \
  --out target/cli-demo-project
target/debug/kilnlight --json op --project target/cli-demo-project \
  --json-op '{"type":"set_layer_visible","params":{"name":"shell","visible":false}}'
target/debug/kilnlight --json export --project target/cli-demo-project \
  --out target/cli-demo-export --lit
```

Example responses:

```json
{"command":"import-aseprite","frame_count":2,"height":6,"layer_count":3,"ok":true,"output":"target/cli-demo-project","width":6}
{"command":"op","frame_count":2,"height":6,"layer_count":3,"ok":true,"output":"target/cli-demo-project","type":"set_layer_visible","width":6}
{"command":"export","frame_count":2,"height":6,"layer_count":3,"ok":true,"output":"target/cli-demo-export","width":6}
```

## Authored normals

- `normals set` attaches a PNG strip as the layer's authored normals. The PNG must be exactly the project's strip size:
  the frame width times the frame count, by the frame height (`E_SIZE_MISMATCH` otherwise). A PNG with no opaque pixel
  is `E_INVALID_DOCUMENT`; use `normals clear` to remove normals.
- `normals clear` removes the layer's authored normals, so they are derived from the layer's silhouette again. A layer
  without normals is not an error. The old `layers/<name>_normal.png` file stays on disk; the manifest no longer names it.
- `import-aseprite --auto-normal-layers` attaches each `<name>_normal` layer to layer `<name>`. Without the flag, import
  output is unchanged from v1.0. The importer uses the layer name only; Aseprite user data is not read.

## Lighting presets and snapping

- `preset list` returns `presets: [{"name", "source": "document" | "builtin"}]`, sorted by name. A document preset
  shadows a built-in of the same name.
- Built-in presets are `hit-flash`, `moonlight`, `overcast`, `sunset`, `torch` and `underwater`. Their values are
  defined in code (`crates/light/src/presets.rs`) and are sized to the frame.
- `preset set --from-current` stores the document's current lights (`palette` and `ramps` are not stored).
  `preset set --json <file>` stores a `LightingPreset` JSON object, which may also carry `palette` and `ramps`.
  Exactly one source is required. `preset apply` copies the lights into the project, and also the palette and ramps
  when the preset has them. `preset delete` removes a document preset; built-ins cannot be deleted
  (`E_PRESET_NOT_FOUND`).
- `light` and `export --lit` accept `--preset`, `--snap` and `--dither` as in-memory overrides for that render only.
  `--effects off` disables shadows, haze, shafts, bloom and dust while preserving shading, dither and snap.
  Neither command saves the project.
- `--snap rgb` is the v1.0 behaviour. `oklab` matches the nearest palette entry by perceptual OKLab distance. `ramp`
  steps along a document ramp by the pixel's light level and falls back to `oklab` for colours that belong to no ramp.
- `--dither` applies Bayer ordering to the banded light factor. It has no effect while `bands` is 0, which is the
  default. Set `bands` with `set_lights` or a preset.
- Ramps are palette indices, darkest first, 2 to 32 entries, all opaque. There is no ramp command; add one with
  `op --json-op '{"type":"set_ramp","params":{"name":"skin","indices":[3,4,5]}}'` and remove one with `delete_ramp`.
- `--preset`, `--snap` and `--dither` on `export` need `--lit`. `light` is always lit.

## Variant export

`export --variants` writes the unlit project plus one lit export per preset, and optionally a comparison grid.

- `--variants all` (or the single word `all` in a list) selects every document preset and built-in preset. Naming
  `all` together with other names is `E_CLI_USAGE`.
- Output: `unlit/`, `<preset>/` for each preset, `variants.json` (written last) and, with `--variant-grid`,
  `variant-grid.png`. A preset may not be named `unlit`.
- The grid shows frame 0 of each variant, labelled with the original 3 × 5 bitmap font and the source palette's swatches.
  `--columns` also sets the grid's columns (0 = a near-square grid).
- Everything is rendered before the first write, so an unknown preset name (`E_PRESET_NOT_FOUND`) writes nothing.
  A filesystem failure during the writes can leave earlier variant folders written. Existing files are replaced;
  nothing is deleted. The project is not changed.
- `--effects on|off` also overrides the cinematic passes for each lit variant without changing saved lights.
- `--variants` cannot be combined with `--lit`, `--preset`, `--snap`, `--dither`, `--normals`, `--normal-y`,
  `--padding` or `--extrude`. `--variant-grid` needs `--variants`.

## Engine export

- `export --normals` also writes `normals.png` and `normals/<stem>.png`, laid out like the colour sheets. Normals do not
  depend on lighting, so `--normals` works without `--lit`. A layer without authored normals uses its derived normals.
- `--normal-y up` (default, +y up as stored) or `down` inverts the green channel for engines whose +y points down.
  `--normal-y` needs `--normals`.
- `--padding 0..16` adds transparent pixels around every frame, applied before `--scale`. Each cell is
  `(frame_w + 2p) × (frame_h + 2p)` unscaled pixels.
- `--extrude` copies each frame's edge pixels one pixel outward into the padding. It needs `--padding` of at least 1.
- The manifest records `padding`, `extrude`, `normals` and `normal_y` when they are used. See
  [docs/EXPORT.md](EXPORT.md).

## Palette import

`palette import --project <dir> --file <file>` replaces the project palette with the colours of a local file and saves.

- Formats are chosen by extension: `.gpl`, `.hex`, or `.json`. A `.json` file may be a Kilnlight palette array or a
  Lospec-style download (`{"name": …, "colors": ["rrggbb", …]}`). Only the colour list is read.
- The file is read locally. There is no network access; a Lospec palette must be downloaded first.
- Limits: a file over 1 MiB, more than 256 colours, a bad colour, or no colours fails and leaves the project unchanged.
  The same limits apply to `import-png --palette` and `lint --png --palette`.
- Pixels do not change.

## Results and errors

Success objects contain `"ok": true` and `"command"` plus command-specific fields. Errors have the form
`{"ok":false,"error":{"code":"...","message":"...","hint":"..."}}`.

| exit code | meaning |
|---|---|
| `0` | command succeeded |
| `1` | file or domain failure |
| `2` | invalid arguments or operation JSON |
| `3` | lint completed with a failed error-severity check |

CLI-specific error codes are `E_CLI_USAGE` (invalid command arguments), `E_BAD_OP` (operation JSON cannot be parsed),
and `E_OUTPUT_IS_PROJECT` (an export destination contains `project.kiln.json`). Other errors preserve the stable
codes returned by Core and I/O, including `E_SIZE_MISMATCH`, `E_NORMAL_INVALID`, `E_PRESET_NOT_FOUND`,
`E_PALETTE_PARSE`, `E_PALETTE_TOO_LARGE` and `E_UNKNOWN_FORMAT`.

The `lint` command checks a project or PNG without changing it. See the [lint guide](LINT.md) for its report fields
and CI usage.

The `inspect` command reads a project and returns its dimensions, frames, layers, tags, palette, and lights without
writing files. In human mode it prints the dimensions, frame and layer counts, and layer names.

## Source safety

`light` and `export` refuse an output directory that is the project folder or lies within it. Invalid operation JSON
or a domain error occurs before saving, so the project remains unchanged in those cases. Saving writes layer files
sequentially and is not transactional; a filesystem error during saving can leave partial changes.
