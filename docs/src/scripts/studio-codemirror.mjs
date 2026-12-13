// SPDX-License-Identifier: GPL-3.0-or-later
// Pro-grade CodeMirror 6 IDE overlay for walkit-studio's Web Code tab.
// Powered directly by Rust's ProjectContext + spec/skin-docs.json + spec/maki-docs.json
// via wasm-bindgen (`studio_cm_complete` and `studio_cm_hover`).

import { Compartment, EditorState, Prec } from "@codemirror/state";
import {
  Decoration,
  EditorView,
  GutterMarker,
  ViewPlugin,
  drawSelection,
  dropCursor,
  gutter,
  highlightActiveLine,
  highlightActiveLineGutter,
  hoverTooltip,
  keymap,
  lineNumbers,
  rectangularSelection,
} from "@codemirror/view";
import {
  defaultKeymap,
  history,
  historyKeymap,
  indentWithTab,
} from "@codemirror/commands";
import {
  HighlightStyle,
  bracketMatching,
  foldGutter,
  foldKeymap,
  indentOnInput,
  indentUnit,
  syntaxHighlighting,
} from "@codemirror/language";
import {
  autocompletion,
  closeBrackets,
  closeBracketsKeymap,
  completionKeymap,
  startCompletion,
} from "@codemirror/autocomplete";
import {
  highlightSelectionMatches,
  searchKeymap,
} from "@codemirror/search";
import { xml } from "@codemirror/lang-xml";
import { cpp } from "@codemirror/lang-cpp";
import { tags as t } from "@lezer/highlight";

// ---------------------------------------------------------------------------
// Studio Dark Theme & Syntax Highlighting (matches walkit-studio egui palette)

