// Small DOM helpers shared by the inspector tabs. No pixel or lighting logic lives here.

export const $ = (id) => document.getElementById(id);

export function el(tag, props = {}, ...children) {
  const node = Object.assign(document.createElement(tag), props);
  node.append(...children.filter((c) => c !== null && c !== undefined && c !== false));
  return node;
}

export const button = (text, onClick, props = {}) => {
  const b = el("button", { type: "button", textContent: text, ...props });
  b.addEventListener("click", onClick);
  return b;
};

/** Byte values (0–255) read as a percentage with the exact engine value beside it. */
export const pct = (v, max = 255) => `${Math.round((v / max) * 100)}% · ${v}`;
export const raw = (unit = "") => (v) => `${v}${unit}`;

/**
 * Labelled range input. `onInput` runs while dragging (live preview), `onChange` once on release (commit).
 * Returns the row element.
 */
export function slider(label, value, { min = 0, max = 255, step = 1, format = (v) => pct(v, max) }, onInput, onChange) {
  const input = el("input", { type: "range", min, max, step, value });
  const out = el("output", { textContent: format(value) });
  input.addEventListener("input", () => {
    out.textContent = format(Number(input.value));
    onInput?.(Number(input.value));
  });
  input.addEventListener("change", () => onChange(Number(input.value)));
  return el("label", { className: "field" }, el("span", { textContent: label }), input, out);
}

export function numberField(label, value, { min, max, step = 1 }, onChange) {
  const input = el("input", { type: "number", min, max, step, value });
  input.addEventListener("change", () => onChange(Number(input.value)));
  return el("label", { className: "field" }, el("span", { textContent: label }), input, el("span"));
}

export function select(label, value, options, onChange) {
  const s = el("select");
  for (const [v, text] of options) s.add(new Option(text, v, false, v === value));
  s.addEventListener("change", () => onChange(s.value));
  return el("label", { className: "field" }, el("span", { textContent: label }), s, el("span"));
}

/** `<input type=color>` has no alpha; the existing alpha byte of `hex` (`#rrggbbaa`) is kept. */
export function colorField(label, hex, onChange) {
  const input = el("input", { type: "color", value: hex.slice(0, 7) });
  input.addEventListener("change", () => onChange(input.value + (hex.length === 9 ? hex.slice(7) : "ff")));
  return el("label", { className: "field" }, el("span", { textContent: label }), input, el("span"));
}

export function checkbox(label, checked, onChange, props = {}) {
  const input = el("input", { type: "checkbox", checked, ...props });
  input.addEventListener("change", () => onChange(input.checked));
  return el("label", { className: "toggle" }, input, label);
}

/** Collapsible section; `enabled` (when given) puts an enable switch in the header. Open state survives redraws. */
const openSections = new Set(["ambient", "key", "points", "color"]);
export function section(id, title, body, enabled) {
  const d = el("details", { className: "section", open: openSections.has(id) });
  d.addEventListener("toggle", () => (d.open ? openSections.add(id) : openSections.delete(id)));
  const summary = el("summary", {}, title);
  if (enabled) {
    const sw = checkbox("on", enabled.value, enabled.onChange);
    sw.addEventListener("click", (e) => e.stopPropagation());
    summary.append(sw);
  }
  d.append(summary, ...body.filter(Boolean));
  return d;
}

export function hint(text) {
  return el("p", { className: "hint", textContent: text });
}

/** Two sliders for an inclusive `[near, far]` range of layer depths; keeps near ≤ far. */
export function depthRange(label, [near, far], onInput, onChange) {
  const fmt = raw();
  let range = [near, far];
  const fix = (i, v) => {
    range = [...range];
    range[i] = v;
    if (range[0] > range[1]) range[1 - i] = v;
    return range;
  };
  return el("div", {},
    slider(`${label} near`, near, { format: fmt }, (v) => onInput(fix(0, v)), (v) => onChange(fix(0, v))),
    slider(`${label} far`, far, { format: fmt }, (v) => onInput(fix(1, v)), (v) => onChange(fix(1, v))));
}

