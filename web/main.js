// Page wiring only: pixels, lighting and edits all run in Rust (`Viewer`); this file turns UI events into ops.
import init, { Viewer } from "./pkg/kilnlight_web.js";

const $ = (id) => document.getElementById(id);
const viewer = (await init(), new Viewer());
const state = { doc: null, frame: 0, zoom: 8, playing: null, layer: null, color: "#000000ff", dir: null, stroke: null };

for (let z = 1; z <= 16; z++) $("zoom").add(new Option(`${z}×`, z, false, z === state.zoom));

function showError(e) {
  if (e === null) return void ($("error").textContent = "");
  try {
    const { code, message, hint } = JSON.parse(e);
    $("error").textContent = `${code}: ${message}\n${hint}`;
  } catch {
    $("error").textContent = String(e);
  }
}

function refreshPresets() {
  const names = attempt(() => JSON.parse(viewer.preset_names())) ?? [];
  $("preset").replaceChildren(new Option("choose…", ""), ...names.map((n) => new Option(n, n)));
  const kept = names.includes($("preview").value) ? $("preview").value : "";
  $("preview").replaceChildren(new Option("current lights", ""), ...names.map((n) => new Option(n, n, false, n === kept)));
}

$("preset").addEventListener("change", () => {
  const name = $("preset").value;
  if (name && attempt(() => (viewer.apply_preset(name), true))) refresh();
});

function attempt(fn) {
  try {
    const out = fn();
    showError(null);
    return out;
  } catch (e) {
    showError(e);
  }
}

// Stage files under their project-relative path (the picked folder's own name is dropped), then open.
async function openFiles(entries) {
  state.dir = null;
  $("save").disabled = true;
  let manifest = null;
  for (const [path, file] of entries) {
    if (path === "project.kiln.json") manifest = await file.text();
    else viewer.add_file(path, new Uint8Array(await file.arrayBuffer()));
  }
  if (manifest === null) {
    showError(JSON.stringify({ code: "E_READ", message: "no project.kiln.json in that folder", hint: "pick the project folder itself" }));
    return false;
  }
  if (!attempt(() => (viewer.open(manifest), true))) return false;
  state.frame = 0;
  refresh();
  return true;
}

const DEMOS = ["walker", "crate", "night", "conservatory", "clocktower"];
for (const d of DEMOS) $("demo").add(new Option(d, d));

// Fetch a bundled demo project: its manifest plus every layer file the manifest names.
$("demo").addEventListener("change", async (e) => {
  const name = e.target.value;
  if (!name) return;
  const get = async (path) => {
    const r = await fetch(`demos/${name}/${path}`);
    if (!r.ok) throw new Error(`${path}: HTTP ${r.status}`);
    return r;
  };
  try {
    const manifest = await get("project.kiln.json");
    const doc = JSON.parse(await manifest.clone().text());
    const paths = doc.layers.flatMap((l) => [l.source, l.normals].filter(Boolean));
    await openFiles([["project.kiln.json", manifest], ...(await Promise.all(paths.map(async (p) => [p, await get(p)])))]);
  } catch (err) {
    showError(JSON.stringify({ code: "E_READ", message: `could not load demo ${name}: ${err.message}`, hint: "serve the web/ folder over HTTP and check the demo files exist" }));
  }
});

$("open").addEventListener("change", (e) => {
  openFiles([...e.target.files].map((f) => [f.webkitRelativePath.split("/").slice(1).join("/"), f]));
});

async function walk(dir, prefix, out) {
  for await (const [name, handle] of dir.entries()) {
    if (handle.kind === "directory") await walk(handle, `${prefix}${name}/`, out);
    else out.push([`${prefix}${name}`, await handle.getFile()]);
  }
  return out;
}

if (window.showDirectoryPicker) {
  $("open-rw").hidden = false;
  $("open-rw").addEventListener("click", async () => {
    state.dir = null;
    $("save").disabled = true;
    const dir = await window.showDirectoryPicker({ mode: "readwrite" });
    if (await openFiles(await walk(dir, "", []))) {
      state.dir = dir;
      $("save").disabled = false;
    }
  });
}

