# Third-party notices

## Pixelcore

- Project: Pixelcore
- URL: https://github.com/xikhar/pixelcore
- Version: `v0.3.0`
- Commit: `8c77ab403d5a7bcc9e23e34b65d0e24f82d043ac`
- Licence: MIT (full text below)

### Adapted files

| Kilnlight file | Adapted from | Change | State |
|---|---|---|---|
| `studio/agents/repair-agent.md` | `skills/pixelcore/references/process.md` | ranked repair levers, keep-or-revert rule | adapted |
| `studio/agents/creative-director.md` | `skills/pixelcore/references/process.md` | repair step | adapted |
| `crates/studio/src/generators/figure_shade.rs` | `skills/pixelcore/assets/engine/anim/figure.js` | thickness shading, seams and occlusion in integers, over Kilnlight parts | ported |
| `crates/studio/src/generators/cloth.rs` | `skills/pixelcore/assets/engine/anim/cloth.js` | hanging cloth written out as polygon parts | adapted |
| `crates/studio/src/generators/calm.rs` | `skills/pixelcore/assets/engine/paint/calm.js` | soft patches and streaks as integer textures | adapted |
| `crates/studio/src/checks.rs` (`small_head`) | `skills/pixelcore/assets/engine/anim/readable.js` | smallest figure and head that can hold a face | adapted |
| `studio/tools/pixelcore/look.mjs` | `skills/pixelcore/scripts/look.mjs` | header only | vendored |
| `studio/tools/pixelcore/lib/cli.mjs` | `skills/pixelcore/scripts/lib/cli.mjs` | header only | vendored |
| `studio/tools/pixelcore/lib/ffmpeg.mjs` | `skills/pixelcore/scripts/lib/ffmpeg.mjs` | header only | vendored |
| `studio/tools/pixelcore/lib/frame.mjs` | `skills/pixelcore/scripts/lib/frame.mjs` | header only | vendored |
| `studio/tools/pixelcore/lib/image.mjs` | `skills/pixelcore/scripts/lib/image.mjs` | header only | vendored |
| `studio/tools/pixelcore/lib/png.mjs` | `skills/pixelcore/scripts/lib/png.mjs` | header only | vendored |

Each adapted file carries an attribution header. In Markdown it sits below the frontmatter.

### Licence

```text
MIT License

Copyright (c) 2026 Shikhar

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```
