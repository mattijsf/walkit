// SPDX-License-Identifier: GPL-3.0-or-later

//! `walkit-studio`: interactive desktop and WebAssembly workbench for inspecting, authoring,
//! painting (`1×` and `@2x`), debugging, and exporting Winamp Modern (`.wal`) and Classic (`.wsz`) skins.

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::missing_errors_doc,
    clippy::missing_panics_doc,
    clippy::module_name_repetitions,
    clippy::needless_pass_by_value,
    clippy::struct_excessive_bools,
    clippy::too_many_lines
)]

mod app;
mod context;
mod cursor_view;
mod docs_db;
mod editor;
mod maki_compiler;
mod painter;
mod project;
mod renderer;

use egui::{Color32, CornerRadius, Visuals};

pub use crate::app::StudioApp;

#[cfg(target_arch = "wasm32")]
std::thread_local! {
    static SHARED_PROJECT_CTX: std::cell::RefCell<crate::context::ProjectContext> =
        std::cell::RefCell::new(crate::context::ProjectContext::default());
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn update_shared_project_ctx(ctx: &crate::context::ProjectContext) {
    SHARED_PROJECT_CTX.with(|cell| {
        *cell.borrow_mut() = ctx.clone();
    });
}

/// Applies the dark pro-tool studio theme to an `egui::Context`.
pub fn configure_theme(ctx: &egui::Context) {
    let mut visuals = Visuals::dark();
    visuals.window_fill = Color32::from_rgb(23, 26, 33);
    visuals.panel_fill = Color32::from_rgb(21, 24, 30);
    visuals.extreme_bg_color = Color32::from_rgb(15, 17, 22);
    visuals.faint_bg_color = Color32::from_rgb(26, 30, 38);
    visuals.selection.bg_fill = Color32::from_rgb(36, 102, 88);
    visuals.selection.stroke = egui::Stroke::new(1.0_f32, Color32::from_rgb(92, 224, 184));

    visuals.widgets.noninteractive.bg_stroke =
        egui::Stroke::new(1.0_f32, Color32::from_rgb(42, 48, 58));
    visuals.widgets.inactive.bg_fill = Color32::from_rgb(32, 37, 46);
    visuals.widgets.inactive.weak_bg_fill = Color32::from_rgb(29, 34, 42);
    visuals.widgets.inactive.bg_stroke = egui::Stroke::new(1.0_f32, Color32::from_rgb(48, 55, 68));
    visuals.widgets.inactive.corner_radius = CornerRadius::same(4);

    visuals.widgets.hovered.bg_fill = Color32::from_rgb(40, 48, 60);
    visuals.widgets.hovered.weak_bg_fill = Color32::from_rgb(36, 44, 56);
    visuals.widgets.hovered.bg_stroke = egui::Stroke::new(1.0_f32, Color32::from_rgb(76, 172, 150));
    visuals.widgets.hovered.corner_radius = CornerRadius::same(4);

    visuals.widgets.active.bg_fill = Color32::from_rgb(32, 74, 68);
    visuals.widgets.active.bg_stroke = egui::Stroke::new(1.0_f32, Color32::from_rgb(96, 232, 190));
    visuals.widgets.active.corner_radius = CornerRadius::same(4);

    ctx.set_theme(egui::Theme::Dark);
    ctx.options_mut(|o| o.theme_preference = egui::ThemePreference::Dark);
    ctx.set_visuals_of(egui::Theme::Dark, visuals.clone());
    ctx.set_visuals_of(egui::Theme::Light, visuals);
    ctx.style_mut(|style| {
        style.spacing.button_padding = egui::vec2(7.0, 3.0);
        style.spacing.item_spacing = egui::vec2(7.0, 5.0);
    });
}

#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::*;

/// Context-aware XML & MAKI autocomplete endpoint called directly by CodeMirror 6 in the browser.
/// Returns JSON `{ "from": <utf16>, "to": <utf16>, "items": [...] }`.
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen]
pub fn studio_cm_complete(path: &str, text: &str, cursor_utf16: usize, explicit: bool) -> String {
    use crate::context::MakiFileContext;
    use crate::editor::{
        byte_idx_to_utf16, compute_maki_completions, compute_xml_completions, utf16_to_byte_idx,
        CodeLang,
    };

    #[derive(serde::Serialize)]
    struct CmItem {
        label: String,
        apply: String,
        kind: String,
        desc: String,
        #[serde(rename = "cursorBack")]
        cursor_back: usize,
    }
    #[derive(serde::Serialize)]
    struct CmResp {
        from: usize,
        to: usize,
        items: Vec<CmItem>,
    }

    let lang = CodeLang::from_path(path);
    if lang == CodeLang::Plain {
        return "{\"from\":0,\"to\":0,\"items\":[]}".into();
    }

    let cursor_byte = utf16_to_byte_idx(text, cursor_utf16);
    let (items, replace_byte) = SHARED_PROJECT_CTX.with(|cell| {
        let pctx = cell.borrow();
        match lang {
            CodeLang::Xml => compute_xml_completions(text, cursor_byte, explicit, &pctx),
            CodeLang::Maki => {
                let mctx = MakiFileContext::parse(text, &pctx);
                compute_maki_completions(text, cursor_byte, explicit, &pctx, &mctx)
            }
            CodeLang::Plain => (Vec::new(), cursor_byte),
        }
    });

    let from_u16 = byte_idx_to_utf16(text, replace_byte);
    let resp = CmResp {
        from: from_u16,
        to: cursor_utf16,
        items: items
            .into_iter()
            .map(|it| CmItem {
                label: it.label,
                apply: it.insert,
                kind: it.kind,
                desc: it.desc,
                cursor_back: it.cursor_back,
            })
            .collect(),
    };
    serde_json::to_string(&resp).unwrap_or_else(|_| "{\"from\":0,\"to\":0,\"items\":[]}".into())
}

