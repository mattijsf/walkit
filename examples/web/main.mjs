// SPDX-License-Identifier: GPL-3.0-or-later
// A page that shows a Winamp skin with walkit's embedding API: one canvas per window, a small
// player of its own, and the pointer passed to the engine.
import { loadWalkit } from "./walkit-web/embed.mjs";
import { unzipAsync } from "./walkit-web/zip.mjs";

// Winamp's own skins, from the Winamp Skin Museum. When a download fails, the page shows the
// original skin of the same kind that ships beside the examples. Winamp's base skin also lies
// under every classic skin: it gives the bitmaps a skin leaves out.
const SKINS = {
  classic: {
    url: "https://r2.webampskins.org/skins/5e4f10275dcb1fb211d4a8b4f1bda236.wsz",
    name: "Winamp Base.wsz",
    fallback: "../skins/walkit-classic.wsz",
  },
  modern: {
    url: "https://r2.webampskins.org/skins/b3fa3160814d1689a3f2bacda72b2926.wal",
    name: "Winamp Modern.wal",
    fallback: "../skins/walkit-modern.wal",
  },
};

// The free fonts that stand in for Windows' Arial and Tahoma, as the engine names them.
const FONTS = ["LiberationSans.ttf", "LiberationSans-Bold.ttf", "DejaVuSansCondensed.ttf", "DejaVuSansCondensed-Bold.ttf"];

const stage = document.getElementById("stage");
const hint = document.getElementById("hint");
const notice = document.getElementById("notice");
const noticeText = document.getElementById("notice-text");
const wasabiInput = document.getElementById("wasabi");
const wasabiBtn = document.getElementById("wasabi-btn");
const wasabiClear = document.getElementById("wasabi-clear");
const drawer = document.getElementById("drawer");
const optionsButton = document.getElementById("options");
const debugButton = document.getElementById("debug");
const logEl = document.getElementById("log");
const windowsInfo = document.getElementById("windows-info");

document.getElementById("notice-close").addEventListener("click", () => (notice.hidden = true));

// Wasabi base helpers: auto-detect, strip any wrapper folder(s), read dropped folders, and remember in IndexedDB.
async function inflateRaw(bytes) {
  const ds = new DecompressionStream("deflate-raw");
  const writer = ds.writable.getWriter();
  writer.write(bytes);
  writer.close();
  return new Uint8Array(await new Response(ds.readable).arrayBuffer());
}

function normPath(p) {
  return p.replace(/\\/g, "/").replace(/^\/+/, "");
}

/** Finds the prefix holding wasabi.xml or xml/system-elements.xml, or null if not a Wasabi base. */
function wasabiRoot(names) {
  const lower = [...names].map((n) => normPath(n).toLowerCase());
  if (lower.some((n) => n === "skin.xml" || n.endsWith("/skin.xml"))) return null;
  for (const marker of ["wasabi.xml", "xml/system-elements.xml"]) {
    if (lower.includes(marker)) return "";
    const hit = lower.filter((n) => n.endsWith(`/${marker}`)).sort((a, b) => a.length - b.length)[0];
    if (hit) return hit.slice(0, -marker.length);
  }
  return null;
}

function stripPrefix(entries, prefix) {
  if (!prefix) return entries;
  const out = new Map();
  for (const [name, data] of entries) {
    const clean = normPath(name);
    if (clean.toLowerCase().startsWith(prefix)) out.set(clean.slice(prefix.length), data);
  }
  return out;
}

function openStore() {
  return new Promise((resolve, reject) => {
    const req = indexedDB.open("walkit-demo", 1);
    req.onupgradeneeded = () => req.result.createObjectStore("kv");
    req.onsuccess = () => resolve(req.result);
    req.onerror = () => reject(req.error);
  });
}

async function idbGet(key) {
  try {
    const db = await openStore();
    return await new Promise((resolve, reject) => {
      const req = db.transaction("kv", "readonly").objectStore("kv").get(key);
      req.onsuccess = () => resolve(req.result ?? null);
      req.onerror = () => reject(req.error);
    });
  } catch {
    return null;
  }
}

async function idbSet(key, value) {
  try {
    const db = await openStore();
    await new Promise((resolve, reject) => {
      const tx = db.transaction("kv", "readwrite");
      if (value == null) tx.objectStore("kv").delete(key);
      else tx.objectStore("kv").put(value, key);
      tx.oncomplete = () => resolve();
      tx.onerror = () => reject(tx.error);
    });
  } catch {
    // private browsing or quota exceeded: keep in memory only
  }
}

async function readDirectoryEntry(dir, prefix = "", out = new Map()) {
  const reader = dir.createReader();
  while (true) {
    const batch = await new Promise((resolve, reject) => reader.readEntries(resolve, reject));
    if (!batch.length) break;
    for (const item of batch) {
      if (item.isDirectory) {
        await readDirectoryEntry(item, `${prefix}${item.name}/`, out);
      } else if (item.isFile) {
        const file = await new Promise((resolve, reject) => item.file(resolve, reject));
        out.set(`${prefix}${item.name}`, new Uint8Array(await file.arrayBuffer()));
      }
    }
  }
  return out;
}

// Debug event stream: keeps the last 500 entries and filters them by kind.
const MAX_ENTRIES = 500;
const VALUELESS = new Set(["play", "pause", "stop", "next", "previous", "eject"]);
const entries = [];
const enabledKinds = new Set(["click", "player", "action", "window", "maki"]);
let lastWindowsSummary = "";

function rowFor(entry) {
  const row = document.createElement("div");
  row.className = `entry ${entry.kind}`;
  const ts = document.createElement("span");
  ts.className = "ts";
  ts.textContent = entry.ts;
  const tag = document.createElement("span");
  tag.className = "tag";
  tag.textContent = entry.kind;
  const msg = document.createElement("span");
  msg.textContent = entry.text;
  row.append(ts, tag, msg);
  return row;
}

function emit(kind, text) {
  const entry = { ts: new Date().toISOString().slice(11, 23), kind, text };
  entries.push(entry);
  if (entries.length > MAX_ENTRIES) entries.shift();
  if (!enabledKinds.has(kind)) return;
  const atBottom = logEl.scrollHeight - logEl.clientHeight - logEl.scrollTop < 24;
  logEl.append(rowFor(entry));
  while (logEl.childElementCount > MAX_ENTRIES) logEl.firstElementChild.remove();
  if (atBottom) logEl.scrollTop = logEl.scrollHeight;
}

function renderLog() {
  logEl.replaceChildren(...entries.filter((e) => enabledKinds.has(e.kind)).map(rowFor));
  logEl.scrollTop = logEl.scrollHeight;
}

function setDebugOpen(open) {
  drawer.hidden = !open;
  debugButton.setAttribute("aria-expanded", String(open));
  if (open) logEl.scrollTop = logEl.scrollHeight;
}

