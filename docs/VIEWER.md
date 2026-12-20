# Browser viewer

The viewer is a small lighting studio in the browser. It opens `.aseprite` and `.png` files, palettes and Kilnlight
project folders directly; lights them with the same engine as the CLI; and downloads lit PNGs, sprite sheets and
normal maps. Every edit is a typed operation, so Undo/Redo covers every control.

## Build and serve

Install the `wasm32-unknown-unknown` Rust target and `wasm-bindgen-cli` version `0.2.130`, then run:

```sh
sh scripts/web/build.sh
python3 -m http.server -d web 8000
```

Open `http://localhost:8000`. The generated `web/pkg/` files are build output and are not tracked.
`sh scripts/web/smoke.sh` runs a headless Chrome check of the main flows and fails on any console error.

## Open

- **Open file** or drop onto the canvas:
  - `.aseprite` / `.ase` opens as a new project. Layers named `<name>_normal` become the authored normals of layer
    `<name>` (as `kilnlight import-aseprite --auto-normal-layers`).
  - `.png` opens as a one-layer project (as `kilnlight import-png`). Drop or pick a `.gpl`, `.hex` or `.json`
    palette together with it to use that palette.
  - A palette file on its own replaces the open project's palette (one undo step).
- **Open folder** or drop a folder: opens a Kilnlight project (`project.kiln.json` plus its layer files).
- **Demos**: `walker`, `crate`, `night`, `conservatory`, `clocktower` (serve `web/` over HTTP).

A new `.aseprite` or `.png` that still has default lights (ambient 64, no lights) gets the built-in `overcast`
preset as its first undo step, so it is evenly lit on open; press Ctrl+Z to remove it. Projects and demos keep
their own lights. Without a palette, lit colours are not snapped; a notice says so until a palette is loaded.

## Tools and canvas

| key | tool | use |
|---|---|---|
| `V` | Move / lights (default) | drag to pan; drag a point light or its radius ring; wheel to zoom |
| `B` | Pencil | paint the selected layer with the chosen swatch; the checkered swatch erases |
| `I` | Eyedropper | pick a colour from the unlit image |

Space+drag or the middle button pans with any tool. Zoom is whole steps from 1× to 16× (`+`, `-`, `0` fits).
Ctrl+Z undoes and Ctrl+Shift+Z or Ctrl+Y redoes. A light drag and a pencil stroke are one undo step each.
**Gizmos** shows numbered point-light markers and radius rings in the Lit view; they are never exported.

The top bar switches **Lit**, **Unlit** and **Normals** (selected layer's normals). **Effects** turns shadows,
shafts, bloom, haze and dust on or off for the preview and downloads only; it never changes the project.
**Preset** with **Compare** previews a preset without applying it; **Apply** applies it as one undo step.

## Inspector

- **Light**: ambient; key light with a direction dial (0° from the right, 90° from above) and elevation; point
  lights with height, radius, intensity and colour. Sliders preview while dragged and commit on release; byte values
  show a percentage and the exact engine value.
- **Effects**: palette swatches (pencil colour) and **Load palette**; bands, snap (`RGB`, `OKLab`, `Ramp`) and
  Bayer dither (only visible when bands is above 0); ramp editor; Shadows, Light shafts, Emissive bloom, Depth haze
  and Dust motes, each with an on switch and its engine settings.
- **Layers**: visibility, opacity, depth (0 near, 255 far) and the flags Casts shadow, Receives shadow, Aperture
  and Emissive; normals for the selected layer (Load normal PNG / Clear normals).

## Export and save

**Export** offers a scale (1×, 2×, 4×) and:

- **Lit PNG**: the current frame as shown.
- **Sprite sheet PNG**: every lit frame in one row as `flat.png`, plus `export.json` when ticked. It matches
  `kilnlight export --lit` for the same scale and effects setting; the manifest also lists per-layer sheets, which
  only the CLI writes.
- **Normal map PNG**: `normals.png`, laid out like the sheet (authored normals, else derived).
- **Save project…**: writes the project folder (Chromium-based browsers). An imported file asks for a folder first.
- **Export edit ops (JSON)**: the ops applied since opening, for `kilnlight op --project <dir> --ops-file ops.json`.
  For an imported `.aseprite`, apply them to a project made with `kilnlight import-aseprite --auto-normal-layers`.

## Errors

Errors show a stable code, message and hint. `E_NOT_OPEN`: open a project first. `E_TAG_NOT_FOUND`: the playback
tag is absent. `E_BAD_OP`: an invalid operation or lights payload. `E_INDEX_OUT_OF_RANGE`: an invalid frame,
scale or save-file index. `E_UNKNOWN_FORMAT` / `E_PALETTE_PARSE`: an unsupported or empty palette file.
`E_SAVE_UNSUPPORTED`: this browser cannot write folders; use Export edit ops instead.

## Browser checklist

Run in Chromium and Firefox (Firefox has no folder saving).

| check | Chromium | Firefox |
|---|---|---|
| drop `generated-rgba.aseprite`; it opens lit (overcast notice); Ctrl+Z returns to ambient-only | Pass | Pass |
| drop a `.png` alone: no-palette notice; drop `.png` + `.hex` together: palette swatches appear | Pass | Pass |
| Load palette on an open project; one Ctrl+Z restores the old palette | Pass | Pass |
| V: drag to pan, wheel zooms 1×–16× crisp around the cursor; Space+drag pans in Pencil | Pass | Pass |
| add a point light; drag it and its ring; one undo per drag | Pass | Pass |
| key dial and elevation preview live and commit once on release | Pass | Pass |
| B paints a stroke (one undo); I picks a colour; transparent swatch erases | Pass | Pass |
| Effects tab: snap, dither (hint at bands 0), ramp save/delete, each effect block on/off | Pass | Pass |
| Layers tab: visibility, opacity, depth, four flag chips; badges follow state | Pass | Pass |
| Compare a preset, then Apply; Lit/Unlit/Normals switch | Pass | Pass |
| Export lit PNG at 1×/2×/4×, sprite sheet + export.json, normal map | Pass | Pass |
| demos `walker`, `crate`, `night`, `conservatory`, `clocktower` open with effects on and off | Pass | Pass |
| Save project… (Chromium) then reopen the folder; Export edit ops → `kilnlight op --ops-file` gives the same files | Pass | Firefox folder saving is unavailable |
| a bad edit shows `code: message` and hint; nothing changes | Pass | Pass |
