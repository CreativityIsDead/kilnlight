# Kilnlight today: a plain-language overview

## In one minute

Kilnlight is being built to help people bring their existing pixel art into a project, keep its layers and palette,
and eventually add editable, palette-aware lighting and export the result.

Today, Kilnlight is three Rust libraries, not a finished desktop app. You can use Rust code to read art and
palettes, organize them as a project, make supported document edits, save or reload the project, and render
deterministic palette-constrained lighting. A command-line app and graphical editor are not ready yet.

## The end goal

The intended workflow is:

1. Bring in a sprite or layered Aseprite project and its palette.
2. Keep the art in editable layers rather than flattening it.
3. Add lighting hints and choose lights without changing the original pixels.
4. Render lighting using colours from the artist's palette.
5. Export the result as useful image files and project data.

The same documented operations are intended to work from a command line, an app, tests, and AI tools. The goal is
for the same project and settings to produce the same output each time, so results are easier to review, automate,
and reproduce.

## What is implemented now

- **Core data and edits:** RGBA pixel buffers, colours and palettes, versioned documents with frames and layers,
  tags and lighting settings. Supported typed operations edit document data, and history supports undo and redo.
- **File handling:** PNG files can be read and written. Palettes can be read and written in GPL, HEX, and JSON
  formats. Projects can be saved and reopened as a folder containing a JSON manifest and PNG strips for layers
  (including normal-map strips).
- **Aseprite import:** `.ase` and `.aseprite` files can be read into a document with layers, frame timings, tags,
  palette, and cel pixels. The importer has synthetic tests, but checking it against owner-provided real Aseprite
  files is still waiting on those files.
- **Lighting:** `kilnlight-light` derives normal hints from layer silhouettes when no authored normals are present,
  applies integer ambient, key and point lighting, and snaps lit output to the document palette. Source pixels are
  unchanged; the renderer returns separate strips.
- **Export:** `kilnlight-io` writes flat and per-layer PNG sprite sheets, optional palette files, and a deterministic
  `export.json` manifest. It accepts either original layer strips or separately rendered lighting output. See the
  [export guide](EXPORT.md).

## What you can do right now

If you are comfortable using Rust code, you can add the `kilnlight-core`, `kilnlight-io`, and `kilnlight-light`
libraries to a Rust project and:

1. Read a PNG or import an Aseprite file, and read a palette.
2. Build or update a document using the operations the libraries provide.
3. Render palette-constrained lighting, export original or lit strips as sheets and layers, save the document as a
   project folder, load it again, or write pixel data and palettes to files.

The repository's [README](../README.md) has Rust setup instructions and runnable examples for these steps.

For an artist who wants to open a program, press buttons, and see a lit preview, Kilnlight is not there yet. Using
the current version requires writing or running Rust code in another project; there is no Kilnlight executable or
graphical interface.

## What is not ready yet

- **Cross-platform lighting verification:** local tests, golden images, coverage and performance checks pass. The
  three-OS CI matrix and review on owner-provided art remain.
- **CLI and graphical app:** there is no standalone command-line program or editor yet. Plans with complete code
  are ready for review: the [`kilnlight` CLI](../planning/implementation-plan/cli/README.md) and a
  [browser viewer/editor](../planning/implementation-plan/viewer/README.md).
- **External-tool export verification:** the export implementation and automated tests are in place, but the owner
  still needs to try the documented workflow in Aseprite, GIMP, Godot, and Unity. See
  [exporting sprites](EXPORT.md) and the [export plan](../planning/implementation-plan/export/README.md).
- **Lint and agent interface:** pixel-art quality checks and MCP tools are planned
  ([lint plan](../planning/implementation-plan/lint/README.md), [MCP plan](../planning/implementation-plan/mcp/README.md)).
- **Some Aseprite content:** tilemaps are refused; groups are flattened into layers, and non-default group opacity
  or blend mode is not supported. Writing Aseprite files is not supported.

## Architecture, in plain language

Kilnlight is divided so that the rules for editing art do not depend on files, windows, or a particular way of
using the tool.

```text
Now:
Rust program
    |
    v
    +-- kilnlight-io    -- reads/writes files and checks imported data
    +-- kilnlight-light -- derives hints and renders lit strips
    |
    +-- kilnlight-core  -- pixels, palettes, documents, typed edits, undo/redo

Planned:
CLI / browser viewer / MCP / lint -- ways to use the same underlying data and operations
```

- **`kilnlight-core` is the foundation.** It holds the document and pixel data and defines supported edits. It is
  designed to be headless and deterministic: it does not draw a user interface or read and write files.
- **`kilnlight-io` is the file boundary.** It translates PNGs, palette files, Aseprite files, and project folders
  into core data, checking untrusted file content and paths before using them.
- **`kilnlight-light` renders lighting separately.** It reads source pixels, normal hints, light settings, and the
  palette to make new rendered strips. The source art remains unchanged.
- **Interfaces come later.** A CLI, graphical app, and MCP interface are planned as adapters around the same
  operations, rather than separate places where document-editing rules are reimplemented.

In the current code, operations are a module inside `kilnlight-core`; `ops` is not a separate crate. The
architecture document describes the intended responsibilities and future layers as well as today's implementation.
For the detailed design, see [Architecture](ARCHITECTURE.md).

## Where the project stands

The core, file-handling, lighting, and export implementations are in place. Aseprite reading and lighting still need
verification on owner-provided assets, as does export in external tools; later user-facing tools remain planned.
Kilnlight is a usable Rust foundation for importing, managing, lighting, and exporting pixel-art projects—not yet the
finished studio.

See [project status](../planning/STATUS.md) for the latest implementation and next steps, and the
[product brief](../planning/00-product-brief.md) for the intended v1 scope.
