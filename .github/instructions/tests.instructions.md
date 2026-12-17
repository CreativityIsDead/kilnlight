---
applyTo: "crates/*/tests/**"
---

# Test rules

- One test file per module in `crates/<crate>/tests/<module>.rs`. Pure-function tests first; golden-image tests (byte-exact PNG) for rendering and lighting. Snapshot files regenerate with `KILN_BLESS=1`.
- Run only the tests covering changed code unless a full run is requested.
- Tests are deterministic: fixed seeds, no clocks, no network, no reliance on GPU unless the test is tagged `gpu`.
- Test names state behaviour ("rejects palettes over 256 colours"), one behaviour per test.
- Do not test constants, re-exports or trivial accessors.