/// Hover documentation & cross-reference inspector called directly by CodeMirror 6 `hoverTooltip`.
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen]
pub fn studio_cm_hover(path: &str, text: &str, cursor_utf16: usize) -> String {
    use crate::context::{inspect_symbol_at_cursor, CursorInspectorInfo, MakiFileContext};
    use crate::editor::{utf16_to_byte_idx, CodeLang};

    #[derive(serde::Serialize)]
    struct CmHover {
        title: String,
        badge: String,
        summary: String,
        extra: String,
        #[serde(rename = "docKind")]
        doc_kind: String,
        #[serde(rename = "docTarget")]
        doc_target: String,
        #[serde(rename = "jumpFile")]
        jump_file: String,
        #[serde(rename = "jumpLine")]
        jump_line: usize,
    }

    let lang = CodeLang::from_path(path);
    if lang == CodeLang::Plain {
        return "null".into();
    }
    let cursor_byte = utf16_to_byte_idx(text, cursor_utf16);
    let info = SHARED_PROJECT_CTX.with(|cell| {
        let pctx = cell.borrow();
        let mctx = if lang == CodeLang::Maki {
            MakiFileContext::parse(text, &pctx)
        } else {
            MakiFileContext::default()
        };
        inspect_symbol_at_cursor(
            lang == CodeLang::Xml,
            lang == CodeLang::Maki,
            text,
            cursor_byte,
            &pctx,
            &mctx,
        )
    });

    let Some(info) = info else {
        return "null".into();
    };

    let hover = match info {
        CursorInspectorInfo::XmlElement {
            tag,
            title,
            maki_class,
            summary,
            attr_hint,
        } => {
            let extra = attr_hint
                .map(|(an, at, ad)| format!("{an} ({at}): {ad}"))
                .unwrap_or_default();
            CmHover {
                title: format!("<{tag}> — {title}"),
                badge: maki_class,
                summary,
                extra,
                doc_kind: "xml".into(),
                doc_target: tag,
                jump_file: String::new(),
                jump_line: 0,
            }
        }
        CursorInspectorInfo::MakiClass {
            name,
            parent,
            summary,
        } => CmHover {
            title: name.clone(),
            badge: parent.map_or_else(|| "MAKI Class".into(), |p| format!("extends {p}")),
            summary,
            extra: String::new(),
            doc_kind: "maki".into(),
            doc_target: name,
            jump_file: String::new(),
            jump_line: 0,
        },
        CursorInspectorInfo::MakiMember {
            class_name,
            sig,
            ret,
            is_event,
            desc,
        } => CmHover {
            title: format!("{class_name}.{sig}"),
            badge: if is_event {
                "event".into()
            } else {
                format!("-> {ret}")
            },
            summary: desc,
            extra: String::new(),
            doc_kind: "maki".into(),
            doc_target: class_name,
            jump_file: String::new(),
            jump_line: 0,
        },
        CursorInspectorInfo::XmlObjectRef {
            id,
            tag,
            maki_class,
            source_file,
            line,
        } => CmHover {
            title: format!("\"{id}\" -> <{tag}>"),
            badge: maki_class,
            summary: format!("XML element defined in {source_file}:{line}"),
            extra: String::new(),
            doc_kind: String::new(),
            doc_target: String::new(),
            jump_file: source_file,
            jump_line: line,
        },
    };
    serde_json::to_string(&hover).unwrap_or_else(|_| "null".into())
}

/// Mounts `walkit-studio` onto the HTML `<canvas>` element with id `canvas_id`.
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen]
pub async fn start_walkit_studio(canvas_id: String) -> Result<(), JsValue> {
    start_walkit_studio_with_options(canvas_id, None, None, None, None, None, None).await
}

/// Mounts `walkit-studio` onto `<canvas>` with optional deep-link or restored-session parameters
/// (`template`, `mode`, `file`, pre-fetched/restored `skin_name` + `skin_bytes`, or `file_content` override).
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen]
pub async fn start_walkit_studio_with_options(
    canvas_id: String,
    template: Option<String>,
    mode: Option<String>,
    file: Option<String>,
    skin_name: Option<String>,
    skin_bytes: Option<Vec<u8>>,
    file_content: Option<String>,
) -> Result<(), JsValue> {
    use wasm_bindgen::JsCast as _;

    std::panic::set_hook(Box::new(|info| {
        web_sys::console::error_1(&JsValue::from_str(&format!("walkit-studio panic: {info}")));
    }));

    let document = web_sys::window()
        .ok_or_else(|| JsValue::from_str("no browser window"))?
        .document()
        .ok_or_else(|| JsValue::from_str("no document"))?;

    let canvas = document
        .get_element_by_id(&canvas_id)
        .ok_or_else(|| JsValue::from_str(&format!("canvas #{canvas_id} not found")))?
        .dyn_into::<web_sys::HtmlCanvasElement>()
        .map_err(|_| JsValue::from_str(&format!("element #{canvas_id} is not a canvas")))?;

    let web_options = eframe::WebOptions::default();
    eframe::WebRunner::new()
        .start(
            canvas,
            web_options,
            Box::new(move |cc| {
                configure_theme(&cc.egui_ctx);
                let mut app = StudioApp::new(cc);
                app.apply_launch_options(
                    template.as_deref(),
                    mode.as_deref(),
                    file.as_deref(),
                    skin_name.as_deref(),
                    skin_bytes.as_deref(),
                    file_content.as_deref(),
                );
                Ok(Box::new(app))
            }),
        )
        .await
}
