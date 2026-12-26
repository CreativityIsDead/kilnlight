---
name: pixel-art
description: Create small original pixel-art fixtures as deterministic .aseprite files plus the Kilnlight project they must import as. Use when a test or demo needs new sprite art, an Aseprite fixture, or an indexed/RGBA sample.
---

# Pixel art fixtures

1. Use only original shapes and colours, or art the owner explicitly supplied. Never copy, trace or recolour art,
   palettes or sample files from a reference project or any third party. The Pixelcore exception in `AGENTS.md` and
   `THIRD_PARTY_NOTICES.md` covers code and text, not fixture art.
2. Write a scenario JSON (format: `scripts/art/README.md`) or reuse a built-in one. Keep sprites tiny (≤ 16 × 16,
   ≤ 4 frames) so a reviewer can read every pixel in the JSON.
3. Generate with `python3 scripts/art/generate_aseprite_fixture.py --spec <file> --output crates/io/tests/fixtures/aseprite`.
   Do not hand-edit generated `.aseprite`, PNG or `project.kiln.json` files; change the scenario and regenerate.
4. Run only `cargo test -p kilnlight-io --test aseprite`; `real_files_match_aseprite_exports` picks the fixture up.
5. If the art came from outside the repository, add a row to `planning/clean-room/THIRD-PARTY.md` first.
6. Generated files prove the reader and generator agree; only files saved by Aseprite itself prove the reader reads
   real files. Do not describe generated fixtures as Aseprite-saved.
