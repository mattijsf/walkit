// SPDX-License-Identifier: GPL-3.0-or-later

//! `walkit-studio`: Swiss-army-knife `egui` workbench for inspecting, painting,
//! scripting, debugging, and exporting Winamp modern (`.wal`) skins.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use egui::{Color32, Pos2, Rect, RichText, Sense, Stroke, TextureHandle, TextureOptions, Ui, Vec2};
use walkit::draw::DrawCmd;
use walkit::host::{SkinSetup, WindowId};
use walkit::player::Status;
use walkit::runtime::inspect::{InspectContainer, InspectNode, InspectScript};
use walkit::SkinRuntime;
use web_time::Instant;

use crate::context::ProjectContext;
use crate::cursor_view::CursorPreviewer;
use crate::editor::CodeEditor;
use crate::maki_compiler::disassemble_maki;
use crate::painter::{DensityLayer, PixelPainter};
use crate::project::{
    classic_sheet_regions, downsample_2x_to_1x, encode_image_for_path, encode_rgba_png,
    enrich_classic_tree, find_tree_node, hit_tree_node, is_cursor_path, is_image_path,
    is_text_path, load_template, starter_content_for_path, SkinProject, ValidationIssue,
    CLASSIC_PART_BASE, TEMPLATES,
};
use crate::renderer::{
    render_window_image, ConsoleEntry, SharedPlayerState, StudioAssets, StudioHost, StudioPlayer,
};

/// Paints the mini `walkit-studio` brand icon matching `assets/studio-icon.svg`.
fn paint_brand_icon(ui: &mut Ui, size: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let p = ui.painter_at(rect);
    let s = size / 18.0;
    let pt = |x: f32, y: f32| Pos2::new(rect.left() + x * s, rect.top() + y * s);

    // Outer dark workbench chassis
    let cr = (4.0 * s).round().clamp(1.0, 255.0) as u8;
    p.rect_filled(
        rect,
        egui::CornerRadius::same(cr),
        Color32::from_rgb(24, 31, 41),
    );
    p.rect_stroke(
        rect,
        egui::CornerRadius::same(cr),
        Stroke::new(1.0_f32, Color32::from_rgb(56, 118, 148)),
        egui::StrokeKind::Inside,
    );

    // Upper LCD bay with spectrum bars + amber zone selection box
    let bay = Rect::from_min_max(pt(2.4, 2.4), pt(15.6, 9.6));
    p.rect_filled(
        bay,
        egui::CornerRadius::same(2),
        Color32::from_rgb(10, 15, 22),
    );
    for (bx, top) in [(3.6, 6.2), (5.4, 4.4), (7.2, 3.6), (9.0, 5.4)] {
        let bar = Rect::from_min_max(pt(bx, top), pt(bx + 1.2, 8.8));
        p.rect_filled(bar, 0.5, Color32::from_rgb(68, 224, 182));
    }
    let zone = Rect::from_min_max(pt(10.8, 3.4), pt(14.8, 8.6));
    p.rect_filled(zone, 1.0, Color32::from_rgba_unmultiplied(251, 191, 36, 42));
    p.rect_stroke(
        zone,
        1.0,
        Stroke::new(1.0_f32, Color32::from_rgb(251, 191, 36)),
        egui::StrokeKind::Inside,
    );

    // Lower workbench row: mini </> brackets on left + 3 color swatches on right
    p.rect_filled(
        Rect::from_min_max(pt(2.6, 11.2), pt(8.6, 15.6)),
        1.5,
        Color32::from_rgb(18, 25, 35),
    );
    p.line_segment(
        [pt(4.6, 12.4), pt(3.6, 13.4)],
        Stroke::new(1.1_f32, Color32::from_rgb(92, 224, 184)),
    );
    p.line_segment(
        [pt(3.6, 13.4), pt(4.6, 14.4)],
        Stroke::new(1.1_f32, Color32::from_rgb(92, 224, 184)),
    );
    p.line_segment(
        [pt(6.6, 12.4), pt(7.6, 13.4)],
        Stroke::new(1.1_f32, Color32::from_rgb(92, 224, 184)),
    );
    p.line_segment(
        [pt(7.6, 13.4), pt(6.6, 14.4)],
        Stroke::new(1.1_f32, Color32::from_rgb(92, 224, 184)),
    );

    p.rect_filled(
        Rect::from_min_max(pt(10.0, 11.4), pt(11.6, 13.0)),
        0.5,
        Color32::from_rgb(92, 224, 184),
    );
    p.rect_filled(
        Rect::from_min_max(pt(12.0, 11.4), pt(13.6, 13.0)),
        0.5,
        Color32::from_rgb(56, 189, 248),
    );
    p.rect_filled(
        Rect::from_min_max(pt(14.0, 11.4), pt(15.6, 13.0)),
        0.5,
        Color32::from_rgb(251, 191, 36),
    );
    p.line_segment(
        [pt(10.6, 15.2), pt(15.0, 13.8)],
        Stroke::new(1.3_f32, Color32::from_rgb(251, 191, 36)),
    );
}

fn is_main_container(containers: &[InspectContainer], idx: usize) -> bool {
    if let Some(main_idx) = containers
        .iter()
        .position(|c| c.id.eq_ignore_ascii_case("main"))
    {
        idx == main_idx
    } else {
        idx == 0
    }
}

fn friendly_window_label(id: &str) -> &str {
    match id.to_ascii_lowercase().as_str() {
        "main" => "Main",
        "equalizer" | "eq" => "EQ",
        "pledit" | "pl" => "Playlist",
        "library" | "ml" => "Library",
        "video" => "Video",
        "avs" => "AVS",
        "gen" => "Gen",
        _ => id,
    }
}

/// If a container defines a `"shade"` layout alongside a normal layout, returns `(normal_id, shade_id)`.
fn find_shade_pair(layouts: &[String]) -> Option<(&str, &str)> {
    let shade = layouts.iter().find(|l| l.eq_ignore_ascii_case("shade"))?;
    let normal = layouts
        .iter()
        .find(|l| l.eq_ignore_ascii_case("normal"))
        .or_else(|| layouts.iter().find(|l| !l.eq_ignore_ascii_case("shade")))?;
    Some((normal.as_str(), shade.as_str()))
}

