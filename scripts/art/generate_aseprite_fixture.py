#!/usr/bin/env python3
"""Write an original, deterministic `.aseprite` fixture plus the Kilnlight project it must import as.

Standard library only. Same scenario in -> same bytes out. See scripts/art/README.md for the scenario format.
"""

import argparse
import json
import re
import struct
import sys
import zlib
from pathlib import Path

SAFE_NAME = re.compile(r"^[A-Za-z0-9_-]+$")
DIRECTIONS = {"forward": 0, "reverse": 1, "ping_pong": 2, "ping_pong_reverse": 3}
TRANSPARENT = "."

# Built-in scenarios: our own geometry and colours, small enough to read by eye.
SCENARIOS = {
    "generated-rgba": {
        "name": "generated-rgba",
        "width": 6,
        "height": 6,
        "depth": 32,
        "palette": ["#00000000", "#2b2d42", "#ef233c", "#edf2f4", "#8d99ae80"],
        "legend": {"k": 1, "r": 2, "w": 3, "s": 4},
        "layers": [
            {"name": "shell", "opacity": 255},
            {"name": "shine", "opacity": 180},
            {"name": "shadow", "visible": False},
        ],
        "frames": [
            {
                "duration_ms": 90,
                "cels": {
                    "shell": ["......", ".kkkk.", "krrrrk", "krrrrk", ".kkkk.", "......"],
                    "shine": ["......", "......", "..w...", "......", "......", "......"],
                    "shadow": ["......", "......", "......", "......", "......", "ssssss"],
                },
            },
            {
                "duration_ms": 110,
                "cels": {
                    "shell": ["......", "......", ".kkkk.", "krrrrk", "krrrrk", ".kkkk."],
                    "shine": ["......", "......", "......", "...w..", "......", "......"],
                },
            },
        ],
        "tags": [{"name": "bob", "from": 0, "to": 1, "direction": "ping_pong", "repeat": 0}],
    },
    "generated-indexed": {
        "name": "generated-indexed",
        "width": 4,
        "height": 4,
        "depth": 8,
        "transparent_index": 0,
        "palette": ["#000000", "#3d5a80", "#98c1d9", "#ee6c4d"],
        "legend": {"b": 1, "l": 2, "o": 3},
        "layers": [{"name": "tile"}, {"name": "spark"}],
        "frames": [
            {"duration_ms": 200, "cels": {"tile": ["bbbb", "blbb", "bbbb", "bbbl"], "spark": ["....", "..o.", "....", "...."]}},
            {"duration_ms": 200, "cels": {"tile": ["bbbb", "bblb", "bbbb", "lbbb"], "spark": ["....", "....", ".o..", "...."]}},
            {"duration_ms": 300, "cels": {"tile": ["bbbb", "bbbb", "bbbb", "bbbb"]}},
        ],
        "tags": [{"name": "twinkle", "from": 0, "to": 1, "direction": "forward", "repeat": 3}],
    },
}


class SpecError(ValueError):
    pass


def parse_colour(text: str) -> tuple:
    m = re.fullmatch(r"#([0-9a-fA-F]{6})([0-9a-fA-F]{2})?", text)
    if not m:
        raise SpecError(f"palette colour {text!r} must be #rrggbb or #rrggbbaa")
    rgb = bytes.fromhex(m.group(1))
    return (*rgb, int(m.group(2), 16) if m.group(2) else 255)


