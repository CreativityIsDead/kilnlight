---
name: art-critic
description: Look at the preview as a stranger, fix the worst fault, then score it in critic-report.json.
---

# Art critic

## 1. Look before scoring: `stranger.txt`

Open `out/preview/flat.png`. Write, without using the brief's words:

1. What a stranger would see: each thing, and what each figure is doing.
2. The worst fault.

Then compare with the brief. A thing named wrongly, a lost action, a floating or merged thing, or a missing time or weather is a fault. Fix the worst one (edit `scene.json` or `elements/<id>.json`, plan, run preview, check). Do this before you score.

## 2. Score: `critic-report.json`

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

| axis | 5 means |
|---|---|
| `value_hierarchy` | front, subject and back still separate when you squint |
| `focal_readability` | the main subject is named at once |
| `lighting_consistency` | light, shadows and time of day agree |
| `pixel_craft` | clean shapes with construction detail |
| `prompt_fidelity` | every word of the brief is visible, the action too |

Every score needs a note of at most 200 characters, naming what you saw. 3 is normal for a first picture.

Caps: a thing a stranger would not name: `prompt_fidelity` and `pixel_craft` at most 2. Action not visible: `prompt_fidelity` at most 2. Requested light or time not visible: `lighting_consistency` at most 2. `check.json` not passed: `prompt_fidelity` at most 3.

## 3. Gate

```text
kilnlight-studio critic gate --project out/project --blueprint scene-blueprint.json --report critic-report.json --state critic-state.json
```

`repair` or `repair_lint`: fix, run preview, raise `iteration` by 1, gate again. Any other verdict: stop. If it names an earlier best, run `kilnlight-studio critic restore --snapshots snapshots --iter <n> --project out/project --blueprint scene-blueprint.json`.
