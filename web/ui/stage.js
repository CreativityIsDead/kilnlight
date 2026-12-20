// Stage: draws the current frame at integer zoom, light gizmos, pan/zoom, and the Move / Pencil / Eyedropper
// tools. Light drags preview with `preview_lights` and commit one `set_lights` op on release; a pencil stroke is
// one `set_pixels` op.
import { $ } from "./controls.js";

export const MIN_ZOOM = 1;
export const MAX_ZOOM = 16;
const HIT_PX = 9; // screen pixels around a light centre or radius ring that start a drag

export function frameBytes(app) {
  const { viewer, state } = app;
  if (state.view === "normals" && state.layer !== null) return viewer.normals_frame_rgba(state.layer, state.frame);
  const lit = state.view === "lit";
  if (lit && state.live) return viewer.preview_lights(state.frame, JSON.stringify(state.live));
  if (lit && state.compare && state.preset) return viewer.preview_frame(state.frame, state.preset);
  return viewer.frame(state.frame, lit);
}

export function draw(app) {
  const { state } = app;
  const canvas = $("canvas");
  $("empty").hidden = state.doc !== null;
  canvas.hidden = state.doc === null;
  if (!state.doc) return;
  const { width, height } = state.doc;
  const bytes = app.attempt(() => frameBytes(app));
  if (!bytes) return;
  const tile = new OffscreenCanvas(width, height);
  tile.getContext("2d").putImageData(new ImageData(new Uint8ClampedArray(bytes), width, height), 0, 0);
  canvas.width = width * state.zoom;
  canvas.height = height * state.zoom;
  canvas.style.transform = `translate(calc(-50% + ${state.pan.x}px), calc(-50% + ${state.pan.y}px))`;
  const ctx = canvas.getContext("2d");
  ctx.imageSmoothingEnabled = false;
  ctx.drawImage(tile, 0, 0, canvas.width, canvas.height);
  if (gizmosVisible(state)) drawGizmos(ctx, state);
  $("frame").value = state.frame;
  $("frame-label").textContent = `${state.frame + 1} / ${state.doc.frames.length} · ${state.doc.frames[state.frame].duration_ms} ms`;
}

const gizmosVisible = (s) => s.gizmos && s.view === "lit" && !(s.compare && s.preset);
const lightsShown = (s) => s.live ?? s.doc.lights;

function drawGizmos(ctx, state) {
  const z = state.zoom;
  const { width, height } = state.doc;
  ctx.save();
  for (const [i, p] of (lightsShown(state).points ?? []).entries()) {
    const cx = Math.max(0, Math.min(width * z, (p.x + 0.5) * z));
    const cy = Math.max(0, Math.min(height * z, (p.y + 0.5) * z));
    const active = state.drag?.light === i;
    ctx.beginPath();
    ctx.arc(cx, cy, p.radius * z, 0, Math.PI * 2);
    ctx.setLineDash([6, 4]);
    ctx.lineWidth = active ? 2 : 1;
    ctx.strokeStyle = "rgba(0,0,0,0.9)";
    ctx.stroke();
    ctx.lineDashOffset = 5;
    ctx.strokeStyle = active ? "#e0a458" : "rgba(255,255,255,0.7)";
    ctx.stroke();
    ctx.setLineDash([]);
    ctx.beginPath();
    ctx.arc(cx, cy, 7, 0, Math.PI * 2);
    ctx.fillStyle = p.color;
    ctx.fill();
    ctx.lineWidth = 2;
    ctx.strokeStyle = active ? "#e0a458" : "#000";
    ctx.stroke();
    ctx.font = "bold 11px system-ui, sans-serif";
    ctx.lineWidth = 3;
    ctx.strokeStyle = "#000";
    ctx.strokeText(String(i + 1), cx + 9, cy - 8);
    ctx.fillStyle = "#fff";
    ctx.fillText(String(i + 1), cx + 9, cy - 8);
  }
  ctx.restore();
}

/** Document position under the pointer, fractional (pixel `x` spans `x .. x + 1`). */
function docPoint(app, e) {
  const r = $("canvas").getBoundingClientRect();
  return { x: (e.clientX - r.left) / app.state.zoom, y: (e.clientY - r.top) / app.state.zoom };
}

function cellAt(app, e) {
  const { x, y } = docPoint(app, e);
  const [cx, cy] = [Math.floor(x), Math.floor(y)];
  const { width, height } = app.state.doc;
  return cx >= 0 && cy >= 0 && cx < width && cy < height ? { x: cx, y: cy } : null;
}

/** `{ light, mode: "move" | "radius" }` for the topmost light handle under the pointer, else null. */
function hitLight(app, e) {
  const { state } = app;
  if (!state.doc || !gizmosVisible(state)) return null;
  const at = docPoint(app, e);
  const tol = HIT_PX / state.zoom;
  const points = lightsShown(state).points ?? [];
  for (let i = points.length - 1; i >= 0; i--) {
    const p = points[i];
    const cx = Math.max(0, Math.min(state.doc.width, p.x + 0.5));
    const cy = Math.max(0, Math.min(state.doc.height, p.y + 0.5));
    const d = Math.hypot(at.x - cx, at.y - cy);
    if (d <= tol) return { light: i, mode: "move" };
    if (Math.abs(d - p.radius) <= tol) return { light: i, mode: "radius" };
  }
  return null;
}

