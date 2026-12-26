# Glossary

| term | meaning in Kilnlight |
|---|---|
| document | a project directory with a versioned manifest and layer files |
| layer | a source image (sprite, tile, backdrop) in the document; never modified by lighting |
| palette | ordered list of colours the output is snapped to |
| operation (op) | typed, schema-validated, invertible mutation of a document |
| light hint | per-pixel data derived from art (e.g. normal, height) used by lighting |
| strip | one PNG per layer holding all frames side by side; frame `i` is at x = `i * width` |
| cel | Aseprite's image for one layer in one frame; import paints each cel into its layer's strip at that frame |
| tag | a named, inclusive frame range with a playback direction and repeat count |
| project folder | `project.kiln.json` plus the layer and normal-map strips it names, by paths relative to the folder |
| render | derived output from document + seed; never written back to layers |
| lint | read-only quality report over an image or animation |
| clean room | working rule that keeps reference projects' code/text/assets out of this repo; Pixelcore is the one exception (`AGENTS.md`, `THIRD_PARTY_NOTICES.md`) |
| ADR | architecture decision record |