const studioTheme = EditorView.theme(
  {
    "&": {
      height: "100%",
      width: "100%",
      backgroundColor: "#0f1116",
      color: "#dce4ee",
      fontSize: "12.5px",
      fontFamily:
        'ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, "Liberation Mono", monospace',
    },
    ".cm-scroller": {
      overflow: "auto",
      lineHeight: "1.52",
      fontFamily:
        'ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, "Liberation Mono", monospace',
    },
    ".cm-content": {
      caretColor: "#5ce0b8",
      padding: "6px 0 28px 0",
    },
    ".cm-cursor, .cm-dropCursor": {
      borderLeftColor: "#5ce0b8",
      borderLeftWidth: "2px",
    },
    "&.cm-focused > .cm-scroller > .cm-selectionLayer .cm-selectionBackground, .cm-selectionBackground, .cm-content ::selection":
      {
        backgroundColor: "rgba(36, 102, 88, 0.58)",
      },
    ".cm-activeLine": {
      backgroundColor: "rgba(38, 46, 60, 0.36)",
    },
    ".cm-gutters": {
      backgroundColor: "#15181e",
      color: "#5a6678",
      borderRight: "1px solid #262c38",
      userSelect: "none",
    },
    ".cm-activeLineGutter": {
      backgroundColor: "#1d222c",
      color: "#94a3b8",
    },
    ".cm-foldGutter .cm-gutterElement": {
      padding: "0 4px",
      color: "#64748b",
      cursor: "pointer",
    },
    ".cm-foldGutter .cm-gutterElement:hover": {
      color: "#5ce0b8",
    },
    ".cm-matchingBracket": {
      backgroundColor: "rgba(92, 224, 184, 0.22)",
      outline: "1px solid rgba(92, 224, 184, 0.65)",
      borderRadius: "2px",
    },
    ".cm-selectionMatch": {
      backgroundColor: "rgba(147, 197, 253, 0.16)",
      borderRadius: "2px",
    },
    ".cm-panels": {
      backgroundColor: "#171a21",
      color: "#dce4ee",
      borderColor: "#2c3442",
    },
    ".cm-panels.cm-panels-bottom": {
      borderTop: "1px solid #2c3442",
    },
    ".cm-searchMatch": {
      backgroundColor: "rgba(251, 191, 36, 0.25)",
      outline: "1px solid rgba(251, 191, 36, 0.7)",
    },
    ".cm-searchMatch.cm-searchMatch-selected": {
      backgroundColor: "rgba(92, 224, 184, 0.35)",
    },
    ".cm-textfield": {
      backgroundColor: "#0f1116",
      color: "#e2e8f0",
      border: "1px solid #334155",
      borderRadius: "4px",
      padding: "2px 6px",
      outline: "none",
    },
    ".cm-textfield:focus": {
      borderColor: "#5ce0b8",
    },
    ".cm-button": {
      backgroundImage: "none",
      backgroundColor: "#20252e",
      color: "#dce4ee",
      border: "1px solid #303744",
      borderRadius: "4px",
      padding: "2px 8px",
      cursor: "pointer",
    },
    ".cm-button:hover": {
      backgroundColor: "#28303c",
      borderColor: "#4cac96",
    },
    ".cm-tooltip": {
      backgroundColor: "#151a24",
      border: "1px solid #324056",
      borderRadius: "6px",
      boxShadow: "0 8px 24px rgba(0,0,0,0.45)",
      color: "#dce4ee",
      fontSize: "12px",
    },
    ".cm-tooltip-autocomplete": {
      minWidth: "280px",
      maxWidth: "540px",
    },
    ".cm-tooltip-autocomplete > ul": {
      maxHeight: "240px",
      fontFamily:
        'ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace',
    },
    ".cm-tooltip-autocomplete > ul > li": {
      padding: "4px 8px",
      display: "flex",
      alignItems: "center",
      gap: "8px",
    },
    ".cm-tooltip-autocomplete > ul > li[aria-selected]": {
      backgroundColor: "#1e4b42",
      color: "#f1f5f9",
    },
    ".cm-completionLabel": {
      color: "#e2e8f0",
      fontWeight: "600",
    },
    ".cm-completionDetail": {
      color: "#93c5fd",
      fontSize: "11px",
      fontStyle: "normal",
      marginLeft: "auto",
      opacity: "0.9",
    },
    ".cm-completionInfo": {
      backgroundColor: "#12161f",
      borderLeft: "1px solid #2b3547",
      color: "#cbd5e1",
      padding: "8px 10px",
      fontSize: "11.5px",
      lineHeight: "1.45",
      maxWidth: "320px",
      fontFamily: '-apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, sans-serif',
    },
    ".walkit-cm-color-gutter": {
      width: "18px",
      minWidth: "18px",
    },
    ".walkit-cm-color-gutter .cm-gutterElement": {
      display: "flex",
      alignItems: "center",
      justifyContent: "center",
      padding: "0 2px",
    },
    ".walkit-cm-color-input": {
      width: "11px",
      height: "11px",
      padding: "0",
      margin: "0",
      border: "1px solid rgba(203, 213, 225, 0.65)",
      borderRadius: "2px",
      cursor: "pointer",
      background: "transparent",
      appearance: "none",
      WebkitAppearance: "none",
      overflow: "hidden",
      display: "block",
    },
    ".walkit-cm-color-input::-webkit-color-swatch-wrapper": {
      padding: "0",
    },
    ".walkit-cm-color-input::-webkit-color-swatch": {
      border: "none",
      borderRadius: "1px",
    },
    ".walkit-cm-color-input::-moz-color-swatch": {
      border: "none",
      borderRadius: "1px",
    },
    ".walkit-cfg-sec": { color: "#5eead4", fontWeight: "600" },
    ".walkit-cfg-key": { color: "#93c5fd" },
    ".walkit-cfg-hex": { color: "#fcd34d" },
    ".walkit-cfg-num": { color: "#c4b5fd" },
    ".walkit-cfg-com": { color: "#68768a", fontStyle: "italic" },
  },
  { dark: true }
);

