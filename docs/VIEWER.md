# Browser viewer

The viewer opens an existing Kilnlight project in a browser. Import `.aseprite` or PNG files with the CLI first;
the page accepts project folders, not source-art formats.

## Build and serve

Install the `wasm32-unknown-unknown` Rust target and `wasm-bindgen-cli` version `0.2.130`, then run:

```sh
sh scripts/web/build.sh
python3 -m http.server -d web 8000
```

Open `http://localhost:8000`. The generated `web/pkg/` files are build output and are not tracked.

## Open, edit, and save

Use **Open project folder** to choose a project. The viewer previews frames lit or unlit, plays document tags, and
supports integer zoom. The layer panel selects a drawing layer and changes visibility or opacity. The palette
swatches choose a pencil colour (the transparent swatch erases); a completed stroke is one undoable operation.
The light controls edit ambient, key, and point lights. Undo and redo are also available through Ctrl+Z and
Ctrl+Shift+Z.
The **Effects** checkbox toggles shadows, haze, shafts, bloom and dust for the preview only. It does not add an
operation or change the saved project; shading, dither and palette snap remain active.
The Demo chooser includes `conservatory` (32×20, roof aperture, shafts, haze and dust) and `clocktower` (32×24,
emissive clock face, bloom and gear shadows), in addition to the smaller import examples.
While Lit preview is enabled, **Show light sources** draws a numbered crosshair and radius ring at each
point light. A source outside the frame is shown at the nearest canvas edge. The markers are preview-only
overlays and are not saved in the project or exported pixels.

Chromium-based browsers can use **Open folder for saving** and **Save** to write the project files back. In other
browsers, use **Download edits** to save an `ops.json` file, then apply it to a project directory:

```sh
kilnlight op --project <dir> --ops-file ops.json
```

The CLI applies the full operation list in order and saves only when every operation succeeds.

## Normals and lighting presets

- **Load normal PNG** attaches a PNG strip as the selected layer's authored normals. The PNG must match the layer's
  strip size (`E_SIZE_MISMATCH` otherwise). It is one undoable step.
- **Clear normals** is enabled only when the selected layer has authored normals. It is one undoable step; the
  layer's normals are derived from its silhouette again.
- **View normals** shows the selected layer's normal map for the current frame instead of the lit image.
- **Lighting preset** applies a document or built-in preset to the lights as one undoable step.
- **Compare preset** renders the lit preview with a preset without changing the project, the history, or the saved
  files. Choose "current lights" to return to the project's lights.
- The viewer has no snap or dither controls; set them with an operation (`set_lights`) through the CLI or MCP.

These controls are not yet covered by the Chromium and Firefox checklist above.

## Errors

Errors show a stable code, message, and hint. `E_NOT_OPEN` means a viewer action needs a project; `E_TAG_NOT_FOUND`
means the selected playback tag is absent. `E_BAD_OP` indicates an invalid operation payload.
`E_INDEX_OUT_OF_RANGE` indicates an invalid frame or save-file index; prepare the save list first, then use an index
below its returned count.

## Browser checklist

Run this checklist in Chromium and Firefox:

| check | Chromium | Firefox |
|---|---|---|
| open `generated-rgba` project folder; frame 0 shows | Pass | Pass |
| lit/unlit toggle changes the image; zoom 1–16 stays crisp | Pass | Pass |
| play each tag; ping-pong does not repeat end frames | Pass | Pass |
| hide a layer, change opacity, undo, redo (buttons and Ctrl+Z / Ctrl+Shift+Z) | Pass | Pass |
| pencil stroke on the selected layer; one undo removes the whole stroke | Pass | Pass |
| add a point light, change ambient | Pass | Pass |
| add a point light and see its numbered source marker and radius | Pass | Pass |
| change point-light x/y; marker moves to the new position | Pass | Pass |
| move a point light outside frame bounds; marker clamps to the nearest canvas edge | Pass | Pass |
| toggle Show light sources off and on | Pass | Pass |
| disable Lit; source markers disappear while the edit remains in the lights panel | Pass | Pass |
| Download edits → `kilnlight op --ops-file` gives the same files as Save (Chromium) | Pass | Pass |
| a bad edit shows `code: message` and hint; nothing changes | Pass | Pass |
| pick each Demo (walker, crate, night) when served over HTTP; it opens, lights, and plays | Pass | Pass |
| pick `conservatory` or `clocktower`; it opens and renders with effects enabled and disabled | Pending owner verification | Pending owner verification |

Owner verification run: Debian Linux, `generated-rgba` project, CLI-exported result, browser zoom `16x`.
No browser-specific or export-CLI issue was reported for Chromium or Firefox.

### Point-light source markers

1. Open a project and enable Lit.
2. Add a point light near the visible sprite.
3. Confirm the preview shows a numbered crosshair and dashed radius ring.
4. Change the point-light x and y values and confirm the crosshair moves.
5. Change zoom and confirm the marker and ring stay aligned with the document coordinates.
6. Set x or y outside the frame and confirm a numbered marker appears at the nearest canvas edge.
7. Toggle **Show light sources** off and on.
8. Disable Lit and confirm the marker disappears; re-enable Lit and confirm it returns.
9. Undo and redo the point-light edit and confirm the marker follows the document state.
