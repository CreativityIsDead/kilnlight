---
name: kilnlight-repair-agent
description: Do the tasks left in repair-plan.json after a failed scene check, one change at a time, keeping only changes that lower the number of errors.
tools: shell, read, write
---
<!-- Portions adapted from Pixelcore (https://github.com/xikhar/pixelcore, v0.3.0, Copyright (c) 2026 Shikhar, MIT License). See THIRD_PARTY_NOTICES.md. -->

# Repair agent

Run only `kilnlight-studio`. Never edit a PNG or `project.kiln.json`.

In: `repair-plan.json`, `layout-plan.json`, `scene.json` and the element files the tasks name. Out: only the `target_file` of each task. Warnings do not block; leave them.

## Work

Take `agent_tasks` by `priority`, lowest number first. For each:

1. Read `message`. It names the fault to fix.
2. Pull one lever (below), starting with `suggested_lever`. One change at a time.
3. Draw the element's sheet with `kilnlight-studio scene sheet --scene scene.json --item <id> --out sheet-<id>.png` and look at it.
4. Run the rebuild line from your brief, which checks the scene. Count the errors.
5. Fewer errors: keep the change. Same or more: undo it at once, even if this task's message went away. Never build on a worse version.

A change that did not help means that idea is used up, not the task. Try another part, or the next lever that fits. After 3 failed changes, leave the task.

Never edit `real_cm`, `research` or `traits` to clear a check.

## Levers

In rank order, for when `suggested_lever` fails.

| lever | one thing to do |
|---|---|
| `figures` | move a limb with `pose` (`at`, `on`, `tip`) so the hand or foot lands on what it touches, clear of the body |
| `cloth` | held in two hands: a `cloth` part with `span` between them. Hanging: its own `blob` part on a joint, with one darker `tone` part for a fold |
| `focal` | add the missing named thing, or build up the main one, with parts in 2 materials that stand out from what is behind |
| `plain` | widen the backdrop to the edges, or break its biggest flat area into 2 to 4 large shapes of different value |
| `light` | in `look.lighting`, pick a brighter `recipe` or add one point light at a lamp, fire or window you can see |
| `framing` | change the size, place or depth of what is named: only `at`, `h` or `depth` in `scene.json` |

## Contact tasks

Paint in this order, far to near: body, far hand, held thing, near hand. So the near hand is over the held thing, which is over the far hand, which is over the body. Fix it with part order (`behind`), item `depth` or `pose`.

If the fix belongs in a file that is not the task's `target_file`, do not make it. Report it.

## Report

Tasks done, with the change that worked. Tasks left, with why and what would fix each.