#[derive(Clone, Debug)]
struct StageContextMenu {
    pos: Pos2,
    window_id: WindowId,
    container: String,
    layout: String,
    lx: i32,
    ly: i32,
    hit_oid: Option<usize>,
    just_opened: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum DocTarget {
    ClassicSheet {
        file: String,
        zone_id: Option<String>,
    },
    ModernElement {
        tag: String,
    },
    MakiClass {
        name: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WorkspaceMode {
    Inspect,
    Code,
    Paint,
    Debug,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DebugTab {
    Maki,
    Console,
    DrawList,
    Validator,
}

struct RenderedWindow {
    id: WindowId,
    container: String,
    layout: String,
    rect: walkit::draw::Rect,
    cmds: Vec<DrawCmd>,
    cmd_owners: Vec<Option<usize>>,
    texture: TextureHandle,
}

/// Async file-import channel for WASM file picker.
#[cfg(target_arch = "wasm32")]
type PendingUpload = Rc<RefCell<Option<(String, Vec<u8>)>>>;

pub struct StudioApp {
    mode: WorkspaceMode,
    debug_tab: DebugTab,
    project: SkinProject,
    current_template: String,

    // Runtime & rendering
    runtime: Option<SkinRuntime>,
    assets: Option<Rc<RefCell<StudioAssets>>>,
    player_state: Rc<RefCell<SharedPlayerState>>,
    logs: Rc<RefCell<Vec<ConsoleEntry>>>,
    windows: Vec<RenderedWindow>,
    containers_cache: Vec<InspectContainer>,
    scripts_cache: Vec<InspectScript>,
    tree_cache: HashMap<WindowId, InspectNode>,
    validation_cache: Vec<ValidationIssue>,

    // Stage settings
    density_scale: i32,
    stage_zoom: f32,
    pick_mode: bool,
    show_bounds: bool,
    hovered_obj: Option<(WindowId, usize, walkit::draw::Rect)>,
    selected_obj: Option<(WindowId, usize)>,
    selected_script_idx: usize,
    pointer_skin_pos: Option<(i32, i32)>,

    // Inspector & Explorer search
    tree_filter: String,
    file_search: String,
    sprite_filter: String,
    tweak_key: String,
    tweak_val: String,
    new_file_name: String,

    // Draw List inspector state
    draw_list_frozen: bool,
    draw_list_raw: bool,
    draw_list_filter: String,
    frozen_draw_windows: Vec<(WindowId, String, String, Vec<DrawCmd>, Vec<Option<usize>>)>,
    selected_draw_cmd: Option<(WindowId, usize, Option<walkit::draw::Rect>)>,
    scroll_to_draw_cmd: Option<(WindowId, usize)>,

    // Sub-editors
    editor: CodeEditor,
    painter: PixelPainter,
    cursor_view: CursorPreviewer,
    active_cursor_path: Option<String>,

    // Live project AST symbol context for IDE autocomplete & cross-references
    project_ctx: ProjectContext,
    project_ctx_dirty: bool,

    // Collapsible side panels, stage context menu, preview visibility, & inline file rename state
    show_left_panel: bool,
    show_right_panel: bool,
    hide_main_preview: bool,
    stage_context_menu: Option<StageContextMenu>,
    renaming_file: Option<(String, String)>,

    // Session auto-save persistence
    session_dirty: bool,
    session_dirty_at_ms: i64,
    session_saved_label: String,
    #[cfg(target_arch = "wasm32")]
    cm_last_synced_rev: u64,
    #[cfg(target_arch = "wasm32")]
    cm_last_synced_path: String,
    #[cfg(target_arch = "wasm32")]
    cm_frame_rect: Option<Rect>,
    #[cfg(target_arch = "wasm32")]
    cm_frame_jump: Option<usize>,

    // Status & timing
    last_frame: Instant,
    elapsed_ms: i64,
    clock_ms: Rc<Cell<i64>>,
    pointer_seq: i32,
    build_error: Option<String>,
    status_text: String,
    docs_modal: Option<DocTarget>,
    // Modern <gammaset> color theme editor state
    theme_editor_open: bool,
    theme_edit_name: String,
    theme_edit_groups: Vec<(String, i32, i32, i32, bool)>,
    theme_new_group: String,

    #[cfg(target_arch = "wasm32")]
    pending_upload: PendingUpload,
}

impl StudioApp {
    pub fn new(_cc: &eframe::CreationContext<'_>) -> Self {
        #[cfg(not(target_arch = "wasm32"))]
        let (project, restored_tpl, restored_mode, restored_file) = load_native_session()
            .unwrap_or_else(|| (load_template("starter_2x"), "starter_2x".into(), None, None));
        #[cfg(target_arch = "wasm32")]
        let (project, restored_tpl, restored_mode, restored_file): (
            SkinProject,
            String,
            Option<String>,
            Option<String>,
        ) = (load_template("starter_2x"), "starter_2x".into(), None, None);

        let mut app = Self {
            mode: WorkspaceMode::Inspect,
            debug_tab: DebugTab::Maki,
            project,
            current_template: restored_tpl,
            runtime: None,
            assets: None,
            player_state: Rc::new(RefCell::new(SharedPlayerState::default())),
            logs: Rc::new(RefCell::new(Vec::new())),
            windows: Vec::new(),
            containers_cache: Vec::new(),
            scripts_cache: Vec::new(),
            tree_cache: HashMap::new(),
            validation_cache: Vec::new(),
            density_scale: 2,
            stage_zoom: 1.0,
            pick_mode: false,
            show_bounds: false,
            hovered_obj: None,
            selected_obj: None,
            selected_script_idx: 0,
            pointer_skin_pos: None,
            tree_filter: String::new(),
            file_search: String::new(),
            sprite_filter: String::new(),
            tweak_key: String::new(),
            tweak_val: String::new(),
            new_file_name: String::new(),
            draw_list_frozen: false,
            draw_list_raw: false,
            draw_list_filter: String::new(),
            frozen_draw_windows: Vec::new(),
            selected_draw_cmd: None,
            scroll_to_draw_cmd: None,
            editor: CodeEditor::default(),
            painter: PixelPainter::default(),
            cursor_view: CursorPreviewer::default(),
            active_cursor_path: None,
            project_ctx: ProjectContext::default(),
            project_ctx_dirty: true,
            show_left_panel: true,
            show_right_panel: true,
            hide_main_preview: false,
            stage_context_menu: None,
            renaming_file: None,
            session_dirty: false,
            session_dirty_at_ms: 0,
            session_saved_label: "Session ready".into(),
            #[cfg(target_arch = "wasm32")]
            cm_last_synced_rev: u64::MAX,
            #[cfg(target_arch = "wasm32")]
            cm_last_synced_path: String::new(),
            #[cfg(target_arch = "wasm32")]
            cm_frame_rect: None,
            #[cfg(target_arch = "wasm32")]
            cm_frame_jump: None,
            last_frame: Instant::now(),
            elapsed_ms: 0,
            clock_ms: Rc::new(Cell::new(0)),
            pointer_seq: 0,
            build_error: None,
            status_text: "Ready".into(),
            docs_modal: None,
            theme_editor_open: false,
            theme_edit_name: "Custom Theme".into(),
            theme_edit_groups: vec![
                ("Background".into(), 0, 0, 0, false),
                ("Display".into(), 0, 0, 0, false),
                ("Buttons".into(), 0, 0, 0, false),
                ("Text".into(), 0, 0, 0, false),
            ],
            theme_new_group: String::new(),
            #[cfg(target_arch = "wasm32")]
            pending_upload: Rc::new(RefCell::new(None)),
        };
        app.open_initial_files();
        if let Some(m) = restored_mode.as_deref() {
            app.apply_mode_str(m);
        }
        if let Some(f) = restored_file.as_deref() {
            app.open_named_file(f, false);
        }
        app.rebuild_runtime();
        app
    }

    fn mark_session_dirty(&mut self) {
        self.session_dirty = true;
        self.session_dirty_at_ms = self.elapsed_ms;
        self.project_ctx_dirty = true;
    }

    /// Cleanly switches to a completely new `SkinProject`, resetting every editor, painter,
    /// cursor viewer, texture cache, and selection so no stale files or buffers ever leak.
    fn switch_project(&mut self, project: SkinProject, template_id: &str) {
        self.editor.reset();
        self.painter.reset();
        self.cursor_view.reset();
        self.active_cursor_path = None;
        self.assets = None;
        self.windows.clear();
        self.tree_cache.clear();
        self.frozen_draw_windows.clear();
        self.draw_list_frozen = false;
        self.selected_obj = None;
        self.hovered_obj = None;
        self.selected_draw_cmd = None;
        self.scroll_to_draw_cmd = None;
        self.docs_modal = None;
        self.theme_editor_open = false;
        self.hide_main_preview = false;
        self.stage_context_menu = None;
        self.renaming_file = None;
        self.build_error = None;
        self.project = project;
        self.current_template = template_id.to_string();
        self.project_ctx_dirty = true;
        self.open_initial_files();
        self.rebuild_runtime();
        self.mark_session_dirty();
    }

    fn apply_mode_str(&mut self, m: &str) {
        match m.to_ascii_lowercase().as_str() {
            "inspect" => self.mode = WorkspaceMode::Inspect,
            "code" | "editor" => self.mode = WorkspaceMode::Code,
            "paint" | "painter" | "sprites" => self.mode = WorkspaceMode::Paint,
            "debug" | "maki" | "drawlist" => self.mode = WorkspaceMode::Debug,
            _ => {}
        }
    }

    fn mode_str(&self) -> &'static str {
        match self.mode {
            WorkspaceMode::Inspect => "inspect",
            WorkspaceMode::Code => "code",
            WorkspaceMode::Paint => "paint",
            WorkspaceMode::Debug => "debug",
        }
    }

    fn open_named_file(&mut self, target: &str, switch_mode: bool) {
        if let Some(found) = self
            .project
            .files
            .keys()
            .find(|k| k.eq_ignore_ascii_case(target))
            .cloned()
        {
            if is_text_path(&found) {
                if let Some(bytes) = self.project.files.get(&found) {
                    let text = String::from_utf8_lossy(bytes).into_owned();
                    self.editor.open(&found, text, None);
                }
                if switch_mode {
                    self.mode = WorkspaceMode::Code;
                }
            } else if is_cursor_path(&found) {
                self.cursor_view.open_from_project(&self.project, &found);
                self.active_cursor_path = Some(found);
                if switch_mode {
                    self.mode = WorkspaceMode::Paint;
                }
            } else if is_image_path(&found) {
                self.active_cursor_path = None;
                self.painter.open_from_project(&self.project, &found);
                if switch_mode {
                    self.mode = WorkspaceMode::Paint;
                }
            }
        }
    }

    fn refresh_project_ctx(&mut self) {
        if !self.project_ctx_dirty {
            return;
        }
        let active_path = if self.editor.active_path.is_empty() {
            None
        } else {
            Some(self.editor.active_path.as_str())
        };
        let active_text = active_path.map(|_| self.editor.text.as_str());
        self.project_ctx = ProjectContext::build(&self.project, active_path, active_text);
        #[cfg(target_arch = "wasm32")]
        crate::update_shared_project_ctx(&self.project_ctx);
        self.project_ctx_dirty = false;
    }

    fn persist_session_now(&mut self) {
        self.save_all_pending();
        let Ok(zip_bytes) = self.project.export_session_zip() else {
            return;
        };
        let active_file = match self.mode {
            WorkspaceMode::Code => self.editor.active_path.clone(),
            WorkspaceMode::Paint => self
                .active_cursor_path
                .clone()
                .unwrap_or_else(|| self.painter.base_path.clone()),
            _ => self.editor.active_path.clone(),
        };
        #[cfg(target_arch = "wasm32")]
        {
            wasm_session_save(
                &self.project.name,
                &self.current_template,
                self.mode_str(),
                &active_file,
                &zip_bytes,
            );
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            save_native_session(
                &self.project.name,
                &self.current_template,
                self.mode_str(),
                &active_file,
                &zip_bytes,
            );
        }
        self.session_dirty = false;
        self.session_saved_label = "Saved".into();
    }

    fn reset_saved_session(&mut self) {
        #[cfg(target_arch = "wasm32")]
        wasm_session_clear();
        #[cfg(not(target_arch = "wasm32"))]
        clear_native_session();
        self.switch_project(load_template("starter_2x"), "starter_2x");
        self.session_dirty = false;
        self.session_saved_label = "Session reset".into();
        self.status_text = "Cleared saved session and loaded starter template".into();
    }

    fn open_initial_files(&mut self) {
        if let Some(bytes) = self.project.files.get("skin.xml") {
            let text = String::from_utf8_lossy(bytes).into_owned();
            self.editor.open("skin.xml", text, None);
        } else if let Some((path, bytes)) = self
            .project
            .files
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case("viscolor.txt"))
            .or_else(|| {
                self.project
                    .files
                    .iter()
                    .find(|(k, _)| k.eq_ignore_ascii_case("pledit.txt"))
            })
            .or_else(|| self.project.files.iter().find(|(k, _)| is_text_path(k)))
        {
            self.editor
                .open(path, String::from_utf8_lossy(bytes).into_owned(), None);
        }
        let initial_img = if self.project.is_classic() {
            self.project
                .files
                .keys()
                .find(|k| k.eq_ignore_ascii_case("cbuttons.bmp"))
                .or_else(|| {
                    self.project
                        .files
                        .keys()
                        .find(|k| k.eq_ignore_ascii_case("main.bmp"))
                })
                .cloned()
        } else {
            None
        };
        if let Some(img) = initial_img {
            self.painter.open_from_project(&self.project, &img);
        } else if let Some((base, _, _)) = self.project.image_asset_pairs().first() {
            self.painter.open_from_project(&self.project, base);
        }
    }

    fn save_active_editor(&mut self) {
        if !self.editor.active_path.is_empty() && self.editor.dirty {
            self.project.files.insert(
                self.editor.active_path.clone(),
                self.editor.text.as_bytes().to_vec(),
            );
            self.editor.dirty = false;
        }
    }

    fn push_log(&self, kind: &'static str, msg: impl Into<String>) {
        let mut logs = self.logs.borrow_mut();
        logs.push(ConsoleEntry {
            kind,
            message: msg.into(),
        });
        if logs.len() > 250 {
            logs.drain(0..50);
        }
    }

    fn save_all_pending(&mut self) {
        self.save_active_editor();
        if self.painter.dirty {
            let _ = self.painter.apply_to_project(&mut self.project);
        }
    }

    fn rebuild_runtime(&mut self) {
        self.save_all_pending();
        self.build_error = None;
        self.validation_cache = self.project.validate();

        let (mem_files, _compiled) = match self.project.build_runtime_files() {
            Ok(v) => v,
            Err(err) => {
                self.build_error = Some(err.clone());
                self.status_text = "Build error".into();
                self.push_log("err", err);
                return;
            }
        };

        let host_files = mem_files.clone();
        let assets = Rc::new(RefCell::new(StudioAssets::new(Box::new(host_files))));
        let host = StudioHost {
            assets: Rc::clone(&assets),
            logs: Rc::clone(&self.logs),
        };
        let player = StudioPlayer {
            state: Rc::clone(&self.player_state),
            logs: Rc::clone(&self.logs),
        };

        let clock = Rc::clone(&self.clock_ms);
        clock.set(self.elapsed_ms);
        let mut rt = SkinRuntime::new(
            Box::new(mem_files),
            Box::new(host),
            Box::new(player),
            SkinSetup {
                skin_name: self.project.name.clone(),
                ..SkinSetup::default()
            },
            Rc::new(move || clock.get()),
        );
        let mut pres = rt.presentation();
        pres.viewport = (900, 700);
        pres.free_windows = true;
        rt.set_presentation(&pres);
        rt.load();
        rt.set_app_active(true);
        // Open equalizer too if present ("eq" or "equalizer"), and playlist for Classic (.wsz)
        rt.open_window("eq");
        rt.open_window("equalizer");
        if self.project.is_classic() {
            rt.open_window("pledit");
        }
        let _ = rt.tick();

        self.containers_cache = rt.inspect_containers();
        self.scripts_cache = rt.inspect_scripts();
        self.assets = Some(assets);
        self.runtime = Some(rt);
        self.windows.clear();
        self.tree_cache.clear();
        self.selected_obj = None;
        self.hovered_obj = None;
        self.selected_draw_cmd = None;
        // Default Debug tab sensibly: Draw List for Classic (.wsz) or scriptless skins, MAKI Debugger otherwise
        if self.scripts_cache.is_empty() && self.debug_tab == DebugTab::Maki {
            self.debug_tab = DebugTab::DrawList;
        } else if !self.scripts_cache.is_empty()
            && !self.project.is_classic()
            && self.debug_tab == DebugTab::DrawList
            && self.mode != WorkspaceMode::Debug
        {
            self.debug_tab = DebugTab::Maki;
        }
        let kind_badge = if self.project.is_classic() {
            "Classic .wsz"
        } else {
            "Modern .wal"
        };
        self.status_text = format!(
            "{} [{kind_badge}] ({} files · {} scripts)",
            self.project.name,
            self.project.files.len(),
            self.scripts_cache.len()
        );
        self.project_ctx_dirty = true;
        self.push_log("studio", self.status_text.clone());
    }

    fn refresh_windows(&mut self, ctx: &egui::Context) {
        let Some(rt) = self.runtime.as_mut() else {
            return;
        };
        let Some(assets_rc) = self.assets.as_ref() else {
            return;
        };

        self.clock_ms.set(self.elapsed_ms);
        let ticked = rt.tick();
        if !ticked && !self.windows.is_empty() {
            return;
        }

        let ids = rt.window_ids();
        let mut new_windows = Vec::with_capacity(ids.len());
        self.tree_cache.clear();
        let mut next_classic_id = CLASSIC_PART_BASE;

        let effective_scale = if self.project.is_classic() {
            1
        } else {
            self.density_scale
        };
        for wid in ids {
            let info = rt.window_info(wid);
            let rect = rt.window_rect(wid);
            let (cmds, cmd_owners) = rt.inspect_window_draw_owned(wid);
            let img = {
                let mut assets = assets_rc.borrow_mut();
                render_window_image(&mut assets, rect, &cmds, effective_scale)
            };
            let tex = ctx.load_texture(
                format!("win_{}_{}", wid.0, effective_scale),
                img,
                TextureOptions::NEAREST,
            );
            if let Some(mut tree) = rt.inspect_window_tree(wid) {
                enrich_classic_tree(&mut tree, rect.width, rect.height, &mut next_classic_id);
                self.tree_cache.insert(wid, tree);
            }
            new_windows.push(RenderedWindow {
                id: wid,
                container: info.container,
                layout: info.layout,
                rect,
                cmds,
                cmd_owners,
                texture: tex,
            });
        }
        self.containers_cache = rt.inspect_containers();
        self.scripts_cache = rt.inspect_scripts();
        self.windows = new_windows;
    }

    fn handle_dropped_files(&mut self, ctx: &egui::Context) {
        let dropped: Vec<egui::DroppedFile> = ctx.input(|i| i.raw.dropped_files.clone());
        for f in dropped {
            let name = if !f.name.is_empty() {
                f.name.clone()
            } else {
                f.path
                    .as_ref()
                    .and_then(|p| p.file_name())
                    .map_or_else(|| "skin.wal".into(), |s| s.to_string_lossy().into_owned())
            };
            #[cfg(not(target_arch = "wasm32"))]
            let bytes = f
                .bytes
                .as_deref()
                .map(Vec::from)
                .or_else(|| f.path.as_ref().and_then(|p| std::fs::read(p).ok()));
            #[cfg(target_arch = "wasm32")]
            let bytes = f.bytes.as_deref().map(Vec::from);

            if let Some(data) = bytes {
                self.ingest_file(&name, data);
            }
        }

        #[cfg(target_arch = "wasm32")]
        {
            let uploaded = self.pending_upload.borrow_mut().take();
            if let Some((name, data)) = uploaded {
                self.ingest_file(&name, data);
            }
        }
    }

    fn ingest_file(&mut self, name: &str, data: Vec<u8>) {
        let lc = name.to_ascii_lowercase();
        if lc.ends_with(".wal") || lc.ends_with(".wsz") || lc.ends_with(".zip") {
            match SkinProject::import_wal(name, &data) {
                Ok(proj) => {
                    self.switch_project(proj, "");
                    self.mode = WorkspaceMode::Inspect;
                }
                Err(e) => {
                    self.build_error = Some(e.clone());
                    self.push_log("err", e);
                }
            }
        } else if is_cursor_path(name) {
            let path = if name.contains('/') || self.project.is_classic() {
                name.to_string()
            } else {
                format!("cursors/{name}")
            };
            self.project.files.insert(path.clone(), data);
            self.cursor_view.open_from_project(&self.project, &path);
            self.active_cursor_path = Some(path.clone());
            self.rebuild_runtime();
            self.mark_session_dirty();
            self.mode = WorkspaceMode::Paint;
            self.push_log("studio", format!("Imported cursor {path}"));
        } else if is_image_path(name) {
            let path = if name.contains('/') || self.project.is_classic() {
                name.to_string()
            } else {
                format!("images/{name}")
            };
            self.project.files.insert(path.clone(), data);
            self.active_cursor_path = None;
            self.painter.open_from_project(&self.project, &path);
            self.rebuild_runtime();
            self.mark_session_dirty();
            self.mode = WorkspaceMode::Paint;
            self.push_log("studio", format!("Imported {path}"));
        } else {
            self.project.files.insert(name.to_string(), data);
            if is_text_path(name) {
                let txt =
                    String::from_utf8_lossy(self.project.files.get(name).unwrap()).into_owned();
                self.editor.open(name, txt, None);
                self.mode = WorkspaceMode::Code;
            }
            self.rebuild_runtime();
            self.mark_session_dirty();
        }
    }

    /// Loads a `.wal`, image, cursor, or text file into the studio workspace (used by CLI arg & file drop).
    pub fn load_wal_bytes(&mut self, name: &str, data: &[u8]) {
        self.ingest_file(name, data.to_vec());
    }

    /// Applies initial launch options (from URL query parameters or restored IndexedDB session):
    /// - `skin_bytes` + `skin_name`: loads a fetched/restored `.wal`/`.wsz` archive directly
    /// - `template`: switches to a built-in template
    /// - `mode`: switches initial workspace tab (`inspect`, `code`, `paint`, `debug`)
    /// - `file`: opens a specific text file in Code, or image/cursor in Paint
    pub fn apply_launch_options(
        &mut self,
        template: Option<&str>,
        mode: Option<&str>,
        file: Option<&str>,
        skin_name: Option<&str>,
        skin_bytes: Option<&[u8]>,
        file_content: Option<&str>,
    ) {
        if let Some(bytes) = skin_bytes {
            let name = skin_name.filter(|s| !s.is_empty()).unwrap_or("skin.wal");
            if let Ok(proj) = SkinProject::import_wal(name, bytes) {
                self.switch_project(proj, template.unwrap_or(""));
                self.session_dirty = false;
                self.session_saved_label = "Restored session".into();
            }
        } else if let Some(tpl) = template.filter(|s| !s.is_empty()) {
            let normalized = match tpl.to_ascii_lowercase().as_str() {
                "modern" | "walkit-modern" | "walkit_modern" => "walkit_modern",
                "classic" | "walkit-classic" | "walkit_classic" => "walkit_classic",
                "drawer" | "drawer-maki" | "drawer_maki" | "maki" => "drawer_maki",
                "minimal" => "minimal",
                "blank_modern" | "blank-modern" => "blank_modern",
                "blank_classic" | "blank-classic" => "blank_classic",
                _ => "starter_2x",
            };
            self.switch_project(load_template(normalized), normalized);
            self.session_dirty = false;
        }

        if let (Some(target), Some(content)) = (file.filter(|s| !s.is_empty()), file_content) {
            let key = self
                .project
                .files
                .keys()
                .find(|k| k.eq_ignore_ascii_case(target))
                .cloned()
                .unwrap_or_else(|| target.to_string());
            self.project
                .files
                .insert(key.clone(), content.as_bytes().to_vec());
            self.editor.open(&key, content.to_string(), None);
            self.project_ctx_dirty = true;
            self.rebuild_runtime();
            self.session_dirty = false;
            self.session_saved_label = "Loaded from guide".into();
        }

        if let Some(m) = mode.filter(|s| !s.is_empty()) {
            self.apply_mode_str(m);
        }

        if let Some(target) = file.filter(|s| !s.is_empty()) {
            self.open_named_file(target, mode.is_none());
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn open_file_native(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter(
                "Winamp Skin / Asset (.wal, .wsz, .png, .bmp, .cur, .ani, .txt, .xml, .m)",
                &[
                    "wal", "wsz", "zip", "png", "bmp", "cur", "ani", "txt", "xml", "m",
                ],
            )
            .pick_file()
        {
            if let Ok(bytes) = std::fs::read(&path) {
                let name = path
                    .file_name()
                    .map_or_else(|| "skin.wal".into(), |s| s.to_string_lossy().into_owned());
                self.ingest_file(&name, bytes);
            }
        }
    }

    fn export_wal(&mut self) {
        self.save_all_pending();
        match self.project.export_wal() {
            Ok(bytes) => {
                let filename = self.project.export_filename();
                #[cfg(not(target_arch = "wasm32"))]
                {
                    if let Some(dest) = rfd::FileDialog::new().set_file_name(&filename).save_file()
                    {
                        if let Err(e) = std::fs::write(&dest, &bytes) {
                            self.build_error = Some(format!("Write failed: {e}"));
                        } else {
                            self.push_log(
                                "studio",
                                format!("Exported {} ({} bytes)", dest.display(), bytes.len()),
                            );
                        }
                    }
                }
                #[cfg(target_arch = "wasm32")]
                {
                    trigger_wasm_download(&filename, &bytes);
                    self.push_log(
                        "studio",
                        format!(
                            "Exported {filename} ({:.1} KB)",
                            bytes.len() as f64 / 1024.0
                        ),
                    );
                }
            }
            Err(e) => {
                self.build_error = Some(e.clone());
                self.push_log("err", e);
            }
        }
    }

    fn jump_to_xml_id(&mut self, xml_id: &str) {
        if let Some((file, line)) = self.project.find_xml_id(xml_id) {
            self.save_active_editor();
            if let Some(bytes) = self.project.files.get(&file) {
                let text = String::from_utf8_lossy(bytes).into_owned();
                self.editor.open(&file, text, Some(line));
                self.mode = WorkspaceMode::Code;
            }
        }
    }

    fn jump_to_paint(&mut self, bitmap_file: &str) {
        if self.painter.dirty {
            let _ = self.painter.apply_to_project(&mut self.project);
        }
        self.painter.open_from_project(&self.project, bitmap_file);
        self.mode = WorkspaceMode::Paint;
    }

    fn open_picked_node_in_paint(&mut self, node: &InspectNode) {
        // 1. Classic synthetic sub-element: `xml_params` contains ("sheet", "shufrep.bmp")
        if let Some((_, sheet)) = node.attrs.iter().find(|(k, _)| k == "sheet") {
            let sheet = sheet.clone();
            if is_text_path(&sheet) {
                if let Some(found) = self
                    .project
                    .files
                    .keys()
                    .find(|k| k.eq_ignore_ascii_case(&sheet))
                    .cloned()
                {
                    self.save_active_editor();
                    if let Some(bytes) = self.project.files.get(&found) {
                        let text = String::from_utf8_lossy(bytes).into_owned();
                        self.editor.open(&found, text, None);
                        self.mode = WorkspaceMode::Code;
                        self.status_text = format!("Picked #{} -> {found}", node.id);
                    }
                }
                return;
            }
            if let Some(found) = self
                .project
                .files
                .keys()
                .find(|k| k.eq_ignore_ascii_case(&sheet))
                .cloned()
            {
                self.jump_to_paint(&found);
                let regions = crate::project::classic_sheet_regions();
                self.painter.select_region_by_id(&regions, &node.id);
                self.status_text = format!("Picked <{}> #{} -> {found}", node.tag, node.id);
                return;
            }
        }

        // 2. Modern XML widget: resolve first bitmap attribute (`image`, `thumb`, `background`, ...)
        const BM_KEYS: &[&str] = &[
            "image",
            "thumb",
            "background",
            "normal",
            "activeimage",
            "hoverimage",
            "downimage",
            "playbitmap",
            "notfoundimage",
        ];
        let mut resolved: Option<(String, String)> = None;
        let bms = self
            .runtime
            .as_ref()
            .map(|rt| rt.inspect_bitmaps())
            .unwrap_or_default();
        'outer: for key in BM_KEYS {
            for (pk, pv) in &node.attrs {
                if pk.eq_ignore_ascii_case(key) && !pv.is_empty() {
                    if let Some(bm) = bms.iter().find(|b| b.id.eq_ignore_ascii_case(pv)) {
                        resolved = Some((bm.id.to_string(), bm.file.to_string()));
                        break 'outer;
                    }
                }
            }
        }
        if let Some((bm_id, file)) = resolved {
            if let Some(found) = self
                .project
                .files
                .keys()
                .find(|k| k.eq_ignore_ascii_case(&file))
                .cloned()
            {
                self.jump_to_paint(&found);
                self.painter.select_region_by_id(&bms, &bm_id);
                self.status_text =
                    format!("Picked <{}> #{} -> {found} ({bm_id})", node.tag, node.id);
            }
        }
    }

    fn picked_node_paint_target(&self, node: &InspectNode) -> Option<String> {
        if let Some((_, sheet)) = node.attrs.iter().find(|(k, _)| k == "sheet") {
            if is_text_path(sheet) {
                return None;
            }
            return self
                .project
                .files
                .keys()
                .find(|k| k.eq_ignore_ascii_case(sheet))
                .cloned();
        }
        const BM_KEYS: &[&str] = &[
            "image",
            "thumb",
            "background",
            "normal",
            "activeimage",
            "hoverimage",
            "downimage",
            "playbitmap",
            "notfoundimage",
        ];
        let bms = self
            .runtime
            .as_ref()
            .map(|rt| rt.inspect_bitmaps())
            .unwrap_or_default();
        for key in BM_KEYS {
            for (pk, pv) in &node.attrs {
                if pk.eq_ignore_ascii_case(key) && !pv.is_empty() {
                    if let Some(bm) = bms.iter().find(|b| b.id.eq_ignore_ascii_case(pv)) {
                        if let Some(found) = self
                            .project
                            .files
                            .keys()
                            .find(|k| k.eq_ignore_ascii_case(&bm.file))
                            .cloned()
                        {
                            return Some(found);
                        }
                    }
                }
            }
        }
        None
    }

    fn picked_node_code_target(&self, node: &InspectNode) -> Option<String> {
        if let Some((_, sheet)) = node.attrs.iter().find(|(k, _)| k == "sheet") {
            if is_text_path(sheet) {
                return self
                    .project
                    .files
                    .keys()
                    .find(|k| k.eq_ignore_ascii_case(sheet))
                    .cloned();
            }
            return None;
        }
        if !node.id.is_empty() {
            if let Some((file, line)) = self.project.find_xml_id(&node.id) {
                return Some(format!("{file}:{line}"));
            }
        }
        None
    }

    fn picked_node_doc_target(&self, node: &InspectNode) -> Option<DocTarget> {
        let db = crate::docs_db::db();
        if let Some((_, sheet)) = node.attrs.iter().find(|(k, _)| k == "sheet") {
            if db.sheet(sheet).is_some() {
                let zone_id = if !node.id.is_empty() && db.zone(sheet, &node.id).is_some() {
                    Some(node.id.clone())
                } else {
                    None
                };
                return Some(DocTarget::ClassicSheet {
                    file: sheet.clone(),
                    zone_id,
                });
            }
        }
        if db.modern_element(&node.tag).is_some() {
            return Some(DocTarget::ModernElement {
                tag: node.tag.clone(),
            });
        }
        None
    }

    fn open_picked_node_in_code(&mut self, node: &InspectNode) {
        if let Some((_, sheet)) = node.attrs.iter().find(|(k, _)| k == "sheet") {
            let sheet = sheet.clone();
            if is_text_path(&sheet) {
                if let Some(found) = self
                    .project
                    .files
                    .keys()
                    .find(|k| k.eq_ignore_ascii_case(&sheet))
                    .cloned()
                {
                    self.save_active_editor();
                    if let Some(bytes) = self.project.files.get(&found) {
                        let text = String::from_utf8_lossy(bytes).into_owned();
                        self.editor.open(&found, text, None);
                        self.mode = WorkspaceMode::Code;
                        self.status_text = format!("Picked #{} -> {found}", node.id);
                    }
                }
            }
            return;
        }
        if !node.id.is_empty() {
            self.jump_to_xml_id(&node.id);
            self.status_text = format!("Picked <{}> #{}", node.tag, node.id);
        }
    }

    fn inspect_node_any(&self, wid: WindowId, oid: usize) -> Option<InspectNode> {
        if oid >= CLASSIC_PART_BASE {
            return self
                .tree_cache
                .get(&wid)
                .and_then(|root| find_tree_node(root, oid))
                .cloned();
        }
        self.runtime.as_ref().and_then(|rt| rt.inspect_object(oid))
    }

    fn hit_any(&mut self, wid: WindowId, lx: i32, ly: i32) -> Option<usize> {
        if self.project.is_classic() {
            if let Some(root) = self.tree_cache.get(&wid) {
                if let Some(oid) = hit_tree_node(root, lx, ly) {
                    return Some(oid);
                }
            }
        }
        self.runtime
            .as_mut()
            .and_then(|rt| rt.inspect_hit(wid, lx, ly))
    }

    // -----------------------------------------------------------------------
    // UI Panels

    fn ui_top_bar(&mut self, ctx: &egui::Context) {
        let wide_top = ctx.screen_rect().width() >= 1120.0;
        egui::TopBottomPanel::top("top_bar")
            .frame(egui::Frame::side_top_panel(&ctx.style()).inner_margin(egui::Margin::symmetric(8, 5)))
            .show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    paint_brand_icon(ui, 18.0);
                    ui.label(
                        RichText::new("walkit-studio")
                            .strong()
                            .color(Color32::from_rgb(92, 224, 184)),
                    );
                    #[cfg(target_arch = "wasm32")]
                    let docs_url = "/walkit/skinning/";
                    #[cfg(not(target_arch = "wasm32"))]
                    let docs_url = "https://mattijsf.github.io/walkit/skinning/";
                    ui.add(
                        egui::Hyperlink::from_label_and_url(
                            RichText::new("Docs ↗")
                                .small()
                                .color(Color32::from_rgb(138, 162, 188)),
                            docs_url,
                        )
                        .open_in_new_tab(true),
                    )
                    .on_hover_text("Open Walkit Skinning Guide & API reference in a new tab");
                    ui.separator();

                    // Workspace Mode Switcher
                    for (m, lbl, tip) in [
                        (
                            WorkspaceMode::Inspect,
                            "🔍 Inspect",
                            "Inspect live skin hierarchy, click widgets to see XML/bitmap/script connections, and tweak attributes live",
                        ),
                        (
                            WorkspaceMode::Code,
                            "</> Code",
                            "Edit XML, MAKI scripts, viscolor.txt, pledit.txt, and README.txt with IDE autocomplete and color pickers",
                        ),
                        (
                            WorkspaceMode::Paint,
                            "🎨 Paint",
                            "Paint sprites (1× & @2x), inspect pixel zones, generate 9-slice XML / region.txt, and preview .cur/.ani cursors",
                        ),
                        (
                            WorkspaceMode::Debug,
                            "🐞 Debug",
                            "Inspect MAKI bytecode/bindings, live console logs, frame Draw List commands, and skin validator checks",
                        ),
                    ] {
                        if ui
                            .selectable_label(self.mode == m, lbl)
                            .on_hover_text(tip)
                            .clicked()
                        {
                            self.mode = m;
                            self.mark_session_dirty();
                        }
                    }

                    ui.separator();

                    // Simulated Player Transport
                    {
                        let mut ps = self.player_state.borrow_mut();
                        if ui.button("⏮").on_hover_text("Previous simulated track").clicked() {
                            let n = ps.tracks.len().max(1);
                            ps.track_index = (ps.track_index + n - 1) % n;
                            ps.position_ms = 0.0;
                        }
                        let play_lbl = if ps.status == Status::Playing { "⏸" } else { "▶" };
                        if ui.button(play_lbl).on_hover_text("Play / Pause simulated playback").clicked() {
                            ps.status = if ps.status == Status::Playing {
                                Status::Paused
                            } else {
                                Status::Playing
                            };
                        }
                        if ui.button("⏹").on_hover_text("Stop simulated playback").clicked() {
                            ps.status = Status::Stopped;
                            ps.position_ms = 0.0;
                        }
                        if ui.button("⏭").on_hover_text("Next simulated track").clicked() {
                            ps.track_index = (ps.track_index + 1) % ps.tracks.len().max(1);
                            ps.position_ms = 0.0;
                        }
                        let cur_ms = ps.position_ms as i32;
                        let len_ms = ps.current_track().length_ms;
                        ui.monospace(
                            RichText::new(format!(
                                "{}:{:02} / {}:{:02}",
                                cur_ms / 60000,
                                (cur_ms / 1000) % 60,
                                len_ms / 60000,
                                (len_ms / 1000) % 60
                            ))
                            .color(Color32::from_rgb(92, 224, 184)),
                        )
                        .on_hover_text("Simulated track elapsed / total time");
                    }

                    if wide_top {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let exp_lbl = if self.project.is_classic() { "Export .wsz" } else { "Export .wal" };
                            let exp_tip = if self.project.is_classic() {
                                "Download a Winamp 5-compatible Classic .wsz archive"
                            } else {
                                "Compile MAKI scripts, guarantee 1× fallbacks, and download a Winamp 5-compatible .wal archive"
                            };
                            if ui.button(exp_lbl).on_hover_text(exp_tip).clicked() {
                                self.export_wal();
                            }
                            if ui.button("▶ Build").on_hover_text("Save pending edits, compile MAKI scripts, and rebuild the live skin (Cmd/Ctrl+S)").clicked() {
                                self.rebuild_runtime();
                                self.mark_session_dirty();
                            }
                            egui::ComboBox::from_id_salt("tpl_combo")
                                .selected_text("Templates")
                                .width(105.0)
                                .show_ui(ui, |ui| {
                                    for t in TEMPLATES {
                                        if ui
                                            .selectable_label(self.current_template == t.id, t.label)
                                            .on_hover_text("Load this starter or blank skeleton skin (replaces current workspace)")
                                            .clicked()
                                        {
                                            self.switch_project(load_template(t.id), t.id);
                                        }
                                    }
                                });
                            if ui.button("Open File").on_hover_text("Open a .wal/.wsz skin, sprite (.png/.bmp), cursor (.cur/.ani), or text file — or drag & drop anywhere").clicked() {
                                #[cfg(not(target_arch = "wasm32"))]
                                self.open_file_native();
                                #[cfg(target_arch = "wasm32")]
                                spawn_wasm_file_picker(Rc::clone(&self.pending_upload));
                            }
                        });
                    } else {
                        ui.separator();
                        if ui.button("Open File").on_hover_text("Open a .wal/.wsz skin, sprite (.png/.bmp), cursor (.cur/.ani), or text file — or drag & drop anywhere").clicked() {
                            #[cfg(not(target_arch = "wasm32"))]
                            self.open_file_native();
                            #[cfg(target_arch = "wasm32")]
                            spawn_wasm_file_picker(Rc::clone(&self.pending_upload));
                        }
                        egui::ComboBox::from_id_salt("tpl_combo")
                            .selected_text("Templates")
                            .width(105.0)
                            .show_ui(ui, |ui| {
                                for t in TEMPLATES {
                                    if ui
                                        .selectable_label(self.current_template == t.id, t.label)
                                        .on_hover_text("Load this starter or blank skeleton skin (replaces current workspace)")
                                        .clicked()
                                    {
                                        self.switch_project(load_template(t.id), t.id);
                                    }
                                }
                            });
                        if ui.button("▶ Build").on_hover_text("Save pending edits, compile MAKI scripts, and rebuild the live skin (Cmd/Ctrl+S)").clicked() {
                            self.rebuild_runtime();
                            self.mark_session_dirty();
                        }
                        let exp_lbl = if self.project.is_classic() { "Export .wsz" } else { "Export .wal" };
                        let exp_tip = if self.project.is_classic() {
                            "Download a Winamp 5-compatible Classic .wsz archive"
                        } else {
                            "Compile MAKI scripts, guarantee 1× fallbacks, and download a Winamp 5-compatible .wal archive"
                        };
                        if ui.button(exp_lbl).on_hover_text(exp_tip).clicked() {
                            self.export_wal();
                        }
                    }
                });
            });

        // Secondary context strip: Left Sidebar Toggle, Skin-wide Density (Modern), Windows & Layouts, Color Themes, Right Preview/Inspector Toggle
        egui::TopBottomPanel::top("sub_bar")
            .frame(egui::Frame::side_top_panel(&ctx.style()).inner_margin(egui::Margin::symmetric(8, 4)))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    // Left sidebar collapse/expand toggle (only in modes that have a left sidebar)
                    let left_label = match self.mode {
                        WorkspaceMode::Inspect => Some("Hierarchy"),
                        WorkspaceMode::Code => Some("Files"),
                        WorkspaceMode::Paint => Some("Assets"),
                        WorkspaceMode::Debug => None,
                    };
                    if let Some(ll) = left_label {
                        let arrow = if self.show_left_panel { "◀" } else { "▶" };
                        ui.toggle_value(&mut self.show_left_panel, format!("{arrow} {ll}"))
                            .on_hover_text(format!("Collapse or expand the left {ll} sidebar"));
                        ui.separator();
                    }

                    if !self.project.is_classic() {
                        ui.label(RichText::new("Density:").small().color(Color32::from_rgb(138, 150, 168)));
                        if ui
                            .selectable_label(self.density_scale == 1, "1×")
                            .on_hover_text("Preview skin using standard 1× Winamp 5 fallback sprites")
                            .clicked()
                        {
                            self.density_scale = 1;
                            self.windows.clear();
                        }
                        if ui
                            .selectable_label(self.density_scale == 2, "2× (@2x)")
                            .on_hover_text("Preview skin using walkit's HiDPI @2x sprites (with automatic 1× fallback)")
                            .clicked()
                        {
                            self.density_scale = 2;
                            self.windows.clear();
                        }
                        ui.separator();
                    }

                    let mut toggle_container: Option<(String, bool)> = None;
                    let mut toggle_main_preview = false;
                    let mut switch_layouts: Vec<(String, String)> = Vec::new();

                    if !self.containers_cache.is_empty() {
                        ui.label(
                            RichText::new("Windows:")
                                .small()
                                .color(Color32::from_rgb(138, 150, 168)),
                        );
                        for (i, c) in self.containers_cache.iter().enumerate() {
                            let is_main = is_main_container(&self.containers_cache, i);
                            let lbl = friendly_window_label(&c.id);
                            let shown = if is_main {
                                c.visible && !self.hide_main_preview
                            } else {
                                c.visible
                            };
                            let tip = format!("Show or hide {} window (container: '{}')", lbl, c.id);
                            if ui.selectable_label(shown, lbl).on_hover_text(tip).clicked() {
                                if is_main {
                                    toggle_main_preview = true;
                                } else {
                                    toggle_container = Some((c.id.clone(), !c.visible));
                                }
                            }
                        }
                    }

                    // Single smart Shade toggle across all currently visible shade-capable windows
                    let shadeable: Vec<(&InspectContainer, &str, &str)> = self
                        .containers_cache
                        .iter()
                        .enumerate()
                        .filter(|(i, c)| {
                            let is_main = is_main_container(&self.containers_cache, *i);
                            c.visible && !(is_main && self.hide_main_preview)
                        })
                        .filter_map(|(_, c)| {
                            find_shade_pair(&c.layouts).map(|(norm, shade)| (c, norm, shade))
                        })
                        .collect();
                    if !shadeable.is_empty() {
                        if !self.containers_cache.is_empty() {
                            ui.separator();
                        }
                        let all_shaded = shadeable.iter().all(|(c, _, shade)| {
                            c.active_layout
                                .as_deref()
                                .is_some_and(|l| l.eq_ignore_ascii_case(shade))
                        });
                        if ui
                            .selectable_label(all_shaded, "Shade")
                            .on_hover_text(
                                "Toggle Windowshade layout on all visible windows (use each preview window's header to switch a single window)",
                            )
                            .clicked()
                        {
                            for (c, norm, shade) in &shadeable {
                                let target = if all_shaded { *norm } else { *shade };
                                switch_layouts.push((c.id.clone(), target.to_string()));
                            }
                        }
                    }

                    if toggle_main_preview {
                        self.hide_main_preview = !self.hide_main_preview;
                        if !self.hide_main_preview {
                            if let Some(rt) = self.runtime.as_mut() {
                                rt.open_window("main");
                            }
                        }
                    }
                    if let (Some((cid, open)), Some(rt)) = (toggle_container, self.runtime.as_mut()) {
                        if open {
                            rt.open_window(&cid);
                        } else {
                            rt.close_window(&cid);
                        }
                        self.windows.clear();
                    }
                    if !switch_layouts.is_empty() {
                        if let Some(rt) = self.runtime.as_mut() {
                            for (cid, lid) in switch_layouts {
                                if let Some(wid) = rt.window_of(&cid) {
                                    rt.set_window_layout(wid, &lid);
                                }
                            }
                            self.windows.clear();
                        }
                    }

                    // Color themes switcher + Theme Editor toggle (Modern .wal skins only)
                    if !self.project.is_classic() {
                        if let Some(rt) = self.runtime.as_mut() {
                            let themes = rt.color_themes();
                            ui.separator();
                            if !themes.is_empty() {
                                let active = rt.color_theme().unwrap_or("Default").to_string();
                                let mut chosen = None;
                                egui::ComboBox::from_id_salt("theme_combo")
                                    .selected_text(format!("Theme: {active}"))
                                    .width(135.0)
                                    .show_ui(ui, |ui| {
                                        for t in &themes {
                                            if ui.selectable_label(t == &active, t).clicked() {
                                                chosen = Some(t.clone());
                                            }
                                        }
                                    });
                                if let Some(name) = chosen {
                                    rt.select_color_theme(&name);
                                    self.windows.clear();
                                }
                            }
                            if ui
                                .toggle_value(&mut self.theme_editor_open, "Edit Themes")
                                .on_hover_text("Create or live-tweak <gammaset> color themes for this Modern .wal skin.")
                                .clicked()
                                && self.theme_editor_open
                            {
                                let sets = self.project.list_gamma_sets();
                                if let Some((name, groups)) = sets.first() {
                                    self.theme_edit_name = name.clone();
                                    self.theme_edit_groups = groups.clone();
                                }
                            }
                        }
                    }

                    // Right-aligned Preview / Inspector panel toggle (pinned directly above the right panel)
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let right_label = match self.mode {
                            WorkspaceMode::Inspect => "Inspector",
                            _ => "Preview",
                        };
                        let r_arrow = if self.show_right_panel { "▶" } else { "◀" };
                        ui.toggle_value(&mut self.show_right_panel, format!("{right_label} {r_arrow}"))
                            .on_hover_text(format!("Collapse or expand the right {right_label} panel"));
                    });
                });
            });

        // Dedicated bottom status bar (never collides with top toolbars)
        egui::TopBottomPanel::bottom("studio_status_bar")
            .exact_height(24.0)
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.label(
                        RichText::new(&self.status_text)
                            .small()
                            .color(Color32::from_rgb(138, 150, 168)),
                    );
                    if let Some((px, py)) = self.pointer_skin_pos {
                        ui.separator();
                        ui.monospace(
                            RichText::new(format!("Cursor: ({px}, {py})"))
                                .small()
                                .color(Color32::from_rgb(92, 224, 184)),
                        );
                    }
                    ui.separator();
                    let save_col = if self.session_dirty {
                        Color32::from_rgb(251, 191, 36)
                    } else {
                        Color32::from_rgb(92, 224, 184)
                    };
                    let save_lbl = if self.session_dirty {
                        "● Auto-saving…"
                    } else {
                        self.session_saved_label.as_str()
                    };
                    ui.label(RichText::new(save_lbl).small().color(save_col))
                        .on_hover_text("Your entire skin workspace (XML, MAKI, sprites, cursors) auto-saves locally across reloads and crashes.");
                    if ui
                        .small_button("Reset Session")
                        .on_hover_text("Clear locally saved session storage and reload the clean starter skin")
                        .clicked()
                    {
                        self.reset_saved_session();
                    }
                });
            });
    }

    fn ui_live_stage_header(&mut self, ui: &mut Ui, title: &str) {
        ui.horizontal_wrapped(|ui| {
            ui.strong(title);
            ui.separator();
            if ui.small_button("-").on_hover_text("Zoom preview out").clicked() {
                self.stage_zoom = (self.stage_zoom / 1.25).clamp(0.5, 16.0);
            }
            for (z, lbl) in [(1.0_f32, "1×"), (2.0_f32, "2×"), (4.0_f32, "4×"), (8.0_f32, "8×")] {
                if ui
                    .selectable_label((self.stage_zoom - z).abs() < 0.05, lbl)
                    .on_hover_text("Preview zoom (pinch or Ctrl+scroll for continuous zoom up to 16×)")
                    .clicked()
                {
                    self.stage_zoom = z;
                }
            }
            if ui.small_button("+").on_hover_text("Zoom preview in (up to 16×)").clicked() {
                self.stage_zoom = (self.stage_zoom * 1.25).clamp(0.5, 16.0);
            }
            ui.monospace(
                RichText::new(format!("{}%", (self.stage_zoom * 100.0).round() as i32))
                    .small()
                    .color(Color32::from_rgb(138, 152, 174)),
            );
            ui.separator();
            let pick_tip = match self.mode {
                WorkspaceMode::Paint => "Pick: click any control on the skin to open its sprite sheet & zone in the Pixel Painter.\nTip: Middle-click anywhere on the live skin for a quick action menu.",
                WorkspaceMode::Code => "Pick: click any control on the skin to jump straight to its XML / config definition.\nTip: Middle-click anywhere on the live skin for a quick action menu.",
                WorkspaceMode::Debug => "Pick: click any control on the skin to locate its Draw List commands.\nTip: Middle-click anywhere on the live skin for a quick action menu.",
                WorkspaceMode::Inspect => "Pick: click any control on the skin to inspect its XML, bitmaps, Classic slice, or scripts.\nTip: Middle-click anywhere on the live skin for a quick action menu.",
            };
            ui.toggle_value(&mut self.pick_mode, "Pick")
                .on_hover_text(pick_tip);
            ui.toggle_value(&mut self.show_bounds, "Bounds")
                .on_hover_text("Overlay individual widget bounding boxes on the live skin.");
        });
    }

    fn ui_live_stage(&mut self, ui: &mut Ui) {
        if let Some(err) = &self.build_error {
            egui::Frame::new()
                .fill(Color32::from_rgb(64, 18, 22))
                .stroke(Stroke::new(1.0_f32, Color32::from_rgb(200, 64, 72)))
                .inner_margin(6.0)
                .show(ui, |ui| {
                    ui.label(
                        RichText::new(err)
                            .monospace()
                            .color(Color32::from_rgb(254, 202, 202)),
                    );
                });
        }

        // Pinch-to-zoom (trackpad / touchscreen) over the Live Skin Stage
        let stage_clip = ui.clip_rect();
        if ui.rect_contains_pointer(stage_clip) {
            let z_delta = ui.input(|i| i.zoom_delta());
            if (z_delta - 1.0).abs() > 1e-4 {
                self.stage_zoom = (self.stage_zoom * z_delta).clamp(0.5, 16.0);
            }
        }

        egui::ScrollArea::both()
            .id_salt("live_stage_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                self.hovered_obj = None;
                self.pointer_skin_pos = None;

                // Order main first, then eq, then any other open windows (respecting Main preview toggle)
                let mut order: Vec<usize> = (0..self.windows.len())
                    .filter(|&i| {
                        let is_main = self
                            .containers_cache
                            .iter()
                            .position(|c| c.id.eq_ignore_ascii_case(&self.windows[i].container))
                            .is_some_and(|ci| is_main_container(&self.containers_cache, ci));
                        !(is_main && self.hide_main_preview)
                    })
                    .collect();
                order.sort_by_key(|&i| match self.windows[i].container.as_str() {
                    "main" => 0,
                    "eq" | "equalizer" => 1,
                    "pl" | "pledit" => 2,
                    _ => 3,
                });

                if order.is_empty() {
                    ui.add_space(12.0);
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("All skin windows are hidden.")
                                .small()
                                .color(Color32::from_rgb(138, 150, 168)),
                        );
                        if ui.small_button("Show Main").clicked() {
                            self.hide_main_preview = false;
                        }
                    });
                    return;
                }

                let mut pointer_actions: Vec<Box<dyn FnOnce(&mut SkinRuntime)>> = Vec::new();
                let mut stage_layout_switch: Option<(WindowId, String)> = None;
                let mut stage_close_container: Option<(String, bool)> = None;
                let mut pick_click: Option<(WindowId, i32, i32)> = None;
                let mut pick_hover: Option<(WindowId, i32, i32)> = None;
                let mut middle_press: Option<(Pos2, WindowId, String, String, i32, i32)> = None;

                let scale_f = self.density_scale as f32;
                let display_scale = self.stage_zoom;

                for idx in order {
                    let win = &self.windows[idx];
                    let effective_scale = if self.project.is_classic() {
                        1
                    } else {
                        self.density_scale
                    };
                    let container_idx = self
                        .containers_cache
                        .iter()
                        .position(|c| c.id.eq_ignore_ascii_case(&win.container));
                    let is_main = container_idx
                        .is_some_and(|ci| is_main_container(&self.containers_cache, ci));
                    let layouts: &[String] = container_idx
                        .map(|ci| self.containers_cache[ci].layouts.as_slice())
                        .unwrap_or(&[]);

                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        ui.label(
                            RichText::new(friendly_window_label(&win.container))
                                .small()
                                .strong()
                                .color(Color32::from_rgb(176, 190, 208)),
                        )
                        .on_hover_text(format!(
                            "container id=\"{}\" layout=\"{}\"",
                            win.container, win.layout
                        ));

                        if layouts.len() == 2 {
                            if let Some((norm, shade)) = find_shade_pair(layouts) {
                                let is_shaded = win.layout.eq_ignore_ascii_case(shade);
                                if ui
                                    .selectable_label(is_shaded, RichText::new("Shade").small())
                                    .on_hover_text("Toggle Windowshade layout for this window")
                                    .clicked()
                                {
                                    let next = if is_shaded { norm } else { shade };
                                    stage_layout_switch = Some((win.id, next.to_string()));
                                }
                            } else {
                                for lid in layouts {
                                    let active = win.layout.eq_ignore_ascii_case(lid);
                                    if ui
                                        .selectable_label(active, RichText::new(lid).small())
                                        .on_hover_text(format!("Switch to '{}' layout", lid))
                                        .clicked()
                                    {
                                        stage_layout_switch = Some((win.id, lid.clone()));
                                    }
                                }
                            }
                        } else if layouts.len() > 2 {
                            for lid in layouts {
                                let active = win.layout.eq_ignore_ascii_case(lid);
                                if ui
                                    .selectable_label(active, RichText::new(lid).small())
                                    .on_hover_text(format!("Switch to '{}' layout", lid))
                                    .clicked()
                                {
                                    stage_layout_switch = Some((win.id, lid.clone()));
                                }
                            }
                        }

                        let meta = if self.project.is_classic() {
                            format!(
                                "{}×{} · {}%",
                                win.rect.width,
                                win.rect.height,
                                (display_scale * 100.0).round() as i32
                            )
                        } else {
                            format!(
                                "{}×{} @ {}× · {}%",
                                win.rect.width,
                                win.rect.height,
                                effective_scale,
                                (display_scale * 100.0).round() as i32
                            )
                        };
                        ui.label(
                            RichText::new(meta)
                                .small()
                                .monospace()
                                .color(Color32::from_rgb(112, 126, 144)),
                        );

                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new("×")
                                        .small()
                                        .color(Color32::from_rgb(138, 150, 168)),
                                )
                                .frame(false),
                            )
                            .on_hover_text(format!(
                                "Hide {} window",
                                friendly_window_label(&win.container)
                            ))
                            .clicked()
                        {
                            stage_close_container = Some((win.container.clone(), is_main));
                        }
                    });

                    let size = Vec2::new(
                        (win.rect.width as f32 * display_scale).round(),
                        (win.rect.height as f32 * display_scale).round(),
                    );
                    let (raw_rect, resp) = ui.allocate_exact_size(size, Sense::click_and_drag());
                    let rect = Rect::from_min_size(
                        Pos2::new(raw_rect.min.x.round(), raw_rect.min.y.round()),
                        size,
                    );
                    let painter = ui.painter_at(rect);

                    // Draw crisp skin window texture
                    painter.image(
                        win.texture.id(),
                        rect,
                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                        Color32::WHITE,
                    );

                    // Optional debug bounds overlay
                    if self.show_bounds {
                        if let Some(tree) = self.tree_cache.get(&win.id) {
                            draw_bounds_overlay(&painter, rect.min, tree, display_scale);
                        }
                    }

                    // Chrome-DevTools-style hover highlight + floating label pill while Pick Element is active
                    if self.pick_mode {
                        if let Some((h_wid, h_oid, h_rect)) = self.hovered_obj {
                            if h_wid == win.id {
                                let hr = Rect::from_min_size(
                                    rect.min
                                        + Vec2::new(
                                            h_rect.left as f32 * display_scale,
                                            h_rect.top as f32 * display_scale,
                                        ),
                                    Vec2::new(
                                        h_rect.width as f32 * display_scale,
                                        h_rect.height as f32 * display_scale,
                                    ),
                                );
                                painter.rect_filled(
                                    hr,
                                    0.0,
                                    Color32::from_rgba_unmultiplied(56, 189, 248, 34),
                                );
                                painter.rect_stroke(
                                    hr,
                                    0.0,
                                    Stroke::new(1.5_f32, Color32::from_rgb(56, 189, 248)),
                                    egui::StrokeKind::Outside,
                                );
                                if let Some(n) = self.inspect_node_any(h_wid, h_oid) {
                                    let lbl = if n.id.is_empty() {
                                        format!("<{}> {}×{}", n.tag, h_rect.width, h_rect.height)
                                    } else {
                                        format!(
                                            "<{}> #{} ({}×{})",
                                            n.tag, n.id, h_rect.width, h_rect.height
                                        )
                                    };
                                    let galley = painter.layout_no_wrap(
                                        lbl,
                                        egui::FontId::monospace(10.0),
                                        Color32::from_rgb(224, 242, 254),
                                    );
                                    let lpos = Pos2::new(
                                        hr.left()
                                            .min(rect.right() - galley.size().x - 8.0)
                                            .max(rect.left()),
                                        (hr.top() - 16.0).max(rect.top()),
                                    );
                                    let pill = Rect::from_min_size(
                                        lpos,
                                        galley.size() + Vec2::new(8.0, 3.0),
                                    );
                                    painter.rect_filled(
                                        pill,
                                        2.0,
                                        Color32::from_rgba_unmultiplied(15, 23, 42, 230),
                                    );
                                    painter.galley(
                                        lpos + Vec2::new(4.0, 1.5),
                                        galley,
                                        Color32::WHITE,
                                    );
                                }
                            }
                        }
                    }

                    // Highlight selected element (works for both Modern XML widgets & Classic sub-elements)
                    if let Some((sel_wid, sel_oid)) = self.selected_obj {
                        if sel_wid == win.id {
                            if let Some(node) = self.inspect_node_any(sel_wid, sel_oid) {
                                let r = Rect::from_min_size(
                                    rect.min
                                        + Vec2::new(
                                            node.rect.left as f32 * display_scale,
                                            node.rect.top as f32 * display_scale,
                                        ),
                                    Vec2::new(
                                        node.rect.width as f32 * display_scale,
                                        node.rect.height as f32 * display_scale,
                                    ),
                                );
                                painter.rect_stroke(
                                    r,
                                    0.0,
                                    Stroke::new(2.0_f32, Color32::from_rgb(45, 212, 191)),
                                    egui::StrokeKind::Outside,
                                );
                            }
                        }
                    }

                    // Highlight selected draw command rect (from Debug -> Draw List)
                    if let Some((d_wid, _, Some(d_rect))) = self.selected_draw_cmd {
                        if d_wid == win.id
                            && self.mode == WorkspaceMode::Debug
                            && self.debug_tab == DebugTab::DrawList
                        {
                            let r = Rect::from_min_size(
                                rect.min
                                    + Vec2::new(
                                        d_rect.left as f32 * display_scale,
                                        d_rect.top as f32 * display_scale,
                                    ),
                                Vec2::new(
                                    d_rect.width as f32 * display_scale,
                                    d_rect.height as f32 * display_scale,
                                ),
                            );
                            painter.rect_filled(
                                r,
                                0.0,
                                Color32::from_rgba_unmultiplied(251, 191, 36, 40),
                            );
                            painter.rect_stroke(
                                r,
                                0.0,
                                Stroke::new(2.0_f32, Color32::from_rgb(251, 191, 36)),
                                egui::StrokeKind::Outside,
                            );
                        }
                    }

                    // Pointer handling (either Pick Element mode OR interactive skin control!)
                    if let Some(pos) = resp.hover_pos().or_else(|| resp.interact_pointer_pos()) {
                        let lx = ((pos.x - rect.left()) / display_scale).round() as i32;
                        let ly = ((pos.y - rect.top()) / display_scale).round() as i32;
                        self.pointer_skin_pos = Some((lx, ly));

                        let vx = win.rect.left + lx;
                        let vy = win.rect.top + ly;

                        // Middle-press anywhere on a skin window opens a quick context menu
                        // (additional entry point alongside Pick / Inspect buttons)
                        if resp.hovered()
                            && ui.input(|i| i.pointer.button_pressed(egui::PointerButton::Middle))
                        {
                            middle_press = Some((
                                pos,
                                win.id,
                                win.container.clone(),
                                win.layout.clone(),
                                lx,
                                ly,
                            ));
                        } else if self.pick_mode {
                            pick_hover = Some((win.id, lx, ly));
                            if resp.clicked() {
                                pick_click = Some((win.id, lx, ly));
                            }
                        } else {
                            let is_down = ui.input(|i| i.pointer.primary_pressed());
                            let is_up = ui.input(|i| i.pointer.primary_released());
                            let is_held = ui.input(|i| i.pointer.primary_down());
                            let is_dbl = resp.double_clicked();

                            if is_down && resp.hovered() {
                                if self.mode == WorkspaceMode::Debug
                                    && self.debug_tab == DebugTab::DrawList
                                {
                                    pick_click = Some((win.id, lx, ly));
                                }
                                self.pointer_seq = self.pointer_seq.wrapping_add(1);
                                let seq = self.pointer_seq;
                                pointer_actions.push(Box::new(move |rt| {
                                    rt.pointer_down(vx, vy, seq);
                                }));
                            } else if is_held && resp.dragged() {
                                pointer_actions.push(Box::new(move |rt| {
                                    rt.pointer_move(vx, vy);
                                }));
                            } else if is_up && (resp.hovered() || resp.drag_stopped()) {
                                pointer_actions.push(Box::new(move |rt| {
                                    rt.pointer_up(vx, vy);
                                }));
                            } else if resp.hovered() {
                                pointer_actions.push(Box::new(move |rt| {
                                    rt.pointer_hover(vx, vy);
                                }));
                            }
                            if is_dbl {
                                self.pointer_seq = self.pointer_seq.wrapping_add(1);
                                let seq = self.pointer_seq;
                                pointer_actions.push(Box::new(move |rt| {
                                    rt.double_tap(vx, vy, seq);
                                }));
                            }
                        }
                    }
                    let _ = scale_f;
                    ui.add_space(10.0);
                }

                if let Some(rt) = self.runtime.as_mut() {
                    for act in pointer_actions {
                        act(rt);
                    }
                    if let Some((wid, lid)) = stage_layout_switch {
                        rt.set_window_layout(wid, &lid);
                        self.windows.clear();
                    }
                    if let Some((cid, is_main)) = stage_close_container {
                        if is_main {
                            self.hide_main_preview = true;
                        } else {
                            rt.close_window(&cid);
                            self.windows.clear();
                        }
                    }
                }
                if let Some((wid, lx, ly)) = pick_hover {
                    let hit = self.hit_any(wid, lx, ly);
                    if let Some(oid) = hit {
                        if let Some(n) = self.inspect_node_any(wid, oid) {
                            self.hovered_obj = Some((wid, oid, n.rect));
                        }
                    }
                }
                if let Some((wid, lx, ly)) = pick_click {
                    let hit_oid = self.hit_any(wid, lx, ly);
                    if let Some(oid) = hit_oid {
                        self.selected_obj = Some((wid, oid));
                    }
                    let real_oid = hit_oid.filter(|&o| o < CLASSIC_PART_BASE);
                    if let Some((cmd_idx, cmd_rect)) =
                        self.locate_draw_cmd_for_object(wid, real_oid, Some((lx, ly)))
                    {
                        self.selected_draw_cmd = Some((wid, cmd_idx, cmd_rect));
                        self.scroll_to_draw_cmd = Some((wid, cmd_idx));
                    }

                    // Context-aware Pick action:
                    // - Paint mode: immediately open the picked element's sprite sheet & zone in the Pixel Painter
                    // - Code mode: jump straight to its XML <tag id="..."> or Classic .txt config
                    if self.pick_mode {
                        if let Some(oid) = hit_oid {
                            if let Some(node) = self.inspect_node_any(wid, oid) {
                                match self.mode {
                                    WorkspaceMode::Paint => {
                                        self.open_picked_node_in_paint(&node);
                                    }
                                    WorkspaceMode::Code => {
                                        self.open_picked_node_in_code(&node);
                                    }
                                    _ => {}
                                }
                            }
                        }
                        if self.mode != WorkspaceMode::Debug || self.debug_tab != DebugTab::DrawList
                        {
                            self.pick_mode = false;
                        }
                    }
                }
                if let Some((pos, wid, container, layout, lx, ly)) = middle_press {
                    let hit_oid = self.hit_any(wid, lx, ly);
                    if let Some(oid) = hit_oid {
                        self.selected_obj = Some((wid, oid));
                    }
                    self.stage_context_menu = Some(StageContextMenu {
                        pos,
                        window_id: wid,
                        container,
                        layout,
                        lx,
                        ly,
                        hit_oid,
                        just_opened: true,
                    });
                }
            });
    }

    fn ui_stage_context_menu(&mut self, ctx: &egui::Context) {
        let Some(menu) = self.stage_context_menu.clone() else {
            return;
        };

        let hit_node = menu
            .hit_oid
            .and_then(|oid| self.inspect_node_any(menu.window_id, oid));
        let paint_target = hit_node
            .as_ref()
            .and_then(|n| self.picked_node_paint_target(n));
        let code_target = hit_node
            .as_ref()
            .and_then(|n| self.picked_node_code_target(n));
        let doc_target = hit_node
            .as_ref()
            .and_then(|n| self.picked_node_doc_target(n));

        let container_idx = self
            .containers_cache
            .iter()
            .position(|c| c.id.eq_ignore_ascii_case(&menu.container));
        let is_main = container_idx.is_some_and(|ci| is_main_container(&self.containers_cache, ci));
        let layouts: Vec<String> = container_idx
            .map(|ci| self.containers_cache[ci].layouts.clone())
            .unwrap_or_default();

        #[allow(unused_mut)]
        let mut popup_pos = menu.pos + Vec2::new(4.0, 4.0);
        #[cfg(target_arch = "wasm32")]
        if self.mode == WorkspaceMode::Code {
            if let Some(cm_rect) = self.cm_frame_rect {
                // Keep the menu clear of the DOM CodeMirror overlay so neither covers the other
                if popup_pos.x < cm_rect.right() + 4.0 {
                    popup_pos.x = cm_rect.right() + 4.0;
                }
            }
        }

        let mut close_menu = false;
        let frame = egui::Frame::popup(&ctx.style())
            .fill(Color32::from_rgb(24, 29, 38))
            .stroke(Stroke::new(1.0_f32, Color32::from_rgb(56, 68, 86)))
            .inner_margin(egui::Margin::same(6));

        let area_resp = egui::Area::new(egui::Id::new("stage_context_menu"))
            .order(egui::Order::Foreground)
            .fixed_pos(popup_pos)
            .constrain(true)
            .show(ctx, |ui| {
                frame.show(ui, |ui| {
                    ui.set_min_width(215.0);
                    ui.with_layout(egui::Layout::top_down_justified(egui::Align::LEFT), |ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;

                        // Target summary header
                        let win_lbl = friendly_window_label(&menu.container);
                        if let Some(node) = &hit_node {
                            let title = if node.id.is_empty() {
                                format!("<{}>", node.tag)
                            } else {
                                format!("<{}> #{}", node.tag, node.id)
                            };
                            ui.label(
                                RichText::new(title)
                                    .monospace()
                                    .strong()
                                    .small()
                                    .color(Color32::from_rgb(92, 224, 184)),
                            );
                            ui.label(
                                RichText::new(format!(
                                    "{win_lbl} · ({}, {}) · {}×{}",
                                    menu.lx, menu.ly, node.rect.width, node.rect.height
                                ))
                                .small()
                                .monospace()
                                .color(Color32::from_rgb(122, 136, 154)),
                            );
                        } else {
                            ui.label(
                                RichText::new(format!(
                                    "{win_lbl} / {} · ({}, {})",
                                    menu.layout, menu.lx, menu.ly
                                ))
                                .small()
                                .strong()
                                .color(Color32::from_rgb(164, 178, 198)),
                            );
                        }

                        ui.separator();

                        if let Some(oid) = menu.hit_oid {
                            if ui.selectable_label(false, "🔍 Inspect Element").clicked() {
                                self.selected_obj = Some((menu.window_id, oid));
                                self.mode = WorkspaceMode::Inspect;
                                self.show_right_panel = true;
                                close_menu = true;
                            }
                        }

                        if let (Some(node), Some(sheet)) = (&hit_node, &paint_target) {
                            if ui
                                .selectable_label(false, format!("🎨 Edit Sprite ({sheet})"))
                                .clicked()
                            {
                                self.open_picked_node_in_paint(node);
                                close_menu = true;
                            }
                        }

                        if let (Some(node), Some(code_lbl)) = (&hit_node, &code_target) {
                            if ui
                                .selectable_label(false, format!("</> Jump to Code ({code_lbl})"))
                                .clicked()
                            {
                                self.open_picked_node_in_code(node);
                                close_menu = true;
                            }
                        }

                        if ui
                            .selectable_label(false, "🐞 Locate in Draw List")
                            .clicked()
                        {
                            let real_oid = menu.hit_oid.filter(|&o| o < CLASSIC_PART_BASE);
                            if let Some((cmd_idx, cmd_rect)) = self.locate_draw_cmd_for_object(
                                menu.window_id,
                                real_oid,
                                Some((menu.lx, menu.ly)),
                            ) {
                                self.selected_draw_cmd = Some((menu.window_id, cmd_idx, cmd_rect));
                                self.scroll_to_draw_cmd = Some((menu.window_id, cmd_idx));
                            }
                            self.mode = WorkspaceMode::Debug;
                            self.debug_tab = DebugTab::DrawList;
                            close_menu = true;
                        }

                        if let Some(doc) = doc_target {
                            if ui.selectable_label(false, "? Reference Docs").clicked() {
                                self.docs_modal = Some(doc);
                                close_menu = true;
                            }
                        }

                        ui.separator();

                        // Window layout quick-switch
                        if layouts.len() == 2 {
                            if let Some((norm, shade)) = find_shade_pair(&layouts) {
                                let is_shaded = menu.layout.eq_ignore_ascii_case(shade);
                                let next = if is_shaded { norm } else { shade };
                                let lbl = if is_shaded {
                                    format!("Restore {win_lbl} (Normal)")
                                } else {
                                    format!("Shade {win_lbl}")
                                };
                                if ui.selectable_label(false, lbl).clicked() {
                                    if let Some(rt) = self.runtime.as_mut() {
                                        rt.set_window_layout(menu.window_id, next);
                                        self.windows.clear();
                                    }
                                    close_menu = true;
                                }
                            } else {
                                for lid in &layouts {
                                    let active = menu.layout.eq_ignore_ascii_case(lid);
                                    if ui
                                        .selectable_label(active, format!("Layout: {lid}"))
                                        .clicked()
                                    {
                                        if let Some(rt) = self.runtime.as_mut() {
                                            rt.set_window_layout(menu.window_id, lid);
                                            self.windows.clear();
                                        }
                                        close_menu = true;
                                    }
                                }
                            }
                        } else if layouts.len() > 2 {
                            for lid in &layouts {
                                let active = menu.layout.eq_ignore_ascii_case(lid);
                                if ui
                                    .selectable_label(active, format!("Layout: {lid}"))
                                    .clicked()
                                {
                                    if let Some(rt) = self.runtime.as_mut() {
                                        rt.set_window_layout(menu.window_id, lid);
                                        self.windows.clear();
                                    }
                                    close_menu = true;
                                }
                            }
                        }

                        let pick_lbl = if self.pick_mode {
                            "Pick Mode: On"
                        } else {
                            "Pick Mode: Off"
                        };
                        if ui.selectable_label(self.pick_mode, pick_lbl).clicked() {
                            self.pick_mode = !self.pick_mode;
                            close_menu = true;
                        }

                        let bounds_lbl = if self.show_bounds {
                            "Bounds Overlay: On"
                        } else {
                            "Bounds Overlay: Off"
                        };
                        if ui.selectable_label(self.show_bounds, bounds_lbl).clicked() {
                            self.show_bounds = !self.show_bounds;
                            close_menu = true;
                        }

                        if ui
                            .selectable_label(false, format!("Hide {win_lbl} Window"))
                            .clicked()
                        {
                            if is_main {
                                self.hide_main_preview = true;
                            } else if let Some(rt) = self.runtime.as_mut() {
                                rt.close_window(&menu.container);
                                self.windows.clear();
                            }
                            close_menu = true;
                        }
                    });
                });
            });

        if close_menu || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.stage_context_menu = None;
        } else if menu.just_opened {
            if let Some(m) = self.stage_context_menu.as_mut() {
                m.just_opened = false;
            }
        } else if ctx.input(|i| i.pointer.any_pressed()) && !area_resp.response.hovered() {
            self.stage_context_menu = None;
        }
    }

    // -----------------------------------------------------------------------
    // Mode 1: INSPECT (Element Tree + Live Stage + Connection & Property Inspector)

    fn ui_inspect_mode(&mut self, ctx: &egui::Context) {
        // Left: Element Hierarchy Tree (collapsible)
        if self.show_left_panel {
            egui::SidePanel::left("inspect_tree_panel")
                .resizable(true)
                .default_width(250.0)
                .min_width(180.0)
                .show(ctx, |ui| {
                    ui.strong("Element Hierarchy");
                    ui.add(
                        egui::TextEdit::singleline(&mut self.tree_filter)
                            .hint_text("Filter by id, tag, or class...")
                            .desired_width(f32::INFINITY),
                    );
                    ui.separator();
                    let filter = self.tree_filter.to_ascii_lowercase();
                    let mut picked = self.selected_obj;
                    egui::ScrollArea::both()
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            let wins: Vec<(WindowId, String)> = self
                                .windows
                                .iter()
                                .map(|w| (w.id, w.container.clone()))
                                .collect();
                            for (wid, container) in wins {
                                if let Some(root) = self.tree_cache.get(&wid).cloned() {
                                    draw_tree_node(
                                        ui,
                                        wid,
                                        Some(&container),
                                        &root,
                                        &filter,
                                        &mut picked,
                                    );
                                }
                            }
                        });
                    self.selected_obj = picked;
                });
        }

        // Right: Live Property & Connections Inspector (collapsible)
        if self.show_right_panel {
            egui::SidePanel::right("inspect_props_panel")
                .resizable(true)
                .default_width(320.0)
                .min_width(240.0)
                .show(ctx, |ui| {
                    self.ui_element_inspector(ui);
                });
        }

        // Center: Spacious Live Skin Stage with unified header (Zoom, Pick, Bounds)
        egui::CentralPanel::default().show(ctx, |ui| {
            self.ui_live_stage_header(ui, "Live Skin Stage");
            ui.separator();
            self.ui_live_stage(ui);
        });
    }

    fn ui_element_inspector(&mut self, ui: &mut Ui) {
        ui.strong("Element Inspector & Connections");
        ui.separator();

        let Some((sel_wid, oid)) = self.selected_obj else {
            ui.label("Click 🎯 Pick Element and click any part of the skin — or choose a node in the Element Tree — to inspect how its XML, bitmaps, sprite sheets, and MAKI scripts connect.");
            return;
        };

        let is_classic_part = oid >= CLASSIC_PART_BASE;
        let node = self.inspect_node_any(sel_wid, oid);
        let Some(node) = node else {
            ui.label("Selected object no longer exists.");
            return;
        };

        let mut jump_xml: Option<String> = None;
        let mut jump_code_file: Option<String> = None;
        let mut jump_paint: Option<String> = None;
        let mut jump_script: Option<usize> = None;
        let mut set_param_req: Option<(String, String)> = None;

        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                // Identity header
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("<{}>", node.tag))
                            .monospace()
                            .strong()
                            .color(Color32::from_rgb(92, 224, 184)),
                    );
                    ui.label(
                        RichText::new(&node.class_name)
                            .small()
                            .color(Color32::from_rgb(147, 197, 253)),
                    );
                    if ui
                        .small_button("? Info")
                        .on_hover_text("Open detailed reference for this element")
                        .clicked()
                    {
                        if is_classic_part {
                            if let Some((_, sheet)) = node.attrs.iter().find(|(k, _)| k == "sheet")
                            {
                                self.docs_modal = Some(DocTarget::ClassicSheet {
                                    file: sheet.clone(),
                                    zone_id: Some(node.id.clone()),
                                });
                            }
                        } else {
                            self.docs_modal = Some(DocTarget::ModernElement {
                                tag: node.tag.clone(),
                            });
                        }
                    }
                });
                ui.horizontal(|ui| {
                    ui.monospace(format!("id=\"{}\"", node.id));
                    if !is_classic_part
                        && !node.id.is_empty()
                        && ui.small_button("Find in XML >").clicked()
                    {
                        jump_xml = Some(node.id.clone());
                    }
                    if ui
                        .small_button("Draw List >")
                        .on_hover_text("Jump to this element's draw commands in Debug -> Draw List")
                        .clicked()
                    {
                        let pt = if is_classic_part {
                            Some((
                                node.rect.left + node.rect.width / 2,
                                node.rect.top + node.rect.height / 2,
                            ))
                        } else {
                            None
                        };
                        let real_oid = (!is_classic_part).then_some(oid);
                        if let Some((cmd_idx, cmd_rect)) =
                            self.locate_draw_cmd_for_object(sel_wid, real_oid, pt)
                        {
                            self.selected_draw_cmd = Some((sel_wid, cmd_idx, cmd_rect));
                            self.scroll_to_draw_cmd = Some((sel_wid, cmd_idx));
                        }
                        self.mode = WorkspaceMode::Debug;
                        self.debug_tab = DebugTab::DrawList;
                    }
                });

                if is_classic_part {
                    let sheet = node
                        .attrs
                        .iter()
                        .find(|(k, _)| k == "sheet")
                        .map(|(_, v)| v.as_str())
                        .unwrap_or("");
                    let src = node
                        .attrs
                        .iter()
                        .find(|(k, _)| k == "src")
                        .map(|(_, v)| v.as_str())
                        .unwrap_or("");
                    let note = node
                        .attrs
                        .iter()
                        .find(|(k, _)| k == "note")
                        .map(|(_, v)| v.as_str())
                        .unwrap_or("");
                    ui.add_space(6.0);
                    ui.group(|ui| {
                        ui.strong("Classic Window Geometry");
                        ui.monospace(format!(
                            "rect: ({}, {})  size: {}×{} px",
                            node.rect.left, node.rect.top, node.rect.width, node.rect.height
                        ));
                        if !note.is_empty() {
                            ui.label(
                                RichText::new(note)
                                    .small()
                                    .color(Color32::from_rgb(180, 192, 208)),
                            );
                        }
                    });
                    ui.add_space(6.0);
                    ui.group(|ui| {
                        ui.strong("Source Asset & Slice");
                        ui.horizontal_wrapped(|ui| {
                            ui.monospace(
                                RichText::new(sheet).color(Color32::from_rgb(92, 224, 184)),
                            );
                            if let Some(actual) = self
                                .project
                                .files
                                .keys()
                                .find(|k| k.eq_ignore_ascii_case(sheet))
                                .cloned()
                            {
                                if is_image_path(&actual) {
                                    if ui.small_button("Paint >").clicked() {
                                        jump_paint = Some(actual);
                                    }
                                } else if is_text_path(&actual)
                                    && ui.small_button("Edit >").clicked()
                                {
                                    jump_code_file = Some(actual);
                                }
                            } else {
                                ui.label(
                                    RichText::new("(base fallback)")
                                        .small()
                                        .color(Color32::from_rgb(138, 150, 168)),
                                );
                            }
                        });
                        if !src.is_empty() {
                            ui.monospace(
                                RichText::new(format!("slice: {src}"))
                                    .small()
                                    .color(Color32::from_rgb(252, 211, 77)),
                            );
                        }
                    });
                    return;
                }

                ui.add_space(6.0);
                ui.group(|ui| {
                    ui.strong("Live Geometry & State");
                    ui.monospace(format!(
                        "rect: ({}, {})  size: {}×{} px",
                        node.rect.left, node.rect.top, node.rect.width, node.rect.height
                    ));
                    let mut vis = node.visible;
                    if ui.checkbox(&mut vis, "Visible").changed() {
                        set_param_req =
                            Some(("visible".into(), if vis { "1" } else { "0" }.into()));
                    }
                    let mut alpha = node.alpha;
                    if ui
                        .add(egui::Slider::new(&mut alpha, 0..=255).text("Alpha"))
                        .changed()
                    {
                        set_param_req = Some(("alpha".into(), alpha.to_string()));
                    }
                });

                // Connected Bitmaps (with @2x / 1x status + Edit in Paint!)
                let bitmaps = self
                    .runtime
                    .as_ref()
                    .map_or_else(Vec::new, |rt| rt.inspect_bitmaps());
                let mut linked_bmp_ids: Vec<(String, String)> = Vec::new();
                for (k, v) in &node.attrs {
                    if matches!(
                        k.as_str(),
                        "image"
                            | "hoverimage"
                            | "downimage"
                            | "activeimage"
                            | "thumb"
                            | "hoverthumb"
                            | "downthumb"
                            | "topleft"
                            | "top"
                            | "topright"
                            | "left"
                            | "middle"
                            | "right"
                            | "bottomleft"
                            | "bottom"
                            | "bottomright"
                            | "background"
                    ) {
                        linked_bmp_ids.push((k.clone(), v.clone()));
                    }
                }
                if !linked_bmp_ids.is_empty() {
                    ui.add_space(6.0);
                    ui.group(|ui| {
                        ui.strong("Connected Bitmaps");
                        for (attr, bmp_id) in &linked_bmp_ids {
                            let bdef = bitmaps.iter().find(|b| b.id.eq_ignore_ascii_case(bmp_id));
                            ui.horizontal_wrapped(|ui| {
                                ui.monospace(format!("{attr}=\"{bmp_id}\""));
                                if let Some(b) = bdef {
                                    let badge = if b.file_2x.is_some() {
                                        "@2x + 1×"
                                    } else {
                                        "1× only"
                                    };
                                    ui.label(RichText::new(badge).small().color(
                                        if b.file_2x.is_some() {
                                            Color32::from_rgb(92, 224, 184)
                                        } else {
                                            Color32::from_rgb(251, 191, 36)
                                        },
                                    ));
                                    if ui.small_button("Paint >").clicked() {
                                        jump_paint = Some(b.file.to_string());
                                    }
                                }
                            });
                        }
                    });
                }

                // Classic (.wsz) sprite sheets & config quick-links when inspecting a <classicwindow>
                if node.tag == "classicwindow" {
                    let win_kind = node
                        .attrs
                        .iter()
                        .find(|(k, _)| k == "window")
                        .map(|(_, v)| v.as_str())
                        .unwrap_or("main");
                    let sheets: &[&str] = match win_kind {
                        "main" | "mainshade" => &[
                            "main.bmp",
                            "cbuttons.bmp",
                            "titlebar.bmp",
                            "posbar.bmp",
                            "volume.bmp",
                            "balance.bmp",
                            "shufrep.bmp",
                            "text.bmp",
                            "numbers.bmp",
                            "playpaus.bmp",
                            "monoster.bmp",
                        ],
                        "equalizer" | "equalizershade" => &["eqmain.bmp", "eq_ex.bmp"],
                        "playlist" | "playlistshade" => &["pledit.bmp"],
                        "gen" => &["gen.bmp", "genex.bmp"],
                        "video" => &["video.bmp"],
                        _ => &["main.bmp"],
                    };
                    ui.add_space(6.0);
                    ui.group(|ui| {
                        ui.strong(format!("Classic Sprite Sheets ({win_kind})"));
                        for &sheet in sheets {
                            let actual = self
                                .project
                                .files
                                .keys()
                                .find(|k| k.eq_ignore_ascii_case(sheet))
                                .cloned();
                            ui.horizontal(|ui| {
                                ui.monospace(sheet);
                                if let Some(p) = actual {
                                    if ui.small_button("Paint >").clicked() {
                                        jump_paint = Some(p);
                                    }
                                } else {
                                    ui.label(
                                        RichText::new("(base fallback)")
                                            .small()
                                            .color(Color32::from_rgb(138, 150, 168)),
                                    );
                                }
                            });
                        }
                        ui.separator();
                        ui.horizontal_wrapped(|ui| {
                            for cfg in ["viscolor.txt", "pledit.txt", "region.txt"] {
                                if let Some(p) = self
                                    .project
                                    .files
                                    .keys()
                                    .find(|k| k.eq_ignore_ascii_case(cfg))
                                    .cloned()
                                {
                                    if ui.small_button(format!("Edit {cfg} >")).clicked() {
                                        jump_code_file = Some(p);
                                    }
                                }
                            }
                        });
                    });
                }

                // Connected MAKI Scripts & Event Bindings
                let mut connected_scripts = Vec::new();
                for s in &self.scripts_cache {
                    let owns = s.group_obj_id == Some(oid);
                    let binds: Vec<String> = s
                        .bindings
                        .iter()
                        .filter(|b| b.bound_obj_id == Some(oid))
                        .map(|b| format!("{}.{}()", b.class_name, b.event_name))
                        .collect();
                    let refs = s.globals.iter().any(|g| g.gui_obj == Some(oid));
                    if owns || !binds.is_empty() || refs {
                        connected_scripts.push((s.script_index, s.id.clone(), owns, binds));
                    }
                }
                ui.add_space(6.0);
                ui.group(|ui| {
                    ui.strong(format!(
                        "Connected MAKI Scripts ({})",
                        connected_scripts.len()
                    ));
                    if connected_scripts.is_empty() {
                        ui.label(
                            RichText::new(
                                "No MAKI script directly binds or references this widget.",
                            )
                            .small()
                            .color(Color32::from_rgb(138, 150, 168)),
                        );
                    } else {
                        for (sidx, sid, owns, binds) in connected_scripts {
                            ui.horizontal_wrapped(|ui| {
                                ui.monospace(&sid);
                                if owns {
                                    ui.label(
                                        RichText::new("[attached here]")
                                            .small()
                                            .color(Color32::from_rgb(192, 132, 252)),
                                    );
                                }
                                if ui.small_button("Debug >").clicked() {
                                    jump_script = Some(sidx);
                                }
                            });
                            for b in binds {
                                ui.label(
                                    RichText::new(format!("  ⚡ {b}"))
                                        .monospace()
                                        .small()
                                        .color(Color32::from_rgb(251, 191, 36)),
                                );
                            }
                        }
                    }
                });

                // Live XML Attribute Editor
                ui.add_space(6.0);
                ui.group(|ui| {
                    ui.strong("XML Attributes (Live Tweak)");
                    for (k, v) in &node.attrs {
                        ui.horizontal(|ui| {
                            ui.monospace(RichText::new(k).color(Color32::from_rgb(147, 197, 253)));
                            ui.label("=");
                            ui.monospace(
                                RichText::new(format!("\"{v}\""))
                                    .color(Color32::from_rgb(252, 211, 77)),
                            );
                            if ui.small_button("Edit").clicked() {
                                self.tweak_key = k.clone();
                                self.tweak_val = v.clone();
                            }
                        });
                    }
                    ui.separator();
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.tweak_key)
                                .hint_text("attr")
                                .desired_width(80.0),
                        );
                        ui.add(
                            egui::TextEdit::singleline(&mut self.tweak_val)
                                .hint_text("value")
                                .desired_width(110.0),
                        );
                        if ui.button("Set").clicked() && !self.tweak_key.is_empty() {
                            set_param_req = Some((self.tweak_key.clone(), self.tweak_val.clone()));
                        }
                    });
                });
            });

        if let Some((k, v)) = set_param_req {
            if let Some(rt) = self.runtime.as_mut() {
                rt.inspect_set_param(oid, &k, &v);
                self.windows.clear();
            }
        }
        if let Some(file) = jump_code_file {
            self.save_active_editor();
            if let Some(bytes) = self.project.files.get(&file) {
                let txt = String::from_utf8_lossy(bytes).into_owned();
                self.editor.open(&file, txt, None);
                self.mode = WorkspaceMode::Code;
            }
        }
        if let Some(id) = jump_xml {
            self.jump_to_xml_id(&id);
        }
        if let Some(file) = jump_paint {
            self.jump_to_paint(&file);
        }
        if let Some(sidx) = jump_script {
            self.selected_script_idx = sidx;
            self.debug_tab = DebugTab::Maki;
            self.mode = WorkspaceMode::Debug;
        }
    }

    // -----------------------------------------------------------------------
    // Mode 2: CODE (Project Explorer + Search + XML/MAKI Editor + Live Stage)

    fn apply_file_rename(&mut self, old_path: &str, new_path: &str) {
        self.save_all_pending();
        let new_clean = new_path
            .trim()
            .replace('\\', "/")
            .trim_start_matches('/')
            .to_string();
        match self.project.rename_file(old_path, &new_clean) {
            Ok(()) => {
                if self.editor.active_path == old_path {
                    self.editor.active_path = new_clean.clone();
                }
                if self.painter.base_path == old_path {
                    self.painter.open_from_project(&self.project, &new_clean);
                }
                if self.active_cursor_path.as_deref() == Some(old_path) {
                    self.cursor_view
                        .open_from_project(&self.project, &new_clean);
                    self.active_cursor_path = Some(new_clean.clone());
                }
                self.rebuild_runtime();
                self.mark_session_dirty();
                self.status_text = format!("Renamed {old_path} -> {new_clean}");
            }
            Err(e) => {
                self.push_log("err", e.clone());
                self.status_text = e;
            }
        }
    }

    fn apply_file_delete(&mut self, path: &str, include_hi_dpi: bool) {
        self.save_all_pending();
        if self.project.delete_file(path, include_hi_dpi) {
            if self.editor.active_path == path {
                self.editor.reset();
                if let Some((next_p, bytes)) =
                    self.project.files.iter().find(|(k, _)| is_text_path(k))
                {
                    self.editor
                        .open(next_p, String::from_utf8_lossy(bytes).into_owned(), None);
                }
            }
            if self.painter.base_path == path {
                self.painter.reset();
                if let Some((base, _, _)) = self.project.image_asset_pairs().first() {
                    self.painter.open_from_project(&self.project, base);
                }
            }
            if self.active_cursor_path.as_deref() == Some(path) {
                self.cursor_view.reset();
                self.active_cursor_path = None;
            }
            self.rebuild_runtime();
            self.mark_session_dirty();
            self.status_text = format!("Deleted {path}");
        }
    }

    fn ui_code_mode(&mut self, ctx: &egui::Context) {
        if self.show_left_panel {
            egui::SidePanel::left("code_files_panel")
                .resizable(true)
                .default_width(245.0)
                .min_width(185.0)
                .show(ctx, |ui| {
                    ui.strong("Project Files");
                    ui.horizontal(|ui| {
                        let te = ui.add(
                            egui::TextEdit::singleline(&mut self.new_file_name)
                                .hint_text("README.txt, xml/a.xml, scripts/b.m")
                                .desired_width(165.0),
                        );
                        let enter_new = te.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                        if (ui
                            .small_button("+")
                            .on_hover_text("Create any new text, XML, MAKI, config, or sprite file in this skin")
                            .clicked()
                            || enter_new)
                            && !self.new_file_name.trim().is_empty()
                        {
                            let p = self
                                .new_file_name
                                .trim()
                                .replace('\\', "/")
                                .trim_start_matches('/')
                                .to_string();
                            let init_bytes = starter_content_for_path(&p);
                            self.project.files.entry(p.clone()).or_insert(init_bytes);
                            self.save_active_editor();
                            if is_image_path(&p) {
                                self.active_cursor_path = None;
                                self.painter.open_from_project(&self.project, &p);
                                self.mode = WorkspaceMode::Paint;
                            } else {
                                let txt = String::from_utf8_lossy(
                                    self.project.files.get(&p).map_or(&[], Vec::as_slice),
                                )
                                .into_owned();
                                self.editor.open(&p, txt, None);
                            }
                            self.new_file_name.clear();
                            self.rebuild_runtime();
                            self.mark_session_dirty();
                        }
                    });

                    ui.add(
                        egui::TextEdit::singleline(&mut self.file_search)
                            .hint_text("Search across XML/MAKI/txt...")
                            .desired_width(f32::INFINITY),
                    );
                    let mut start_rename: Option<String> = None;
                    let mut commit_rename: Option<(String, String)> = None;
                    let mut cancel_rename = false;
                    let mut delete_req: Option<(String, bool)> = None;

                    // Quiet action bar for the active file (also available via right-click on any file)
                    let active_code_file = (!self.editor.active_path.is_empty())
                        .then(|| self.editor.active_path.clone());
                    ui.horizontal(|ui| {
                        let has_active = active_code_file.is_some();
                        if ui
                            .add_enabled(has_active, egui::Button::new("Rename").small())
                            .on_hover_text("Rename the open file (or right-click any file in the list)")
                            .clicked()
                        {
                            start_rename = active_code_file.clone();
                        }
                        if ui
                            .add_enabled(has_active, egui::Button::new("Delete").small())
                            .on_hover_text("Delete the open file (or right-click any file in the list)")
                            .clicked()
                        {
                            if let Some(p) = active_code_file.clone() {
                                delete_req = Some((p, false));
                            }
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(
                                RichText::new("Right-click any row")
                                    .small()
                                    .color(Color32::from_rgb(92, 104, 124)),
                            );
                        });
                    });
                    ui.separator();

                    let mut open_req: Option<(String, Option<usize>)> = None;
                    let mut paint_req: Option<String> = None;
                    let mut cursor_req: Option<String> = None;

                    egui::ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                        if !self.file_search.trim().is_empty() {
                            let hits = self.project.search_text(self.file_search.trim());
                            ui.label(
                                RichText::new(format!("{} matches", hits.len()))
                                    .small()
                                    .color(Color32::from_rgb(92, 224, 184)),
                            );
                            for (file, line, preview) in hits {
                                if ui
                                    .selectable_label(false, format!("{file}:{line}  {preview}"))
                                    .clicked()
                                {
                                    open_req = Some((file, Some(line)));
                                }
                            }
                        } else {
                            let text_files: Vec<String> = self
                                .project
                                .files
                                .keys()
                                .filter(|p| is_text_path(p))
                                .cloned()
                                .collect();
                            let img_files: Vec<String> = self
                                .project
                                .files
                                .keys()
                                .filter(|p| is_image_path(p))
                                .cloned()
                                .collect();
                            let cur_files = self.project.cursor_files();

                            ui.label(
                                RichText::new(format!("CODE & TEXT ({})", text_files.len()))
                                    .small()
                                    .strong()
                                    .color(Color32::from_rgb(122, 136, 154)),
                            );
                            for path in text_files {
                                let is_renaming = self
                                    .renaming_file
                                    .as_ref()
                                    .is_some_and(|(old, _)| old == &path);
                                if is_renaming {
                                    if let Some((old, draft)) = self.renaming_file.as_mut() {
                                        let old_c = old.clone();
                                        ui.horizontal(|ui| {
                                            let r = ui.add(
                                                egui::TextEdit::singleline(draft)
                                                    .desired_width(140.0),
                                            );
                                            if ui.small_button("OK").on_hover_text("Confirm rename").clicked()
                                                || (r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)))
                                            {
                                                commit_rename = Some((old_c, draft.clone()));
                                            }
                                            if ui.small_button("×").on_hover_text("Cancel rename").clicked() {
                                                cancel_rename = true;
                                            }
                                        });
                                    }
                                    continue;
                                }
                                let active = path == self.editor.active_path;
                                let resp = ui
                                    .selectable_label(active, &path)
                                    .on_hover_text("Click to edit · Right-click to rename or delete");
                                if resp.clicked() {
                                    open_req = Some((path.clone(), None));
                                }
                                resp.context_menu(|ui| {
                                    if ui.button("Rename…").clicked() {
                                        start_rename = Some(path.clone());
                                        ui.close_menu();
                                    }
                                    if ui.button("Delete").clicked() {
                                        delete_req = Some((path.clone(), false));
                                        ui.close_menu();
                                    }
                                });
                            }

                            if !img_files.is_empty() {
                                ui.add_space(8.0);
                                egui::CollapsingHeader::new(
                                    RichText::new(format!("SPRITES ({})", img_files.len()))
                                        .small()
                                        .strong()
                                        .color(Color32::from_rgb(122, 136, 154)),
                                )
                                .default_open(false)
                                .show(ui, |ui| {
                                    for path in img_files {
                                        let resp = ui
                                            .selectable_label(false, &path)
                                            .on_hover_text("Click to paint · Right-click to rename or delete");
                                        if resp.clicked() {
                                            paint_req = Some(path.clone());
                                        }
                                        resp.context_menu(|ui| {
                                            if ui.button("Rename…").clicked() {
                                                start_rename = Some(path.clone());
                                                ui.close_menu();
                                            }
                                            if ui.button("Delete").clicked() {
                                                delete_req = Some((path.clone(), false));
                                                ui.close_menu();
                                            }
                                        });
                                    }
                                });
                            }

                            if !cur_files.is_empty() {
                                ui.add_space(8.0);
                                egui::CollapsingHeader::new(
                                    RichText::new(format!("CURSORS ({})", cur_files.len()))
                                        .small()
                                        .strong()
                                        .color(Color32::from_rgb(122, 136, 154)),
                                )
                                .default_open(true)
                                .show(ui, |ui| {
                                    for path in cur_files {
                                        let resp = ui
                                            .selectable_label(false, &path)
                                            .on_hover_text("Click to preview cursor · Right-click to rename or delete");
                                        if resp.clicked() {
                                            cursor_req = Some(path.clone());
                                        }
                                        resp.context_menu(|ui| {
                                            if ui.button("Rename…").clicked() {
                                                start_rename = Some(path.clone());
                                                ui.close_menu();
                                            }
                                            if ui.button("Delete").clicked() {
                                                delete_req = Some((path.clone(), false));
                                                ui.close_menu();
                                            }
                                        });
                                    }
                                });
                            }
                        }
                    });

                    if cancel_rename {
                        self.renaming_file = None;
                    }
                    if let Some(old) = start_rename {
                        self.renaming_file = Some((old.clone(), old));
                    }
                    if let Some((old, new)) = commit_rename {
                        self.renaming_file = None;
                        self.apply_file_rename(&old, &new);
                    }
                    if let Some((path, inc_hi)) = delete_req {
                        self.apply_file_delete(&path, inc_hi);
                    }
                    if let Some((file, line)) = open_req {
                        self.save_active_editor();
                        if let Some(bytes) = self.project.files.get(&file) {
                            let txt = String::from_utf8_lossy(bytes).into_owned();
                            self.editor.open(&file, txt, line);
                            self.mark_session_dirty();
                        }
                    }
                    if let Some(img) = paint_req {
                        self.active_cursor_path = None;
                        self.jump_to_paint(&img);
                    }
                    if let Some(cur) = cursor_req {
                        self.cursor_view.open_from_project(&self.project, &cur);
                        self.active_cursor_path = Some(cur);
                        self.mode = WorkspaceMode::Paint;
                    }
                });
        }

        if self.show_right_panel {
            egui::SidePanel::right("code_stage_panel")
                .resizable(true)
                .default_width(370.0)
                .min_width(260.0)
                .show(ctx, |ui| {
                    self.ui_live_stage_header(ui, "Live Preview");
                    ui.separator();
                    self.ui_live_stage(ui);
                });
        }

        self.refresh_project_ctx();
        let ctx_snapshot = self.project_ctx.clone();
        let was_dirty = self.editor.dirty;

        egui::CentralPanel::default().show(ctx, |ui| {
            let outcome = self.editor.ui(ui, &ctx_snapshot);
            #[cfg(target_arch = "wasm32")]
            {
                self.cm_frame_rect = outcome.cm_rect;
                self.cm_frame_jump = outcome.cm_jump_line;
            }
            if self.editor.dirty && !was_dirty {
                self.mark_session_dirty();
            } else if self.editor.dirty {
                self.project_ctx_dirty = true;
                self.session_dirty = true;
                self.session_dirty_at_ms = self.elapsed_ms;
            }
            if let Some(tag) = outcome.open_xml_doc {
                self.docs_modal = Some(DocTarget::ModernElement { tag });
            }
            if let Some(cls) = outcome.open_maki_doc {
                self.docs_modal = Some(DocTarget::MakiClass { name: cls });
            }
            if let Some((file, line)) = outcome.jump_to_file {
                self.save_active_editor();
                if let Some(bytes) = self.project.files.get(&file) {
                    let txt = String::from_utf8_lossy(bytes).into_owned();
                    self.editor.open(&file, txt, Some(line));
                }
            }
            if outcome.trigger_run {
                self.rebuild_runtime();
                self.mark_session_dirty();
            }
        });
    }

    // -----------------------------------------------------------------------
    // Mode 3: PAINT (Density Sprite Gallery + Animated Cursors + Pixel Painter + Live Stage)

    fn ui_paint_mode(&mut self, ctx: &egui::Context, dt_ms: f64) {
        if self.show_left_panel {
            egui::SidePanel::left("paint_assets_panel")
                .resizable(true)
                .default_width(250.0)
                .min_width(190.0)
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        let heading = if self.project.is_classic() {
                            "Sheets & Cursors"
                        } else {
                            "Sprites & Cursors"
                        };
                        ui.strong(heading);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .small_button("+ Upload")
                                .on_hover_text("Import a PNG/BMP sprite or .cur/.ani cursor file from disk")
                                .clicked()
                            {
                                #[cfg(not(target_arch = "wasm32"))]
                                self.open_file_native();
                                #[cfg(target_arch = "wasm32")]
                                spawn_wasm_file_picker(Rc::clone(&self.pending_upload));
                            }
                            if ui
                                .small_button("+ New")
                                .on_hover_text("Create a new blank sprite asset")
                                .clicked()
                            {
                                if self.painter.dirty {
                                    let _ = self.painter.apply_to_project(&mut self.project);
                                }
                                let idx = self.project.files.len();
                                if self.project.is_classic() {
                                    let base = format!("sprite-{idx}.bmp");
                                    let mut rgba = vec![0u8; 24 * 20 * 4];
                                    for px in rgba.chunks_exact_mut(4) {
                                        px.copy_from_slice(&[45, 212, 191, 255]);
                                    }
                                    if let Ok(bmp) = encode_image_for_path(&base, 24, 20, &rgba) {
                                        self.project.files.insert(base.clone(), bmp);
                                        self.active_cursor_path = None;
                                        self.painter.open_from_project(&self.project, &base);
                                        self.rebuild_runtime();
                                        self.mark_session_dirty();
                                    }
                                } else {
                                    let base = format!("images/sprite-{idx}.png");
                                    let mut rgba1 = vec![0u8; 24 * 20 * 4];
                                    for px in rgba1.chunks_exact_mut(4) {
                                        px.copy_from_slice(&[45, 212, 191, 255]);
                                    }
                                    if let Ok(p1) = encode_rgba_png(24, 20, &rgba1) {
                                        self.project.files.insert(base.clone(), p1);
                                        self.active_cursor_path = None;
                                        self.painter.open_from_project(&self.project, &base);
                                        self.rebuild_runtime();
                                        self.mark_session_dirty();
                                    }
                                }
                            }
                        });
                    });
                    ui.add(
                        egui::TextEdit::singleline(&mut self.sprite_filter)
                            .hint_text("Filter sprites & cursors...")
                            .desired_width(f32::INFINITY),
                    );
                    let mut start_rename: Option<String> = None;
                    let mut commit_rename: Option<(String, String)> = None;
                    let mut cancel_rename = false;
                    let mut delete_req: Option<(String, bool)> = None;

                    // Quiet action bar for the active asset (also available via right-click on any row)
                    let active_asset = self.active_cursor_path.clone().or_else(|| {
                        (!self.painter.base_path.is_empty()).then(|| self.painter.base_path.clone())
                    });
                    let active_is_sprite = self.active_cursor_path.is_none();
                    ui.horizontal(|ui| {
                        let has_active = active_asset.is_some();
                        if ui
                            .add_enabled(has_active, egui::Button::new("Rename").small())
                            .on_hover_text("Rename the selected sprite or cursor (or right-click any row)")
                            .clicked()
                        {
                            start_rename = active_asset.clone();
                        }
                        if ui
                            .add_enabled(has_active, egui::Button::new("Delete").small())
                            .on_hover_text("Delete the selected sprite or cursor (or right-click any row)")
                            .clicked()
                        {
                            if let Some(p) = active_asset.clone() {
                                delete_req = Some((p, active_is_sprite));
                            }
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(
                                RichText::new("Right-click any row")
                                    .small()
                                    .color(Color32::from_rgb(92, 104, 124)),
                            );
                        });
                    });
                    ui.separator();

                    let filter = self.sprite_filter.trim().to_ascii_lowercase();
                    let pairs = self.project.image_asset_pairs();
                    let cursors = self.project.cursor_files();
                    let mut select_base: Option<String> = None;
                    let mut select_cursor: Option<String> = None;

                    egui::ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                        ui.label(
                            RichText::new(format!("SPRITES ({})", pairs.len()))
                                .small()
                                .strong()
                                .color(Color32::from_rgb(122, 136, 154)),
                        );
                        for (base, has_1x, has_2x) in pairs {
                            if !filter.is_empty() && !base.to_ascii_lowercase().contains(&filter) {
                                continue;
                            }
                            let is_renaming = self
                                .renaming_file
                                .as_ref()
                                .is_some_and(|(old, _)| old == &base);
                            if is_renaming {
                                if let Some((old, draft)) = self.renaming_file.as_mut() {
                                    let old_c = old.clone();
                                    ui.horizontal(|ui| {
                                        let r = ui.add(
                                            egui::TextEdit::singleline(draft).desired_width(140.0),
                                        );
                                        if ui.small_button("OK").on_hover_text("Confirm rename").clicked()
                                            || (r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)))
                                        {
                                            commit_rename = Some((old_c, draft.clone()));
                                        }
                                        if ui.small_button("×").on_hover_text("Cancel rename").clicked() {
                                            cancel_rename = true;
                                        }
                                    });
                                }
                                continue;
                            }
                            let badge = match (has_1x, has_2x) {
                                (true, true) => "1×+@2x",
                                (true, false) => "1×",
                                (false, true) => "@2x!",
                                (false, false) => "",
                            };
                            let col = if !has_1x {
                                Color32::from_rgb(248, 113, 113)
                            } else if has_2x {
                                Color32::from_rgb(92, 224, 184)
                            } else {
                                Color32::from_rgb(148, 163, 184)
                            };
                            let active = self.active_cursor_path.is_none() && base == self.painter.base_path;
                            ui.horizontal(|ui| {
                                let resp = ui
                                    .selectable_label(active, &base)
                                    .on_hover_text("Click to paint · Right-click to rename or delete");
                                if resp.clicked() {
                                    select_base = Some(base.clone());
                                }
                                resp.context_menu(|ui| {
                                    if ui.button("Rename…").clicked() {
                                        start_rename = Some(base.clone());
                                        ui.close_menu();
                                    }
                                    if ui.button("Delete").clicked() {
                                        delete_req = Some((base.clone(), true));
                                        ui.close_menu();
                                    }
                                });
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    ui.label(RichText::new(badge).small().monospace().color(col));
                                });
                            });
                        }

                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(format!("CURSORS (.cur / .ani) ({})", cursors.len()))
                                    .small()
                                    .strong()
                                    .color(Color32::from_rgb(122, 136, 154)),
                            );
                        });
                        if cursors.is_empty() {
                            ui.label(
                                RichText::new("Drop or '+ Upload' any .cur or animated .ani cursor to preview & assign it.")
                                    .small()
                                    .color(Color32::from_rgb(110, 124, 144)),
                            );
                        } else {
                            for cur in cursors {
                                if !filter.is_empty() && !cur.to_ascii_lowercase().contains(&filter) {
                                    continue;
                                }
                                let is_renaming = self
                                    .renaming_file
                                    .as_ref()
                                    .is_some_and(|(old, _)| old == &cur);
                                if is_renaming {
                                    if let Some((old, draft)) = self.renaming_file.as_mut() {
                                        let old_c = old.clone();
                                        ui.horizontal(|ui| {
                                            let r = ui.add(
                                                egui::TextEdit::singleline(draft).desired_width(140.0),
                                            );
                                            if ui.small_button("OK").on_hover_text("Confirm rename").clicked()
                                                || (r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)))
                                            {
                                                commit_rename = Some((old_c, draft.clone()));
                                            }
                                            if ui.small_button("×").on_hover_text("Cancel rename").clicked() {
                                                cancel_rename = true;
                                            }
                                        });
                                    }
                                    continue;
                                }
                                let active = self.active_cursor_path.as_deref() == Some(cur.as_str());
                                let resp = ui
                                    .selectable_label(active, &cur)
                                    .on_hover_text("Click to preview cursor · Right-click to rename or delete");
                                if resp.clicked() {
                                    select_cursor = Some(cur.clone());
                                }
                                resp.context_menu(|ui| {
                                    if ui.button("Rename…").clicked() {
                                        start_rename = Some(cur.clone());
                                        ui.close_menu();
                                    }
                                    if ui.button("Delete").clicked() {
                                        delete_req = Some((cur.clone(), false));
                                        ui.close_menu();
                                    }
                                });
                            }
                        }
                    });

                    if cancel_rename {
                        self.renaming_file = None;
                    }
                    if let Some(old) = start_rename {
                        self.renaming_file = Some((old.clone(), old));
                    }
                    if let Some((old, new)) = commit_rename {
                        self.renaming_file = None;
                        self.apply_file_rename(&old, &new);
                    }
                    if let Some((path, inc_hi)) = delete_req {
                        self.apply_file_delete(&path, inc_hi);
                    }
                    if let Some(b) = select_base {
                        if self.painter.dirty {
                            let _ = self.painter.apply_to_project(&mut self.project);
                        }
                        self.active_cursor_path = None;
                        self.painter.open_from_project(&self.project, &b);
                        self.mark_session_dirty();
                    }
                    if let Some(c) = select_cursor {
                        if self.painter.dirty {
                            let _ = self.painter.apply_to_project(&mut self.project);
                        }
                        self.cursor_view.open_from_project(&self.project, &c);
                        self.active_cursor_path = Some(c);
                        self.mark_session_dirty();
                    }
                });
        }

        if self.show_right_panel {
            egui::SidePanel::right("paint_stage_panel")
                .resizable(true)
                .default_width(360.0)
                .min_width(260.0)
                .show(ctx, |ui| {
                    self.ui_live_stage_header(ui, "Live Preview");
                    ui.separator();
                    self.ui_live_stage(ui);
                });
        }

        egui::CentralPanel::default().show(ctx, |ui| {
            if self.active_cursor_path.is_some() {
                let c_out = self.cursor_view.ui(ui, &mut self.project, dt_ms);
                if c_out.request_repaint {
                    ctx.request_repaint_after(std::time::Duration::from_millis(33));
                }
                if let Some(assigned) = c_out.assigned_path {
                    self.cursor_view.open_from_project(&self.project, &assigned);
                    self.active_cursor_path = Some(assigned);
                }
                if let Some(msg) = c_out.rebuilt_msg {
                    self.rebuild_runtime();
                    self.mark_session_dirty();
                    self.push_log("studio", msg);
                }
                return;
            }

            let bitmaps = if self.project.is_classic() {
                classic_sheet_regions()
            } else {
                self.runtime
                    .as_ref()
                    .map(|rt| rt.inspect_bitmaps())
                    .unwrap_or_default()
            };
            let outcome = self.painter.ui(ui, &mut self.project, &bitmaps);
            if let Some((doc_file, doc_zone)) = outcome.open_doc {
                if let Some(tag) = doc_file.strip_prefix("__modern__:") {
                    self.docs_modal = Some(DocTarget::ModernElement {
                        tag: tag.to_string(),
                    });
                } else {
                    self.docs_modal = Some(DocTarget::ClassicSheet {
                        file: doc_file,
                        zone_id: doc_zone,
                    });
                }
            }
            if let Some(msg) = outcome.rebuilt_msg {
                if !self.editor.active_path.is_empty() {
                    if let Some(bytes) = self.project.files.get(&self.editor.active_path) {
                        self.editor
                            .set_text_external(String::from_utf8_lossy(bytes).into_owned());
                    }
                }
                self.rebuild_runtime();
                self.mark_session_dirty();
                self.push_log("studio", msg);
            } else if outcome.pixels_changed && self.painter.live_preview {
                // Instant 60 fps texture hot-swap directly in StudioAssets (no runtime reload!)
                if let Some(assets_rc) = &self.assets {
                    let mut assets = assets_rc.borrow_mut();
                    let active_path = self.painter.active_path();
                    assets.set_picture_rgba(
                        &active_path,
                        self.painter.w as i32,
                        self.painter.h as i32,
                        &self.painter.rgba,
                    );
                    if self.painter.density == DensityLayer::X2 && self.painter.auto_sync_1x {
                        let (w1, h1, rgba1) =
                            downsample_2x_to_1x(self.painter.w, self.painter.h, &self.painter.rgba);
                        assets.set_picture_rgba(
                            &self.painter.base_path,
                            w1 as i32,
                            h1 as i32,
                            &rgba1,
                        );
                    }
                }
                self.windows.clear();
                if outcome.commit_to_project {
                    let _ = self.painter.apply_to_project(&mut self.project);
                    self.mark_session_dirty();
                }
            }
        });
    }

    // -----------------------------------------------------------------------
    // Mode 4: DEBUG (MAKI Debugger + Live Console + Draw List + Validator)

    fn ui_debug_mode(&mut self, ctx: &egui::Context) {
        if self.show_right_panel {
            egui::SidePanel::right("debug_stage_panel")
                .resizable(true)
                .default_width(370.0)
                .min_width(260.0)
                .show(ctx, |ui| {
                    self.ui_live_stage_header(ui, "Live Preview");
                    ui.separator();
                    self.ui_live_stage(ui);
                });
        }

        // Focused workflow: Classic .wsz skins never have MAKI scripts
        if self.project.is_classic() && self.debug_tab == DebugTab::Maki {
            self.debug_tab = DebugTab::DrawList;
        }

        egui::CentralPanel::default().show(ctx, |ui| {
            ui.horizontal(|ui| {
                if !self.project.is_classic() {
                    ui.selectable_value(
                        &mut self.debug_tab,
                        DebugTab::Maki,
                        format!("MAKI Debugger ({})", self.scripts_cache.len()),
                    )
                    .on_hover_text("Inspect loaded MAKI scripts, event bindings, live globals, and bytecode disassembly");
                }
                ui.selectable_value(
                    &mut self.debug_tab,
                    DebugTab::Console,
                    format!("Console ({})", self.logs.borrow().len()),
                )
                .on_hover_text("View live skin runtime logs, MAKI debugString output, and build messages");
                ui.selectable_value(&mut self.debug_tab, DebugTab::DrawList, "Draw List")
                    .on_hover_text("Inspect every render command emitted for the current frame and highlight it on the skin");
                ui.selectable_value(
                    &mut self.debug_tab,
                    DebugTab::Validator,
                    format!("Validator ({})", self.validation_cache.len()),
                )
                .on_hover_text("Check missing assets, 1× vs @2x mismatches, and Winamp 5 compatibility warnings");
            });
            ui.separator();

            match self.debug_tab {
                DebugTab::Maki => self.ui_maki_debugger(ui),
                DebugTab::Console => {
                    if ui.small_button("Clear Console").clicked() {
                        self.logs.borrow_mut().clear();
                    }
                    ui.separator();
                    egui::ScrollArea::vertical()
                        .stick_to_bottom(true)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                        for entry in self.logs.borrow().iter() {
                            let col = match entry.kind {
                                "player" => Color32::from_rgb(92, 224, 184),
                                "action" => Color32::from_rgb(251, 191, 36),
                                "maki" => Color32::from_rgb(192, 132, 252),
                                "err" => Color32::from_rgb(248, 113, 113),
                                _ => Color32::from_rgb(147, 197, 253),
                            };
                            ui.monospace(RichText::new(format!("[{}] {}", entry.kind, entry.message)).color(col).size(11.5));
                        }
                    });
                }
                DebugTab::DrawList => {
                    self.ui_draw_list(ui);
                }
                DebugTab::Validator => {
                    let mut open_issue_file: Option<String> = None;
                    egui::ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                        for issue in &self.validation_cache {
                            let col = match issue.severity {
                                "error" => Color32::from_rgb(248, 113, 113),
                                "warn" => Color32::from_rgb(251, 191, 36),
                                _ => Color32::from_rgb(92, 224, 184),
                            };
                            ui.horizontal_wrapped(|ui| {
                                ui.monospace(RichText::new(format!("[{}]", issue.severity.to_uppercase())).color(col));
                                ui.strong(&issue.file);
                                ui.label(&issue.message);
                                if self.project.files.contains_key(&issue.file)
                                    && ui.small_button("Open >").clicked()
                                {
                                    open_issue_file = Some(issue.file.clone());
                                }
                            });
                        }
                    });
                    if let Some(f) = open_issue_file {
                        if is_image_path(&f) {
                            self.jump_to_paint(&f);
                        } else if is_text_path(&f) {
                            self.save_active_editor();
                            if let Some(bytes) = self.project.files.get(&f) {
                                let txt = String::from_utf8_lossy(bytes).into_owned();
                                self.editor.open(&f, txt, None);
                                self.mode = WorkspaceMode::Code;
                            }
                        }
                    }
                }
            }
        });
    }

    fn ui_maki_debugger(&mut self, ui: &mut Ui) {
        if self.scripts_cache.is_empty() {
            ui.label("No compiled MAKI scripts loaded in this skin.");
            return;
        }
        if self.selected_script_idx >= self.scripts_cache.len() {
            self.selected_script_idx = 0;
        }

        let mut inspect_obj_req: Option<usize> = None;

        ui.horizontal_top(|ui| {
            // Script list
            ui.vertical(|ui| {
                ui.set_min_width(180.0);
                ui.set_max_width(210.0);
                ui.strong("Loaded Scripts");
                egui::ScrollArea::vertical()
                    .id_salt("maki_list")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for s in &self.scripts_cache {
                            let lbl = format!("{} ({} binds)", s.id, s.bindings.len());
                            if ui
                                .selectable_label(s.script_index == self.selected_script_idx, lbl)
                                .clicked()
                            {
                                self.selected_script_idx = s.script_index;
                            }
                        }
                    });
            });

            ui.separator();

            // Selected script details: Bindings, Live Globals, Disassembly
            let script = self.scripts_cache[self.selected_script_idx].clone();
            ui.vertical(|ui| {
                egui::ScrollArea::vertical()
                    .id_salt("maki_detail")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.strong(&script.id);
                            if let Some(gid) = &script.group_xml_id {
                                ui.label(
                                    RichText::new(format!("attached to group \"{gid}\""))
                                        .color(Color32::from_rgb(147, 197, 253)),
                                );
                            }
                            if script.disabled {
                                ui.label(
                                    RichText::new("DISABLED")
                                        .color(Color32::from_rgb(248, 113, 113)),
                                );
                            }
                        });

                        ui.add_space(6.0);
                        ui.group(|ui| {
                            ui.strong(format!("Event Bindings ({})", script.bindings.len()));
                            for b in &script.bindings {
                                ui.horizontal(|ui| {
                                    let target = b.bound_obj_xml_id.as_deref().map_or_else(
                                        || format!("var#{}", b.var_index),
                                        |id| format!("\"{id}\""),
                                    );
                                    ui.monospace(
                                        RichText::new(format!(
                                            "⚡ {target}  →  {}.{}()  @ op#{}",
                                            b.class_name, b.event_name, b.code_index
                                        ))
                                        .color(Color32::from_rgb(251, 191, 36)),
                                    );
                                    if let Some(oid) = b.bound_obj_id {
                                        if ui.small_button("Inspect >").clicked() {
                                            inspect_obj_req = Some(oid);
                                        }
                                    }
                                });
                            }
                        });

                        ui.add_space(6.0);
                        ui.group(|ui| {
                            ui.strong(format!("Live Global Variables ({})", script.globals.len()));
                            for g in &script.globals {
                                ui.horizontal(|ui| {
                                    ui.monospace(
                                        RichText::new(format!(
                                            "var#{:<2} {:<14}",
                                            g.index, g.type_name
                                        ))
                                        .color(Color32::from_rgb(147, 197, 253)),
                                    );
                                    ui.monospace(
                                        RichText::new(&g.value)
                                            .color(Color32::from_rgb(92, 224, 184)),
                                    );
                                    if let Some(oid) = g.gui_obj {
                                        if ui.small_button("Inspect >").clicked() {
                                            inspect_obj_req = Some(oid);
                                        }
                                    }
                                });
                            }
                        });

                        ui.add_space(6.0);
                        egui::CollapsingHeader::new(format!(
                            "Bytecode Disassembly ({} ops)",
                            script.program.code.len()
                        ))
                        .default_open(true)
                        .show(ui, |ui| {
                            // Look up raw .maki bytes from project if present, else format from Program
                            let disasm = if let Some(raw) = self.project.files.get(&script.id) {
                                disassemble_maki(raw, &script.id)
                            } else {
                                let mut s = String::new();
                                for (i, o) in script.program.code.iter().enumerate().take(120) {
                                    s.push_str(&format!(
                                        "{i:04} [+{:04}]: op=0x{:02x} arg={}\n",
                                        o.offset, o.opcode, o.arg
                                    ));
                                }
                                s
                            };
                            ui.monospace(RichText::new(disasm).size(11.0));
                        });
                    });
            });
        });

        if let Some(oid) = inspect_obj_req {
            let wid = self
                .windows
                .iter()
                .find(|w| {
                    self.tree_cache
                        .get(&w.id)
                        .is_some_and(|root| find_tree_node(root, oid).is_some())
                })
                .or_else(|| self.windows.first())
                .map(|w| w.id);
            if let Some(wid) = wid {
                self.selected_obj = Some((wid, oid));
                self.mode = WorkspaceMode::Inspect;
            }
        }
    }

    /// Finds the draw command index & rect in `wid` emitted by `oid` (or topmost at `(lx, ly)`).
    fn locate_draw_cmd_for_object(
        &self,
        wid: WindowId,
        oid: Option<usize>,
        point: Option<(i32, i32)>,
    ) -> Option<(usize, Option<walkit::draw::Rect>)> {
        let (cmds, owners): (&[DrawCmd], &[Option<usize>]) = if self.draw_list_frozen {
            let w = self.frozen_draw_windows.iter().find(|w| w.0 == wid)?;
            (&w.3, &w.4)
        } else {
            let w = self.windows.iter().find(|w| w.id == wid)?;
            (&w.cmds, &w.cmd_owners)
        };

        // 1. Prefer exact owner match (and if point given, prefer the command containing the tap)
        if let Some(target_oid) = oid {
            if let Some((lx, ly)) = point {
                if let Some((i, cmd)) = cmds.iter().enumerate().rev().find(|(i, c)| {
                    owners.get(*i).copied().flatten() == Some(target_oid)
                        && draw_cmd_rect(c).is_some_and(|r| r.contains(lx, ly))
                }) {
                    return Some((i, draw_cmd_rect(cmd)));
                }
            }
            if let Some((i, cmd)) = cmds
                .iter()
                .enumerate()
                .find(|(i, _)| owners.get(*i).copied().flatten() == Some(target_oid))
            {
                return Some((i, draw_cmd_rect(cmd)));
            }
        }

        // 2. Fallback: topmost visual draw command whose destination rect contains the tapped point
        if let Some((lx, ly)) = point {
            if let Some((i, cmd)) = cmds.iter().enumerate().rev().find(|(_, c)| {
                !matches!(
                    c,
                    DrawCmd::Clip(_)
                        | DrawCmd::Unclip
                        | DrawCmd::WindowStart(_)
                        | DrawCmd::WindowEnd
                ) && draw_cmd_rect(c).is_some_and(|r| r.contains(lx, ly))
            }) {
                return Some((i, draw_cmd_rect(cmd)));
            }
        }
        None
    }

    fn ui_draw_list(&mut self, ui: &mut Ui) {
        // Toolbar: Pick from Skin, Freeze, Structured/Raw toggle, Filter, Unknown Objects badge
        ui.horizontal_wrapped(|ui| {
            ui.toggle_value(&mut self.pick_mode, "🎯 Pick from Skin")
                .on_hover_text("Click any element on the Live Skin Stage to jump straight to its draw command(s) without triggering clicks on the skin.");
            ui.separator();
            let freeze_lbl = if self.draw_list_frozen { "Frozen (Resume)" } else { "Freeze Frame" };
            if ui.selectable_label(self.draw_list_frozen, freeze_lbl).clicked() {
                self.draw_list_frozen = !self.draw_list_frozen;
                if self.draw_list_frozen {
                    self.frozen_draw_windows = self
                        .windows
                        .iter()
                        .map(|w| {
                            (
                                w.id,
                                w.container.clone(),
                                w.layout.clone(),
                                w.cmds.clone(),
                                w.cmd_owners.clone(),
                            )
                        })
                        .collect();
                } else {
                    self.frozen_draw_windows.clear();
                }
            }
            ui.separator();
            if ui.selectable_label(!self.draw_list_raw, "Structured").clicked() {
                self.draw_list_raw = false;
            }
            if ui.selectable_label(self.draw_list_raw, "Raw Debug").clicked() {
                self.draw_list_raw = true;
            }
            ui.separator();
            ui.add(
                egui::TextEdit::singleline(&mut self.draw_list_filter)
                    .hint_text("Filter kind, id, file, text...")
                    .desired_width(175.0),
            );
            if !self.draw_list_filter.is_empty() && ui.small_button("×").clicked() {
                self.draw_list_filter.clear();
            }
            ui.separator();
            if let Some(rt) = self.runtime.as_mut() {
                let unk = rt.unknown_objects();
                if unk.is_empty() {
                    ui.label(
                        RichText::new("Unknown objects: 0")
                            .small()
                            .color(Color32::from_rgb(92, 224, 184)),
                    );
                } else {
                    ui.label(
                        RichText::new(format!("Unknown objects: {}", unk.len()))
                            .small()
                            .color(Color32::from_rgb(251, 191, 36)),
                    )
                    .on_hover_text(format!("{unk:?}"));
                }
            }
        });
        ui.separator();

        // Snapshot windows either from frozen buffer or live windows
        let live_snapshot: Vec<(WindowId, String, String, Vec<DrawCmd>, Vec<Option<usize>>)>;
        let list: &[(WindowId, String, String, Vec<DrawCmd>, Vec<Option<usize>>)] =
            if self.draw_list_frozen {
                &self.frozen_draw_windows
            } else {
                live_snapshot = self
                    .windows
                    .iter()
                    .map(|w| {
                        (
                            w.id,
                            w.container.clone(),
                            w.layout.clone(),
                            w.cmds.clone(),
                            w.cmd_owners.clone(),
                        )
                    })
                    .collect();
                &live_snapshot
            };

        let filter = self.draw_list_filter.trim().to_ascii_lowercase();
        let mut selected_detail: Option<(WindowId, usize, DrawCmd, Option<usize>)> = None;
        let scroll_target = self.scroll_to_draw_cmd.take();
        let selected_owner = self.selected_obj;
        let mut inspect_owner_req: Option<(WindowId, usize)> = None;

        // Reserve bottom space if a command is selected so its detail card stays visible
        let detail_reserve = if self.selected_draw_cmd.is_some() {
            120.0
        } else {
            0.0
        };
        let list_h = (ui.available_height() - detail_reserve).max(120.0);

        egui::ScrollArea::vertical()
            .id_salt("draw_list_scroll")
            .auto_shrink([false, false])
            .max_height(list_h)
            .show(ui, |ui| {
                for (wid, container, layout, cmds, owners) in list {
                    let header = format!(
                        "Window #{} ({container}/{layout}) — {} commands",
                        wid.0,
                        cmds.len()
                    );
                    egui::CollapsingHeader::new(header)
                        .id_salt(("dl_win", wid.0))
                        .default_open(true)
                        .show(ui, |ui| {
                            let mut depth: usize = 0;
                            for (i, cmd) in cmds.iter().enumerate() {
                                if matches!(cmd, DrawCmd::Unclip | DrawCmd::WindowEnd) {
                                    depth = depth.saturating_sub(1);
                                }

                                let owner_oid = owners.get(i).copied().flatten();
                                let owner_label = owner_oid.and_then(|oid| {
                                    self.runtime.as_ref()?.inspect_object(oid).map(|n| {
                                        if n.id.is_empty() {
                                            format!("<{}>", n.tag)
                                        } else {
                                            format!("<{}>#{}", n.tag, n.id)
                                        }
                                    })
                                });

                                let (badge, badge_col, summary) = draw_cmd_summary(cmd);
                                let raw_line = draw_cmd_raw_compact(cmd);

                                let matches_filter = filter.is_empty()
                                    || badge.to_ascii_lowercase().contains(&filter)
                                    || summary.to_ascii_lowercase().contains(&filter)
                                    || raw_line.to_ascii_lowercase().contains(&filter)
                                    || owner_label
                                        .as_deref()
                                        .is_some_and(|s| s.to_ascii_lowercase().contains(&filter));

                                if matches_filter {
                                    let is_sel = self
                                        .selected_draw_cmd
                                        .is_some_and(|(sw, si, _)| sw == *wid && si == i);
                                    let same_owner = owner_oid.is_some()
                                        && selected_owner == Some((*wid, owner_oid.unwrap()));
                                    if is_sel {
                                        selected_detail = Some((*wid, i, cmd.clone(), owner_oid));
                                    }

                                    let resp = ui.horizontal(|ui| {
                                        if depth > 0 && !self.draw_list_raw {
                                            ui.add_space((depth * 14) as f32);
                                        }
                                        let idx_text = RichText::new(format!("{i:03}"))
                                            .monospace()
                                            .size(11.0)
                                            .color(if same_owner {
                                                Color32::from_rgb(92, 224, 184)
                                            } else {
                                                Color32::from_rgb(100, 116, 139)
                                            });
                                        if self.draw_list_raw {
                                            let row_text =
                                                RichText::new(format!("{i:03}: {raw_line}"))
                                                    .monospace()
                                                    .size(10.5)
                                                    .color(if is_sel {
                                                        Color32::from_rgb(251, 191, 36)
                                                    } else if same_owner {
                                                        Color32::from_rgb(92, 224, 184)
                                                    } else {
                                                        Color32::from_rgb(203, 213, 225)
                                                    });
                                            ui.selectable_label(is_sel || same_owner, row_text)
                                        } else {
                                            ui.label(idx_text);
                                            ui.label(
                                                RichText::new(format!("{badge:<6}"))
                                                    .monospace()
                                                    .strong()
                                                    .size(11.0)
                                                    .color(badge_col),
                                            );
                                            if let Some(ol) = &owner_label {
                                                ui.label(
                                                    RichText::new(ol).monospace().size(10.5).color(
                                                        if same_owner {
                                                            Color32::from_rgb(92, 224, 184)
                                                        } else {
                                                            Color32::from_rgb(122, 136, 154)
                                                        },
                                                    ),
                                                );
                                            }
                                            // Color swatch for Fill / Text
                                            if let DrawCmd::Fill { color, .. } = cmd {
                                                let (sr, _) = ui.allocate_exact_size(
                                                    Vec2::splat(10.0),
                                                    Sense::hover(),
                                                );
                                                let rgb = Color32::from_rgb(
                                                    ((color.0 >> 16) & 0xff) as u8,
                                                    ((color.0 >> 8) & 0xff) as u8,
                                                    (color.0 & 0xff) as u8,
                                                );
                                                ui.painter().rect_filled(sr, 2.0, rgb);
                                            } else if let DrawCmd::Text(t) = cmd {
                                                let (sr, _) = ui.allocate_exact_size(
                                                    Vec2::splat(10.0),
                                                    Sense::hover(),
                                                );
                                                let rgb = Color32::from_rgb(
                                                    ((t.color.0 >> 16) & 0xff) as u8,
                                                    ((t.color.0 >> 8) & 0xff) as u8,
                                                    (t.color.0 & 0xff) as u8,
                                                );
                                                ui.painter().rect_filled(sr, 2.0, rgb);
                                            }
                                            let summary_text = RichText::new(&summary)
                                                .monospace()
                                                .size(11.0)
                                                .color(if is_sel {
                                                    Color32::from_rgb(251, 191, 36)
                                                } else if same_owner {
                                                    Color32::from_rgb(167, 243, 208)
                                                } else {
                                                    Color32::from_rgb(203, 213, 225)
                                                });
                                            ui.selectable_label(is_sel || same_owner, summary_text)
                                        }
                                    });
                                    if scroll_target == Some((*wid, i)) {
                                        resp.response.scroll_to_me(Some(egui::Align::Center));
                                    }
                                    if resp.inner.clicked() {
                                        if is_sel {
                                            self.selected_draw_cmd = None;
                                        } else {
                                            self.selected_draw_cmd =
                                                Some((*wid, i, draw_cmd_rect(cmd)));
                                            if let Some(oid) = owner_oid {
                                                self.selected_obj = Some((*wid, oid));
                                            }
                                        }
                                    }
                                }

                                if matches!(cmd, DrawCmd::Clip(_) | DrawCmd::WindowStart(_)) {
                                    depth += 1;
                                }
                            }
                        });
                }
            });

        if let Some((wid, idx, cmd, owner_oid)) = selected_detail {
            ui.separator();
            egui::Frame::new()
                .fill(Color32::from_rgb(18, 22, 29))
                .stroke(Stroke::new(1.0_f32, Color32::from_rgb(251, 191, 36)))
                .inner_margin(6.0)
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.strong(
                            RichText::new(format!(
                                "Selected Command #{idx:03} (Window #{})",
                                wid.0
                            ))
                            .color(Color32::from_rgb(251, 191, 36)),
                        );
                        if let Some(oid) = owner_oid {
                            if let Some(n) =
                                self.runtime.as_ref().and_then(|rt| rt.inspect_object(oid))
                            {
                                let lbl = if n.id.is_empty() {
                                    format!("<{}>", n.tag)
                                } else {
                                    format!("<{}> #{}", n.tag, n.id)
                                };
                                ui.monospace(
                                    RichText::new(lbl).color(Color32::from_rgb(92, 224, 184)),
                                );
                                if ui.small_button("Inspect >").clicked() {
                                    inspect_owner_req = Some((wid, oid));
                                }
                            }
                        }
                        if let Some(r) = draw_cmd_rect(&cmd) {
                            ui.monospace(
                                RichText::new(format!(
                                    "rect ({}, {}) {}×{}",
                                    r.left, r.top, r.width, r.height
                                ))
                                .small()
                                .color(Color32::from_rgb(147, 197, 253)),
                            );
                        }
                        if ui.small_button("Clear").clicked() {
                            self.selected_draw_cmd = None;
                        }
                    });
                    egui::ScrollArea::vertical()
                        .id_salt("dl_detail_raw")
                        .auto_shrink([false, false])
                        .max_height(68.0)
                        .show(ui, |ui| {
                            ui.monospace(
                                RichText::new(draw_cmd_raw_compact(&cmd))
                                    .size(10.5)
                                    .color(Color32::from_rgb(203, 213, 225)),
                            );
                        });
                });
        }

        if let Some((wid, oid)) = inspect_owner_req {
            self.selected_obj = Some((wid, oid));
            self.mode = WorkspaceMode::Inspect;
        }
    }
}

