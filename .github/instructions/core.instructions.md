---
applyTo: "crates/core/**,crates/light/**"
---

# Core and light rules

- Pure functions over typed arrays and plain data. No DOM, no network, no filesystem, no module-level mutable state.
- Deterministic: take a seeded RNG as a parameter; never `Math.random()` or `Date.now()`.
- Pixels are exact: no resampling or smoothing unless an operation is explicitly named for it.
- Non-destructive: lighting and effects are derived from source layers and never overwrite them.
- Every mutation is a typed `Op` with a stable snake_case `type`; `apply` is pure and undo uses document snapshots (ADR 0003).
- Errors are typed values with stable codes (`E_*`); never throw strings.
- Performance: avoid per-pixel allocations; reuse buffers; document complexity of hot functions.
