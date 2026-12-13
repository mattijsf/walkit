// SPDX-License-Identifier: GPL-3.0-or-later

//! IDE-grade XML, MAKI, and Classic config code editor with:
//! - Smart auto-indentation on Enter and Tab indentation
//! - Automatic context-aware inline autocomplete backed by `ProjectContext` + full schemas
//!   (`spec/skin-docs.json` & `spec/maki-docs.json`), including XML `<tag`, attributes,
//!   attribute values, MAKI `findObject("...")` XML cross-references, and typed `var.` members
//! - Live Cursor Symbol Inspector bar with `? Full Docs` and `Go to XML >` cross-navigation
//! - Clickable gutter color swatches for `viscolor.txt`, `pledit.txt`, and XML colors
//! - Searchable inline API Reference drawer

#[cfg(not(target_arch = "wasm32"))]
use egui::text::{CCursor, CCursorRange, LayoutJob};
use egui::{Color32, Key, Modifiers, Rect, RichText, Sense, Stroke, TextEdit, Ui};
#[cfg(not(target_arch = "wasm32"))]
use egui::{FontId, Id, Pos2, TextFormat, Vec2};
#[cfg(not(target_arch = "wasm32"))]
use walkit::maki::stdapi;

use crate::context::{
    analyze_maki_cursor, analyze_xml_cursor, compute_enter_indent, inspect_symbol_at_cursor,
    CursorInspectorInfo, MakiCursorCtx, MakiFileContext, ProjectContext, XmlCursorCtx,
};
use crate::docs_db::{db, maki_db};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodeLang {
    Xml,
    Maki,
    Plain,
}

impl CodeLang {
    pub fn from_path(path: &str) -> Self {
        let lc = path.to_ascii_lowercase();
        if lc.ends_with(".xml") {
            Self::Xml
        } else if lc.ends_with(".m") || lc.ends_with(".mi") {
            Self::Maki
        } else {
            Self::Plain
        }
    }
}

#[derive(Debug, Clone)]
pub struct CompletionItem {
    pub label: String,
    pub insert: String,
    pub kind: String,
    pub desc: String,
    /// Optional cursor offset back from end of `insert` (e.g. place cursor inside `""` or `()`).
    pub cursor_back: usize,
}

/// Signals returned by [`CodeEditor::ui`] to `StudioApp`.
#[derive(Default)]
pub struct CodeEditorOutcome {
    /// User pressed Apply & Run or Cmd/Ctrl+Enter, or updated a gutter color live.
    pub trigger_run: bool,
    /// Open Skin Reference modal for an XML tag (e.g. `"rect"`, `"script"`).
    pub open_xml_doc: Option<String>,
    /// Open Skin Reference modal for a MAKI class (e.g. `"GuiObject"`, `"Button"`).
    pub open_maki_doc: Option<String>,
    /// Jump to another file & line (e.g. clicking `Go to XML >` on a `findObject("id")` ref).
    pub jump_to_file: Option<(String, usize)>,
    /// Exact CSS-pixel viewport rect reserved for the Web CodeMirror 6 overlay.
    #[cfg(target_arch = "wasm32")]
    pub cm_rect: Option<Rect>,
    /// Optional 1-based line number to scroll/jump CodeMirror to.
    #[cfg(target_arch = "wasm32")]
    pub cm_jump_line: Option<usize>,
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ColorTokenFormat {
    Hex,
    RgbCsv,
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug, Clone)]
struct LineColorMatch {
    color: Color32,
    byte_start: usize,
    byte_end: usize,
    format: ColorTokenFormat,
}

pub struct CodeEditor {
    pub active_path: String,
    pub text: String,
    pub dirty: bool,
    /// Incremented whenever Rust programmatically replaces or mutates `text` (so CodeMirror knows to pull it).
    pub content_revision: u64,
    pub show_api_panel: bool,
    pub api_search: String,
    pub ac_open: bool,
    pub ac_items: Vec<CompletionItem>,
    pub ac_selected: usize,
    pub ac_replace_start: usize,
    pub cursor_char_idx: usize,
    pub selection_range: Option<(usize, usize)>,
    pub jump_line: Option<usize>,
    pending_cursor: Option<usize>,
    editor_focused: bool,
    /// Interactive gutter color picker currently open for `(line_idx, format, rgba_bytes)`.
    color_picker_line: Option<usize>,
    #[cfg(not(target_arch = "wasm32"))]
    color_picker_rgba: [u8; 4],
    #[cfg(not(target_arch = "wasm32"))]
    color_picker_anchor: Pos2,
}

impl Default for CodeEditor {
    fn default() -> Self {
        Self {
            active_path: String::new(),
            text: String::new(),
            dirty: false,
            content_revision: 0,
            show_api_panel: false,
            api_search: String::new(),
            ac_open: false,
            ac_items: Vec::new(),
            ac_selected: 0,
            ac_replace_start: 0,
            cursor_char_idx: 0,
            selection_range: None,
            jump_line: None,
            pending_cursor: None,
            editor_focused: false,
            color_picker_line: None,
            #[cfg(not(target_arch = "wasm32"))]
            color_picker_rgba: [45, 212, 191, 255],
            #[cfg(not(target_arch = "wasm32"))]
            color_picker_anchor: Pos2::ZERO,
        }
    }
}

impl CodeEditor {
    pub fn reset(&mut self) {
        self.active_path.clear();
        self.text.clear();
        self.dirty = false;
        self.content_revision = self.content_revision.wrapping_add(1);
        self.ac_open = false;
        self.ac_items.clear();
        self.ac_selected = 0;
        self.cursor_char_idx = 0;
        self.selection_range = None;
        self.jump_line = None;
        self.pending_cursor = None;
        self.color_picker_line = None;
    }

    pub fn open(&mut self, path: &str, text: String, line: Option<usize>) {
        self.active_path = path.to_string();
        self.text = text;
        self.dirty = false;
        self.content_revision = self.content_revision.wrapping_add(1);
        self.ac_open = false;
        self.ac_items.clear();
        self.color_picker_line = None;
        self.jump_line = line;
        if let Some(ln) = line {
            let target_char = line_start_char_idx(&self.text, ln.saturating_sub(1));
            self.cursor_char_idx = target_char;
            self.pending_cursor = Some(target_char);
        } else {
            self.cursor_char_idx = 0;
            self.pending_cursor = Some(0);
        }
    }

    pub fn insert_at_cursor(&mut self, snippet: &str) {
        let byte_pos = char_to_byte_idx(&self.text, self.cursor_char_idx);
        self.text.insert_str(byte_pos, snippet);
        self.cursor_char_idx += snippet.chars().count();
        self.pending_cursor = Some(self.cursor_char_idx);
        self.content_revision = self.content_revision.wrapping_add(1);
        self.dirty = true;
    }

    /// Replaces `text` from an external change (e.g. Paint -> 9-Slice XML or Theme Editor save)
    /// and bumps `content_revision` so CodeMirror refreshes cleanly.
    pub fn set_text_external(&mut self, new_text: String) {
        self.text = new_text;
        self.dirty = false;
        self.content_revision = self.content_revision.wrapping_add(1);
    }

    /// Accepts live edits originating from the browser's CodeMirror 6 instance without bumping
    /// `content_revision` (avoiding feedback loops and preserving CodeMirror's undo stack).
    #[cfg(target_arch = "wasm32")]
    pub fn sync_from_codemirror(&mut self, new_text: Option<String>, cursor_utf16: usize) {
        if let Some(t) = new_text {
            if t != self.text {
                self.text = t;
                self.dirty = true;
            }
        }
        let byte_pos = utf16_to_byte_idx(&self.text, cursor_utf16);
        self.cursor_char_idx = self.text[..byte_pos].chars().count();
    }

    fn lang(&self) -> CodeLang {
        CodeLang::from_path(&self.active_path)
    }

