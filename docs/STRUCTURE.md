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
│  ├─ implementation-plan/        full, compile-verified plans: core (README), io/ (milestone 2) and aseprite/ (milestone 3)
│  ├─ plans/NNNN-slug/            roadmap plans per milestone (README + one file per step)
│  ├─ decisions/NNNN-*.md         ADRs
│  ├─ clean-room/                 POLICY, REFERENCE-LOG, THIRD-PARTY
│  └─ templates/                  plan.md, adr.md
├─ docs/                          ARCHITECTURE, STRUCTURE, GLOSSARY
├─ Cargo.toml                     workspace root (ADR 0003)
├─ crates/<layer>/{src,tests}     kilnlight-core, -io, -light, … (created per milestone)
└─ schemas/                       generated JSON Schemas (document, op); do not hand-edit
```

Crates (create only when a milestone needs them): `crates/core` (M1, includes `ops`, done), `crates/io` (M2 and M3 done; M5 adds to it),
`crates/light` (M4), later `lint`, `cli`, `mcp`. Dependencies point down only (`docs/ARCHITECTURE.md`).

Skills are duplicated under `.claude/skills` and `.github/skills`; keep them identical
(`/update-status` and `/session-handoff` remind you; a CI check can enforce it later).
