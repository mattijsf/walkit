// SPDX-License-Identifier: GPL-3.0-or-later

import { loadWalkit } from "/walkit/walkit-web/embed.mjs";
import { buildWalZip } from "/walkit/skinning/zip-writer.mjs";
import { buildStarterSprites } from "/walkit/skinning/png-gen.mjs";
import { compileMaki } from "/walkit/skinning/maki-compiler.mjs";

let wasmBytesPromise = null;
export function getWasmBytes() {
  if (!wasmBytesPromise) {
    wasmBytesPromise = fetch("/walkit/walkit-web/walkit.wasm").then((r) => {
      if (!r.ok) throw new Error(`Failed to load walkit.wasm (${r.status})`);
      return r.arrayBuffer();
    });
  }
  return wasmBytesPromise;
}

let starterSprites = null;
export function getStarterSprites() {
  if (!starterSprites) starterSprites = buildStarterSprites();
  return starterSprites;
}

export const DEMO_TRACKS = [
  { title: "DJ Mike Llama - Llama Whippin' Intro", lengthMs: 198000 },
  { title: "Walkit - Modern Skinning Workshop", lengthMs: 224000 },
  { title: "Nullsoft - Winamp 5 Groove", lengthMs: 175000 },
];

export function buildWalBytes(xmlText, makiText, makiPath, extraFiles = null) {
  const entries = new Map();
  for (const [k, v] of getStarterSprites()) entries.set(k, v);
  if (extraFiles) {
    for (const [k, v] of extraFiles) entries.set(k, v);
  }
  entries.set("skin.xml", xmlText);
  if (makiText !== null && makiText !== undefined && makiText.trim() !== "") {
    const makiOut = makiPath || "scripts/main.maki";
    const srcPath = makiOut.replace(/\.maki$/i, ".m");
    entries.set(srcPath, makiText);
    const bytecode = compileMaki(makiText);
    entries.set(makiOut, bytecode);
  }
  return buildWalZip(entries);
}

function bytesToBase64(bytes) {
  let bin = "";
  const chunk = 0x8000;
  for (let i = 0; i < bytes.length; i += chunk) {
    bin += String.fromCharCode(...bytes.subarray(i, i + chunk));
  }
  return btoa(bin);
}