fn draw_cmd_rect(cmd: &DrawCmd) -> Option<walkit::draw::Rect> {
    match cmd {
        DrawCmd::Image { dst, .. } => Some(*dst),
        DrawCmd::Fill { rect, .. } | DrawCmd::Clip(rect) | DrawCmd::Pixels { rect, .. } => {
            Some(*rect)
        }
        DrawCmd::Text(t) => Some(t.rect),
        DrawCmd::BitmapText(t) => Some(t.rect),
        DrawCmd::WindowStart(region) => region.bounds(),
        DrawCmd::WindowEnd | DrawCmd::Unclip => None,
    }
}

fn draw_cmd_summary(cmd: &DrawCmd) -> (&'static str, Color32, String) {
    match cmd {
        DrawCmd::Image {
            bitmap,
            dst,
            alpha,
            gamma,
            smooth,
        } => {
            let mut extras = String::new();
            if bitmap.file_2x.is_some() {
                extras.push_str(" [@2x]");
            }
            if *alpha < 255 {
                extras.push_str(&format!(" a={alpha}"));
            }
            if gamma.is_some() {
                extras.push_str(" [gamma]");
            }
            if *smooth {
                extras.push_str(" [smooth]");
            }
            let src = if bitmap.x != 0 || bitmap.y != 0 || bitmap.w.is_some() || bitmap.h.is_some()
            {
                format!(
                    " src({},{},{}x{})",
                    bitmap.x,
                    bitmap.y,
                    bitmap.w.map_or_else(|| "?".into(), |v| v.to_string()),
                    bitmap.h.map_or_else(|| "?".into(), |v| v.to_string()),
                )
            } else {
                String::new()
            };
            (
                "IMG",
                Color32::from_rgb(92, 224, 184),
                format!(
                    "\"{}\" ({}){}  ->  ({},{}) {}x{}{}",
                    bitmap.id, bitmap.file, src, dst.left, dst.top, dst.width, dst.height, extras
                ),
            )
        }
        DrawCmd::Fill { rect, color, alpha } => (
            "FILL",
            Color32::from_rgb(147, 197, 253),
            format!(
                "#{:06x} a={}  @ ({},{}) {}x{}",
                color.0 & 0x00ff_ffff,
                alpha,
                rect.left,
                rect.top,
                rect.width,
                rect.height
            ),
        ),
        DrawCmd::Text(t) => (
            "TXT",
            Color32::from_rgb(252, 211, 77),
            format!(
                "\"{}\"  {}px  @ ({},{}) {}x{}",
                t.text, t.size, t.rect.left, t.rect.top, t.rect.width, t.rect.height
            ),
        ),
        DrawCmd::BitmapText(t) => (
            "BTXT",
            Color32::from_rgb(251, 146, 60),
            format!(
                "\"{}\" ({})  @ ({},{}) {}x{}",
                t.text, t.font.id, t.rect.left, t.rect.top, t.rect.width, t.rect.height
            ),
        ),
        DrawCmd::Pixels {
            rect,
            w,
            h,
            argb,
            alpha,
            stable,
        } => {
            let non_zero = argb.iter().filter(|&&p| (p >> 24) != 0).count();
            (
                "PIX",
                Color32::from_rgb(192, 132, 252),
                format!(
                    "{w}x{h} ({non_zero}/{} lit px, {})  ->  ({},{}) {}x{} a={}",
                    argb.len(),
                    if *stable { "stable" } else { "dynamic" },
                    rect.left,
                    rect.top,
                    rect.width,
                    rect.height,
                    alpha
                ),
            )
        }
        DrawCmd::Clip(rect) => (
            "CLIP",
            Color32::from_rgb(148, 163, 184),
            format!(
                "push ({},{}) {}x{}",
                rect.left, rect.top, rect.width, rect.height
            ),
        ),
        DrawCmd::Unclip => (
            "UNCLIP",
            Color32::from_rgb(100, 116, 139),
            "pop clip".into(),
        ),
        DrawCmd::WindowStart(region) => (
            "WIN+",
            Color32::from_rgb(56, 189, 248),
            format!("shaped region bounds={:?}", region.bounds()),
        ),
        DrawCmd::WindowEnd => (
            "WIN-",
            Color32::from_rgb(56, 189, 248),
            "end window shape".into(),
        ),
    }
}

