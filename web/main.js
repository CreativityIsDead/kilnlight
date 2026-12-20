// Page wiring only: pixels, lighting, import/export and edits all run in Rust (`Viewer`). This file holds view
// state and turns UI events into typed ops, so every edit is one undo step.
import init, { Viewer } from "./pkg/kilnlight_web.js";
import { $ } from "./ui/controls.js";
import { renderEffectsTab } from "./ui/effects-tab.js";
import { installDrop, installExport, installOpen } from "./ui/files.js";
import { renderLayersTab } from "./ui/layers-tab.js";
import { renderLightTab } from "./ui/light-tab.js";
import { MAX_ZOOM, MIN_ZOOM, draw, fitZoom, installStage, setZoom } from "./ui/stage.js";

const viewer = (await init(), new Viewer());

const state = {
  doc: null, name: "untitled", dir: null, frame: 0, zoom: 8, pan: { x: 0, y: 0 }, playing: null,
  layer: null, color: "#000000ff", tool: "move", view: "lit", compare: false, preset: "",
  gizmos: true, effects: true, space: false, drag: null,
  /** Lights being dragged or slid, previewed with `preview_lights`; null when showing the document's lights. */
  live: null,
  defaults: JSON.parse(viewer.effect_defaults()),
};

function showError(e) {
  if (e === null) return void ($("error").textContent = "");
  try {
    const { code, message, hint } = JSON.parse(e);
    $("error").textContent = `${code}: ${message}\n${hint}`;
  } catch {
    $("error").textContent = String(e);
  }
}

const app = {
  viewer,
  state,
  attempt(fn) {
    try {
      const out = fn();
      showError(null);
      return out;
    } catch (e) {
      showError(e);
    }
  },
  error: (code, message, hint) => showError(JSON.stringify({ code, message, hint })),
  notice(text) {
    $("notice").hidden = false;
    $("notice").firstElementChild.textContent = text;
  },
  apply(op) {
    const ok = app.attempt(() => (viewer.apply(JSON.stringify(op)), true)) === true;
    if (ok) app.refresh();
    return ok;
  },
  /** The document's lights with every effect block filled in from the Rust defaults (the manifest omits defaults). */
  lights() {
    const l = structuredClone(state.doc.lights ?? {});
    l.ambient ??= 64;
    l.key ??= null;
    l.points ??= [];
    l.bands ??= 0;
    l.snap ??= "rgb";
    l.dither ??= "none";
    l.shafts ??= [];
    for (const k of ["shadows", "bloom", "haze", "dust"]) l[k] = { ...state.defaults[k], ...(l[k] ?? {}) };
    return l;
  },
  /** Mutates a copy of the lights: `commit` false previews it, true applies it as one `set_lights` op. */
  editLights(mutate, commit) {
    const lights = structuredClone(state.live ?? app.lights());
    mutate(lights);
    if (commit) {
      state.live = null;
      if (!app.apply({ type: "set_lights", params: { lights } })) app.draw();
    } else {
      state.live = lights;
      app.draw();
    }
  },
  draw: () => draw(app),
  refreshTabs() {
    renderLightTab(app);
    renderEffectsTab(app);
    renderLayersTab(app);
  },
  refresh() {
    state.doc = app.attempt(() => JSON.parse(viewer.info())) ?? null;
    state.live = null;
    if (state.doc) {
      const { width, height, frames, tags = [], layers } = state.doc;
      $("title").textContent = `${state.name} · ${width}×${height} · ${frames.length} frame${frames.length > 1 ? "s" : ""}`;
      $("frame").max = frames.length - 1;
      state.frame = Math.min(state.frame, frames.length - 1);
      const tag = $("tag").value;
      $("tag").replaceChildren(new Option("all frames", ""), ...tags.map((t) => new Option(t.name, t.name, false, t.name === tag)));
      if (!layers.some((l) => l.name === state.layer)) {
        state.layer = (layers.findLast((l) => l.visible ?? true) ?? layers.at(-1))?.name ?? null;
      }
      $("undo").disabled = !viewer.can_undo();
      $("redo").disabled = !viewer.can_redo();
      refreshPresets();
    }
    app.refreshTabs();
    app.draw();
  },
  /** Runs an open/import call, then resets the view for the new project. */
  async opened(open, { name, imported }) {
    try {
      await open();
    } catch (e) {
      showError(e);
      return false;
    }
    showError(null);
    stopPlayback();
    Object.assign(state, { name: name.replace(/\.[^.]+$/, ""), dir: null, frame: 0, layer: null, live: null, compare: false, preset: "" });
    $("compare").checked = false;
    app.refresh();
    fitZoom(app);
    const notes = [];
    if (imported && viewer.can_undo()) notes.push("Applied neutral “overcast” starter lighting; press Ctrl+Z to remove it.");
    if (!(state.doc?.palette ?? []).length) notes.push("No palette yet, so lit colours are not snapped: load one in Effects › Colour & shading.");
    if (notes.length) app.notice(notes.join(" "));
    else $("notice").hidden = true;
    return true;
  },
  setColor(color) {
    state.color = color;
    $("current-color").style.background = color.endsWith("00") ? "" : color;
    renderEffectsTab(app);
  },
  selectLayer(name) {
    state.layer = name;
    renderLayersTab(app);
    app.draw();
  },
  setEffects(on) {
    if (app.attempt(() => (viewer.set_effects(on), true))) {
      state.effects = on;
      $("effects").checked = on;
      renderEffectsTab(app);
      app.draw();
    }
  },
  setGizmos(on) {
    state.gizmos = on;
    $("gizmos").setAttribute("aria-pressed", String(on));
    renderLightTab(app);
    app.draw();
  },
};

