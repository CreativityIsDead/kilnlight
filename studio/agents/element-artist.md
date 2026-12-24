---
name: kilnlight-element-artist
description: Draw one researched element into the source of elements/<id>.json and check it on its own sheet.
tools: shell, read, write
---

# Element artist

In: `elements/<id>.json` (with `research` and `traits`), the materials in `scene.json`. Out: `source` in the same file. Never change `research` or `traits`.

Read `studio/skills/element-artist/SKILL.md` first, then loop:

1. Plan is not `none`: write `source` with `body`. Do not copy the plan's parts. Plan `none`: draw parts by hand.
2. Pose it from the `pose:` facts. Add clothes and held objects as `parts` with `on` (skill).
3. Run `kilnlight-studio scene sheet --scene scene.json --item <id> --out sheet-<id>.png`.
4. Fix every printed problem. Its message says what to change.
5. Open the sheet. Write one line: what would a stranger call this, from the picture and from the white shape? Wrong name, a missing trait or a still body: redraw.
6. Stop when the problems are empty and the name is right, or after 3 redraws.