debugButton.addEventListener("click", () => setDebugOpen(drawer.hidden));
document.getElementById("clear-log").addEventListener("click", () => {
  entries.length = 0;
  logEl.replaceChildren();
});
for (const box of drawer.querySelectorAll("input[data-kind]")) {
  box.addEventListener("change", () => {
    if (box.checked) enabledKinds.add(box.dataset.kind);
    else enabledKinds.delete(box.dataset.kind);
    renderLog();
  });
}

function makeDemoAlbumArt() {
  const size = 111;
  const c = document.createElement("canvas");
  c.width = size;
  c.height = size;
  const ctx = c.getContext("2d");
  const bg = ctx.createLinearGradient(0, 0, size, size);
  bg.addColorStop(0, "#1c2434");
  bg.addColorStop(1, "#0d1118");
  ctx.fillStyle = bg;
  ctx.fillRect(0, 0, size, size);
  // vinyl disc
  ctx.fillStyle = "#12151c";
  ctx.beginPath();
  ctx.arc(55.5, 55.5, 44, 0, Math.PI * 2);
  ctx.fill();
  ctx.strokeStyle = "rgba(255,255,255,0.12)";
  ctx.lineWidth = 1;
  for (const r of [42, 36, 30, 24]) {
    ctx.beginPath();
    ctx.arc(55.5, 55.5, r, 0, Math.PI * 2);
    ctx.stroke();
  }
  // center label
  const lbl = ctx.createLinearGradient(36, 36, 75, 75);
  lbl.addColorStop(0, "#f5a623");
  lbl.addColorStop(1, "#d95f16");
  ctx.fillStyle = lbl;
  ctx.beginPath();
  ctx.arc(55.5, 55.5, 17, 0, Math.PI * 2);
  ctx.fill();
  ctx.fillStyle = "#11141a";
  ctx.beginPath();
  ctx.arc(55.5, 55.5, 4, 0, Math.PI * 2);
  ctx.fill();
  ctx.fillStyle = "rgba(255,255,255,0.75)";
  ctx.font = "700 9px system-ui, sans-serif";
  ctx.textAlign = "center";
  ctx.fillText("WALKIT", 55.5, 105);
  const img = ctx.getImageData(0, 0, size, size);
  return { width: size, height: size, rgba: img.data };
}

// The page's player: a fixed playlist and a clock. The engine only shows what it is told.
const tracks = [
  {
    title: "walkit - Example track",
    lengthMs: 215000,
    kbps: 192,
    khz: 44,
    channels: 2,
    decoderName: "walkit Demo Audio Decoder",
    tags: {
      title: "Example track",
      artist: "walkit",
      album: "Skin Engine Demo",
      year: "2026",
      genre: "Demo",
      track: "1",
    },
    art: makeDemoAlbumArt(),
  },
  {
    title: "walkit - Another track",
    lengthMs: 184000,
    kbps: 320,
    khz: 44,
    channels: 2,
    decoderName: "walkit Demo Audio Decoder",
    tags: {
      title: "Another track",
      artist: "walkit",
      album: "Skin Engine Demo",
      year: "2026",
      genre: "Demo",
      track: "2",
    },
    art: null,
  },
];
let lastArtIndex = -1;
const player = {
  status: "stopped",
  index: 0,
  startedAt: 0,
  positionMs: 0,
  volume: 200,
  pan: 0,
  shuffle: false,
  repeat: false,
  eqOn: false,
  preamp: 128,
  bands: new Array(10).fill(128),
};

function positionMs(now) {
  return player.status === "playing" ? player.positionMs + (now - player.startedAt) : player.positionMs;
}

function command(name, value, now = performance.now()) {
  player.positionMs = positionMs(now);
  player.startedAt = now;
  switch (name) {
    case "play": player.status = "playing"; break;
    case "pause": player.status = player.status === "paused" ? "playing" : "paused"; break;
    case "stop": player.status = "stopped"; player.positionMs = 0; break;
    case "next": player.index = (player.index + 1) % tracks.length; player.positionMs = 0; break;
    case "previous": player.index = (player.index + tracks.length - 1) % tracks.length; player.positionMs = 0; break;
    case "play_track": player.index = value; player.positionMs = 0; player.status = "playing"; break;
    case "seek": player.positionMs = value; break;
    case "volume": player.volume = value; break;
    case "pan": player.pan = value; break;
    case "shuffle": player.shuffle = value !== 0; break;
    case "repeat": player.repeat = value !== 0; break;
    case "eq": player.eqOn = value !== 0; break;
    case "preamp": player.preamp = value; break;
    default:
      if (name.startsWith("band")) player.bands[Number(name.slice(4))] = value;
  }
}

let skin = null;
let wasabi = null;
let wasabiName = null;
let siblings = {};
let currentSkin = null; // { file, label } so changing Wasabi base reloads it
let missingWasabiTags = new Set();
let opening = 0;
let down = false;
let popupMenu = null;
let activeGesture = null;
let pendingMenuChoice = null;
let suppressMenu = false;
let syntheticSeq = 10000;
const canvases = new Map(); // window id -> canvas
const overlays = new Map(); // `${winId}:${slotIdx}` -> { el, key, kind, canvas }
const MODERN_CURSORS = ["", "ew-resize", "ns-resize", "nwse-resize", "nesw-resize"];

function updateWasabiUi() {
  if (wasabi) {
    wasabiBtn.textContent = "Wasabi base ✓";
    wasabiBtn.classList.add("loaded");
    wasabiBtn.title = `Loaded: ${wasabiName || "wasabi"} (click to replace)`;
    wasabiClear.hidden = false;
    notice.hidden = true;
  } else {
    wasabiBtn.textContent = "Wasabi base";
    wasabiBtn.classList.remove("loaded");
    wasabiBtn.title = "Load Winamp's wasabi folder as a .zip (or drop the folder/zip on the page)";
    wasabiClear.hidden = true;
  }
}

function setWasabi(source, name, { persist = true, reload = true } = {}) {
  wasabi = source;
  wasabiName = name;
  updateWasabiUi();
  if (persist) {
    if (!source) idbSet("wasabi", null);
    else if (source instanceof Uint8Array) idbSet("wasabi", { name, bytes: source });
    else if (source instanceof Map) idbSet("wasabi", { name, entries: [...source.entries()] });
  }
  emit("window", source ? `wasabi base loaded (${name})` : "wasabi base cleared");
  if (reload && currentSkin && skin && !skin.classic) {
    open(currentSkin.file, currentSkin.label);
  }
}

async function loadWasabiFromZip(bytes, name, options) {
  const raw = await unzipAsync(bytes, inflateRaw);
  const root = wasabiRoot(raw.keys());
  if (root === null) {
    throw new Error("not a Wasabi base zip (missing wasabi.xml / xml/system-elements.xml)");
  }
  // root-level zips stay as Uint8Array so walkit-web caches them; nested zips strip their prefix
  const source = root === "" ? bytes : stripPrefix(raw, root);
  setWasabi(source, name, options);
}

