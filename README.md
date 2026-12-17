# Kilnlight

Kilnlight is an asset-first pixel-art toolkit for working with sprites, palettes, layers, and lighting through
typed, reproducible operations.

## Current status

Two Rust library crates are available: `kilnlight-core` (pixel, palette, document, lighting-parameter and operation
types) and `kilnlight-io` (PNG import/export, GPL/HEX/JSON palettes, project folders on disk). There is no
command-line app, desktop interface or lighting renderer yet, so no `kilnlight` executable to run.

## What the core provides

- RGBA8 pixel buffers and hexadecimal color parsing.
- Ordered palettes with nearest-color lookup.
- Versioned in-memory documents with frames, layers, tags, and lighting settings.
- Typed document operations, undo/redo history, and stable error codes.
- JSON serialization for document manifests and generated schemas in [`schemas/`](schemas/).

The core holds layer pixels in memory. `kilnlight-io` reads and writes them as PNG strips in a project folder; the
document JSON is the manifest (`project.kiln.json`), not embedded pixel data.

## Requirements

- Rust 1.85 or newer
- Cargo (included with Rust)

## Build and test

From the repository root:

```sh
cargo build -p kilnlight-core
cargo test -p kilnlight-core
```

The tests include unit, integration, and documentation examples.

## Use the library

In another Rust project's `Cargo.toml`, add a path dependency pointing to this checkout (adjust the path as
needed):

```toml
[dependencies]
kilnlight-core = { path = "../kilnlight/crates/core" }
kilnlight-io = { path = "../kilnlight/crates/io" }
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

- [Architecture](docs/ARCHITECTURE.md)
- [Repository structure](docs/STRUCTURE.md)
- [Glossary](docs/GLOSSARY.md)
- [MIT license](LICENSE)
