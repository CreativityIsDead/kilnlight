---
name: scene-blueprint
description: Write scene.json and element files, then plan and check the scene.
---

# Scene files

Work folder: `scene.json` (placement, colours, light) and `elements/<id>.json` (one per drawn thing).

## Smallest valid `scene.json`

```json
{
  "schema": 1,
  "title": "Open ground",
  "brief": "Open ground at night",
  "beat": "Nothing moves.",
  "expressed": {"open": "nothing stands on it", "night": "dark sky with stars"},
  "look": {"canvas": [320, 180], "light": "#ffc878", "shade": "#161a3c",
    "materials": {"night": {"colors": ["#1a2050", "#252f68", "#324080", "#405298", "#4f66ae", "#6580c0", "#7c98d0", "#98b0e0"]}, "soil": {"colors": ["#3c4a34"]}}},
  "items": [
    {"id": "sky", "subject": "night sky", "role": "backdrop", "plane": "sky_backdrop",
     "source": {"kind": "sky", "ramp": "night", "bands": 8, "horizon": 146, "stars": 40, "clouds": 4, "sun": [60, 34, 14]}},
    {"id": "ground", "subject": "ground", "role": "backdrop", "plane": "far_silhouette",
     "source": {"kind": "ground", "ramp": "soil", "rect": [0, 146, 320, 34]}}
  ]
}
```

## Worked example: "A snail resting by a paper lantern at night"

`scene.json`: drawn things have `at` (ground point) and `h` (height in pixels), no `source`.

```json
{
  "schema": 1,
  "title": "Snail at the lantern",
  "brief": "A snail resting by a paper lantern at night",
  "beat": "The snail has stopped where it is warm.",
  "expressed": {"resting": "eye stalks low, foot flat on the ground", "night": "dark sky with stars"},
  "look": {
    "canvas": [320, 180], "seed": 3, "light": "#ffc878", "shade": "#161a3c", "unity": 25,
    "materials": {
      "night": {"colors": ["#1a2050", "#252f68", "#324080", "#405298", "#4f66ae", "#6580c0", "#7c98d0"]},
      "moss": {"colors": ["#6a8a48"]},
      "shell": {"colors": ["#a8643c"], "note": "garden snail: brown with darker bands"},
      "flesh": {"colors": ["#b09a80"]},
      "paper": {"colors": ["#ffa83c"], "glow": true}
    },
    "lighting": {"ambient": 170, "bands": 3,
      "key": {"direction": [-1, 2, 1], "color": "#a0b4ff", "intensity": 110},
      "points": [{"x": 224, "y": 116, "height": 30, "radius": 80, "color": "#ffb050", "intensity": 170}],
      "bloom": {"enabled": true, "radius": 4, "intensity": 110, "bands": 3, "threshold": 150}}
  },
  "items": [
    {"id": "sky", "subject": "night sky", "role": "backdrop", "plane": "sky_backdrop",
     "source": {"kind": "sky", "ramp": "night", "bands": 7, "horizon": 130, "stars": 40, "clouds": 4, "sun": [60, 34, 14]}},
    {"id": "ground", "subject": "mossy ground", "role": "backdrop", "plane": "far_silhouette",
     "source": {"kind": "ground", "ramp": "moss", "rect": [0, 128, 320, 52]}},
    {"id": "lantern", "subject": "paper lantern", "role": "prop", "plane": "mid_props", "depth": 70,
     "at": [224, 152], "h": 72, "real_cm": 14, "on": "ground", "flags": {"is_emissive": true, "casts_shadow": false}},
    {"id": "snail", "subject": "snail", "role": "creature", "plane": "mid_props", "depth": 40,
     "at": [112, 166], "h": 80, "real_cm": 13, "on": "ground"}
  ]
}
```

`elements/lantern.json`

```json
{
  "research": {"view": "front", "plan": "none", "aspect": 80,
    "proportions": [{"name": "body", "parts": ["body"], "h": 78, "w": 78}],
    "facts": [{"fact": "a paper lantern is a round body with level ribs between two caps", "source": "own knowledge"}]},
  "traits": [{"name": "round paper body", "parts": ["body"]}, {"name": "ribs", "parts": ["rib"]}, {"name": "caps", "parts": ["cap", "base"]}],
  "source": {"kind": "drawing", "grid": 36, "parts": [
    {"id": "body", "ramp": "paper", "shape": {"ellipse": [0, 18, 14, 14]}},
    {"id": "rib", "ramp": "paper", "shape": {"line": {"pts": [[-14, 11], [14, 11]], "width": [1, 1]}}, "tone": 1, "clip": "body", "repeat": [3, 0, 7]},
    {"id": "cap", "ramp": "shell", "shape": {"poly": [[-6, 2], [6, 2], [6, 6], [-6, 6]]}},
    {"id": "base", "ramp": "shell", "shape": {"poly": [[-7, 31], [7, 31], [8, 36], [-8, 36]]}}
  ]}
}
```

