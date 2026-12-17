---
name: session-handoff
description: Close a work session cleanly. Use at the end of a session or when context is running out, so the next agent can resume without re-reading history.
---

# Session handoff

1. Run `git --no-pager status --short` and `git --no-pager diff --stat`; list uncommitted work.
2. Run `/update-status` so `planning/STATUS.md` is exact.
3. Ensure decisions made this session are ADRs, and any reference consulted is in `planning/clean-room/REFERENCE-LOG.md`.
4. Write a 5-line summary in your final message: what changed, what is verified, what is not, what is next, what the
   owner must decide.
5. Do not commit unless asked.
