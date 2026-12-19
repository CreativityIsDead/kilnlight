# Kilnlight

Kilnlight is an asset-first pixel-art toolkit for working with sprites, palettes, layers, and lighting through
typed, reproducible operations.

## Current status

Seven Rust crates are available: `kilnlight-core` (pixel, palette, document, lighting-parameter, composition and
operation types), `kilnlight-io` (PNG import/export, GPL/HEX/JSON palettes, Aseprite import, project folders on disk,
and sprite export), `kilnlight-light` (deterministic CPU lighting and palette snapping), `kilnlight-lint` (pixel-art
checks with stable JSON reports), and `kilnlight-cli` (the `kilnlight` executable and shared commands for importing,
editing, lighting, linting, and exporting projects), `kilnlight-mcp` (stdio tools over those shared commands), and
`kilnlight-web` (the WebAssembly session used by the browser viewer). There is no desktop application.

The [art-fixture generator](planning/implementation-plan/art-generation/README.md) is available as offline
repository tooling. Lighting and sprite export implementations and their tests are in place; cross-platform lighting
CI and owner review of both lighting and export remain. See [the export guide](docs/EXPORT.md) and
[export plan](planning/implementation-plan/export/README.md).
Release verification (external engines and real-art calibration) is in progress: see the
[real-art report](docs/verification/real-art-report.md) and the [external-tool results table](docs/EXPORT.md).

## Try it

From the repository root, build the CLI and run an import → operation → lit export workflow:

```sh
cargo build -p kilnlight-cli
target/debug/kilnlight --json import-aseprite \
  --in crates/io/tests/fixtures/aseprite/generated-rgba.aseprite \
  --out target/cli-demo-project
target/debug/kilnlight --json op --project target/cli-demo-project \
  --json-op '{"type":"set_layer_visible","params":{"name":"shell","visible":false}}'
target/debug/kilnlight --json export --project target/cli-demo-project \
  --out target/cli-demo-export --lit
target/debug/kilnlight lint --project target/cli-demo-project
```

See the [CLI guide](docs/CLI.md) for the JSON contract and command reference, and the [lint guide](docs/LINT.md) for
the report format and CI usage.

## Browser viewer

Build the WebAssembly viewer with `sh scripts/web/build.sh`, then serve `web/` with
`python3 -m http.server -d web 8000`. See the [viewer guide](docs/VIEWER.md) for requirements, editing, and saving.

## Agents (MCP)

Run the MCP server to use Kilnlight's typed project commands from an agent. See the [MCP guide](docs/MCP.md) for
setup, available tools, and the root-folder path sandbox.

## What the core provides

- RGBA8 pixel buffers and hexadecimal color parsing.
- Ordered palettes with nearest-color lookup.
- Versioned in-memory documents with frames, layers, tags, and lighting settings.
- Typed document operations, undo/redo history, and stable error codes.
- JSON serialization for document manifests and generated schemas in [`schemas/`](schemas/).
- `kilnlight-light` derives normals when needed, shades with integer ambient/key/point lighting, and snaps output to
  the document palette without changing source pixels.
- `kilnlight-io` exports flat and per-layer PNG sheets, requested palette formats, and a deterministic `export.json`
  manifest. Callers can supply original or lit pixel strips.

The core holds layer pixels in memory. `kilnlight-io` reads and writes them as PNG strips in a project folder; the
document JSON is the manifest (`project.kiln.json`), not embedded pixel data.

## Render a lit document

`render_lit` returns one palette-snapped pixel strip per document layer without modifying the source document:

```rust
use kilnlight_core::{document::Document, ops::{apply, Op}};
use kilnlight_light::render::render_lit;
let doc = apply(&Document::new(4, 4).unwrap(), &Op::AddLayer { name: "ink".into(), index: None }).unwrap();
assert_eq!(render_lit(&doc), vec![doc.layers[0].pixels.clone()]);
```

## Import from Aseprite

`kilnlight_io::aseprite::read_aseprite` turns an `.ase` / `.aseprite` file into a document: layers (names, order,
visibility, opacity), frame durations, tags and the palette, with each layer's cels painted into its strip.

```rust
use kilnlight_io::{aseprite::read_aseprite, project::save_project};
use std::{fs, path::Path};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let doc = read_aseprite(&fs::read("hero.aseprite")?)?;
    for layer in &doc.layers {
        println!("{} -> {} (visible: {})", layer.name, layer.source, layer.visible);
    }
    save_project(&doc, Path::new("hero"))?;
    Ok(())
}
```

Group layers are flattened away (a hidden group hides its children; groups with non-default opacity or blend mode
are refused), non-normal blend modes are kept as `aseprite_blend_mode` on the layer but not rendered yet, and cel
opacity is multiplied into the pixels. Tilemap layers are refused with `E_ASE_UNSUPPORTED`; slices, user data and
per-frame palette changes are not imported. Writing `.aseprite` files is not supported.

## Requirements

- Rust 1.85 or newer
- Cargo (included with Rust)

## Build and test

From the repository root:

```sh
cargo build
cargo test -p kilnlight-core
cargo test -p kilnlight-io
cargo test -p kilnlight-light
```

The tests include unit, integration, and documentation examples.

## Use the library

In another Rust project's `Cargo.toml`, add a path dependency pointing to this checkout (adjust the path as
needed):

```toml
[dependencies]
kilnlight-core = { path = "../kilnlight/crates/core" }
kilnlight-io = { path = "../kilnlight/crates/io" }
kilnlight-light = { path = "../kilnlight/crates/light" }
```

Then import your own art, make changes through typed operations, and save a project folder:

```rust
use kilnlight_core::{
    document::Document,
    ops::{History, Op},
};
use kilnlight_io::{
    palette_formats::{PaletteFormat, parse_palette, write_palette},
    png::{decode_png, encode_png},
    project::{load_project, save_project},
};
use std::{fs, path::Path};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let palette = parse_palette(&fs::read_to_string("dusk.gpl")?, PaletteFormat::Gpl)?;
    let sprite = decode_png(&fs::read("hero.png")?)?;

    let mut project = History::new(Document::new(sprite.width(), sprite.height())?);
    project.apply(&Op::SetPalette { colors: palette })?;
    project.apply(&Op::AddLayer { name: "hero".into(), index: None })?;
    let mut doc = project.current().clone();
    doc.layers[0].pixels = sprite;

    save_project(&doc, Path::new("my-hero"))?;
    let reopened = load_project(Path::new("my-hero"))?;
    assert_eq!(reopened, doc);

    fs::write("hero-copy.png", encode_png(&reopened.layers[0].pixels)?)?;
    fs::write("dusk.hex", write_palette(&reopened.palette, PaletteFormat::Hex, "dusk"))?;
    Ok(())
}
```

`History` keeps edits undoable, and `Document::to_json()` returns the document manifest as JSON.

## Project documentation

- [Art fixture generator](scripts/art/README.md)
- [Command-line interface](docs/CLI.md)
- [MCP server](docs/MCP.md)
- [Browser viewer](docs/VIEWER.md)
- [Exporting sprites](docs/EXPORT.md)
- [Kilnlight today: plain-language overview](docs/PROJECT-OVERVIEW.md)
- [Architecture](docs/ARCHITECTURE.md)
- [Repository structure](docs/STRUCTURE.md)
- [Glossary](docs/GLOSSARY.md)
- [Roadmap and plans](planning/plans/README.md) · [status](planning/STATUS.md)
- [Viewer implementation plan](planning/implementation-plan/viewer/README.md)
- [MIT license](LICENSE)