fn draw_cmd_raw_compact(cmd: &DrawCmd) -> String {
    match cmd {
        DrawCmd::Pixels {
            rect,
            w,
            h,
            argb,
            alpha,
            stable,
        } => {
            let non_zero = argb.iter().filter(|&&p| (p >> 24) != 0).count();
            format!(
                "Pixels {{ rect: {rect:?}, w: {w}, h: {h}, argb: [{} ARGB u32 pixels, {non_zero} visible], alpha: {alpha}, stable: {stable} }}",
                argb.len()
            )
        }
        other => format!("{other:?}"),
    }
}

impl StudioApp {
    fn ui_docs_modal(&mut self, ctx: &egui::Context) {
        let Some(target) = self.docs_modal.clone() else {
            return;
        };
        let mut open = true;
        let mut next_target: Option<DocTarget> = None;
        let db = crate::docs_db::db();

        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.docs_modal = None;
            return;
        }
        egui::Window::new("Skin Reference")
            .id(egui::Id::new("skin_ref_modal_v2"))
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_width(520.0)
            .default_height(460.0)
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| match &target {
                        DocTarget::ClassicSheet { file, zone_id } => {
                            let Some(sheet) = db.sheet(file) else {
                                ui.label(format!("No reference entry found for '{file}'."));
                                return;
                            };
                            ui.horizontal_wrapped(|ui| {
                                ui.heading(&sheet.title);
                                ui.monospace(
                                    RichText::new(&sheet.file)
                                        .color(Color32::from_rgb(92, 224, 184)),
                                );
                                ui.label(
                                    RichText::new(&sheet.dimensions)
                                        .small()
                                        .color(Color32::from_rgb(148, 163, 184)),
                                );
                                ui.label(
                                    RichText::new(&sheet.window)
                                        .small()
                                        .color(Color32::from_rgb(147, 197, 253)),
                                );
                                let req_lbl = if sheet.required {
                                    "Required"
                                } else {
                                    "Optional"
                                };
                                let req_col = if sheet.required {
                                    Color32::from_rgb(251, 191, 36)
                                } else {
                                    Color32::from_rgb(148, 163, 184)
                                };
                                ui.label(RichText::new(req_lbl).small().color(req_col));
                            });
                            ui.add_space(4.0);
                            ui.label(&sheet.summary);
                            ui.add_space(4.0);
                            ui.add(
                                egui::Hyperlink::from_label_and_url(
                                    RichText::new("Open Full Guide >")
                                        .color(Color32::from_rgb(92, 224, 184)),
                                    &sheet.doc_url,
                                )
                                .open_in_new_tab(true),
                            )
                            .on_hover_text("Open guide in a new browser tab");

                            // Selected zone detail card
                            if let Some(zid) = zone_id {
                                if let Some(z) =
                                    sheet.zones.iter().find(|z| z.id.eq_ignore_ascii_case(zid))
                                {
                                    ui.add_space(8.0);
                                    egui::Frame::new()
                                        .fill(Color32::from_rgb(20, 26, 36))
                                        .stroke(Stroke::new(
                                            1.0_f32,
                                            Color32::from_rgb(251, 191, 36),
                                        ))
                                        .corner_radius(6.0)
                                        .inner_margin(8.0)
                                        .show(ui, |ui| {
                                            ui.horizontal_wrapped(|ui| {
                                                ui.strong(
                                                    RichText::new(&z.title)
                                                        .color(Color32::from_rgb(254, 240, 138)),
                                                );
                                                ui.monospace(format!(
                                                    "{}  ({},{}) {}×{}",
                                                    z.id, z.x, z.y, z.w, z.h
                                                ));
                                            });
                                            ui.label(
                                                RichText::new(format!("Used on: {}", z.where_used))
                                                    .small()
                                                    .color(Color32::from_rgb(92, 224, 184)),
                                            );
                                            ui.add_space(2.0);
                                            ui.label(&z.summary);
                                        });
                                }
                            }

                            if !sheet.tips.is_empty() {
                                ui.add_space(8.0);
                                ui.strong("Notes & Quirks");
                                for tip in &sheet.tips {
                                    ui.label(format!("• {tip}"));
                                }
                            }

                            if !sheet.palette_slots.is_empty() {
                                ui.add_space(8.0);
                                ui.strong("24-Color Palette Row (y = 0, x = 48 + 2*i)");
                                egui::Grid::new("genex_palette_grid")
                                    .striped(true)
                                    .num_columns(3)
                                    .show(ui, |ui| {
                                        ui.strong("#");
                                        ui.strong("Pixel x");
                                        ui.strong("Role");
                                        ui.end_row();
                                        for (idx, role) in sheet.palette_slots.iter().enumerate() {
                                            ui.monospace(format!("{idx}"));
                                            ui.monospace(format!("x = {}", 48 + idx * 2));
                                            ui.label(role);
                                            ui.end_row();
                                        }
                                    });
                            }

                            if !sheet.zones.is_empty() {
                                ui.add_space(8.0);
                                ui.strong(format!(
                                    "All Zones on {} ({})",
                                    sheet.file,
                                    sheet.zones.len()
                                ));
                                ui.horizontal_wrapped(|ui| {
                                    for z in &sheet.zones {
                                        let is_cur = zone_id
                                            .as_deref()
                                            .is_some_and(|id| id.eq_ignore_ascii_case(&z.id));
                                        if ui
                                            .selectable_label(
                                                is_cur,
                                                RichText::new(&z.id).monospace().size(11.0),
                                            )
                                            .clicked()
                                        {
                                            next_target = Some(DocTarget::ClassicSheet {
                                                file: sheet.file.clone(),
                                                zone_id: Some(z.id.clone()),
                                            });
                                        }
                                    }
                                });
                            }
                        }
                        DocTarget::ModernElement { tag } => {
                            let Some(elem) = db.modern_element(tag) else {
                                ui.label(format!("No reference entry yet for <{tag}>."));
                                ui.add(
                                    egui::Hyperlink::from_label_and_url(
                                        RichText::new("Open Modern XML Reference >")
                                            .color(Color32::from_rgb(92, 224, 184)),
                                        "/walkit/skinning/modern/xml-reference/",
                                    )
                                    .open_in_new_tab(true),
                                )
                                .on_hover_text("Open XML reference in a new browser tab");
                                return;
                            };
                            ui.horizontal_wrapped(|ui| {
                                ui.heading(format!("<{}>", elem.tag));
                                ui.label(
                                    RichText::new(&elem.title)
                                        .color(Color32::from_rgb(203, 213, 225)),
                                );
                                ui.label(
                                    RichText::new(format!("[{}]", elem.category))
                                        .small()
                                        .color(Color32::from_rgb(148, 163, 184)),
                                );
                                if crate::docs_db::maki_db().class(&elem.maki_class).is_some() {
                                    if ui
                                        .small_button(format!("MAKI: {} >", elem.maki_class))
                                        .on_hover_text(format!(
                                            "View all MAKI methods & events for {}",
                                            elem.maki_class
                                        ))
                                        .clicked()
                                    {
                                        next_target = Some(DocTarget::MakiClass {
                                            name: elem.maki_class.clone(),
                                        });
                                    }
                                } else {
                                    ui.monospace(
                                        RichText::new(&elem.maki_class)
                                            .color(Color32::from_rgb(147, 197, 253)),
                                    );
                                }
                            });
                            ui.add_space(4.0);
                            ui.label(&elem.summary);
                            ui.add_space(4.0);
                            ui.add(
                                egui::Hyperlink::from_label_and_url(
                                    RichText::new("Open Full Guide >")
                                        .color(Color32::from_rgb(92, 224, 184)),
                                    &elem.doc_url,
                                )
                                .open_in_new_tab(true),
                            )
                            .on_hover_text("Open guide in a new browser tab");

                            if !elem.attrs.is_empty() {
                                ui.add_space(8.0);
                                ui.strong("Key Attributes");
                                egui::Grid::new("modern_elem_attrs")
                                    .striped(true)
                                    .num_columns(3)
                                    .show(ui, |ui| {
                                        ui.strong("Attribute");
                                        ui.strong("Type");
                                        ui.strong("Description");
                                        ui.end_row();
                                        for a in &elem.attrs {
                                            ui.monospace(
                                                RichText::new(&a.name)
                                                    .color(Color32::from_rgb(92, 224, 184)),
                                            );
                                            ui.monospace(
                                                RichText::new(&a.ty)
                                                    .color(Color32::from_rgb(148, 163, 184)),
                                            );
                                            ui.label(&a.desc);
                                            ui.end_row();
                                        }
                                    });
                            }

                            if !elem.example.is_empty() {
                                ui.add_space(8.0);
                                ui.strong("Example");
                                egui::Frame::new()
                                    .fill(Color32::from_rgb(15, 19, 27))
                                    .corner_radius(4.0)
                                    .inner_margin(6.0)
                                    .show(ui, |ui| {
                                        ui.monospace(&elem.example);
                                    });
                            }

                            if !elem.tips.is_empty() {
                                ui.add_space(8.0);
                                ui.strong("Tips");
                                for tip in &elem.tips {
                                    ui.label(format!("• {tip}"));
                                }
                            }
                        }
                        DocTarget::MakiClass { name } => {
                            let mdb = crate::docs_db::maki_db();
                            let Some(cls) = mdb.class(name) else {
                                ui.label(format!(
                                    "No MAKI class documentation found for '{name}'."
                                ));
                                return;
                            };
                            ui.horizontal_wrapped(|ui| {
                                ui.heading(&cls.name);
                                if let Some(p) = &cls.parent {
                                    if ui
                                        .small_button(format!("extends {p} >"))
                                        .on_hover_text(format!("Inspect parent class {p}"))
                                        .clicked()
                                    {
                                        next_target =
                                            Some(DocTarget::MakiClass { name: p.clone() });
                                    }
                                }
                                ui.monospace(
                                    RichText::new(format!("GUID: {}", cls.guid))
                                        .small()
                                        .color(Color32::from_rgb(122, 136, 154)),
                                );
                            });
                            if !cls.summary.is_empty() {
                                ui.add_space(4.0);
                                ui.label(&cls.summary);
                            }
                            ui.add_space(4.0);
                            ui.add(
                                egui::Hyperlink::from_label_and_url(
                                    RichText::new("Open Full MAKI API Reference >")
                                        .color(Color32::from_rgb(92, 224, 184)),
                                    "/walkit/skinning/modern/maki-reference/",
                                )
                                .open_in_new_tab(true),
                            )
                            .on_hover_text("Open MAKI API reference in a new browser tab");
                            if !cls.example.is_empty() {
                                ui.add_space(6.0);
                                ui.strong("Example");
                                egui::Frame::new()
                                    .fill(Color32::from_rgb(15, 19, 27))
                                    .corner_radius(4.0)
                                    .inner_margin(6.0)
                                    .show(ui, |ui| {
                                        ui.monospace(&cls.example);
                                    });
                            }
                            if !cls.events.is_empty() {
                                ui.add_space(8.0);
                                ui.strong(format!("Events ({})", cls.events.len()));
                                egui::Grid::new("maki_events_grid")
                                    .striped(true)
                                    .num_columns(2)
                                    .show(ui, |ui| {
                                        ui.strong("Signature");
                                        ui.strong("Description");
                                        ui.end_row();
                                        for e in &cls.events {
                                            ui.monospace(
                                                RichText::new(&e.sig)
                                                    .color(Color32::from_rgb(251, 191, 36)),
                                            );
                                            ui.label(&e.desc);
                                            ui.end_row();
                                        }
                                    });
                            }
                            if !cls.methods.is_empty() {
                                ui.add_space(8.0);
                                ui.strong(format!("Methods ({})", cls.methods.len()));
                                egui::Grid::new("maki_methods_grid")
                                    .striped(true)
                                    .num_columns(3)
                                    .show(ui, |ui| {
                                        ui.strong("Signature");
                                        ui.strong("Returns");
                                        ui.strong("Description");
                                        ui.end_row();
                                        for m in &cls.methods {
                                            ui.monospace(
                                                RichText::new(&m.sig)
                                                    .color(Color32::from_rgb(92, 224, 184)),
                                            );
                                            ui.monospace(
                                                RichText::new(&m.ret)
                                                    .color(Color32::from_rgb(147, 197, 253)),
                                            );
                                            ui.label(&m.desc);
                                            ui.end_row();
                                        }
                                    });
                            }
                        }
                    });
            });

        if !open {
            self.docs_modal = None;
        } else if let Some(nt) = next_target {
            self.docs_modal = Some(nt);
        }
    }

    fn ui_theme_editor_modal(&mut self, ctx: &egui::Context) {
        if !self.theme_editor_open || self.project.is_classic() {
            return;
        }
        let mut open = true;
        let existing_sets = self.project.list_gamma_sets();
        let mut apply_save = false;

        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.theme_editor_open = false;
            return;
        }
        let screen = ctx.screen_rect();
        let def_w = 580.0_f32.min((screen.width() - 32.0).max(340.0));
        let def_h = 520.0_f32.min((screen.height() - 80.0).max(300.0));
        egui::Window::new("Color Theme (<gammaset>) Editor")
            .id(egui::Id::new("theme_editor_modal_v4"))
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_size([def_w, def_h])
            .min_width(340.0)
            .min_height(260.0)
            .show(ctx, |ui| {
                egui::TopBottomPanel::top("theme_editor_top")
                    .frame(egui::Frame::NONE.inner_margin(egui::Margin {
                        left: 0,
                        right: 0,
                        top: 0,
                        bottom: 6,
                    }))
                    .show_inside(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                RichText::new("Existing:")
                                    .small()
                                    .color(Color32::from_rgb(138, 150, 168)),
                            );
                            for (name, groups) in &existing_sets {
                                let is_cur = self.theme_edit_name.eq_ignore_ascii_case(name);
                                if ui.selectable_label(is_cur, name).clicked() {
                                    self.theme_edit_name = name.clone();
                                    self.theme_edit_groups = groups.clone();
                                    if let Some(rt) = self.runtime.as_mut() {
                                        rt.select_color_theme(name);
                                        self.windows.clear();
                                    }
                                }
                            }
                            if ui.small_button("+ New Theme").clicked() {
                                self.theme_edit_name = format!("Theme {}", existing_sets.len() + 1);
                                if self.theme_edit_groups.is_empty() {
                                    self.theme_edit_groups = vec![
                                        ("Background".into(), 0, 0, 0, false),
                                        ("Display".into(), 0, 0, 0, false),
                                        ("Buttons".into(), 0, 0, 0, false),
                                        ("Text".into(), 0, 0, 0, false),
                                    ];
                                }
                            }
                        });
                        ui.add_space(4.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.label("Theme id:");
                            ui.add(
                                egui::TextEdit::singleline(&mut self.theme_edit_name)
                                    .desired_width(200.0),
                            );
                            if ui
                                .button(
                                    RichText::new("Save & Apply")
                                        .strong()
                                        .color(Color32::from_rgb(92, 224, 184)),
                                )
                                .clicked()
                            {
                                apply_save = true;
                            }
                            if ui.small_button("Copy XML").clicked() {
                                let mut xml =
                                    format!("<gammaset id=\"{}\">\n", self.theme_edit_name);
                                for (gid, r, g, b, gray) in &self.theme_edit_groups {
                                    if *gray {
                                        xml.push_str(&format!(
                                            "  <gammagroup id=\"{gid}\" value=\"{r},{g},{b}\" gray=\"1\" />\n"
                                        ));
                                    } else {
                                        xml.push_str(&format!(
                                            "  <gammagroup id=\"{gid}\" value=\"{r},{g},{b}\" />\n"
                                        ));
                                    }
                                }
                                xml.push_str("</gammaset>");
                                ui.ctx().copy_text(xml);
                            }
                        });
                    });

                egui::TopBottomPanel::bottom("theme_editor_bottom")
                    .frame(egui::Frame::NONE.inner_margin(egui::Margin {
                        left: 0,
                        right: 0,
                        top: 6,
                        bottom: 0,
                    }))
                    .show_inside(ui, |ui| {
                        ui.horizontal(|ui| {
                            let resp = ui.add(
                                egui::TextEdit::singleline(&mut self.theme_new_group)
                                    .hint_text("New gammagroup id...")
                                    .desired_width(200.0),
                            );
                            let enter = resp.lost_focus()
                                && ui.input(|i| i.key_pressed(egui::Key::Enter));
                            if (ui.small_button("+ Add Group").clicked() || enter)
                                && !self.theme_new_group.trim().is_empty()
                            {
                                self.theme_edit_groups.push((
                                    self.theme_new_group.trim().to_string(),
                                    0,
                                    0,
                                    0,
                                    false,
                                ));
                                self.theme_new_group.clear();
                            }
                        });
                    });

                egui::CentralPanel::default()
                    .frame(egui::Frame::NONE)
                    .show_inside(ui, |ui| {
                        egui::ScrollArea::vertical()
                            .id_salt("theme_groups_scroll")
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                let mut remove_idx = None;
                                let card_w = ui.available_width();
                                let inline_rgb = card_w >= 460.0;

                                for (idx, (gid, r, g, b, gray)) in
                                    self.theme_edit_groups.iter_mut().enumerate()
                                {
                                    egui::Frame::new()
                                        .fill(Color32::from_rgb(20, 25, 34))
                                        .stroke(Stroke::new(
                                            1.0_f32,
                                            Color32::from_rgb(36, 44, 58),
                                        ))
                                        .corner_radius(5.0)
                                        .inner_margin(egui::Margin::symmetric(8, 6))
                                        .show(ui, |ui| {
                                            ui.horizontal(|ui| {
                                                // Live tint swatch preview for this gammagroup
                                                let sr = (128 + (*r / 32)).clamp(0, 255) as u8;
                                                let sg = (128 + (*g / 32)).clamp(0, 255) as u8;
                                                let sb = (128 + (*b / 32)).clamp(0, 255) as u8;
                                                let swatch_col = if *gray {
                                                    let l = ((sr as u16 * 30
                                                        + sg as u16 * 59
                                                        + sb as u16 * 11)
                                                        / 100)
                                                        as u8;
                                                    Color32::from_rgb(l, l, l)
                                                } else {
                                                    Color32::from_rgb(sr, sg, sb)
                                                };
                                                let (sw_rect, _) = ui.allocate_exact_size(
                                                    Vec2::new(12.0, 12.0),
                                                    Sense::hover(),
                                                );
                                                ui.painter().rect_filled(sw_rect, 2.0, swatch_col);
                                                ui.painter().rect_stroke(
                                                    sw_rect,
                                                    2.0,
                                                    Stroke::new(
                                                        1.0_f32,
                                                        Color32::from_rgb(72, 84, 102),
                                                    ),
                                                    egui::StrokeKind::Inside,
                                                );

                                                ui.strong(
                                                    RichText::new(gid.as_str())
                                                        .monospace()
                                                        .color(Color32::from_rgb(92, 224, 184)),
                                                );

                                                ui.with_layout(
                                                    egui::Layout::right_to_left(
                                                        egui::Align::Center,
                                                    ),
                                                    |ui| {
                                                        if ui
                                                            .small_button("×")
                                                            .on_hover_text("Remove group")
                                                            .clicked()
                                                        {
                                                            remove_idx = Some(idx);
                                                        }
                                                        if ui.small_button("Reset").clicked() {
                                                            *r = 0;
                                                            *g = 0;
                                                            *b = 0;
                                                            *gray = false;
                                                        }
                                                        ui.checkbox(gray, "Gray");
                                                    },
                                                );
                                            });

                                            ui.add_space(3.0);

                                            if inline_rgb {
                                                let slider_w = ((card_w - 228.0) / 3.0)
                                                    .clamp(60.0, 180.0);
                                                ui.spacing_mut().slider_width = slider_w;
                                                ui.horizontal(|ui| {
                                                    ui.label(
                                                        RichText::new("R").strong().color(
                                                            Color32::from_rgb(248, 113, 113),
                                                        ),
                                                    );
                                                    ui.add(egui::Slider::new(r, -4096..=4096));
                                                    ui.add_space(4.0);
                                                    ui.label(
                                                        RichText::new("G").strong().color(
                                                            Color32::from_rgb(74, 222, 128),
                                                        ),
                                                    );
                                                    ui.add(egui::Slider::new(g, -4096..=4096));
                                                    ui.add_space(4.0);
                                                    ui.label(
                                                        RichText::new("B").strong().color(
                                                            Color32::from_rgb(96, 165, 250),
                                                        ),
                                                    );
                                                    ui.add(egui::Slider::new(b, -4096..=4096));
                                                });
                                            } else {
                                                ui.spacing_mut().slider_width =
                                                    (card_w - 116.0).max(90.0);
                                                ui.horizontal(|ui| {
                                                    ui.label(
                                                        RichText::new("R").strong().color(
                                                            Color32::from_rgb(248, 113, 113),
                                                        ),
                                                    );
                                                    ui.add(egui::Slider::new(r, -4096..=4096));
                                                });
                                                ui.horizontal(|ui| {
                                                    ui.label(
                                                        RichText::new("G").strong().color(
                                                            Color32::from_rgb(74, 222, 128),
                                                        ),
                                                    );
                                                    ui.add(egui::Slider::new(g, -4096..=4096));
                                                });
                                                ui.horizontal(|ui| {
                                                    ui.label(
                                                        RichText::new("B").strong().color(
                                                            Color32::from_rgb(96, 165, 250),
                                                        ),
                                                    );
                                                    ui.add(egui::Slider::new(b, -4096..=4096));
                                                });
                                            }
                                        });
                                    ui.add_space(4.0);
                                }
                                if let Some(i) = remove_idx {
                                    self.theme_edit_groups.remove(i);
                                }
                            });
                    });
            });

        if apply_save && !self.theme_edit_name.trim().is_empty() {
            let name = self.theme_edit_name.trim().to_string();
            match self
                .project
                .upsert_gamma_set(&name, &self.theme_edit_groups)
            {
                Ok(file) => {
                    if self.editor.active_path.eq_ignore_ascii_case(&file) {
                        if let Some(bytes) = self.project.files.get(&file) {
                            self.editor
                                .set_text_external(String::from_utf8_lossy(bytes).into_owned());
                        }
                    }
                    self.rebuild_runtime();
                    if let Some(rt) = self.runtime.as_mut() {
                        rt.select_color_theme(&name);
                        self.windows.clear();
                    }
                    self.status_text = format!("Saved <gammaset id=\"{name}\"> into {file}");
                }
                Err(e) => self.push_log("error", e),
            }
        }
        if !open {
            self.theme_editor_open = false;
        }
    }
}

