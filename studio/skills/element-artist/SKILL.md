---
name: element-artist
description: Draw one element. Pose a body plan by its joints, add clothes and objects, or draw parts by hand.
---

# Drawing an element

Has a body plan? Use `body` (below). No plan fits? Draw parts by hand (last section).

Plans: `biped`, `seated-biped`, `quadruped`, `bird`, `fish`, `many-legged`, `wheeled-vehicle`, `building`, `tree`, `room`.

Do **not** copy a plan's parts into your file and move points. Limbs break and the figure stays stiff. Name the body and move joints.

```text
kilnlight-studio scene bodies     (joints, part ids and ramps of every plan)
```

## Smallest valid `source`

```json
{"kind": "drawing", "body": "biped",
 "ramps": {"main": "coat", "accent": "leather", "dark": "trousers", "skin": "skin"},
 "pose": {"arm-near": {"to": [10, 30]}}}
```

`ramps` turns plan colour names into material names from `scene.json`. Rename every plan ramp that is not a material. No `grid`, `x`, `y`, `h`.

## Fields

| field | meaning |
|---|---|
| `body` | plan name |
| `ramps` | `{plan ramp: material}`. biped: `main` top and sleeves, `dark` legs and hair, `accent` shoes, belt, collar, `skin`. Others: `main`, `accent`, `dark` |
| `pose` | `{joint: move}`, moves below |
| `parts` | parts to add, or to replace (same id) |
| `remove` | part ids, or a joint name (only that joint's parts, not its children: list each, such as `arm-far`, `forearm-far`, `hand-far`) |
| `flip`, `outline` | face left; dark edge line |

| move | meaning |
|---|---|
| `to` `[u, v]` | put the wrist, or the sole, or the paw there. Only on the top joint of a limb. Elbows and knees bend by themselves |
| `bend` `"other"` | with `to`: bend the other way |
| `turn` degrees | clockwise. Figure faces right: `torso` 10 leans forward, -10 leans back |
| `stretch` percent | longer or shorter along the bone (neck, legs, body) |
| `scale` percent | bigger or smaller, children too (head, muzzle) |
| `move` `[du, dv]` | shift the joint and its children. `hips` `[0, 5]` crouches: also give both legs `to` |

## Coordinates

`u` runs right, 0 is the middle. `v` runs down. `v` 64 is the ground (`room`: 180). The lowest point is always put on the ground.

| biped | rest point | | quadruped | rest point |
|---|---|---|---|---|
| head centre | [1, 9] | | head centre | [27, 13] |
| shoulders near, far | [-8, 20], [7, 20] | | neck base, top | [18, 29], [26, 15] |
| hand near, far | [-11, 42], [7, 34] | | front paws near, far | [13, 64], [25, 63] |
| hips | [0, 35] | | hind paws near, far | [-14, 64], [-6, 63] |
| soles near, far | [-4, 64], [11, 63] | | tail base | [-16, 28] |

Arms reach about 21 units from the shoulder. Biped legs reach about 24 from the hip. A `reach` problem tells you the `to` to use. `to` is in the finished picture.

Joints with `to`: `arm-near`, `arm-far`, `leg-near`, `leg-far` (biped); `leg-near-front`, `leg-far-front`, `leg-near-hind`, `leg-far-hind` (quadruped). Run `scene bodies` for others.

## Adding clothes and objects

Write an added part in **rest** coordinates (table above), as if nobody had moved. `on` names a joint; the part then follows it.

| part field | meaning |
|---|---|
| `on` | joint to follow: hat `head`, coat `torso`, skirt `hips`, boot `foot-near`, tool `hand-near` |
| `behind` | part id to paint before (under it), or `true` for behind everything |
| `level` `true` | stays upright, held at the middle of the hand: lantern, bucket, cup. Leave out for things that turn with the arm: hammer, stick |

- Parts with a new id paint on top. To keep the near arm over a coat, use `"behind": "arm-near-upper"`.
- Sleeves and trousers are the plan's limbs. Colour them with `ramps`.
- A long garment is two parts: top `on` `torso`, skirt `on` `hips`.
- A held thing goes in **this** element, around the rest hand, so they touch.

## Example 1: walking with a lantern

Far hand reaches out and holds it clear of the body. Coat and hat follow.

```json
{"kind": "drawing", "body": "biped", "ramps": {"main": "coat", "accent": "leather", "dark": "trousers"},
"pose": {"torso": {"turn": 8}, "head": {"turn": 5}, "arm-far": {"to": [24, 32]}, "arm-near": {"to": [-14, 37]}, "leg-near": {"to": [10, 64]}, "leg-far": {"to": [-9, 63]}},
"parts": [
  {"id": "coat", "on": "torso", "behind": "arm-near-upper", "ramp": "coat", "shape": {"blob": [[-11, 18], [0, 15], [11, 19], [8, 28], [9, 35], [-9, 35], [-8, 28]]}},
  {"id": "coat-skirt", "on": "hips", "behind": "arm-near-upper", "ramp": "coat", "shape": {"poly": [[-8, 31], [8, 31], [12, 47], [-12, 47]]}},
  {"id": "scarf", "on": "torso", "behind": "arm-near-upper", "ramp": "scarf", "shape": {"blob": [[-4, 15], [5, 15], [6, 19], [1, 24], [-3, 19]]}},
  {"id": "hat", "on": "head", "ramp": "leather", "shape": {"blob": [[-9, 5], [-4, 4], [-3, 0], [5, 0], [7, 4], [12, 5], [12, 7], [-9, 7]]}},
  {"id": "lantern-handle", "on": "hand-far", "level": true, "behind": "hips", "ramp": "iron", "shape": {"curve": {"pts": [[2, 39], [3, 34], [6, 32], [9, 34], [10, 39]], "width": [1, 1]}}},
  {"id": "lantern", "on": "hand-far", "level": true, "behind": "hips", "ramp": "brass", "shape": {"poly": [[1, 39], [11, 39], [12, 50], [0, 50]]}},
  {"id": "lantern-cap", "on": "hand-far", "level": true, "behind": "hips", "ramp": "iron", "shape": {"poly": [[0, 40], [4, 35], [8, 35], [12, 40]]}},
  {"id": "lantern-glass", "on": "hand-far", "level": true, "behind": "hips", "ramp": "glass", "shape": {"poly": [[3, 41], [9, 41], [9, 48], [3, 48]]}, "tone": 4}
]}
```

## Example 2: trotting long dog with short legs

`stretch` and `scale` make another breed. `to` sets each paw.

```json
{"kind": "drawing", "body": "quadruped", "ramps": {"main": "fur", "accent": "cream", "dark": "leather"}, "remove": ["ear-far"],
"pose": {"body": {"stretch": 125}, "leg-near-front": {"to": [26, 63], "stretch": 70}, "shin-near-front": {"stretch": 70}, "leg-far-front": {"to": [10, 62], "stretch": 70}, "shin-far-front": {"stretch": 70}, "leg-near-hind": {"to": [-10, 64], "stretch": 70}, "shin-near-hind": {"stretch": 70}, "leg-far-hind": {"to": [-20, 60], "stretch": 70}, "shin-far-hind": {"stretch": 70}, "neck": {"turn": 15, "stretch": 80}, "muzzle": {"scale": 115}, "tail": {"turn": 20}},
"parts": [
  {"id": "tag", "on": "neck", "ramp": "brass", "shape": {"ellipse": [27, 28, 2, 2]}}
]}
```

## Smoke, dust, steam, glass: `cover`

`"cover": 45` makes a part see-through (percent of pixels painted, 5 to 95). Use 30 to 60. It gets no outline. Add it to any part, in a plan or by hand.

```json
{"kind": "drawing", "grid": 64,
"parts": [
  {"id": "pot", "ramp": "iron", "shape": {"blob": [[-14, 46], [14, 46], [11, 64], [-11, 64]]}},
  {"id": "rim", "ramp": "iron", "shape": {"ellipse": [0, 46, 14, 3]}, "tone": 3},
  {"id": "steam", "ramp": "mist", "shape": {"blob": [[-4, 44], [-9, 34], [-2, 26], [-10, 14], [-6, 2], [10, 0], [16, 10], [8, 18], [14, 28], [5, 36], [6, 44]]}, "cover": 45}
]}
```

## By hand (no body plan)

`{"kind": "drawing", "grid": 64, "parts": [...]}`

- `shape`: `blob` (smooth: living things, cloth), `poly` (straight: built things), `ellipse` `[cu, cv, ru, rv]`, `curve` or `line` (`pts`, `width` `[start, end]`).
- A `blob` shrinks inside its points: put them a little outside.
- Parts paint in order: far things first, held things last.
- No `tone`: shaded automatically. `tone` 0 (dark) to 4 (light) only for flat details.
- `clip`: paint only on that earlier part. `repeat`: `[count, du, dv]`. `spin`: `[count, cu, cv]`. `mirror`: axis `u`.
- `texture`: `planks`, `boards`, `bricks`, `scales`, `fur`, `leaf` or `speckle`, for example `{"bricks": 6}`. Large surfaces only.
- `outline`: false for rooms, ground, shadows, weather.
- Ids are unique lower-case slugs. At most 160 parts, 48 points each.

These fields also work in `parts` under `body`.

## Make it read

- Keep the plan's face, hands, feet and joints.
- Reach and held things should stick out past the body. Check the white shape.
- Keep ids that `research.proportions` and `traits` name. Add every id they name.
- Pose it, or add or replace at least 3 parts, or `unchanged_plan` fails.
- Give every named shape and material its own mark (a rolled end a spiral, a weave its lines), or it reads as a lump.
- `building`, `wheeled-vehicle`, `room`, `tree`: replace parts by id and add parts. A wheel or window is several parts: change the whole set.
