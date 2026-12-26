---
name: implementation-workflow
description: >
  Plan and implement an owner-approved Kilnlight milestone. Use after milestone
  review when the owner says to create and execute an implementation plan, build
  an accepted plan, implement a milestone, or run implementation plus fix review.
argument-hint: "[milestone number or plan path]"
---

# Implement an approved Kilnlight milestone

Run this workflow only for an owner-approved milestone. Never infer acceptance from a proposed milestone or a
review that does not clearly authorize implementation.

## 1. Establish approval

Read `planning/STATUS.md`, `planning/plans/README.md`, and the selected milestone plan or roadmap entry.
Proceed only if the implementation plan status is `accepted` or `in progress`.
Stop before implementation on `proposed`, `done`, or `superseded`. A missing plan goes to Step 2,
where it is drafted as `proposed`. Stop for unresolved scope decisions,
out-of-v1 work, or a missing explicit owner authorization.

## 2. Plan the implementation

Use the repository's plan format in `planning/templates/plan.md` and
`planning/templates/plan-step.md`.

- Use Opus 5.5 for complex architecture, dependencies, migrations, or security-sensitive work.
- Use Sonnet 5.5 for focused feature or crate work.
- The planner names exact files, exact code edits, focused tests, and required smoke checks.
- The implementation plan follows clean-room and architecture rules.
- Compile or validate the first full-code plan in a scratch copy outside the repository if the plan
  adds a large new API or substantially new subsystem.

If the selected milestone already has an accepted implementation plan, verify it.
If verification requires any edit beyond correcting a typo, set the plan to `proposed`, present the
changed plan to the owner, and stop.
For a new plan or if no implementation plan exists, set it to `proposed`, present it, and stop.
The owner sets `accepted`; this skill must not mark a plan accepted or start implementation from a proposal.

## Agent routing

Model names are preferences. Use them only if the harness offers them. If a preferred model or agent is
unavailable, stop, name the missing role, and ask the owner to approve a specific fallback before running
it. Never report a role as run when it was not.

Pass these rules to every subagent, including the planner, implementer, and fixer:

- do not open reference-project source or copy or closely paraphrase it;
- add `planning/clean-room/REFERENCE-LOG.md` before consulting a reference;
- route third-party material through `planning/clean-room/THIRD-PARTY.md`.

Only Pixelcore is excepted, under the conditions in `AGENTS.md` and `THIRD_PARTY_NOTICES.md`.

## 3. Implement

Use the general-purpose implementation subagent with the newest available Luna model.
Before implementation, require the plan status to be `accepted` or `in progress`.
When work starts, set `accepted` to `in progress`. Work one plan step at a time. Do not broaden scope,
run full workspace suites, or add dependencies without owner approval.
If implementation reveals a needed plan edit beyond a typo, or changes scope or dependencies,
stop, set the plan to `proposed`, present the changed plan, and wait for owner acceptance before continuing.

Before implementation, give Luna:

- the approved plan;
- relevant architecture and path instructions;
- exact files and acceptance criteria;
- the test commands for changed code only.
- no reference-project source or copied/paraphrased implementation;
- instruction to add `planning/clean-room/REFERENCE-LOG.md` before consulting a reference and to route
  third-party material through `planning/clean-room/THIRD-PARTY.md`.

Keep the implementation separate from unrelated dirty files in the worktree.

## 4. Review

Use a read-only review agent, preferably Sonnet 5.5. Review the root diff and planning diff, including
untracked files by path, for:

- requirement gaps;
- data loss or trust-boundary errors;
- core purity and determinism;
- clean-room problems;
- missing focused tests or smoke checks.

Run these commands in the root repository:
`git --no-pager status --short`, `git --no-pager diff`, and `git --no-pager diff --staged`.
In the planning repository, run:
`git -C planning --no-pager status --short`, `git -C planning --no-pager diff`,
and `git -C planning --no-pager diff --staged`.

Have Sonnet produce a bounded fix plan with exact files and expected results. It should not reimplement fixes
unless explicitly asked.

## 5. Fix

Send the fix plan to the general-purpose implementation subagent, preferably with the newest available Luna
model. It applies only the review fixes, reruns only the plan's focused changed-code tests and smoke checks,
and leaves broad workspace suites untouched.
If a fix changes scope or dependencies or needs more than a typo-level plan edit, stop and re-open plan
review as `proposed`; do not continue implementation from the changed plan until it is accepted again.

## 6. Finish

Run `/clean-room-check` over both repositories, including untracked files by path:
`git --no-pager diff` plus `git status --short` in the root, and
`git --no-pager diff --staged`.
For planning, run `git -C planning --no-pager diff`,
`git -C planning --no-pager diff --staged`, plus `git -C planning status --short`.
Confirm reference and third-party logs are complete. Update the plan status, `planning/STATUS.md`,
directly affected docs, and ADRs. Update planning and source repositories according to their separate-Git rules.

Commit only when the owner asks. For a requested commit, use separate small imperative commits in the root
and planning repositories, add the Copilot co-author trailer when Copilot authored the work, and do not
commit unrelated dirty files.

Report:

- milestone and changed files;
- implementation and fix commits;
- focused test and smoke results;
- owner checks still required;
- unrelated work left untouched.