impl eframe::App for StudioApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let now = Instant::now();
        let dt = now
            .duration_since(self.last_frame)
            .as_secs_f64()
            .clamp(0.0, 0.1);
        let dt_ms = dt * 1000.0;
        self.last_frame = now;
        self.elapsed_ms += dt_ms as i64;

        // Global Cmd/Ctrl+S (save & rebuild) and Cmd/Ctrl+Enter (rebuild)
        let global_build = ctx.input(|i| {
            i.modifiers.command
                && (i.key_pressed(egui::Key::S)
                    || (self.mode != WorkspaceMode::Code && i.key_pressed(egui::Key::Enter)))
        });
        if global_build {
            self.rebuild_runtime();
            self.persist_session_now();
        }

        // Poll Web CodeMirror 6 IDE state BEFORE UI & buttons run so edits/Cmd+S are instant
        #[cfg(target_arch = "wasm32")]
        {
            self.cm_frame_rect = None;
            self.cm_frame_jump = None;
            if let Some(cm) = wasm_cm_poll() {
                let text_changed = cm.text.is_some();
                self.editor.sync_from_codemirror(cm.text, cm.cursor);
                if text_changed {
                    self.mark_session_dirty();
                    self.refresh_project_ctx();
                }
                if let (Some(kind), Some(target)) = (cm.doc_kind, cm.doc_target) {
                    if kind == "xml" {
                        self.docs_modal = Some(DocTarget::ModernElement { tag: target });
                    } else if kind == "maki" {
                        self.docs_modal = Some(DocTarget::MakiClass { name: target });
                    }
                }
                if let Some(jfile) = cm.jump_file {
                    self.save_active_editor();
                    if let Some(bytes) = self.project.files.get(&jfile) {
                        let txt = String::from_utf8_lossy(bytes).into_owned();
                        self.editor.open(&jfile, txt, Some(cm.jump_line.max(1)));
                    }
                }
                if cm.run {
                    self.rebuild_runtime();
                    self.persist_session_now();
                }
            }
        }

        // Debounced cross-session auto-save (~1.2s after latest edit)
        if self.session_dirty && self.elapsed_ms - self.session_dirty_at_ms >= 1200 {
            self.persist_session_now();
        }

        self.player_state.borrow_mut().step(dt);
        self.handle_dropped_files(ctx);
        self.refresh_windows(ctx);

        self.ui_top_bar(ctx);

        match self.mode {
            WorkspaceMode::Inspect => self.ui_inspect_mode(ctx),
            WorkspaceMode::Code => self.ui_code_mode(ctx),
            WorkspaceMode::Paint => self.ui_paint_mode(ctx, dt_ms),
            WorkspaceMode::Debug => self.ui_debug_mode(ctx),
        }

        self.ui_docs_modal(ctx);
        self.ui_theme_editor_modal(ctx);
        self.ui_stage_context_menu(ctx);

        // Sync Web CodeMirror 6 overlay position, visibility, and content cleanly
        #[cfg(target_arch = "wasm32")]
        {
            let blocked_by_overlay = self.docs_modal.is_some()
                || self.theme_editor_open
                || ctx.memory(|m| m.any_popup_open());
            if self.mode == WorkspaceMode::Code && !blocked_by_overlay {
                if let Some(rect) = self.cm_frame_rect {
                    let need_push = self.editor.content_revision != self.cm_last_synced_rev
                        || self.editor.active_path != self.cm_last_synced_path;
                    let text_opt = need_push.then_some(self.editor.text.as_str());
                    wasm_cm_sync(
                        true,
                        rect,
                        &self.editor.active_path,
                        self.editor.content_revision,
                        text_opt,
                        self.cm_frame_jump,
                    );
                    if need_push {
                        self.cm_last_synced_rev = self.editor.content_revision;
                        self.cm_last_synced_path = self.editor.active_path.clone();
                    }
                } else {
                    wasm_cm_sync(false, Rect::NOTHING, "", 0, None, None);
                }
            } else {
                wasm_cm_sync(false, Rect::NOTHING, "", 0, None, None);
            }
        }

        // Mirror any egui `CopyText` output command to our HTTP-safe WASM clipboard helper
        #[cfg(target_arch = "wasm32")]
        {
            let copied: Vec<String> = ctx.output(|o| {
                o.commands
                    .iter()
                    .filter_map(|cmd| match cmd {
                        egui::OutputCommand::CopyText(t) if !t.is_empty() => Some(t.clone()),
                        _ => None,
                    })
                    .collect()
            });
            for txt in copied {
                wasm_clipboard_write(&txt);
            }
        }

        // Smooth 30fps updates while playing (for vis / timers / animated layers),
        // or lightweight CodeMirror sync heartbeat while in Code mode on Web
        if self.player_state.borrow().status == Status::Playing {
            ctx.request_repaint_after(std::time::Duration::from_millis(33));
        } else if self.session_dirty {
            ctx.request_repaint_after(std::time::Duration::from_millis(200));
        } else {
            #[cfg(target_arch = "wasm32")]
            if self.mode == WorkspaceMode::Code {
                ctx.request_repaint_after(std::time::Duration::from_millis(80));
            }
        }
    }
}

