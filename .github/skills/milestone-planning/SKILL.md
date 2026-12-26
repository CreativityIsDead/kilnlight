---
name: milestone-planning
description: >
  Plan a concise roadmap of the next few Kilnlight implementation milestones.
  Use when the owner wants milestone options, a multi-milestone overview, future
  build order, or scope boundaries before detailed implementation planning.
argument-hint: "[milestones or time horizon]"
---

# Plan Kilnlight milestones

Produce milestones only. Do not write exact implementation code, modify source files,
or mark a milestone accepted.

## Read

Read `planning/STATUS.md`, `planning/00-product-brief.md`,
`planning/plans/README.md`, `docs/ARCHITECTURE.md`, and relevant open ADRs.
Do not consult reference-project source or paraphrase its design. Add a
`planning/clean-room/REFERENCE-LOG.md` row before any reference is consulted.
Only Pixelcore is excepted, under the conditions in `AGENTS.md` and `THIRD_PARTY_NOTICES.md`.

## Complexity routing

- Use Sonnet 5.5 for a straightforward roadmap, dependency list, or small milestone set.
- Use Opus 5.5 for ambiguous scope, architectural tradeoffs, or cross-milestone consequences.
- If a preferred model is unavailable, stop, name the missing role, and ask the owner to approve a
  specific fallback before running it. Never report a role as run when it was not.
Pass these rules to the planning subagent: do not edit source files or mark milestones accepted,
do not consult reference-project source, add `planning/clean-room/REFERENCE-LOG.md` before consulting
a reference, and route third-party material through `planning/clean-room/THIRD-PARTY.md`.

## Output

Present:

1. The next milestone sequence.
2. For each milestone: goal, dependencies, scope, exit criteria, likely files, and main risks.
3. What is intentionally excluded.
4. The recommended owner review order.
5. A clear instruction to review and accept one milestone before implementation planning.

Keep the overview concise. Ask the owner to decide scope or architecture only when a choice cannot be inferred
from the product brief or existing ADRs.
