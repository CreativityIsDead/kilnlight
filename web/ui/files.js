// Opening (files, folders, drag-and-drop, demos), saving and downloads. Bytes go to `Viewer`; nothing is decoded here.
import { $ } from "./controls.js";

export const DEMOS = ["walker", "crate", "night", "conservatory", "clocktower"];
const PALETTE_EXT = /\.(gpl|hex|json)$/i;
const ASE_EXT = /\.(aseprite|ase)$/i;
const MANIFEST = "project.kiln.json";

const bytesOf = async (file) => new Uint8Array(await file.arrayBuffer());

/** Opens a project from `[relative path, File|Response]` pairs (the manifest among them). */
export async function openProject(app, entries, name) {
  const { viewer } = app;
  let manifest = null;
  for (const [path, file] of entries) {
    if (path === MANIFEST) manifest = await file.text();
    else viewer.add_file(path, new Uint8Array(await file.arrayBuffer()));
  }
  if (manifest === null) {
    app.error("E_READ", `no ${MANIFEST} in that folder`, "pick the project folder itself");
    return false;
  }
  return app.opened(() => viewer.open(manifest), { name, imported: false });
}

/**
 * Loose files: an `.aseprite` opens as a new project; a `.png` opens as a new project, using a palette file dropped
 * with it; a palette file alone replaces the open project's palette (one undo step).
 */
export async function openLoose(app, files) {
  const ase = files.find((f) => ASE_EXT.test(f.name));
  const png = files.find((f) => /\.png$/i.test(f.name));
  const palette = files.find((f) => PALETTE_EXT.test(f.name) && f.name !== MANIFEST);
  if (files.some((f) => f.name === MANIFEST)) {
    return app.error("E_READ", `${MANIFEST} needs its layer files`, "drop or open the whole project folder instead");
  }
  if (ase) return app.opened(async () => app.viewer.open_aseprite(await bytesOf(ase)), { name: ase.name, imported: true });
  if (png) {
    const text = palette ? await palette.text() : undefined;
    const bytes = await bytesOf(png);
    return app.opened(() => app.viewer.open_png(bytes, palette?.name, text), { name: png.name, imported: true });
  }
  if (palette) return loadPalette(app, palette);
  app.error("E_UNKNOWN_FORMAT", "nothing to open in that selection", "use .aseprite, .ase, .png, .gpl, .hex, .json or a project folder");
}

export async function loadPalette(app, file) {
  if (!app.state.doc) return app.error("E_NOT_OPEN", "no project is open", "open a sprite first, then load its palette");
  const text = await file.text();
  const count = app.attempt(() => app.viewer.load_palette(file.name, text));
  if (count !== undefined) {
    app.notice(`Loaded ${count} colours from ${file.name}. Undo (Ctrl+Z) restores the previous palette.`);
    app.refresh();
  }
}

/** A dropped folder becomes `[path relative to that folder, File]` pairs. */
async function folderEntries(dir) {
  const out = [];
  const walk = async (entry, prefix) => {
    if (entry.isFile) return void out.push([prefix + entry.name, await new Promise((ok, fail) => entry.file(ok, fail))]);
    const reader = entry.createReader();
    for (;;) {
      const batch = await new Promise((ok, fail) => reader.readEntries(ok, fail));
      if (!batch.length) return;
      for (const child of batch) await walk(child, entry === dir ? "" : `${prefix}${entry.name}/`);
    }
  };
  await walk(dir, "");
  return out;
}

export function installDrop(app) {
  const vp = $("viewport");
  let depth = 0;
  const show = (on) => ($("drop").hidden = !on);
  vp.addEventListener("dragenter", (e) => (e.preventDefault(), depth++, show(true)));
  vp.addEventListener("dragover", (e) => e.preventDefault());
  vp.addEventListener("dragleave", () => --depth <= 0 && ((depth = 0), show(false)));
  vp.addEventListener("drop", async (e) => {
    e.preventDefault();
    depth = 0;
    show(false);
    const entries = [...e.dataTransfer.items].map((i) => i.webkitGetAsEntry?.()).filter(Boolean);
    if (entries.length === 1 && entries[0].isDirectory) {
      return openProject(app, await folderEntries(entries[0]), entries[0].name);
    }
    await openLoose(app, [...e.dataTransfer.files]);
  });
}

async function walkHandle(dir, prefix, out) {
  for await (const [name, handle] of dir.entries()) {
    if (handle.kind === "directory") await walkHandle(handle, `${prefix}${name}/`, out);
    else out.push([`${prefix}${name}`, await handle.getFile()]);
  }
  return out;
}

