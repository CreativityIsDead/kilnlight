# Demo projects

Original, tiny Kilnlight projects bundled with the static viewer. Scenarios live in `scripts/art/demos/*.json`
(format: `scripts/art/README.md`); lights were set with `kilnlight op`. Regenerate from the repository root:

```sh
for n in walker crate night; do
  python3 scripts/art/generate_aseprite_fixture.py --spec scripts/art/demos/demo-$n.json --output /tmp/demo-src
  cargo run -q -p kilnlight-cli -- import-aseprite --in /tmp/demo-src/demo-$n.aseprite --out web/demos/$n
done
# then apply each project's set_lights op (see the `lights` field of its project.kiln.json)
```

- `walker`: 16x16, four-frame `walk` tag, directional key light.
- `crate`: 16x16 top-down prop, directional key light.
- `night`: 32x20 scene lit by one warm point light.
