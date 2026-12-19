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

Chromium-based browsers can use **Open folder for saving** and **Save** to write the project files back. In other
browsers, use **Download edits** to save an `ops.json` file, then apply it to a project directory:

```sh
kilnlight op --project <dir> --ops-file ops.json
```

The CLI applies the full operation list in order and saves only when every operation succeeds.

## Errors

Errors show a stable code, message, and hint. `E_NOT_OPEN` means a viewer action needs a project; `E_TAG_NOT_FOUND`
means the selected playback tag is absent. `E_BAD_OP` indicates an invalid operation payload.
`E_INDEX_OUT_OF_RANGE` indicates an invalid frame or save-file index; prepare the save list first, then use an index
below its returned count.

## Browser checklist

Run this checklist in Chromium and Firefox:

| check | Chromium | Firefox |
|---|---|---|
| open `generated-rgba` project folder; frame 0 shows | | |
| lit/unlit toggle changes the image; zoom 1–16 stays crisp | | |
| play each tag; ping-pong does not repeat end frames | | |
| hide a layer, change opacity, undo, redo (buttons and Ctrl+Z / Ctrl+Shift+Z) | | |
| pencil stroke on the selected layer; one undo removes the whole stroke | | |
| add a point light, change ambient | | |
| Download edits → `kilnlight op --ops-file` gives the same files as Save (Chromium) | | |
| a bad edit shows `code: message` and hint; nothing changes | | |
