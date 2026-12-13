// SPDX-License-Identifier: GPL-3.0-or-later

//! Aseprite-inspired Pixel & Sprite Editor with seamless `@2x` / `1×` density pairing,
//! 60 fps live skin feedback, dual FG/BG colors, symmetry axes, marquee selection &
//! `<bitmap>` sheet region overlay, scroll-zoom/pan viewport, and keyboard shortcuts.

use egui::{
    Color32, ColorImage, Key, PointerButton, Pos2, Rect, RichText, Sense, Stroke, TextureHandle,
    TextureOptions, Ui, Vec2,
};
use walkit::draw::BitmapDef;

use crate::project::{
    base_1x_path, downsample_2x_to_1x, encode_image_for_path, hi_dpi_path, upscale_1x_to_2x,
    SkinProject,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaintTool {
    Pencil,
    Eraser,
    Fill,
    Line,
    Rect,
    Ellipse,
    Select,
    Eyedropper,
    Hand,
}

impl PaintTool {
    fn short_label(self) -> &'static str {
        match self {
            Self::Pencil => "B  Pencil",
            Self::Eraser => "E  Eraser",
            Self::Fill => "G  Bucket",
            Self::Line => "L  Line",
            Self::Rect => "U  Rect",
            Self::Ellipse => "O  Ellipse",
            Self::Select => "M  Select",
            Self::Eyedropper => "I  Pick",
            Self::Hand => "H  Pan",
        }
    }

    fn tooltip(self) -> &'static str {
        match self {
            Self::Pencil => "Pencil (B) — Left: FG color, Right: BG color, Alt+Click: Pick",
            Self::Eraser => "Eraser (E) — Paint transparent pixels (respects brush size)",
            Self::Fill => "Paint Bucket (G) — Flood fill (toggle Contiguous for global color swap)",
            Self::Line => "Line (L) — Drag to draw crisp pixel line",
            Self::Rect => "Rectangle (U) — Drag to draw outline or filled rectangle",
            Self::Ellipse => "Ellipse (O) — Drag to draw pixel circle/ellipse",
            Self::Select => {
                "Marquee Select (M) — Select region to clear, flip, crop, or Copy <bitmap>"
            }
            Self::Eyedropper => {
                "Eyedropper (I) — Sample color from sprite (or hold Alt with any tool)"
            }
            Self::Hand => "Pan Canvas (H) — Drag to pan (or Space+Drag / Middle-Drag anytime)",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DensityLayer {
    X1,
    X2,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrushShape {
    Square,
    Circle,
}

/// Signals returned by [`PixelPainter::ui`] each frame so the studio can hot-swap live skin
/// textures at 60 fps or rebuild the runtime when a new density file is generated.
#[derive(Default)]
pub struct PaintOutcome {
    /// Set when a full runtime rebuild + log message is needed (e.g. Generate @2x, manual Apply, Resize).
    pub rebuilt_msg: Option<String>,
    /// True whenever the active pixel buffer changed this frame (for instant live skin feedback).
    pub pixels_changed: bool,
    /// True when a stroke/fill/undo/redo finished and should also be persisted into `project.files`.
    pub commit_to_project: bool,
    /// Optional `(sheet_file, optional_zone_id)` to open in the studio's detailed reference modal.
    pub open_doc: Option<(String, Option<String>)>,
}

const DEFAULT_PALETTE: [Color32; 24] = [
    Color32::from_rgb(12, 14, 17),
    Color32::from_rgb(24, 28, 35),
    Color32::from_rgb(44, 52, 64),
    Color32::from_rgb(76, 88, 106),
    Color32::from_rgb(122, 136, 156),
    Color32::from_rgb(184, 196, 212),
    Color32::from_rgb(236, 242, 248),
    Color32::from_rgb(255, 255, 255),
    Color32::from_rgb(13, 148, 136),
    Color32::from_rgb(45, 212, 191),
    Color32::from_rgb(94, 234, 212),
    Color32::from_rgb(56, 189, 248),
    Color32::from_rgb(96, 165, 250),
    Color32::from_rgb(129, 140, 248),
    Color32::from_rgb(192, 132, 252),
    Color32::from_rgb(244, 114, 182),
    Color32::from_rgb(239, 68, 68),
    Color32::from_rgb(249, 115, 22),
    Color32::from_rgb(251, 191, 36),
    Color32::from_rgb(250, 204, 21),
    Color32::from_rgb(163, 230, 53),
    Color32::from_rgb(52, 211, 153),
    Color32::from_rgb(22, 163, 74),
    Color32::from_rgba_premultiplied(0, 0, 0, 0),
];

pub struct PixelPainter {
    /// Logical 1× asset path (e.g. `images/play.png`).
    pub base_path: String,
    pub density: DensityLayer,
    pub auto_sync_1x: bool,
    pub live_preview: bool,

    // Tools & brush options
    pub tool: PaintTool,
    pub fg_color: Color32,
    pub bg_color: Color32,
    pub brush_size: i32,
    pub brush_shape: BrushShape,
    pub shape_filled: bool,
    pub fill_contiguous: bool,
    pub mirror_x: bool,
    pub mirror_y: bool,

    // Viewport & overlays
    pub zoom: f32,
    pub pan: Vec2,
    needs_fit: bool,
    pub show_grid: bool,
    pub show_9slice: bool,
    pub show_bitmap_regions: bool,
    pub solo_selected_region: bool,
    pub slice_border: u32,

    // Canvas buffer
    pub w: u32,
    pub h: u32,
    pub rgba: Vec<u8>,
    pub dirty: bool,

    // Selection & clipboard (in canvas pixels)
    pub selection: Option<(i32, i32, i32, i32)>, // (x, y, w, h)
    clipboard: Option<(u32, u32, Vec<u8>)>,

    // Resize UI state
    resize_open: bool,
    resize_w: u32,
    resize_h: u32,

    // Classic Region Maker (region.txt chroma-key cutout generator)
    region_maker_open: bool,
    region_key_rgb: [u8; 3],
    region_tolerance: u8,
    region_preview_mask: bool,

    // Sheet <bitmap> / Classic region inspector & editor state
    selected_region_id: Option<String>,
    edit_region_id: String,
    edit_region_rect: (i32, i32, i32, i32), // 1× logical (x, y, w, h)
    hovered_region: Option<(String, i32, i32, i32, i32)>,
    focus_region_req: Option<(i32, i32, i32, i32)>, // canvas pixel rect to zoom+center onto

    // Palette
    custom_palette: Vec<Color32>,
    sprite_palette: Vec<Color32>,
    palette_dirty: bool,

    // History & stroke tracking
    undo_stack: Vec<(u32, u32, Vec<u8>)>,
    redo_stack: Vec<(u32, u32, Vec<u8>)>,
    last_removed_2x: Option<(String, Vec<u8>)>,
    drag_start: Option<(i32, i32)>,
    last_px: Option<(i32, i32)>,
    active_paint_rgba: Option<[u8; 4]>,
    stroke_snapshot: Option<(u32, u32, Vec<u8>)>,
    hover_px: Option<(i32, i32)>,

    // GPU texture cache
    texture: Option<TextureHandle>,
    tex_dirty: bool,
}

impl Default for PixelPainter {
    fn default() -> Self {
        Self {
            base_path: String::new(),
            density: DensityLayer::X2,
            auto_sync_1x: true,
            live_preview: true,
            tool: PaintTool::Pencil,
            fg_color: Color32::from_rgb(45, 212, 191),
            bg_color: Color32::TRANSPARENT,
            brush_size: 1,
            brush_shape: BrushShape::Square,
            shape_filled: false,
            fill_contiguous: true,
            mirror_x: false,
            mirror_y: false,
            zoom: 12.0,
            pan: Vec2::ZERO,
            needs_fit: true,
            show_grid: true,
            show_9slice: false,
            show_bitmap_regions: true,
            solo_selected_region: false,
            slice_border: 8,
            w: 0,
            h: 0,
            rgba: Vec::new(),
            dirty: false,
            selection: None,
            clipboard: None,
            resize_open: false,
            resize_w: 24,
            resize_h: 24,
            region_maker_open: false,
            region_key_rgb: [255, 0, 255],
            region_tolerance: 4,
            region_preview_mask: true,
            selected_region_id: None,
            edit_region_id: String::new(),
            edit_region_rect: (0, 0, 16, 16),
            hovered_region: None,
            focus_region_req: None,
            custom_palette: DEFAULT_PALETTE.to_vec(),
            sprite_palette: Vec::new(),
            palette_dirty: true,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            last_removed_2x: None,
            drag_start: None,
            last_px: None,
            active_paint_rgba: None,
            stroke_snapshot: None,
            hover_px: None,
            texture: None,
            tex_dirty: true,
        }
    }
}

impl PixelPainter {
    /// Clears all canvas state, dirty flags, undo history, and texture cache when switching projects.
    pub fn reset(&mut self) {
        self.base_path.clear();
        self.w = 0;
        self.h = 0;
        self.rgba.clear();
        self.dirty = false;
        self.selection = None;
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.last_removed_2x = None;
        self.selected_region_id = None;
        self.hovered_region = None;
        self.focus_region_req = None;
        self.resize_open = false;
        self.region_maker_open = false;
        self.region_preview_mask = false;
        self.texture = None;
        self.tex_dirty = true;
        self.palette_dirty = true;
        self.needs_fit = true;
        self.pan = Vec2::ZERO;
    }

    /// Selects a Classic zone or `<bitmap>` region by id (case-insensitive) if present in the open sheet.
    pub fn select_region_by_id(&mut self, bitmaps: &[BitmapDef], region_id: &str) {
        if region_id.is_empty() {
            return;
        }
        let base_norm = self.base_path.replace('\\', "/").to_ascii_lowercase();
        let matches: Vec<&BitmapDef> = bitmaps
            .iter()
            .filter(|b| b.file.replace('\\', "/").eq_ignore_ascii_case(&base_norm))
            .collect();
        let needle = region_id.to_ascii_lowercase();
        if let Some(found) = matches
            .iter()
            .find(|b| b.id.eq_ignore_ascii_case(region_id))
            .or_else(|| {
                matches
                    .iter()
                    .find(|b| b.id.to_ascii_lowercase().starts_with(&needle))
            })
        {
            let w = found.w.unwrap_or(self.w as i32);
            let h = found.h.unwrap_or(self.h as i32);
            self.selected_region_id = Some(found.id.to_string());
            self.edit_region_id = found.id.to_string();
            self.edit_region_rect = (found.x, found.y, w, h);
        }
    }

    /// Opens an image path (either `1×` or `@2x`) from `project`.
    pub fn open_from_project(&mut self, project: &SkinProject, path: &str) {
        let (base, want_2x) = match base_1x_path(path) {
            Some(b) => (b, true),
            None => (path.to_string(), false),
        };
        self.base_path = base.clone();
        let has_2x = hi_dpi_path(&base).is_some_and(|p| project.files.contains_key(&p));
        self.density = if want_2x || has_2x {
            DensityLayer::X2
        } else {
            DensityLayer::X1
        };
        self.selection = None;
        self.selected_region_id = None;
        self.hovered_region = None;
        self.needs_fit = true;
        self.pan = Vec2::ZERO;
        self.load_active_density(project);
    }

    pub fn active_path(&self) -> String {
        match self.density {
            DensityLayer::X1 => self.base_path.clone(),
            DensityLayer::X2 => {
                hi_dpi_path(&self.base_path).unwrap_or_else(|| self.base_path.clone())
            }
        }
    }

    fn load_active_density(&mut self, project: &SkinProject) {
        let path = self.active_path();
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.dirty = false;
        self.tex_dirty = true;
        self.palette_dirty = true;
        self.selection = None;

        if let Some(bytes) = project.files.get(&path) {
            if let Ok(img) = image::load_from_memory(bytes) {
                let rgba = img.to_rgba8();
                self.w = rgba.width();
                self.h = rgba.height();
                self.rgba = rgba.into_raw();
                self.resize_w = self.w;
                self.resize_h = self.h;
                return;
            }
        }
        self.w = 0;
        self.h = 0;
        self.rgba.clear();
    }

    fn rebuild_sprite_palette(&mut self) {
        self.sprite_palette.clear();
        for px in self.rgba.chunks_exact(4) {
            if px[3] == 0 {
                continue;
            }
            let c = Color32::from_rgba_unmultiplied(px[0], px[1], px[2], px[3]);
            if !self.sprite_palette.contains(&c) {
                self.sprite_palette.push(c);
                if self.sprite_palette.len() >= 24 {
                    break;
                }
            }
        }
        self.palette_dirty = false;
    }

    fn push_undo(&mut self, prev: (u32, u32, Vec<u8>)) {
        if self.undo_stack.len() >= 60 {
            self.undo_stack.remove(0);
        }
        self.undo_stack.push(prev);
        self.redo_stack.clear();
    }

    fn get_px(&self, x: i32, y: i32) -> Option<[u8; 4]> {
        if x < 0 || y < 0 || x >= self.w as i32 || y >= self.h as i32 {
            return None;
        }
        let i = ((y as u32 * self.w + x as u32) * 4) as usize;
        Some([
            self.rgba[i],
            self.rgba[i + 1],
            self.rgba[i + 2],
            self.rgba[i + 3],
        ])
    }

    fn in_selection(&self, x: i32, y: i32) -> bool {
        match self.selection {
            None => true,
            Some((sx, sy, sw, sh)) => x >= sx && y >= sy && x < sx + sw && y < sy + sh,
        }
    }

    fn plot_raw(&mut self, x: i32, y: i32, c: [u8; 4]) {
        if x < 0 || y < 0 || x >= self.w as i32 || y >= self.h as i32 {
            return;
        }
        if !self.in_selection(x, y) {
            return;
        }
        let i = ((y as u32 * self.w + x as u32) * 4) as usize;
        self.rgba[i..i + 4].copy_from_slice(&c);
        self.dirty = true;
        self.tex_dirty = true;
        self.palette_dirty = true;
    }

    fn stamp_brush_single(&mut self, cx: i32, cy: i32, c: [u8; 4]) {
        let sz = self.brush_size.clamp(1, 16);
        if sz == 1 {
            self.plot_raw(cx, cy, c);
            return;
        }
        let r0 = -(sz / 2);
        let r1 = r0 + sz - 1;
        let radius_sq = (sz as f32 * 0.5).powi(2);
        let center_off = (r0 + r1) as f32 * 0.5;
        for dy in r0..=r1 {
            for dx in r0..=r1 {
                if self.brush_shape == BrushShape::Circle {
                    let fx = dx as f32 - center_off;
                    let fy = dy as f32 - center_off;
                    if fx * fx + fy * fy > radius_sq + 0.15 {
                        continue;
                    }
                }
                self.plot_raw(cx + dx, cy + dy, c);
            }
        }
    }

    fn stamp_brush(&mut self, x: i32, y: i32, c: [u8; 4]) {
        self.stamp_brush_single(x, y, c);
        let mx = self.w as i32 - 1 - x;
        let my = self.h as i32 - 1 - y;
        if self.mirror_x {
            self.stamp_brush_single(mx, y, c);
        }
        if self.mirror_y {
            self.stamp_brush_single(x, my, c);
        }
        if self.mirror_x && self.mirror_y {
            self.stamp_brush_single(mx, my, c);
        }
    }

    fn draw_brush_line(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, c: [u8; 4]) {
        let mut x = x0;
        let mut y = y0;
        let dx = (x1 - x0).abs();
        let sx = if x0 < x1 { 1 } else { -1 };
        let dy = -(y1 - y0).abs();
        let sy = if y0 < y1 { 1 } else { -1 };
        let mut err = dx + dy;
        loop {
            self.stamp_brush(x, y, c);
            if x == x1 && y == y1 {
                break;
            }
            let e2 = 2 * err;
            if e2 >= dy {
                err += dy;
                x += sx;
            }
            if e2 <= dx {
                err += dx;
                y += sy;
            }
        }
    }

    fn draw_rect(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, c: [u8; 4], filled: bool) {
        let min_x = x0.min(x1);
        let max_x = x0.max(x1);
        let min_y = y0.min(y1);
        let max_y = y0.max(y1);
        if filled {
            for y in min_y..=max_y {
                for x in min_x..=max_x {
                    self.stamp_brush_single_1px_mirror(x, y, c);
                }
            }
        } else {
            for x in min_x..=max_x {
                self.stamp_brush(x, min_y, c);
                self.stamp_brush(x, max_y, c);
            }
            for y in min_y..=max_y {
                self.stamp_brush(min_x, y, c);
                self.stamp_brush(max_x, y, c);
            }
        }
    }

    fn stamp_brush_single_1px_mirror(&mut self, x: i32, y: i32, c: [u8; 4]) {
        self.plot_raw(x, y, c);
        let mx = self.w as i32 - 1 - x;
        let my = self.h as i32 - 1 - y;
        if self.mirror_x {
            self.plot_raw(mx, y, c);
        }
        if self.mirror_y {
            self.plot_raw(x, my, c);
        }
        if self.mirror_x && self.mirror_y {
            self.plot_raw(mx, my, c);
        }
    }

    fn draw_ellipse(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, c: [u8; 4], filled: bool) {
        let min_x = x0.min(x1);
        let max_x = x0.max(x1);
        let min_y = y0.min(y1);
        let max_y = y0.max(y1);
        let cx = (min_x + max_x) as f32 * 0.5;
        let cy = (min_y + max_y) as f32 * 0.5;
        let rx = ((max_x - min_x) as f32 * 0.5).max(0.5);
        let ry = ((max_y - min_y) as f32 * 0.5).max(0.5);

        if filled {
            for y in min_y..=max_y {
                for x in min_x..=max_x {
                    let nx = (x as f32 - cx) / rx;
                    let ny = (y as f32 - cy) / ry;
                    if nx * nx + ny * ny <= 1.0 + 0.08 {
                        self.stamp_brush_single_1px_mirror(x, y, c);
                    }
                }
            }
        } else {
            let steps = ((rx + ry) * 6.0).ceil().max(16.0) as i32;
            for i in 0..=steps {
                let a = (i as f32 / steps as f32) * std::f32::consts::TAU;
                let px = (cx + a.cos() * rx).round() as i32;
                let py = (cy + a.sin() * ry).round() as i32;
                self.stamp_brush(px, py, c);
            }
        }
    }

    fn flood_fill(&mut self, sx: i32, sy: i32, fill: [u8; 4]) {
        let Some(target) = self.get_px(sx, sy) else {
            return;
        };
        if target == fill {
            return;
        }
        if !self.fill_contiguous {
            for y in 0..self.h as i32 {
                for x in 0..self.w as i32 {
                    if self.in_selection(x, y) && self.get_px(x, y) == Some(target) {
                        self.plot_raw(x, y, fill);
                    }
                }
            }
            return;
        }
        let mut stack = vec![(sx, sy)];
        while let Some((x, y)) = stack.pop() {
            if !self.in_selection(x, y) || self.get_px(x, y) != Some(target) {
                continue;
            }
            self.plot_raw(x, y, fill);
            stack.push((x + 1, y));
            stack.push((x - 1, y));
            stack.push((x, y + 1));
            stack.push((x, y - 1));
        }
    }

    fn flip_horizontal(&mut self) {
        let (sx, sy, sw, sh) = self
            .selection
            .unwrap_or((0, 0, self.w as i32, self.h as i32));
        let snap = (self.w, self.h, self.rgba.clone());
        self.push_undo(snap);
        for y in sy..(sy + sh) {
            for dx in 0..(sw / 2) {
                let x1 = sx + dx;
                let x2 = sx + sw - 1 - dx;
                if let (Some(c1), Some(c2)) = (self.get_px(x1, y), self.get_px(x2, y)) {
                    self.plot_raw(x1, y, c2);
                    self.plot_raw(x2, y, c1);
                }
            }
        }
    }

    fn flip_vertical(&mut self) {
        let (sx, sy, sw, sh) = self
            .selection
            .unwrap_or((0, 0, self.w as i32, self.h as i32));
        let snap = (self.w, self.h, self.rgba.clone());
        self.push_undo(snap);
        for dy in 0..(sh / 2) {
            let y1 = sy + dy;
            let y2 = sy + sh - 1 - dy;
            for x in sx..(sx + sw) {
                if let (Some(c1), Some(c2)) = (self.get_px(x, y1), self.get_px(x, y2)) {
                    self.plot_raw(x, y1, c2);
                    self.plot_raw(x, y2, c1);
                }
            }
        }
    }

    fn rotate_90_cw(&mut self) {
        if self.w == 0 || self.h == 0 {
            return;
        }
        let snap = (self.w, self.h, self.rgba.clone());
        self.push_undo(snap);
        let (ow, oh) = (self.w, self.h);
        let nw = oh;
        let nh = ow;
        let mut next = vec![0u8; (nw * nh * 4) as usize];
        for y in 0..oh {
            for x in 0..ow {
                let src = ((y * ow + x) * 4) as usize;
                let nx = oh - 1 - y;
                let ny = x;
                let dst = ((ny * nw + nx) * 4) as usize;
                next[dst..dst + 4].copy_from_slice(&self.rgba[src..src + 4]);
            }
        }
        self.w = nw;
        self.h = nh;
        self.resize_w = nw;
        self.resize_h = nh;
        self.rgba = next;
        self.selection = None;
        self.dirty = true;
        self.tex_dirty = true;
    }

    fn nudge(&mut self, dx: i32, dy: i32) {
        let snap = (self.w, self.h, self.rgba.clone());
        self.push_undo(snap);
        let (sx, sy, sw, sh) = self
            .selection
            .unwrap_or((0, 0, self.w as i32, self.h as i32));
        let orig = self.rgba.clone();
        for y in sy..(sy + sh) {
            for x in sx..(sx + sw) {
                let src_x = sx + (x - sx - dx).rem_euclid(sw);
                let src_y = sy + (y - sy - dy).rem_euclid(sh);
                if src_x >= 0
                    && src_y >= 0
                    && src_x < self.w as i32
                    && src_y < self.h as i32
                    && x >= 0
                    && y >= 0
                    && x < self.w as i32
                    && y < self.h as i32
                {
                    let si = ((src_y as u32 * self.w + src_x as u32) * 4) as usize;
                    let di = ((y as u32 * self.w + x as u32) * 4) as usize;
                    self.rgba[di..di + 4].copy_from_slice(&orig[si..si + 4]);
                }
            }
        }
        self.dirty = true;
        self.tex_dirty = true;
    }

    fn clear_active_region(&mut self) {
        let snap = (self.w, self.h, self.rgba.clone());
        self.push_undo(snap);
        let (sx, sy, sw, sh) = self
            .selection
            .unwrap_or((0, 0, self.w as i32, self.h as i32));
        for y in sy..(sy + sh) {
            for x in sx..(sx + sw) {
                self.plot_raw(x, y, [0, 0, 0, 0]);
            }
        }
    }

    fn resize_canvas(&mut self, nw: u32, nh: u32) {
        let nw = nw.clamp(1, 2048);
        let nh = nh.clamp(1, 2048);
        if nw == self.w && nh == self.h {
            return;
        }
        let snap = (self.w, self.h, self.rgba.clone());
        self.push_undo(snap);
        let mut next = vec![0u8; (nw * nh * 4) as usize];
        let copy_w = self.w.min(nw);
        let copy_h = self.h.min(nh);
        for y in 0..copy_h {
            let src = (y * self.w * 4) as usize;
            let dst = (y * nw * 4) as usize;
            let len = (copy_w * 4) as usize;
            next[dst..dst + len].copy_from_slice(&self.rgba[src..src + len]);
        }
        self.w = nw;
        self.h = nh;
        self.rgba = next;
        self.selection = None;
        self.dirty = true;
        self.tex_dirty = true;
        self.needs_fit = true;
    }

    fn crop_to_selection(&mut self) -> bool {
        let Some((sx, sy, sw, sh)) = self.selection else {
            return false;
        };
        if sw <= 0 || sh <= 0 {
            return false;
        }
        let snap = (self.w, self.h, self.rgba.clone());
        self.push_undo(snap);
        let nw = sw as u32;
        let nh = sh as u32;
        let mut next = vec![0u8; (nw * nh * 4) as usize];
        for y in 0..sh {
            for x in 0..sw {
                if let Some(c) = self.get_px(sx + x, sy + y) {
                    let i = ((y as u32 * nw + x as u32) * 4) as usize;
                    next[i..i + 4].copy_from_slice(&c);
                }
            }
        }
        self.w = nw;
        self.h = nh;
        self.resize_w = nw;
        self.resize_h = nh;
        self.rgba = next;
        self.selection = None;
        self.dirty = true;
        self.tex_dirty = true;
        self.needs_fit = true;
        true
    }

    fn copy_selection(&mut self) {
        let (sx, sy, sw, sh) = self
            .selection
            .unwrap_or((0, 0, self.w as i32, self.h as i32));
        if sw <= 0 || sh <= 0 {
            return;
        }
        let mut buf = vec![0u8; (sw * sh * 4) as usize];
        for y in 0..sh {
            for x in 0..sw {
                if let Some(c) = self.get_px(sx + x, sy + y) {
                    let i = ((y * sw + x) * 4) as usize;
                    buf[i..i + 4].copy_from_slice(&c);
                }
            }
        }
        self.clipboard = Some((sw as u32, sh as u32, buf));
    }

    fn paste_clipboard(&mut self) -> bool {
        let Some((cw, ch, buf)) = self.clipboard.clone() else {
            return false;
        };
        let snap = (self.w, self.h, self.rgba.clone());
        self.push_undo(snap);
        let (ox, oy) = self.selection.map_or((0, 0), |(x, y, _, _)| (x, y));
        let prev_sel = self.selection.take();
        for y in 0..ch as i32 {
            for x in 0..cw as i32 {
                let i = ((y as u32 * cw + x as u32) * 4) as usize;
                if buf[i + 3] > 0 {
                    self.plot_raw(ox + x, oy + y, [buf[i], buf[i + 1], buf[i + 2], buf[i + 3]]);
                }
            }
        }
        self.selection = prev_sel.or(Some((ox, oy, cw as i32, ch as i32)));
        true
    }

    /// Commits current pixels to `project` (preserving BMP/PNG format and auto-syncing `1×` fallback).
    pub fn apply_to_project(&mut self, project: &mut SkinProject) -> Result<(), String> {
        if self.w == 0 || self.h == 0 {
            return Ok(());
        }
        let active = self.active_path();
        let encoded = encode_image_for_path(&active, self.w, self.h, &self.rgba)?;
        project.files.insert(active, encoded);

        if self.density == DensityLayer::X2 && self.auto_sync_1x {
            let (w1, h1, data1) = downsample_2x_to_1x(self.w, self.h, &self.rgba);
            let enc1 = encode_image_for_path(&self.base_path, w1, h1, &data1)?;
            project.files.insert(self.base_path.clone(), enc1);
        }
        self.dirty = false;
        Ok(())
    }

    /// Handles Aseprite-style single-key tool & edit shortcuts when no text input is focused.
    fn handle_shortcuts(&mut self, ctx: &egui::Context, out: &mut PaintOutcome) {
        if ctx.wants_keyboard_input() {
            return;
        }
        ctx.input(|i| {
            let cmd = i.modifiers.command || i.modifiers.ctrl;
            let shift = i.modifiers.shift;

            if cmd && i.key_pressed(Key::Z) {
                if shift {
                    if let Some(next) = self.redo_stack.pop() {
                        let cur = (self.w, self.h, std::mem::replace(&mut self.rgba, next.2));
                        self.w = next.0;
                        self.h = next.1;
                        self.undo_stack.push(cur);
                        self.dirty = true;
                        self.tex_dirty = true;
                        self.palette_dirty = true;
                        out.pixels_changed = true;
                        out.commit_to_project = true;
                    }
                } else if let Some(prev) = self.undo_stack.pop() {
                    let cur = (self.w, self.h, std::mem::replace(&mut self.rgba, prev.2));
                    self.w = prev.0;
                    self.h = prev.1;
                    self.redo_stack.push(cur);
                    self.dirty = true;
                    self.tex_dirty = true;
                    self.palette_dirty = true;
                    out.pixels_changed = true;
                    out.commit_to_project = true;
                }
                return;
            }
            if cmd && i.key_pressed(Key::Y) {
                if let Some(next) = self.redo_stack.pop() {
                    let cur = (self.w, self.h, std::mem::replace(&mut self.rgba, next.2));
                    self.w = next.0;
                    self.h = next.1;
                    self.undo_stack.push(cur);
                    self.dirty = true;
                    self.tex_dirty = true;
                    self.palette_dirty = true;
                    out.pixels_changed = true;
                    out.commit_to_project = true;
                }
                return;
            }
            if cmd && i.key_pressed(Key::C) {
                self.copy_selection();
                return;
            }
            if cmd && i.key_pressed(Key::V) {
                if self.paste_clipboard() {
                    out.pixels_changed = true;
                    out.commit_to_project = true;
                }
                return;
            }
            if cmd && i.key_pressed(Key::D) {
                self.selection = None;
                return;
            }
            if cmd {
                return;
            }

            if i.key_pressed(Key::B) {
                self.tool = PaintTool::Pencil;
            } else if i.key_pressed(Key::E) {
                self.tool = PaintTool::Eraser;
            } else if i.key_pressed(Key::G) {
                self.tool = PaintTool::Fill;
            } else if i.key_pressed(Key::L) {
                self.tool = PaintTool::Line;
            } else if i.key_pressed(Key::U) {
                self.tool = PaintTool::Rect;
            } else if i.key_pressed(Key::O) {
                self.tool = PaintTool::Ellipse;
            } else if i.key_pressed(Key::M) {
                self.tool = PaintTool::Select;
            } else if i.key_pressed(Key::I) {
                self.tool = PaintTool::Eyedropper;
            } else if i.key_pressed(Key::H) {
                self.tool = PaintTool::Hand;
            } else if i.key_pressed(Key::X) {
                std::mem::swap(&mut self.fg_color, &mut self.bg_color);
            } else if i.key_pressed(Key::OpenBracket) {
                self.brush_size = (self.brush_size - 1).max(1);
            } else if i.key_pressed(Key::CloseBracket) {
                self.brush_size = (self.brush_size + 1).min(16);
            } else if i.key_pressed(Key::Plus) || i.key_pressed(Key::Equals) {
                self.zoom = (self.zoom * 1.25).clamp(0.5, 96.0);
            } else if i.key_pressed(Key::Minus) {
                self.zoom = (self.zoom / 1.25).clamp(0.5, 96.0);
            } else if i.key_pressed(Key::Num0) {
                self.needs_fit = true;
                self.pan = Vec2::ZERO;
            } else if i.key_pressed(Key::Escape) {
                self.selection = None;
            } else if (i.key_pressed(Key::Delete) || i.key_pressed(Key::Backspace))
                && self.selection.is_some()
            {
                self.clear_active_region();
                out.pixels_changed = true;
                out.commit_to_project = true;
            }
        });
    }

    /// Draws the Aseprite-inspired Pixel Painter UI.
    pub fn ui(
        &mut self,
        ui: &mut Ui,
        project: &mut SkinProject,
        skin_bitmaps: &[BitmapDef],
    ) -> PaintOutcome {
        let mut out = PaintOutcome::default();

        if self.base_path.is_empty() {
            ui.centered_and_justified(|ui| {
                ui.label("Select any PNG sprite on the left (or click + New Sprite) to paint at 1× or @2x.");
            });
            return out;
        }

        self.handle_shortcuts(ui.ctx(), &mut out);
        if self.palette_dirty {
            self.rebuild_sprite_palette();
        }

        let hi_path = hi_dpi_path(&self.base_path);
        let has_1x = project.files.contains_key(&self.base_path);
        let has_2x = hi_path
            .as_ref()
            .is_some_and(|p| project.files.contains_key(p));
        let is_classic_skin = project.is_classic();

        // -------------------------------------------------------------------
        // Row 1: Asset Density & Live Skin Sync Bar
        ui.horizontal_wrapped(|ui| {
            ui.strong(&self.base_path);
            ui.separator();

            if is_classic_skin {
                ui.label(
                    RichText::new("Classic 1× BMP")
                        .small()
                        .monospace()
                        .color(Color32::from_rgb(92, 224, 184)),
                );
            } else {
                if ui
                    .selectable_label(
                        self.density == DensityLayer::X1,
                        if has_1x { "1× Fallback" } else { "1× (missing)" },
                    )
                    .clicked()
                {
                    self.density = DensityLayer::X1;
                    self.needs_fit = true;
                    self.load_active_density(project);
                }
                if ui
                    .selectable_label(
                        self.density == DensityLayer::X2,
                        if has_2x { "@2x HiDPI" } else { "@2x (none)" },
                    )
                    .on_hover_text("Edit the @2x high-DPI variant of this sprite (walkit extension; auto-syncs to 1× fallback)")
                    .clicked()
                {
                    self.density = DensityLayer::X2;
                    self.needs_fit = true;
                    self.load_active_density(project);
                }

                if !has_2x && has_1x {
                    if ui
                        .button("Generate @2x (2×)")
                        .on_hover_text("Create a crisp 2× HiDPI asset (name@2x.png) from the 1× sprite")
                        .clicked()
                    {
                        if let Some(b1) = project.files.get(&self.base_path) {
                            if let Ok(img) = image::load_from_memory(b1) {
                                let r = img.to_rgba8();
                                let (w2, h2, d2) = upscale_1x_to_2x(r.width(), r.height(), r.as_raw());
                                if let Some(hp) = hi_path.clone() {
                                    if let Ok(enc2) = encode_image_for_path(&hp, w2, h2, &d2) {
                                        project.files.insert(hp.clone(), enc2);
                                        self.last_removed_2x = None;
                                        self.density = DensityLayer::X2;
                                        self.needs_fit = true;
                                        self.load_active_density(project);
                                        out.rebuilt_msg = Some(format!("Generated {hp} ({w2}×{h2}) from 1×"));
                                    }
                                }
                            }
                        }
                    }
                    if let Some((ref removed_hp, _)) = self.last_removed_2x {
                        if hi_path.as_deref() == Some(removed_hp.as_str())
                            && ui
                                .small_button("Restore @2x")
                                .on_hover_text("Undo removing the @2x asset and restore it")
                                .clicked()
                        {
                            if let Some((hp, bytes)) = self.last_removed_2x.take() {
                                project.files.insert(hp.clone(), bytes);
                                self.density = DensityLayer::X2;
                                self.needs_fit = true;
                                self.load_active_density(project);
                                out.rebuilt_msg = Some(format!("Restored {hp}"));
                            }
                        }
                    }
                }

                if has_2x && has_1x
                    && ui
                        .small_button("Remove @2x")
                        .on_hover_text("Undo/remove this sprite's @2x asset and revert to 1× only (can be restored)")
                        .clicked()
                {
                    if let Some((hp, old_bytes)) = project.remove_hi_dpi(&self.base_path) {
                        self.last_removed_2x = Some((hp.clone(), old_bytes));
                        self.density = DensityLayer::X1;
                        self.needs_fit = true;
                        self.load_active_density(project);
                        out.rebuilt_msg = Some(format!("Removed {hp} (reverted to 1×)"));
                    }
                }

                if has_2x && !has_1x
                    && ui
                        .button("Generate 1× Fallback")
                        .on_hover_text("Downsample the @2x sprite into a Winamp 5-compatible 1× fallback image")
                        .clicked()
                {
                    if let Some(hp) = &hi_path {
                        if let Some(b2) = project.files.get(hp) {
                            if let Ok(img) = image::load_from_memory(b2) {
                                let r = img.to_rgba8();
                                let (w1, h1, d1) = downsample_2x_to_1x(r.width(), r.height(), r.as_raw());
                                if let Ok(enc1) = encode_image_for_path(&self.base_path, w1, h1, &d1) {
                                    project.files.insert(self.base_path.clone(), enc1);
                                    out.rebuilt_msg = Some(format!(
                                        "Generated 1× fallback {} ({w1}×{h1})",
                                        self.base_path
                                    ));
                                }
                            }
                        }
                    }
                }
            }

            ui.separator();
            ui.checkbox(&mut self.live_preview, "Live in Skin")
                .on_hover_text("Push every brushstroke directly into the live skin preview at 60 fps.");
            if !is_classic_skin {
                ui.checkbox(&mut self.auto_sync_1x, "Auto-sync 1×")
                    .on_hover_text("When editing @2x, automatically downsample into the 1× fallback PNG so Winamp 5 stays in sync.");
            }

            ui.separator();
            if !is_classic_skin {
                let copy_lbl = if self.selection.is_some() {
                    "Copy Selection <bitmap>"
                } else {
                    "Copy <bitmap>"
                };
                if ui
                    .button(copy_lbl)
                    .on_hover_text("Copy a ready-to-paste <bitmap .../> XML tag (cropped to current marquee selection if active)")
                    .clicked()
                {
                    let id = self
                        .base_path
                        .rsplit('/')
                        .next()
                        .unwrap_or("bmp")
                        .split('.')
                        .next()
                        .unwrap_or("bmp");
                    let div = if self.density == DensityLayer::X2 { 2 } else { 1 };
                    let snippet = if let Some((sx, sy, sw, sh)) = self.selection {
                        format!(
                            "<bitmap id=\"{id}.part\" file=\"{}\" x=\"{}\" y=\"{}\" w=\"{}\" h=\"{}\" />",
                            self.base_path,
                            sx / div,
                            sy / div,
                            (sw / div).max(1),
                            (sh / div).max(1)
                        )
                    } else {
                        format!("<bitmap id=\"{id}\" file=\"{}\" />", self.base_path)
                    };
                    ui.ctx().copy_text(snippet);
                }
            }
            let ext_tag = if self.base_path.to_ascii_lowercase().ends_with(".bmp") {
                "BMP"
            } else {
                "PNG"
            };
            let apply_lbl = if self.dirty {
                format!("Save {ext_tag} *")
            } else {
                format!("Save {ext_tag}")
            };
            if ui
                .button(apply_lbl)
                .on_hover_text("Encode and save this canvas back into the skin project and rebuild")
                .clicked()
            {
                match self.apply_to_project(project) {
                    Ok(()) => {
                        out.rebuilt_msg = Some(format!("Saved {} ({}×{})", self.active_path(), self.w, self.h));
                    }
                    Err(e) => out.rebuilt_msg = Some(format!("Save error: {e}")),
                }
            }
        });

        ui.separator();

        // -------------------------------------------------------------------
        // Row 2: Aseprite Context Options Bar (Brush, Symmetry, Transforms, View)
        ui.horizontal_wrapped(|ui| {
            // Undo / Redo
            if ui
                .add_enabled(!self.undo_stack.is_empty(), egui::Button::new("Undo"))
                .on_hover_text("Undo (Cmd/Ctrl+Z)")
                .clicked()
            {
                if let Some(prev) = self.undo_stack.pop() {
                    let cur = (self.w, self.h, std::mem::replace(&mut self.rgba, prev.2));
                    self.w = prev.0;
                    self.h = prev.1;
                    self.redo_stack.push(cur);
                    self.dirty = true;
                    self.tex_dirty = true;
                    self.palette_dirty = true;
                    out.pixels_changed = true;
                    out.commit_to_project = true;
                }
            }
            if ui
                .add_enabled(!self.redo_stack.is_empty(), egui::Button::new("Redo"))
                .on_hover_text("Redo (Cmd/Ctrl+Shift+Z)")
                .clicked()
            {
                if let Some(next) = self.redo_stack.pop() {
                    let cur = (self.w, self.h, std::mem::replace(&mut self.rgba, next.2));
                    self.w = next.0;
                    self.h = next.1;
                    self.undo_stack.push(cur);
                    self.dirty = true;
                    self.tex_dirty = true;
                    self.palette_dirty = true;
                    out.pixels_changed = true;
                    out.commit_to_project = true;
                }
            }

            ui.separator();

            // Context tool options
            match self.tool {
                PaintTool::Pencil | PaintTool::Eraser | PaintTool::Line => {
                    ui.label(RichText::new("Size:").small().color(Color32::from_rgb(138, 150, 168)));
                    ui.add(egui::DragValue::new(&mut self.brush_size).range(1..=16).suffix(" px"));
                    if ui
                        .selectable_label(self.brush_shape == BrushShape::Square, "Sq")
                        .on_hover_text("Square brush")
                        .clicked()
                    {
                        self.brush_shape = BrushShape::Square;
                    }
                    if ui
                        .selectable_label(self.brush_shape == BrushShape::Circle, "Rnd")
                        .on_hover_text("Round brush")
                        .clicked()
                    {
                        self.brush_shape = BrushShape::Circle;
                    }
                }
                PaintTool::Rect | PaintTool::Ellipse => {
                    ui.checkbox(&mut self.shape_filled, "Filled");
                    if !self.shape_filled {
                        ui.add(egui::DragValue::new(&mut self.brush_size).range(1..=8).prefix("stroke "));
                    }
                }
                PaintTool::Fill => {
                    ui.checkbox(&mut self.fill_contiguous, "Contiguous")
                        .on_hover_text("Uncheck to replace every matching pixel in the sprite (global color swap).");
                }
                PaintTool::Select => {
                    if ui.add_enabled(self.selection.is_some(), egui::Button::new("Clear")).clicked() {
                        self.clear_active_region();
                        out.pixels_changed = true;
                        out.commit_to_project = true;
                    }
                    if ui
                        .add_enabled(self.selection.is_some(), egui::Button::new("Crop"))
                        .clicked()
                        && self.crop_to_selection()
                    {
                        let _ = self.apply_to_project(project);
                        out.rebuilt_msg = Some(format!(
                            "Cropped {} to {}×{}",
                            self.active_path(),
                            self.w,
                            self.h
                        ));
                    }
                    if ui.button("Copy").clicked() {
                        self.copy_selection();
                    }
                    if ui
                        .add_enabled(self.clipboard.is_some(), egui::Button::new("Paste"))
                        .clicked()
                        && self.paste_clipboard()
                    {
                        out.pixels_changed = true;
                        out.commit_to_project = true;
                    }
                    if self.selection.is_some() && ui.button("Deselect").clicked() {
                        self.selection = None;
                    }
                }
                PaintTool::Eyedropper | PaintTool::Hand => {
                    ui.label(RichText::new(self.tool.tooltip()).small().color(Color32::from_rgb(138, 150, 168)));
                }
            }

            ui.separator();

            // Symmetry axes
            ui.toggle_value(&mut self.mirror_x, "Mirror X")
                .on_hover_text("Horizontal symmetry axis (great for buttons, sliders, and icons)");
            ui.toggle_value(&mut self.mirror_y, "Mirror Y")
                .on_hover_text("Vertical symmetry axis");

            ui.separator();

            // Quick sprite transforms
            if ui
                .small_button("Flip H")
                .on_hover_text("Flip sprite (or active marquee selection) horizontally")
                .clicked()
            {
                self.flip_horizontal();
                out.pixels_changed = true;
                out.commit_to_project = true;
            }
            if ui
                .small_button("Flip V")
                .on_hover_text("Flip sprite (or active marquee selection) vertically")
                .clicked()
            {
                self.flip_vertical();
                out.pixels_changed = true;
                out.commit_to_project = true;
            }
            if ui
                .small_button("Rot 90")
                .on_hover_text("Rotate entire sprite 90° clockwise")
                .clicked()
            {
                self.rotate_90_cw();
                let _ = self.apply_to_project(project);
                out.rebuilt_msg = Some(format!("Rotated {} to {}×{}", self.active_path(), self.w, self.h));
            }
            if ui.small_button("<").on_hover_text("Nudge pixels left 1px (wraps)").clicked() {
                self.nudge(-1, 0);
                out.pixels_changed = true;
                out.commit_to_project = true;
            }
            if ui.small_button(">").on_hover_text("Nudge pixels right 1px (wraps)").clicked() {
                self.nudge(1, 0);
                out.pixels_changed = true;
                out.commit_to_project = true;
            }
            if ui.small_button("^").on_hover_text("Nudge pixels up 1px (wraps)").clicked() {
                self.nudge(0, -1);
                out.pixels_changed = true;
                out.commit_to_project = true;
            }
            if ui.small_button("v").on_hover_text("Nudge pixels down 1px (wraps)").clicked() {
                self.nudge(0, 1);
                out.pixels_changed = true;
                out.commit_to_project = true;
            }
            ui.toggle_value(&mut self.resize_open, "Resize")
                .on_hover_text("Resize or crop the sprite canvas dimensions");

            ui.separator();

            // View & overlay toggles
            if ui.small_button("-").on_hover_text("Zoom out (-)").clicked() {
                self.zoom = (self.zoom / 1.25).clamp(0.5, 96.0);
            }
            ui.monospace(format!("{}%", (self.zoom * 100.0).round() as i32));
            if ui.small_button("+").on_hover_text("Zoom in (+)").clicked() {
                self.zoom = (self.zoom * 1.25).clamp(0.5, 96.0);
            }
            if ui.small_button("Fit").on_hover_text("Fit & center sprite in viewport (0)").clicked() {
                self.needs_fit = true;
                self.pan = Vec2::ZERO;
            }
            if ui.small_button("1:1").on_hover_text("Reset zoom to 100%").clicked() {
                self.zoom = 1.0;
                self.pan = Vec2::ZERO;
            }
            ui.checkbox(&mut self.show_grid, "Grid")
                .on_hover_text("Show pixel grid overlay when zoomed in");
            let zones_lbl = if project.is_classic() { "Zones" } else { "<bitmap>s" };
            ui.checkbox(&mut self.show_bitmap_regions, zones_lbl)
                .on_hover_text("Show or hide all sheet zone overlays.");
            if self.show_bitmap_regions {
                ui.checkbox(&mut self.solo_selected_region, "Only Selected")
                    .on_hover_text("Hide all other zone boxes except the currently selected zone.");
            }
            if !project.is_classic() {
                ui.checkbox(&mut self.show_9slice, "9-Slice")
                    .on_hover_text("Overlay 9-slice border guides and generate 9 <bitmap> crops + <grid> XML.");
                if self.show_9slice {
                    ui.add(egui::DragValue::new(&mut self.slice_border).range(1..=64).prefix("b:"));
                    if ui
                        .small_button("Generate 9-Slice XML")
                        .on_hover_text("Write 9 <bitmap> elements into XML and copy a ready-to-paste <grid> tag")
                        .clicked()
                    {
                        let mult = if self.density == DensityLayer::X2 { 2 } else { 1 };
                        let w_1x = (self.w as i32 / mult).max(1);
                        let h_1x = (self.h as i32 / mult).max(1);
                        let stem = self
                            .base_path
                            .rsplit('/')
                            .next()
                            .unwrap_or("panel")
                            .split('.')
                            .next()
                            .unwrap_or("panel");
                        match project.generate_9slice_xml(
                            &self.base_path,
                            stem,
                            w_1x,
                            h_1x,
                            self.slice_border as i32,
                        ) {
                            Ok(grid_xml) => {
                                ui.ctx().copy_text(grid_xml);
                                out.rebuilt_msg = Some(format!(
                                    "Generated 9 <bitmap>s for '{stem}' (b={}) & copied <grid> XML",
                                    self.slice_border
                                ));
                            }
                            Err(e) => {
                                out.rebuilt_msg = Some(format!("9-Slice error: {e}"));
                            }
                        }
                    }
                }
            }
            let classic_region_info = if project.is_classic() {
                crate::project::classic_region_section_for_file(&self.base_path)
            } else {
                None
            };
            if classic_region_info.is_some() {
                ui.separator();
                ui.toggle_value(&mut self.region_maker_open, "Region Maker")
                    .on_hover_text("Generate Classic region.txt cutouts from a chroma-key color (like Winamp Region Maker).");
            }
        });

        // Classic Region Maker strip (when editing main.bmp / eqmain.bmp / titlebar.bmp / eq_ex.bmp)
        if let Some((sec_name, cx, cy, cw, ch)) = if project.is_classic() && self.region_maker_open
        {
            crate::project::classic_region_section_for_file(&self.base_path)
        } else {
            None
        } {
            egui::Frame::new()
                .fill(Color32::from_rgb(20, 26, 36))
                .stroke(Stroke::new(1.0_f32, Color32::from_rgb(45, 212, 191)))
                .corner_radius(4.0)
                .inner_margin(egui::Margin::symmetric(8, 5))
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.strong(
                            RichText::new(format!("Region Maker [{sec_name}]"))
                                .color(Color32::from_rgb(92, 224, 184)),
                        );
                        ui.label(RichText::new("Key:").small());
                        let mut key_col = Color32::from_rgb(
                            self.region_key_rgb[0],
                            self.region_key_rgb[1],
                            self.region_key_rgb[2],
                        );
                        if ui.color_edit_button_srgba(&mut key_col).changed() {
                            self.region_key_rgb = [key_col.r(), key_col.g(), key_col.b()];
                        }
                        if ui
                            .small_button("Top-Left px")
                            .on_hover_text("Sample the top-left pixel of this window as the transparent chroma key")
                            .clicked()
                        {
                            if let Some(px) = self.get_px(cx as i32, cy as i32) {
                                self.region_key_rgb = [px[0], px[1], px[2]];
                            }
                        }
                        if ui.small_button("#FF00FF").clicked() {
                            self.region_key_rgb = [255, 0, 255];
                        }
                        if ui.small_button("#000000").clicked() {
                            self.region_key_rgb = [0, 0, 0];
                        }
                        if ui.small_button("Use BG").clicked() {
                            self.region_key_rgb = [self.bg_color.r(), self.bg_color.g(), self.bg_color.b()];
                        }
                        ui.add(
                            egui::DragValue::new(&mut self.region_tolerance)
                                .range(0..=64)
                                .prefix("Tol: "),
                        );
                        ui.checkbox(&mut self.region_preview_mask, "Preview Cutout");
                        if ui
                            .button(RichText::new("Generate region.txt").strong().color(Color32::from_rgb(92, 224, 184)))
                            .clicked()
                        {
                            let _ = self.apply_to_project(project);
                            let (count, body) = crate::project::generate_region_section_from_rgba(
                                &self.rgba,
                                self.w,
                                self.h,
                                (cx, cy, cw, ch),
                                self.region_key_rgb,
                                self.region_tolerance,
                            );
                            project.upsert_region_txt(sec_name, Some(&body));
                            out.rebuilt_msg = Some(format!(
                                "Generated region.txt [{sec_name}] ({count} merged rects)"
                            ));
                        }
                        if ui
                            .small_button("Clear Section")
                            .on_hover_text("Remove this window's cutout from region.txt (back to rectangle)")
                            .clicked()
                        {
                            project.upsert_region_txt(sec_name, None);
                            out.rebuilt_msg = Some(format!("Cleared region.txt [{sec_name}]"));
                        }
                    });
                });
        }

        // Optional inline canvas resize strip
        if self.resize_open {
            ui.horizontal(|ui| {
                ui.label("Canvas Size:");
                ui.add(
                    egui::DragValue::new(&mut self.resize_w)
                        .range(1..=2048)
                        .prefix("W: "),
                );
                ui.add(
                    egui::DragValue::new(&mut self.resize_h)
                        .range(1..=2048)
                        .prefix("H: "),
                );
                if ui.button("Apply Resize").clicked() {
                    self.resize_canvas(self.resize_w, self.resize_h);
                    let _ = self.apply_to_project(project);
                    self.resize_open = false;
                    out.rebuilt_msg = Some(format!(
                        "Resized {} to {}×{}",
                        self.active_path(),
                        self.w,
                        self.h
                    ));
                }
                if ui.button("Cancel").clicked() {
                    self.resize_open = false;
                }
            });
        }

        // Collect sheet <bitmap> / Classic slice regions for this file
        let is_classic = project.is_classic();
        let mult_i = if self.density == DensityLayer::X2 {
            2
        } else {
            1
        };
        let matching_regions: Vec<(String, i32, i32, i32, i32)> = skin_bitmaps
            .iter()
            .filter(|b| b.file.eq_ignore_ascii_case(&self.base_path))
            .map(|b| {
                let rw = b.w.unwrap_or((self.w as i32 / mult_i) - b.x).max(1);
                let rh = b.h.unwrap_or((self.h as i32 / mult_i) - b.y).max(1);
                (b.id.to_string(), b.x, b.y, rw, rh)
            })
            .collect();
        let has_sheet_regions = matching_regions.len() > 1
            || matching_regions.first().is_some_and(|(_, x, y, rw, rh)| {
                *x != 0
                    || *y != 0
                    || *rw != (self.w as i32 / mult_i)
                    || *rh != (self.h as i32 / mult_i)
            });

        // Interactive Regions Bar (shows yellow zone names, Fixed vs Editable XML, Mask & Zoom, & live XML editor)
        if self.show_bitmap_regions
            && (has_sheet_regions || (!is_classic && self.selection.is_some()))
        {
            ui.separator();
            egui::Frame::new()
                .fill(Color32::from_rgb(19, 23, 31))
                .inner_margin(egui::Margin::symmetric(6, 4))
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        let title = if is_classic {
                            format!("Classic Zones ({}):", matching_regions.len())
                        } else {
                            format!("<bitmap> Regions ({}):", matching_regions.len())
                        };
                        ui.label(RichText::new(title).small().strong().color(Color32::from_rgb(251, 191, 36)));
                        let sheet_doc_url = if is_classic {
                            crate::project::classic_zone_doc(&self.base_path, "").1
                        } else {
                            "/walkit/skinning/modern/xml-reference/#elements-elements"
                        };
                        if is_classic {
                            if ui
                                .small_button("? Info")
                                .on_hover_text("Open detailed sheet & zone reference inside studio")
                                .clicked()
                            {
                                out.open_doc = Some((self.base_path.clone(), self.selected_region_id.clone()));
                            }
                        } else if ui
                            .small_button("? Info")
                            .on_hover_text("Open <bitmap> reference inside studio")
                            .clicked()
                        {
                            out.open_doc = Some(("__modern__:bitmap".into(), None));
                        }
                        ui.add(
                            egui::Hyperlink::from_label_and_url(
                                RichText::new("Docs >").small().color(Color32::from_rgb(92, 224, 184)),
                                sheet_doc_url,
                            )
                            .open_in_new_tab(true),
                        )
                        .on_hover_text("Open documentation in a new browser tab");

                        for (id, x, y, rw, rh) in &matching_regions {
                            let is_sel = self.selected_region_id.as_deref() == Some(id.as_str());
                            let tip = if is_classic {
                                let (desc, _) = crate::project::classic_zone_doc(&self.base_path, id);
                                format!("{id} ({x},{y} {rw}×{rh})\n{desc}")
                            } else {
                                format!("{id}: x={x}, y={y}, w={rw}, h={rh}")
                            };
                            let resp = ui
                                .selectable_label(is_sel, RichText::new(id).monospace().size(10.5))
                                .on_hover_text(tip);
                            if resp.clicked() {
                                if is_sel {
                                    self.selected_region_id = None;
                                } else {
                                    self.selected_region_id = Some(id.clone());
                                    self.edit_region_id = id.clone();
                                    self.edit_region_rect = (*x, *y, *rw, *rh);
                                }
                            }
                        }

                        if !is_classic
                            && self.selection.is_some()
                            && ui.small_button("+ New <bitmap> from Sel").clicked()
                        {
                            if let Some((sx, sy, sw, sh)) = self.selection {
                                let stem = self
                                    .base_path
                                    .rsplit('/')
                                    .next()
                                    .unwrap_or("part")
                                    .split('.')
                                    .next()
                                    .unwrap_or("part");
                                let new_id = format!("{stem}.slice{}", matching_regions.len() + 1);
                                self.selected_region_id = Some(new_id.clone());
                                self.edit_region_id = new_id;
                                self.edit_region_rect = (
                                    sx / mult_i,
                                    sy / mult_i,
                                    (sw / mult_i).max(1),
                                    (sh / mult_i).max(1),
                                );
                            }
                        }
                    });

                    if let Some(sel_id) = self.selected_region_id.clone() {
                        ui.horizontal_wrapped(|ui| {
                            let (rx, ry, rw, rh) = self.edit_region_rect;
                            if is_classic {
                                ui.monospace(
                                    RichText::new(format!("{sel_id}  x={rx} y={ry} w={rw} h={rh}"))
                                        .size(11.0)
                                        .color(Color32::from_rgb(252, 211, 77)),
                                );
                                if ui
                                    .small_button("Mask & Zoom")
                                    .on_hover_text("Restrict painting strictly inside this zone and zoom into it.")
                                    .clicked()
                                {
                                    let r = (rx * mult_i, ry * mult_i, rw * mult_i, rh * mult_i);
                                    self.selection = Some(r);
                                    self.focus_region_req = Some(r);
                                }
                                if self.selection.is_some() && ui.small_button("Clear Mask").clicked() {
                                    self.selection = None;
                                }
                                if ui
                                    .small_button("? Details")
                                    .on_hover_text("Open full documentation for this zone & sheet")
                                    .clicked()
                                {
                                    out.open_doc = Some((self.base_path.clone(), Some(sel_id.clone())));
                                }
                                let (doc_text, doc_url) = crate::project::classic_zone_doc(&self.base_path, &sel_id);
                                ui.label(
                                    RichText::new(doc_text)
                                        .small()
                                        .color(Color32::from_rgb(176, 190, 210)),
                                );
                                ui.add(
                                    egui::Hyperlink::from_label_and_url(
                                        RichText::new("Read docs >").small().color(Color32::from_rgb(92, 224, 184)),
                                        doc_url,
                                    )
                                    .open_in_new_tab(true),
                                )
                                .on_hover_text("Open zone guide in a new browser tab");
                            } else {
                                ui.label(RichText::new("id:").small().color(Color32::from_rgb(138, 150, 168)));
                                ui.add(egui::TextEdit::singleline(&mut self.edit_region_id).desired_width(110.0));
                                ui.add(egui::DragValue::new(&mut self.edit_region_rect.0).range(0..=4096).prefix("x:"));
                                ui.add(egui::DragValue::new(&mut self.edit_region_rect.1).range(0..=4096).prefix("y:"));
                                ui.add(egui::DragValue::new(&mut self.edit_region_rect.2).range(1..=4096).prefix("w:"));
                                ui.add(egui::DragValue::new(&mut self.edit_region_rect.3).range(1..=4096).prefix("h:"));
                                if ui.small_button("Mask & Zoom").clicked() {
                                    let (ex, ey, ew, eh) = self.edit_region_rect;
                                    let r = (ex * mult_i, ey * mult_i, ew * mult_i, eh * mult_i);
                                    self.selection = Some(r);
                                    self.focus_region_req = Some(r);
                                }
                                if let Some((sx, sy, sw, sh)) = self.selection {
                                    if ui.small_button("From Sel").on_hover_text("Copy active Marquee selection into x/y/w/h").clicked() {
                                        self.edit_region_rect = (
                                            sx / mult_i,
                                            sy / mult_i,
                                            (sw / mult_i).max(1),
                                            (sh / mult_i).max(1),
                                        );
                                    }
                                }
                                if ui.button("Save <bitmap> to XML").clicked() && !self.edit_region_id.trim().is_empty() {
                                    let (ex, ey, ew, eh) = self.edit_region_rect;
                                    match project.upsert_bitmap_xml(
                                        self.edit_region_id.trim(),
                                        &self.base_path,
                                        ex,
                                        ey,
                                        ew,
                                        eh,
                                    ) {
                                        Ok(msg) => {
                                            self.selected_region_id = Some(self.edit_region_id.trim().to_string());
                                            out.rebuilt_msg = Some(msg);
                                        }
                                        Err(e) => out.rebuilt_msg = Some(e),
                                    }
                                }
                            }
                        });
                    }
                });
        }

        ui.separator();

        if self.w == 0 || self.h == 0 {
            ui.centered_and_justified(|ui| {
                ui.label("No image at this density yet. Use 'Generate @2x' or 'Generate 1× Fallback' above.");
            });
            return out;
        }

        // Rebuild GPU texture if pixels changed
        if self.tex_dirty {
            let color_img =
                ColorImage::from_rgba_unmultiplied([self.w as usize, self.h as usize], &self.rgba);
            self.texture = Some(ui.ctx().load_texture(
                "studio_paint_tex",
                color_img,
                TextureOptions::NEAREST,
            ));
            self.tex_dirty = false;
        }

        // -------------------------------------------------------------------
        // Main Aseprite Workspace: Left Tool/Palette Rail + Center Infinite Canvas + Status Bar
        let avail = ui.available_size();
        let status_h = 24.0;
        let work_h = (avail.y - status_h - 6.0).max(160.0);

        ui.allocate_ui_with_layout(
            Vec2::new(avail.x, work_h),
            egui::Layout::left_to_right(egui::Align::TOP),
            |ui| {
                // Left Tool & Palette Rail (Aseprite dock)
                let rail_w = 132.0;
                ui.allocate_ui_with_layout(
                    Vec2::new(rail_w, work_h),
                    egui::Layout::top_down(egui::Align::LEFT),
                    |ui| {
                        egui::ScrollArea::vertical()
                            .id_salt("paint_tool_rail")
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new("TOOLS")
                                        .small()
                                        .strong()
                                        .color(Color32::from_rgb(122, 136, 154)),
                                );
                                for t in [
                                    PaintTool::Pencil,
                                    PaintTool::Eraser,
                                    PaintTool::Fill,
                                    PaintTool::Line,
                                    PaintTool::Rect,
                                    PaintTool::Ellipse,
                                    PaintTool::Select,
                                    PaintTool::Eyedropper,
                                    PaintTool::Hand,
                                ] {
                                    let active = self.tool == t;
                                    let resp = ui
                                        .add_sized(
                                            Vec2::new(rail_w - 8.0, 22.0),
                                            egui::SelectableLabel::new(
                                                active,
                                                RichText::new(t.short_label())
                                                    .monospace()
                                                    .size(11.0),
                                            ),
                                        )
                                        .on_hover_text(t.tooltip());
                                    if resp.clicked() {
                                        self.tool = t;
                                    }
                                }

                                ui.add_space(8.0);
                                ui.separator();
                                ui.label(
                                    RichText::new("COLORS (L / R)")
                                        .small()
                                        .strong()
                                        .color(Color32::from_rgb(122, 136, 154)),
                                );

                                // Dual FG / BG swatches + Swap (X)
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new("FG").small().monospace());
                                    ui.color_edit_button_srgba(&mut self.fg_color);
                                    if ui
                                        .small_button("X")
                                        .on_hover_text("Swap FG / BG (X)")
                                        .clicked()
                                    {
                                        std::mem::swap(&mut self.fg_color, &mut self.bg_color);
                                    }
                                });
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new("BG").small().monospace());
                                    ui.color_edit_button_srgba(&mut self.bg_color);
                                    if ui
                                        .small_button("Clr")
                                        .on_hover_text("Set BG to transparent")
                                        .clicked()
                                    {
                                        self.bg_color = Color32::TRANSPARENT;
                                    }
                                });

                                // Quick Alpha slider for FG
                                let mut a = self.fg_color.a();
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new("α").small().monospace());
                                    if ui
                                        .add(egui::Slider::new(&mut a, 0..=255).show_value(true))
                                        .changed()
                                    {
                                        self.fg_color = Color32::from_rgba_unmultiplied(
                                            self.fg_color.r(),
                                            self.fg_color.g(),
                                            self.fg_color.b(),
                                            a,
                                        );
                                    }
                                });

                                // Sprite auto-extracted palette
                                if !self.sprite_palette.is_empty() {
                                    ui.add_space(6.0);
                                    ui.label(
                                        RichText::new(format!(
                                            "SPRITE ({})",
                                            self.sprite_palette.len()
                                        ))
                                        .small()
                                        .strong()
                                        .color(Color32::from_rgb(122, 136, 154)),
                                    );
                                    let sp = self.sprite_palette.clone();
                                    self.draw_swatch_grid(ui, &sp);
                                }

                                ui.add_space(6.0);
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new("PALETTE")
                                            .small()
                                            .strong()
                                            .color(Color32::from_rgb(122, 136, 154)),
                                    );
                                    if ui
                                        .small_button("+")
                                        .on_hover_text("Add FG color to palette")
                                        .clicked()
                                        && !self.custom_palette.contains(&self.fg_color)
                                    {
                                        self.custom_palette.push(self.fg_color);
                                    }
                                });
                                let pal = self.custom_palette.clone();
                                self.draw_swatch_grid(ui, &pal);
                            });
                    },
                );

                ui.separator();

                // Center Aseprite Viewport (scroll-zoom, Space/Middle pan, checkerboard, live cursor)
                let vp_size = Vec2::new((ui.available_width()).max(120.0), work_h);
                let (vp_rect, vp_resp) = ui.allocate_exact_size(vp_size, Sense::click_and_drag());
                let painter = ui.painter_at(vp_rect);

                // Auto-fit sprite nicely on first open / Fit button
                if self.needs_fit && self.w > 0 && self.h > 0 {
                    let pad = 36.0;
                    let zx = ((vp_rect.width() - pad) / self.w as f32).max(1.0);
                    let zy = ((vp_rect.height() - pad) / self.h as f32).max(1.0);
                    self.zoom = zx.min(zy).clamp(1.0, 28.0).floor().max(1.0);
                    self.pan = Vec2::ZERO;
                    self.needs_fit = false;
                }

                // Focus / Zoom onto a specific yellow region when "Mask & Zoom" was clicked
                if let Some((rx, ry, rw, rh)) = self.focus_region_req.take() {
                    if rw > 0 && rh > 0 {
                        let pad = 72.0;
                        let zx = ((vp_rect.width() - pad) / rw as f32).max(1.0);
                        let zy = ((vp_rect.height() - pad) / rh as f32).max(1.0);
                        let new_zoom = zx.min(zy).clamp(2.0, 24.0).floor().max(2.0);
                        self.zoom = new_zoom;
                        let rcx = rx as f32 + rw as f32 * 0.5;
                        let rcy = ry as f32 + rh as f32 * 0.5;
                        let scx = self.w as f32 * 0.5;
                        let scy = self.h as f32 * 0.5;
                        self.pan = Vec2::new((scx - rcx) * new_zoom, (scy - rcy) * new_zoom);
                    }
                }

                // Workspace dark backdrop
                painter.rect_filled(vp_rect, 4.0, Color32::from_rgb(13, 16, 21));

                // Two-finger touch pinch-to-zoom & pan (mobile / tablet / touchscreens)
                let multi_touch = ui.input(|i| i.multi_touch());
                let mut pinch_active = false;
                if let Some(mt) = multi_touch {
                    if vp_rect.contains(mt.center_pos) {
                        pinch_active = true;
                        // Undo any stray single-finger tap that landed just before the second finger
                        if let Some((ow, oh, orgba)) = self.stroke_snapshot.take() {
                            self.w = ow;
                            self.h = oh;
                            self.rgba = orgba;
                            self.tex_dirty = true;
                            self.last_px = None;
                            self.drag_start = None;
                            self.active_paint_rgba = None;
                            out.pixels_changed = true;
                        }
                        let old_zoom = self.zoom;
                        let new_zoom = (old_zoom * mt.zoom_delta).clamp(0.5, 96.0);
                        let center = vp_rect.center() + self.pan;
                        let rel = mt.center_pos - center;
                        self.pan -= rel * (new_zoom / old_zoom - 1.0);
                        self.pan += mt.translation_delta;
                        self.zoom = new_zoom;
                    }
                }

                // Trackpad pinch-to-zoom / Ctrl+Wheel zoom (anchored around cursor)
                // and two-finger trackpad scroll-to-pan (Figma / Photoshop style)
                if !pinch_active && vp_resp.hovered() {
                    let zoom_delta = ui.input(|i| i.zoom_delta());
                    if (zoom_delta - 1.0).abs() > 1e-4 {
                        let old_zoom = self.zoom;
                        let new_zoom = (old_zoom * zoom_delta).clamp(0.5, 96.0);
                        if let Some(mpos) = vp_resp.hover_pos() {
                            let center = vp_rect.center() + self.pan;
                            let rel = mpos - center;
                            self.pan -= rel * (new_zoom / old_zoom - 1.0);
                        }
                        self.zoom = new_zoom;
                    } else {
                        let scroll = ui.input(|i| i.smooth_scroll_delta);
                        if scroll.length_sq() > 0.25 {
                            self.pan += scroll;
                        }
                    }
                }

                // Space+Drag, Middle-Drag, Hand tool, or two-finger pinch panning
                let space_held = ui.input(|i| i.key_down(Key::Space));
                let middle_down = ui.input(|i| i.pointer.button_down(PointerButton::Middle));
                let is_panning =
                    self.tool == PaintTool::Hand || space_held || middle_down || pinch_active;
                if !pinch_active && is_panning && vp_resp.dragged() {
                    self.pan += ui.input(|i| i.pointer.delta());
                }

                let zoom = self.zoom;
                let sprite_size = Vec2::new(self.w as f32 * zoom, self.h as f32 * zoom);
                let sprite_rect = Rect::from_center_size(vp_rect.center() + self.pan, sprite_size);

                // Crisp two-tone Aseprite transparency checkerboard clipped to sprite_rect
                let check = (zoom.clamp(6.0, 16.0)).round();
                let vis = sprite_rect.intersect(vp_rect);
                if vis.is_positive() {
                    painter.rect_filled(vis, 0.0, Color32::from_rgb(28, 32, 40));
                    let cols = ((vis.width() / check).ceil() as i32) + 1;
                    let rows = ((vis.height() / check).ceil() as i32) + 1;
                    let ox = ((vis.left() - sprite_rect.left()) / check).floor() as i32;
                    let oy = ((vis.top() - sprite_rect.top()) / check).floor() as i32;
                    let light = Color32::from_rgb(38, 44, 54);
                    for r in 0..rows {
                        for c in 0..cols {
                            if (ox + c + oy + r) & 1 == 0 {
                                let x = sprite_rect.left() + (ox + c) as f32 * check;
                                let y = sprite_rect.top() + (oy + r) as f32 * check;
                                let cell = Rect::from_min_size(Pos2::new(x, y), Vec2::splat(check))
                                    .intersect(vis);
                                if cell.is_positive() {
                                    painter.rect_filled(cell, 0.0, light);
                                }
                            }
                        }
                    }
                }

                // Sprite image
                if let Some(tex) = &self.texture {
                    painter.image(
                        tex.id(),
                        sprite_rect,
                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                        Color32::WHITE,
                    );
                }

                // Pixel grid when zoomed in enough
                if self.show_grid && zoom >= 5.0 {
                    let stroke =
                        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 20));
                    for x in 0..=self.w {
                        let px = sprite_rect.left() + x as f32 * zoom;
                        if px >= vp_rect.left() && px <= vp_rect.right() {
                            painter.line_segment(
                                [Pos2::new(px, vis.top()), Pos2::new(px, vis.bottom())],
                                stroke,
                            );
                        }
                    }
                    for y in 0..=self.h {
                        let py = sprite_rect.top() + y as f32 * zoom;
                        if py >= vp_rect.top() && py <= vp_rect.bottom() {
                            painter.line_segment(
                                [Pos2::new(vis.left(), py), Pos2::new(vis.right(), py)],
                                stroke,
                            );
                        }
                    }
                }

                // Symmetry axis guides
                if self.mirror_x {
                    let mx = sprite_rect.center().x;
                    painter.line_segment(
                        [
                            Pos2::new(mx, sprite_rect.top()),
                            Pos2::new(mx, sprite_rect.bottom()),
                        ],
                        Stroke::new(1.5_f32, Color32::from_rgba_unmultiplied(192, 132, 252, 180)),
                    );
                }
                if self.mirror_y {
                    let my = sprite_rect.center().y;
                    painter.line_segment(
                        [
                            Pos2::new(sprite_rect.left(), my),
                            Pos2::new(sprite_rect.right(), my),
                        ],
                        Stroke::new(1.5_f32, Color32::from_rgba_unmultiplied(192, 132, 252, 180)),
                    );
                }

                // 9-Slice guides
                if self.show_9slice {
                    let b = (self.slice_border
                        * if self.density == DensityLayer::X2 {
                            2
                        } else {
                            1
                        })
                    .min(self.w / 2)
                    .min(self.h / 2) as f32;
                    let gs = Stroke::new(1.5_f32, Color32::from_rgb(45, 212, 191));
                    for gx in [
                        sprite_rect.left() + b * zoom,
                        sprite_rect.right() - b * zoom,
                    ] {
                        painter.line_segment(
                            [
                                Pos2::new(gx, sprite_rect.top()),
                                Pos2::new(gx, sprite_rect.bottom()),
                            ],
                            gs,
                        );
                    }
                    for gy in [
                        sprite_rect.top() + b * zoom,
                        sprite_rect.bottom() - b * zoom,
                    ] {
                        painter.line_segment(
                            [
                                Pos2::new(sprite_rect.left(), gy),
                                Pos2::new(sprite_rect.right(), gy),
                            ],
                            gs,
                        );
                    }
                }

                // Pixel coordinate converter (computed early so region hover works cleanly)
                let px_of = |pos: Pos2| -> (i32, i32) {
                    (
                        ((pos.x - sprite_rect.left()) / zoom).floor() as i32,
                        ((pos.y - sprite_rect.top()) / zoom).floor() as i32,
                    )
                };
                self.hover_px = vp_resp.hover_pos().map(px_of);

                // Skin XML <bitmap> / Classic slice region overlay
                self.hovered_region = None;
                if self.show_bitmap_regions && has_sheet_regions {
                    let mult = mult_i as f32;
                    let base_stroke =
                        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(251, 191, 36, 155));
                    let sel_stroke = Stroke::new(2.0_f32, Color32::from_rgb(251, 191, 36));

                    // Detect smallest region containing hovered pixel
                    if let Some((hx, hy)) = self.hover_px {
                        let lx = hx / mult_i;
                        let ly = hy / mult_i;
                        self.hovered_region = matching_regions
                            .iter()
                            .filter(|(_, x, y, rw, rh)| {
                                lx >= *x && ly >= *y && lx < x + rw && ly < y + rh
                            })
                            .min_by_key(|(_, _, _, rw, rh)| rw * rh)
                            .cloned();
                    }

                    let mut callout: Option<(Pos2, String)> = None;
                    for (id, x, y, rw, rh) in &matching_regions {
                        let is_sel = self.selected_region_id.as_deref() == Some(id.as_str());
                        if self.solo_selected_region && self.selected_region_id.is_some() && !is_sel
                        {
                            continue;
                        }
                        let is_hov = self
                            .hovered_region
                            .as_ref()
                            .is_some_and(|(hid, ..)| hid == id);

                        // Preview live-edited coords if this Modern <bitmap> is selected
                        let (dx, dy, dw, dh) = if is_sel && !is_classic {
                            self.edit_region_rect
                        } else {
                            (*x, *y, *rw, *rh)
                        };
                        let br = Rect::from_min_size(
                            sprite_rect.min
                                + Vec2::new(dx as f32 * mult * zoom, dy as f32 * mult * zoom),
                            Vec2::new(dw as f32 * mult * zoom, dh as f32 * mult * zoom),
                        );
                        if is_sel || is_hov {
                            painter.rect_filled(
                                br,
                                0.0,
                                Color32::from_rgba_unmultiplied(251, 191, 36, 36),
                            );
                            painter.rect_stroke(br, 0.0, sel_stroke, egui::StrokeKind::Inside);
                            let kind = if is_classic { "fixed" } else { "XML" };
                            let extra = if is_classic
                                && self.base_path.eq_ignore_ascii_case("genex.bmp")
                                && id == "palette.24"
                            {
                                self.hover_px
                                    .and_then(|(hx, hy)| {
                                        crate::project::genex_palette_slot_at(
                                            hx / mult_i,
                                            hy / mult_i,
                                        )
                                    })
                                    .map(|(idx, name)| format!(" · Slot #{idx}: {name}"))
                                    .unwrap_or_default()
                            } else {
                                String::new()
                            };
                            callout = Some((
                                Pos2::new(br.left(), (br.top() - 18.0).max(vp_rect.top() + 4.0)),
                                format!("{id} ({dx},{dy}) {dw}×{dh} [{kind}]{extra}"),
                            ));
                        } else {
                            painter.rect_stroke(br, 0.0, base_stroke, egui::StrokeKind::Inside);
                            if zoom >= 2.5 && br.height() >= 14.0 {
                                let g = painter.layout_no_wrap(
                                    id.clone(),
                                    egui::FontId::monospace(9.5),
                                    Color32::from_rgb(251, 191, 36),
                                );
                                if br.width() >= g.size().x + 6.0 && br.height() >= g.size().y + 4.0
                                {
                                    painter.galley(br.min + Vec2::new(3.0, 2.0), g, Color32::WHITE);
                                }
                            }
                        }
                    }

                    // Draw crisp floating label pill for hovered / selected zone at ANY zoom level
                    if let Some((pos, label)) = callout {
                        let galley = painter.layout_no_wrap(
                            label,
                            egui::FontId::monospace(10.5),
                            Color32::from_rgb(254, 240, 138),
                        );
                        let pill = Rect::from_min_size(pos, galley.size() + Vec2::new(10.0, 4.0));
                        painter.rect_filled(
                            pill,
                            3.0,
                            Color32::from_rgba_unmultiplied(15, 19, 27, 235),
                        );
                        painter.rect_stroke(
                            pill,
                            3.0,
                            Stroke::new(1.0_f32, Color32::from_rgb(251, 191, 36)),
                            egui::StrokeKind::Inside,
                        );
                        painter.galley(pos + Vec2::new(5.0, 2.0), galley, Color32::WHITE);
                    }
                }

                // Live Classic Region Maker cutout preview overlay (red tint over pixels that will be cut away)
                if project.is_classic() && self.region_maker_open && self.region_preview_mask {
                    if let Some((_, cx, cy, cw, ch)) =
                        crate::project::classic_region_section_for_file(&self.base_path)
                    {
                        let tol = i32::from(self.region_tolerance);
                        let kr = i32::from(self.region_key_rgb[0]);
                        let kg = i32::from(self.region_key_rgb[1]);
                        let kb = i32::from(self.region_key_rgb[2]);
                        let cut_fill = Color32::from_rgba_unmultiplied(239, 68, 68, 125);
                        let max_x = (cx + cw).min(self.w);
                        let max_y = (cy + ch).min(self.h);
                        for y in cy..max_y {
                            let mut x = cx;
                            while x < max_x {
                                let is_cut = |px_x: u32| -> bool {
                                    let idx = ((y * self.w + px_x) * 4) as usize;
                                    if idx + 3 >= self.rgba.len() || self.rgba[idx + 3] == 0 {
                                        return true;
                                    }
                                    (i32::from(self.rgba[idx]) - kr).abs() <= tol
                                        && (i32::from(self.rgba[idx + 1]) - kg).abs() <= tol
                                        && (i32::from(self.rgba[idx + 2]) - kb).abs() <= tol
                                };
                                while x < max_x && !is_cut(x) {
                                    x += 1;
                                }
                                let start = x;
                                while x < max_x && is_cut(x) {
                                    x += 1;
                                }
                                if x > start {
                                    let r = Rect::from_min_size(
                                        sprite_rect.min
                                            + Vec2::new(start as f32 * zoom, y as f32 * zoom),
                                        Vec2::new((x - start) as f32 * zoom, zoom),
                                    )
                                    .intersect(vp_rect);
                                    if r.is_positive() {
                                        painter.rect_filled(r, 0.0, cut_fill);
                                    }
                                }
                            }
                        }
                    }
                }

                // Active marquee selection overlay
                if let Some((sx, sy, sw, sh)) = self.selection {
                    let sr = Rect::from_min_size(
                        sprite_rect.min + Vec2::new(sx as f32 * zoom, sy as f32 * zoom),
                        Vec2::new(sw as f32 * zoom, sh as f32 * zoom),
                    );
                    painter.rect_filled(sr, 0.0, Color32::from_rgba_unmultiplied(56, 189, 248, 28));
                    painter.rect_stroke(
                        sr,
                        0.0,
                        Stroke::new(1.5_f32, Color32::from_rgb(56, 189, 248)),
                        egui::StrokeKind::Outside,
                    );
                }

                // Sprite outer frame
                painter.rect_stroke(
                    sprite_rect,
                    0.0,
                    Stroke::new(1.0_f32, Color32::from_rgb(76, 90, 110)),
                    egui::StrokeKind::Outside,
                );

                // Hover cursor + brush footprint preview
                if !is_panning {
                    if let Some((hx, hy)) = self.hover_px {
                        if hx >= 0 && hy >= 0 && hx < self.w as i32 && hy < self.h as i32 {
                            let sz = match self.tool {
                                PaintTool::Pencil | PaintTool::Eraser | PaintTool::Line => {
                                    self.brush_size.clamp(1, 16)
                                }
                                _ => 1,
                            };
                            let r0 = -(sz / 2);
                            let hr = Rect::from_min_size(
                                sprite_rect.min
                                    + Vec2::new((hx + r0) as f32 * zoom, (hy + r0) as f32 * zoom),
                                Vec2::splat(sz as f32 * zoom),
                            );
                            painter.rect_stroke(
                                hr,
                                0.0,
                                Stroke::new(
                                    1.25_f32,
                                    Color32::from_rgba_unmultiplied(255, 255, 255, 210),
                                ),
                                egui::StrokeKind::Outside,
                            );
                        }
                    }
                }

                // -----------------------------------------------------------
                // Painting / Selection Pointer Input (Left = FG, Right = BG, Alt = Pick)
                if !is_panning {
                    let alt_held = ui.input(|i| i.modifiers.alt);
                    let right_pressed = ui.input(|i| i.pointer.secondary_pressed());
                    let right_down = ui.input(|i| i.pointer.secondary_down());
                    let left_pressed = ui.input(|i| i.pointer.primary_pressed());
                    let left_down = ui.input(|i| i.pointer.primary_down());
                    let released = ui
                        .input(|i| i.pointer.primary_released() || i.pointer.secondary_released());

                    let pos_opt = vp_resp
                        .interact_pointer_pos()
                        .or_else(|| vp_resp.hover_pos());

                    if (left_pressed || right_pressed) && vp_resp.hovered() {
                        if let Some(pos) = pos_opt {
                            let (x, y) = px_of(pos);
                            let using_right = right_pressed && !left_pressed;
                            let paint_rgba = if self.tool == PaintTool::Eraser {
                                [0, 0, 0, 0]
                            } else if using_right {
                                self.bg_color.to_array()
                            } else {
                                self.fg_color.to_array()
                            };
                            self.active_paint_rgba = Some(paint_rgba);

                            if alt_held || self.tool == PaintTool::Eyedropper {
                                if let Some(c) = self.get_px(x, y) {
                                    let col =
                                        Color32::from_rgba_unmultiplied(c[0], c[1], c[2], c[3]);
                                    if using_right {
                                        self.bg_color = col;
                                    } else {
                                        self.fg_color = col;
                                    }
                                }
                            } else {
                                match self.tool {
                                    PaintTool::Fill => {
                                        let snap = (self.w, self.h, self.rgba.clone());
                                        self.push_undo(snap);
                                        self.flood_fill(x, y, paint_rgba);
                                        out.pixels_changed = true;
                                        out.commit_to_project = true;
                                    }
                                    PaintTool::Pencil | PaintTool::Eraser => {
                                        self.stroke_snapshot =
                                            Some((self.w, self.h, self.rgba.clone()));
                                        self.stamp_brush(x, y, paint_rgba);
                                        self.last_px = Some((x, y));
                                        out.pixels_changed = true;
                                    }
                                    PaintTool::Line | PaintTool::Rect | PaintTool::Ellipse => {
                                        self.stroke_snapshot =
                                            Some((self.w, self.h, self.rgba.clone()));
                                        self.drag_start = Some((x, y));
                                    }
                                    PaintTool::Select => {
                                        self.drag_start = Some((x, y));
                                        let cx = x.clamp(0, self.w as i32 - 1);
                                        let cy = y.clamp(0, self.h as i32 - 1);
                                        self.selection = Some((cx, cy, 1, 1));
                                    }
                                    PaintTool::Eyedropper | PaintTool::Hand => {}
                                }
                            }
                        }
                    } else if (left_down || right_down)
                        && (self.stroke_snapshot.is_some()
                            || (self.tool == PaintTool::Select && self.drag_start.is_some()))
                    {
                        if let Some(pos) = pos_opt {
                            let (x, y) = px_of(pos);
                            let paint_rgba = self
                                .active_paint_rgba
                                .unwrap_or_else(|| self.fg_color.to_array());
                            match self.tool {
                                PaintTool::Pencil | PaintTool::Eraser => {
                                    let (lx, ly) = self.last_px.unwrap_or((x, y));
                                    if (lx, ly) != (x, y) {
                                        self.draw_brush_line(lx, ly, x, y, paint_rgba);
                                        self.last_px = Some((x, y));
                                        out.pixels_changed = true;
                                    }
                                }
                                PaintTool::Line | PaintTool::Rect | PaintTool::Ellipse => {
                                    if let (Some((sx, sy)), Some((_, _, snap))) =
                                        (self.drag_start, &self.stroke_snapshot)
                                    {
                                        self.rgba = snap.clone();
                                        match self.tool {
                                            PaintTool::Line => {
                                                self.draw_brush_line(sx, sy, x, y, paint_rgba)
                                            }
                                            PaintTool::Rect => self.draw_rect(
                                                sx,
                                                sy,
                                                x,
                                                y,
                                                paint_rgba,
                                                self.shape_filled,
                                            ),
                                            PaintTool::Ellipse => self.draw_ellipse(
                                                sx,
                                                sy,
                                                x,
                                                y,
                                                paint_rgba,
                                                self.shape_filled,
                                            ),
                                            _ => {}
                                        }
                                        out.pixels_changed = true;
                                    }
                                }
                                PaintTool::Select => {
                                    if let Some((sx, sy)) = self.drag_start {
                                        let x0 = sx.min(x).clamp(0, self.w as i32 - 1);
                                        let y0 = sy.min(y).clamp(0, self.h as i32 - 1);
                                        let x1 = sx.max(x).clamp(0, self.w as i32 - 1);
                                        let y1 = sy.max(y).clamp(0, self.h as i32 - 1);
                                        self.selection = Some((
                                            x0,
                                            y0,
                                            (x1 - x0 + 1).max(1),
                                            (y1 - y0 + 1).max(1),
                                        ));
                                    }
                                }
                                _ => {}
                            }
                        }
                    }

                    if released {
                        if let Some(snap) = self.stroke_snapshot.take() {
                            if snap.2 != self.rgba {
                                self.push_undo(snap);
                                out.pixels_changed = true;
                                out.commit_to_project = true;
                            }
                        }
                        self.drag_start = None;
                        self.last_px = None;
                        self.active_paint_rgba = None;
                    }
                }
            },
        );

        // -------------------------------------------------------------------
        // Bottom Aseprite Status Bar
        ui.separator();
        ui.horizontal(|ui| {
            if let Some((hx, hy)) = self.hover_px {
                if let Some(c) = self.get_px(hx, hy) {
                    ui.monospace(
                        RichText::new(format!(
                            "x:{hx} y:{hy}  #{:02X}{:02X}{:02X} α={}",
                            c[0], c[1], c[2], c[3]
                        ))
                        .size(11.0)
                        .color(Color32::from_rgb(147, 197, 253)),
                    );
                } else {
                    ui.monospace(RichText::new(format!("x:{hx} y:{hy}")).size(11.0).color(Color32::from_rgb(100, 116, 139)));
                }
            } else {
                ui.monospace(RichText::new("Pinch / Ctrl+Wheel: zoom · 2-finger / Space+Drag: pan · Right-click: BG · Alt: pick").size(10.5).color(Color32::from_rgb(100, 116, 139)));
            }

            if let Some((ref id, rx, ry, rw, rh)) = self.hovered_region {
                ui.separator();
                ui.monospace(
                    RichText::new(format!("Zone: {id} ({rx},{ry}) {rw}×{rh}"))
                        .size(11.0)
                        .color(Color32::from_rgb(251, 191, 36)),
                );
            }

            if let Some((sx, sy, sw, sh)) = self.selection {
                ui.separator();
                ui.monospace(
                    RichText::new(format!("Sel: ({sx},{sy}) {sw}×{sh}"))
                        .size(11.0)
                        .color(Color32::from_rgb(56, 189, 248)),
                );
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.monospace(
                    RichText::new(format!(
                        "{}×{} px · {}%",
                        self.w,
                        self.h,
                        (self.zoom * 100.0).round() as i32
                    ))
                    .size(11.0)
                    .color(Color32::from_rgb(148, 163, 184)),
                );
            });
        });

        out
    }

    fn draw_swatch_grid(&mut self, ui: &mut Ui, colors: &[Color32]) {
        let cols = 6;
        let sz = 16.0;
        for row in colors.chunks(cols) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = Vec2::splat(3.0);
                for &c in row {
                    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(sz), Sense::click());
                    if c.a() == 0 {
                        // Draw tiny transparent checker icon
                        ui.painter()
                            .rect_filled(rect, 2.0, Color32::from_rgb(38, 44, 54));
                        ui.painter().line_segment(
                            [rect.left_bottom(), rect.right_top()],
                            Stroke::new(1.5_f32, Color32::from_rgb(239, 68, 68)),
                        );
                    } else {
                        ui.painter().rect_filled(rect, 2.0, c);
                    }
                    if c == self.fg_color {
                        ui.painter().rect_stroke(
                            rect,
                            2.0,
                            Stroke::new(1.5_f32, Color32::WHITE),
                            egui::StrokeKind::Outside,
                        );
                    } else if c == self.bg_color && c.a() > 0 {
                        ui.painter().rect_stroke(
                            rect,
                            2.0,
                            Stroke::new(1.2_f32, Color32::from_rgb(148, 163, 184)),
                            egui::StrokeKind::Outside,
                        );
                    }
                    if resp.clicked() {
                        self.fg_color = c;
                    }
                    if resp.secondary_clicked() {
                        self.bg_color = c;
                    }
                }
            });
        }
    }
}
