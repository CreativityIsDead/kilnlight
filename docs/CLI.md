# Command-line interface

Build the executable with `cargo build --release -p kilnlight-cli`. It is written to
`target/release/kilnlight`.

## Commands

```text
usage: kilnlight [--json] <command> [options]

commands:
  import-aseprite --in <file.aseprite> --out <dir>
  import-png      --in <file.png> [--palette <file.gpl|.hex|.json>] --out <dir>
  op              --project <dir> --json-op '<{"type":...,"params":{...}}>'
  op              --project <dir> --ops-file <ops.json>
  light           --project <dir> --out <dir>
  export          --project <dir> --out <dir> [--lit] [--scale 1..16] [--columns N]
                  [--palette gpl|hex|json]...
  lint            --project <dir>
  lint            --png <file.png> [--frame-width N] [--palette <file.gpl|.hex|.json>]
  inspect         --project <dir>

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
codes returned by Core and I/O.

The `lint` command checks a project or PNG without changing it. See the [lint guide](LINT.md) for its report fields
and CI usage.

The `inspect` command reads a project and returns its dimensions, frames, layers, tags, palette, and lights without
writing files. In human mode it prints the dimensions, frame and layer counts, and layer names.

## Source safety

`light` and `export` refuse an output directory that is the project folder or lies within it. Invalid operation JSON
or a domain error occurs before saving, so the project remains unchanged in those cases. Saving writes layer files
sequentially and is not transactional; a filesystem error during saving can leave partial changes.