    fn update_completions(
        &mut self,
        explicit: bool,
        project_ctx: &ProjectContext,
        maki_ctx: &MakiFileContext,
    ) {
        let lang = self.lang();
        if lang == CodeLang::Plain {
            self.ac_open = false;
            return;
        }
        let byte_pos = char_to_byte_idx(&self.text, self.cursor_char_idx);
        let (items, replace_byte) = match lang {
            CodeLang::Xml => compute_xml_completions(&self.text, byte_pos, explicit, project_ctx),
            CodeLang::Maki => {
                compute_maki_completions(&self.text, byte_pos, explicit, project_ctx, maki_ctx)
            }
            CodeLang::Plain => (Vec::new(), byte_pos),
        };

        if items.is_empty() {
            self.ac_open = false;
            self.ac_items.clear();
            return;
        }

        self.ac_replace_start = self.text[..replace_byte.min(self.text.len())]
            .chars()
            .count();
        self.ac_items = items;
        self.ac_selected = 0;
        self.ac_open = true;
    }

    fn accept_completion(&mut self, idx: usize) {
        let Some(item) = self.ac_items.get(idx).cloned() else {
            return;
        };
        let start_b = char_to_byte_idx(&self.text, self.ac_replace_start);
        let end_b = char_to_byte_idx(&self.text, self.cursor_char_idx);
        if start_b <= end_b && end_b <= self.text.len() {
            self.text.replace_range(start_b..end_b, &item.insert);
            let inserted_chars = item.insert.chars().count();
            let new_c = self.ac_replace_start + inserted_chars.saturating_sub(item.cursor_back);
            self.cursor_char_idx = new_c;
            self.pending_cursor = Some(new_c);
            self.dirty = true;
        }
        self.ac_open = false;
    }

