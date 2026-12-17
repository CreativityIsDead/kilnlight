---
name: update-status
description: Refresh planning/STATUS.md after finishing, blocking or starting work. Use after every task so another agent can resume from STATUS.md alone.
---

# Update status

1. Open `planning/STATUS.md`. Set "Last updated" (today) and the current phase.
2. Move items between Done / In progress / Blocked; keep each to one line with a link to the plan or ADR.
3. Keep "Next 3 tasks" concrete and ordered. Move questions needing the owner to "Blocked / waiting on owner"
   and mirror them in `planning/03-open-questions.md`.
4. If `.claude/skills/` and `.github/skills/` differ, sync them (they must be identical).
5. Keep the file under ~60 lines; archive old detail into the relevant plan, not STATUS.
