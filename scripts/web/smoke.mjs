// Headless smoke test of the browser viewer over the Chrome DevTools protocol (Node 22+, no packages).
// Run through scripts/web/smoke.sh, which serves the repository and starts headless Chrome.
const [port, url] = process.argv.slice(2); // Chrome debugging port, viewer URL
const targets = await (await fetch(`http://127.0.0.1:${port}/json/list`)).json();
const ws = new WebSocket(targets.find((t) => t.type === "page").webSocketDebuggerUrl);
await new Promise((r) => ws.addEventListener("open", r));
let id = 0;
const pending = new Map();
const problems = [];
ws.addEventListener("message", (m) => {
  const msg = JSON.parse(m.data);
  if (msg.id && pending.has(msg.id)) { pending.get(msg.id)(msg); pending.delete(msg.id); return; }
  if (msg.method === "Runtime.exceptionThrown") problems.push("exception: " + JSON.stringify(msg.params.exceptionDetails.exception?.description ?? msg.params.exceptionDetails.text));
  if (msg.method === "Runtime.consoleAPICalled" && ["error", "warning"].includes(msg.params.type)) problems.push("console." + msg.params.type + ": " + msg.params.args.map((a) => a.value ?? a.description).join(" "));
  if (msg.method === "Log.entryAdded" && msg.params.entry.level === "error") problems.push("log: " + msg.params.entry.text + " " + (msg.params.entry.url ?? ""));
});
const send = (method, params = {}) => new Promise((r) => { const i = ++id; pending.set(i, r); ws.send(JSON.stringify({ id: i, method, params })); });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const js = async (expr) => { const r = await send("Runtime.evaluate", { expression: expr, awaitPromise: true, returnByValue: true }); if (r.result.exceptionDetails) throw new Error(JSON.stringify(r.result.exceptionDetails)); return r.result.result.value; };
let failures = 0;
const check = (name, ok, detail = "") => {
  if (!ok) failures++;
  console.log(`${ok ? "PASS" : "FAIL"} ${name}${detail ? " — " + detail : ""}`);
};
const err = () => js(`document.getElementById("error").textContent`);
const mouse = async (type, x, y, buttons = 1) => send("Input.dispatchMouseEvent", { type, x, y, button: "left", buttons, clickCount: 1 });

await send("Runtime.enable"); await send("Log.enable"); await send("Page.enable");
await send("Network.enable"); await send("Network.setCacheDisabled", { cacheDisabled: true });
await send("Emulation.setDeviceMetricsOverride", { width: 1400, height: 900, deviceScaleFactor: 1, mobile: false });
await send("Page.navigate", { url }); await sleep(2500);
check("page loads without error text", (await err()) === "", await err());

// Demo open.
await js(`(() => { const s = document.getElementById("demo"); s.value = "clocktower"; s.dispatchEvent(new Event("change")); })()`); await sleep(1500);
check("demo clocktower opens", (await js(`document.getElementById("title").textContent`)).includes("32×24"), await js(`document.getElementById("title").textContent`));
check("no starter lights on a project", await js(`document.getElementById("undo").disabled`));
check("effects tab lists cinematic blocks", await js(`["Shadows","Light shafts","Emissive bloom","Depth haze","Dust motes"].every(t => document.getElementById("tab-effects").textContent.includes(t))`));

// Toggle a block in the Effects tab => one undoable op.
await js(`(() => { const sec = [...document.querySelectorAll("#tab-effects details")].find(d => d.textContent.startsWith("Dust motes")); const cb = sec.querySelector("summary input"); cb.click(); })()`); await sleep(400);
check("toggling dust is undoable", !(await js(`document.getElementById("undo").disabled`)), await err());
await js(`document.getElementById("undo").click()`); await sleep(300);
check("undo restores", await js(`document.getElementById("undo").disabled`), await err());

// Import aseprite through the file input.
await js(`(async () => { const b = await (await fetch("../crates/io/tests/fixtures/aseprite/generated-rgba.aseprite")).arrayBuffer(); const dt = new DataTransfer(); dt.items.add(new File([b], "generated-rgba.aseprite")); const i = document.getElementById("open-file"); i.files = dt.files; i.dispatchEvent(new Event("change")); })()`); await sleep(1200);
check("aseprite opens", (await js(`document.getElementById("title").textContent`)).startsWith("generated-rgba"), await err());
check("starter lighting notice", (await js(`document.getElementById("notice").textContent`)).includes("overcast"));
check("starter lights are undoable", !(await js(`document.getElementById("undo").disabled`)));

// Add a point light and drag it on the canvas with the Move tool.
await js(`[...document.querySelectorAll("#tab-light button")].find(b => b.textContent === "Add point light").click()`); await sleep(400);
const before = await js(`JSON.stringify(document.getElementById("tab-light").querySelector('input[type=number]').value)`);
const rect = await js(`(() => { const r = document.getElementById("canvas").getBoundingClientRect(); return [r.left, r.top, r.width, r.height]; })()`);
const zoom = await js(`Number(document.getElementById("zoom").value)`);
const cx = rect[0] + (3 + 0.5) * zoom, cy = rect[1] + (3 + 0.5) * zoom; // 6x6 sprite → light at (3,3)
await mouse("mouseMoved", cx, cy, 0); await mouse("mousePressed", cx, cy); await mouse("mouseMoved", cx - 2 * zoom, cy - 2 * zoom); await mouse("mouseReleased", cx - 2 * zoom, cy - 2 * zoom, 0); await sleep(500);
const after = await js(`document.getElementById("tab-light").querySelector('input[type=number]').value`);
check("dragging a light moves it", after === "1", `x ${before} -> ${after}; ${await err()}`);