    /// Renders the IDE code editor, live symbol inspector bar, inline autocomplete popup,
    /// clickable gutter color picker, and optional API Reference drawer.
    pub fn ui(&mut self, ui: &mut Ui, project_ctx: &ProjectContext) -> CodeEditorOutcome {
        let mut outcome = CodeEditorOutcome::default();
        let lang = self.lang();
        let maki_ctx = if lang == CodeLang::Maki {
            MakiFileContext::parse(&self.text, project_ctx)
        } else {
            MakiFileContext::default()
        };

        // Top toolbar (no redundant Autocomplete button — suggestions pop up as you type!)
        ui.horizontal_wrapped(|ui| {
            let apply_lbl = if self.dirty { "▶ Apply & Run *" } else { "▶ Apply & Run" };
            if ui
                .button(apply_lbl)
                .on_hover_text("Save this file and rebuild the live skin preview (Cmd/Ctrl+Enter or Cmd/Ctrl+S)")
                .clicked()
            {
                outcome.trigger_run = true;
            }
            ui.toggle_value(&mut self.show_api_panel, "API Ref")
                .on_hover_text("Toggle the searchable XML element & MAKI API reference drawer");
            ui.separator();
            let lang_badge = match lang {
                CodeLang::Xml => "XML · Auto-complete active",
                CodeLang::Maki => "MAKI · Auto-complete active",
                CodeLang::Plain => "Config / Text",
            };
            ui.label(
                RichText::new(lang_badge)
                    .small()
                    .color(Color32::from_rgb(122, 136, 154)),
            )
            .on_hover_text("Type < or attributes in XML, or findObject(\" / var. in MAKI — Ctrl+Space forces suggestions anytime.");

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.monospace(
                    RichText::new(&self.active_path).color(Color32::from_rgb(148, 163, 184)),
                );
                let (ln, col) = cursor_line_col(&self.text, self.cursor_char_idx);
                ui.label(
                    RichText::new(format!("Ln {ln}, Col {col}"))
                        .small()
                        .monospace()
                        .color(Color32::from_rgb(100, 116, 139)),
                );
            });
        });

        // Live Cursor Symbol Inspector Bar — fixed single-line height (always present so the
        // editor viewport NEVER jumps up and down as you move the caret!)
        let cursor_byte = char_to_byte_idx(&self.text, self.cursor_char_idx);
        let sym_info = inspect_symbol_at_cursor(
            lang == CodeLang::Xml,
            lang == CodeLang::Maki,
            &self.text,
            cursor_byte,
            project_ctx,
            &maki_ctx,
        );
        egui::Frame::new()
            .fill(Color32::from_rgb(19, 24, 33))
            .stroke(Stroke::new(1.0_f32, Color32::from_rgb(38, 48, 64)))
            .inner_margin(egui::Margin::symmetric(8, 3))
            .show(ui, |ui| {
                ui.set_min_height(20.0);
                ui.set_max_height(20.0);
                ui.horizontal(|ui| {
                    match sym_info {
                        Some(CursorInspectorInfo::XmlElement {
                            tag,
                            title,
                            maki_class,
                            summary,
                            attr_hint,
                        }) => {
                            ui.monospace(
                                RichText::new(format!("<{tag}>"))
                                    .strong()
                                    .color(Color32::from_rgb(94, 234, 212)),
                            );
                            ui.label(
                                RichText::new(format!("[{maki_class}]"))
                                    .small()
                                    .monospace()
                                    .color(Color32::from_rgb(147, 197, 253)),
                            );
                            if let Some((aname, aty, adesc)) = attr_hint {
                                ui.monospace(
                                    RichText::new(format!("{aname} ({aty})"))
                                        .small()
                                        .color(Color32::from_rgb(252, 211, 77)),
                                );
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(truncate_str(&adesc, 96))
                                            .small()
                                            .color(Color32::from_rgb(203, 213, 225)),
                                    )
                                    .truncate(),
                                );
                            } else {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(format!("{title} — {}", truncate_str(&summary, 90)))
                                            .small()
                                            .color(Color32::from_rgb(180, 192, 208)),
                                    )
                                    .truncate(),
                                );
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui
                                    .small_button("? Full Docs")
                                    .on_hover_text(format!("Open full schema & attributes for <{tag}>"))
                                    .clicked()
                                {
                                    outcome.open_xml_doc = Some(tag);
                                }
                            });
                        }
                        Some(CursorInspectorInfo::MakiClass {
                            name,
                            parent,
                            summary,
                        }) => {
                            ui.monospace(
                                RichText::new(&name)
                                    .strong()
                                    .color(Color32::from_rgb(147, 197, 253)),
                            );
                            if let Some(p) = parent {
                                ui.label(
                                    RichText::new(format!(": {p}"))
                                        .small()
                                        .monospace()
                                        .color(Color32::from_rgb(122, 136, 154)),
                                );
                            }
                            ui.add(
                                egui::Label::new(
                                    RichText::new(truncate_str(&summary, 100))
                                        .small()
                                        .color(Color32::from_rgb(180, 192, 208)),
                                )
                                .truncate(),
                            );
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui
                                    .small_button("? Class Docs")
                                    .on_hover_text(format!("Open all methods & events of {name}"))
                                    .clicked()
                                {
                                    outcome.open_maki_doc = Some(name);
                                }
                            });
                        }
                        Some(CursorInspectorInfo::MakiMember {
                            class_name,
                            sig,
                            ret,
                            is_event,
                            desc,
                        }) => {
                            let badge = if is_event { "event" } else { ret.as_str() };
                            ui.monospace(
                                RichText::new(format!("{class_name}.{sig}"))
                                    .strong()
                                    .color(if is_event {
                                        Color32::from_rgb(251, 191, 36)
                                    } else {
                                        Color32::from_rgb(94, 234, 212)
                                    }),
                            );
                            ui.label(
                                RichText::new(format!("-> {badge}"))
                                    .small()
                                    .monospace()
                                    .color(Color32::from_rgb(147, 197, 253)),
                            );
                            ui.add(
                                egui::Label::new(
                                    RichText::new(truncate_str(&desc, 96))
                                        .small()
                                        .color(Color32::from_rgb(180, 192, 208)),
                                )
                                .truncate(),
                            );
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui
                                    .small_button("? Class Docs")
                                    .on_hover_text(format!("Open full MAKI reference for {class_name}"))
                                    .clicked()
                                {
                                    outcome.open_maki_doc = Some(class_name);
                                }
                            });
                        }
                        Some(CursorInspectorInfo::XmlObjectRef {
                            id,
                            tag,
                            maki_class,
                            source_file,
                            line,
                        }) => {
                            ui.monospace(
                                RichText::new(format!("\"{id}\""))
                                    .strong()
                                    .color(Color32::from_rgb(252, 211, 77)),
                            );
                            ui.add(
                                egui::Label::new(
                                    RichText::new(format!("-> <{tag}> [{maki_class}] in {source_file}:{line}"))
                                        .small()
                                        .color(Color32::from_rgb(94, 234, 212)),
                                )
                                .truncate(),
                            );
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui
                                    .small_button("Go to XML >")
                                    .on_hover_text(format!("Jump directly to <{tag} id=\"{id}\"> in {source_file}:{line}"))
                                    .clicked()
                                {
                                    outcome.jump_to_file = Some((source_file, line));
                                }
                            });
                        }
                        None => {
                            ui.add(
                                egui::Label::new(
                                    RichText::new("Hover or place cursor on any XML tag, attribute, or MAKI symbol to inspect its docs")
                                        .small()
                                        .color(Color32::from_rgb(100, 116, 139)),
                                )
                                .truncate(),
                            );
                        }
                    }
                });
            });
        ui.separator();

        // Intercept IDE keys BEFORE TextEdit consumes them:
        // 1. Cmd/Ctrl+Enter -> Apply & Run
        let run_shortcut = ui.input(|i| i.modifiers.command && i.key_pressed(Key::Enter));
        if run_shortcut {
            outcome.trigger_run = true;
        }
        // 2. Ctrl+Space -> manual autocomplete trigger
        let ctrl_space =
            ui.input(|i| (i.modifiers.ctrl || i.modifiers.alt) && i.key_pressed(Key::Space));
        if ctrl_space {
            self.update_completions(true, project_ctx, &maki_ctx);
        }

        // 3. When autocomplete popup is open: ArrowUp/ArrowDown/Tab/Enter/Escape
        if self.ac_open && !self.ac_items.is_empty() {
            let mut accepted = false;
            let mut closed = false;
            ui.ctx().input_mut(|i| {
                if i.consume_key(Modifiers::NONE, Key::Escape) {
                    closed = true;
                } else if i.consume_key(Modifiers::NONE, Key::ArrowDown) {
                    self.ac_selected = (self.ac_selected + 1) % self.ac_items.len();
                } else if i.consume_key(Modifiers::NONE, Key::ArrowUp) {
                    self.ac_selected =
                        (self.ac_selected + self.ac_items.len() - 1) % self.ac_items.len();
                } else if i.consume_key(Modifiers::NONE, Key::Tab)
                    || i.consume_key(Modifiers::NONE, Key::Enter)
                {
                    accepted = true;
                }
            });
            if closed {
                self.ac_open = false;
            } else if accepted {
                self.accept_completion(self.ac_selected);
            }
        } else if self.editor_focused {
            // 4. Smart Auto-Indent on Enter & 2-space indent on Tab when TextEdit is focused!
            let mut do_enter = false;
            let mut do_tab = false;
            ui.ctx().input_mut(|i| {
                if !i.modifiers.command && !i.modifiers.ctrl && !i.modifiers.alt {
                    if i.consume_key(Modifiers::NONE, Key::Enter)
                        || i.consume_key(Modifiers::SHIFT, Key::Enter)
                    {
                        do_enter = true;
                    } else if i.consume_key(Modifiers::NONE, Key::Tab) {
                        do_tab = true;
                    }
                }
            });
            if do_enter {
                let (lo, hi) = if let Some((a, b)) = self.selection_range {
                    if a <= b {
                        (a, b)
                    } else {
                        (b, a)
                    }
                } else {
                    (self.cursor_char_idx, self.cursor_char_idx)
                };
                let sb = char_to_byte_idx(&self.text, lo);
                let eb = char_to_byte_idx(&self.text, hi);
                let indent = compute_enter_indent(
                    &self.text,
                    sb,
                    lang == CodeLang::Xml,
                    lang == CodeLang::Maki,
                );
                let inserted = format!("\n{indent}");
                self.text.replace_range(sb..eb, &inserted);
                let new_c = lo + inserted.chars().count();
                self.cursor_char_idx = new_c;
                self.selection_range = None;
                self.pending_cursor = Some(new_c);
                self.dirty = true;
            } else if do_tab {
                let (lo, hi) = if let Some((a, b)) = self.selection_range {
                    if a <= b {
                        (a, b)
                    } else {
                        (b, a)
                    }
                } else {
                    (self.cursor_char_idx, self.cursor_char_idx)
                };
                let sb = char_to_byte_idx(&self.text, lo);
                let eb = char_to_byte_idx(&self.text, hi);
                self.text.replace_range(sb..eb, "  ");
                let new_c = lo + 2;
                self.cursor_char_idx = new_c;
                self.selection_range = None;
                self.pending_cursor = Some(new_c);
                self.dirty = true;
            }
        }

        // Optional right-side searchable API Reference drawer inside Code pane
        if self.show_api_panel {
            egui::SidePanel::right("inline_api_drawer")
                .resizable(true)
                .default_width(285.0)
                .min_width(210.0)
                .show_inside(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.strong("XML & MAKI Schema");
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .small_button("×")
                                .on_hover_text("Close API Reference drawer")
                                .clicked()
                            {
                                self.show_api_panel = false;
                            }
                        });
                    });
                    ui.add(
                        TextEdit::singleline(&mut self.api_search)
                            .hint_text("Search 55 XML tags & 867 MAKI APIs...")
                            .desired_width(f32::INFINITY),
                    );
                    ui.separator();
                    let q = self.api_search.trim().to_ascii_lowercase();
                    let mut insert_req: Option<String> = None;

                    egui::ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            // 1. XML Elements from spec/skin-docs.json
                            let mut shown = 0usize;
                            for el in &db().modern_elements {
                                if !q.is_empty()
                                    && !el.tag.to_ascii_lowercase().contains(&q)
                                    && !el.title.to_ascii_lowercase().contains(&q)
                                    && !el.summary.to_ascii_lowercase().contains(&q)
                                    && !el.category.to_ascii_lowercase().contains(&q)
                                {
                                    continue;
                                }
                                if shown >= 80 {
                                    break;
                                }
                                shown += 1;
                                ui.group(|ui| {
                                    ui.horizontal(|ui| {
                                        ui.monospace(
                                            RichText::new(format!("<{}>", el.tag))
                                                .color(Color32::from_rgb(94, 234, 212))
                                                .size(11.5),
                                        );
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                if ui
                                                    .small_button("Insert")
                                                    .on_hover_text(
                                                        "Insert example snippet at cursor",
                                                    )
                                                    .clicked()
                                                {
                                                    let snip = if el.example.is_empty() {
                                                        format!("<{} />", el.tag)
                                                    } else {
                                                        el.example.clone()
                                                    };
                                                    insert_req = Some(snip);
                                                }
                                                if ui
                                                    .small_button("?")
                                                    .on_hover_text(format!(
                                                        "Open full docs for <{}>",
                                                        el.tag
                                                    ))
                                                    .clicked()
                                                {
                                                    outcome.open_xml_doc = Some(el.tag.clone());
                                                }
                                            },
                                        );
                                    });
                                    ui.label(
                                        RichText::new(format!("{} — {}", el.category, el.summary))
                                            .size(10.5)
                                            .color(Color32::from_rgb(154, 167, 184)),
                                    );
                                });
                            }

                            // 2. MAKI Classes & Members from spec/maki-docs.json
                            for cls in &maki_db().classes {
                                let cls_match = !q.is_empty()
                                    && (cls.name.to_ascii_lowercase().contains(&q)
                                        || cls.summary.to_ascii_lowercase().contains(&q));
                                for m in cls.methods.iter().chain(cls.events.iter()) {
                                    if shown >= 120 {
                                        break;
                                    }
                                    if !q.is_empty()
                                        && !cls_match
                                        && !m.sig.to_ascii_lowercase().contains(&q)
                                        && !m.desc.to_ascii_lowercase().contains(&q)
                                    {
                                        continue;
                                    }
                                    if q.is_empty()
                                        && !matches!(
                                            cls.name.as_str(),
                                            "System"
                                                | "GuiObject"
                                                | "Group"
                                                | "Button"
                                                | "Text"
                                                | "Slider"
                                        )
                                    {
                                        continue;
                                    }
                                    shown += 1;
                                    ui.group(|ui| {
                                        ui.horizontal(|ui| {
                                            let lbl = format!("{}.{}", cls.name, m.sig);
                                            ui.monospace(
                                                RichText::new(lbl)
                                                    .color(if m.is_event {
                                                        Color32::from_rgb(251, 191, 36)
                                                    } else {
                                                        Color32::from_rgb(147, 197, 253)
                                                    })
                                                    .size(11.0),
                                            );
                                            ui.with_layout(
                                                egui::Layout::right_to_left(egui::Align::Center),
                                                |ui| {
                                                    if ui
                                                        .small_button("Insert")
                                                        .on_hover_text("Insert at cursor")
                                                        .clicked()
                                                    {
                                                        let snip = if m.is_event {
                                                            format!(
                                                                "{}.{} {{\n  \n}}",
                                                                cls.name, m.sig
                                                            )
                                                        } else {
                                                            m.sig.clone()
                                                        };
                                                        insert_req = Some(snip);
                                                    }
                                                },
                                            );
                                        });
                                        ui.label(
                                            RichText::new(format!(
                                                "{} -> {} — {}",
                                                cls.name, m.ret, m.desc
                                            ))
                                            .size(10.5)
                                            .color(Color32::from_rgb(154, 167, 184)),
                                        );
                                    });
                                }
                            }
                        });
                    if let Some(snip) = insert_req {
                        self.insert_at_cursor(&snip);
                    }
                });
        }

        // On WebAssembly, reserve the exact remaining panel area for the real CodeMirror 6 IDE
        // overlay (preserving the native toolbar, Live Symbol Inspector bar, and API Ref drawer).
        #[cfg(target_arch = "wasm32")]
        {
            let rect = ui.available_rect_before_wrap();
            ui.allocate_rect(rect, Sense::hover());
            outcome.cm_rect = Some(rect);
            outcome.cm_jump_line = self.jump_line.take();
            return outcome;
        }

        // Main code area with syntax highlighting & interactive color gutter (Native Desktop)
        #[cfg(not(target_arch = "wasm32"))]
        {
            let mut layouter = move |ui: &Ui, buf: &str, _wrap_width: f32| {
                let job = highlight_code(buf, lang);
                ui.fonts(|f| f.layout_job(job))
            };

            let mut scroll_to_y: Option<f32> = None;
            if let Some(line) = self.jump_line.take() {
                scroll_to_y = Some((line.saturating_sub(3)) as f32 * 15.5);
            }

            // Reserve bottom space if inline autocomplete bar is open
            let ac_reserve = if self.ac_open && !self.ac_items.is_empty() {
                152.0
            } else {
                0.0
            };
            let editor_h = (ui.available_height() - ac_reserve).max(160.0);

            let mut scroll = egui::ScrollArea::both()
                .id_salt("code_editor_scroll")
                .max_height(editor_h)
                .auto_shrink([false, false]);
            if let Some(y) = scroll_to_y {
                scroll = scroll.vertical_scroll_offset(y);
            }

            let editor_id = Id::new("walkit_code_textedit");

            scroll.show(ui, |ui| {
                ui.horizontal_top(|ui| {
                    // Line number gutter + clickable color swatches
                    let lines_vec: Vec<&str> = if self.text.is_empty() {
                        vec![""]
                    } else {
                        self.text.split('\n').collect()
                    };
                    let line_count = lines_vec.len().max(1);
                    let mut gutter = String::with_capacity(line_count * 5);
                    for n in 1..=line_count {
                        gutter.push_str(&format!("{n:>4}\n"));
                    }
                    let gutter_resp = ui.add(
                        egui::Label::new(
                            egui::RichText::new(gutter)
                                .font(FontId::monospace(12.0))
                                .color(Color32::from_rgb(90, 102, 120)),
                        )
                        .selectable(false),
                    );

                    // Interactive 14px color swatch column right of line numbers
                    let row_h = (gutter_resp.rect.height() / line_count as f32).max(13.0);
                    let (sw_rect, sw_resp) = ui.allocate_exact_size(
                        Vec2::new(14.0, gutter_resp.rect.height()),
                        Sense::click(),
                    );
                    let sw_painter = ui.painter();
                    let mut hovered_swatch = false;

                    for (idx, line) in lines_vec.iter().enumerate() {
                        if let Some(m) = find_line_color_match(line) {
                            let cy = sw_rect.top() + (idx as f32 + 0.5) * row_h;
                            let r = Rect::from_center_size(
                                Pos2::new(sw_rect.center().x, cy),
                                Vec2::new(10.0, 10.0),
                            );
                            let is_open = self.color_picker_line == Some(idx);
                            sw_painter.rect_filled(r, 2.0, m.color);
                            sw_painter.rect_stroke(
                                r,
                                2.0,
                                Stroke::new(
                                    if is_open { 1.5_f32 } else { 1.0_f32 },
                                    if is_open {
                                        Color32::from_rgb(94, 234, 212)
                                    } else {
                                        Color32::from_rgba_unmultiplied(203, 213, 225, 160)
                                    },
                                ),
                                egui::StrokeKind::Outside,
                            );
                            if let Some(hp) = sw_resp.hover_pos() {
                                if r.expand(2.0).contains(hp) {
                                    hovered_swatch = true;
                                }
                            }
                            if sw_resp.clicked() {
                                if let Some(cp) = sw_resp.interact_pointer_pos() {
                                    if r.expand(3.0).contains(cp) {
                                        if self.color_picker_line == Some(idx) {
                                            self.color_picker_line = None;
                                        } else {
                                            self.color_picker_line = Some(idx);
                                            self.color_picker_rgba =
                                                m.color.to_srgba_unmultiplied();
                                            self.color_picker_anchor =
                                                Pos2::new(r.right() + 8.0, r.top());
                                        }
                                    }
                                }
                            }
                        }
                    }
                    if hovered_swatch {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        sw_resp.on_hover_text("Click color swatch to edit this color in-place");
                    }

                    let mut out = TextEdit::multiline(&mut self.text)
                        .id(editor_id)
                        .font(FontId::monospace(12.0))
                        .code_editor()
                        .desired_width(f32::INFINITY)
                        .lock_focus(true)
                        .layouter(&mut layouter)
                        .show(ui);

                    // Apply any cursor move caused by auto-indent, Tab, autocomplete, or Go-to-line
                    if let Some(new_c) = self.pending_cursor.take() {
                        let clamped = new_c.min(self.text.chars().count());
                        out.state
                            .cursor
                            .set_char_range(Some(CCursorRange::one(CCursor::new(clamped))));
                        out.state.store(ui.ctx(), out.response.id);
                        self.cursor_char_idx = clamped;
                        self.selection_range = None;
                    } else if let Some(range) = out.cursor_range {
                        self.cursor_char_idx = range.primary.ccursor.index;
                        let a = range.primary.ccursor.index;
                        let b = range.secondary.ccursor.index;
                        self.selection_range = if a != b { Some((a, b)) } else { None };
                    }

                    self.editor_focused = out.response.has_focus();

                    if out.response.changed() {
                        self.dirty = true;
                        self.update_completions(false, project_ctx, &maki_ctx);
                    }
                });
            });

            // Floating inline color picker popup when user clicks a gutter color swatch
            if let Some(line_idx) = self.color_picker_line {
                let mut keep_open = true;
                let mut color_changed = false;
                egui::Window::new(format!("Edit Color (Line {})", line_idx + 1))
                    .id(Id::new("gutter_color_picker_win"))
                    .fixed_pos(self.color_picker_anchor)
                    .collapsible(false)
                    .resizable(false)
                    .open(&mut keep_open)
                    .show(ui.ctx(), |ui| {
                        let mut rgb = [
                            self.color_picker_rgba[0],
                            self.color_picker_rgba[1],
                            self.color_picker_rgba[2],
                        ];
                        if egui::color_picker::color_edit_button_srgb(ui, &mut rgb).changed() {
                            self.color_picker_rgba = [rgb[0], rgb[1], rgb[2], 255];
                            color_changed = true;
                        }
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("R").color(Color32::from_rgb(248, 113, 113)));
                            if ui
                                .add(egui::Slider::new(&mut self.color_picker_rgba[0], 0..=255))
                                .changed()
                            {
                                color_changed = true;
                            }
                        });
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("G").color(Color32::from_rgb(74, 222, 128)));
                            if ui
                                .add(egui::Slider::new(&mut self.color_picker_rgba[1], 0..=255))
                                .changed()
                            {
                                color_changed = true;
                            }
                        });
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("B").color(Color32::from_rgb(96, 165, 250)));
                            if ui
                                .add(egui::Slider::new(&mut self.color_picker_rgba[2], 0..=255))
                                .changed()
                            {
                                color_changed = true;
                            }
                        });
                        ui.horizontal(|ui| {
                            ui.monospace(format!(
                                "#{:02X}{:02X}{:02X}   ({},{},{})",
                                self.color_picker_rgba[0],
                                self.color_picker_rgba[1],
                                self.color_picker_rgba[2],
                                self.color_picker_rgba[0],
                                self.color_picker_rgba[1],
                                self.color_picker_rgba[2],
                            ));
                        });
                    });
                if color_changed
                    && replace_color_on_line(
                        &mut self.text,
                        line_idx,
                        self.color_picker_rgba[0],
                        self.color_picker_rgba[1],
                        self.color_picker_rgba[2],
                    )
                {
                    self.dirty = true;
                    outcome.trigger_run = true;
                }
                if !keep_open {
                    self.color_picker_line = None;
                }
            }

            // Inline autocomplete suggestion strip at bottom of editor when active
            if self.ac_open && !self.ac_items.is_empty() {
                ui.separator();
                egui::Frame::new()
                    .fill(Color32::from_rgb(18, 24, 34))
                    .stroke(Stroke::new(1.0_f32, Color32::from_rgb(45, 212, 191)))
                    .inner_margin(6.0)
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(format!(
                                    "Suggestions ({}) — ↑↓ navigate · Tab/Enter accept · Esc close",
                                    self.ac_items.len()
                                ))
                                .size(11.0)
                                .color(Color32::from_rgb(45, 212, 191)),
                            );
                        });
                        let mut clicked_idx = None;
                        egui::ScrollArea::vertical()
                            .id_salt("ac_scroll")
                            .auto_shrink([false, false])
                            .max_height(118.0)
                            .show(ui, |ui| {
                                for (idx, it) in self.ac_items.iter().enumerate() {
                                    let selected = idx == self.ac_selected;
                                    let resp = ui.horizontal(|ui| {
                                        let r = ui.selectable_label(
                                            selected,
                                            RichText::new(&it.label).monospace().size(11.5).color(
                                                if selected {
                                                    Color32::from_rgb(94, 234, 212)
                                                } else {
                                                    Color32::from_rgb(226, 232, 240)
                                                },
                                            ),
                                        );
                                        ui.label(
                                            RichText::new(format!("[{}]", it.kind))
                                                .small()
                                                .monospace()
                                                .color(Color32::from_rgb(147, 197, 253)),
                                        );
                                        ui.label(
                                            RichText::new(truncate_str(&it.desc, 90))
                                                .small()
                                                .color(Color32::from_rgb(148, 163, 184)),
                                        );
                                        r
                                    });
                                    if selected {
                                        resp.inner.scroll_to_me(Some(egui::Align::Center));
                                    }
                                    if resp.inner.clicked() {
                                        clicked_idx = Some(idx);
                                    }
                                }
                            });
                        if let Some(i) = clicked_idx {
                            self.accept_completion(i);
                        }
                    });
            }

            outcome
        }
    }
}

