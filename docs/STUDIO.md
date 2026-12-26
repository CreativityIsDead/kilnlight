# Scene studio

`kilnlight-studio` turns a scene blueprint into a layered `.kiln` project. The agents in `studio/agents/` write the scene files (director: `scene.json`; researcher and element artists: `elements/<id>.json`); every pixel step is deterministic Rust.

## Blueprint

Schema: [`schemas/scene-blueprint.v1.schema.json`](../schemas/scene-blueprint.v1.schema.json). Limits: 256 KiB, ≤24 layers, ≤64 colours, ≤16 ramps, ≤4 variants, prompt ≤500 characters.

| field | meaning |
|---|---|
| `meta` | title, prompt, `detail`/`autopilot`, seed |
| `canvas` | width, height, export scale |
| `palette` | colours, ramps, snap, dither |
| `layers` | back to front; typed `source.kind` |
| `lighting` | the engine `Lights` object |
| `variants` | named `LightingPreset`s |
| `quality` | `max_repair_iterations` (capped at 3), `min_critic_score` |

Generator kinds: `empty`, `sky`, `skyline`, `water`, `ground`, `pier`, `brick_wall`, `arch_windows`, `window_frame`, `dome_ribs`, `floor_tiles`, `lantern`, `clock_face`, `gear`, `railing`, `foreground_frame`, `raster`, `figure`, `creature`, `prop`, `foliage`, `tree`, `stairs`, `bookshelf`, `hearth`, `rain`, `alley_walls`, `torii`, `drawing`, `ground_shadow`.

`ground_shadow` takes `ramp` and 1..=24 `spots` (`[cx, cy, rx, ry]`, values -4096..=4096): soft contact shadows, a solid core with a thin dithered rim. At build time each pixel becomes a darkened colour of whatever lies beneath it (added to the palette with `shadow-on-N` ramps), so it is opaque and never changes the floor's material. Over nothing, it paints nothing.

`drawing` draws any subject from data: `x`, `y` (ground contact pixel), `h` (8..=1024), `grid` (design height, 8..=512), `outline` (default true), `flip` and 1..=160 `parts`. `quiet` (default false) keeps `planks`, `boards` and `bricks` textures to one-tone seams, without row tints. A part has `id`, `ramp`, `shape` (`poly`, `blob`, `ellipse`, `line`, `curve`, at most 48 points) and optional `tone` (0..=4, flat), `texture`, `clip` (an earlier part), `mirror` (axis), `repeat` (`[count, du, dv]`) and `spin` (`[count, cu, cv]`). Without `tone`, five tones follow the outline from the side of the key light, and what the part covers gets a contact shade. It paints its own form, so it gets flat normals. `form_shade` (default false) shades each part by its own thickness instead and draws a seam where one part passes in front of another; `join` (a part id) removes the seam, `dim` makes a part one tone darker, and a `body` sets both for its limbs. An added part of a `body` may take `cloth` (`span` of two joints, `drop`, `folds`) instead of `shape`, without `mirror`, `repeat` or `spin`; at most 8 parts may. Authoring guide: [`element-artist`](../studio/skills/element-artist/SKILL.md).

