---
name: element-artist
description: The drawing format, and how to reshape and pose a body plan into one element.
---

# Drawing an element

## Start from the body plan

Keep its face, hands, feet and joints. Do not replace them with tubes, stacked balls, dots for eyes or an empty hood. You change points, then add clothes and objects.

- **Rename ramps.** `main`, `accent`, `dark`, `skin` become material names from `scene.json`.
- **Keep ids** that `research.proportions` and `traits` name. Add every id they name that the plan lacks.
- **Change over 40% of the shapes**, or the check `unchanged_plan` fails.
- **Limbs:** the last point of `...-upper` and the first point of `...-lower` are one joint: move both. The hand or foot moves with the end of the lower part.
- **Head:** add the same numbers to every point of `head`, `face`, `ear`, `hair`, `hair-back`, brows, eyes, pupils, `nose`, `mouth`. Clipped parts do not move by themselves.
- **Body:** `collar` and `belt` move with `torso`.
- **Wheels** are tyre, rim, spokes, hub with one centre. Move all four and the `spin` centre.
- **Windows** are sets: frame, pane, bars, sill. Move or copy the whole set.

What changes most to get another member of the class:

| plan | change these |
|---|---|
| `biped` | clothes outline (coat, robe, skirt as one blob over hips and legs), build, hat and hair |
| `seated-biped` | the seat, clothes outline, arm reach |
| `quadruped` | neck length and angle, leg length, back line, muzzle, ears, tail |
| `bird` | neck and leg length, beak shape, tail |
| `fish` | depth against length, fin and tail outlines, mouth |
| `many-legged` | body outline, leg count and spread, claws, eyes |
| `wheeled-vehicle` | cab against load, wheel size, what it carries |
| `building` | roof shape, height against width, door and window shapes |
| `tree` | crown outline, trunk height and thickness |
| `room` | what is on the back wall, window shape, furniture |

## Pose

Use the pose points from `research.facts`. Example: the near arm of `biped` reaching forward, hand at `[17, 30]`:

```json
[
  {"id": "arm-near-upper", "ramp": "main", "shape": {"curve": {"pts": [[-7, 20], [-4, 27], [2, 29]], "width": [6, 4]}}},
  {"id": "arm-near-lower", "ramp": "main", "shape": {"curve": {"pts": [[2, 29], [8, 30], [14, 30]], "width": [4, 3]}}},
  {"id": "hand-near", "ramp": "skin", "shape": {"blob": [[13, 28], [17, 28], [19, 31], [16, 33], [13, 32]]}}
]
```

A held object is drawn in this element, after the hand, so that they touch.

## Format

`source`: `{"kind": "drawing", "grid": 64, "parts": [...]}`. No `x`, `y`, `h`: the scene places it.

- `u` runs right from the middle (may be negative), `v` runs down, `v` = `grid` is the ground.
- Parts paint in order: far limbs, body, near limbs, head, face, held things.
- `shape`: `blob` (smooth: living things, cloth), `poly` (straight: built things), `ellipse` `[cu, cv, ru, rv]`, `curve` or `line` (`pts`, `width` `[start, end]`).
- A `blob` shrinks inside its points: put them a little outside.
- No `tone`: shaded automatically. `tone` 0 (dark) to 4 (light) only for flat details.
- `clip`: paint only on that earlier part. `repeat`: `[count, du, dv]`. `spin`: `[count, cu, cv]`. `mirror`: axis `u`.
- `texture`: `planks`, `boards`, `bricks`, `scales`, `fur`, `leaf` or `speckle`, for example `{"bricks": 6}`. Large surfaces only.
- `outline`: false for rooms, ground, shadows, weather.
- Ids are unique lower-case slugs. At most 160 parts, 48 points each.

A rolled thing shows its round end with a spiral. A woven thing shows its weave. Give every named shape and material such a mark, or it reads as a plain lump.