fn draw_tree_node(
    ui: &mut Ui,
    wid: WindowId,
    container_prefix: Option<&str>,
    node: &InspectNode,
    filter: &str,
    selected: &mut Option<(WindowId, usize)>,
) {
    let matches_self = filter.is_empty()
        || node.id.to_ascii_lowercase().contains(filter)
        || node.tag.to_ascii_lowercase().contains(filter)
        || node.class_name.to_ascii_lowercase().contains(filter)
        || container_prefix.is_some_and(|c| c.to_ascii_lowercase().contains(filter));
    let matches_child = node.children.iter().any(|c| node_matches(c, filter));
    if !matches_self && !matches_child {
        return;
    }

    let is_sel = *selected == Some((wid, node.obj_id));
    let base_label = if node.id.is_empty() {
        format!("<{}> ({})", node.tag, node.class_name)
    } else {
        format!("<{}> #{}", node.tag, node.id)
    };
    let label = match container_prefix {
        Some(c) if node.tag == "layout" => format!("[{c}] {base_label}"),
        _ => base_label,
    };
    let text = RichText::new(label)
        .monospace()
        .size(11.5)
        .color(if !node.visible {
            Color32::from_rgb(100, 110, 125)
        } else if is_sel {
            Color32::from_rgb(92, 224, 184)
        } else {
            Color32::from_rgb(216, 224, 234)
        });

    if node.children.is_empty() {
        if ui.selectable_label(is_sel, text).clicked() {
            *selected = Some((wid, node.obj_id));
        }
    } else {
        let header = egui::CollapsingHeader::new(text)
            .id_salt((wid.0, node.obj_id))
            .default_open(node.tag == "layout" || node.tag == "classicwindow" || !filter.is_empty())
            .show(ui, |ui| {
                for ch in &node.children {
                    draw_tree_node(ui, wid, None, ch, filter, selected);
                }
            });
        if header.header_response.clicked() {
            *selected = Some((wid, node.obj_id));
        }
    }
}

