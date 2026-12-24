---
name: element-artist
description: Draw one element. Pose a body plan by its joints, add clothes and objects, or draw parts by hand.
---

# Drawing an element

Has a body plan? Name it in `body` and move its joints. Never copy its parts: limbs break. `kilnlight-studio scene bodies` lists every plan with joints, part ids and ramps. No plan fits? See "By hand".

## Smallest valid `source`

```json
{"kind": "drawing", "body": "biped",
 "ramps": {"main": "coat", "accent": "leather", "dark": "trousers", "skin": "skin"},
 "pose": {"arm-near": {"to": [10, 30]}}}
```

`ramps` turns plan colour names into materials of `scene.json`. Rename every plan ramp that is not a material. No `grid`, `x`, `y`, `h`.

## Fields

| field | meaning |
|---|---|
| `body` | plan name |
| `ramps` | `{plan ramp: material}`. biped: `main` top and sleeves, `dark` legs and hair, `accent` shoes, belt, collar, `skin`. Others: `main`, `accent`, `dark` |
| `variant` | `{slot: form}`: ready heads, tails, builds, below |
| `pose` | `{joint: move}`, moves below |
| `parts` | parts to add, or to replace (same id) |
| `remove` | part ids, or joint names (children stay: list each, such as `arm-far`, `forearm-far`, `hand-far`) |
| `flip`, `outline` | face left; dark edge line |

### `variant`: choose the form first

The plain plan is nobody in particular. Compare your subject's outline with these forms and pick one in every slot that differs. Then pose.

| plan | slot: forms |
|---|---|
| quadruped | `head`: blunt, long, round, snout, trunk, wedge. `ears`: drooping, fan, leaf, long, pointed, round. `horns`: branched, coiled, curved, straight. `neck`: long, maned, ruff, short. `back`: fleece, hump, humps, shell, spines. `tail`: brush, heavy, plume, stub, thin, tuft. `build`: hunched, lean, low, massive, stocky, tall. `legs`: long, short. `feet`: hooves, paws. `rest`: curled (asleep), lying, sitting |
| biped, seated-biped | `build`: broad, child, slim, stooped, stout. `hair`: bun, curly, fringe, long, none, short. `beard`: full, long, moustache |

Hair and beard forms use the ramp `hair`: map it.

| move | meaning |
|---|---|
| `at` `[x, y]` | put the wrist, sole or paw on this **canvas pixel**. Top joint of a limb only; elbows and knees bend to suit |
| `on` `"item.part"` | as `at`, on another element. Add `at` for while that is not drawn |
| `tip` `"part"` | on a hand, with `at` or `on`: the far end of this held part goes there |
| `to` `[u, v]` | as `at`, in body units |
| `bend` `"other"` | elbow or knee the other way |
| `turn` degrees | clockwise: `torso` 10 leans forward, -10 leans back |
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

Arms reach about 21 units, biped legs 24. The sheet prints `ends`: hands, feet, tips on the canvas.

Example `pose`: `{"pose": {"hand-far": {"tip": "ladle", "on": "pot.rim", "at": [212, 118]}}}`

Joints with `at` and `to`: `arm-near`, `arm-far`, `leg-near`, `leg-far` (biped); `leg-near-front`, `leg-far-front`, `leg-near-hind`, `leg-far-hind` (quadruped).

## Adding clothes and objects

Write an added part in **rest** coordinates (table above), as if nobody had moved. The part then follows its joint.

| part field | meaning |
|---|---|
| `on` | joint to follow: hat `head`, coat `torso`, skirt `hips`, boot `foot-near`, tool `hand-near` |
| `behind` | part id to paint before (under it), or `true` for behind everything |
| `level` `true` | stays upright in the hand: lantern, bucket, cup. Leave out for things that turn with the arm: hammer, stick |

- New parts paint on top. To keep the near arm over a coat: `"behind": "arm-near-upper"`.
- Sleeves and trousers are the plan's limbs: colour them with `ramps`.
- Long garment: top `on` `torso`, skirt `on` `hips`.
- A held thing goes in this element, around the rest hand.

## Example 1: walking with a lantern

