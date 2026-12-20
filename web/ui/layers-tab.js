// Layers tab: active layer, visibility, opacity, depth and cinematic flags (`set_layer_*` ops), plus normals.
import { $, button, el, hint, slider } from "./controls.js";

const FLAGS = [
  ["casts_shadow", "Casts shadow", false],
  ["receives_shadow", "Receives shadow", true],
  ["is_aperture_mask", "Aperture", false],
  ["is_emissive", "Emissive", false],
];

export function renderLayersTab(app) {
  const tab = $("tab-layers");
  tab.replaceChildren();
  const { doc } = app.state;
  if (!doc) return void tab.append(hint("Open a sprite to see its layers."));
  tab.append(hint("Click a layer to paint on it and to manage its normals. Top of the list is drawn on top."));
  for (const layer of [...doc.layers].reverse()) {
    const name = layer.name;
    const visible = layer.visible ?? true;
    const card = el("div", { className: name === app.state.layer ? "card selected" : "card" });
    const eye = button(visible ? "◉" : "○", (e) => {
      e.stopPropagation();
      app.apply({ type: "set_layer_visible", params: { name, visible: !visible } });
    }, { title: visible ? "Hide layer" : "Show layer" });
    eye.setAttribute("aria-pressed", String(visible));
    const badges = FLAGS.filter(([key, , dflt]) => (layer[key] ?? dflt) !== dflt).map(([, text]) => el("span", { className: "badge", textContent: text }));
    if (layer.normals) badges.push(el("span", { className: "badge", textContent: "Normals" }));
    card.append(el("header", {}, eye, el("span", { className: "name", textContent: name }), ...badges));
    card.addEventListener("click", (e) => {
      if (e.target.closest("input, button")) return;
      app.selectLayer(name);
    });
    card.append(
      slider("Opacity", layer.opacity ?? 255, {}, null, (v) => app.apply({ type: "set_layer_opacity", params: { name, opacity: v } })),
      slider("Depth", layer.depth ?? 128, { format: (v) => `${v} ${v < 128 ? "near" : v > 128 ? "far" : "mid"}` }, null,
        (v) => app.apply({ type: "set_layer_cinematic", params: { layer: name, depth: v } })),
      el("div", { className: "chips" }, ...FLAGS.map(([key, text, dflt]) => {
        const on = layer[key] ?? dflt;
        const chip = button(text, () => app.apply({ type: "set_layer_cinematic", params: { layer: name, [key]: !on } }), { className: "chip" });
        chip.setAttribute("aria-pressed", String(on));
        return chip;
      })));
    tab.append(card);
  }
  tab.append(normalsSection(app));
}

function normalsSection(app) {
  const layer = app.state.layer;
  const authored = layer !== null && app.attempt(() => app.viewer.has_authored_normals(layer)) === true;
  const clear = button("Clear normals", () => app.attempt(() => (app.viewer.clear_layer_normals(layer), true)) && app.refresh());
  clear.disabled = !authored;
  return el("div", { className: "card" },
    el("header", {}, el("span", { className: "name", textContent: `Normals · ${layer ?? "no layer"}` }),
      el("span", { className: "badge", textContent: authored ? "authored" : "derived" })),
    hint("Authored normals replace the shape-derived ones. The PNG must match the layer strip size."),
    el("div", { className: "row" }, button("Load normal PNG…", () => $("normals-file").click()), clear),
    hint("Use the “Normals” view in the top bar to inspect them."));
}