export function setZoom(app, zoom, anchor) {
  const { state } = app;
  const next = Math.max(MIN_ZOOM, Math.min(MAX_ZOOM, Math.round(zoom)));
  if (next === state.zoom) return;
  if (anchor) {
    // Keep the document point under the cursor in place.
    const r = $("canvas").getBoundingClientRect();
    const dx = anchor.clientX - (r.left + r.width / 2);
    const dy = anchor.clientY - (r.top + r.height / 2);
    state.pan.x += dx - (dx * next) / state.zoom;
    state.pan.y += dy - (dy * next) / state.zoom;
  }
  state.zoom = next;
  $("zoom").value = String(next);
  app.draw();
}

export function fitZoom(app) {
  const { state } = app;
  if (!state.doc) return;
  const v = $("viewport").getBoundingClientRect();
  const fit = Math.floor(Math.min((v.width - 48) / state.doc.width, (v.height - 48) / state.doc.height));
  state.pan = { x: 0, y: 0 };
  state.zoom = 0;
  setZoom(app, Math.max(MIN_ZOOM, Math.min(MAX_ZOOM, fit || 1)));
}

function pickColor(app, e) {
  const at = cellAt(app, e);
  if (!at) return;
  const bytes = app.attempt(() => app.viewer.frame(app.state.frame, false));
  if (!bytes) return;
  const i = (at.y * app.state.doc.width + at.x) * 4;
  const hex = [...bytes.slice(i, i + 4)].map((b) => b.toString(16).padStart(2, "0")).join("");
  app.setColor(bytes[i + 3] === 0 ? "#00000000" : `#${hex}`);
}

function paint(app, e) {
  const at = cellAt(app, e);
  const { state } = app;
  if (!at) return;
  state.drag.stroke.set(`${at.x},${at.y}`, { ...at, color: state.color });
  const ctx = $("canvas").getContext("2d");
  const z = state.zoom;
  if (state.color.endsWith("00")) ctx.clearRect(at.x * z, at.y * z, z, z);
  else {
    ctx.fillStyle = state.color;
    ctx.fillRect(at.x * z, at.y * z, z, z);
  }
}

export function installStage(app) {
  const { state } = app;
  const vp = $("viewport");

  vp.addEventListener("pointerdown", (e) => {
    if (!state.doc) return;
    vp.setPointerCapture(e.pointerId);
    const panning = e.button === 1 || state.space || (state.tool === "move" && !hitLight(app, e));
    if (panning) {
      state.drag = { kind: "pan", x: e.clientX, y: e.clientY, pan: { ...state.pan } };
      vp.classList.add("panning");
      return;
    }
    if (state.tool === "move") {
      const hit = hitLight(app, e);
      state.drag = { kind: "light", ...hit };
      state.live = structuredClone(app.lights());
      vp.classList.add("dragging");
      app.draw();
    } else if (state.tool === "pick") {
      pickColor(app, e);
    } else if (state.tool === "pencil") {
      if (state.layer === null) return app.error("E_NO_LAYER", "no layer to paint on", "pick a layer in the Layers tab");
      state.drag = { kind: "stroke", stroke: new Map() };
      paint(app, e);
    }
  });

  vp.addEventListener("pointermove", (e) => {
    if (state.doc) {
      const at = cellAt(app, e);
      $("cursor-label").textContent = at ? `x ${at.x}, y ${at.y}` : "";
    }
    const d = state.drag;
    if (!d) {
      vp.classList.toggle("over-light", state.tool === "move" && !state.space && hitLight(app, e) !== null);
      return;
    }
    if (d.kind === "pan") {
      state.pan = { x: d.pan.x + e.clientX - d.x, y: d.pan.y + e.clientY - d.y };
      $("canvas").style.transform = `translate(calc(-50% + ${state.pan.x}px), calc(-50% + ${state.pan.y}px))`;
    } else if (d.kind === "light") {
      const at = docPoint(app, e);
      const p = state.live.points[d.light];
      if (d.mode === "move") {
        p.x = Math.floor(at.x);
        p.y = Math.floor(at.y);
      } else {
        p.radius = Math.min(65535, Math.round(Math.hypot(at.x - (p.x + 0.5), at.y - (p.y + 0.5))));
      }
      app.draw();
    } else if (d.kind === "stroke") {
      paint(app, e);
    } else if (state.tool === "pick" && e.buttons) {
      pickColor(app, e);
    }
  });

  const end = () => {
    const d = state.drag;
    state.drag = null;
    vp.classList.remove("panning", "dragging");
    if (!d) return;
    if (d.kind === "light") {
      const lights = state.live;
      state.live = null;
      app.apply({ type: "set_lights", params: { lights } });
    } else if (d.kind === "stroke" && d.stroke.size) {
      app.apply({ type: "set_pixels", params: { layer: state.layer, frame: state.frame, pixels: [...d.stroke.values()] } });
    }
  };
  vp.addEventListener("pointerup", end);
  vp.addEventListener("pointercancel", () => {
    // An interrupted drag changes nothing.
    state.drag = null;
    state.live = null;
    vp.classList.remove("panning", "dragging");
    app.draw();
  });

  vp.addEventListener("wheel", (e) => {
    if (!state.doc) return;
    e.preventDefault();
    setZoom(app, state.zoom + (e.deltaY < 0 ? 1 : -1), e);
  }, { passive: false });
}
