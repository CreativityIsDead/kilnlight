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

Lit cinematic effects edit RGB only and preserve alpha. Effects do not add export layers or change layer count.

## What is written

```
my-sprite-export/
  flat.png            visible layers composed (with layer opacity), as a sheet, scaled
  layers/<name>.png   every layer, hidden ones too, same sheet layout and scale, opacity not applied
  palette.gpl         one file per requested format: palette.gpl / palette.hex / palette.json
  normals.png         only with --normals: normal sheet laid out like flat.png (see below)
  normals/<name>.png  only with --normals: one normal sheet per layer file, hidden layers included
  export.json         what is where (below); written last
```

Frames are laid out left to right, `columns` per row (0 = one row). Unused cells at the end are transparent. With the
default `padding` of 0 there is no gap between cells; see [Padding and extrusion](#padding-and-extrusion). Files are
replaced if they exist; nothing else in the folder is touched. Same input → same bytes.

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
| `padding` | padding around every frame, in output pixels; absent when 0 |
| `extrude` | `true` when the padding holds extruded edge pixels; absent otherwise |
| `normals` | `normals.png`; absent without `--normals` |
| `normal_y` | `"up"` or `"down"`; absent without `--normals` |

Each layer entry also carries `normal_file` (`normals/<name>.png`) when normal sheets are written.

## Padding and extrusion

- `--padding 0..16` adds transparent pixels around every frame. Each cell is `(frame_w + 2p) × (frame_h + 2p)` before
  scaling, and the content of frame *i* starts at the padded origin given in `frames[]`.
- `--extrude` copies each frame's edge pixels one pixel outward into the padding; corners copy the corner pixel. The
  rest of the padding stays transparent. It needs `padding` of at least 1.
- Padding is applied before `--scale`, so every rectangle in `export.json` is in scaled output pixels.
- Use `nearest` or point filtering in the engine; padding does not remove the need for it.

## Normal sheets

- `--normals` writes `normals.png` and `normals/<name>.png`, laid out, padded and scaled exactly like the colour sheets.
- Each normal pixel is the layer's authored normal, or its silhouette-derived normal when the layer has none. Normals do
  not depend on lighting. Transparent pixels stay transparent.
- `--normal-y up` (default) keeps +y up as stored. `--normal-y down` maps the green channel `g` to `clamp(256 − g, 1, 255)`
  for engines whose +y is down. The choice is recorded as `normal_y`.

## Variant export

`export --variants` writes one folder per variant, each exactly as `export` (or `export --lit --preset <name>`) would
write it:

```
my-sprite-variants/
  unlit/              the unlit export
  <preset>/           one lit export per preset (document presets and built-ins)
  variants.json       manifest: schema, tool, unlit, variants[] (name, dir, source), grid, scale
  variant-grid.png    only with --variant-grid: frame 0 of each variant, labelled, with palette swatches
```

The grid uses the original 3 × 5 bitmap font for its labels. A preset may not be named `unlit`. Variant export does not
support padding or normal sheets; use `export` for those.

## Opening the result

| tool | steps |
|---|---|
| Aseprite | *File → Import Sprite Sheet*, pick `flat.png`, type *By Rows*, width/height = `frame_width`/`frame_height`. Load `palette.gpl` from the palette menu. |
| GIMP | open any `layers/*.png`; *Windows → Dockable Dialogs → Palettes → Import* `palette.gpl`. Zoom with *View → Zoom*; pixels stay crisp. |
| Godot 4 | import `flat.png` with *Filter: Nearest*; in a `SpriteFrames` resource use *Add frames from sprite sheet* with the frame count per row and rows from the sheet. |
| Unity | import `flat.png`: *Sprite Mode: Multiple*, *Filter Mode: Point*, *Compression: None*; Sprite Editor → *Slice → Grid By Cell Size* = frame size. |

Use nearest/point filtering everywhere. With the default padding of 0 the sheet has no space between cells.

## Owner verification

Export one owner sprite (≥ 2 layers, ≥ 4 frames, one tag) with `columns: 0` and `columns: 2`, scale 1 and 3, and
follow this guide:

| tool | expected | result |
|---|---|---|
| Aseprite | synthetic fixtures open and export correct canvas, frame dimensions, frame durations, and color mode; a normal project round-trip preserves layers and tags | **Aseprite 1.3.18.7-5-gd961cbb15-dev confirmed frame output and metadata for `generated-rgba`, `generated-indexed`, `manual-rgba`, and `manual-indexed`. Both manual real-saved projects round-trip correctly; CLI and focused Rust tests pass** |
| Kilnlight CLI/browser workflow | `generated-rgba` exports and opens correctly in Chromium and Firefox on Debian at 16x browser zoom | **Pass: owner browser and export-CLI verification completed on Debian; no issue reported** |
| GIMP | open `layers/*.png`; pixels stay crisp at 400% zoom; `palette.gpl` colours match exactly | **Pending owner verification** |
| Godot 4 | `flat.png` imports with nearest filtering; each frame animates in the intended order; no edge bleeding | **Pending owner verification** |
| Unity | grid slices match frame size; Point filtering and No Compression are retained; no frame overlap | **Pending owner verification** |

### normals.png acceptance

| tool | expected | result |
|---|---|---|
| Godot 4 | `normals.png` imports with nearest filtering; its cells line up with `flat.png` and `export.json`; `normal_y` matches the engine's +y direction | **Pending owner verification; deferred (owner decision)** |
| Unity | the normal sheet slices with the same grid as the colour sheet; `normal_y` matches the shader's convention | **Pending owner verification; deferred (owner decision)** |
| GameMaker | the normal sheet slices with the same grid as the colour sheet; `normal_y` matches the shader's convention | **Pending owner verification; deferred (owner decision)** |
| GIMP | `normals.png` opens and its cells match `flat.png` | **Pending owner verification; deferred (owner decision)** |

Record each owner run below. A row becomes Pass only with the tool version, scale, columns, and the observed outcome.

| tool | version | scale | columns | result | evidence |
|---|---|---:|---:|---|---|
| GIMP | | 1 | 0 | Pending | |
| GIMP | | 3 | 2 | Pending | |
| Godot 4 | | 1 | 0 | Pending | |
| Godot 4 | | 3 | 2 | Pending | |
| Unity URP 2D | | 1 | 0 | Pending | |
| Unity URP 2D | | 3 | 2 | Pending | |
| GameMaker | | 1 | 0 | Pending | |
| GameMaker | | 3 | 2 | Pending | |

Use this sample data for a consistent check:

- Canvas: 16 × 16 or 32 × 32 pixels.
- Layers: at least 2, with 1 transparent area and 1 fully opaque area.
- Frames: at least 4.
- Palette: 4–8 colours.
- Animation tag: one named tag.
- Export: run once with `columns: 0`, once with `columns: 2`, and test scale `1` and `3`.

For each tool, record `Pass`, `Fail`, or `Not tested`, plus the tool version and the exact issue if anything differs.
Do not report Aseprite as passing until a file actually saved by Aseprite itself has been imported and checked.