/**
 * Circular azimuth dial (0° = right, counter-clockwise, y up as in the engine). `onInput` while dragging,
 * `onChange` on release; both get whole degrees.
 */
export function dial(azimuth, onInput, onChange) {
  const ns = "http://www.w3.org/2000/svg";
  const svg = document.createElementNS(ns, "svg");
  svg.setAttribute("viewBox", "-52 -52 104 104");
  svg.classList.add("dial");
  svg.setAttribute("role", "slider");
  svg.setAttribute("aria-label", "Key light direction");
  svg.tabIndex = 0;
  const make = (tag, attrs) => {
    const n = document.createElementNS(ns, tag);
    for (const [k, v] of Object.entries(attrs)) n.setAttribute(k, v);
    svg.append(n);
    return n;
  };
  make("circle", { r: 46, fill: "#1b1c20", stroke: "#4a4d55" });
  make("circle", { r: 3, fill: "#8b8d94" });
  const line = make("line", { x1: 0, y1: 0, stroke: "#e0a458", "stroke-width": 2 });
  const knob = make("circle", { r: 7, fill: "#e0a458", stroke: "#1b1308" });
  let angle = azimuth;
  const show = () => {
    const r = (angle * Math.PI) / 180;
    const [x, y] = [Math.cos(r) * 38, -Math.sin(r) * 38];
    line.setAttribute("x2", x);
    line.setAttribute("y2", y);
    knob.setAttribute("cx", x);
    knob.setAttribute("cy", y);
    svg.setAttribute("aria-valuenow", angle);
  };
  const at = (e) => {
    const b = svg.getBoundingClientRect();
    const dx = e.clientX - (b.left + b.width / 2);
    const dy = e.clientY - (b.top + b.height / 2);
    angle = (Math.round((Math.atan2(-dy, dx) * 180) / Math.PI) + 360) % 360;
    show();
  };
  svg.addEventListener("pointerdown", (e) => {
    svg.setPointerCapture(e.pointerId);
    at(e);
    onInput(angle);
  });
  svg.addEventListener("pointermove", (e) => {
    if (!svg.hasPointerCapture(e.pointerId)) return;
    at(e);
    onInput(angle);
  });
  svg.addEventListener("pointerup", () => onChange(angle));
  svg.addEventListener("keydown", (e) => {
    const step = { ArrowLeft: 5, ArrowUp: 5, ArrowRight: -5, ArrowDown: -5 }[e.key];
    if (step === undefined) return;
    e.preventDefault();
    angle = (angle + step + 360) % 360;
    show();
    onChange(angle);
  });
  show();
  return svg;
}

/** Key-light vector ↔ azimuth/elevation in whole degrees. Vectors use a length of about 100 so the integers keep precision. */
export function toDirection(azimuth, elevation) {
  const r = Math.PI / 180;
  const flat = Math.cos(elevation * r);
  const d = [Math.round(flat * Math.cos(azimuth * r) * 100), Math.round(flat * Math.sin(azimuth * r) * 100), Math.round(Math.sin(elevation * r) * 100)];
  return d.every((v) => v === 0) ? [0, 0, 100] : d;
}

export function fromDirection([x, y, z]) {
  const deg = 180 / Math.PI;
  return {
    azimuth: (Math.round(Math.atan2(y, x) * deg) + 360) % 360,
    elevation: Math.max(0, Math.round(Math.atan2(z, Math.hypot(x, y)) * deg)),
  };
}

/** Palette swatch button; `color` is `#rrggbbaa`, fully transparent means "eraser". */
export function swatch(color, pressed, onClick, title = color) {
  const clear = color.endsWith("00");
  const b = button("", onClick, { className: clear ? "swatch eraser" : "swatch", title: clear ? "transparent / eraser" : title });
  if (!clear) b.style.background = color;
  b.setAttribute("aria-pressed", String(pressed));
  return b;
}
