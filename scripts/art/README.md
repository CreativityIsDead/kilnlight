# Art fixtures

`generate_aseprite_fixture.py` writes an original, deterministic `.aseprite` file and the Kilnlight project it must
import as. Python 3.9+ standard library only; no network, no third-party art. Same scenario → same bytes.
These generated files are provenance-known test fixtures, not evidence of real-Aseprite compatibility.

```sh
python3 scripts/art/generate_aseprite_fixture.py --scenario generated-rgba --output crates/io/tests/fixtures/aseprite
python3 scripts/art/generate_aseprite_fixture.py --spec my-sprite.json --output /tmp/fixtures
cargo test -p kilnlight-io --test aseprite      # reads every <name>.aseprite and compares with <name>/
```

Output in `--output`:

```
<name>.aseprite              RGBA (depth 32) or indexed (depth 8); zlib cels; layers, palette, tags
<name>/project.kiln.json     the document read_aseprite must return
<name>/layers/<layer>.png    one untrimmed horizontal strip per layer (frame i at x = i * width)
```

## Scenario format

```json
{
  "name": "blink",                     // file and folder name: A-Z a-z 0-9 - _
  "width": 4, "height": 4,             // frame size, 1..16384
  "depth": 32,                         // 32 = RGBA, 8 = indexed
  "transparent_index": 0,              // indexed only; '.' pixels are written as this index
  "palette": ["#000000", "#ff8040", "#20304080"],   // #rrggbb or #rrggbbaa, at most 256
  "legend": {"o": 1, "s": 2},          // one character → palette index; '.' is always transparent
  "layers": [                          // bottom to top; names A-Z a-z 0-9 - _, unique
    {"name": "eye", "visible": true, "opacity": 255}
  ],
  "frames": [                          // 1..4096; a layer missing from "cels" is empty in that frame
    {"duration_ms": 100, "cels": {"eye": ["....", ".oo.", ".ss.", "...."]}}
  ],
  "tags": [{"name": "blink", "from": 0, "to": 0, "direction": "forward", "repeat": 0}]
}
```

(Comments are for this page only; JSON files cannot contain them.) Directions: `forward`, `reverse`, `ping_pong`,
`ping_pong_reverse`. Invalid scenarios exit with `error: invalid scenario: …` before any file is written.

Layer opacity is stored as layer metadata only; cel opacity is always 255, so strip pixels are the painted pixels.
