---
name: clean-room-check
description: Review a diff, file or plan for provenance problems before merge. Use when asked to check clean-room compliance, before committing code or docs written after consulting any reference project, or when adding third-party material.
---

# Clean-room check

Goal: confirm nothing in the change is copied or closely paraphrased from a reference project, and that provenance is recorded.
Only Pixelcore is excepted, under the conditions in `AGENTS.md` and `THIRD_PARTY_NOTICES.md`.

1. Read `planning/clean-room/POLICY.md` (checklist) and `planning/clean-room/REFERENCE-LOG.md`.
2. Collect the change: `git --no-pager diff` (staged and unstaged) plus new files.
3. For each changed file, check:
   - identifiers, option names, CLI flags, file layouts or numeric thresholds that look lifted from a reference;
   - sentence-level similarity to reference docs/comments/prompts;
   - committed assets (images, fonts, palettes) without a `THIRD-PARTY.md` row;
   - a file adapted from Pixelcore has the header and a notices row (`THIRD_PARTY_NOTICES.md`).
4. If a reference was consulted but not logged, add the log row now.
5. Report: PASS, or a list of `file:line — concern — suggested rewrite from our own requirement`.
6. Never "fix" by light rewording; rewrite from the requirement in `planning/`.

Do not open reference source during this check unless a specific suspected match must be confirmed; if you do, log it.
