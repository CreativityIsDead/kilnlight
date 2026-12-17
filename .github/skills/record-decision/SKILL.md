---
name: record-decision
description: Record an architecture decision (ADR). Use when a choice is hard to reverse, a dependency or tool is added, a schema/format is fixed, or the owner makes a technology or scope decision.
---

# Record a decision

1. List `planning/decisions/` and take the next number.
2. Copy `planning/templates/adr.md`; fill context, options (with pros/cons), decision, consequences, clean-room note.
3. Status `proposed` until the owner accepts; then `accepted`. If it replaces an older ADR, mark that one
   `superseded by NNNN`.
4. Update `docs/ARCHITECTURE.md` or `docs/STRUCTURE.md` if the decision changes them, and `planning/STATUS.md`.
5. New dependencies: add the justification line in the ADR; add third-party entries to `planning/clean-room/THIRD-PARTY.md`.