fn node_matches(node: &InspectNode, filter: &str) -> bool {
    node.id.to_ascii_lowercase().contains(filter)
        || node.tag.to_ascii_lowercase().contains(filter)
        || node.class_name.to_ascii_lowercase().contains(filter)
        || node.children.iter().any(|c| node_matches(c, filter))
}

fn draw_bounds_overlay(painter: &egui::Painter, origin: Pos2, node: &InspectNode, zoom: f32) {
    if !node.visible {
        return;
    }
    let r = Rect::from_min_size(
        origin + Vec2::new(node.rect.left as f32 * zoom, node.rect.top as f32 * zoom),
        Vec2::new(
            node.rect.width as f32 * zoom,
            node.rect.height as f32 * zoom,
        ),
    );
    painter.rect_stroke(
        r,
        0.0,
        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(45, 212, 191, 90)),
        egui::StrokeKind::Inside,
    );
    for ch in &node.children {
        draw_bounds_overlay(painter, origin, ch, zoom);
    }
}

// ---------------------------------------------------------------------------
// WASM Browser File Upload & Download Helpers

#[cfg(target_arch = "wasm32")]
fn trigger_wasm_download(filename: &str, bytes: &[u8]) {
    use wasm_bindgen::JsCast as _;
    let Some(win) = web_sys::window() else { return };
    let Some(doc) = win.document() else { return };
    let arr = js_sys::Uint8Array::from(bytes);
    let parts = js_sys::Array::of1(&arr.buffer());
    let opts = web_sys::BlobPropertyBag::new();
    opts.set_type("application/zip");
    let Ok(blob) = web_sys::Blob::new_with_u8_array_sequence_and_options(&parts, &opts) else {
        return;
    };
    let Ok(url) = web_sys::Url::create_object_url_with_blob(&blob) else {
        return;
    };
    if let Ok(el) = doc.create_element("a") {
        if let Ok(a) = el.dyn_into::<web_sys::HtmlAnchorElement>() {
            a.set_href(&url);
            a.set_download(filename);
            let _ = doc.body().map(|b| b.append_child(&a));
            a.click();
            a.remove();
        }
    }
    let _ = web_sys::Url::revoke_object_url(&url);
}

