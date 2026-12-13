// SPDX-License-Identifier: GPL-3.0-or-later

// Synchronous RGBA PNG encoder + pixel-drawing canvas for generating self-contained
// modern skin assets in the browser.

const CRC_TABLE = (() => {
  const t = new Uint32Array(256);
  for (let n = 0; n < 256; n++) {
    let c = n;
    for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
    t[n] = c >>> 0;
  }
  return t;
})();

function crc32(bytes, start = 0, end = bytes.length) {
  let c = 0xffffffff;
  for (let i = start; i < end; i++) c = CRC_TABLE[(c ^ bytes[i]) & 0xff] ^ (c >>> 8);
  return (c ^ 0xffffffff) >>> 0;
}

function adler32(bytes) {
  let s1 = 1;
  let s2 = 0;
  for (let i = 0; i < bytes.length; i++) {
    s1 = (s1 + bytes[i]) % 65521;
    s2 = (s2 + s1) % 65521;
  }
  return ((s2 << 16) | s1) >>> 0;
}

function pngChunk(type, data) {
  const out = new Uint8Array(12 + data.length);
  const v = new DataView(out.buffer);
  v.setUint32(0, data.length, false);
  out[4] = type.charCodeAt(0);
  out[5] = type.charCodeAt(1);
  out[6] = type.charCodeAt(2);
  out[7] = type.charCodeAt(3);
  out.set(data, 8);
  v.setUint32(8 + data.length, crc32(out, 4, 8 + data.length), false);
  return out;
}

export function encodePng(w, h, rgba) {
  const stride = 1 + w * 4;
  const raw = new Uint8Array(stride * h);
  for (let y = 0; y < h; y++) {
    raw[y * stride] = 0; // filter type 0
    raw.set(rgba.subarray(y * w * 4, (y + 1) * w * 4), y * stride + 1);
  }

  // Zlib stored blocks (max 65535 bytes per block)
  const blocks = [];
  blocks.push(new Uint8Array([0x78, 0x01]));
  let pos = 0;
  while (pos < raw.length) {
    const len = Math.min(65535, raw.length - pos);
    const last = pos + len >= raw.length ? 1 : 0;
    const hdr = new Uint8Array(5);
    hdr[0] = last;
    hdr[1] = len & 0xff;
    hdr[2] = (len >> 8) & 0xff;
    const nlen = ~len & 0xffff;
    hdr[3] = nlen & 0xff;
    hdr[4] = (nlen >> 8) & 0xff;
    blocks.push(hdr, raw.subarray(pos, pos + len));
    pos += len;
  }
  const adler = new Uint8Array(4);
  new DataView(adler.buffer).setUint32(0, adler32(raw), false);
  blocks.push(adler);

  let zLen = 0;
  for (const b of blocks) zLen += b.length;
  const zData = new Uint8Array(zLen);
  let zPos = 0;
  for (const b of blocks) {
    zData.set(b, zPos);
    zPos += b.length;
  }

  const ihdr = new Uint8Array(13);
  const iv = new DataView(ihdr.buffer);
  iv.setUint32(0, w, false);
  iv.setUint32(4, h, false);
  ihdr[8] = 8; // bit depth
  ihdr[9] = 6; // RGBA
  ihdr[10] = 0;
  ihdr[11] = 0;
  ihdr[12] = 0;

  const sig = new Uint8Array([137, 80, 78, 71, 13, 10, 26, 10]);
  const c1 = pngChunk("IHDR", ihdr);
  const c2 = pngChunk("IDAT", zData);
  const c3 = pngChunk("IEND", new Uint8Array(0));

  const out = new Uint8Array(sig.length + c1.length + c2.length + c3.length);
  let off = 0;
  for (const p of [sig, c1, c2, c3]) {
    out.set(p, off);
    off += p.length;
  }
  return out;
}

export class PixelCanvas {
  constructor(w, h, color = [0, 0, 0, 0]) {
    this.w = w;
    this.h = h;
    this.data = new Uint8Array(w * h * 4);
    if (color[3] !== 0 || color[0] || color[1] || color[2]) {
      this.fill(0, 0, w, h, color);
    }
  }
  put(x, y, c) {
    if (x < 0 || y < 0 || x >= this.w || y >= this.h) return;
    const i = (y * this.w + x) * 4;
    this.data[i] = c[0];
    this.data[i + 1] = c[1];
    this.data[i + 2] = c[2];
    this.data[i + 3] = c.length > 3 ? c[3] : 255;
  }
  fill(x, y, w, h, c) {
    const a = c.length > 3 ? c[3] : 255;
    const x0 = Math.max(0, x);
    const y0 = Math.max(0, y);
    const x1 = Math.min(this.w, x + w);
    const y1 = Math.min(this.h, y + h);
    for (let yy = y0; yy < y1; yy++) {
      for (let xx = x0; xx < x1; xx++) {
        const i = (yy * this.w + xx) * 4;
        this.data[i] = c[0];
        this.data[i + 1] = c[1];
        this.data[i + 2] = c[2];
        this.data[i + 3] = a;
      }
    }
  }
  rect(x, y, w, h, c) {
    this.fill(x, y, w, 1, c);
    this.fill(x, y + h - 1, w, 1, c);
    this.fill(x, y, 1, h, c);
    this.fill(x + w - 1, y, 1, h, c);
  }
  bevel(x, y, w, h, face, hi, lo) {
    this.fill(x, y, w, h, face);
    this.fill(x, y, w, 1, hi);
    this.fill(x, y, 1, h, hi);
    this.fill(x, y + h - 1, w, 1, lo);
    this.fill(x + w - 1, y, 1, h, lo);
  }
  toPng() {
    return encodePng(this.w, this.h, this.data);
  }
}