`elements/snail.json`

```json
{
  "research": {"view": "side", "plan": "none", "aspect": 171,
    "proportions": [
      {"name": "shell", "parts": ["shell"], "h": 88, "w": 94},
      {"name": "foot", "parts": ["foot"], "h": 56, "w": 171}],
    "facts": [
      {"fact": "the shell is a flat spiral carried on the back half of the foot", "source": "own knowledge"},
      {"fact": "resting: the foot lies flat and the two eye stalks lean low", "source": "own knowledge"}]},
  "traits": [{"name": "spiral shell", "parts": ["shell", "spiral"]}, {"name": "long foot", "parts": ["foot"]}, {"name": "eye stalks", "parts": ["stalk", "eye"]}],
  "source": {"kind": "drawing", "grid": 34, "parts": [
    {"id": "foot", "ramp": "flesh", "shape": {"blob": [[-30, 35], [-22, 27], [6, 26], [16, 16], [27, 17], [28, 27], [22, 35]]}},
    {"id": "stalk", "ramp": "flesh", "shape": {"line": {"pts": [[22, 19], [27, 8]], "width": [3, 2]}}, "repeat": [2, -6, 0]},
    {"id": "eye", "ramp": "shell", "shape": {"ellipse": [27, 7, 2, 2]}, "tone": 0, "repeat": [2, -6, 0]},
    {"id": "shell", "ramp": "shell", "shape": {"ellipse": [-5, 15, 16, 15]}},
    {"id": "spiral", "ramp": "shell", "shape": {"curve": {"pts": [[-19, 20], [-12, 28], [4, 26], [8, 13], [-3, 4], [-13, 11], [-9, 21], [0, 18], [-3, 12]], "width": [2, 2]}}, "tone": 1, "clip": "shell"}
  ]}
}
```

```text
kilnlight-studio scene sheet --scene scene.json --item snail --out sheet-snail.png
kilnlight-studio scene plan --scene scene.json --out scene-blueprint.json
kilnlight-studio scene check --scene scene.json --blueprint scene-blueprint.json
```

## `scene.json` rules

- Every item except a `backdrop` needs `real_cm` (true height in centimetres, as posed) and `on` (the id of the item it rests on, or `"air"` if it flies or hangs). `"touches": ["id"]` lists what it must be in contact with, such as a hand and a handle. `scene check` measures all three and names the `h`, `at` or move that fixes it.
- A soft ground shadow is added under each thing that is `on` a backdrop. Do not draw shadows. `"ground_shadows": false` in `look` turns it off.
- `ground` takes `style`: `grass` (default), `plain`, `paved` or `boards`. Use `paved` or `boards` for roofs, streets and rooms.
- `brief`: the user's words exactly. Each meaningful word is in some item's `subject` (at most 40 characters) or is a key of `expressed`.
- `role`: `character`, `creature`, `prop`, `backdrop`. `plane`: `sky_backdrop`, `far_silhouette`, `mid_architecture`, `mid_props`, `lighting_fx`, `foreground_frame`.
- `depth`: 0 is nearest, 255 farthest. `flip: true` turns a drawing to face the other way. 1 to 24 items.
- A grid point of an element is at canvas `x = at_x + u * h / grid`, `y = at_y - h + v * h / grid` (`-u` when flipped).
- `materials`: one colour per material (five tones are derived), or 2 to 8 darkest first for skies. At most 16 materials and 64 colours. `glow: true` for light sources.
- `light` and `shade` contrast: warm with cool. Keep the main subject clearly lighter or darker than what is behind it.
- Backdrops without an element file: `sky` (`horizon`, `sun` `[cx, cy, r]`, `clouds` up to 8, `stars` up to 80), `skyline` (`city` or `hills`), `water`, `ground`. Draw anything else as an element: full canvas is `at` `[160, 179]`, `h` 180, `grid` 180, `outline` false.
- An item with an element file has no `traits` or `research` in `scene.json`.
- A drawn backdrop also needs `research` (1 proportion, 1 fact) and 1 trait.
- Weather: an element with role `backdrop`, `outline` false, at least two tones, and a small `depth`.

## Light (`look.lighting`)

- `key` `direction` is `[right, up, towards viewer]`. A point light's `x`, `y` are canvas pixels.
- `"haze": {"enabled": true, "color": "#8090a8", "near": 60, "far": 240, "max_strength": 140}` fades far layers.
- `"shadows": {"enabled": true}` makes near things shade what is behind them.

## `scene check`

A large flat ground or wall fails `blank`: add colours to the ramp, texture, a horizon nearer the empty edge, or something in front. Open sky is not counted. A dark `ambient` merges a ramp into one colour.

Each entry of `problems` says what to change. Also: `brief.status` not `ok`: claim the listed words. `tone.status` not `ok`: lighten materials or `light`. `composition` `blank`: add texture or things in that area. `no_focal`: raise the main subject's `h`.
