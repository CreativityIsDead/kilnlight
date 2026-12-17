# Glossary

| term | meaning in Kilnlight |
|---|---|
| document | a project directory with a versioned manifest and layer files |
| layer | a source image (sprite, tile, backdrop) in the document; never modified by lighting |
| palette | ordered list of colours the output is snapped to |
| operation (op) | typed, schema-validated, invertible mutation of a document |
| light hint | per-pixel data derived from art (e.g. normal, height) used by lighting |
| render | derived output from document + seed; never written back to layers |
| lint | read-only quality report over an image or animation |
| clean room | working rule that keeps reference projects' code/text/assets out of this repo |
| ADR | architecture decision record |