// Key light dial via keyboard, elevation readout.
await js(`(() => { const d = document.querySelector("#tab-light .dial"); d.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowLeft", bubbles: true })); })()`); await sleep(400);
check("dial changes key direction", (await err()) === "", await err());

// Pencil stroke.
await js(`document.querySelector('[data-tool="pencil"]').click()`);
await mouse("mousePressed", rect[0] + 0.5 * zoom, rect[1] + 0.5 * zoom); await mouse("mouseReleased", rect[0] + 0.5 * zoom, rect[1] + 0.5 * zoom, 0); await sleep(400);
check("pencil stroke applies", (await err()) === "", await err());
const ops = await js(`(() => { let out; const a = HTMLAnchorElement.prototype.click; HTMLAnchorElement.prototype.click = function () { out = this.download; }; document.getElementById("download").click(); HTMLAnchorElement.prototype.click = a; return out; })()`);
check("export edit ops downloads ops.json", ops === "ops.json");

// Exports.
const names = await js(`(() => { const got = []; const a = HTMLAnchorElement.prototype.click; HTMLAnchorElement.prototype.click = function () { got.push(this.download); }; for (const id of ["export-frame","export-sheet","export-normals"]) document.getElementById(id).click(); HTMLAnchorElement.prototype.click = a; return got; })()`);
check("exports produce files", JSON.stringify(names) === JSON.stringify(["generated-rgba-frame1@1x.png", "flat.png", "export.json", "normals.png"]), JSON.stringify(names) + " " + (await err()));

// PNG + palette import, then a palette on its own.
await js(`(async () => { const c = new OffscreenCanvas(8, 8); const g = c.getContext("2d"); g.fillStyle = "#c83030"; g.fillRect(2, 2, 4, 4); const png = await c.convertToBlob(); const dt = new DataTransfer(); dt.items.add(new File([png], "hero.png")); dt.items.add(new File(["ff0000\\n202020\\n"], "two.hex")); const i = document.getElementById("open-file"); i.files = dt.files; i.dispatchEvent(new Event("change")); })()`); await sleep(1200);
check("png + palette opens", (await js(`document.getElementById("title").textContent`)).startsWith("hero"), await err());
check("palette applied", (await js(`document.querySelectorAll("#tab-effects .swatches")[0].children.length`)) === 3);
await js(`(async () => { const c = new OffscreenCanvas(4, 4); c.getContext("2d"); const png = await c.convertToBlob(); const dt = new DataTransfer(); dt.items.add(new File([png], "bare.png")); const i = document.getElementById("open-file"); i.files = dt.files; i.dispatchEvent(new Event("change")); })()`); await sleep(1000);
check("no-palette notice", (await js(`document.getElementById("notice").textContent`)).includes("No palette"));
await js(`(() => { const dt = new DataTransfer(); dt.items.add(new File(["GIMP Palette\\n255 0 0\\n0 0 255\\n"], "p.gpl")); const i = document.getElementById("palette-file"); i.files = dt.files; i.dispatchEvent(new Event("change")); })()`); await sleep(600);
check("palette file loads as an op", (await js(`document.getElementById("notice").textContent`)).includes("Loaded 2 colours"), await err());

// Ramp save, snap select, layer flag chip.
await js(`(() => { const t = document.getElementById("tab-effects"); const name = t.querySelector('input[type=text]'); name.value = "reds"; name.dispatchEvent(new Event("input")); })()`);
for (let k = 0; k < 2; k++) await js(`(() => { const card = [...document.querySelectorAll("#tab-effects .card")].find(c => c.textContent.includes("New / edit ramp")); card.querySelectorAll(".swatches")[0].children[${0}].click(); })()`);
await js(`(() => { const card = [...document.querySelectorAll("#tab-effects .card")].find(c => c.textContent.includes("New / edit ramp")); [...card.querySelectorAll("button")].find(b => b.textContent === "Save ramp").click(); })()`); await sleep(400);
check("ramp saved", (await js(`document.getElementById("tab-effects").textContent`)).includes("reds"), await err());
await js(`(() => { const s = [...document.querySelectorAll("#tab-effects select")][0]; s.value = "ramp"; s.dispatchEvent(new Event("change")); })()`); await sleep(400);
check("snap = ramp applies", (await err()) === "", await err());
await js(`[...document.querySelectorAll("#tab-layers .chip")].find(c => c.textContent === "Emissive").click()`); await sleep(400);
check("layer flag chip applies", (await js(`[...document.querySelectorAll("#tab-layers .chip")].find(c => c.textContent === "Emissive").getAttribute("aria-pressed")`)) === "true", await err());

// Keyboard shortcuts.
await send("Input.dispatchKeyEvent", { type: "keyDown", key: "i", text: "i" }); await sleep(100);
check("I selects eyedropper", await js(`document.querySelector('[data-tool="pick"]').getAttribute("aria-pressed")`) === "true");
await send("Input.dispatchKeyEvent", { type: "keyDown", key: "z", modifiers: 2 }); await sleep(300);
check("Ctrl+Z undoes the flag", (await js(`[...document.querySelectorAll("#tab-layers .chip")].find(c => c.textContent === "Emissive").getAttribute("aria-pressed")`)) === "false");

console.log(problems.length ? "CONSOLE PROBLEMS:\n" + problems.join("\n") : "no console errors or exceptions");
ws.close();
process.exit(problems.length || failures ? 1 : 0);
