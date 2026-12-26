# AGENTS.md — Kilnlight

Canonical instructions for every AI coding agent working in this repo (Claude Code, GitHub Copilot, Cursor,
Gemini, Codex, others). Tool-specific files (`CLAUDE.md`, `GEMINI.md`, `.github/copilot-instructions.md`,
`.cursor/rules/`) are thin pointers to this file. **Edit this file, not the pointers.**

## What this project is

Kilnlight is an **asset-first pixel-art studio**: bring your own sprites, tilesets and palettes; light them
non-destructively; animate; export editable layers and game-ready assets. It is designed so people *and* AI
agents can drive it through the same typed operations.

Read first, in order: `planning/00-product-brief.md` → `planning/STATUS.md` → `docs/ARCHITECTURE.md`.

## Hard rule: clean room (read before touching anything)

This project is an independent work under its own MIT licence and copyright. Reference projects are studied **for problem
analysis only**, with one exception.

**Exception: Pixelcore** (https://github.com/xikhar/pixelcore, MIT). Its code and text may be ported or adapted (ADR 0014) when:
the file carries the attribution header, `THIRD_PARTY_NOTICES.md` lists it, and `planning/clean-room/REFERENCE-LOG.md` has a row
**before** the source is opened. Its name and branding are not used for our features. Rules 1 to 3 below apply to every other
reference project.

1. Never copy, paraphrase closely, translate or port code, prose, docs, examples, images, shader text, names of
   internal APIs or distinctive branding from any reference project.
2. Reference material may inform *what problem exists*, never *how it is solved here*. Write requirements and
   designs from our own product brief.
3. Do not open a reference repo's source while writing code for the same feature. If you consulted a reference,
   add a row to `planning/clean-room/REFERENCE-LOG.md` first (what, why, what we decided independently).
4. Third-party code or assets (even permissively licensed) go through `planning/clean-room/THIRD-PARTY.md`
   with licence and required notices. Prefer dependencies over vendored copies.
5. If unsure whether something is too close: stop, rewrite from the requirement, and note it in the log.

Full policy: `planning/clean-room/POLICY.md`. Skill: `/clean-room-check`.

## How to work here

- **Plan before code.** Non-trivial work starts as a plan in `planning/plans/NNNN-<slug>.md` (template in
  `planning/templates/plan.md`). Plans name exact files and code. Do not implement an unapproved plan.
- **Record decisions.** Any choice that is hard to reverse → ADR in `planning/decisions/` (template provided).
- **Keep state current.** After each task update `planning/STATUS.md` (what is done, in progress, blocked, next).
  Another agent must be able to resume from `STATUS.md` alone.
- **Planning has its own Git repository.** Use `git -C planning` to inspect planning changes; root-repository Git
  status and diffs do not include them. Keep changing milestone state in `planning/STATUS.md`, not in this file.
- **Small, verifiable steps.** One task = one reviewable change with a test or a measurable check.
- **Run only tests for code you changed** unless asked for a full run (the owner's standing preference).
- **Testing and art generation run on Claude Haiku 5.5 at medium effort** (owner's standing preference). This covers
  test, end-to-end and art-generation agents, live acceptance runs and every subagent those runs start.
- **Ask when ambiguous** about product scope; do not invent features outside the brief's v1 scope.

## Architecture rules (summary; details in `docs/ARCHITECTURE.md`)

- Core is a **pure, headless library**: no DOM, no global state, deterministic (seeded RNG, no `Math.random`,
  no `Date.now()` in core logic). Same input → same bytes.
- **Documents are data.** Project state is a versioned, schema-validated document (`docs/ARCHITECTURE.md` §Document).
  Every mutation is a typed **operation** (the same operations power UI, CLI, tests and agents).
- Layers: `core` (pixels, palette, document, ops) → `light` (non-destructive lighting) → `io` (import/export)
  → `cli` / `app` / `mcp`. Dependencies point downward only.
- Validate at trust boundaries (files, CLI args, MCP calls). Inside core, trust types.
- Prefer platform/stdlib; every new dependency needs an ADR line justifying it.

## Code conventions

- Language/tooling: see `planning/decisions/0002-tech-stack.md` (status shown there). Until accepted, do not
  scaffold build tooling.
- Small modules, explicit exports, no barrel that re-exports everything.
- Errors: typed error values with stable codes; never swallow errors; messages say what to do next.
- Comments only where intent is non-obvious. Public functions have a doc comment with a runnable example.
- Tests live in `crates/<crate>/tests/` (one file per module); pure-function tests first, golden-image tests for rendering.
- Git: small commits, imperative subject. Include the Copilot trailer when Copilot authored the commit.

## Repo map

```
AGENTS.md  CLAUDE.md  GEMINI.md          agent instructions (this file is canonical)
.github/copilot-instructions.md          Copilot pointer
.github/instructions/*.instructions.md   Copilot path-scoped rules
.github/skills/ , .claude/skills/        skills (same content; keep in sync)
.cursor/rules/*.mdc                      Cursor rules
planning/                                brief, status, plans, decisions, clean-room records
docs/                                    architecture, structure, glossary
Cargo.toml  crates/  schemas/           Rust workspace, one crate per layer; generated JSON Schemas
studio/                                  Creative Director agent, skills, blueprint fixtures
```

## Definition of done

Plan approved → code + tests → relevant checks pass → docs/ADR updated → `STATUS.md` updated →
clean-room log updated if any reference was consulted.
