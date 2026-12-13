// SPDX-License-Identifier: GPL-3.0-or-later

//! Static `.cur` and animated `.ani` cursor previewer & slot manager for `walkit-studio`.
//! Uses `walkit::classic::cursor::decode` directly so animated RIFF `.ani` files play live
//! with accurate frame timings, hotspot crosshairs, Classic slot assignment, and Modern XML snippets.

use egui::{
    Color32, ColorImage, Pos2, Rect, RichText, Sense, Stroke, TextureHandle, TextureOptions, Ui,
    Vec2,
};
use walkit::classic::cursor::{decode, SkinCursor};

use crate::docs_db::db;
use crate::project::SkinProject;

#[derive(Default)]
pub struct CursorOutcome {
    pub rebuilt_msg: Option<String>,
    pub assigned_path: Option<String>,
    pub request_repaint: bool,
}

pub struct CursorPreviewer {
    pub active_path: String,
    decoded: Option<SkinCursor>,
    decode_error: Option<String>,
    playing: bool,
    step_idx: usize,
    step_accum_ms: f64,
    zoom: f32,
    show_hotspot: bool,
    slot_target: String,
    frame_textures: Vec<Option<TextureHandle>>,
}

impl Default for CursorPreviewer {
    fn default() -> Self {
        Self {
            active_path: String::new(),
            decoded: None,
            decode_error: None,
            playing: true,
            step_idx: 0,
            step_accum_ms: 0.0,
            zoom: 6.0,
            show_hotspot: true,
            slot_target: "normal.cur".into(),
            frame_textures: Vec::new(),
        }
    }
}

impl CursorPreviewer {
    pub fn reset(&mut self) {
        self.active_path.clear();
        self.decoded = None;
        self.decode_error = None;
        self.frame_textures.clear();
        self.step_idx = 0;
        self.step_accum_ms = 0.0;
    }

    pub fn open_from_project(&mut self, project: &SkinProject, path: &str) {
        self.active_path = path.to_string();
        self.frame_textures.clear();
        self.step_idx = 0;
        self.step_accum_ms = 0.0;
        self.playing = true;

        let base_lc = path.rsplit('/').next().unwrap_or(path).to_ascii_lowercase();
        if let Some(slot) = db().classic_cursor(&base_lc) {
            self.slot_target = slot.file.clone();
        }

        let Some(bytes) = project.files.get(path) else {
            self.decoded = None;
            self.decode_error = Some(format!("File '{path}' not found in project."));
            return;
        };
        match decode(bytes) {
            Some(cur) if !cur.frames.is_empty() => {
                self.frame_textures = vec![None; cur.frames.len()];
                self.decoded = Some(cur);
                self.decode_error = None;
            }
            _ => {
                self.decoded = None;
                self.decode_error = Some(
                    "Could not decode cursor. Supported formats: Windows .cur, .ico, and RIFF .ani (uncompressed DIB frames).".into(),
                );
            }
        }
    }

