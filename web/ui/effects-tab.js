// Effects tab: palette and pencil colour, banding/snap/dither, ramps, then the cinematic blocks of `lights`.
// Light settings commit as one `set_lights` op; ramps use `set_ramp` / `delete_ramp`; palettes `set_palette`.
import { $, button, checkbox, colorField, depthRange, el, hint, numberField, raw, section, select, slider, swatch } from "./controls.js";

const TRANSPARENT = "#00000000";
let rampDraft = { name: "", indices: [] };

export function renderEffectsTab(app) {
  const tab = $("tab-effects");
  tab.replaceChildren();
  if (!app.state.doc) return void tab.append(hint("Open a sprite to edit colour and effects."));
  const lights = app.lights();
  const palette = app.state.doc.palette ?? [];
  const live = (fn) => (v) => app.editLights((l) => fn(l, v), false);
  const commit = (fn) => (v) => app.editLights((l) => fn(l, v), true);
  const both = (fn) => [live(fn), commit(fn)];
  const block = (id, title, key, body) => section(id, title, body, {
    value: lights[key].enabled,
    onChange: (on) => app.editLights((l) => (l[key].enabled = on), true),
  });

  tab.append(section("color", "Colour & shading", [
    el("div", { className: "swatches" }, ...[...palette, TRANSPARENT].map((c) =>
      swatch(c, c === app.state.color, () => app.setColor(c)))),
    palette.length ? null : hint("This image has no palette yet, so lit colours are not snapped. Load a .gpl, .hex or .json palette to keep lighting inside your colours."),
    el("div", { className: "row" }, button("Load palette…", () => $("palette-file").click()),
      el("span", { className: "muted", textContent: `${palette.length} colours` })),
    slider("Bands", lights.bands, { max: 16, format: (v) => (v ? `${v} steps` : "smooth") }, ...both((l, v) => (l.bands = v))),
    select("Snap", lights.snap, [["rgb", "RGB (nearest)"], ["oklab", "OKLab (perceptual)"], ["ramp", "Ramp"]], commit((l, v) => (l.snap = v))),
    select("Dither", lights.dither, [["none", "None"], ["bayer2", "Bayer 2×2"], ["bayer4", "Bayer 4×4"]], commit((l, v) => (l.dither = v))),
    lights.dither !== "none" && lights.bands === 0 ? hint("Dither only shows when Bands is above 0.") : null,
    lights.snap === "ramp" && Object.keys(app.state.doc.ramps ?? {}).length === 0 ? hint("Ramp snap needs a ramp; until then colours snap by OKLab.") : null,
  ]));

  tab.append(section("ramps", "Ramps", rampEditor(app, palette)));

  tab.append(block("shadows", "Shadows", "shadows", [
    slider("Strength", lights.shadows.strength, {}, ...both((l, v) => (l.shadows.strength = v))),
    slider("Max distance", lights.shadows.max_distance, { max: 512, format: raw(" px") }, ...both((l, v) => (l.shadows.max_distance = v))),
    hint("Layers marked “Casts shadow” in the Layers tab shadow the layers behind them."),
  ]));

  const shafts = lights.shafts.map((s, i) => {
    const angle = (Math.round((Math.atan2(s.direction[1], s.direction[0]) * 180) / Math.PI) + 360) % 360;
    const set = (fn) => [live((l, v) => fn(l.shafts[i], v)), commit((l, v) => fn(l.shafts[i], v))];
    return el("div", { className: "card" },
      el("header", {}, el("span", { className: "name", textContent: `Shaft ${i + 1}` }),
        button("Remove", () => app.editLights((l) => l.shafts.splice(i, 1), true))),
      numberField("Origin x", s.origin[0], { min: -4096, max: 4096 }, commit((l, v) => (l.shafts[i].origin[0] = v))),
      numberField("Origin y", s.origin[1], { min: -4096, max: 4096 }, commit((l, v) => (l.shafts[i].origin[1] = v))),
      slider("Angle", angle, { max: 359, format: raw("°") }, ...set((s2, v) => {
        const r = (v * Math.PI) / 180;
        s2.direction = [Math.round(Math.cos(r) * 100), Math.round(Math.sin(r) * 100)];
      })),
      slider("Spread", s.spread, { max: 90, format: raw("°") }, ...set((s2, v) => (s2.spread = v))),
      slider("Length", s.length, { min: 1, max: Math.max(512, s.length), format: raw(" px") }, ...set((s2, v) => (s2.length = v))),
      slider("Intensity", s.intensity, {}, ...set((s2, v) => (s2.intensity = v))),
      slider("Bands", s.bands, { max: 16, format: (v) => (v ? `${v}` : "smooth") }, ...set((s2, v) => (s2.bands = v))),
      colorField("Tint", s.color, commit((l, v) => (l.shafts[i].color = v))),
      depthRange("Depth", s.depth_range, live((l, v) => (l.shafts[i].depth_range = v)), commit((l, v) => (l.shafts[i].depth_range = v))));
  });
  const addShaft = button("Add shaft", () => app.editLights((l) => l.shafts.push({ ...structuredClone(app.state.defaults.shaft), origin: [app.state.doc.width >> 1, 0] }), true));
  addShaft.disabled = lights.shafts.length >= 8;
  tab.append(section("shafts", `Light shafts (${lights.shafts.length})`, [
    ...shafts, addShaft,
    hint("Angle 90° points down the frame. Shafts pass only through layers marked “Aperture”, when one exists."),
  ]));

  tab.append(block("bloom", "Emissive bloom", "bloom", [
    slider("Threshold", lights.bloom.threshold, {}, ...both((l, v) => (l.bloom.threshold = v))),
    slider("Intensity", lights.bloom.intensity, {}, ...both((l, v) => (l.bloom.intensity = v))),
    slider("Radius", lights.bloom.radius, { max: 16, format: raw(" px") }, ...both((l, v) => (l.bloom.radius = v))),
    slider("Bands", lights.bloom.bands, { max: 16, format: (v) => (v ? `${v}` : "smooth") }, ...both((l, v) => (l.bloom.bands = v))),
    hint("Glowing palette colours (or mark a layer “Emissive”):"),
    el("div", { className: "swatches" }, ...palette.map((c, i) => {
      const on = lights.bloom.emissive_indices.includes(i);
      return c.endsWith("00") ? null : swatch(c, on, () => app.editLights((l) => {
        const set = new Set(l.bloom.emissive_indices);
        on ? set.delete(i) : set.add(i);
        l.bloom.emissive_indices = [...set].sort((a, b) => a - b);
      }, true), `palette ${i}: ${c}`);
    })),
  ]));

  tab.append(block("haze", "Depth haze", "haze", [
    slider("Strength", lights.haze.max_strength, {}, ...both((l, v) => (l.haze.max_strength = v))),
    depthRange("Depth", [lights.haze.near, lights.haze.far],
      live((l, [n, f]) => ((l.haze.near = n), (l.haze.far = f))), commit((l, [n, f]) => ((l.haze.near = n), (l.haze.far = f)))),
    slider("Bands", lights.haze.bands, { max: 16, format: (v) => (v ? `${v}` : "smooth") }, ...both((l, v) => (l.haze.bands = v))),
    colorField("Tint", lights.haze.color, commit((l, v) => (l.haze.color = v))),
    hint("Layers fade toward the tint by their Depth (Layers tab): 0 is nearest, 255 farthest."),
  ]));

  tab.append(block("dust", "Dust motes", "dust", [
    slider("Density", lights.dust.count, { max: 2048, format: raw(" motes") }, ...both((l, v) => (l.dust.count = v))),
    numberField("Seed", lights.dust.seed, { min: 0, max: Number.MAX_SAFE_INTEGER }, commit((l, v) => (l.dust.seed = v))),
    select("Size", String(lights.dust.size), [["1", "1 px"], ["2", "2 px"]], commit((l, v) => (l.dust.size = Number(v)))),
    colorField("Colour", lights.dust.color, commit((l, v) => (l.dust.color = v))),
    depthRange("Depth", lights.dust.depth_range, live((l, v) => (l.dust.depth_range = v)), commit((l, v) => (l.dust.depth_range = v))),
  ]));

  tab.append(el("p", { className: "hint" }, checkbox("Show effects in the preview", app.state.effects, (on) => app.setEffects(on))));
}