function draw() {
  if (!state.doc) return;
  const { width, height } = state.doc;
  const viewing = $("view-normals").checked && state.layer !== null;
  const preview = $("lit").checked && !viewing ? $("preview").value : "";
  const bytes = attempt(() => (viewing ? viewer.normals_frame_rgba(state.layer, state.frame) : preview ? viewer.preview_frame(state.frame, preview) : viewer.frame(state.frame, $("lit").checked)));
  if (!bytes) return;
  const tile = new OffscreenCanvas(width, height);
  tile.getContext("2d").putImageData(new ImageData(new Uint8ClampedArray(bytes), width, height), 0, 0);
  const canvas = $("canvas");
  canvas.width = width * state.zoom;
  canvas.height = height * state.zoom;
  const ctx = canvas.getContext("2d");
  ctx.imageSmoothingEnabled = false;
  ctx.drawImage(tile, 0, 0, canvas.width, canvas.height);
  drawLightMarkers(ctx);
  $("frame").value = state.frame;
}

function drawLightMarkers(ctx) {
  if (!state.doc || !$("lit").checked || !$("show-light-sources").checked || $("view-normals").checked || $("preview").value) return;

  const points = state.doc.lights?.points ?? [];
  ctx.save();
  for (const [index, point] of points.entries()) {
    const sourceX = (point.x + 0.5) * state.zoom;
    const sourceY = (point.y + 0.5) * state.zoom;
    const canvasWidth = state.doc.width * state.zoom;
    const canvasHeight = state.doc.height * state.zoom;
    const cx = Math.max(0, Math.min(canvasWidth, sourceX));
    const cy = Math.max(0, Math.min(canvasHeight, sourceY));

    ctx.beginPath();
    ctx.arc(cx, cy, point.radius * state.zoom, 0, Math.PI * 2);
    ctx.setLineDash([Math.max(2, state.zoom), Math.max(2, state.zoom)]);
    ctx.lineWidth = 1;
    ctx.strokeStyle = "rgba(0, 0, 0, 0.95)";
    ctx.stroke();
    ctx.setLineDash([]);

    const arm = Math.max(2, state.zoom);
    ctx.beginPath();
    ctx.moveTo(cx - arm, cy);
    ctx.lineTo(cx + arm, cy);
    ctx.moveTo(cx, cy - arm);
    ctx.lineTo(cx, cy + arm);
    ctx.lineWidth = Math.max(2, Math.floor(state.zoom / 3));
    ctx.strokeStyle = "rgba(0, 0, 0, 0.95)";
    ctx.stroke();
    ctx.lineWidth = 1;
    ctx.strokeStyle = "#ffffff";
    ctx.stroke();

    ctx.beginPath();
    ctx.arc(cx, cy, Math.max(1, state.zoom * 0.35), 0, Math.PI * 2);
    ctx.fillStyle = point.color;
    ctx.fill();
    ctx.strokeStyle = "rgba(0, 0, 0, 0.95)";
    ctx.lineWidth = Math.max(1, state.zoom / 8);
    ctx.stroke();

    ctx.font = `${Math.max(10, state.zoom)}px sans-serif`;
    ctx.textAlign = "left";
    ctx.textBaseline = "bottom";
    ctx.lineWidth = 3;
    ctx.strokeStyle = "rgba(0, 0, 0, 0.95)";
    ctx.strokeText(String(index + 1), cx + arm, cy - arm);
    ctx.fillStyle = "#ffffff";
    ctx.fillText(String(index + 1), cx + arm, cy - arm);
  }
  ctx.restore();
}

function apply(op) {
  if (attempt(() => (viewer.apply(JSON.stringify(op)), true))) refresh();
}

function play() {
  if (state.playing) {
    clearTimeout(state.playing);
    state.playing = null;
    $("play").textContent = "Play";
    return;
  }
  const order = attempt(() => JSON.parse(viewer.playback($("tag").value || undefined)));
  if (!order) return;
  $("play").textContent = "Pause";
  let step = 0;
  const tick = () => {
    const [frame, ms] = order[step++ % order.length];
    state.frame = frame;
    draw();
    state.playing = setTimeout(tick, ms);
  };
  tick();
}

function row(parent, ...children) {
  const div = document.createElement("div");
  div.className = "row";
  div.append(...children);
  parent.append(div);
  return div;
}

function input(type, value, attrs = {}) {
  const el = Object.assign(document.createElement("input"), { type, ...attrs });
  if (type === "checkbox" || type === "radio") el.checked = value;
  else el.value = value;
  return el;
}

function labelled(text, el) {
  const label = document.createElement("label");
  label.append(text, " ", el);
  return label;
}

// `<input type=color>` has no alpha; keep the existing alpha byte.
const rgb = (hex) => hex.slice(0, 7);
const withAlpha = (picked, old) => picked + (old.length === 9 ? old.slice(7) : "ff");

