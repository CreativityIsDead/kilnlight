# Kilnlight studio

Deterministic scene blueprints, generators, quantizer, runner and critic gate. The markdown agent lives here; pixels stay in Rust.

## Generic scenes

A scene starts with `scene.json`: `look` supplies its canvas, palette and lighting, while each item can carry a
`drawing` source or load `elements/<id>.json`. Drawings in look scenes include `research`, which lets `scene check`
report geometry and picture checks. Its per-item `weak_edge_percent` metric is detailed in
[docs/STUDIO.md](../docs/STUDIO.md).

## Install

```sh
cargo build --release -p kilnlight-studio -p kilnlight-cli
```

Binaries: `target/release/kilnlight-studio` and `target/release/kilnlight`.

## Drop the agent into a host

Copy or point the host at:

- `studio/agents/creative-director.md` (start here), `researcher.md`, `element-artist.md`
- `studio/skills/*/SKILL.md`
- `studio/bodies/*.json`: body plans the artists start from

Copilot, Claude Code and Cursor all read those markdown files. A host does not discover `studio/agents/` by itself, so give it the director's path with the brief. The director starts the researcher and element artists when the host can spawn agents, and otherwise follows their files itself, one element at a time.

The agents may only shell out to `kilnlight-studio` / `kilnlight` (or call `kilnlight-mcp`) and write their work files: plan notes, `scene.json`, `elements/<id>.json`, blueprint, patch and critic report. The researcher may search the web for facts about a subject, sending only the subject.

Drawing quality follows the model that hosts the agent. In our trials a mid-size model drew clear figures and creatures; the smallest one kept the scene readable but drew people poorly.

## Measuring a picture (optional, needs Node)

```sh
node studio/tools/pixelcore/look.mjs --calm --no-fail out/preview/flat.png
```

Prints how much of the picture is specks, dither, flat areas, dark, middle and light values. The limits are general ones, so read the numbers after looking at the picture, as a hint where to look. Nothing in the build, the checks or the gate needs this tool. It is third-party code, see [THIRD_PARTY_NOTICES.md](../THIRD_PARTY_NOTICES.md).

## Three-minute walkthrough

```sh
kilnlight-studio blueprint new --template greenhouse --seed 1701 --prompt "sunlit Victorian greenhouse" --out /tmp/scene-blueprint.json
kilnlight-studio blueprint validate --in /tmp/scene-blueprint.json
kilnlight-studio run --blueprint /tmp/scene-blueprint.json --assets studio/assets --out /tmp/greenhouse-run --stage all
```

Open `/tmp/greenhouse-run/preview/flat.png` and `/tmp/greenhouse-run/export/variants/variant-grid.png`.

Full command reference: [docs/STUDIO.md](../docs/STUDIO.md).
