---
title: Things to Look Out For
description: Common Winamp modern skinning and MAKI gotchas that trip up beginners and how to avoid them.
---

Winamp's modern skin engine grew out of Winamp 3's Wasabi framework in the early 2000s. A few behaviors surprise almost everyone the first time.

## 1. Zipping the outer folder

`skin.xml` **must** be at the top level of your `.wal` archive. If you right-click a `my-skin/` folder and compress it, the zip contains `my-skin/skin.xml`, and Winamp will silently fail to load it.

Always compress the *contents* of the folder, not the folder itself.

## 2. Case sensitivity on macOS and Linux

Windows paths and Winamp XML IDs are case-insensitive. `images/Play.png` and `images/play.png` are the same file on Windows, but two different files inside a zip on macOS or Linux.

Keep all filenames, paths, and XML IDs lowercase so your skin works identically everywhere.

## 3. `relatw="1"` adds, it doesn't multiply

`w="50" relatw="1"` does **not** mean 50% width. It means `parent_width + 50`, which pushes the widget off the right edge.

- Full width: `w="0" relatw="1"`
- Full width minus 20 px: `w="-20" relatw="1"`
- Pinned 24 px from right edge: `x="-24" relatx="1"`

## 4. Decorative overlays stealing clicks (`ghost="1"`)

If you put a glossy highlight `<layer>` or border `<rect>` on top of your buttons, that layer will intercept mouse clicks and your buttons will stop responding.

Set `ghost="1"` on any purely visual overlay so pointer events pass through to the controls underneath.

## 5. Transparent areas and `sysregion="1"`

By default, a `<layout>` is a rectangle. If your background PNG has rounded corners or cutouts, set `sysregion="1"` on the background `<layer>` (or `desktopalpha="1"` on the `<layout>` for smooth alpha transparency).

Also remember: if a `<group>` has no background and `alpha="0"`, Winamp may still treat its bounding box as clickable unless you set `ghost="1"` or `hide()` it when closed.

## 6. `wasabi-base` dependencies

Tags like `<Wasabi:StandardFrame:Status>` or `<Wasabi:Button>` are not built into the skin itself; they come from Winamp's shared `wasabi` folder.

If you want your skin to work everywhere without external dependencies (including standalone web/mobile hosts), draw your own window frames with `<grid>`, `<rect>`, and `<button>` instead of `<Wasabi:*>` tags. See [The wasabi base](/walkit/wasabi-base/) for details.

## 7. `mc.exe` compiler quirks (if you compile on Windows)

If you use the original Wasabi SDK `mc.exe` on Windows instead of the browser compiler:

- Declare `Global` variables at the top without `= ...` initializers; assign them inside `System.onScriptLoaded()`.
- Forward-declare custom functions with `Function myFunc();` before calling them.
- Older `mc.exe` builds don't support `for` loops or `+=`; use `while` loops and `x = x + 1;` if you want maximum compatibility with vintage `mc.exe`.
- All object IDs passed to `findObject("...")` are matched case-insensitively.

## 8. Ranges in MAKI and XML

- Alpha (`alpha="..."` / `setAlpha()`): `0` (invisible) to `255` (opaque).
- Volume (`setVolume()` / `getVolume()`): `0` to `255`.
- Seek slider (`action="SEEK"`): `0` to `255` in XML, whereas `System.getPosition()` / `seekTo()` in MAKI work in **milliseconds**.
- EQ bands (`setEqBand(band, value)`): `band` is `0..9`, `value` is `-127..127` (`0` is flat).