function refreshLayers() {
  const rows = $("layer-rows");
  rows.replaceChildren();
  if (!state.doc.layers.some((l) => l.name === state.layer)) {
    state.layer = (state.doc.layers.findLast((l) => l.visible ?? true) ?? state.doc.layers.at(-1))?.name ?? null;
  }
  for (const layer of [...state.doc.layers].reverse()) {
    const name = layer.name;
    const pick = input("radio", name === state.layer, { name: "pencil-layer", title: "draw on this layer" });
    pick.addEventListener("change", () => ((state.layer = name), refreshNormals(), draw()));
    const visible = input("checkbox", layer.visible ?? true, { title: "visible" });
    visible.addEventListener("change", () => apply({ type: "set_layer_visible", params: { name, visible: visible.checked } }));
    const opacity = input("range", layer.opacity ?? 255, { min: 0, max: 255, title: "opacity" });
    opacity.addEventListener("change", () => apply({ type: "set_layer_opacity", params: { name, opacity: Number(opacity.value) } }));
    row(rows, pick, visible, opacity, name);
  }
}

function refreshNormals() {
  const authored = state.layer !== null && attempt(() => viewer.has_authored_normals(state.layer)) === true;
  $("normals-clear").disabled = !authored;
}

function refreshPalette() {
  const swatches = $("swatches");
  swatches.replaceChildren();
  for (const color of [...(state.doc.palette ?? []), "#00000000"]) {
    const b = Object.assign(document.createElement("button"), { className: "swatch", title: color === "#00000000" ? "eraser" : color });
    b.style.background = color === "#00000000" ? "transparent" : color;
    b.setAttribute("aria-pressed", String(color === state.color));
    b.addEventListener("click", () => ((state.color = color), refreshPalette()));
    swatches.append(b);
  }
}

// Every light control commits the whole `Lights` object as one `set_lights` op, so one change is one undo step.
function refreshLights() {
  const lights = structuredClone(state.doc.lights ?? {});
  lights.ambient ??= 64;
  lights.bands ??= 0;
  lights.points ??= [];
  lights.key ??= null;
  const rows = $("light-rows");
  rows.replaceChildren();
  const commit = () => apply({ type: "set_lights", params: { lights } });
  const num = (obj, key, min, max) => {
    const el = input("number", obj[key], { min, max, step: 1 });
    el.addEventListener("change", () => ((obj[key] = Number(el.value)), commit()));
    return el;
  };
  const color = (obj) => {
    const el = input("color", rgb(obj.color));
    el.addEventListener("change", () => ((obj.color = withAlpha(el.value, obj.color)), commit()));
    return el;
  };
  row(rows, labelled("ambient", num(lights, "ambient", 0, 255)), labelled("bands", num(lights, "bands", 0, 16)));
  const keyOn = input("checkbox", lights.key !== null);
  keyOn.addEventListener("change", () => {
    lights.key = keyOn.checked ? { direction: [-1, 1, 1], color: "#ffffffff", intensity: 255 } : null;
    commit();
  });
  const keyRow = row(rows, labelled("key light", keyOn));
  if (lights.key) {
    const d = lights.key.direction;
    keyRow.append(labelled("x", num(d, 0, -255, 255)), labelled("y", num(d, 1, -255, 255)), labelled("z", num(d, 2, -255, 255)),
      color(lights.key), labelled("intensity", num(lights.key, "intensity", 0, 255)));
  }
  lights.points.forEach((p, i) => {
    const remove = Object.assign(document.createElement("button"), { textContent: "Remove" });
    remove.addEventListener("click", () => (lights.points.splice(i, 1), commit()));
    row(rows, `point ${i + 1}`, labelled("x", num(p, "x", -4096, 4096)), labelled("y", num(p, "y", -4096, 4096)),
      labelled("height", num(p, "height", 0, 65535)), labelled("radius", num(p, "radius", 0, 65535)), color(p),
      labelled("intensity", num(p, "intensity", 0, 255)), remove);
  });
  const add = Object.assign(document.createElement("button"), { textContent: "Add point light" });
  add.addEventListener("click", () => {
    const { width, height } = state.doc;
    lights.points.push({ x: width >> 1, y: height >> 1, height: 8, radius: Math.max(width, height), color: "#ffffffff", intensity: 255 });
    commit();
  });
  row(rows, add);
}