#[cfg(target_arch = "wasm32")]
fn spawn_wasm_file_picker(slot: PendingUpload) {
    use wasm_bindgen::closure::Closure;
    use wasm_bindgen::JsCast as _;

    let Some(win) = web_sys::window() else { return };
    let Some(doc) = win.document() else { return };
    let Ok(el) = doc.create_element("input") else {
        return;
    };
    let Ok(input) = el.dyn_into::<web_sys::HtmlInputElement>() else {
        return;
    };
    input.set_type("file");
    input.set_accept(".wal,.wsz,.zip,.png,.bmp,.cur,.ani,.txt,.xml,.m");
    input.style().set_property("display", "none").ok();

    let input_clone = input.clone();
    let onchange = Closure::once(move || {
        let Some(files) = input_clone.files() else {
            return;
        };
        let Some(file) = files.get(0) else { return };
        let name = file.name();
        let Ok(reader) = web_sys::FileReader::new() else {
            return;
        };
        let reader_clone = reader.clone();
        let onload = Closure::once(move || {
            if let Ok(res) = reader_clone.result() {
                let arr = js_sys::Uint8Array::new(&res);
                let mut vec = vec![0u8; arr.length() as usize];
                arr.copy_to(&mut vec);
                *slot.borrow_mut() = Some((name, vec));
            }
        });
        reader.set_onload(Some(onload.as_ref().unchecked_ref()));
        onload.forget();
        let _ = reader.read_as_array_buffer(&file);
        input_clone.remove();
    });
    input.set_onchange(Some(onchange.as_ref().unchecked_ref()));
    onchange.forget();
    let _ = doc.body().map(|b| b.append_child(&input));
    input.click();
}

// ---------------------------------------------------------------------------
// WASM IndexedDB Session Persistence & HTTP-Safe Clipboard Bridge

#[cfg(target_arch = "wasm32")]
fn wasm_session_save(name: &str, template: &str, mode: &str, active_file: &str, zip_bytes: &[u8]) {
    use wasm_bindgen::{JsCast as _, JsValue};
    let Some(win) = web_sys::window() else { return };
    let Ok(obj) = js_sys::Reflect::get(&win, &JsValue::from_str("__walkitSession")) else {
        return;
    };
    let Ok(func_val) = js_sys::Reflect::get(&obj, &JsValue::from_str("save")) else {
        return;
    };
    let Ok(func) = func_val.dyn_into::<js_sys::Function>() else {
        return;
    };
    let args = js_sys::Array::new();
    args.push(&JsValue::from_str(name));
    args.push(&JsValue::from_str(template));
    args.push(&JsValue::from_str(mode));
    args.push(&JsValue::from_str(active_file));
    args.push(&js_sys::Uint8Array::from(zip_bytes).into());
    let _ = func.apply(&obj, &args);
}

#[cfg(target_arch = "wasm32")]
fn wasm_session_clear() {
    use wasm_bindgen::{JsCast as _, JsValue};
    let Some(win) = web_sys::window() else { return };
    let Ok(obj) = js_sys::Reflect::get(&win, &JsValue::from_str("__walkitSession")) else {
        return;
    };
    let Ok(func_val) = js_sys::Reflect::get(&obj, &JsValue::from_str("clear")) else {
        return;
    };
    let Ok(func) = func_val.dyn_into::<js_sys::Function>() else {
        return;
    };
    let _ = func.call0(&obj);
}

#[cfg(target_arch = "wasm32")]
fn wasm_clipboard_write(text: &str) {
    use wasm_bindgen::{JsCast as _, JsValue};
    let Some(win) = web_sys::window() else { return };
    let Ok(obj) = js_sys::Reflect::get(&win, &JsValue::from_str("__walkitClipboard")) else {
        return;
    };
    let Ok(func_val) = js_sys::Reflect::get(&obj, &JsValue::from_str("writeText")) else {
        return;
    };
    let Ok(func) = func_val.dyn_into::<js_sys::Function>() else {
        return;
    };
    let _ = func.call1(&obj, &JsValue::from_str(text));
}

#[cfg(target_arch = "wasm32")]
struct CmPollResult {
    text: Option<String>,
    cursor: usize,
    run: bool,
    doc_kind: Option<String>,
    doc_target: Option<String>,
    jump_file: Option<String>,
    jump_line: usize,
}

#[cfg(target_arch = "wasm32")]
fn wasm_cm_sync(
    visible: bool,
    rect: Rect,
    path: &str,
    rev: u64,
    text: Option<&str>,
    jump_line: Option<usize>,
) {
    use wasm_bindgen::{JsCast as _, JsValue};
    let Some(win) = web_sys::window() else { return };
    let Ok(obj) = js_sys::Reflect::get(&win, &JsValue::from_str("__walkitCM")) else {
        return;
    };
    if obj.is_null() || obj.is_undefined() {
        return;
    }
    let Ok(func_val) = js_sys::Reflect::get(&obj, &JsValue::from_str("sync")) else {
        return;
    };
    let Ok(func) = func_val.dyn_into::<js_sys::Function>() else {
        return;
    };
    let args = js_sys::Array::new();
    args.push(&JsValue::from_bool(visible));
    args.push(&JsValue::from_f64(f64::from(rect.min.x)));
    args.push(&JsValue::from_f64(f64::from(rect.min.y)));
    args.push(&JsValue::from_f64(f64::from(rect.width())));
    args.push(&JsValue::from_f64(f64::from(rect.height())));
    args.push(&JsValue::from_str(path));
    args.push(&JsValue::from_f64(rev as f64));
    match text {
        Some(t) => args.push(&JsValue::from_str(t)),
        None => args.push(&JsValue::NULL),
    };
    args.push(&JsValue::from_f64(jump_line.unwrap_or(0) as f64));
    let _ = func.apply(&obj, &args);
}

#[cfg(target_arch = "wasm32")]
fn wasm_cm_poll() -> Option<CmPollResult> {
    use wasm_bindgen::{JsCast as _, JsValue};
    let win = web_sys::window()?;
    let obj = js_sys::Reflect::get(&win, &JsValue::from_str("__walkitCM")).ok()?;
    if obj.is_null() || obj.is_undefined() {
        return None;
    }
    let func_val = js_sys::Reflect::get(&obj, &JsValue::from_str("poll")).ok()?;
    let func = func_val.dyn_into::<js_sys::Function>().ok()?;
    let res = func.call0(&obj).ok()?;
    if res.is_null() || res.is_undefined() {
        return None;
    }
    let get_str = |k: &str| -> Option<String> {
        let v = js_sys::Reflect::get(&res, &JsValue::from_str(k)).ok()?;
        v.as_string().filter(|s| !s.is_empty())
    };
    let text = js_sys::Reflect::get(&res, &JsValue::from_str("text"))
        .ok()
        .and_then(|v| v.as_string());
    let cursor = js_sys::Reflect::get(&res, &JsValue::from_str("cursor"))
        .ok()
        .and_then(|v| v.as_f64())
        .unwrap_or(0.0) as usize;
    let run = js_sys::Reflect::get(&res, &JsValue::from_str("run"))
        .ok()
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let jump_line = js_sys::Reflect::get(&res, &JsValue::from_str("jumpLine"))
        .ok()
        .and_then(|v| v.as_f64())
        .unwrap_or(0.0) as usize;
    Some(CmPollResult {
        text,
        cursor,
        run,
        doc_kind: get_str("docKind"),
        doc_target: get_str("docTarget"),
        jump_file: get_str("jumpFile"),
        jump_line,
    })
}

// ---------------------------------------------------------------------------
// Native Desktop Session Persistence

#[cfg(not(target_arch = "wasm32"))]
#[derive(serde::Serialize, serde::Deserialize)]
struct NativeSessionMeta {
    name: String,
    template: String,
    mode: String,
    active_file: String,
}

#[cfg(not(target_arch = "wasm32"))]
fn native_session_paths() -> (std::path::PathBuf, std::path::PathBuf) {
    let dir = std::env::temp_dir().join("walkit-studio-session");
    (dir.join("session.zip"), dir.join("meta.json"))
}

#[cfg(not(target_arch = "wasm32"))]
fn save_native_session(
    name: &str,
    template: &str,
    mode: &str,
    active_file: &str,
    zip_bytes: &[u8],
) {
    let (zip_path, meta_path) = native_session_paths();
    if let Some(parent) = zip_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(&zip_path, zip_bytes);
    let meta = NativeSessionMeta {
        name: name.to_string(),
        template: template.to_string(),
        mode: mode.to_string(),
        active_file: active_file.to_string(),
    };
    if let Ok(json) = serde_json::to_string_pretty(&meta) {
        let _ = std::fs::write(&meta_path, json);
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn load_native_session() -> Option<(SkinProject, String, Option<String>, Option<String>)> {
    let (zip_path, meta_path) = native_session_paths();
    let zip_bytes = std::fs::read(&zip_path).ok()?;
    let meta_str = std::fs::read_to_string(&meta_path).ok()?;
    let meta: NativeSessionMeta = serde_json::from_str(&meta_str).ok()?;
    let proj = SkinProject::import_wal(&meta.name, &zip_bytes).ok()?;
    Some((
        proj,
        meta.template,
        (!meta.mode.is_empty()).then_some(meta.mode),
        (!meta.active_file.is_empty()).then_some(meta.active_file),
    ))
}

#[cfg(not(target_arch = "wasm32"))]
fn clear_native_session() {
    let (zip_path, meta_path) = native_session_paths();
    let _ = std::fs::remove_file(zip_path);
    let _ = std::fs::remove_file(meta_path);
}
