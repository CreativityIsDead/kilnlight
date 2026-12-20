# Demo projects

Original, tiny Kilnlight projects bundled with the static viewer. Scenarios live in `scripts/art/demos/*.json`
(format: `scripts/art/README.md`); lights were set with `kilnlight op`. Regenerate from the repository root:

```sh
for n in walker crate night; do
  python3 scripts/art/generate_aseprite_fixture.py --spec scripts/art/demos/demo-$n.json --output target/demo-src
  cargo run -q -p kilnlight-cli -- import-aseprite --in target/demo-src/demo-$n.aseprite --out target/demo-projects/$n
done
# then apply each project's set_lights op (see the `lights` field of its project.kiln.json)
```

- `walker`: 16x16, four-frame `walk` tag, directional key light.
- `crate`: 16x16 top-down prop, directional key light.
- `night`: 32x20 scene lit by one warm point light.
- `conservatory`: 32x20 glass-roof aperture, plant shadows, haze and seeded dust in light shafts.
- `clocktower`: 32x24 distant rooftops, emissive clock face with bloom and gear shadows.

Generate and import the two M03 scene sources with:

```sh
for n in conservatory clocktower; do
  python3 scripts/art/generate_aseprite_fixture.py \
    --spec scripts/art/demos/demo-$n.json --output target/m03-demo-src
  cargo run -q -p kilnlight-cli -- import-aseprite \
    --in target/m03-demo-src/demo-$n.aseprite --out target/m03-projects/$n
done
```

The bundled `web/demos/conservatory/` and `web/demos/clocktower/` projects include the final typed layer flags and
lighting settings. When rebuilding them, apply the corresponding `set_layer_cinematic` and `set_lights` operations
before saving; the project manifest records the resulting values.