function refresh() {
  state.doc = attempt(() => JSON.parse(viewer.info()));
  if (!state.doc) return;
  $("title").textContent = `${state.doc.width}×${state.doc.height}, ${state.doc.frames.length} frames`;
  $("frame").max = state.doc.frames.length - 1;
  state.frame = Math.min(state.frame, state.doc.frames.length - 1);
  const tag = $("tag").value;
  $("tag").replaceChildren(new Option("all frames", ""), ...(state.doc.tags ?? []).map((t) => new Option(t.name, t.name, false, t.name === tag)));
  refreshLayers();
  refreshNormals();
  refreshPalette();
  refreshPresets();
  refreshLights();
  draw();
}

// Pencil: collect one stroke, then apply it as a single `set_pixels` op on pointer-up.
function cell(event) {
  const r = $("canvas").getBoundingClientRect();
  const x = Math.floor((event.clientX - r.left) / state.zoom);
  const y = Math.floor((event.clientY - r.top) / state.zoom);
  return x >= 0 && y >= 0 && x < state.doc.width && y < state.doc.height ? { x, y } : null;
}

$("canvas").addEventListener("pointerdown", (e) => {
  if (!state.doc || state.layer === null) return;
  $("canvas").setPointerCapture(e.pointerId);
  state.stroke = new Map();
  paint(e);
});
$("canvas").addEventListener("pointermove", (e) => state.stroke && paint(e));
$("canvas").addEventListener("pointerup", () => {
  const stroke = state.stroke;
  state.stroke = null;
  if (stroke?.size) apply({ type: "set_pixels", params: { layer: state.layer, frame: state.frame, pixels: [...stroke.values()] } });
});

function paint(e) {
  const at = cell(e);
  if (!at) return;
  state.stroke.set(`${at.x},${at.y}`, { ...at, color: state.color });
  const ctx = $("canvas").getContext("2d");
  ctx.fillStyle = state.color;
  ctx.fillRect(at.x * state.zoom, at.y * state.zoom, state.zoom, state.zoom);
}

async function save() {
  const count = attempt(() => viewer.prepare_save());
  if (count === undefined || !state.dir) return;
  for (let i = 0; i < count; i++) {
    let dir = state.dir;
    const path = attempt(() => viewer.save_path(i));
    if (path === undefined) return;
    const parts = path.split("/");
    for (const part of parts.slice(0, -1)) dir = await dir.getDirectoryHandle(part, { create: true });
    const file = await (await dir.getFileHandle(parts.at(-1), { create: true })).createWritable();
    const bytes = attempt(() => viewer.save_bytes(i));
    if (bytes === undefined) return;
    await file.write(bytes);
    await file.close();
  }
}

function downloadEdits() {
  const json = attempt(() => viewer.ops_json());
  if (json === undefined) return;
  const a = Object.assign(document.createElement("a"), { href: URL.createObjectURL(new Blob([json], { type: "application/json" })), download: "ops.json" });
  a.click();
  URL.revokeObjectURL(a.href);
}

const undo = () => attempt(() => viewer.undo()) && refresh();
const redo = () => attempt(() => viewer.redo()) && refresh();
$("undo").addEventListener("click", undo);
$("redo").addEventListener("click", redo);
$("save").addEventListener("click", () => save().catch((e) => showError(String(e))));
$("download").addEventListener("click", downloadEdits);
$("play").addEventListener("click", play);
$("lit").addEventListener("change", draw);
$("effects").addEventListener("change", () => {
  attempt(() => (viewer.set_effects($("effects").checked), true));
  draw();
});
$("preview").addEventListener("change", draw);
$("normals-file").addEventListener("change", async (e) => {
  const file = e.target.files[0];
  e.target.value = "";
  if (!file || state.layer === null) return;
  const bytes = new Uint8Array(await file.arrayBuffer());
  if (attempt(() => (viewer.set_layer_normals_png(state.layer, bytes), true))) refresh();
});
$("normals-clear").addEventListener("click", () => {
  if (state.layer !== null && attempt(() => (viewer.clear_layer_normals(state.layer), true))) refresh();
});
$("view-normals").addEventListener("change", draw);
$("show-light-sources").addEventListener("change", draw);
$("zoom").addEventListener("change", () => ((state.zoom = Number($("zoom").value)), draw()));
$("frame").addEventListener("input", () => ((state.frame = Number($("frame").value)), draw()));
$("tag").addEventListener("change", () => state.playing && (play(), play()));
document.addEventListener("keydown", (e) => {
  if (!(e.ctrlKey || e.metaKey) || e.key.toLowerCase() !== "z") return;
  e.preventDefault();
  e.shiftKey ? redo() : undo();
});
