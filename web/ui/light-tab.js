// Light tab: ambient, key light (direction dial + elevation), point lights. Every control previews while it moves
// (`app.editLights(fn, false)`) and commits one `set_lights` op on release (`app.editLights(fn, true)`).
import { $, button, checkbox, colorField, dial, el, fromDirection, hint, numberField, raw, section, slider, toDirection } from "./controls.js";

export function renderLightTab(app) {
  const tab = $("tab-light");
  tab.replaceChildren();
  if (!app.state.doc) return void tab.append(hint("Open a sprite to light it."));
  const lights = app.lights();
  const { width, height } = app.state.doc;
  const side = Math.max(width, height);
  const live = (fn) => (v) => app.editLights((l) => fn(l, v), false);
  const commit = (fn) => (v) => app.editLights((l) => fn(l, v), true);
  const both = (fn) => [live(fn), commit(fn)];

  tab.append(section("ambient", "Ambient", [
    slider("Ambient", lights.ambient, {}, ...both((l, v) => (l.ambient = v))),
    hint("Light every pixel receives before key and point lights."),
  ]));

  const key = lights.key;
  const keyBody = [];
  if (key) {
    const { azimuth, elevation } = fromDirection(key.direction);
    let az = azimuth;
    let elv = elevation;
    const dir = (l) => (l.key.direction = toDirection(az, elv));
    const readout = el("output", { className: "muted", textContent: `${az}° · elevation ${elv}° · [${key.direction.join(", ")}]` });
    keyBody.push(
      el("div", { className: "dial-row" },
        dial(az, (v) => ((az = v), app.editLights(dir, false)), (v) => ((az = v), app.editLights(dir, true))),
        el("div", {}, hint("Drag the dial to aim the light. 0° comes from the right, 90° from above."), readout)),
      slider("Elevation", elevation, { min: 0, max: 90, format: raw("°") },
        (v) => ((elv = v), app.editLights(dir, false)), (v) => ((elv = v), app.editLights(dir, true))),
      slider("Intensity", key.intensity, {}, ...both((l, v) => (l.key.intensity = v))),
      colorField("Colour", key.color, commit((l, v) => (l.key.color = v))),
    );
  }
  tab.append(section("key", "Key light", keyBody, {
    value: key !== null,
    onChange: (on) => app.editLights((l) => (l.key = on ? structuredClone(app.state.defaults.key) : null), true),
  }));

  const pointBody = [hint("Drag a light or its radius ring on the canvas with the Move tool (V).")];
  lights.points.forEach((p, i) => {
    pointBody.push(el("div", { className: "card" },
      el("header", {}, el("span", { className: "name", textContent: `Point ${i + 1}` }),
        button("Remove", () => app.editLights((l) => l.points.splice(i, 1), true))),
      numberField("x", p.x, { min: -4096, max: 4096 }, commit((l, v) => (l.points[i].x = v))),
      numberField("y", p.y, { min: -4096, max: 4096 }, commit((l, v) => (l.points[i].y = v))),
      slider("Height", p.height, { max: Math.max(64, side * 2, p.height), format: raw(" px") }, ...both((l, v) => (l.points[i].height = v))),
      slider("Radius", p.radius, { max: Math.max(256, side * 4, p.radius), format: raw(" px") }, ...both((l, v) => (l.points[i].radius = v))),
      slider("Intensity", p.intensity, {}, ...both((l, v) => (l.points[i].intensity = v))),
      colorField("Colour", p.color, commit((l, v) => (l.points[i].color = v)))));
  });
  pointBody.push(button("Add point light", () => app.editLights((l) => l.points.push({
    x: width >> 1, y: height >> 1, height: Math.max(2, side >> 2), radius: side, color: "#ffffffff", intensity: 255,
  }), true)));
  tab.append(section("points", `Point lights (${lights.points.length})`, pointBody));

  tab.append(el("p", { className: "hint" }, checkbox("Show light gizmos", app.state.gizmos, (on) => app.setGizmos(on))));
}