export function installOpen(app) {
  $("open-file").addEventListener("change", async (e) => {
    const files = [...e.target.files];
    e.target.value = "";
    if (files.length) await openLoose(app, files);
  });
  $("open").addEventListener("change", (e) => {
    const files = [...e.target.files];
    e.target.value = "";
    if (!files.length) return;
    const name = files[0].webkitRelativePath.split("/")[0];
    openProject(app, files.map((f) => [f.webkitRelativePath.split("/").slice(1).join("/"), f]), name);
  });
  $("palette-file").addEventListener("change", async (e) => {
    const file = e.target.files[0];
    e.target.value = "";
    if (file) await loadPalette(app, file);
  });
  $("normals-file").addEventListener("change", async (e) => {
    const file = e.target.files[0];
    e.target.value = "";
    if (!file || app.state.layer === null) return;
    const bytes = await bytesOf(file);
    if (app.attempt(() => (app.viewer.set_layer_normals_png(app.state.layer, bytes), true))) app.refresh();
  });
  for (const d of DEMOS) $("demo").add(new Option(d, d));
  $("demo").addEventListener("change", async (e) => {
    const name = e.target.value;
    e.target.value = "";
    if (!name) return;
    const get = async (path) => {
      const r = await fetch(`demos/${name}/${path}`);
      if (!r.ok) throw new Error(`${path}: HTTP ${r.status}`);
      return r;
    };
    try {
      const manifest = await get(MANIFEST);
      const doc = JSON.parse(await manifest.clone().text());
      const paths = doc.layers.flatMap((l) => [l.source, l.normals].filter(Boolean));
      await openProject(app, [[MANIFEST, manifest], ...(await Promise.all(paths.map(async (p) => [p, await get(p)])))], name);
    } catch (err) {
      app.error("E_READ", `could not load demo ${name}: ${err.message}`, "serve the web/ folder over HTTP and check the demo files exist");
    }
  });
  if (window.showDirectoryPicker) {
    $("open-rw").hidden = false;
    $("open-rw").addEventListener("click", async () => {
      const dir = await window.showDirectoryPicker({ mode: "readwrite" }).catch(() => null);
      if (dir && (await openProject(app, await walkHandle(dir, "", []), dir.name))) app.state.dir = dir;
    });
  }
}

function download(name, bytes, type) {
  const a = Object.assign(document.createElement("a"), { href: URL.createObjectURL(new Blob([bytes], { type })), download: name });
  a.click();
  setTimeout(() => URL.revokeObjectURL(a.href), 1000);
}

/** Writes every project file into the open folder, asking for one first when the project came from a file or demo. */
async function save(app) {
  const { viewer, state } = app;
  if (!state.dir) {
    if (!window.showDirectoryPicker) {
      return app.error("E_SAVE_UNSUPPORTED", "this browser cannot write folders",
        "use a Chromium-based browser to save, or Export edit ops (JSON) and apply them with `kilnlight op --ops-file`");
    }
    state.dir = await window.showDirectoryPicker({ mode: "readwrite" }).catch(() => null);
    if (!state.dir) return;
  }
  const count = app.attempt(() => viewer.prepare_save());
  if (count === undefined) return;
  for (let i = 0; i < count; i++) {
    const path = app.attempt(() => viewer.save_path(i));
    const bytes = app.attempt(() => viewer.save_bytes(i));
    if (path === undefined || bytes === undefined) return;
    const parts = path.split("/");
    let dir = state.dir;
    for (const part of parts.slice(0, -1)) dir = await dir.getDirectoryHandle(part, { create: true });
    const file = await (await dir.getFileHandle(parts.at(-1), { create: true })).createWritable();
    await file.write(bytes);
    await file.close();
  }
  app.notice(`Saved ${count} files to ${state.dir.name}/.`);
}

/** Downloads the prepared export files whose names are in `keep`. */
function downloadPrepared(app, count, keep) {
  for (let i = 0; i < count; i++) {
    const path = app.attempt(() => app.viewer.save_path(i));
    if (!keep.includes(path)) continue;
    const bytes = app.attempt(() => app.viewer.save_bytes(i));
    if (bytes) download(path, bytes, path.endsWith(".json") ? "application/json" : "image/png");
  }
}

export function installExport(app) {
  const scale = () => Number($("export-scale").value);
  const menu = $("export-menu");
  const done = () => (menu.open = false);
  const needDoc = () => app.state.doc !== null || (app.error("E_NOT_OPEN", "no project is open", "open a sprite first"), false);
  $("export-frame").addEventListener("click", () => {
    if (!needDoc()) return;
    const bytes = app.attempt(() => app.viewer.frame_png(app.state.frame, true, scale()));
    if (bytes) download(`${app.state.name}-frame${app.state.frame + 1}@${scale()}x.png`, bytes, "image/png");
    done();
  });
  $("export-sheet").addEventListener("click", () => {
    if (!needDoc()) return;
    const count = app.attempt(() => app.viewer.prepare_export(scale(), false));
    if (count !== undefined) downloadPrepared(app, count, $("export-json").checked ? ["flat.png", "export.json"] : ["flat.png"]);
    done();
  });
  $("export-normals").addEventListener("click", () => {
    if (!needDoc()) return;
    const count = app.attempt(() => app.viewer.prepare_export(scale(), true));
    if (count !== undefined) downloadPrepared(app, count, ["normals.png"]);
    done();
  });
  $("save").addEventListener("click", () => {
    done();
    if (needDoc()) save(app).catch((e) => app.error("E_WRITE", String(e), "check folder permissions and try again"));
  });
  $("download").addEventListener("click", () => {
    if (!needDoc()) return;
    const json = app.attempt(() => app.viewer.ops_json());
    if (json !== undefined) download("ops.json", json, "application/json");
    done();
  });
}