// ---------------------------------------------------------------------------
// Context-Aware XML & MAKI Completion Engine

pub(crate) fn compute_xml_completions(
    src: &str,
    cursor_byte: usize,
    explicit: bool,
    project_ctx: &ProjectContext,
) -> (Vec<CompletionItem>, usize) {
    let ctx = analyze_xml_cursor(src, cursor_byte);
    let mut out = Vec::new();
    match ctx {
        XmlCursorCtx::TagName {
            prefix,
            replace_start,
        } => {
            let q = prefix.to_ascii_lowercase();
            for el in &db().modern_elements {
                let tlc = el.tag.to_ascii_lowercase();
                if q.is_empty() || tlc.starts_with(&q) || tlc.contains(&q) {
                    let is_block = matches!(
                        tlc.as_str(),
                        "container"
                            | "layout"
                            | "group"
                            | "groupdef"
                            | "cfggroup"
                            | "elements"
                            | "gammaset"
                            | "skininfo"
                            | "scripts"
                            | "groupxfade"
                            | "tabsheet"
                            | "accelerators"
                            | "winampabstractionlayer"
                            | "wasabixml"
                    );
                    let (insert, back) = if is_block {
                        (
                            format!("<{} id=\"\">\n  \n</{}>", el.tag, el.tag),
                            el.tag.len() + 4,
                        )
                    } else if tlc == "include" || tlc == "script" {
                        (format!("<{} file=\"\" />", el.tag), 4)
                    } else if tlc == "bitmap" || tlc == "truetypefont" || tlc == "bitmapfont" {
                        (format!("<{} id=\"\" file=\"\" />", el.tag), 12)
                    } else if tlc == "color" {
                        ("<color id=\"\" value=\"45,212,191\" />".to_string(), 22)
                    } else if tlc == "rect" {
                        (
                            "<rect id=\"\" x=\"0\" y=\"0\" w=\"100\" h=\"40\" filled=\"1\" color=\"\" />"
                                .to_string(),
                            48,
                        )
                    } else {
                        (format!("<{} id=\"\" />", el.tag), 4)
                    };
                    out.push(CompletionItem {
                        label: format!("<{}>", el.tag),
                        insert,
                        kind: el.category.clone(),
                        desc: format!("{} — {}", el.title, el.summary),
                        cursor_back: back,
                    });
                }
            }
            // Prioritize prefix matches first
            out.sort_by_key(|it| {
                let l = it.label.trim_start_matches('<').to_ascii_lowercase();
                if l.starts_with(&q) {
                    0
                } else {
                    1
                }
            });
            out.truncate(18);
            (out, replace_start)
        }
        XmlCursorCtx::AttrName {
            tag,
            prefix,
            replace_start,
        } => {
            if !explicit && prefix.is_empty() {
                // Only auto-open on space if explicit Ctrl+Space, or once user starts typing an attr letter
                return (Vec::new(), replace_start);
            }
            let q = prefix.to_ascii_lowercase();
            for a in db().attrs_for_tag(&tag) {
                let nlc = a.name.to_ascii_lowercase();
                if q.is_empty() || nlc.starts_with(&q) || nlc.contains(&q) {
                    out.push(CompletionItem {
                        label: a.name.clone(),
                        insert: format!("{}=\"\"", a.name),
                        kind: a.ty.clone(),
                        desc: a.desc.clone(),
                        cursor_back: 1,
                    });
                }
            }
            out.sort_by_key(|it| {
                if it.label.to_ascii_lowercase().starts_with(&q) {
                    0
                } else {
                    1
                }
            });
            out.truncate(18);
            (out, replace_start)
        }
        XmlCursorCtx::AttrValue {
            tag,
            attr,
            prefix,
            replace_start,
        } => {
            let q = prefix.to_ascii_lowercase();
            let attr_lc = attr.to_ascii_lowercase();
            let tag_lc = tag.to_ascii_lowercase();

            if matches!(attr_lc.as_str(), "action" | "dblclickaction") {
                for a in &db().actions {
                    if q.is_empty() || a.name.to_ascii_lowercase().contains(&q) {
                        out.push(CompletionItem {
                            label: a.name.clone(),
                            insert: a.name.clone(),
                            kind: "Action".into(),
                            desc: a.desc.clone(),
                            cursor_back: 0,
                        });
                    }
                }
            } else if attr_lc == "display" {
                for d in &db().text_displays {
                    if q.is_empty() || d.name.to_ascii_lowercase().contains(&q) {
                        out.push(CompletionItem {
                            label: d.name.clone(),
                            insert: d.name.clone(),
                            kind: "Display".into(),
                            desc: d.desc.clone(),
                            cursor_back: 0,
                        });
                    }
                }
            } else if matches!(attr_lc.as_str(), "hold")
                || (attr_lc == "param" && matches!(tag_lc.as_str(), "component" | "windowholder"))
            {
                for g in &db().component_guids {
                    if q.is_empty()
                        || g.name.to_ascii_lowercase().contains(&q)
                        || g.guid.to_ascii_lowercase().contains(&q)
                    {
                        out.push(CompletionItem {
                            label: g.guid.clone(),
                            insert: g.guid.clone(),
                            kind: "GUID".into(),
                            desc: g.name.clone(),
                            cursor_back: 0,
                        });
                    }
                }
            } else if matches!(
                attr_lc.as_str(),
                "image"
                    | "hoverimage"
                    | "downimage"
                    | "activeimage"
                    | "thumb"
                    | "hoverthumb"
                    | "downthumb"
                    | "background"
                    | "topleft"
                    | "top"
                    | "topright"
                    | "left"
                    | "middle"
                    | "right"
                    | "bottomleft"
                    | "bottom"
                    | "bottomright"
                    | "playbitmap"
                    | "pausebitmap"
                    | "stopbitmap"
                    | "notfoundimage"
                    | "normal"
                    | "hover"
                    | "down"
                    | "bitmap"
            ) {
                for b in &project_ctx.bitmaps {
                    if q.is_empty() || b.id.to_ascii_lowercase().contains(&q) {
                        out.push(CompletionItem {
                            label: b.id.clone(),
                            insert: b.id.clone(),
                            kind: "Bitmap".into(),
                            desc: format!("{} ({}:{})", b.file, b.source_file, b.line),
                            cursor_back: 0,
                        });
                    }
                }
            } else if attr_lc.contains("color") {
                for c in &project_ctx.colors {
                    if q.is_empty() || c.id.to_ascii_lowercase().contains(&q) {
                        out.push(CompletionItem {
                            label: c.id.clone(),
                            insert: c.id.clone(),
                            kind: "Color".into(),
                            desc: format!("RGB({}) — {}:{}", c.value, c.source_file, c.line),
                            cursor_back: 0,
                        });
                    }
                }
            } else if attr_lc == "font" {
                for f in &project_ctx.fonts {
                    if q.is_empty() || f.id.to_ascii_lowercase().contains(&q) {
                        out.push(CompletionItem {
                            label: f.id.clone(),
                            insert: f.id.clone(),
                            kind: "Font".into(),
                            desc: format!("{} ({}:{})", f.file, f.source_file, f.line),
                            cursor_back: 0,
                        });
                    }
                }
            } else if attr_lc == "gammagroup" {
                for g in &project_ctx.gamma_groups {
                    if q.is_empty() || g.to_ascii_lowercase().contains(&q) {
                        out.push(CompletionItem {
                            label: g.clone(),
                            insert: g.clone(),
                            kind: "GammaGroup".into(),
                            desc: "Project color theme gamma group".into(),
                            cursor_back: 0,
                        });
                    }
                }
            } else if attr_lc == "cursor" {
                for c in &project_ctx.cursors {
                    if q.is_empty() || c.to_ascii_lowercase().contains(&q) {
                        out.push(CompletionItem {
                            label: c.clone(),
                            insert: c.clone(),
                            kind: "Cursor".into(),
                            desc: "Project cursor asset / id".into(),
                            cursor_back: 0,
                        });
                    }
                }
            } else if attr_lc == "file" {
                for f in &project_ctx.files {
                    let flc = f.to_ascii_lowercase();
                    let ok = match tag_lc.as_str() {
                        "include" => flc.ends_with(".xml"),
                        "script" => flc.ends_with(".maki") || flc.ends_with(".m"),
                        "bitmap" | "bitmapfont" => flc.ends_with(".png") || flc.ends_with(".bmp"),
                        "truetypefont" => flc.ends_with(".ttf") || flc.ends_with(".otf"),
                        "cursor" => flc.ends_with(".cur") || flc.ends_with(".ani"),
                        _ => true,
                    };
                    if ok && (q.is_empty() || flc.contains(&q)) {
                        let insert = if tag_lc == "script" && flc.ends_with(".m") {
                            format!("{}maki", &f[..f.len() - 1])
                        } else {
                            f.clone()
                        };
                        out.push(CompletionItem {
                            label: insert.clone(),
                            insert,
                            kind: "File".into(),
                            desc: format!("Project asset ({f})"),
                            cursor_back: 0,
                        });
                    }
                }
            } else if attr_lc == "target" {
                for o in &project_ctx.objects {
                    if q.is_empty() || o.id.to_ascii_lowercase().contains(&q) {
                        out.push(CompletionItem {
                            label: o.id.clone(),
                            insert: o.id.clone(),
                            kind: format!("<{}>", o.tag),
                            desc: format!("{}:{}", o.source_file, o.line),
                            cursor_back: 0,
                        });
                    }
                }
            } else if attr_lc == "id" && tag_lc == "group" {
                for g in &project_ctx.groupdefs {
                    if q.is_empty() || g.id.to_ascii_lowercase().contains(&q) {
                        out.push(CompletionItem {
                            label: g.id.clone(),
                            insert: g.id.clone(),
                            kind: "groupdef".into(),
                            desc: format!(
                                "Instantiate <groupdef> from {}:{}",
                                g.source_file, g.line
                            ),
                            cursor_back: 0,
                        });
                    }
                }
            } else if attr_lc == "param" {
                for l in project_ctx
                    .layouts
                    .iter()
                    .chain(project_ctx.containers.iter())
                {
                    if q.is_empty() || l.id.to_ascii_lowercase().contains(&q) {
                        out.push(CompletionItem {
                            label: l.id.clone(),
                            insert: l.id.clone(),
                            kind: format!("<{}>", l.tag),
                            desc: format!("{}:{}", l.source_file, l.line),
                            cursor_back: 0,
                        });
                    }
                }
            }
            out.truncate(18);
            (out, replace_start)
        }
        XmlCursorCtx::Outside => (Vec::new(), cursor_byte),
    }
}