def check(spec: dict) -> None:
    """Rejects anything the Rust reader or `load_project` would refuse, before writing a byte."""
    w, h, depth = spec.get("width"), spec.get("height"), spec.get("depth")
    if not (isinstance(w, int) and isinstance(h, int) and 1 <= w <= 16384 and 1 <= h <= 16384):
        raise SpecError("width and height must be integers from 1 to 16384")
    if depth not in (8, 32):
        raise SpecError("depth must be 8 (indexed) or 32 (RGBA)")
    if not SAFE_NAME.match(str(spec.get("name", ""))):
        raise SpecError("name must use only A-Z, a-z, 0-9, '-' and '_'")
    palette = spec.get("palette", [])
    if len(palette) > 256:
        raise SpecError("palette has more than 256 colours")
    for c in palette:
        parse_colour(c)
    frames = spec.get("frames", [])
    if not 1 <= len(frames) <= 4096 or w * len(frames) > 16384:
        raise SpecError("need 1 to 4096 frames and width * frames <= 16384")
    names = [layer.get("name", "") for layer in spec.get("layers", [])]
    for n in names:
        if not SAFE_NAME.match(n):
            raise SpecError(f"layer name {n!r} must use only A-Z, a-z, 0-9, '-' and '_'")
    if len(set(names)) != len(names):
        raise SpecError("layer names must be unique")
    for layer in spec.get("layers", []):
        if not 0 <= layer.get("opacity", 255) <= 255:
            raise SpecError(f"layer {layer['name']!r} opacity must be 0 to 255")
    legend = spec.get("legend", {})
    for ch, index in legend.items():
        if len(ch) != 1 or ch == TRANSPARENT or not 0 <= index < len(palette):
            raise SpecError(f"legend {ch!r} must be one character other than '.' and name a palette index")
    if depth == 8 and not 0 <= spec.get("transparent_index", 0) < max(len(palette), 1):
        raise SpecError("transparent_index must name a palette entry")
    for i, frame in enumerate(frames):
        if not 0 <= frame.get("duration_ms", -1) <= 65535:
            raise SpecError(f"frame {i} duration_ms must be 0 to 65535")
        for layer, rows in frame.get("cels", {}).items():
            if layer not in names:
                raise SpecError(f"frame {i} paints unknown layer {layer!r}")
            if len(rows) != h or any(len(r) != w for r in rows):
                raise SpecError(f"frame {i} layer {layer!r} must be {h} rows of {w} characters")
            for r in rows:
                for ch in r:
                    if ch != TRANSPARENT and ch not in legend:
                        raise SpecError(f"frame {i} layer {layer!r} uses {ch!r}, which is not in the legend")
    for t in spec.get("tags", []):
        if not 0 <= t["from"] <= t["to"] < len(frames):
            raise SpecError(f"tag {t['name']!r} is outside the frames")
        if t.get("direction", "forward") not in DIRECTIONS:
            raise SpecError(f"tag {t['name']!r} direction must be one of {sorted(DIRECTIONS)}")


def pixels(spec: dict, rows: list) -> tuple:
    """(cel bytes as stored in the file, RGBA bytes as the reader must decode them)."""
    palette = [parse_colour(c) for c in spec["palette"]]
    legend, indexed = spec.get("legend", {}), spec["depth"] == 8
    clear = spec.get("transparent_index", 0)
    cel, rgba = bytearray(), bytearray()
    for row in rows:
        for ch in row:
            if ch == TRANSPARENT:
                cel += bytes([clear]) if indexed else bytes(4)
                rgba += bytes(4)
            else:
                colour = palette[legend[ch]]
                cel += bytes([legend[ch]]) if indexed else bytes(colour)
                rgba += bytes(colour)
    return bytes(cel), bytes(rgba)


def chunk(kind: int, body: bytes) -> bytes:
    return struct.pack("<IH", len(body) + 6, kind) + body


def string(text: str) -> bytes:
    data = text.encode("utf-8")
    return struct.pack("<H", len(data)) + data


def aseprite_bytes(spec: dict) -> bytes:
    """The file, from the public format specification's byte layout (header, frames, chunks)."""
    names = [layer["name"] for layer in spec["layers"]]
    frames = []
    for i, frame in enumerate(spec["frames"]):
        chunks = []
        if i == 0:
            for layer in spec["layers"]:
                flags = 1 if layer.get("visible", True) else 0
                body = struct.pack("<HHHHHHB3x", flags, 0, 0, 0, 0, 0, layer.get("opacity", 255))
                chunks.append(chunk(0x2004, body + string(layer["name"])))
            colours = [parse_colour(c) for c in spec["palette"]]
            if colours:
                body = struct.pack("<III8x", len(colours), 0, len(colours) - 1)
                body += b"".join(struct.pack("<H4B", 0, *c) for c in colours)
                chunks.append(chunk(0x2019, body))
            if spec.get("tags"):
                body = struct.pack("<H8x", len(spec["tags"]))
                for t in spec["tags"]:
                    body += struct.pack("<HHBH10x", t["from"], t["to"], DIRECTIONS[t.get("direction", "forward")], t.get("repeat", 0))
                    body += string(t["name"])
                chunks.append(chunk(0x2018, body))
        for layer, rows in sorted(frame.get("cels", {}).items(), key=lambda kv: names.index(kv[0])):
            cel, _ = pixels(spec, rows)
            body = struct.pack("<HhhBH7xHH", names.index(layer), 0, 0, 255, 2, spec["width"], spec["height"])
            chunks.append(chunk(0x2005, body + zlib.compress(cel, 9)))
        data = b"".join(chunks)
        header = struct.pack("<IHHH2xI", len(data) + 16, 0xF1FA, min(len(chunks), 0xFFFF), frame["duration_ms"], len(chunks))
        frames.append(header + data)
    body = b"".join(frames)
    header = struct.pack(
        "<IHHHHHIH8xB3xHBB",
        128 + len(body), 0xA5E0, len(spec["frames"]), spec["width"], spec["height"], spec["depth"],
        1,  # layer opacity is valid
        100,  # deprecated speed field
        spec.get("transparent_index", 0) if spec["depth"] == 8 else 0,
        len(spec["palette"]),
        1, 1,  # square pixels
    )
    return header.ljust(128, b"\0") + body


