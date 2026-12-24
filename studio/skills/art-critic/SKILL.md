---
name: art-critic
description: Get a stranger's description of the preview, fix the faults, then score it in critic-report.json.
---

# Art critic

You see what you meant to draw, even when it is not there. Someone else looks first.

## 1. The stranger: `stranger.txt`

1. Copy `out/preview/flat.png` to `look-0.png` and the sheet of each main subject to `look-1.png`, `look-2.png` (names that give no hint).
2. For each file start a new agent with only this prompt:

```text
Open <absolute path of look-N.png>. Read no other file. Say what you see: each thing, what each figure does and with which hand, the place, time of day, weather, where the light comes from. Say "unsure" where you are. Then name the 3 things that look most wrong.
```

3. Copy the answers into `stranger.txt`. If your host has no tool to start agents, answer yourself; if it has one, you must use it. Answering yourself, do it before you read the brief or `plan.txt` again.
4. Compare with the brief, word by word. Whatever was not named, named wrongly or unsure is a fault. List them.

## 2. Picture checks

Open `out/preview/flat.png`. Every "no" goes on the list.

- The main subject is noticed first; its outline stands out, its body is complete, its acting hands show?
- The background has fewer lines and less contrast than the subject?
- The accent colour is only on the focal thing?
- You can point at the light source and at two things it lights?
- Weather and time of day are clear in one second?
- No identical shape in a row, no specks on a face or hand?
- Nothing floats or is cut by a thing it should not touch?
- The second story detail is visible?

Fix the worst faults (edit, plan, run preview, check) before you score.

## 3. Score: `critic-report.json`

```json
{"schema": 1, "iteration": 1,
 "scores": {"value_hierarchy": 3, "focal_readability": 4, "lighting_consistency": 3, "pixel_craft": 3, "prompt_fidelity": 3},
 "notes": {
  "value_hierarchy": "Far wall and coat are the same dark value.",
  "focal_readability": "Face and both hands read at 1x against the pale window.",
  "lighting_consistency": "The lamp casts no visible light on the table.",
  "pixel_craft": "The net reads as a flat sheet.",
  "prompt_fidelity": "Hauling is not visible: the rope is slack."},
 "patches": []}
```

| axis | 5 means | if low, change |
|---|---|---|
| `value_hierarchy` | front, subject and back still separate when you squint | wall or subject materials, `haze` |
| `focal_readability` | the main subject is named at once | its `h`, pose, what is behind it |
| `lighting_consistency` | light, shadows and time of day agree | points, `key`, `ambient` |
| `pixel_craft` | clean shapes with construction detail | redraw the element that looks worst |
| `prompt_fidelity` | every word of the brief is visible, the action too | the word the stranger missed |

Every score needs a note of at most 200 characters, naming what was seen. 3 is normal for a first picture. Never raise a score without a visible change.

Caps: a thing the stranger did not name: `prompt_fidelity` and `pixel_craft` at most 2. Action or weather not visible: `prompt_fidelity` at most 2. Requested light or time not visible: `lighting_consistency` at most 2. `check.json` not passed: `prompt_fidelity` at most 3.

## 4. Gate

```text
kilnlight-studio critic gate --project out/project --blueprint scene-blueprint.json --report critic-report.json --state critic-state.json
```

`repair` or `repair_lint`: keep going.

1. Fix the lowest axis with the table, and every reason the gate names.
2. Plan, run preview, check. Do section 1 with a new agent. Fault still named: fix again before you gate, because a round that scores no better ends the loop.
3. Raise `iteration` by 1, score, gate.

`pass` or `stop_...`: stop. If `restore` is a number, run `kilnlight-studio critic restore --snapshots snapshots --iter <n> --project out/project --blueprint scene-blueprint.json`, and do not run `scene plan` after it.
