# Exporting sprites

`kilnlight_io::export::export` turns a document into files a game engine or another editor can open. Until the CLI
(milestone 6) exists, call it from Rust:

```rust
use kilnlight_io::export::{export, ExportOptions};
use kilnlight_io::palette_formats::PaletteFormat;
use kilnlight_io::project::load_project;
use std::path::Path;

let doc = load_project(Path::new("my-sprite"))?;
let unlit: Vec<_> = doc.layers.iter().map(|l| l.pixels.clone()).collect();
// Lit instead: let lit = kilnlight_light::render::render_lit(&doc);
let opts = ExportOptions { scale: 3, columns: 4, palettes: vec![PaletteFormat::Gpl] };
export(&doc, &unlit, Path::new("my-sprite-export"), &opts)?;
```

## What is written

```
my-sprite-export/
  flat.png            visible layers composed (with layer opacity), as a sheet, scaled
  layers/<name>.png   every layer, hidden ones too, same sheet layout and scale, opacity not applied
  palette.gpl         one file per requested format: palette.gpl / palette.hex / palette.json
  export.json         what is where (below); written last
```

Frames are laid out left to right, `columns` per row (0 = one row), with no padding. Unused cells at the end are
transparent. Files are replaced if they exist; nothing else in the folder is touched. Same input → same bytes.

## `export.json`

Schema: [`schemas/export.v1.schema.json`](../schemas/export.v1.schema.json). Sizes and positions are in output pixels.

| field | meaning |
|---|---|
| `schema` | format version, `1` |
| `tool` | `kilnlight <version>` |
| `frame_width`, `frame_height` | one frame after scaling |
| `scale`, `columns` | the scale used; columns actually used |
| `image` | `flat.png` |
| `frames[]` | `x`, `y`, `w`, `h` of each frame in every sheet, and `duration_ms` |
| `tags[]` | `name`, `from`, `to` (frame indices, inclusive), `direction`, `repeat` (0 = forever) |
| `layers[]` | `name`, `file`, `visible`, `opacity` (0–255), bottom to top |
| `palettes[]` | palette file names written |

## Opening the result

| tool | steps |
|---|---|
| Aseprite | *File → Import Sprite Sheet*, pick `flat.png`, type *By Rows*, width/height = `frame_width`/`frame_height`. Load `palette.gpl` from the palette menu. |
| GIMP | open any `layers/*.png`; *Windows → Dockable Dialogs → Palettes → Import* `palette.gpl`. Zoom with *View → Zoom*; pixels stay crisp. |
| Godot 4 | import `flat.png` with *Filter: Nearest*; in a `SpriteFrames` resource use *Add frames from sprite sheet* with the frame count per row and rows from the sheet. |
| Unity | import `flat.png`: *Sprite Mode: Multiple*, *Filter Mode: Point*, *Compression: None*; Sprite Editor → *Slice → Grid By Cell Size* = frame size. |

Use nearest/point filtering everywhere: the sheet has no padding between cells.

## Owner verification

Export one owner sprite (≥ 2 layers, ≥ 4 frames, one tag) with `columns: 0` and `columns: 2`, scale 1 and 3, and
follow this guide:

| tool | expected | result |
|---|---|---|
| Aseprite | frames line up with `export.json`; palette identical | |
| GIMP | layer pixels crisp; palette colours exact | |
| Godot 4 | animation plays; no bleeding with nearest filter | |
| Unity | grid slices match frames; point filter, no compression | |

The owner should fill the result column after trying the workflow.