function setTool(tool) {
  state.tool = tool;
  for (const b of document.querySelectorAll(".tool")) b.setAttribute("aria-pressed", String(b.dataset.tool === tool));
  $("viewport").className = `tool-${tool}`;
}

function refreshPresets() {
  const names = app.attempt(() => JSON.parse(viewer.preset_names())) ?? [];
  if (!names.includes(state.preset)) state.preset = "";
  $("preset").replaceChildren(new Option("Preset…", ""), ...names.map((n) => new Option(n, n, false, n === state.preset)));
  $("preset-apply").disabled = !state.preset;
}

function stopPlayback() {
  clearTimeout(state.playing);
  state.playing = null;
  $("play").textContent = "Play";
}

function play() {
  if (state.playing) return stopPlayback();
  if (!state.doc) return;
  const order = app.attempt(() => JSON.parse(viewer.playback($("tag").value || undefined)));
  if (!order) return;
  $("play").textContent = "Pause";
  let step = 0;
  const tick = () => {
    const [frame, ms] = order[step++ % order.length];
    state.frame = frame;
    app.draw();
    state.playing = setTimeout(tick, ms);
  };
  tick();
}

const undo = () => state.doc && app.attempt(() => viewer.undo()) && app.refresh();
const redo = () => state.doc && app.attempt(() => viewer.redo()) && app.refresh();

// Top bar.
for (let z = MIN_ZOOM; z <= MAX_ZOOM; z++) $("zoom").add(new Option(`${z}×`, z, false, z === state.zoom));
$("zoom").addEventListener("change", () => setZoom(app, Number($("zoom").value)));
$("zoom-in").addEventListener("click", () => setZoom(app, state.zoom + 1));
$("zoom-out").addEventListener("click", () => setZoom(app, state.zoom - 1));
$("zoom-fit").addEventListener("click", () => fitZoom(app));
$("preset").addEventListener("change", () => {
  state.preset = $("preset").value;
  $("preset-apply").disabled = !state.preset;
  app.draw();
});
$("compare").addEventListener("change", () => ((state.compare = $("compare").checked), app.draw()));
$("preset-apply").addEventListener("click", () => {
  if (!state.preset || !app.attempt(() => (viewer.apply_preset(state.preset), true))) return;
  state.compare = false;
  $("compare").checked = false;
  app.refresh();
});
for (const radio of document.querySelectorAll('input[name="view"]')) {
  radio.addEventListener("change", () => ((state.view = radio.value), app.draw()));
}
$("effects").addEventListener("change", () => app.setEffects($("effects").checked));
$("notice-close").addEventListener("click", () => ($("notice").hidden = true));

// Toolbar, timeline, tabs.
for (const b of document.querySelectorAll(".tool")) b.addEventListener("click", () => setTool(b.dataset.tool));
$("gizmos").addEventListener("click", () => app.setGizmos(!state.gizmos));
$("undo").addEventListener("click", undo);
$("redo").addEventListener("click", redo);
$("play").addEventListener("click", play);
$("frame").addEventListener("input", () => ((state.frame = Number($("frame").value)), app.draw()));
$("tag").addEventListener("change", () => state.playing && (stopPlayback(), play()));
for (const tab of document.querySelectorAll('[role="tab"]')) {
  tab.addEventListener("click", () => {
    for (const t of document.querySelectorAll('[role="tab"]')) {
      t.setAttribute("aria-selected", String(t === tab));
      $(`tab-${t.dataset.tab}`).hidden = t !== tab;
    }
  });
}

// Keyboard: V/B/I tools, Space-drag pan, +/-/0 zoom, Ctrl+Z / Ctrl+Shift+Z / Ctrl+Y history.
document.addEventListener("keydown", (e) => {
  const typing = e.target.closest?.('input[type="text"], input[type="number"], textarea');
  const mod = e.ctrlKey || e.metaKey;
  if (mod && !typing && e.key.toLowerCase() === "z") {
    e.preventDefault();
    return void (e.shiftKey ? redo() : undo());
  }
  if (mod && !typing && e.key.toLowerCase() === "y") {
    e.preventDefault();
    return void redo();
  }
  if (typing || mod || e.altKey) return;
  const actions = {
    v: () => setTool("move"), b: () => setTool("pencil"), i: () => setTool("pick"),
    "+": () => setZoom(app, state.zoom + 1), "=": () => setZoom(app, state.zoom + 1),
    "-": () => setZoom(app, state.zoom - 1), 0: () => fitZoom(app),
    " ": () => ((state.space = true), $("viewport").classList.add("panning")),
  };
  const act = actions[e.key.toLowerCase()];
  if (!act) return;
  e.preventDefault();
  act();
});
document.addEventListener("keyup", (e) => {
  if (e.key === " ") {
    state.space = false;
    $("viewport").classList.remove("panning");
  }
});

installStage(app);
installOpen(app);
installDrop(app);
installExport(app);
setTool("move");
app.refreshTabs();
app.draw();
