# Copilot instructions — Kilnlight

The canonical rules are in `AGENTS.md` at the repo root. Read it, then `planning/STATUS.md`.

Non-negotiables (summary):

1. **Clean room.** Never copy or closely paraphrase code, docs, examples, images or API names from any reference
   project. Log any consultation in `planning/clean-room/REFERENCE-LOG.md`. The one exception is Pixelcore, under the
   conditions in `AGENTS.md` and `THIRD_PARTY_NOTICES.md`.
2. **Plan first.** Non-trivial work needs a plan in `planning/plans/` with exact files and code; do not build an
   unapproved plan.
3. **Core is pure and deterministic**: no DOM, no global state, no `Math.random`/`Date.now()` in core logic.
4. **Documents are data; changes are typed operations.** Validate only at trust boundaries.
5. **Test only what you changed** unless a full run is requested.
6. **Update `planning/STATUS.md`** after every task; record hard-to-reverse choices as ADRs.

Path-scoped rules are in `.github/instructions/`. Skills are in `.github/skills/`.