const walkit = await loadWalkit({
  invalidate: () => skin?.invalidate(),
  player: (name, value) => {
    emit("player", VALUELESS.has(name) ? name : `${name} ${value}`);
    command(name, value);
  },
  action: (action, param, from) => {
    const parts = [action];
    if (param) parts.push(JSON.stringify(param));
    if (from?.rect) {
      const [x, y, w, h] = from.rect;
      parts.push(`@${x},${y} ${w}x${h}`);
    }
    emit("action", parts.join(" "));
    if (action === "MENU" && /^(wa5:)?options$/i.test(param ?? "")) {
      const anchor = from?.rect
        ? { x: from.rect[0], y: from.rect[1] + from.rect[3] }
        : from?.point
          ? { x: from.point[0], y: from.point[1] }
          : { x: 8, y: 8 };
      queueMicrotask(() => showSkinOptionsMenu(anchor));
    }
  },
  chooseFromMenu: (menu) => {
    if (pendingMenuChoice !== null) {
      if (menuHasCommand(menu, pendingMenuChoice)) {
        const id = pendingMenuChoice;
        pendingMenuChoice = null;
        return id;
      }
      return 0;
    }
    if (suppressMenu) return 0;
    if (menu?.items?.length && activeGesture) {
      const g = { ...activeGesture };
      emit("action", `menu open (${menu.items.length} items)`);
      queueMicrotask(() => showPopupMenu(menu, g));
    }
    return 0;
  },
  windowsChanged: (ids) => emit("window", `windowsChanged [${ids.join(", ")}]`),
  log: (line) => {
    emit("maki", line);
    if (!wasabi) {
      const m = /<(wasabi:[^>]+)> unknown|xui (wasabi:[^:]+): no groupdef/i.exec(line);
      if (m) missingWasabiTags.add(m[1] || m[2]);
    }
  },
});
await walkit.addFonts(
  new Map(
    await Promise.all(
      FONTS.map(async (name) => [`fonts/${name}`, new Uint8Array(await (await fetch(`../skins/fonts/${name}`)).arrayBuffer())]),
    ),
  ),
);

/** Downloads skin `kind` ("classic" or "modern"), or reads its fallback when that fails. */
async function fetchSkin(kind) {
  const skin = SKINS[kind];
  try {
    const response = await fetch(skin.url, { signal: AbortSignal.timeout(10000) });
    if (!response.ok) throw new Error(`${response.status}`);
    return new File([await response.blob()], skin.name);
  } catch (e) {
    console.log(`${skin.url} failed (${e}); showing ${skin.fallback}`);
    const response = await fetch(skin.fallback);
    return new File([await response.blob()], skin.fallback.split("/").pop());
  }
}

async function fetchUrl(url) {
  const response = await fetch(url, { signal: AbortSignal.timeout(15000) });
  if (!response.ok) throw new Error(`${response.status}`);
  const name = decodeURIComponent(new URL(url).pathname.split("/").pop() || "skin.wal");
  return new File([await response.blob()], name);
}

// Winamp's base skin (or the built-in classic skin when the download fails), fetched once: the
// same bytes each time, so the engine opens it once
let classicBase = null;
function baseSkin() {
  classicBase ??= fetchSkin("classic").then(async (file) => ({ file, bytes: new Uint8Array(await file.arrayBuffer()) }));
  return classicBase;
}

async function open(load, label = "skin") {
  closePopupMenu();
  const seq = ++opening;
  hint.textContent = `Loading ${label}…`;
  hint.style.display = "grid";
  notice.hidden = true;
  try {
    const file = typeof load === "function" ? await load() : load;
    if (seq !== opening) return;
    const bytes = new Uint8Array(await file.arrayBuffer());
    // a classic skin lies over Winamp's base skin, a modern one over the wasabi base
    const base = /\.wal$/i.test(file.name) ? null : (await baseSkin()).bytes;
    if (seq !== opening) return;
    missingWasabiTags = new Set();
    const next = await walkit.openSkin(bytes, {
      name: file.name.replace(/\.\w+$/, ""),
      base,
      wasabi,
      siblings,
      haveLibrary: true,
      free: true,
      width: stage.clientWidth,
      height: stage.clientHeight,
    });
    if (seq !== opening) {
      next.free();
      return;
    }
    skin?.free();
    for (const canvas of canvases.values()) canvas.remove();
    canvases.clear();
    for (const entry of overlays.values()) entry.el.remove();
    overlays.clear();
    stage.style.cursor = "";
    skin = next;
    lastArtIndex = -1;
    currentSkin = { file, label };
    skin.rt.setPlaylist(tracks);
    // Keep windows that resized themselves during startup (e.g. Big Bento) inside the stage.
    skin.tick(performance.now());
    for (const w of skin.windows()) {
      const x = w.rect.left + w.rect.width > stage.clientWidth
        ? Math.max(0, Math.floor((stage.clientWidth - w.rect.width) / 2))
        : w.rect.left;
      const y = w.rect.top + w.rect.height > stage.clientHeight
        ? Math.max(0, Math.floor((stage.clientHeight - w.rect.height) / 2))
        : w.rect.top;
      if (x !== w.rect.left || y !== w.rect.top) skin.rt.placeWindow(w.id, x, y);
    }
    // a classic skin opens with its main window alone; show the equalizer and the playlist too
    if (skin.classic) {
      skin.rt.openWindow("equalizer");
      skin.rt.openWindow("pledit");
    }
    emit("window", `opened ${file.name} (${skin.classic ? "classic" : "modern"})`);
    updateOptionsButton();
    hint.style.display = "none";
    if (!skin.classic && !wasabi && missingWasabiTags.size > 0) {
      const tags = [...missingWasabiTags].slice(0, 2).join(", ");
      const more = missingWasabiTags.size > 2 ? ` (+${missingWasabiTags.size - 2} more)` : "";
      noticeText.textContent = `This skin needs Winamp's Wasabi base (${tags}${more}). Drop a wasabi .zip or folder here, or click "Wasabi base".`;
      notice.hidden = false;
    }
  } catch (e) {
    if (seq !== opening) return;
    console.error(e);
    hint.textContent = `Could not open ${label}: ${e.message || e}`;
    hint.style.display = "grid";
  }
}

// One canvas per window, at the window's rect, so the page between windows stays clickable.
function canvasFor(window) {
  let canvas = canvases.get(window.id);
  if (!canvas) {
    canvas = document.createElement("canvas");
    canvases.set(window.id, canvas);
  }
  const dpr = devicePixelRatio;
  const { left, top, width, height } = window.rect;
  Object.assign(canvas.style, { left: `${left}px`, top: `${top}px`, width: `${width}px`, height: `${height}px` });
  if (canvas.width !== Math.round(width * dpr)) canvas.width = Math.round(width * dpr);
  if (canvas.height !== Math.round(height * dpr)) canvas.height = Math.round(height * dpr);
  return canvas;
}

