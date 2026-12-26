---
name: plan-feature
description: Write an implementation plan with exact files and code before building. Use when the user asks for a plan, plan mode, PLAN MODE, or starts a non-trivial feature, refactor, milestone or phase in this repo.
---

# Plan a feature or milestone

Produce the plan only. Do not implement until the owner sets it to `accepted`.

## 1. Read first
`planning/STATUS.md`, `planning/00-product-brief.md`, `planning/plans/README.md` (roadmap), `docs/ARCHITECTURE.md`,
and every ADR the work touches. Confirm the work is inside v1 scope; if not, ask the owner before planning.

## 2. Lay out the folder
One plan = one folder `planning/plans/NNNN-<slug>/` (next zero-padded number):
- `README.md` from `planning/templates/plan.md`: goal, approach, file map, checklist, checks, done when, skipped, risks.
- One file per step, `NN-<step>.md`, from `planning/templates/plan-step.md`. Split by concern so no file gets bulky.
- Add or update the row in `planning/plans/README.md`.

## 3. Write the steps
- **Approach before code:** strategy, data flow, why this design, reuse versus new code, trust boundaries, determinism.
- **One file per sub-step**, tagged `**File:** \`path\` — create | edit | delete` right above its code block.
- **Exact code:** complete and copy-ready (imports, signatures, wiring), not pseudocode. Edits say exactly what to
  replace or where to insert.
- **Depth:** the next plan to build gets full code, **compiled and tested in a scratch directory outside the repo**
  before it goes in the plan. Later plans may stop at exact files, signatures, test tables and checklists, and record
  "full code added when plan N is done" in their header; fill them in before they are accepted.
- **Checklist:** one box per step, each with an acceptance criterion an agent can verify.
- **Tests:** a few focused cases per new behaviour; the commands run only the changed code's tests.

## 4. Efficiency pass
- [ ] No new abstraction, option or file nobody asked for; skipped items listed under "Skipped on purpose".
- [ ] Reuses existing crates/helpers; stdlib before dependencies; every new dependency has an ADR line.
- [ ] Validation only at trust boundaries; error handling that prevents data loss is kept.
- [ ] Every instruction names a concrete file; an agent could implement from the plan alone.

## 5. Clean-room pass
No reference-derived names, numbers, text or structure. If a spec or reference must be read, the plan includes the
REFERENCE-LOG row to add **before** reading it.
Only Pixelcore is excepted, under the conditions in `AGENTS.md` and `THIRD_PARTY_NOTICES.md`.

## 6. Finish
Status `proposed`; hard-to-reverse choices drafted as ADRs (`/record-decision`); `planning/STATUS.md` next tasks
updated; stop and ask the owner to review.
