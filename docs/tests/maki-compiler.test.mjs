// SPDX-License-Identifier: GPL-3.0-or-later
import assert from "node:assert/strict";
import test from "node:test";
import { compileMaki } from "../public/skinning/maki-compiler.mjs";

test("Winamp v23 imports name script classes and void handlers leave a return value", () => {
  const bytes = compileMaki("Global Button b; System.onPlay() {} b.onLeftClick() { return; }");
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  let p = 12 + 16 * view.getUint32(8, true);
  assert.equal(view.getUint32(p, true), 2);
  p += 4;
  for (const id of [0x100, 0x101]) {
    assert.equal(view.getUint32(p, true), id);
    p += 6 + view.getUint16(p + 4, true);
  }
  p += 4 + 14 * view.getUint32(p, true);
  assert.equal(view.getUint32(p, true), 0); // No string constants.
  p += 4;
  assert.equal(view.getUint32(p, true), 2);
  const code = p + 4 + 12 * 2 + 4;
  assert.equal(view.getUint32(code - 4, true), bytes.length - code);
  for (const binding of [p + 4, p + 16]) {
    const start = code + view.getUint32(binding + 8, true);
    assert.equal(bytes[start], 0x01); // PUSH
    assert.equal(bytes[start + 5], 0x21); // RETF
  }
});