// Keeps canvases and host overlays in exact z-order without detaching/re-inserting nodes
// that are already in place (detaching a node between pointerdown and pointerup cancels click).
function syncStageOrder(ordered) {
  const existing = [...stage.children].filter((el) => el.tagName === "CANVAS" || el.classList.contains("host-slot"));
  const same = existing.length === ordered.length && existing.every((el, i) => el === ordered[i]);
  if (!same) {
    for (const node of ordered) stage.append(node);
  }
}

function hexColor(rgb) {
  return `#${(rgb & 0xffffff).toString(16).padStart(6, "0")}`;
}

function slotPalette(rt, classic) {
  if (classic) {
    const g = rt.classicGenexColors();
    if (g.length >= 19) {
      return {
        bg: hexColor(g[0]),
        fg: hexColor(g[1]),
        wndBg: hexColor(g[2]),
        wndFg: hexColor(g[4]),
        selBg: hexColor(g[6]),
        selFg: hexColor(g[18]),
      };
    }
  }
  const pick = (...names) => {
    for (const n of names) {
      const c = rt.skinColor(n);
      if (c !== null) return hexColor(c);
    }
    return null;
  };
  return {
    bg: pick("wasabi.list.background", "wasabi.window.background") ?? "#14161a",
    fg: pick("wasabi.list.text", "wasabi.window.text") ?? "#e0e4ec",
    wndBg: pick("wasabi.window.background", "wasabi.list.background") ?? "#1b1e24",
    wndFg: pick("wasabi.window.text", "wasabi.list.text") ?? "#d5dae4",
    selBg: pick("wasabi.list.text.selected.background", "wasabi.list.item.selected") ?? "#3b5998",
    selFg: pick("wasabi.list.text.selected", "wasabi.list.item.selected.fg") ?? "#ffffff",
  };
}

function fmtTime(ms) {
  const s = Math.max(0, Math.round(ms / 1000));
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;
}

const ML_VIEWS = [
  { name: "Local Media", indices: [0, 1] },
  { name: "Audio", indices: [0, 1] },
  { name: "Recently Played", indices: [1, 0] },
  { name: "Playlists", indices: [0] },
];
let mlViewIndex = 0;

function renderMlRows(list, palette) {
  list.replaceChildren();
  const view = ML_VIEWS[mlViewIndex] ?? ML_VIEWS[0];
  for (const idx of view.indices) {
    const t = tracks[idx];
    if (!t) continue;
    const row = document.createElement("div");
    row.className = "host-ml-row";
    row.dataset.index = String(idx);
    const title = document.createElement("span");
    title.textContent = t.title;
    const dur = document.createElement("span");
    dur.textContent = fmtTime(t.lengthMs);
    row.append(title, dur);
    row.addEventListener("click", () => {
      command("play_track", idx);
      emit("player", `ml play_track ${idx}`);
      skin?.invalidate();
    });
    if (palette) {
      const selected = idx === player.index;
      row.style.background = selected ? palette.selBg : "transparent";
      row.style.color = selected ? palette.selFg : palette.fg;
    }
    list.append(row);
  }
}