const studioHighlightStyle = HighlightStyle.define([
  { tag: [t.comment, t.lineComment, t.blockComment], color: "#68768a", fontStyle: "italic" },
  { tag: [t.tagName, t.keyword, t.controlKeyword, t.definitionKeyword], color: "#5eead4" },
  { tag: [t.attributeName, t.typeName, t.className, t.namespace, t.processingInstruction], color: "#93c5fd" },
  { tag: [t.string, t.attributeValue], color: "#fcd34d" },
  { tag: [t.number, t.integer, t.float, t.bool, t.null], color: "#c4b5fd" },
  { tag: [t.angleBracket, t.punctuation, t.separator], color: "#7dd3fc" },
  { tag: [t.function(t.variableName), t.function(t.propertyName)], color: "#67e8f9" },
  { tag: [t.operator], color: "#94a3b8" },
  { tag: [t.meta], color: "#a5b4fc" },
]);

// ---------------------------------------------------------------------------
// Interactive Gutter Color Swatches (`#RRGGBB` and `R,G,B` in XML / viscolor / pledit)
// Lives cleanly in its own CodeMirror gutter column, with zero cursor/indentation interference.

function toHexByte(n) {
  return Math.max(0, Math.min(255, n | 0))
    .toString(16)
    .padStart(2, "0")
    .toUpperCase();
}

function rgbToHex(r, g, b) {
  return `#${toHexByte(r)}${toHexByte(g)}${toHexByte(b)}`;
}