/** Builds a clean set of starter UI PNGs (panel, buttons, sliders, icons) for tutorials. */
export function buildStarterSprites() {
  const files = new Map();
  const BG = [30, 33, 38, 255];
  const HI = [52, 58, 67, 255];
  const LO = [15, 17, 20, 255];
  const BTN = [46, 51, 59, 255];
  const BTN_HOVER = [58, 65, 75, 255];
  const BTN_DOWN = [24, 27, 32, 255];
  const ACCENT = [45, 212, 191, 255];
  const ACCENT_HI = [94, 234, 212, 255];
  const ACCENT_LO = [20, 130, 118, 255];
  const INK = [220, 226, 232, 255];

  // 24x24 9-slice panel (8px corners)
  const panel = new PixelCanvas(24, 24);
  panel.bevel(0, 0, 24, 24, BG, HI, LO);
  panel.rect(1, 1, 22, 22, [38, 42, 49, 255]);
  files.set("images/panel.png", panel.toPng());

  // 16x16 button sprites (normal, hover, down, active)
  for (const [name, face, hi, lo] of [
    ["btn-normal.png", BTN, HI, LO],
    ["btn-hover.png", BTN_HOVER, [76, 84, 96, 255], LO],
    ["btn-down.png", BTN_DOWN, LO, HI],
    ["btn-active.png", ACCENT_LO, ACCENT, [12, 74, 68, 255]],
  ]) {
    const c = new PixelCanvas(24, 20);
    c.bevel(0, 0, 24, 20, face, hi, lo);
    files.set(`images/${name}`, c.toPng());
  }

  // Transport icons (24x20 each: play, pause, stop, prev, next)
  const makeIcon = (drawFn, face, hi, lo, iconColor) => {
    const c = new PixelCanvas(24, 20);
    c.bevel(0, 0, 24, 20, face, hi, lo);
    drawFn(c, iconColor);
    return c.toPng();
  };
  const drawPlay = (c, col) => {
    for (let i = 0; i < 5; i++) c.fill(9 + i, 5 + i, 1, 10 - i * 2, col);
  };
  const drawPause = (c, col) => {
    c.fill(8, 5, 3, 10, col);
    c.fill(13, 5, 3, 10, col);
  };
  const drawStop = (c, col) => {
    c.fill(8, 6, 8, 8, col);
  };
  const drawPrev = (c, col) => {
    c.fill(7, 5, 2, 10, col);
    for (let i = 0; i < 5; i++) c.fill(15 - i, 5 + i, 1, 10 - i * 2, col);
  };
  const drawNext = (c, col) => {
    for (let i = 0; i < 5; i++) c.fill(8 + i, 5 + i, 1, 10 - i * 2, col);
    c.fill(15, 5, 2, 10, col);
  };

  for (const [prefix, fn] of [
    ["play", drawPlay],
    ["pause", drawPause],
    ["stop", drawStop],
    ["prev", drawPrev],
    ["next", drawNext],
  ]) {
    files.set(`images/${prefix}.png`, makeIcon(fn, BTN, HI, LO, INK));
    files.set(`images/${prefix}-hover.png`, makeIcon(fn, BTN_HOVER, [76, 84, 96, 255], LO, ACCENT_HI));
    files.set(`images/${prefix}-down.png`, makeIcon(fn, BTN_DOWN, LO, HI, ACCENT));
  }

  // Slider thumb (12x14)
  for (const [name, col, hi, lo] of [
    ["thumb.png", BTN, HI, LO],
    ["thumb-hover.png", ACCENT, ACCENT_HI, ACCENT_LO],
    ["thumb-down.png", ACCENT_LO, LO, ACCENT],
  ]) {
    const t = new PixelCanvas(12, 14);
    t.bevel(0, 0, 12, 14, col, hi, lo);
    t.fill(5, 3, 2, 8, INK);
    files.set(`images/${name}`, t.toPng());
  }

  // 4-frame animated pulse strip (4 frames of 16x16 stacked vertically: 16x64)
  const anim = new PixelCanvas(16, 64);
  const radii = [2, 4, 6, 4];
  for (let f = 0; f < 4; f++) {
    const oy = f * 16;
    anim.fill(0, oy, 16, 16, [18, 20, 24, 255]);
    anim.rect(0, oy, 16, 16, [38, 42, 49, 255]);
    const r = radii[f];
    anim.fill(8 - r, oy + 8 - r, r * 2, r * 2, ACCENT);
  }
  files.set("images/pulse.png", anim.toPng());

  return files;
}