function rampEditor(app, palette) {
  const ramps = Object.entries(app.state.doc.ramps ?? {});
  const chips = (indices) => el("div", { className: "swatches" }, ...indices.map((i) => swatch(palette[i] ?? TRANSPARENT, false, () => {}, `palette ${i}`)));
  const list = ramps.map(([name, indices]) => el("div", { className: "card" },
    el("header", {}, el("span", { className: "name", textContent: name }),
      button("Edit", () => ((rampDraft = { name, indices: [...indices] }), app.refreshTabs())),
      button("Delete", () => app.apply({ type: "delete_ramp", params: { name } }))),
    chips(indices)));
  const name = el("input", { type: "text", value: rampDraft.name, placeholder: "ramp-name", size: 12 });
  name.addEventListener("input", () => (rampDraft.name = name.value));
  return [
    ...list,
    ramps.length ? null : hint("No ramps yet. A ramp lists palette colours from darkest to brightest."),
    el("div", { className: "card" },
      el("header", {}, el("span", { className: "name", textContent: "New / edit ramp" }), name),
      hint("Click colours darkest first (2–32):"),
      el("div", { className: "swatches" }, ...palette.map((c, i) => (c.endsWith("00") ? null :
        swatch(c, false, () => ((rampDraft.indices = [...rampDraft.indices, i].slice(0, 32)), app.refreshTabs()), `palette ${i}`)))),
      chips(rampDraft.indices),
      el("div", { className: "row" },
        button("Clear", () => ((rampDraft.indices = []), app.refreshTabs())),
        button("Save ramp", () => {
          const draft = rampDraft;
          rampDraft = { name: "", indices: [] };
          if (!app.apply({ type: "set_ramp", params: { name: draft.name.trim(), indices: draft.indices } })) {
            rampDraft = draft;
            app.refreshTabs();
          }
        }))),
  ];
}
