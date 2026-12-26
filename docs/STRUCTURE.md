# Repository structure

```
kilnlight/
├─ AGENTS.md                      canonical agent instructions
├─ CLAUDE.md  GEMINI.md           pointers
├─ LICENSE                        MIT, owner's copyright
├─ README.md
├─ .github/
│  ├─ copilot-instructions.md     Copilot pointer
│  ├─ instructions/               path-scoped Copilot rules
│  └─ skills/<name>/SKILL.md      skills (mirror of .claude/skills)
├─ .claude/skills/<name>/SKILL.md skills for Claude Code
├─ .cursor/rules/*.mdc            Cursor rules
├─ planning/
│  ├─ 00-product-brief.md  01-initial-plan.md  02-gap-map.md  03-open-questions.md
│  ├─ STATUS.md                   live state; update after every task
│  ├─ implementation-plan/        full plans: core (README), io/ (M2), aseprite/ (M3), lighting/ (M4; implemented),
│  │                              export/ (M5; implemented, owner verification pending), art-generation/ (M6a; done)
│  ├─ plans/NNNN-slug/            roadmap plans per milestone (README + one file per step)
│  ├─ decisions/NNNN-*.md         ADRs
│  ├─ clean-room/                 POLICY, REFERENCE-LOG, THIRD-PARTY
│  └─ templates/                  plan.md, adr.md
├─ docs/                          ARCHITECTURE, STRUCTURE, GLOSSARY
├─ Cargo.toml                     workspace root (ADR 0003)
├─ crates/<layer>/{src,tests}     kilnlight-core, -io, -light, … (created per milestone)
├─ crates/studio/                 kilnlight-studio: blueprint, generators, quantizer, run, critic
├─ crates/web/                    WASM viewer session and JavaScript bindings (M9)
├─ studio/                        agent, skills, blueprint fixtures, benchmarks
├─ studio/tools/pixelcore/        vendored picture measurements (optional, Node; ADR 0014); do not edit
├─ web/                           static browser viewer page (M9)
├─ schemas/                       generated JSON Schemas (document, op, export, blueprint, critic, animation); do not hand-edit
├─ scripts/art/                   stdlib Python fixture generator, offline tooling only
└─ scripts/web/build.sh           builds the viewer WASM bundle (M9)
```

Crates: `crates/core` (M1, includes `ops` and pure composition, done), `crates/io` (M2, M3, and export implementation
done; external-tool verification for M5 remains open),
`crates/light` (M4, implemented in `planning/implementation-plan/lighting/`), `crates/cli` (M6, done: library commands
and `kilnlight` binary in `src/lib.rs` and `src/main.rs`, integration tests in `tests/cli.rs`), `crates/lint`
(M7, plus `schemas/lint.v1.schema.json`), `crates/mcp` (M8), `crates/web` with the static page `web/` and
`scripts/web/build.sh` (M9); `crates/studio` and `studio/` (M04, plan 0017); see `planning/implementation-plan/{cli,lint,mcp,viewer}/`.
Dependencies point down only (`docs/ARCHITECTURE.md`).

Skills are duplicated under `.claude/skills` and `.github/skills`; keep them identical
(`/update-status` and `/session-handoff` remind you; a CI check can enforce it later).