function hexToRgb(hex) {
  const h = hex.replace(/^#/, "");
  return [
    parseInt(h.slice(0, 2), 16) || 0,
    parseInt(h.slice(2, 4), 16) || 0,
    parseInt(h.slice(4, 6), 16) || 0,
  ];
}

function findLineColor(lineText) {
  const codePart = lineText.split("//")[0];

  // 1. #RRGGBB (pledit.txt, etc.)
  const hexMatch = /#([0-9a-fA-F]{6})\b/.exec(codePart);
  if (hexMatch) {
    return {
      hex: hexMatch[0].toUpperCase(),
      relFrom: hexMatch.index,
      relTo: hexMatch.index + hexMatch[0].length,
      format: "hex",
    };
  }

  // 2. Quoted RGB triplet in XML: value="R,G,B", color="R,G,B", colorband...="R,G,B"
  const xmlRgbMatch =
    /(?:value|color[a-z0-9_]*)\s*=\s*"(\d{1,3}\s*,\s*\d{1,3}\s*,\s*\d{1,3})"/i.exec(
      codePart
    );
  if (xmlRgbMatch) {
    const inner = xmlRgbMatch[1];
    const nums = inner.split(",").map((s) => parseInt(s.trim(), 10));
    if (nums.every((n) => !Number.isNaN(n) && n >= 0 && n <= 255)) {
      const innerOffset = xmlRgbMatch[0].indexOf(inner);
      return {
        hex: rgbToHex(nums[0], nums[1], nums[2]),
        relFrom: xmlRgbMatch.index + innerOffset,
        relTo: xmlRgbMatch.index + innerOffset + inner.length,
        format: "rgb",
      };
    }
  }

  // 3. Bare R,G,B at start of line (viscolor.txt, with or without trailing comma/comment)
  const bareRgbMatch =
    /^(\s*)(\d{1,3}\s*,\s*\d{1,3}\s*,\s*\d{1,3})(?=\s|,|\/|;|$)/.exec(codePart);
  if (bareRgbMatch) {
    const inner = bareRgbMatch[2];
    const nums = inner.split(",").map((s) => parseInt(s.trim(), 10));
    if (nums.every((n) => !Number.isNaN(n) && n >= 0 && n <= 255)) {
      return {
        hex: rgbToHex(nums[0], nums[1], nums[2]),
        relFrom: bareRgbMatch[1].length,
        relTo: bareRgbMatch[1].length + inner.length,
        format: "rgb",
      };
    }
  }

  return null;
}

class ColorGutterMarker extends GutterMarker {
  constructor(hex, lineNumber, format, onLiveChange) {
    super();
    this.hex = hex;
    this.lineNumber = lineNumber;
    this.format = format;
    this.onLiveChange = onLiveChange;
  }

  eq(other) {
    return (
      other instanceof ColorGutterMarker &&
      other.hex === this.hex &&
      other.lineNumber === this.lineNumber &&
      other.format === this.format
    );
  }

  toDOM(view) {
    const input = document.createElement("input");
    input.type = "color";
    input.className = "walkit-cm-color-input";
    input.value = this.hex.toLowerCase();
    input.title = `Line ${this.lineNumber}: ${this.hex} (click to edit color)`;

    const lineNumber = this.lineNumber;
    const onLiveChange = this.onLiveChange;

    input.addEventListener("input", () => {
      if (lineNumber > view.state.doc.lines) return;
      const line = view.state.doc.line(lineNumber);
      const match = findLineColor(line.text);
      if (!match) return;
      const nextHex = input.value.toUpperCase();
      const [r, g, b] = hexToRgb(nextHex);
      const replacement = match.format === "hex" ? nextHex : `${r},${g},${b}`;
      view.dispatch({
        changes: {
          from: line.from + match.relFrom,
          to: line.from + match.relTo,
          insert: replacement,
        },
      });
      if (onLiveChange) onLiveChange();
    });

    return input;
  }
}

function colorGutterExtension(onLiveChange) {
  return gutter({
    class: "walkit-cm-color-gutter",
    lineMarker(view, block) {
      const line = view.state.doc.lineAt(block.from);
      const m = findLineColor(line.text);
      if (!m) return null;
      return new ColorGutterMarker(m.hex, line.number, m.format, onLiveChange);
    },
    lineMarkerChange(update) {
      return update.docChanged;
    },
  });
}

// Lightweight syntax marks for Classic config files (viscolor.txt, pledit.txt, region.txt)
function buildConfigHighlightDecorations(view) {
  const decos = [];
  const secMark = Decoration.mark({ class: "walkit-cfg-sec" });
  const keyMark = Decoration.mark({ class: "walkit-cfg-key" });
  const hexMark = Decoration.mark({ class: "walkit-cfg-hex" });
  const numMark = Decoration.mark({ class: "walkit-cfg-num" });
  const comMark = Decoration.mark({ class: "walkit-cfg-com" });
  const seen = new Set();

  for (const { from, to } of view.visibleRanges) {
    let pos = from;
    while (pos <= to) {
      const line = view.state.doc.lineAt(pos);
      if (!seen.has(line.number)) {
        seen.add(line.number);
        const text = line.text;
        const trimmed = text.trimStart();
        if (trimmed.startsWith("[") && trimmed.includes("]")) {
          decos.push(secMark.range(line.from, line.to));
        } else if (trimmed.startsWith("//") || trimmed.startsWith(";")) {
          decos.push(comMark.range(line.from, line.to));
        } else {
          const cIdx = text.indexOf("//");
          const codeEnd = cIdx >= 0 ? cIdx : text.length;
          const code = text.slice(0, codeEnd);
          const eq = code.indexOf("=");
          if (eq > 0) {
            decos.push(keyMark.range(line.from, line.from + eq));
            const valPart = code.slice(eq + 1);
            const hIdx = valPart.indexOf("#");
            if (hIdx >= 0) {
              decos.push(hexMark.range(line.from + eq + 1 + hIdx, line.from + codeEnd));
            }
          } else {
            const bm = /^(\s*)(\d{1,3}\s*,\s*\d{1,3}\s*,\s*\d{1,3})/.exec(code);
            if (bm) {
              const s = line.from + bm[1].length;
              decos.push(numMark.range(s, s + bm[2].length));
            }
          }
          if (cIdx >= 0) {
            decos.push(comMark.range(line.from + cIdx, line.to));
          }
        }
      }
      if (line.to >= to) break;
      pos = line.to + 1;
    }
  }
  return Decoration.set(decos, true);
}

const configHighlightExt = ViewPlugin.fromClass(
  class {
    constructor(view) {
      this.decorations = buildConfigHighlightDecorations(view);
    }
    update(update) {
      if (update.docChanged || update.viewportChanged) {
        this.decorations = buildConfigHighlightDecorations(update.view);
      }
    }
  },
  { decorations: (v) => v.decorations }
);

// (color swatches are rendered in the dedicated gutter column above)

// ---------------------------------------------------------------------------
// Bridge Controller Mounted on `window.__walkitCM`

export function initWalkitCodeMirror(hostEl, wasmMod) {
  const langCompartment = new Compartment();

  let activePath = "";
  let lastAppliedRev = -1;
  let lastRectKey = "";
  let isVisible = false;
  let suppressOutgoing = false;

  // Outgoing mailbox polled by Rust every frame
  let pendingText = null;
  let cursorUtf16 = 0;
  let pendingRun = false;
  let pendingDocKind = null;
  let pendingDocTarget = null;
  let pendingJumpFile = null;
  let pendingJumpLine = 0;

  let colorDebounceTimer = null;
  function scheduleColorRebuild() {
    clearTimeout(colorDebounceTimer);
    colorDebounceTimer = setTimeout(() => {
      pendingRun = true;
    }, 120);
  }

  function langExtForPath(path) {
    const lc = (path || "").toLowerCase();
    if (lc.endsWith(".xml")) return xml({ autoCloseTags: true });
    if (lc.endsWith(".m") || lc.endsWith(".mi")) return cpp();
    if (lc.endsWith(".txt") || lc.endsWith(".ini") || lc.endsWith(".cfg")) {
      return configHighlightExt;
    }
    return [];
  }

  // Rust-backed completion source
  function walkitCompletionSource(context) {
    if (!wasmMod || !wasmMod.studio_cm_complete || !activePath) return null;
    const lc = activePath.toLowerCase();
    if (!lc.endsWith(".xml") && !lc.endsWith(".m") && !lc.endsWith(".mi")) {
      return null;
    }

    const docText = context.state.doc.toString();
    const pos = context.pos;
    const beforeChar = pos > 0 ? docText[pos - 1] : "";

    // Trigger automatically on `<`, `.`, `"`, or word characters inside tags/scripts
    const autoTrigger =
      beforeChar === "<" ||
      beforeChar === "." ||
      beforeChar === '"' ||
      /[a-zA-Z0-9_:-]/.test(beforeChar);

    if (!context.explicit && !autoTrigger) {
      return null;
    }

    let parsed;
    try {
      const raw = wasmMod.studio_cm_complete(activePath, docText, pos, context.explicit);
      parsed = JSON.parse(raw);
    } catch (e) {
      console.warn("studio_cm_complete error:", e);
      return null;
    }

    if (!parsed || !Array.isArray(parsed.items) || parsed.items.length === 0) {
      return null;
    }

    const options = parsed.items.map((it) => ({
      label: it.label,
      detail: it.kind || "",
      info: it.desc || "",
      type: it.kind && it.kind.toLowerCase().includes("event")
        ? "method"
        : it.kind && it.kind.toLowerCase().includes("class")
          ? "class"
          : it.kind && it.kind.toLowerCase().includes("var")
            ? "variable"
            : "property",
      apply(view, _completion, from, to) {
        const insert = it.apply || it.label;
        const back = it.cursorBack || 0;
        const anchor = Math.max(from, from + insert.length - back);
        view.dispatch({
          changes: { from, to, insert },
          selection: { anchor },
        });
      },
    }));

    return {
      from: parsed.from,
      to: parsed.to,
      options,
      filter: false, // Rust already ranked & filtered contextually
    };
  }

  // Rust-backed hover tooltip (with clickable ? Full Docs / Go to XML >)
  const walkitHover = hoverTooltip((view, pos) => {
    if (!wasmMod || !wasmMod.studio_cm_hover || !activePath) return null;
    const docText = view.state.doc.toString();
    let info;
    try {
      const raw = wasmMod.studio_cm_hover(activePath, docText, pos);
      info = JSON.parse(raw);
    } catch {
      return null;
    }
    if (!info) return null;

    return {
      pos,
      above: true,
      create() {
        const dom = document.createElement("div");
        dom.style.cssText =
          "padding:8px 10px;max-width:380px;font-family:-apple-system,BlinkMacSystemFont,'Segoe UI',Roboto,sans-serif;";

        const hdr = document.createElement("div");
        hdr.style.cssText =
          "display:flex;align-items:center;gap:8px;margin-bottom:4px;flex-wrap:wrap;";
        const title = document.createElement("strong");
        title.textContent = info.title;
        title.style.cssText =
          "color:#5eead4;font-family:ui-monospace,SFMono-Regular,Menlo,monospace;font-size:12px;";
        hdr.appendChild(title);

        if (info.badge) {
          const badge = document.createElement("span");
          badge.textContent = info.badge;
          badge.style.cssText =
            "color:#93c5fd;font-size:11px;font-family:ui-monospace,SFMono-Regular,Menlo,monospace;background:#1e293b;padding:1px 5px;border-radius:4px;";
          hdr.appendChild(badge);
        }
        dom.appendChild(hdr);

        if (info.extra) {
          const extra = document.createElement("div");
          extra.textContent = info.extra;
          extra.style.cssText =
            "color:#fcd34d;font-size:11.5px;margin-bottom:4px;line-height:1.4;";
          dom.appendChild(extra);
        }

        if (info.summary) {
          const sum = document.createElement("div");
          sum.textContent = info.summary;
          sum.style.cssText = "color:#cbd5e1;font-size:11.5px;line-height:1.45;";
          dom.appendChild(sum);
        }

        if (info.docTarget || info.jumpFile) {
          const actions = document.createElement("div");
          actions.style.cssText = "margin-top:6px;display:flex;gap:6px;";
          if (info.docTarget) {
            const btn = document.createElement("button");
            btn.type = "button";
            btn.textContent = "? Full Docs";
            btn.style.cssText =
              "background:#1d2836;color:#5eead4;border:1px solid #335c55;border-radius:4px;padding:2px 8px;font-size:11px;cursor:pointer;";
            btn.onclick = () => {
              pendingDocKind = info.docKind;
              pendingDocTarget = info.docTarget;
            };
            actions.appendChild(btn);
          }
          if (info.jumpFile) {
            const btn = document.createElement("button");
            btn.type = "button";
            btn.textContent = `Go to ${info.jumpFile}:${info.jumpLine} >`;
            btn.style.cssText =
              "background:#1d2836;color:#fcd34d;border:1px solid #6b5a2b;border-radius:4px;padding:2px 8px;font-size:11px;cursor:pointer;";
            btn.onclick = () => {
              pendingJumpFile = info.jumpFile;
              pendingJumpLine = info.jumpLine || 1;
            };
            actions.appendChild(btn);
          }
          dom.appendChild(actions);
        }
        return { dom };
      },
    };
  });

  // Mod+S and Mod+Enter trigger instant build in walkit-studio
  const studioKeymap = Prec.highest(
    keymap.of([
      {
        key: "Mod-s",
        run(view) {
          pendingText = view.state.doc.toString();
          pendingRun = true;
          return true;
        },
      },
      {
        key: "Mod-Enter",
        run(view) {
          pendingText = view.state.doc.toString();
          pendingRun = true;
          return true;
        },
      },
      {
        key: "Ctrl-Space",
        run(view) {
          return startCompletion(view);
        },
      },
    ])
  );

  const updateListener = EditorView.updateListener.of((update) => {
    if (suppressOutgoing) return;
    if (update.docChanged) {
      pendingText = update.state.doc.toString();
    }
    if (update.selectionSet || update.docChanged) {
      cursorUtf16 = update.state.selection.main.head;
    }
  });

  const view = new EditorView({
    state: EditorState.create({
      doc: "",
      extensions: [
        studioKeymap,
        lineNumbers(),
        colorGutterExtension(scheduleColorRebuild),
        highlightActiveLineGutter(),
        foldGutter(),
        history(),
        drawSelection(),
        dropCursor(),
        EditorState.allowMultipleSelections.of(true),
        indentUnit.of("  "),
        indentOnInput(),
        bracketMatching(),
        closeBrackets(),
        rectangularSelection(),
        highlightActiveLine(),
        highlightSelectionMatches(),
        autocompletion({
          override: [walkitCompletionSource],
          activateOnTyping: true,
          maxRenderedOptions: 20,
        }),
        walkitHover,
        langCompartment.of([]),
        studioTheme,
        syntaxHighlighting(studioHighlightStyle),
        keymap.of([
          ...closeBracketsKeymap,
          ...defaultKeymap,
          ...searchKeymap,
          ...historyKeymap,
          ...foldKeymap,
          ...completionKeymap,
          indentWithTab,
        ]),
        updateListener,
      ],
    }),
    parent: hostEl,
  });

  function setVisible(vis) {
    if (vis !== isVisible) {
      isVisible = vis;
      hostEl.style.display = vis ? "block" : "none";
      if (!vis && hostEl.contains(document.activeElement)) {
        document.activeElement.blur();
      }
    }
  }

  function jumpToLine(lineNo) {
    const clamped = Math.max(1, Math.min(lineNo, view.state.doc.lines));
    const line = view.state.doc.line(clamped);
    view.dispatch({
      selection: { anchor: line.from },
      effects: EditorView.scrollIntoView(line.from, { y: "center" }),
    });
    cursorUtf16 = line.from;
    view.focus();
  }

  window.__walkitCM = {
    sync(visible, x, y, w, h, path, rev, textOrNull, jumpLine) {
      if (!visible || w < 40 || h < 40) {
        setVisible(false);
        return;
      }

      const rectKey = `${Math.round(x)},${Math.round(y)},${Math.round(w)},${Math.round(h)}`;
      if (rectKey !== lastRectKey) {
        lastRectKey = rectKey;
        hostEl.style.left = `${x}px`;
        hostEl.style.top = `${y}px`;
        hostEl.style.width = `${w}px`;
        hostEl.style.height = `${h}px`;
      }

      const pathChanged = path !== activePath;
      const revChanged = rev !== lastAppliedRev;

      if (pathChanged || revChanged) {
        activePath = path;
        lastAppliedRev = rev;
        suppressOutgoing = true;
        try {
          if (typeof textOrNull === "string") {
            if (pathChanged) {
              // Fresh state resets undo history per file cleanly
              const newDoc = textOrNull;
              view.setState(
                EditorState.create({
                  doc: newDoc,
                  extensions: [
                    studioKeymap,
                    lineNumbers(),
                    colorGutterExtension(scheduleColorRebuild),
                    highlightActiveLineGutter(),
                    foldGutter(),
                    history(),
                    drawSelection(),
                    dropCursor(),
                    EditorState.allowMultipleSelections.of(true),
                    indentUnit.of("  "),
                    indentOnInput(),
                    bracketMatching(),
                    closeBrackets(),
                    rectangularSelection(),
                    highlightActiveLine(),
                    highlightSelectionMatches(),
                    autocompletion({
                      override: [walkitCompletionSource],
                      activateOnTyping: true,
                      maxRenderedOptions: 20,
                    }),
                    walkitHover,
                    langCompartment.of(langExtForPath(activePath)),
                    studioTheme,
                    syntaxHighlighting(studioHighlightStyle),
                    keymap.of([
                      ...closeBracketsKeymap,
                      ...defaultKeymap,
                      ...searchKeymap,
                      ...historyKeymap,
                      ...foldKeymap,
                      ...completionKeymap,
                      indentWithTab,
                    ]),
                    updateListener,
                  ],
                })
              );
              cursorUtf16 = 0;
            } else if (textOrNull !== view.state.doc.toString()) {
              const prevHead = Math.min(
                view.state.selection.main.head,
                textOrNull.length
              );
              view.dispatch({
                changes: {
                  from: 0,
                  to: view.state.doc.length,
                  insert: textOrNull,
                },
                selection: { anchor: prevHead },
              });
              cursorUtf16 = prevHead;
            }
          }
        } finally {
          suppressOutgoing = false;
        }
        pendingText = null;
      }

      setVisible(true);

      if (jumpLine && jumpLine > 0) {
        jumpToLine(jumpLine);
      }
    },

    poll() {
      const out = {
        text: pendingText,
        cursor: cursorUtf16,
        run: pendingRun,
        docKind: pendingDocKind,
        docTarget: pendingDocTarget,
        jumpFile: pendingJumpFile,
        jumpLine: pendingJumpLine,
      };
      pendingText = null;
      pendingRun = false;
      pendingDocKind = null;
      pendingDocTarget = null;
      pendingJumpFile = null;
      pendingJumpLine = 0;
      return out;
    },
  };
}