def png_bytes(width: int, height: int, rgba: bytes) -> bytes:
    """8-bit RGBA PNG, filter 0 on every row, zlib level 9, no ancillary chunks."""
    def png_chunk(kind: bytes, data: bytes) -> bytes:
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))

    stride = width * 4
    raw = b"".join(b"\0" + rgba[y * stride:(y + 1) * stride] for y in range(height))
    ihdr = struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0)
    return b"\x89PNG\r\n\x1a\n" + png_chunk(b"IHDR", ihdr) + png_chunk(b"IDAT", zlib.compress(raw, 9)) + png_chunk(b"IEND", b"")


def layer_strip(spec: dict, name: str) -> bytes:
    """Untrimmed horizontal strip: frame i occupies x in i*width .. (i+1)*width."""
    w, h, frames = spec["width"], spec["height"], spec["frames"]
    blank = ["." * w] * h
    cels = [pixels(spec, f.get("cels", {}).get(name, blank))[1] for f in frames]
    return b"".join(c[y * w * 4:(y + 1) * w * 4] for y in range(h) for c in cels)


def project_json(spec: dict) -> str:
    """The manifest `read_aseprite` must reproduce, in `Document::to_json` key order."""
    doc = {
        "schema": 1,
        "width": spec["width"],
        "height": spec["height"],
        "palette": ["#%02x%02x%02x%02x" % parse_colour(c) for c in spec["palette"]],
        "frames": [{"duration_ms": f["duration_ms"]} for f in spec["frames"]],
        "layers": [
            {
                "name": layer["name"],
                "source": f"layers/{layer['name']}.png",
                "visible": layer.get("visible", True),
                "opacity": layer.get("opacity", 255),
            }
            for layer in spec["layers"]
        ],
    }
    if spec.get("tags"):
        doc["tags"] = [
            {"name": t["name"], "from": t["from"], "to": t["to"], "direction": t.get("direction", "forward"), "repeat": t.get("repeat", 0)}
            for t in spec["tags"]
        ]
    return json.dumps(doc, indent=2) + "\n"


def write_fixture(output_dir: Path, spec: dict) -> None:
    check(spec)
    project = output_dir / spec["name"]
    (project / "layers").mkdir(parents=True, exist_ok=True)
    (output_dir / f"{spec['name']}.aseprite").write_bytes(aseprite_bytes(spec))
    strip_w = spec["width"] * len(spec["frames"])
    for layer in spec["layers"]:
        png = png_bytes(strip_w, spec["height"], layer_strip(spec, layer["name"]))
        (project / "layers" / f"{layer['name']}.png").write_bytes(png)
    (project / "project.kiln.json").write_text(project_json(spec), encoding="utf-8", newline="\n")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    source = parser.add_mutually_exclusive_group(required=True)
    source.add_argument("--spec", type=Path, help="scenario JSON file")
    source.add_argument("--scenario", choices=sorted(SCENARIOS), help="built-in scenario")
    parser.add_argument("--output", type=Path, required=True, help="folder that receives <name>.aseprite and <name>/")
    args = parser.parse_args()
    spec = json.loads(args.spec.read_text(encoding="utf-8")) if args.spec else SCENARIOS[args.scenario]
    try:
        write_fixture(args.output, spec)
    except (SpecError, KeyError, TypeError) as e:
        sys.exit(f"error: invalid scenario: {e}")


if __name__ == "__main__":
    main()