    pub fn ui(&mut self, ui: &mut Ui, project: &mut SkinProject, dt_ms: f64) -> CursorOutcome {
        let mut out = CursorOutcome::default();
        let is_classic = project.is_classic();

        // Header bar
        ui.horizontal_wrapped(|ui| {
            ui.strong(RichText::new(&self.active_path).color(Color32::from_rgb(92, 224, 184)));
            if let Some(cur) = &self.decoded {
                let kind = if cur.frames.len() > 1 || cur.steps.len() > 1 {
                    format!(
                        "Animated ({} frames · {} steps)",
                        cur.frames.len(),
                        cur.steps.len()
                    )
                } else {
                    "Static Cursor".into()
                };
                ui.label(
                    RichText::new(kind)
                        .small()
                        .color(Color32::from_rgb(147, 197, 253)),
                );
            }
            ui.separator();
            ui.label(
                RichText::new("Zoom:")
                    .small()
                    .color(Color32::from_rgb(138, 150, 168)),
            );
            for (z, lbl) in [
                (1.0_f32, "1×"),
                (2.0_f32, "2×"),
                (4.0_f32, "4×"),
                (6.0_f32, "6×"),
                (10.0_f32, "10×"),
            ] {
                if ui
                    .selectable_label((self.zoom - z).abs() < 0.1, lbl)
                    .on_hover_text("Magnify cursor preview")
                    .clicked()
                {
                    self.zoom = z;
                }
            }
            ui.checkbox(&mut self.show_hotspot, "Hotspot")
                .on_hover_text(
                    "Overlay crosshair at the cursor's click-tip hotspot (hot_x, hot_y)",
                );
        });
        ui.separator();

        if let Some(err) = &self.decode_error {
            ui.label(RichText::new(err).color(Color32::from_rgb(248, 113, 113)));
            return out;
        }

        let Some(cur) = self.decoded.clone() else {
            ui.label("Select or upload a .cur or .ani file to preview its frames and hotspot.");
            return out;
        };

        let is_animated = cur.steps.len() > 1;
        if is_animated && self.playing {
            let (_, dur_ms) = cur.steps[self.step_idx % cur.steps.len()];
            let step_ms = dur_ms.max(16) as f64;
            self.step_accum_ms += dt_ms;
            if self.step_accum_ms >= step_ms {
                self.step_accum_ms -= step_ms;
                self.step_idx = (self.step_idx + 1) % cur.steps.len();
            }
            out.request_repaint = true;
        }

        let cur_step = self.step_idx % cur.steps.len().max(1);
        let (frame_idx, step_ms) = cur.steps.get(cur_step).copied().unwrap_or((0, 0));
        let frame_idx = frame_idx.min(cur.frames.len() - 1);
        let frame = &cur.frames[frame_idx];

        // Playback controls for animated cursors
        if is_animated {
            ui.horizontal(|ui| {
                let lbl = if self.playing {
                    "⏸ Pause"
                } else {
                    "▶ Play"
                };
                if ui
                    .button(lbl)
                    .on_hover_text("Play or pause the animated cursor preview")
                    .clicked()
                {
                    self.playing = !self.playing;
                }
                if ui
                    .small_button("⏮")
                    .on_hover_text("Previous animation step")
                    .clicked()
                {
                    self.playing = false;
                    self.step_idx = (cur_step + cur.steps.len() - 1) % cur.steps.len();
                }
                if ui
                    .small_button("⏭")
                    .on_hover_text("Next animation step")
                    .clicked()
                {
                    self.playing = false;
                    self.step_idx = (cur_step + 1) % cur.steps.len();
                }
                let mut step_u = cur_step;
                if ui
                    .add(egui::Slider::new(&mut step_u, 0..=cur.steps.len() - 1).text("Step"))
                    .changed()
                {
                    self.playing = false;
                    self.step_idx = step_u;
                }
                ui.monospace(
                    RichText::new(format!("Frame #{frame_idx} · {step_ms} ms"))
                        .small()
                        .color(Color32::from_rgb(148, 163, 184)),
                );
            });
            ui.add_space(6.0);
        }

        // Ensure texture exists for current frame
        if self.frame_textures.len() != cur.frames.len() {
            self.frame_textures = vec![None; cur.frames.len()];
        }
        if self.frame_textures[frame_idx].is_none() {
            let mut rgba = vec![0u8; (frame.width * frame.height * 4) as usize];
            for (i, &px) in frame.argb.iter().enumerate() {
                rgba[i * 4] = ((px >> 16) & 0xff) as u8;
                rgba[i * 4 + 1] = ((px >> 8) & 0xff) as u8;
                rgba[i * 4 + 2] = (px & 0xff) as u8;
                rgba[i * 4 + 3] = ((px >> 24) & 0xff) as u8;
            }
            let img = ColorImage::from_rgba_unmultiplied(
                [frame.width as usize, frame.height as usize],
                &rgba,
            );
            self.frame_textures[frame_idx] = Some(ui.ctx().load_texture(
                format!("cur_{}_{}", self.active_path, frame_idx),
                img,
                TextureOptions::NEAREST,
            ));
        }

        // Preview canvas with checkerboard + live cursor frame + hotspot crosshair
        let preview_size = Vec2::new(
            (frame.width as f32 * self.zoom).max(96.0),
            (frame.height as f32 * self.zoom).max(96.0),
        );
        egui::Frame::new()
            .fill(Color32::from_rgb(16, 19, 25))
            .stroke(Stroke::new(1.0_f32, Color32::from_rgb(44, 52, 66)))
            .inner_margin(12.0)
            .show(ui, |ui| {
                let (rect, _) = ui.allocate_exact_size(preview_size, Sense::hover());
                let painter = ui.painter_at(rect);

                // Checkerboard
                let tile = 8.0_f32;
                let cols = (rect.width() / tile).ceil() as i32;
                let rows = (rect.height() / tile).ceil() as i32;
                for r in 0..rows {
                    for c in 0..cols {
                        let col = if (r + c) % 2 == 0 {
                            Color32::from_rgb(30, 35, 44)
                        } else {
                            Color32::from_rgb(42, 49, 60)
                        };
                        let tr = Rect::from_min_size(
                            rect.min + Vec2::new(c as f32 * tile, r as f32 * tile),
                            Vec2::splat(tile),
                        )
                        .intersect(rect);
                        painter.rect_filled(tr, 0.0, col);
                    }
                }

                let img_w = frame.width as f32 * self.zoom;
                let img_h = frame.height as f32 * self.zoom;
                let img_rect = Rect::from_center_size(rect.center(), Vec2::new(img_w, img_h));

                if let Some(tex) = &self.frame_textures[frame_idx] {
                    painter.image(
                        tex.id(),
                        img_rect,
                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                        Color32::WHITE,
                    );
                }

                if self.show_hotspot {
                    let hx = img_rect.left() + (frame.hot_x as f32 + 0.5) * self.zoom;
                    let hy = img_rect.top() + (frame.hot_y as f32 + 0.5) * self.zoom;
                    let stroke = Stroke::new(1.5_f32, Color32::from_rgb(251, 191, 36));
                    painter
                        .line_segment([Pos2::new(hx - 10.0, hy), Pos2::new(hx + 10.0, hy)], stroke);
                    painter
                        .line_segment([Pos2::new(hx, hy - 10.0), Pos2::new(hx, hy + 10.0)], stroke);
                    painter.circle_stroke(Pos2::new(hx, hy), 3.5, stroke);
                }
            });

        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            ui.monospace(format!(
                "Size: {}×{} px   Hotspot: ({}, {})   Bytes: {}",
                frame.width,
                frame.height,
                frame.hot_x,
                frame.hot_y,
                project.files.get(&self.active_path).map_or(0, Vec::len)
            ));
        });

        ui.add_space(8.0);

        // Slot assignment (Classic) or XML reference snippet (Modern)
        if is_classic {
            ui.group(|ui| {
                ui.strong("Classic Winamp Cursor Slot");
                if let Some(info) = db().classic_cursor(&self.active_path) {
                    ui.label(
                        RichText::new(format!(
                            "Active slot: {} ({}, {}) — {}",
                            info.file, info.window, info.kind, info.summary
                        ))
                        .small()
                        .color(Color32::from_rgb(92, 224, 184)),
                    );
                } else {
                    ui.label(
                        RichText::new("Winamp Classic matches cursors by exact .cur filename (animated .ani files work when named *.cur!). Assign this file to a slot below:")
                            .small()
                            .color(Color32::from_rgb(180, 192, 208)),
                    );
                }
                ui.horizontal_wrapped(|ui| {
                    egui::ComboBox::from_id_salt("classic_cur_slot_combo")
                        .selected_text(&self.slot_target)
                        .width(150.0)
                        .show_ui(ui, |ui| {
                            for slot in &db().classic_cursors {
                                let lbl = format!("{} — {}", slot.file, slot.window);
                                if ui
                                    .selectable_label(self.slot_target == slot.file, lbl)
                                    .on_hover_text(&slot.summary)
                                    .clicked()
                                {
                                    self.slot_target = slot.file.clone();
                                }
                            }
                        });
                    if ui
                        .button("Assign to Slot (Copy)")
                        .on_hover_text("Copy this cursor to the chosen Winamp Classic .cur slot filename (works for both .cur and animated .ani!)")
                        .clicked()
                    {
                        if let Some(bytes) = project.files.get(&self.active_path).cloned() {
                            let target = self.slot_target.clone();
                            project.files.insert(target.clone(), bytes);
                            out.rebuilt_msg = Some(format!(
                                "Assigned {} -> Classic cursor slot {target}",
                                self.active_path
                            ));
                            out.assigned_path = Some(target);
                        }
                    }
                });
            });
        } else {
            let id_stem = self
                .active_path
                .rsplit('/')
                .next()
                .unwrap_or("custom")
                .split('.')
                .next()
                .unwrap_or("custom");
            let xml_decl = format!(
                "<cursor id=\"cursor.{id_stem}\" file=\"{}\" />",
                self.active_path
            );
            let xml_use = format!("cursor=\"cursor.{id_stem}\"");
            ui.group(|ui| {
                ui.strong("Reference in Modern XML");
                ui.label(
                    RichText::new(
                        "Register this cursor inside <elements>, then attach it to any widget:",
                    )
                    .small()
                    .color(Color32::from_rgb(154, 167, 184)),
                );
                ui.horizontal(|ui| {
                    ui.monospace(&xml_decl);
                    if ui
                        .small_button("Copy <cursor>")
                        .on_hover_text("Copy <cursor .../> XML declaration to clipboard")
                        .clicked()
                    {
                        ui.ctx().copy_text(xml_decl.clone());
                    }
                });
                ui.horizontal(|ui| {
                    ui.monospace(&xml_use);
                    if ui
                        .small_button("Copy attr")
                        .on_hover_text("Copy cursor=\"...\" widget attribute to clipboard")
                        .clicked()
                    {
                        ui.ctx().copy_text(xml_use.clone());
                    }
                });
            });
        }

        out
    }
}