function buildOverlay(slot, winId) {
  const el = document.createElement("div");
  el.className = `host-slot host-${slot.kind || "custom"}`;
  el.dataset.winId = String(winId);
  let canvas = null;
  if (slot.kind === "ml") {
    el.classList.add("host-ml");
    const head = document.createElement("div");
    head.className = "host-ml-head";
    head.textContent = "Media Library (host content)";
    const body = document.createElement("div");
    body.className = "host-ml-body";
    const nav = document.createElement("div");
    nav.className = "host-ml-nav";
    const list = document.createElement("div");
    list.className = "host-ml-list";
    ML_VIEWS.forEach((view, vIdx) => {
      const d = document.createElement("div");
      d.textContent = view.name;
      d.dataset.view = String(vIdx);
      d.style.cursor = "pointer";
      d.addEventListener("click", () => {
        mlViewIndex = vIdx;
        renderMlRows(list, lastPalette);
        skin?.invalidate();
      });
      nav.append(d);
    });
    renderMlRows(list, lastPalette);
    body.append(nav, list);
    el.append(head, body);
  } else if (slot.kind === "thinger") {
    el.classList.add("host-thinger");
    const items = [
      ["PL", () => toggleWindow(["pledit", "pl"], "guid:pl", "Playlist", "pl")],
      ["EQ", () => toggleWindow(["eq", "equalizer"], "", "Equalizer", "eq")],
      ["ML", () => toggleWindow(["ml", "library"], "guid:ml", "Media Library", "ml")],
      ["VID", () => toggleWindow(["video"], "guid:video", "Video", "video")],
      ["VIS", () => toggleWindow(["avs", "vis"], "guid:avs", "Visualization", "avs")],
    ];
    for (const [label, action] of items) {
      const b = document.createElement("button");
      b.type = "button";
      b.textContent = label;
      b.addEventListener("click", action);
      el.append(b);
    }
  } else if (slot.kind === "video" || slot.kind === "avs") {
    el.classList.add("host-surface");
    canvas = document.createElement("canvas");
    el.append(canvas);
  } else if (slot.kind === "browser") {
    el.classList.add("host-browser");
    const homeUrl = "https://mattijsf.github.io/walkit/";
    const bar = document.createElement("form");
    bar.className = "host-browser-bar";
    const home = document.createElement("button");
    home.type = "button";
    home.textContent = "Home";
    home.title = homeUrl;
    const input = document.createElement("input");
    input.type = "text";
    input.spellcheck = false;
    input.value = homeUrl;
    const go = document.createElement("button");
    go.type = "submit";
    go.textContent = "Go";
    const frame = document.createElement("iframe");
    frame.setAttribute("sandbox", "allow-scripts allow-same-origin allow-forms allow-popups");
    frame.referrerPolicy = "no-referrer";
    const navigate = (raw) => {
      let url = raw.trim();
      if (!url) return;
      if (!/^https?:\/\//i.test(url)) url = `https://${url}`;
      input.value = url;
      frame.src = url;
    };
    home.addEventListener("click", () => navigate(homeUrl));
    bar.addEventListener("submit", (e) => {
      e.preventDefault();
      navigate(input.value);
    });
    bar.append(home, input, go);
    el.append(bar, frame);
    navigate(homeUrl);
  } else {
    el.classList.add("host-surface");
    const label = document.createElement("div");
    label.className = "host-label";
    label.textContent = slot.kind ? `${slot.kind} (host content)` : (slot.guid || "host content");
    el.append(label);
  }
  return { el, key: `${slot.kind}:${slot.tag}:${slot.guid}`, kind: slot.kind, canvas };
}

function toggleWindow(containers, guid, title = "", kind = "") {
  if (!skin) return;
  const want = new Set(containers.map((c) => c.toLowerCase()));
  const open = skin.windows().find(
    (w) =>
      want.has(w.container.toLowerCase()) ||
      (kind && skin.rt.windowContents(w.id).some((s) => s.kind === kind)),
  );
  if (open) {
    skin.rt.closeWindowById(open.id);
    skin.invalidate();
    return;
  }
  for (const c of containers) {
    if (skin.rt.openWindow(c)) {
      skin.invalidate();
      return;
    }
  }
  if (guid) {
    skin.rt.openDynamicWindow("", guid, title);
    skin.invalidate();
  }
}

let lastPalette = null;

function syncWindowOverlays(w, palette, active, ordered) {
  const slots = skin.rt.windowContents(w.id);
  slots.forEach((slot, idx) => {
    const id = `${w.id}:${idx}`;
    const sig = `${slot.kind}:${slot.tag}:${slot.guid}`;
    let entry = overlays.get(id);
    if (!entry || entry.key !== sig) {
      entry?.el.remove();
      entry = buildOverlay(slot, w.id);
      overlays.set(id, entry);
    }
    const { el } = entry;
    Object.assign(el.style, {
      left: `${slot.left}px`,
      top: `${slot.top}px`,
      width: `${slot.width}px`,
      height: `${slot.height}px`,
    });
    if (slot.kind === "ml") {
      el.style.background = palette.bg;
      el.style.color = palette.fg;
      el.querySelectorAll(".host-ml-nav div").forEach((item) => {
        const activeNav = Number(item.dataset.view) === mlViewIndex;
        item.style.background = activeNav ? palette.selBg : "transparent";
        item.style.color = activeNav ? palette.selFg : palette.fg;
      });
      el.querySelectorAll(".host-ml-row").forEach((row) => {
        const selected = Number(row.dataset.index) === player.index;
        row.style.background = selected ? palette.selBg : "transparent";
        row.style.color = selected ? palette.selFg : palette.fg;
      });
    } else if (slot.kind === "thinger") {
      el.style.background = palette.wndBg;
      el.style.color = palette.wndFg;
    } else if (slot.kind === "video" || slot.kind === "avs") {
      el.style.background = "#090a0d";
      el.style.color = palette.fg;
    } else if (slot.kind === "browser") {
      el.style.background = palette.wndBg;
      el.style.color = palette.wndFg;
      const input = el.querySelector(".host-browser-bar input");
      if (input) {
        input.style.background = palette.bg;
        input.style.color = palette.fg;
      }
    } else {
      el.style.background = palette.wndBg;
      el.style.color = palette.wndFg;
    }
    ordered.push(el);
    active.add(id);
  });
}

const SMPTE_TOP = ["#c0c0c0", "#c0c000", "#00c0c0", "#00c000", "#c000c0", "#c00000", "#0000c0"];
const SMPTE_MID = ["#0000c0", "#131313", "#c000c0", "#131313", "#00c0c0", "#131313", "#c0c0c0"];
const SMPTE_BOT = ["#00214c", "#e8e8e8", "#32006a", "#131313", "#090909", "#242424", "#131313"];

function paintHostSurfaces(now, palette) {
  for (const entry of overlays.values()) {
    if (!entry.canvas) continue;
    const c = entry.canvas;
    const w = Math.max(1, Math.round(entry.el.clientWidth));
    const h = Math.max(1, Math.round(entry.el.clientHeight));
    if (c.width !== w) c.width = w;
    if (c.height !== h) c.height = h;
    const ctx = c.getContext("2d");
    const playing = player.status === "playing";
    const t = now / 1000;
    if (entry.kind === "avs") {
      ctx.fillStyle = "#090a0d";
      ctx.fillRect(0, 0, w, h);
      const bars = Math.max(8, Math.min(32, Math.floor(w / 8)));
      const bw = w / bars;
      ctx.fillStyle = palette.selBg;
      for (let i = 0; i < bars; i++) {
        const amp = playing ? 0.15 + 0.75 * Math.abs(Math.sin(t * 3 + i * 0.45)) : 0.06;
        const bh = Math.max(2, Math.round(amp * (h - 14)));
        ctx.fillRect(Math.round(i * bw) + 1, h - bh, Math.max(2, Math.floor(bw) - 2), bh);
      }
    } else {
      const topH = Math.round(h * 0.67);
      const midH = Math.round(h * 0.08);
      const botY = topH + midH;
      const botH = h - botY;
      const bw = w / 7;
      for (let i = 0; i < 7; i++) {
        const x = Math.round(i * bw);
        const rw = Math.round((i + 1) * bw) - x;
        ctx.fillStyle = SMPTE_TOP[i];
        ctx.fillRect(x, 0, rw, topH);
        ctx.fillStyle = SMPTE_MID[i];
        ctx.fillRect(x, topH, rw, midH);
        ctx.fillStyle = SMPTE_BOT[i];
        ctx.fillRect(x, botY, rw, botH);
      }
      // moving sweep highlight across the color bars
      const speed = playing ? 0.45 : 0.12;
      const sweepX = ((t * speed) % 1) * (w + 40) - 20;
      const grad = ctx.createLinearGradient(sweepX - 24, 0, sweepX + 24, 0);
      grad.addColorStop(0, "rgba(255,255,255,0)");
      grad.addColorStop(0.5, "rgba(255,255,255,0.22)");
      grad.addColorStop(1, "rgba(255,255,255,0)");
      ctx.fillStyle = grad;
      ctx.fillRect(0, 0, w, topH);
      // subtle scanlines
      ctx.fillStyle = "rgba(0,0,0,0.16)";
      for (let y = 0; y < h; y += 3) ctx.fillRect(0, y, w, 1);
      // bouncing broadcast motion marker in bottom band
      const markerW = Math.max(12, Math.round(w * 0.08));
      const travel = Math.max(1, w - markerW);
      const phase = (t * (playing ? 0.6 : 0.2)) % 2;
      const ping = phase < 1 ? phase : 2 - phase;
      ctx.fillStyle = "#ffffff";
      ctx.fillRect(Math.round(ping * travel), botY + Math.max(2, Math.round(botH * 0.35)), markerW, Math.max(3, Math.round(botH * 0.3)));
      // animated test-tone sine wave across the middle
      ctx.strokeStyle = "rgba(255,255,255,0.85)";
      ctx.lineWidth = 1.5;
      ctx.beginPath();
      const waveY = Math.round(topH * 0.5);
      const amp = Math.max(4, Math.min(18, topH * 0.16)) * (playing ? 1 : 0.35);
      for (let x = 0; x < w; x += 2) {
        const y = waveY + Math.sin(x * 0.06 + t * (playing ? 7 : 2)) * amp;
        if (x === 0) ctx.moveTo(x, y);
        else ctx.lineTo(x, y);
      }
      ctx.stroke();
      // center timecode badge
      const ms = playing ? positionMs(now) : Math.floor(now);
      const sec = Math.floor(ms / 1000);
      const ff = Math.floor((ms % 1000) / 33.33) % 30;
      const tc = `${String(Math.floor(sec / 60) % 60).padStart(2, "0")}:${String(sec % 60).padStart(2, "0")}:${String(ff).padStart(2, "0")}`;
      const boxW = Math.min(w - 16, 118);
      const boxH = 26;
      const bx = Math.round((w - boxW) / 2);
      const by = Math.round((topH - boxH) / 2);
      ctx.fillStyle = "rgba(10,12,16,0.82)";
      ctx.fillRect(bx, by, boxW, boxH);
      ctx.strokeStyle = "rgba(255,255,255,0.35)";
      ctx.lineWidth = 1;
      ctx.strokeRect(bx + 0.5, by + 0.5, boxW - 1, boxH - 1);
      ctx.fillStyle = "#ffffff";
      ctx.font = "600 10px ui-monospace, SFMono-Regular, Menlo, monospace";
      ctx.textAlign = "center";
      ctx.textBaseline = "middle";
      ctx.fillText(`WALKIT  ${tc}`, w / 2, by + boxH / 2 + 0.5);
    }
  }
}

function frame(now) {
  if (skin) {
    const track = tracks[player.index];
    if (lastArtIndex !== player.index) {
      lastArtIndex = player.index;
      skin.rt.setAlbumArt(track.art ?? null);
    }
    skin.rt.setPlayerState({
      status: player.status,
      positionMs: Math.min(positionMs(now), track.lengthMs),
      lengthMs: track.lengthMs,
      title: track.title,
      decoderName: track.decoderName,
      tags: track.tags,
      kbps: track.kbps,
      khz: track.khz,
      channels: track.channels,
      trackIndex: player.index,
      volume: player.volume,
      pan: player.pan,
      shuffle: player.shuffle,
      repeat: player.repeat,
      eqOn: player.eqOn,
      preamp: player.preamp,
      bands: player.bands,
    });
    if (player.status === "playing") skin.rt.setVis(fakeVis(now));
    if (skin.tick(now)) {
      const shown = new Set();
      const activeSlots = new Set();
      const ordered = [];
      const wins = skin.windows();
      lastPalette = slotPalette(skin.rt, skin.classic);
      for (const w of wins) {
        const canvas = canvasFor(w);
        skin.paint(canvas, w, devicePixelRatio);
        ordered.push(canvas);
        syncWindowOverlays(w, lastPalette, activeSlots, ordered);
        shown.add(w.id);
      }
      for (const [id, canvas] of canvases) {
        if (!shown.has(id)) {
          canvas.remove();
          canvases.delete(id);
        }
      }
      for (const [id, entry] of overlays) {
        if (!activeSlots.has(id)) {
          entry.el.remove();
          overlays.delete(id);
        }
      }
      syncStageOrder(ordered);
      const summary = wins.map((w) => `${w.container}:${w.layout} (${w.rect.width}x${w.rect.height})`).join(" · ");
      if (summary !== lastWindowsSummary) {
        lastWindowsSummary = summary;
        windowsInfo.textContent = summary;
      }
    }
    if (overlays.size > 0 && lastPalette) paintHostSurfaces(now, lastPalette);
  }
  requestAnimationFrame(frame);
}
requestAnimationFrame(frame);

// Something for the analyzer and the scope to show while the clock runs.
function fakeVis(now) {
  const t = now / 1000;
  const spectrum = new Float32Array(75).map((_, i) => 0.5 + 0.5 * Math.sin(t * 3 + i / 6) * Math.cos(t + i / 20));
  const waveform = new Float32Array(576).map((_, i) => 0.6 * Math.sin(i / 9 + t * 8) * Math.sin(t));
  const level = 0.5 + 0.4 * Math.sin(t * 2);
  return { spectrum, waveform, vu: [level, 1 - level] };
}

function windowAt(x, y) {
  if (!skin) return null;
  const wins = skin.windows();
  for (let i = wins.length - 1; i >= 0; i--) {
    const { left, top, width, height } = wins[i].rect;
    if (x >= left && y >= top && x < left + width && y < top + height) return wins[i];
  }
  return null;
}

function closePopupMenu() {
  if (popupMenu) {
    popupMenu.remove();
    popupMenu = null;
  }
}

function menuHasCommand(menu, id) {
  for (const it of menu?.items ?? []) {
    if (it.kind === "command" && it.id === id && !it.disabled) return true;
    if (it.kind === "submenu" && menuHasCommand(it.menu, id)) return true;
  }
  return false;
}

function replayMenuChoice(gesture, item) {
  if (!skin || !gesture) return;
  emit("action", `menu pick ${item.id} ${JSON.stringify(item.text)}`);
  pendingMenuChoice = item.id;
  try {
    const seq = ++syntheticSeq;
    if (gesture.kind === "right") {
      suppressMenu = true;
      skin.rt.pointerDown(gesture.x, gesture.y, seq);
      suppressMenu = false;
      skin.rt.rightClick(seq);
    } else {
      skin.rt.pointerDown(gesture.x, gesture.y, seq);
      skin.rt.pointerUp(gesture.x, gesture.y);
    }
    skin.invalidate();
  } finally {
    suppressMenu = false;
    pendingMenuChoice = null;
  }
}

function buildMenuList(menu, onPick, palette, isSub = false) {
  const list = document.createElement("div");
  const hasSub = menu.items.some((it) => it.kind === "submenu");
  list.className = [isSub ? "host-menu host-menu-sub" : "host-menu", hasSub ? "" : "leaf"].filter(Boolean).join(" ");
  list.style.background = palette.wndBg;
  list.style.color = palette.wndFg;
  list.addEventListener("pointerdown", (e) => e.stopPropagation());
  for (const item of menu.items) {
    if (item.kind === "separator") {
      const sep = document.createElement("div");
      sep.className = "host-menu-sep";
      list.append(sep);
      continue;
    }
    const row = document.createElement("div");
    row.className = "host-menu-item";
    const check = document.createElement("span");
    check.className = "host-menu-check";
    check.textContent = item.kind === "command" && item.checked ? (item.radio ? "●" : "✓") : "";
    const label = document.createElement("span");
    label.className = "host-menu-label";
    label.textContent = item.text;
    row.append(check, label);
    if (item.kind === "submenu") {
      const arrow = document.createElement("span");
      arrow.className = "host-menu-arrow";
      arrow.textContent = "▸";
      const sub = buildMenuList(item.menu, onPick, palette, true);
      row.append(arrow, sub);
      row.addEventListener("mouseenter", () => {
        row.style.background = palette.selBg;
        row.style.color = palette.selFg;
        sub.classList.remove("flip-left");
        sub.style.top = "-4px";
        const sr = sub.getBoundingClientRect();
        const st = stage.getBoundingClientRect();
        if (sr.right > st.right - 4) sub.classList.add("flip-left");
        if (sr.bottom > st.bottom - 4) {
          sub.style.top = `${Math.max(-sr.top + st.top + 4, -4 - (sr.bottom - (st.bottom - 4)))}px`;
        }
      });
      row.addEventListener("mouseleave", () => {
        row.style.background = "";
        row.style.color = "";
      });
    } else if (item.disabled) {
      row.classList.add("disabled");
    } else {
      row.addEventListener("mouseenter", () => {
        row.style.background = palette.selBg;
        row.style.color = palette.selFg;
      });
      row.addEventListener("mouseleave", () => {
        row.style.background = "";
        row.style.color = "";
      });
      row.addEventListener("click", (e) => {
        e.stopPropagation();
        closePopupMenu();
        if (item.onPick) item.onPick();
        else onPick?.(item);
      });
    }
    list.append(row);
  }
  return list;
}

function showMenuAt(menu, anchor, onPick = null) {
  closePopupMenu();
  if (!menu?.items?.length) return;
  const palette = lastPalette ?? { wndBg: "#26282e", wndFg: "#e8eaed", selBg: "#3b5998", selFg: "#ffffff" };
  const el = buildMenuList(menu, onPick, palette, false);
  el.style.left = `${anchor.x}px`;
  el.style.top = `${anchor.y}px`;
  stage.append(el);
  const maxX = Math.max(4, stage.clientWidth - el.offsetWidth - 4);
  const maxY = Math.max(4, stage.clientHeight - el.offsetHeight - 4);
  el.style.left = `${Math.max(4, Math.min(anchor.x, maxX))}px`;
  el.style.top = `${Math.max(4, Math.min(anchor.y, maxY))}px`;
  popupMenu = el;
}

function showPopupMenu(menu, gesture) {
  showMenuAt(menu, gesture, (item) => replayMenuChoice(gesture, item));
}

function optionEntriesToMenu(entries) {
  return {
    items: entries.map((e) => {
      if (e.kind === "separator") return { kind: "separator" };
      if (e.kind === "submenu") {
        return { kind: "submenu", text: e.text, menu: optionEntriesToMenu(e.entries) };
      }
      return {
        kind: "command",
        text: e.text,
        checked: e.checked,
        radio: e.radio,
        disabled: false,
        onPick: () => {
          if (!skin) return;
          skin.rt.toggleSkinOption(e.key);
          skin.invalidate();
          emit("action", `option ${JSON.stringify(e.text)}`);
        },
      };
    }),
  };
}

function buildSkinOptionsMenu() {
  if (!skin) return null;
  const options = skin.rt.skinOptions();
  const items = optionEntriesToMenu(options.entries).items;
  const themes = skin.rt.colorThemes();
  const active = skin.rt.colorTheme();
  const hasThemesEntry = items.some((it) => it.kind === "submenu" && /^color themes$/i.test(it.text));
  if (themes.length > 0 && !hasThemesEntry) {
    if (items.length > 0) items.push({ kind: "separator" });
    items.push({
      kind: "submenu",
      text: "Color Themes",
      menu: {
        items: themes.map((name) => ({
          kind: "command",
          text: name,
          checked: !!active && active.toLowerCase() === name.toLowerCase(),
          radio: true,
          disabled: false,
          onPick: () => {
            if (!skin) return;
            skin.rt.selectTheme(name);
            skin.invalidate();
            emit("action", `theme ${JSON.stringify(name)}`);
          },
        })),
      },
    });
  }
  return items.length ? { items } : null;
}

function updateOptionsButton() {
  if (!skin) {
    optionsButton.hidden = true;
    return;
  }
  const hasAny = skin.rt.skinOptions().entries.length > 0 || skin.rt.colorThemes().length > 0;
  optionsButton.hidden = !hasAny;
}

function showSkinOptionsMenu(anchor) {
  const menu = buildSkinOptionsMenu();
  if (!menu) return;
  emit("action", `options menu (${menu.items.length} items)`);
  showMenuAt(menu, anchor);
}

optionsButton.addEventListener("click", (e) => {
  e.stopPropagation();
  if (popupMenu) {
    closePopupMenu();
    return;
  }
  const br = optionsButton.getBoundingClientRect();
  const sr = stage.getBoundingClientRect();
  showSkinOptionsMenu({ x: Math.round(br.left - sr.left), y: Math.max(4, Math.round(br.bottom - sr.top + 4)) });
});

document.addEventListener("pointerdown", (e) => {
  if (popupMenu && !(e.target instanceof Element && e.target.closest(".host-menu"))) {
    closePopupMenu();
  }
});

// The pointer, in stage pixels: the engine's viewport.
function at(event) {
  const r = stage.getBoundingClientRect();
  return [Math.round(event.clientX - r.left), Math.round(event.clientY - r.top)];
}
stage.addEventListener("pointerdown", (e) => {
  if (!skin || e.button !== 0) return;
  if (e.target instanceof Element && e.target.closest(".host-menu")) return;
  closePopupMenu();
  const hostSlot = e.target instanceof Element ? e.target.closest(".host-slot") : null;
  if (hostSlot) {
    const winId = Number(hostSlot.dataset.winId);
    if (winId) skin.rt.focusWindow(winId);
    return;
  }
  down = true;
  stage.setPointerCapture(e.pointerId);
  const [x, y] = at(e);
  const hit = windowAt(x, y);
  emit("click", hit ? `down (${x}, ${y}) on ${hit.container}:${hit.layout}` : `down (${x}, ${y})`);
  skin.rt.setTouch(e.pointerType !== "mouse");
  activeGesture = { kind: "left", x, y };
  try {
    skin.rt.pointerDown(x, y, e.pointerId);
  } finally {
    activeGesture = null;
  }
});
stage.addEventListener("pointermove", (e) => {
  if (!skin) return;
  const [x, y] = at(e);
  if (down) {
    skin.rt.pointerMove(x, y);
  } else if (e.pointerType === "mouse") {
    skin.rt.pointerHover(x, y);
    if (skin.classic) skin.cursors.show(stage, x, y);
    else stage.style.cursor = MODERN_CURSORS[skin.rt.pointerShapeAt(x, y)] ?? "";
  }
});
function pointerEnd(e) {
  if (!skin || !down) return;
  down = false;
  const [x, y] = at(e);
  activeGesture = { kind: "left", x, y };
  try {
    skin.rt.pointerUp(x, y);
  } finally {
    activeGesture = null;
  }
}
stage.addEventListener("pointerup", pointerEnd);
stage.addEventListener("pointercancel", pointerEnd);
stage.addEventListener("pointerleave", () => {
  if (!skin || down) return;
  skin.rt.pointerLeave();
  skin.cursors.hide(stage);
  stage.style.cursor = "";
});
stage.addEventListener(
  "wheel",
  (e) => {
    const [x, y] = at(e);
    const rows = Math.sign(e.deltaY) * 3;
    if (skin?.rt.scrollAt(x, y, rows)) {
      emit("click", `wheel (${x}, ${y}) ${rows > 0 ? "+" : ""}${rows}`);
      e.preventDefault();
    }
  },
  { passive: false },
);
stage.addEventListener("dblclick", (e) => {
  if (!skin) return;
  const [x, y] = at(e);
  emit("click", `dblclick (${x}, ${y})`);
  skin.rt.doubleTap(x, y);
});
stage.addEventListener("contextmenu", (e) => {
  e.preventDefault();
  if (!skin) return;
  if (e.target instanceof Element && e.target.closest(".host-slot, .host-menu")) return;
  closePopupMenu();
  const [x, y] = at(e);
  const seq = ++syntheticSeq;
  suppressMenu = true;
  try {
    skin.rt.pointerDown(x, y, seq);
  } finally {
    suppressMenu = false;
  }
  activeGesture = { kind: "right", x, y };
  try {
    skin.rt.rightClick(seq);
  } finally {
    activeGesture = null;
  }
  skin.invalidate();
});

function formatKey(e) {
  let k = e.key;
  if (!k || k === "Control" || k === "Shift" || k === "Alt" || k === "Meta") return "";
  if (k === " ") k = "space";
  else if (k.startsWith("Arrow")) k = k.slice(5).toLowerCase();
  else k = k.toLowerCase();
  const mods = [];
  if (e.ctrlKey) mods.push("ctrl");
  if (e.altKey) mods.push("alt");
  if (e.shiftKey && k.length > 1) mods.push("shift");
  return mods.length ? `${mods.join("+")}+${k}` : k;
}
window.addEventListener("keydown", (e) => {
  if (popupMenu && e.key === "Escape") {
    closePopupMenu();
    e.preventDefault();
    return;
  }
  if (!skin) return;
  if (e.target instanceof HTMLElement && /^(INPUT|TEXTAREA|SELECT)$/.test(e.target.tagName)) return;
  if (e.metaKey) return;
  const key = formatKey(e);
  if (!key) return;
  const handled = skin.rt.keyDown(key);
  if (e.key.length === 1 && !e.ctrlKey && !e.altKey) skin.rt.keyChar(e.key);
  if (handled) e.preventDefault();
});
window.addEventListener("keyup", (e) => {
  if (!skin) return;
  if (e.target instanceof HTMLElement && /^(INPUT|TEXTAREA|SELECT)$/.test(e.target.tagName)) return;
  const key = formatKey(e);
  if (key) skin.rt.keyUp(key);
});

new ResizeObserver(() => skin?.rt.setFree(true, stage.clientWidth, stage.clientHeight)).observe(stage);

function openFallback(kind) {
  const path = SKINS[kind].fallback;
  return open(async () => new File([await (await fetch(path)).blob()], path.split("/").pop()), `walkit ${kind}`);
}

document.getElementById("skin").addEventListener("change", (e) => {
  const file = e.target.files[0];
  if (file) open(file, file.name);
});
wasabiBtn.addEventListener("click", () => wasabiInput.click());
wasabiClear.addEventListener("click", () => {
  wasabiInput.value = "";
  setWasabi(null, null);
});
wasabiInput.addEventListener("change", async (e) => {
  const file = e.target.files[0];
  if (!file) return;
  try {
    await loadWasabiFromZip(new Uint8Array(await file.arrayBuffer()), file.name);
  } catch (err) {
    emit("maki", `wasabi base: ${err.message || err}`);
    noticeText.textContent = `Could not load Wasabi base: ${err.message || err}`;
    notice.hidden = false;
  }
});
document.getElementById("classic").addEventListener("click", () => open(async () => (await baseSkin()).file, "Winamp classic"));
document.getElementById("modern").addEventListener("click", () => open(() => fetchSkin("modern"), "Winamp Modern"));
for (const kind of Object.keys(SKINS)) {
  // the original skin of the same kind, without trying the download
  document.getElementById(`walkit-${kind}`).addEventListener("click", () => openFallback(kind));
}
for (const name of ["play", "pause", "stop"]) {
  document.getElementById(name).addEventListener("click", () => {
    command(name);
    skin?.invalidate();
  });
}
document.body.addEventListener("dragover", (e) => e.preventDefault());
document.body.addEventListener("drop", async (e) => {
  e.preventDefault();
  const entry = e.dataTransfer.items?.[0]?.webkitGetAsEntry?.();
  if (entry?.isDirectory) {
    try {
      const files = await readDirectoryEntry(entry);
      const root = wasabiRoot(files.keys());
      if (root === null) throw new Error("folder does not contain wasabi.xml / xml/system-elements.xml");
      setWasabi(stripPrefix(files, root), `${entry.name}/`);
    } catch (err) {
      emit("maki", `drop folder: ${err.message || err}`);
      noticeText.textContent = `Dropped folder: ${err.message || err}`;
      notice.hidden = false;
    }
    return;
  }
  const file = e.dataTransfer.files[0];
  if (!file) return;
  // auto-detect a dropped Wasabi base zip (no skin.xml, has wasabi.xml / xml/system-elements.xml)
  if (/\.zip$/i.test(file.name)) {
    try {
      const bytes = new Uint8Array(await file.arrayBuffer());
      const raw = await unzipAsync(bytes, inflateRaw);
      const root = wasabiRoot(raw.keys());
      if (root !== null) {
        setWasabi(root === "" ? bytes : stripPrefix(raw, root), file.name);
        return;
      }
    } catch {
      // fall through and let open() handle or report
    }
  }
  open(file, file.name);
});

const params = new URLSearchParams(location.search);
if (params.has("debug") && params.get("debug") !== "0") setDebugOpen(true);

const wasabiUrl = params.get("wasabi");
if (wasabiUrl && /^https?:\/\//i.test(wasabiUrl)) {
  try {
    const file = await fetchUrl(wasabiUrl);
    await loadWasabiFromZip(new Uint8Array(await file.arrayBuffer()), file.name, { persist: false, reload: false });
  } catch (err) {
    emit("maki", `wasabi URL failed: ${err.message || err}`);
  }
} else {
  const saved = await idbGet("wasabi");
  if (saved?.bytes) setWasabi(saved.bytes, saved.name, { persist: false, reload: false });
  else if (saved?.entries) setWasabi(new Map(saved.entries), saved.name, { persist: false, reload: false });
}

for (const sibUrl of params.getAll("sibling")) {
  if (!/^https?:\/\//i.test(sibUrl)) continue;
  try {
    const file = await fetchUrl(sibUrl);
    siblings[file.name] = new Uint8Array(await file.arrayBuffer());
  } catch (err) {
    emit("maki", `sibling URL failed: ${err.message || err}`);
  }
}

const requested = params.get("skin");
if (requested === "classic") open(async () => (await baseSkin()).file, "Winamp classic");
else if (requested === "walkit-classic") openFallback("classic");
else if (requested === "walkit-modern") openFallback("modern");
else if (requested && /^https?:\/\//i.test(requested)) open(() => fetchUrl(requested), requested);
else open(() => fetchSkin("modern"), "Winamp Modern");