pub(crate) fn compute_maki_completions(
    src: &str,
    cursor_byte: usize,
    explicit: bool,
    project_ctx: &ProjectContext,
    maki_ctx: &MakiFileContext,
) -> (Vec<CompletionItem>, usize) {
    let ctx = analyze_maki_cursor(src, cursor_byte);
    let mut out = Vec::new();
    match ctx {
        MakiCursorCtx::ObjectLookupString {
            func,
            prefix,
            replace_start,
        } => {
            let q = prefix.to_ascii_lowercase();
            match func.as_str() {
                "getcontainer" => {
                    for c in &project_ctx.containers {
                        if q.is_empty() || c.id.to_ascii_lowercase().contains(&q) {
                            out.push(CompletionItem {
                                label: c.id.clone(),
                                insert: c.id.clone(),
                                kind: "<container>".into(),
                                desc: format!("Container in {}:{}", c.source_file, c.line),
                                cursor_back: 0,
                            });
                        }
                    }
                }
                "getlayout" | "switchtolayout" => {
                    for l in &project_ctx.layouts {
                        if q.is_empty() || l.id.to_ascii_lowercase().contains(&q) {
                            out.push(CompletionItem {
                                label: l.id.clone(),
                                insert: l.id.clone(),
                                kind: "<layout>".into(),
                                desc: format!("Layout in {}:{}", l.source_file, l.line),
                                cursor_back: 0,
                            });
                        }
                    }
                }
                "newgroup" | "newgroupaslayout" => {
                    for g in &project_ctx.groupdefs {
                        if q.is_empty() || g.id.to_ascii_lowercase().contains(&q) {
                            out.push(CompletionItem {
                                label: g.id.clone(),
                                insert: g.id.clone(),
                                kind: "<groupdef>".into(),
                                desc: format!("GroupDef in {}:{}", g.source_file, g.line),
                                cursor_back: 0,
                            });
                        }
                    }
                }
                "setxmlparam" => {
                    for a in &db().global_gui_attrs {
                        if q.is_empty() || a.name.to_ascii_lowercase().contains(&q) {
                            out.push(CompletionItem {
                                label: a.name.clone(),
                                insert: a.name.clone(),
                                kind: a.ty.clone(),
                                desc: a.desc.clone(),
                                cursor_back: 0,
                            });
                        }
                    }
                }
                _ => {
                    // findObject("...") / getObject("...") — suggest ALL XML widgets, layouts, containers!
                    for o in project_ctx
                        .objects
                        .iter()
                        .chain(project_ctx.layouts.iter())
                        .chain(project_ctx.containers.iter())
                    {
                        if q.is_empty()
                            || o.id.to_ascii_lowercase().contains(&q)
                            || o.tag.to_ascii_lowercase().contains(&q)
                        {
                            out.push(CompletionItem {
                                label: o.id.clone(),
                                insert: o.id.clone(),
                                kind: format!("<{}> · {}", o.tag, o.maki_class),
                                desc: format!("Defined in {}:{}", o.source_file, o.line),
                                cursor_back: 0,
                            });
                        }
                    }
                }
            }
            out.truncate(20);
            (out, replace_start)
        }
        MakiCursorCtx::MemberAccess {
            receiver,
            prefix,
            replace_start,
        } => {
            let q = prefix.to_ascii_lowercase();
            let resolved_cls = maki_ctx.resolve_type(&receiver).unwrap_or("GuiObject");
            let members = maki_db().members_for_class(resolved_cls);
            for (owner_cls, m) in members {
                let nlc = m.name.to_ascii_lowercase();
                let slc = m.sig.to_ascii_lowercase();
                if q.is_empty() || nlc.starts_with(&q) || slc.contains(&q) {
                    let (insert, back) = if m.is_event {
                        (format!("{} {{\n  \n}}", m.sig), 2)
                    } else if m.arity == 0 {
                        (m.sig.clone(), 0)
                    } else {
                        let base_name = m.sig.split('(').next().unwrap_or(&m.name);
                        (format!("{base_name}()"), 1)
                    };
                    let kind = if m.is_event {
                        format!("{owner_cls} event")
                    } else {
                        format!("{owner_cls} -> {}", m.ret)
                    };
                    out.push(CompletionItem {
                        label: m.sig.clone(),
                        insert,
                        kind,
                        desc: m.desc.clone(),
                        cursor_back: back,
                    });
                }
            }
            out.sort_by_key(|it| {
                if it.label.to_ascii_lowercase().starts_with(&q) {
                    0
                } else {
                    1
                }
            });
            out.truncate(20);
            (out, replace_start)
        }
        MakiCursorCtx::Identifier {
            prefix,
            replace_start,
        } => {
            if !explicit && prefix.len() < 2 {
                return (Vec::new(), replace_start);
            }
            let q = prefix.to_ascii_lowercase();

            // 1. Declared variables in this script
            for (orig, ty) in maki_ctx.vars.values() {
                if orig.to_ascii_lowercase().contains(&q) {
                    out.push(CompletionItem {
                        label: orig.clone(),
                        insert: orig.clone(),
                        kind: format!("var ({ty})"),
                        desc: format!("Declared {ty} variable in this script"),
                        cursor_back: 0,
                    });
                }
            }

            // 2. MAKI classes (for `Global <Class> name;`)
            for c in &maki_db().classes {
                if c.name.to_ascii_lowercase().contains(&q) {
                    out.push(CompletionItem {
                        label: c.name.clone(),
                        insert: c.name.clone(),
                        kind: "MAKI Class".into(),
                        desc: c.summary.clone(),
                        cursor_back: 0,
                    });
                }
            }

            // 3. Bare System methods (MAKI lets you call `getScriptGroup()`, `integerToString()`, etc. without `System.`)
            if let Some(sys) = maki_db().class("System") {
                for m in &sys.methods {
                    if m.name.to_ascii_lowercase().contains(&q)
                        || m.sig.to_ascii_lowercase().contains(&q)
                    {
                        let base_name = m.sig.split('(').next().unwrap_or(&m.name);
                        let (insert, back) = if m.arity == 0 {
                            (format!("{base_name}()"), 0)
                        } else {
                            (format!("{base_name}()"), 1)
                        };
                        out.push(CompletionItem {
                            label: m.sig.clone(),
                            insert,
                            kind: format!("System -> {}", m.ret),
                            desc: m.desc.clone(),
                            cursor_back: back,
                        });
                    }
                }
            }

            out.sort_by_key(|it| {
                if it.label.to_ascii_lowercase().starts_with(&q) {
                    0
                } else {
                    1
                }
            });
            out.truncate(18);
            (out, replace_start)
        }
        MakiCursorCtx::None => (Vec::new(), cursor_byte),
    }
}