```json
{"kind": "drawing", "body": "biped", "ramps": {"main": "coat", "accent": "leather", "dark": "trousers"},
"pose": {"torso": {"turn": 8}, "head": {"turn": 5}, "arm-far": {"to": [24, 32]}, "arm-near": {"to": [-14, 37]}, "leg-near": {"to": [10, 64]}, "leg-far": {"to": [-9, 63]}},
"parts": [
  {"id": "coat", "on": "torso", "behind": "arm-near-upper", "ramp": "coat", "shape": {"blob": [[-11, 18], [0, 15], [11, 19], [8, 28], [9, 35], [-9, 35], [-8, 28]]}},
  {"id": "coat-skirt", "on": "hips", "behind": "arm-near-upper", "ramp": "coat", "shape": {"poly": [[-8, 31], [8, 31], [12, 47], [-12, 47]]}},
  {"id": "hat", "on": "head", "ramp": "leather", "shape": {"blob": [[-9, 5], [-4, 4], [-3, 0], [5, 0], [7, 4], [12, 5], [12, 7], [-9, 7]]}},
  {"id": "lantern", "on": "hand-far", "level": true, "behind": "hips", "ramp": "brass", "shape": {"poly": [[1, 39], [11, 39], [12, 50], [0, 50]]}},
  {"id": "lantern-cap", "on": "hand-far", "level": true, "behind": "hips", "ramp": "iron", "shape": {"poly": [[0, 40], [4, 35], [8, 35], [12, 40]]}},
  {"id": "lantern-glass", "on": "hand-far", "level": true, "behind": "hips", "ramp": "glass", "shape": {"poly": [[3, 41], [9, 41], [9, 48], [3, 48]]}, "tone": 4}
]}
```

## Example 2: trotting long animal with short legs

```json
{"kind": "drawing", "body": "quadruped", "ramps": {"main": "fur", "accent": "cream", "dark": "leather"},
"variant": {"head": "wedge", "ears": "drooping", "tail": "thin", "legs": "short"},
"pose": {"body": {"stretch": 125}, "leg-near-front": {"to": [26, 63]}, "leg-far-front": {"to": [10, 62]}, "leg-near-hind": {"to": [-10, 64]}, "leg-far-hind": {"to": [-20, 60]}}}
```

## Smoke, dust, steam, glass: `cover`

`"cover": 45` makes a part see-through (density in percent, 5 to 95; use 30 to 60). It tints what is behind it and fades out towards its edge, so draw it large.

```json
{"kind": "drawing", "grid": 64,
"parts": [
  {"id": "pot", "ramp": "iron", "shape": {"blob": [[-14, 46], [14, 46], [11, 64], [-11, 64]]}},
  {"id": "steam", "ramp": "mist", "shape": {"blob": [[-4, 44], [-9, 34], [-2, 26], [-10, 14], [-6, 2], [10, 0], [16, 10], [8, 18], [14, 28], [6, 44]]}, "cover": 45}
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
- `outline`: false for rooms, ground, weather.
- Ids are unique lower-case slugs. At most 160 parts, 48 points each.

These fields also work under `body`.

## Make it read

Answer each with yes before you stop:

- Complete? Head on a neck, two arms with hands, two legs with feet, unless hidden by something in front. Seated: bent knees and a seat.
- Action clear? The tool's `tip` is on its target, and both stick out past the body in the white shape. Tools are at least 2 units wide.
- Face clear? Eyes, nose, mouth or their covering are separate shapes, darker or lighter than the skin.
- Main materials clearly lighter or darker than the colour behind it?
- Built up? Every prop has at least 4 parts in 2 materials: body, rim or edge, what holds it (legs, string, hook), what is in or on it. No plain box or lump.
- Marked? Every named shape and material has its own mark (a rolled end a spiral, a weave its lines).
- Rows varied? Things in a row differ in height, width, colour or gap. `repeat` is for ribs, slats and stitches only.
- Small scattered things (insects, snow, leaves, birds)? 3 sizes: few large and near, most 1 or 2 pixels. Most sit in 2 or 3 clusters near their cause, few far away, none on a face or hand.
- Walls quiet? A textured wall or floor has tones close together. No texture directly behind the subject.
- Every id in `proportions` and `traits` exists and shows. Fractions are fine. Misses on a `body` are `advice`, not failures.

`unchanged_plan` problem: pose the plan, or change 3 parts. `building`, `wheeled-vehicle`, `room`, `tree`: replace parts by id. A wheel or window is several parts: change the whole set.
