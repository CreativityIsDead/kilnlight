---
name: implement-task
description: Implement an approved plan step by step with tests. Use when the owner says to build, implement or execute a plan from planning/plans/.
---

# Implement a task

1. Open the approved plan in `planning/plans/`; proceed only if its status is `accepted` or `in progress`.
   Refuse `proposed`, `done`, `superseded`, or missing plans.
2. Read `AGENTS.md` architecture rules and the path-scoped rules in `.github/instructions/`.
3. Work one step at a time, exactly as the plan states; if reality differs, update the plan first and say so.
   If the change alters scope or dependencies, or needs more than a typo correction, set the plan to
   `proposed`, present it, and wait for owner acceptance before continuing.
4. Add or update tests for the changed code only; run only those tests unless a full run is requested.
5. Keep core pure and deterministic; validate only at trust boundaries; typed errors with stable codes.
6. Run `/clean-room-check` on the diff before finishing.
7. Update the plan status, `planning/STATUS.md`, and ADRs/docs the change affects.
8. Commit small, imperative subject; add the Copilot co-author trailer when Copilot authored it.
