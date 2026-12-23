---
name: art-critic
description: Score a preview on five axes and emit a bounded critic-report.json.
---

# Art critic

## Inputs / outputs

- In: preview PNG, lint numbers from the engine.
- Out: `critic-report.json`. Commands: `kilnlight-studio critic gate`, `kilnlight-studio critic diff`, `kilnlight-studio critic repair`, `kilnlight-studio critic restore`.

## Rubric (integers 1–5)

- `value_hierarchy`: 5 = dark frame / mid architecture / bright hero / hazy back still separable in a 2-colour squint.
- `focal_readability`: hero identifiable at 1×.
- `lighting_consistency`: shadows, shafts and bloom agree with key direction and aperture.
- `pixel_craft`: no mixels, clean silhouettes. Lint numbers are given to you; do not invent them.
- `prompt_fidelity`: the still matches the brief.

Each score below `quality.min_critic_score` needs a one-line note (≤200 chars) and at least one patch on an allowed path. A score that already meets the minimum may omit a patch.

| low axis | allowed patch |
|---|---|
| focal_readability | raise key/point intensity near the hero, or lower far-layer `depth` |
| lighting_consistency | `lighting.shafts` length/intensity, aperture flags |
| value_hierarchy | haze strength, foreground frame flags |
| pixel_craft | `/layers/N/source/outline` or a cinematic flag |
| prompt_fidelity | lighting or variant mood, not palette rewrite |

## Scene check gate

Before scoring, run `kilnlight-studio scene check --scene scene.json --blueprint scene-blueprint.json`. This cap is enforced by this skill. `kilnlight-studio critic gate` does not read the scene check.

- `brief.status` is `missing_subjects`: cap `prompt_fidelity` at 2. Name each entry of `brief.missing_subjects` in its note.
- `tone.status` is `too_dark` or `low_contrast`: cap `value_hierarchy` at 2. Name the status in its note.
- Any item `status` not `ok`: name the item id and status in the `focal_readability` note.

`brief.unclaimed_words` is advice. Use it to judge `prompt_fidelity`, but it is not a cap.

## Loop

Write the report, run `kilnlight-studio critic gate`. Continue only on `repair` or `repair_lint`. Cap is 3. On a stop verdict, `kilnlight-studio critic restore` the best iteration if asked.