Backdrop kinds: `sky` takes `ramp`, `bands`, and optional `accent` (sun glow and cloud edges), `horizon` (16..=canvas height), `sun` `[cx, cy, r]` (r 3..=40), `clouds` (0..=8) and `stars` (0..=80). With none of the optional fields it draws plain bands. `skyline` takes `style` (`city` default, or `hills`). `water` takes `ramp`, `rect` (height at least 8), `glint` (column of the sun's reflection) and `accent`. `ground` takes `ramp` and `rect`. `pier` takes `ramp`, `x0 < x1`, `y` (far edge of the deck), `deck` (at least 6 rows), `base` (at least `y + deck + 5`). Put sprite feet on rows `y + 2` to `y + deck`.

Sprite kinds (`figure`, `creature`, `prop`) take `x`, `y` (ground contact pixel, bottom centre), `h` (pixel height, 12..=160; creatures 8..=160), `ramp` (main material) and `accent` (second ramp). `figure` takes `trim` (third ramp, falls back to `accent`), `outfit` (`plain|coat|apron|cloak`), `beard` (bool), `pose` (`stand|walk|sit`), `headwear` (`none|hood|tricorn|cook_cap`) and `held` (`none|umbrella|lantern|ladle|cutlass`). `creature` takes `form` (`wolf|cat|bird`). `prop` takes `form` (`barrel|crate|tent|pine|boat|campfire|sign|ship|lighthouse`): `ship` is a three-masted galleon, `boat` is a small sailboat. All three take `flip`. The sprite is drawn on a 48-unit design grid scaled to `h`, and its lowest opaque row is `y`. Flags default to shadow casters, except `campfire`, which is emissive.

Painted kinds: `sky`, `skyline`, `water`, `ground`, `pier`, `floor_tiles`, `figure`, `creature` and `prop` paint their own light and shade. The studio gives them flat, viewer-facing normals, so the engine does not add a second, silhouette-based shading. Without this, the canvas edge gets a dark bevel and slanted outlines get hatching. Trade-off: these layers no longer change shape with the key direction. Ambient, key colour and strength, point-light falloff, cast shadows, haze and bloom still act on them. The other kinds keep silhouette normals.

Depth convention: `depth` 0 is nearest the viewer and 255 is farthest. A blueprint lists layers deepest first, so depth never increases down the list. `scene plan` sorts for you.

`arch_windows` / `window_frame` take optional `style`: `round`, `rect`, `gothic`, `rose`. Missing `style` follows `round_top`.

Default flags follow the kind (aperture on windows/dome glass, emissive on lanterns and hearth, shadow casters on clock/gear/tree/alley walls/frame). Layer `flags` override per field. `flags.no_point_light` (default false) keeps point lights, their pool lift, rim light and bloom off a layer: scenery that is physically elsewhere, seen through a window.

## Scene spec

Schema: [`schemas/scene-spec.v1.schema.json`](../schemas/scene-spec.v1.schema.json). 256 KiB, 1 to 24 items, ids are slugs and unique.

`{schema: 1, title, brief, beat, items: [{id, subject, role, plane, depth?, at?, h?, ramp?, accent?, trim?, flip?, source?, traits?, research?, flags?}], omit?: [words], look?, expressed?: {word: how}}`

`look` is the scene's colour recipe: `canvas`, `seed`, `light`, `shade`, `unity` (0..=60, default 20), `materials` (1..=16 names, total palette ≤64 colours; each material has 1..=8 `colors`, optional `glow` and `note`), optional `lighting`, and `ground_shadows` (default true). One material colour becomes a five-tone ramp that leans to `light` at the top and `shade` at the bottom. Two to eight colours are used as given. With a `look`, the palette, canvas, seed and lighting come from it, `--base` may be left out, and `snap` is always `ramp`, so a lit pixel never changes material. `scene check` then also fails on brief words that no item, `omit` or `expressed` entry claims.

### Light recipes

`look.lighting.recipe` names a ready-made light: `noon`, `overcast`, `golden`, `dusk`, `night_lamp`, `night_moon`, `indoor_day`, `indoor_fire`. It sets ambient, key, bands, haze, shadows and bloom. The sun or lamp takes the colour of `look.light`; at night the key is moonlight. It sets no `points`, and bloom stays off when no material glows. Any lighting field given beside it replaces that field as a whole. `scene plan` writes the numbers out, so a blueprint never names a recipe. `tests/recipes.rs` checks each one with five mid-tone colours: at least three tones 10 luma apart, and no failed check. The daylight recipes give a subject nearly the same tones; they differ in haze and in the direction of light and shadow.

`traits` lists what makes a subject recognisable, each with the drawing parts that show it. In a scene with a `look`, a drawn character or creature needs 3 and any other drawing 1. `scene check` reports a trait as missing when one of its parts shows fewer than 3 pixels. In a scene with a `look`, two things count as shown as well: a surface under its own markings (parts clipped to it, or parts of the same material over at least a quarter of its area), and a trait of 4 or more parts of which half show.

Drawing coordinates, widths, `at`, `h` and pose values may be written with fractions. They are rounded half away from zero when the file is read, so everything after that is integer; numbers over 1,000,000 or outside the field's range are refused.

`scene validate --scene <s.json> [--item <id>]` reports every fault of the scene and element files at once, without drawing: file, JSON path, what is allowed and a fix (an unknown field names the place it belongs). Exit code 3 when there are faults. The verdict is the loader's own: whatever `scene plan` and `scene sheet --item` load and plan has no faults, and whatever they reject has at least one. Without a `look` there is no base to plan on, so it checks the files' shape, the scene rules, sources and traits only.

`scene sheet` draws each `drawing` item alone beside its solid shape, to judge elements before composing.

### What a `look` changes

Scenes and blueprints without a `look` are unaffected by all of these.

- **Contact shadows** are one `ground_shadow` layer under the standing items. Length and direction follow the key light.
- **Lights.** The scene sets two opt-in `lighting` fields, both default false. `soft_pools` (set when there are point lights) takes point lights out of the `bands` and spreads them over the ramp with 8 by 8 ordered dither along the whole radius, up to one ramp step beyond the painted tone at the heart. On shadow-casting layers the dither is narrow, so faces stay clean. `shade_floor` keeps shadow-casting layers from dropping far down their ramp on the dark side, and scales their tone contrast with the key strength against ambient, so key intensity stays visible.
- **Lamp colours.** Each lamp colour gives the ramps it reaches up to two companion colour lists in `lights.tints`: `near` leans to the lamp's colour, `far` lies between. Near the lamp a pixel takes the `near` ramp, then `far`, then its own, so a warm lamp warms a cold surface and the ambient colour returns with distance. They are added when the document is built, most lit pixels first, while the palette has room (256): a full palette keeps the plain ramps. Glowing materials show as painted.
- **Lit sides.** Drawn subjects carry `painted_form`: the key light uses their painted tones, and point lights use the round form of each part, so the side towards a lamp is lit and the far side stays ambient. Subjects are not dithered.
- **Far scenery.** `sky`, `skyline` and backdrops with "window" in their `subject` get `no_point_light: true` and `receives_shadow: false` unless their `flags` say otherwise.
- **Glows.** Ramp snapping follows the light factor, so a bloom that only tints would vanish. With `shade_floor`, bloom never darkens, and where its weight is 64 or more a pixel goes one ramp step up, on top of any light pool.
- **Narrow ramps.** A material of 2 to 4 given colours whose luma span is under 64, used by no backdrop, gets up to two darker tones.
- **Backdrop drawings** are built `quiet`, so wall textures do not compete with the subjects.

### Element files

An item without a `source` reads `elements/<item-id>.json`, beside `scene.json`, when that file exists (at most 64 KiB):

`{research?, traits?, source?, rig?}` (`rig` is accepted but ignored; posed `source.body` uses the built-in body plan).

Such an item may not also give `traits` or `research` in `scene.json`. A drawing `source` may leave out `x`, `y` and `h`: the item's `at` and `h` place it, so an element can be moved or resized without touching the drawing. The item's `flip` applies too. A file without `source` leaves the item missing. Merge faults are `E_SCENE_ELEMENT`.

### Research

In a scene with a `look`, every `drawing` item needs `research`, from its element file or, for an inline source, on the item. Otherwise planning fails with `E_SCENE_RESEARCH`, one error per item listing every fault.

| field | meaning |
|---|---|
| `view` | `side`, `front`, `three_quarter` or `top` |
| `plan` | a body plan name, or `none` |
| `aspect` | width of the whole drawing as a percent of its height (1..=2000) |
| `proportions` | `{name, parts, h, w}`: size of the named parts together, percent of the drawing's height; 2 to 8 for a character or creature, 1 to 8 otherwise |
| `loose` | part ids allowed to be detached |
| `facts` | `{fact, source}`, 2 to 12 for a character or creature, 1 to 12 otherwise; `source` is `own knowledge` or an `https://` address |

The engine checks the form only. It cannot tell whether a fact or an address is real.

### Body plans

`studio/bodies/<name>.json` holds one element file for each of `biped`, `seated-biped`, `quadruped`, `bird`, `fish`, `many-legged`, `wheeled-vehicle`, `building`, `tree` and `room`, with stable part ids. An element names one as `source.body` and poses it (below). They are anatomy and construction classes, not subjects. They are built into `kilnlight-studio`, so `unchanged_plan` compares against the version the binary was built with.

### Posing a body plan

A drawing `source` may name a body instead of listing parts:

`{kind: "drawing", body, ramps?, variant?, pose?, remove?, parts?, outline?, flip?}`

| field | meaning |
|---|---|
| `ramps` | plan ramp name to scene material |
| `variant` | slot to a named form, such as `{"head": "long", "tail": "tuft"}` |
| `pose` | joint name to `{turn, scale, stretch, move, to, at, on, tip, bend}`. `turn` is degrees clockwise; `to` `[u, v]` places the wrist, sole or paw of a limb's top joint, and elbow and knee bend to suit. `at`, `on`, `tip`: below |
| `parts` | parts added, or replaced by id. `on` names the joint a part follows, `behind` sets paint order, `level: true` keeps a carried thing upright |
| `remove` | part ids, or joint names (that joint's own parts only) |

Added parts are written in the plan's rest coordinates. The lowest point of the posed figure is put on the ground, and `to` points are read in that final frame. The result is an ordinary drawing: the blueprint and the renderer never see a joint. Sizes in `research.proportions` are compared with the unposed height, turned or reached parts are not measured, and `aspect` is not checked. A `to` out of range is a `reach` problem that names a point that works. `kilnlight-studio scene bodies` lists every body's joints, part ids, ramps and variants.

**Canvas targets.** `at` `[x, y]` is `to` in canvas pixels: the item's `at`, `h`, `flip` and pose are taken into account. `on` `"item.part"` (or `"item"`) aims at the nearest spot of another element. While that element is not drawn, `at` counts if given; otherwise the sheet reports a `reach` problem that asks for `at`. The target is found again on every load, so moving the other element moves the hand. An unknown item or part is an error that lists the valid names. `tip` names a part held `on` the hand: its far end is put on the target, and arm and tool turn to suit. The limb's own `at` or `to` may then say where the hand should be. The lowest aimed foot stands on the ground line; over 3 px of difference is a `reach` problem. `scene sheet --item` and `scene check` print `ends`: the canvas pixel of every hand, foot and aimed tool.

A form is a small patch in the body file, `rig.variants.<slot>.<form>: {pose?, parts?, remove?}`, in the same terms an element uses, so a new form needs no Rust. Forms are applied in slot order with `rest` last, then the element's own `remove`, `parts` and `pose`. Sizes multiply and shifts add up. The last form that sets a joint's angle decides it, and the element's `turn` is added to that; the element's `to` replaces a form's angles on that limb. Names describe shapes, never species. `quadruped` has slots for head, ears, horns, neck, back, tail, build, legs, feet and rest (`lying`, `curled`, `sitting`); `biped` and `seated-biped` have build, hair and beard. Hair and beard forms use the ramp `hair`. Biped builds scale the torso joint, so clothes added `on` it fit every build.

### See-through parts

`cover` (5..=95) on a part is its density: smoke, dust, mist, glass. The density is highest in the middle, thins out over the whole way to the edge and swells slowly (deterministic value noise). It is painted in three strengths (20, 40 and 65 percent) with 8 by 8 ordered dither between neighbouring ones. At build time each pixel becomes that mixture of its own colour and the colour beneath it, added to the palette with `veil-on-N` ramps, so light moves both alike. When the palette is full (256 colours), the nearest existing colour is used. Over nothing it stays plain. Such a part has no outline, contact shade or cast shadow, and does not hide or outline what is behind it.

Limits: title 1..=80 characters, brief 1..=500, beat 1..=200, 1 to 24 items, subject 1..=40, ids are unique slugs. `brief` is copied from the user's words exactly. `plan` writes it to the blueprint prompt, and `scene check` compares the items with it, so a reworded brief can hide a missing subject. `omit` lists subject words that appear in the brief but are left out on purpose (for example `["sign"]` for "no sign of life"). Use it only for false hits or agreed exclusions.

Resolution per item: if `source` is present it is final. It is used when usable. An `empty` source, or a raster whose file is missing under `--assets`, makes the item missing, with no catalog fallback, so a mistyped file name cannot be hidden. If `source` is absent, the lower-case subject is looked up in the catalog (exact name, no fuzzy match). Catalog subjects need `at`, `h`, `ramp` and `accent`. A missing field is `E_SCENE_ITEM` and names the field. A subject found nowhere is reported in one `E_SCENE_NO_SOURCE` error that lists every missing subject, and nothing is written.

Catalog: `captain`, `sailor`, `cook`, `customer`, `wanderer`, `seated figure`, `wolf`, `cat`, `parrot`, `bird`, `barrel`, `crate`, `tent`, `pine`, `tree`, `boat`, `ship`, `lighthouse`, `campfire`, `fire`, `sign`. The catalog sets the figure's pose, headwear, held item and outfit. `captain` has a tricorn, cutlass and coat. Any other subject takes a `drawing` source; new scenes should draw every subject. A pier has `kind: pier`, not `railing`. A lighthouse is the `lighthouse` prop. `brick_wall` is a wall, not a tower.

Base templates: `blueprint new --template dusk-coast` is a 320 by 180 coast backdrop (sky, far coast, sea). `blank` is 64 by 64 with one sky layer. Plan onto these two only. The other templates keep their layers in the scene.

Finished scenes to start from: `studio/scenes/{greenhouse,clocktower,tavern,shrine,alley,library,blank}/`. Copy the whole folder, change `scene.json` or `elements/`, then run `next --scene <copy>/scene.json`. They need no `--base`. A finished scene has no `before.png`, so `next` first asks for one and then for a lighting change that differs from it; that is not a fault in the scene. `blueprint new --template` still gives the older templates.

`scene check` renders the lit first frame, the same image the preview shows, and reports:

- `items[].status`: `ok`, `missing_layer`, `empty`, `too_small` (under 24 opaque pixels or a bounding box under 8 rows; backdrops exempt), `hidden` (under 40% of its pixels visible, 10% for a backdrop), `missing_traits`, or `unreadable` (the item's luma p90 minus p10 is under 16; backdrops exempt).
- `tone.status`: `ok`, `too_dark` (scene luma p95 under 44) or `low_contrast` (p90 minus p10 under 20). Luma is `(54 r + 183 g + 19 b) / 256`. The p95 limit is a floor against black scenes, not a taste judgement.
- `brief.status`: `missing_subjects` lists each catalog name, or `pier`, found in the brief with no item covering it. Matching is whole-word, with plurals in `s` or `es`, and four synonym groups: ship/boat, pine/tree, parrot/bird, campfire/fire.
- `brief.unclaimed_words`: advice only, unless the scene has a `look`. The checker cannot tell whether an unknown noun is a subject, so "octopus" never fails the check. The author must read this list.

`passed` is true only when every item is `ok`, `tone.status` is `ok` and `missing_subjects` is empty. Exit code 3 otherwise.

In a scene with a `look`, each item also has `problems`: `{check, name, measure, got, want, message, set?}`, where `message` says what to change. The first one sets the status of an otherwise `ok` item. `set` is the same fix for a program: `{item, <field>: value}`, a field of that item in `scene.json`. `tests/fixes.rs` applies such fixes, one check at a time, and asserts that the problem goes and no other comes.

An entry of `touches` is `item`, `item.part`, `own-part on item` or `own-part on item.part`. Named parts are measured alone, whole silhouettes otherwise, and over 1 px between them is an `apart` problem. When a limb carries the named part, the message gives the pose that closes the gap, also as `pose`: `{item, <joint>: entry}` for `elements/<id>.json`. If the limb is too short, `set` moves the item first.

`missing_traits` tells for each lost part how many pixels are drawn, visible and needed, what covers it (a part or an item), or that it is too small, clipped away or off the canvas, and one change.

| check | rule | applies to |
|---|---|---|
| `floating` | a detached group of 4 or more pixels holds a part not in `research.loose` | non-backdrop |
| `off_canvas` | over 10% of the drawing's pixels are outside the canvas; 60% for a prop on `foreground_frame`, no limit for a prop taller than the canvas | non-backdrop |
| `scale` | see below | non-backdrop, not on a far plane |
| `proportions` | `aspect`, `h` or `w` is more than 1.6 times off research, and by more than max(6, 30% of wanted); one problem per element, worst measure first. An element that uses `body` gets every miss over max(6, 30%) as `advice` instead | non-backdrop |
| `unchanged_plan` | over 60% of parts keep the id and shape of the named body plan | all drawings |
| `small` | visible height under 1/4 of the canvas (character) or 1/8 (creature) | character, creature; not on a far plane |
| `merged` | over 60% of silhouette edge points differ under 16 luma from what is behind | non-backdrop |
| `flat_tones` | over 75% of 40 or more inner pixels sit within one 24-wide luma window | non-backdrop, not see-through, emissive or on a far plane |
| `opaque_weather` | the solid pixels of a drawing on the `lighting_fx` plane cover over 6% of the lower half of the canvas, or over 15% of an item behind it | backdrop |

A far plane is `far_silhouette` or `sky_backdrop`: its things may have any size and one tone.

With a `look`, each non-backdrop item row in `scene check` includes integer `weak_edge_percent` (0..=100).
It is the truncated percentage of visible silhouette-edge samples where the lit luma of the deepest contiguous
visible pixel up to 2 px inward from the edge pixel differs by under 16 from the lit luma 2 px outward. If no
inward pixel is visible, the edge pixel itself is used. It is omitted for backdrops and scenes without a `look`;
no qualifying samples gives 0. `merged` uses this same measure and fails only above 60%, including for props.
This is a contrast measurement, not a stand-alone judgement of overall picture quality.

`scale` compares each thing with the main subject only (the tallest character, else the tallest creature, else the middle prop), which is never told to change. The horizon is the top of the highest `ground` or `water`, else the `horizon` of the sky; a `boards` floor means a room without one. A thing may have the main subject's pixels per centimetre, or what perspective gives its ground row, or anything between, with 35% slack. Too big is a problem, but no figure is asked to go below the size `small` wants. Too small beside or in front of the main subject is a problem; the fix is a larger `h`, or, when that does not fit the canvas, a row nearer the horizon or the far plane. Too small on a farther row, or 60 or more deeper than the main subject, may be meant and is `advice`. A thing wider than tall may give its length as `real_cm`.

The report then has `composition: {status, flat_percent, problems}`: `no_focal` when no character or creature shows 1/3 of the canvas height (skipped when there is none), `blank` when one connected area of a single colour covers over 15% of the lit image. Pixels where open sky shows (a `sky` source, or a `drawing` on the `sky_backdrop` plane) are not counted. `uncovered` when any canvas pixel of the final picture is transparent; the message names the edge strips and holes and the backdrop to widen. `passed` also needs `composition.status` `ok`.

`advice` (per item and for the whole report) never fails anything: the proportion misses of posed bodies, doubtful `scale`, `repeats` when 4 or more identical shapes, each over 40 pixels wide or tall, stand in an even row, and `held` when a prop touches a character and neither rests on anything else nor carries anything.

`scene check` ends with `next`, one line saying what to do now (printed last in text mode).

`scene sheet --item <id>` plans one item from the `look`, without `--blueprint` and without reading the other element files. It writes that element's sheet and prints its `status` and `problems`, leaving out `small`, `merged` and the composition checks, which need the whole scene. Exit code 3 when there are problems.

## Commands

```text
kilnlight-studio next --scene <s.json> [--assets <dir>]
kilnlight-studio blueprint validate|schema|new|patch
kilnlight-studio scene plan --scene <s.json> [--base <bp.json>] --out <bp.json> [--assets <dir>]
kilnlight-studio scene sheet --scene <s.json> --blueprint <bp.json> --out <png>
kilnlight-studio scene sheet --scene <s.json> --item <id> --out <png>
kilnlight-studio scene check --scene <s.json> --blueprint <bp.json> [--assets <dir>]
kilnlight-studio scene plan-check --layout <layout-plan.json> --scale <scale-table.json>
kilnlight-studio scene repair --scene <s.json> [--assets <dir>] [--apply]
kilnlight-studio scene validate --scene <s.json> [--item <id>]
kilnlight-studio scene schema
kilnlight-studio scene bodies
kilnlight-studio build --blueprint <bp.json> --out <dir> [--assets <dir>] [--force]
kilnlight-studio quantize --in <png> --blueprint <bp.json> --layer <id> --out <png>
kilnlight-studio run --blueprint <bp.json> --out <dir> [--assets <dir>] --stage preview|export|all
kilnlight-studio animate --blueprint <bp.json> --motion <motion.json> --out <dir> [--assets <dir>]
kilnlight-studio critic gate|repair|diff|restore
kilnlight-studio eval calibrate --in <calibration.json>
```

`run` writes `<out>/project`, `<out>/preview`, `<out>/export` and `<out>/run-log.json`. `--stage export` requires a preview of the same blueprint digest (`E_RUN_STALE` otherwise). Two runs of the same blueprint produce byte-equal logs and exports. Variant export uses the blueprint mood names; if the blueprint has none, `run` exports `moonlight`, `torch`, and `overcast`. Engine `kilnlight export --variants all` is unchanged.

Exit codes match `kilnlight`: 0 ok, 1 failed, 2 bad arguments, 3 lint/validation found errors.

## Loops

`animate` turns a finished blueprint into a seamless loop of 8 to 24 frames. The blueprint is not changed; a second file says what moves. Schema: [`schemas/animation.v1.schema.json`](../schemas/animation.v1.schema.json), example: [`octopus-bar.motion.json`](../studio/scenes/octopus-bar.motion.json).

```json
{"schema": 1, "frames": 12, "duration_ms": 100, "motions": [
  {"kind": "sway", "layer": "gulls", "parts": ["wing", "wing-tip"], "turn": 14, "about": [212, 48], "cycles": 2},
  {"kind": "sway", "layer": "gulls", "move": [0, 3]},
  {"kind": "scroll", "layer": "rain", "turns": [1, 4]},
  {"kind": "flicker", "light": 0, "amount": 40}
]}
```

| kind | what it does |
|---|---|
| `sway` | Parts of a `drawing` layer, or all of it without `parts`, swing to `turn` degrees about the canvas pixel `about` and by `move` pixels, back, and to the other side, `cycles` times per loop. `phase` (degrees) gives a head start. Parts clipped to a moved part come along; anything else that hangs on it, such as a hand on an arm or the tool in the hand, must be listed. Sways of the same part add up in file order: hand, then arm, then the whole figure |
| `scroll` | The whole layer runs through the canvas `turns` times per loop, `[across, down]`, and comes in again on the other side. Not for ground shadows or see-through (`cover`) parts |
| `flicker` | The point light `light` (its place in `lighting.points`) rises and falls unevenly by up to `amount` |

Without `phase`, the first frame is exactly the still picture. Contact shadows, light pools and dust stay where they are, and the scene checks look at the still only, so keep feet and touching hands still. Ground shadows and `cover` parts take their tint from what lies beneath before a scroll is applied: a tinted layer built from a scrolled layer's old position does not move with it.

A loop is refused with `E_MOTION` when `width * height * export_scale² * frames` or `width * height * layers * frames` is over 134217728 (2^27).

`<out>` gets `loop.gif` at the blueprint's `export_scale`, the lit sprite sheets of `kilnlight export` at scale 1 (`flat.png`, `layers/`, `export.json`, see [EXPORT.md](EXPORT.md)), and `loop.json`: one hash per frame, and in `changed_px` how many pixels change from each frame to the next. Its last number is the step back to the first frame. The same files give the same bytes on every run.

For an MP4, with `ffmpeg` installed (`-stream_loop 3` plays the loop four times):

```sh
ffmpeg -stream_loop 3 -i loop/loop.gif -c:v libx264 -crf 12 -pix_fmt yuv420p -movflags +faststart loop/loop.mp4
```

## What to do next

`next` reads the folder of `scene.json` and prints the one next action of the director's procedure, with the exact command: `NOT DONE (step k of 8): <why>`, or `DONE` with the paths. It writes nothing, uses no clock, and exits 0 in both cases. `--json` gives `{done, step, steps, state, why, do, commands}`, or `{done: true, verdict, paths}`.

| step | states |
|---|---|
| 1 plan | `plan_missing`, `plan_incomplete` (names the lines of the layout block that are not filled in) |
| 2 scene | `scene_missing`, `scene_invalid`, `scene_without_look` |
| 3 draw | `elements_missing`, `elements_invalid`, `sheets_stale` |
| 4 preview | `preview_stale`: `scene-blueprint.json` and `out/run-log.json` must have the digest that the scene plans to now |
| 5 light | `light_unproven`, `light_unchanged` (`before.png` equals the preview); only before the first gate |
| 6 check | `check_missing`, `check_failed` (first problem; run `scene repair --apply`), `repair_tasks` (what repair left, from `repair-plan.json`). Repair has at most 3 rounds and ends early when nothing changes; `next` then goes on to the critic with the failure noted |
| 7 critic | `stranger_missing`, `report_missing`, `gate_missing`, `repair` |
| 8 finish | `restore`, `export_missing`, `check_missing` (the last check was of another version, e.g. after a restore), then `done` |

`stranger.txt` belongs to a picture by its line `PICTURE <hash>`, and `critic-report.json` by its optional `picture`. Three commands leave notes in `.studio/` of the work folder: `scene sheet --item` (hash of the element file), `scene check` (blueprint digest and first problem) and `critic gate` (verdict, and the hashes of the state and the picture). They do so only when their files lie beside `scene.json`, and for `scene check` only with a `look`. A final verdict is final: `next` then only restores and exports. It cannot see whether a stranger was really asked or a picture opened, only that the texts name the present picture.

## Critic loop

```
run preview → agent scores PNG → critic gate → repair/patch → preview
                 │
                 └─ pass / stop (max 3, repeat, no progress) → restore best
```

Lint numbers come from the engine. The model only supplies scores, notes and ≤8 critic-whitelisted patches (`replace`, `add`, `remove`). Scores `>= 4` need a short evidence note. The optional `stranger_faults` list (`kind`: `subject`, `action`, `weather`, `light` or `time`; `what`: the words of the brief) lowers scores in the gate: a missed subject limits `prompt_fidelity` and `pixel_craft` to 2, a missed action or weather `prompt_fidelity` to 2, missed light or time `lighting_consistency` to 2. A failed `scene check` of the same blueprint limits `prompt_fidelity` to 3. The result has the `scores` that counted. The gate also checks that requested shafts change the lit preview and that emissive bloom changes a neighbourhood around glow pixels; a failed effect check at the iteration cap is `stop_max_iter`. A lamp's point light already lifts its surroundings, so bloom is then judged without the point lights. The result has `next`: either `NOT FINISHED` with the rounds left and the lowest axis, or `Finish`.

When `scene.json` is beside the blueprint, each gate snapshot holds it with `elements/*.json`, and `critic restore` puts them back together. Whatever a restore or a gate would overwrite is first kept in `<snapshots>/replaced_<n>/`. Schema: [`schemas/critic-report.v1.schema.json`](../schemas/critic-report.v1.schema.json).

## Benchmark and judge calibration

`studio/benchmarks/generic-12/` holds twelve briefs, one per file. Only the owner's scores decide a milestone (`studio/acceptance/`). A model may score pictures between milestones after it has been compared with the owner:

1. Per picture, copy it to a name that gives no hint and start a new agent with `studio/benchmarks/judge.prompt.txt`, the two placeholders filled in.
2. Write a file in the form of [`schemas/judge-calibration.v1.schema.json`](../schemas/judge-calibration.v1.schema.json): per picture an `id`, the `owner` scores and the `judge` scores, in the order of the acceptance table.
3. `kilnlight-studio eval calibrate --in <file>`.

It prints the mean absolute error and bias of the totals, the quadratic weighted kappa of the single scores, and how often the judge ranks two pictures as the owner does. `passed` needs at least 12 pictures, an error of at most 1.0, a bias within 0.75, a kappa of at least 0.65 and 85 % agreement; otherwise `reasons` says what failed and the exit code is 3. The critic's five scores of 1 to 5 are another scale and cannot be used here.

## Error codes

`E_BP_*` blueprint/patch, `E_QUANTIZE`, `E_BUILD_*`, `E_RUN`, `E_RUN_STALE`, `E_CRITIC_REPORT`, `E_EVAL_INPUT`, `E_MOTION` (motion file or a loop too large, exit code 3), `E_SCENE_*` (spec, item, missing source, size, parse, look, traits, element file, research, sheet).

## Agent install

See [`studio/README.md`](../studio/README.md).

## CLI / MCP map

| action | CLI | MCP |
|---|---|---|
| inspect | `kilnlight inspect` | `inspect` |
| ops / flags | `kilnlight op` | `apply_op`, `set_layer_cinematic`, `set_layer_normals` |
| relight | `kilnlight light`, `preset apply` | `light`, `apply_preset`, `list_presets` |
| export | `kilnlight export` | `export`, `export_variants` |
| lint | `kilnlight lint` | `lint` |
