# MCP server

`kilnlight-mcp` exposes the CLI's project commands as typed MCP tools over stdio. It uses the same command
functions and JSON results as `kilnlight`; it does not add a separate editing path.

## Build and run

```sh
cargo build --release -p kilnlight-mcp
kilnlight-mcp --root /path/to/art
```

The server requires one existing root folder. Every tool path is relative to that folder, and reported output paths
remain relative. Only MCP protocol messages are written to stdout.

## Register with a client

Use the built binary path and the folder the agent may work in:

```json
{ "mcpServers": { "kilnlight": { "command": "/path/to/kilnlight-mcp", "args": ["--root", "/path/to/art"] } } }
```

## Tools

The server exposes 13 tools. Each returns the matching CLI JSON object. Path arguments below are root-relative.

| Tool | Arguments | Example |
|---|---|---|
| `import_aseprite` | `input`, `output`, optional `auto_normal_layers` | `{"input":"hero.aseprite","output":"hero","auto_normal_layers":true}` |
| `import_png` | `input`, `output`, optional `palette` | `{"input":"hero.png","palette":"palette.gpl","output":"hero"}` |
| `apply_op` | `project`, `op` | `{"project":"hero","op":{"type":"set_layer_visible","params":{"name":"shine","visible":false}}}` |
| `set_layer_normals` | `project`, `layer`, `file` (PNG strip, exactly the layer strip size) | `{"project":"hero","layer":"shell","file":"shell-normal.png"}` |
| `set_layer_cinematic` | `project`, `layer`, optional `depth`, `casts_shadow`, `receives_shadow`, `is_aperture_mask`, `is_emissive`; omitted fields remain unchanged | `{"project":"hero","layer":"shell","depth":200,"is_emissive":true}` |
| `clear_layer_normals` | `project`, `layer` | `{"project":"hero","layer":"shell"}` |
| `light` | `project`, `output`, optional `preset`, optional `effects` (`on` or `off`; render-only) | `{"project":"hero","output":"lit","preset":"torch","effects":"off"}` |
| `export` | `project`, `output`, optional `lit`, `preset` (requires `lit`), `effects`, `scale`, `columns`, `palettes`, `normals`, `normal_y`, `padding`, `extrude` | `{"project":"hero","output":"export","lit":true,"effects":"on","scale":2,"columns":2,"palettes":["gpl"],"normals":true,"padding":1,"extrude":true}` |
| `export_variants` | `project`, `output`, optional `variants`, `effects`, `grid`, `scale`, `columns`, `palettes` | `{"project":"hero","output":"variants","variants":["torch","sunset"],"effects":"off","grid":true}` |
| `list_presets` | `project` | `{"project":"hero"}` |
| `apply_preset` | `project`, `name` (document preset or built-in) | `{"project":"hero","name":"moonlight"}` |
| `lint` | exactly one of `project` or `png`; optional `frame_width`, `palette` for PNG | `{"project":"hero"}` |
| `inspect` | `project` | `{"project":"hero"}` |

`apply_op.op` accepts a typed operation matching `schemas/op.v1.schema.json`. The other tools reject unknown input
fields. `lint` reads without changing the source; PNG lint may specify a frame width and palette path.

Notes:

- MCP has no `snap` or `dither` arguments. To set them, use `apply_op` with a `set_lights` operation.
- The optional `effects` values on `light`, `export` and `export_variants` are `"on"` or `"off"`; they only
  affect that render and do not update the project's lighting settings.
- `export` with `extrude` needs `padding` of at least 1; `padding` is 0 to 16.
- `export_variants` has no padding or engine-normal arguments, matching the CLI.
- `apply_preset` changes the project and saves it; `light` and `export` with `preset` do not.

## Results and errors

Successful tools return structured content with the same JSON fields produced by the CLI. Failures return a
structured error object containing `ok: false` and an `error` with a stable code, message, and hint.

| Code | Meaning |
|---|---|
| `E_UNSAFE_PATH` | A path is absolute, traverses outside the root, or follows a symlink outside it. |
| `E_INTERNAL` | A command panicked while running; report the inputs that caused it. |
| `E_READ` | The root or an input could not be read. |
| `E_CLI_USAGE` | Tool arguments do not describe a supported command. |
| `E_BAD_OP` | The operation value is malformed; check the operation schema. |

Other command errors retain the stable codes returned by the CLI's I/O, core, and lint functions.

## Path sandbox

All tool paths must be relative to `--root`; parent traversal and absolute paths are rejected. Before project
commands read or update pixel data, the server reads the manifest and checks every layer and normal-map path.
Existing targets are canonicalised; for a target that does not exist yet, its nearest existing ancestor is
canonicalised. A symlink that resolves outside the canonical root is rejected.

The check and the command's subsequent file access are separate operations. An external process that changes a
symlink between them can race the check; this TOCTOU case is not prevented.