export async function mountPlayground(root) {
  const configEl = root.querySelector("script.pg-config");
  if (!configEl) return;
  const cfg = JSON.parse(configEl.textContent);

  const xmlBlock = root.querySelector(".pg-code-xml");
  const makiBlock = root.querySelector(".pg-code-maki");
  const tabBtns = root.querySelectorAll(".pg-tab");
  const copyBtn = root.querySelector(".pg-copy");
  const studioLink = root.querySelector(".pg-studio-link");
  const stage = root.querySelector(".pg-stage");
  const stageInner = root.querySelector(".pg-stage-inner") || stage;
  const errorBox = root.querySelector(".pg-error");
  const statusEl = root.querySelector(".pg-status");
  const consoleEl = root.querySelector(".pg-console");
  const tooltipEl = root.querySelector(".pg-tooltip");
  const playToggleBtn = root.querySelector(".pg-sim-play");
  const nextTrackBtn = root.querySelector(".pg-sim-next");

  let activeTab = "xml";
  let currentXml = cfg.xml;
  let currentMaki = cfg.maki ?? null;

  const player = {
    status: "playing",
    trackIndex: 0,
    positionMs: 42000,
    volume: 200,
    pan: 0,
    shuffle: false,
    repeat: false,
    eqOn: true,
    preamp: 128,
    bands: [128, 128, 128, 128, 128, 128, 128, 128, 128, 128],
    lastTick: performance.now(),
  };

  const syncPlayBtn = () => {
    if (playToggleBtn) {
      playToggleBtn.textContent = player.status === "playing" ? "Pause" : "Play";
    }
  };
  syncPlayBtn();

  let walkit = null;
  let skin = null;
  let canvases = new Map();
  let placedPos = new Map();
  let dirty = true;
  let visible = false;
  let rafId = 0;
  let lastStateAt = 0;
  let lastVisAt = 0;
  let lastPointer = [-1, -1];
  const spectrum = new Float32Array(75);
  const waveform = new Float32Array(576);

  const pushConsole = (kind, msg) => {
    if (!consoleEl) return;
    const line = document.createElement("div");
    line.className = `pg-log-line pg-log-${kind}`;
    line.textContent = `[${kind}] ${msg}`;
    consoleEl.appendChild(line);
    while (consoleEl.children.length > 30) consoleEl.firstChild.remove();
    consoleEl.scrollTop = consoleEl.scrollHeight;
  };

  const setError = (msg) => {
    if (!errorBox) return;
    if (msg) {
      errorBox.textContent = msg;
      errorBox.hidden = false;
    } else {
      errorBox.textContent = "";
      errorBox.hidden = true;
    }
  };

  const setStatus = (msg) => {
    if (statusEl) statusEl.textContent = msg;
  };

  const ensureWalkit = async () => {
    if (walkit) return walkit;
    const wasm = await getWasmBytes();
    walkit = await loadWalkit(
      {
        invalidate() {
          dirty = true;
        },
        log(line) {
          pushConsole("maki", line);
        },
        windowOpen() {
          return null;
        },
        player(command, value) {
          if (command === "play") player.status = "playing";
          else if (command === "pause") player.status = player.status === "playing" ? "paused" : "playing";
          else if (command === "stop") {
            player.status = "stopped";
            player.positionMs = 0;
          } else if (command === "next") {
            player.trackIndex = (player.trackIndex + 1) % DEMO_TRACKS.length;
            player.positionMs = 0;
          } else if (command === "previous") {
            player.trackIndex = (player.trackIndex - 1 + DEMO_TRACKS.length) % DEMO_TRACKS.length;
            player.positionMs = 0;
          } else if (command === "seek") {
            player.positionMs = Math.max(0, Math.min(DEMO_TRACKS[player.trackIndex].lengthMs, value));
          } else if (command === "volume") {
            player.volume = value;
          } else if (command === "pan") {
            player.pan = value;
          } else if (command === "shuffle") {
            player.shuffle = !!value;
          } else if (command === "repeat") {
            player.repeat = !!value;
          } else if (command === "eq") {
            player.eqOn = !!value;
          } else if (command === "preamp") {
            player.preamp = value;
          } else if (command.startsWith("band")) {
            const idx = parseInt(command.slice(4), 10);
            if (!Number.isNaN(idx) && idx >= 0 && idx < 10) player.bands[idx] = value;
          }
          syncPlayBtn();
          dirty = true;
          const msg = `${command}${value !== undefined ? ` (${value})` : ""}`;
          setStatus(msg);
          pushConsole("player", msg);
        },
        action(act, param) {
          const msg = `${act}${param ? ` (${param})` : ""}`;
          setStatus(`action: ${msg}`);
          pushConsole("action", msg);
        },
        chooseFromMenu(menu) {
          if (!menu?.items?.length) return null;
          pushConsole("menu", `PopupMenu (${menu.items.length} items)`);
          return menu.items.find((i) => !i.separator && !i.disabled)?.id ?? null;
        },
      },
      { wasm }
    );
    return walkit;
  };

  const clearStage = () => {
    for (const c of canvases.values()) c.remove();
    canvases.clear();
    placedPos.clear();
    lastStateAt = 0;
    lastVisAt = 0;
  };

  const loadSkinFromEditor = async () => {
    setError("");
    try {
      currentXml = cfg.xml;
      currentMaki = cfg.maki ?? null;
      const walBytes = buildWalBytes(currentXml, currentMaki, cfg.makiPath);
      const w = await ensureWalkit();
      clearStage();
      skin = await w.openSkin(walBytes);
      skin.rt.setFree(true, Math.max(360, stage.clientWidth - 24), 480);
      skin.rt.openWindow("eq");
      skin.rt.setAppActive(true);
      skin.rt.setPlaylist(DEMO_TRACKS);
      dirty = true;
      renderFrame(performance.now(), true);
      setStatus("Ready");
    } catch (err) {
      setError(err?.message || String(err));
      setStatus("Build error");
    }
  };

  const stagePoint = (e) => {
    const r = stageInner.getBoundingClientRect();
    return [Math.round(e.clientX - r.left), Math.round(e.clientY - r.top)];
  };

  const renderFrame = (now, force = false) => {
    if (!skin) return;
    const dt = Math.min(200, Math.max(0, now - player.lastTick));
    player.lastTick = now;
    if (player.status === "playing") {
      player.positionMs += dt;
      const len = DEMO_TRACKS[player.trackIndex].lengthMs;
      if (player.positionMs >= len) {
        player.positionMs = 0;
        player.trackIndex = (player.trackIndex + 1) % DEMO_TRACKS.length;
      }
    }

    if (dirty || force || now - lastStateAt >= 250) {
      lastStateAt = now;
      const track = DEMO_TRACKS[player.trackIndex];
      skin.rt.setPlayerState({
        status: player.status,
        positionMs: player.positionMs,
        lengthMs: track.lengthMs,
        title: track.title,
        volume: player.volume,
        pan: player.pan,
        shuffle: player.shuffle,
        repeat: player.repeat,
        eqOn: player.eqOn,
        preamp: player.preamp,
        bands: player.bands,
        decoderName: "mpg123",
        kbps: 320,
        khz: 44,
        tags: { bitrate: "320", samplerate: "44", channels: "2" },
      });
    }

    if (player.status === "playing" && (force || now - lastVisAt >= 33)) {
      lastVisAt = now;
      const t = now * 0.004;
      for (let i = 0; i < 75; i++) {
        spectrum[i] = Math.max(0, Math.min(1, (Math.sin(t + i * 0.25) * 0.5 + 0.5) * 0.8 * Math.exp(-i * 0.025)));
      }
      for (let i = 0; i < 576; i++) {
        waveform[i] = Math.sin(t * 2 + i * 0.08) * 0.6;
      }
      skin.rt.setVis({ spectrum, waveform, vu: [160, 145] });
    }

    const ticked = skin.tick(now);
    if (!ticked && !dirty && !force) return;
    dirty = false;

    const wins = skin.windows();
    const activeIds = new Set();
    let maxRight = 0;
    let maxBottom = 0;

    const dpr = window.devicePixelRatio || 1;
    const mainWin = wins.find((w) => w.container === "main") || wins[0];
    const mainH = mainWin ? mainWin.rect.height : 120;
    let extraY = mainH + 8;
    for (const win of wins) {
      activeIds.add(win.id);
      let canvas = canvases.get(win.id);
      if (!canvas) {
        canvas = document.createElement("canvas");
        canvas.className = "pg-win-canvas";
        stageInner.appendChild(canvas);
        canvases.set(win.id, canvas);
      }
      const { width, height, left, top } = win.rect;
      const x = 0;
      const y = win === mainWin ? 0 : extraY;
      if (win !== mainWin) extraY += height + 8;
      const posKey = `${x},${y}`;
      if (placedPos.get(win.id) !== posKey && (left !== x || top !== y)) {
        placedPos.set(win.id, posKey);
        skin.rt.placeWindow(win.id, x, y);
      }
      Object.assign(canvas.style, { left: `${x}px`, top: `${y}px`, width: `${width}px`, height: `${height}px` });
      if (canvas.width !== Math.round(width * dpr)) canvas.width = Math.round(width * dpr);
      if (canvas.height !== Math.round(height * dpr)) canvas.height = Math.round(height * dpr);
      skin.paint(canvas, win, dpr);
      maxRight = Math.max(maxRight, x + width);
      maxBottom = Math.max(maxBottom, y + height);
    }

    for (const [id, c] of canvases) {
      if (!activeIds.has(id)) {
        c.remove();
        canvases.delete(id);
      }
    }

    if (maxBottom > 0) {
      stageInner.style.minHeight = `${Math.max((cfg.height || 180) - 24, maxBottom)}px`;
    }
    if (maxRight > 0) {
      stageInner.style.minWidth = `${maxRight}px`;
    }

    if (tooltipEl) {
      const tip = skin.rt.tooltip();
      if (tip && tip.text) {
        tooltipEl.textContent = tip.text;
        tooltipEl.hidden = false;
      } else {
        tooltipEl.hidden = true;
      }
    }
  };

  const loop = (now) => {
    if (!visible) {
      rafId = 0;
      return;
    }
    renderFrame(now);
    rafId = requestAnimationFrame(loop);
  };

  const io = new IntersectionObserver(
    (entries) => {
      visible = entries.some((e) => e.isIntersecting);
      if (visible && !rafId) {
        player.lastTick = performance.now();
        rafId = requestAnimationFrame(loop);
      }
    },
    { threshold: 0.05 }
  );
  io.observe(root);

  stage.addEventListener("pointerdown", (e) => {
    if (!skin) return;
    stage.setPointerCapture?.(e.pointerId);
    const [x, y] = stagePoint(e);
    skin.rt.pointerDown(x, y, e.button === 2 ? 2 : 0);
    dirty = true;
  });
  stage.addEventListener("pointermove", (e) => {
    if (!skin) return;
    const [x, y] = stagePoint(e);
    if (x === lastPointer[0] && y === lastPointer[1]) return;
    lastPointer = [x, y];
    if (e.buttons) skin.rt.pointerMove(x, y);
    else skin.rt.pointerHover(x, y);
  });
  stage.addEventListener("pointerup", (e) => {
    if (!skin) return;
    const [x, y] = stagePoint(e);
    skin.rt.pointerUp(x, y, e.button === 2 ? 2 : 0);
    dirty = true;
  });
  stage.addEventListener("pointerleave", () => {
    if (!skin) return;
    skin.rt.pointerLeave();
    dirty = true;
  });
  stage.addEventListener("dblclick", (e) => {
    if (!skin) return;
    const [x, y] = stagePoint(e);
    skin.rt.doubleTap(x, y);
    dirty = true;
  });

  const slug = (cfg.filename || "example.wal").replace(/[^a-z0-9_-]/gi, "_");
  const handoffKey = `ex_${slug}`;

  function syncStudioLink() {
    if (!studioLink) return;
    try {
      const wal = buildWalBytes(currentXml, currentMaki, cfg.makiPath);
      const openFile =
        activeTab === "maki" && currentMaki !== null
          ? (cfg.makiPath || "scripts/main.maki").replace(/\.maki$/i, ".m")
          : "skin.xml";
      localStorage.setItem(
        "walkit_studio_handoff_" + handoffKey,
        JSON.stringify({
          name: cfg.filename || "example.wal",
          mode: "code",
          file: openFile,
          b64: bytesToBase64(wal),
        }),
      );
      studioLink.href = `/walkit/studio/?handoff=${encodeURIComponent(handoffKey)}&mode=code&file=${encodeURIComponent(openFile)}`;
    } catch (err) {
      setError(err?.message || String(err));
    }
  }

  tabBtns.forEach((btn) => {
    btn.addEventListener("click", () => {
      activeTab = btn.dataset.tab;
      tabBtns.forEach((b) => b.classList.toggle("active", b.dataset.tab === activeTab));
      if (xmlBlock) xmlBlock.hidden = activeTab !== "xml";
      if (makiBlock) makiBlock.hidden = activeTab !== "maki";
      syncStudioLink();
    });
  });

  if (copyBtn) {
    copyBtn.addEventListener("click", async () => {
      const txt = activeTab === "maki" && currentMaki !== null ? currentMaki : currentXml;
      try {
        await navigator.clipboard.writeText(txt);
        const orig = copyBtn.textContent;
        copyBtn.textContent = "Copied";
        setTimeout(() => { copyBtn.textContent = orig; }, 1200);
      } catch {
        // Fallback for non-HTTPS LAN origins
        const ta = document.createElement("textarea");
        ta.value = txt;
        ta.style.position = "fixed";
        ta.style.opacity = "0";
        document.body.appendChild(ta);
        ta.select();
        document.execCommand("copy");
        ta.remove();
        const orig = copyBtn.textContent;
        copyBtn.textContent = "Copied";
        setTimeout(() => { copyBtn.textContent = orig; }, 1200);
      }
    });
  }

  if (studioLink) {
    syncStudioLink();
    studioLink.addEventListener("click", syncStudioLink);
  }

  if (playToggleBtn) {
    playToggleBtn.addEventListener("click", () => {
      player.status = player.status === "playing" ? "paused" : "playing";
      syncPlayBtn();
      dirty = true;
    });
  }
  if (nextTrackBtn) {
    nextTrackBtn.addEventListener("click", () => {
      player.trackIndex = (player.trackIndex + 1) % DEMO_TRACKS.length;
      player.positionMs = 0;
      dirty = true;
    });
  }

  await loadSkinFromEditor();
}

export function mountAllPlaygrounds() {
  document.querySelectorAll(".skin-playground:not([data-pg-ready='1'])").forEach((el) => {
    el.dataset.pgReady = "1";
    mountPlayground(el);
  });
}
