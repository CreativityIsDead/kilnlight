# Real-art visual calibration

Owner-run. Fill one row per input; do not commit third-party art unless its licence allows redistribution.

Date: 2026-12-20
Kilnlight commit: 2ffe51c
Corpus origin: Owner-provided real-art project named `fire-art`
Licence / redistribution: Owner-provided; licence and redistribution permission not confirmed

| input | type | frames | tags | layers | import | relight | lint | visual sign-off |
|---|---|---:|---:|---:|---|---|---|---|
| `fire-art` | Aseprite project | 14 | 0 | 130 | Pass | Pass | Pass with findings | Pass |

Procedure per input: `kilnlight import-aseprite` (or `import-png`), then `kilnlight op --project <dir> --json-op` with a `set_lights` operation setting `params.lights.bands` to 0 and then 3, then `kilnlight export --project <dir> --out <dir> --lit`, then `kilnlight lint --project <dir>`; inspect at 1x and 4x nearest-neighbour. A panic or corrupt layer is a Fail with the exact error text.

## Findings
- Pillowy-normal finding: No finding reported.
- RGB hue-jump finding: No finding reported.
- Unsupported chunk behavior: None reported.
- Lint findings: 0 errors, 85 stray-pixel warnings, 171 flat-region info regions, 1 pixel-scale warning pass, and off-grid check skipped.

## Artist feedback
- Top friction point 1: Not reported.
- Top friction point 2: Not reported.
- Top friction point 3: Not reported.
