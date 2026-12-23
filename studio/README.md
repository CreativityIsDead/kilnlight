# Kilnlight studio

Deterministic scene blueprints, generators, quantizer, runner and critic gate. The markdown agent lives here; pixels stay in Rust.

## Install

```sh
cargo build --release -p kilnlight-studio -p kilnlight-cli
```

Binaries: `target/release/kilnlight-studio` and `target/release/kilnlight`.

## Drop the agent into a host

Copy or point the host at:

- `studio/agents/creative-director.md`
- `studio/skills/*/SKILL.md`

Copilot, Claude Code and Cursor all read those markdown files. The agent may only shell out to `kilnlight-studio` / `kilnlight` (or call `kilnlight-mcp`) and may write only the scene spec, base blueprint, blueprint, patch and critic report.

## Three-minute walkthrough

```sh
kilnlight-studio blueprint new --template greenhouse --seed 1701 --prompt "sunlit Victorian greenhouse" --out /tmp/scene-blueprint.json
kilnlight-studio blueprint validate --in /tmp/scene-blueprint.json
kilnlight-studio run --blueprint /tmp/scene-blueprint.json --assets studio/assets --out /tmp/greenhouse-run --stage all
```

Open `/tmp/greenhouse-run/preview/flat.png` and `/tmp/greenhouse-run/export/variants/variant-grid.png`.

Full command reference: [docs/STUDIO.md](../docs/STUDIO.md).