// ---------------------------------------------------------------------------
// Text, Cursor & Color Swatch Helpers

fn char_to_byte_idx(s: &str, char_idx: usize) -> usize {
    s.char_indices().nth(char_idx).map_or(s.len(), |(b, _)| b)
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn utf16_to_byte_idx(s: &str, utf16_idx: usize) -> usize {
    let mut u16_acc = 0usize;
    for (b, ch) in s.char_indices() {
        if u16_acc >= utf16_idx {
            return b;
        }
        u16_acc += ch.len_utf16();
    }
    s.len()
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn byte_idx_to_utf16(s: &str, byte_idx: usize) -> usize {
    let clamped = byte_idx.min(s.len());
    let mut b = clamped;
    while b > 0 && !s.is_char_boundary(b) {
        b -= 1;
    }
    s[..b].encode_utf16().count()
}

fn line_start_char_idx(s: &str, zero_based_line: usize) -> usize {
    let mut cur_line = 0usize;
    for (ci, ch) in s.chars().enumerate() {
        if cur_line == zero_based_line {
            return ci;
        }
        if ch == '\n' {
            cur_line += 1;
        }
    }
    s.chars().count()
}

fn cursor_line_col(s: &str, char_idx: usize) -> (usize, usize) {
    let mut ln = 1usize;
    let mut col = 1usize;
    for (i, ch) in s.chars().enumerate() {
        if i >= char_idx {
            break;
        }
        if ch == '\n' {
            ln += 1;
            col = 1;
        } else {
            col += 1;
        }
    }
    (ln, col)
}

fn truncate_str(s: &str, max_chars: usize) -> String {
    let mut out: String = s.chars().take(max_chars).collect();
    if s.chars().count() > max_chars {
        out.push('…');
    }
    out
}

/// Locates the first `#RRGGBB` or `R,G,B` color token on a single line along with its byte span
/// so clicking the gutter swatch can edit it in-place cleanly.
#[cfg(not(target_arch = "wasm32"))]
fn find_line_color_match(line: &str) -> Option<LineColorMatch> {
    let code = line.split("//").next().unwrap_or(line);
    // 1. `#RRGGBB`
    if let Some(hpos) = code.find('#') {
        let hex = &code[hpos + 1..];
        if hex.len() >= 6 && hex.as_bytes()[..6].iter().all(u8::is_ascii_hexdigit) {
            let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
            let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
            let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
            return Some(LineColorMatch {
                color: Color32::from_rgb(r, g, b),
                byte_start: hpos,
                byte_end: hpos + 7,
                format: ColorTokenFormat::Hex,
            });
        }
    }

    // 2. Quoted `value="R,G,B"` or `color="R,G,B"` or `colorband...="R,G,B"` in XML
    let lc = code.to_ascii_lowercase();
    for needle in [
        "value=\"",
        "color=\"",
        "colorband",
        "colorosc",
        "colorpreamp",
    ] {
        if let Some(pos) = lc.find(needle) {
            if let Some(q1_rel) = code[pos..].find('"') {
                let val_start = pos + q1_rel + 1;
                if let Some(q2_rel) = code[val_start..].find('"') {
                    let val = &code[val_start..val_start + q2_rel];
                    if let Some(col) = parse_rgb_triplet(val) {
                        return Some(LineColorMatch {
                            color: col,
                            byte_start: val_start,
                            byte_end: val_start + q2_rel,
                            format: ColorTokenFormat::RgbCsv,
                        });
                    }
                }
            }
        }
    }

    // 3. Bare `R,G,B` at start of line (`viscolor.txt`)
    let trimmed_start = code.len() - code.trim_start().len();
    let trimmed = code[trimmed_start..].trim_end();
    if let Some(col) = parse_rgb_triplet(trimmed) {
        return Some(LineColorMatch {
            color: col,
            byte_start: trimmed_start,
            byte_end: trimmed_start + trimmed.len(),
            format: ColorTokenFormat::RgbCsv,
        });
    }
    None
}

#[cfg(not(target_arch = "wasm32"))]
fn parse_rgb_triplet(s: &str) -> Option<Color32> {
    let mut parts = s.split(',');
    let r: u8 = parts.next()?.trim().parse().ok()?;
    let g: u8 = parts.next()?.trim().parse().ok()?;
    let b_raw = parts.next()?.trim();
    let b_str = b_raw
        .split(|c: char| !c.is_ascii_digit())
        .next()
        .unwrap_or("");
    let b: u8 = b_str.parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some(Color32::from_rgb(r, g, b))
}

#[cfg(not(target_arch = "wasm32"))]
fn replace_color_on_line(text: &mut String, line_idx: usize, r: u8, g: u8, b: u8) -> bool {
    let mut line_start = 0usize;
    for (idx, line) in text.split('\n').enumerate() {
        if idx == line_idx {
            let Some(m) = find_line_color_match(line) else {
                return false;
            };
            let replacement = match m.format {
                ColorTokenFormat::Hex => format!("#{r:02X}{g:02X}{b:02X}"),
                ColorTokenFormat::RgbCsv => format!("{r},{g},{b}"),
            };
            let abs_start = line_start + m.byte_start;
            let abs_end = line_start + m.byte_end;
            if abs_start <= abs_end && abs_end <= text.len() {
                text.replace_range(abs_start..abs_end, &replacement);
                return true;
            }
            return false;
        }
        line_start += line.len() + 1;
    }
    false
}

// ---------------------------------------------------------------------------
// Syntax Highlighter

#[cfg(not(target_arch = "wasm32"))]
fn highlight_code(src: &str, lang: CodeLang) -> LayoutJob {
    let mut job = LayoutJob::default();
    let font = FontId::monospace(12.0);
    let plain = TextFormat {
        font_id: font.clone(),
        color: Color32::from_rgb(220, 228, 238),
        ..Default::default()
    };
    let comment = TextFormat {
        font_id: font.clone(),
        color: Color32::from_rgb(104, 118, 138),
        ..Default::default()
    };
    let tag_kw = TextFormat {
        font_id: font.clone(),
        color: Color32::from_rgb(94, 234, 212),
        ..Default::default()
    };
    let attr_ty = TextFormat {
        font_id: font.clone(),
        color: Color32::from_rgb(147, 197, 253),
        ..Default::default()
    };
    let string_f = TextFormat {
        font_id: font.clone(),
        color: Color32::from_rgb(252, 211, 77),
        ..Default::default()
    };
    let num_f = TextFormat {
        font_id: font,
        color: Color32::from_rgb(196, 181, 253),
        ..Default::default()
    };

    match lang {
        CodeLang::Plain => {
            for line in src.split_inclusive('\n') {
                let trimmed = line.trim_start();
                if trimmed.starts_with('[') && trimmed.contains(']') {
                    job.append(line, 0.0, tag_kw.clone());
                } else if trimmed.starts_with("//") || trimmed.starts_with(';') {
                    job.append(line, 0.0, comment.clone());
                } else if let Some(cpos) = line.find("//") {
                    let (code_part, comm_part) = line.split_at(cpos);
                    job.append(code_part, 0.0, num_f.clone());
                    job.append(comm_part, 0.0, comment.clone());
                } else if let Some(eq) = line.find('=') {
                    let (k, rest) = line.split_at(eq);
                    job.append(k, 0.0, attr_ty.clone());
                    job.append("=", 0.0, plain.clone());
                    let val = &rest[1..];
                    let val_fmt = if val.trim_start().starts_with('#') {
                        string_f.clone()
                    } else {
                        plain.clone()
                    };
                    job.append(val, 0.0, val_fmt);
                } else {
                    job.append(line, 0.0, plain.clone());
                }
            }
            job
        }
        CodeLang::Xml => {
            let bytes = src.as_bytes();
            let mut i = 0;
            while i < bytes.len() {
                if src[i..].starts_with("<!--") {
                    let end = src[i..].find("-->").map_or(src.len(), |e| i + e + 3);
                    job.append(&src[i..end], 0.0, comment.clone());
                    i = end;
                } else if bytes[i] == b'"' {
                    let mut end = i + 1;
                    while end < bytes.len() && bytes[end] != b'"' {
                        end += 1;
                    }
                    if end < bytes.len() {
                        end += 1;
                    }
                    job.append(&src[i..end], 0.0, string_f.clone());
                    i = end;
                } else if bytes[i] == b'<' {
                    let mut end = i + 1;
                    if end < bytes.len() && (bytes[end] == b'/' || bytes[end] == b'?') {
                        end += 1;
                    }
                    while end < bytes.len()
                        && (bytes[end].is_ascii_alphanumeric()
                            || matches!(bytes[end], b'_' | b'-' | b':'))
                    {
                        end += 1;
                    }
                    job.append(&src[i..end], 0.0, tag_kw.clone());
                    i = end;
                } else if bytes[i].is_ascii_alphabetic() {
                    let mut end = i;
                    while end < bytes.len()
                        && (bytes[end].is_ascii_alphanumeric()
                            || matches!(bytes[end], b'_' | b'-' | b':'))
                    {
                        end += 1;
                    }
                    let is_attr = end < bytes.len() && bytes[end] == b'=';
                    job.append(
                        &src[i..end],
                        0.0,
                        if is_attr {
                            attr_ty.clone()
                        } else {
                            plain.clone()
                        },
                    );
                    i = end;
                } else {
                    let ch = src[i..].chars().next().unwrap();
                    let next = i + ch.len_utf8();
                    let fmt = if ch == '>' || ch == '/' {
                        tag_kw.clone()
                    } else {
                        plain.clone()
                    };
                    job.append(&src[i..next], 0.0, fmt);
                    i = next;
                }
            }
            job
        }
        CodeLang::Maki => {
            let bytes = src.as_bytes();
            let mut i = 0;
            while i < bytes.len() {
                if src[i..].starts_with("//") {
                    let end = src[i..].find('\n').map_or(src.len(), |e| i + e);
                    job.append(&src[i..end], 0.0, comment.clone());
                    i = end;
                } else if src[i..].starts_with("/*") {
                    let end = src[i..].find("*/").map_or(src.len(), |e| i + e + 2);
                    job.append(&src[i..end], 0.0, comment.clone());
                    i = end;
                } else if bytes[i] == b'#' {
                    let end = src[i..].find('\n').map_or(src.len(), |e| i + e);
                    job.append(&src[i..end], 0.0, attr_ty.clone());
                    i = end;
                } else if bytes[i] == b'"' {
                    let mut end = i + 1;
                    while end < bytes.len() && bytes[end] != b'"' {
                        if bytes[end] == b'\\' && end + 1 < bytes.len() {
                            end += 2;
                        } else {
                            end += 1;
                        }
                    }
                    if end < bytes.len() {
                        end += 1;
                    }
                    job.append(&src[i..end], 0.0, string_f.clone());
                    i = end;
                } else if bytes[i].is_ascii_digit() {
                    let mut end = i;
                    while end < bytes.len()
                        && (bytes[end].is_ascii_alphanumeric() || bytes[end] == b'.')
                    {
                        end += 1;
                    }
                    job.append(&src[i..end], 0.0, num_f.clone());
                    i = end;
                } else if bytes[i].is_ascii_alphabetic() || bytes[i] == b'_' {
                    let mut end = i;
                    while end < bytes.len()
                        && (bytes[end].is_ascii_alphanumeric() || bytes[end] == b'_')
                    {
                        end += 1;
                    }
                    let word = &src[i..end];
                    let lc = word.to_ascii_lowercase();
                    let fmt = if matches!(
                        lc.as_str(),
                        "global"
                            | "function"
                            | "if"
                            | "else"
                            | "while"
                            | "for"
                            | "return"
                            | "new"
                            | "delete"
                            | "true"
                            | "false"
                            | "null"
                    ) {
                        tag_kw.clone()
                    } else if matches!(
                        lc.as_str(),
                        "int" | "float" | "double" | "boolean" | "string" | "void"
                    ) || stdapi::guid_of(&lc).is_some()
                    {
                        attr_ty.clone()
                    } else {
                        plain.clone()
                    };
                    job.append(word, 0.0, fmt);
                    i = end;
                } else {
                    let ch = src[i..].chars().next().unwrap();
                    let next = i + ch.len_utf8();
                    job.append(&src[i..next], 0.0, plain.clone());
                    i = next;
                }
            }
            job
        }
    }
}
