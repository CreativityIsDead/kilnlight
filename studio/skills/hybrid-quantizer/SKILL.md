---
name: hybrid-quantizer
description: Bring an organic raster onto the scene grid and palette without averaging colours.
---

# Hybrid quantizer

## Inputs / outputs

- In: a source PNG, the blueprint palette, a raster layer bbox.
- Out: a cleaned sprite PNG and a report. Commands: `kilnlight-studio quantize`, `kilnlight lint`.

## Source rules

Generate or source the image **flat-lit, no cast shadows, no gradient background, solid colour or alpha background, subject ≤ 160 px after reduction**, then run `kilnlight-studio quantize`.

If the report says `Low`, do not import. Change the source image or pass `--grid`.

After build always run `kilnlight lint` (or `kilnlight lint --png` on a strip).

## Handoff

Point the raster layer `file` at the quantized PNG under `--assets`.
