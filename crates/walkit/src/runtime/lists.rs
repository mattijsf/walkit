// SPDX-License-Identifier: GPL-3.0-or-later

//! Winamp's built-in lists as a skin shows them: the color themes list, the playlist editor's
//! list, and a window's status bar.

use super::SkinRuntime;
use crate::draw::{Align, BitmapDef, DrawCmd, FontDef, Gamma, Rect, Rgb, TextCmd, VAlign};
use crate::gui::{to_bool, Kind, ListBarPress, ObjId};
use crate::maki::{Handle, Value};
use crate::text::time;

const ROW: i32 = 18;
const ROW_OLD: i32 = 14;
const HEADER: i32 = 12;
/// Text starts 4 px in from the list's left edge, in rows and header alike.
const TEXT_LEFT: i32 = 4;
/// Wasabi lists draw in the skin's default font at size 16 (12 px).
const LIST_FONT_SIZE: i32 = 16;
const DRAG_SLOP: i32 = 6;
const BACKGROUND: &str = "wasabi.list.background";
const UP: &str = "wasabi.scrollbar.vertical.left";
const UP_PRESSED: &str = "wasabi.scrollbar.vertical.left.pressed";
const DOWN: &str = "wasabi.scrollbar.vertical.right";
const DOWN_PRESSED: &str = "wasabi.scrollbar.vertical.right.pressed";
const THUMB: &str = "wasabi.scrollbar.vertical.button";
const THUMB_PRESSED: &str = "wasabi.scrollbar.vertical.button.pressed";
const TRACK: &str = "wasabi.scrollbar.vertical.background.middle";
const LEFT: &str = "wasabi.scrollbar.horizontal.left";
const RIGHT: &str = "wasabi.scrollbar.horizontal.right";
const HTHUMB: &str = "wasabi.scrollbar.horizontal.button";
const HTRACK: &str = "wasabi.scrollbar.horizontal.background.middle";

const PL_ROW: i32 = 15;
const PL_TOP: i32 = 3;
const PL_TEXT_RIGHT: i32 = 18;
const PL_TEXT_LEFT: i32 = 2;
/// Space kept between a cut title and its time.
const PL_TITLE_GAP: i32 = 1;
const PL_LEFT_BORDER: i32 = 2;
/// Right of the rows: 5 px gray, a light line, the 6 px channel, a light line, 2 px of border.
const PL_BAR: i32 = 15;
const PL_CHANNEL_X: i32 = 6;
const PL_CHANNEL_W: i32 = 6;
const PL_THUMB_H: i32 = 18;
const PL_GRIP: &str = "wasabi.scrollbar.vertical.grip";
const PL_BORDER: Rgb = Rgb(0x7F8795);
const PL_LIGHT: Rgb = Rgb(0xCCD0D9);
/// The list header color Winamp's wasabi base gives a skin that names none.
const PL_COLUMN: Rgb = Rgb(0x666666);

const STATUS_PLAYLIST: &str = "45f3f7c1-a6f3-4ee6-a15e-125e92fc3f8d";
const STATUS_LEFT: [&str; 4] = ["Add", "Rem", "Sel", "Misc"];
const STATUS_RIGHT: [&str; 1] = ["List"];
/// Winamp's buttons: Arial at text size 14, which draws at 11 px (Wasabi SDK buttwnd).
const STATUS_FONT_SIZE: i32 = 14;
/// A button at least 8 wide.
const STATUS_MIN_W: i32 = 8;

#[allow(clippy::too_many_arguments)]
fn text_cmd(
    text: String,
    font: Option<FontDef>,
    size: i32,
    color: Rgb,
    rect: Rect,
    align: Align,
    alpha: i32,
    bold: bool,
) -> DrawCmd {
    DrawCmd::Text(Box::new(TextCmd {
        text,
        font,
        size,
        color,
        rect,
        align,
        scroll: 0,
        alpha,
        valign: VAlign::Center,
        bold,
        shadow: None,
        shadow_dx: 1,
        shadow_dy: 1,
        smooth: false,
        x: 0.0,
        baseline: 0.0,
    }))
}

/// Vertical scrollbar geometry for a color themes list.
struct VBar {
    x: i32,
    top: i32,
    h: i32,
    up_h: i32,
    down_h: i32,
    thumb_top: i32,
    thumb_h: i32,
    travel: i32,
}

impl SkinRuntime {
    // ---- the color themes list ---------------------------------------------------------------

    fn themes(&self, o: ObjId) -> &crate::gui::ThemeListData {
        match &self.objects[o].kind {
            Kind::ColorThemeList(t) => t,
            _ => panic!("not a themes list"),
        }
    }

    fn themes_mut(&mut self, o: ObjId) -> &mut crate::gui::ThemeListData {
        match &mut self.objects[o].kind {
            Kind::ColorThemeList(t) => t,
            _ => panic!("not a themes list"),
        }
    }

    /// The list's attributes beyond the base ones.
    pub(crate) fn themes_set_param(&mut self, o: ObjId, k: &str, value: &str) -> bool {
        match k {
            "nocolheader" => self.themes_mut(o).header = value != "1",
            "nohscroll" => self.themes_mut(o).hscroll = value != "1",
            "nocols" => {}
            _ => return false,
        }
        true
    }

    /// The themes, sorted by name ignoring case.
    fn theme_names(&self) -> Vec<String> {
        let mut names = self.color_themes();
        names.sort_by_key(|n| n.to_lowercase());
        names
    }

    fn themes_old(&self) -> bool {
        self.wal_version < 1.0
    }

    fn themes_row_h(&self) -> i32 {
        if self.themes_old() {
            ROW_OLD
        } else {
            ROW
        }
    }

    fn themes_header_h(&self, o: ObjId) -> i32 {
        if self.themes(o).header {
            HEADER
        } else {
            0
        }
    }

    fn themes_bar_w(&mut self) -> i32 {
        self.bitmap_size(UP).map(|s| s.0).unwrap_or(0)
    }

    fn themes_hbar_h(&mut self, o: ObjId) -> i32 {
        if self.themes(o).hscroll {
            self.bitmap_size(LEFT).map(|s| s.1).unwrap_or(0)
        } else {
            0
        }
    }

    /// Where the rows show: under the header, left of the vertical bar, above the horizontal one.
    fn themes_rows_area(&mut self, o: ObjId) -> Rect {
        let rect = self.objects[o].base.rect;
        let inset = if self.themes_old() { 2 } else { 1 };
        let header_h = self.themes_header_h(o);
        let bar_w = self.themes_bar_w();
        let hbar_h = self.themes_hbar_h(o);
        Rect::new(
            rect.left + inset,
            rect.top + header_h,
            rect.width - inset - bar_w,
            rect.height - header_h - hbar_h,
        )
    }

    fn themes_max_scroll(&mut self, o: ObjId) -> i32 {
        let n = self.theme_names().len() as i32;
        let rows = self.themes_rows_area(o);
        (n * self.themes_row_h() - rows.height).max(0)
    }

    /// Selects the theme in use and scrolls it into the middle, as Winamp does when the list appears.
    fn themes_follow_current(&mut self, o: ObjId) {
        let current = self.color_theme().map(|s| s.to_string());
        if current == self.themes(o).shown_for {
            return;
        }
        self.themes_mut(o).shown_for.clone_from(&current);
        self.themes_mut(o).selected.clone_from(&current);
        let names = self.theme_names();
        let Some(index) = current.and_then(|c| names.iter().position(|n| *n == c)) else {
            return;
        };
        let rect = self.objects[o].base.rect;
        let row_h = self.themes_row_h();
        // where Winamp 5.666 puts the row (measured on both skins; the horizontal bar does not count)
        let middle = if self.themes(o).header {
            (rect.height - HEADER - row_h) / 2 - 2
        } else {
            (rect.height - 6 - row_h) / 2
        };
        let max = self.themes_max_scroll(o);
        self.themes_mut(o).scroll_px = (index as i32 * row_h - middle).clamp(0, max.max(0));
    }

    /// The list's drawing.
    pub(crate) fn draw_theme_list(&mut self, o: ObjId, out: &mut Vec<DrawCmd>) {
        let rect = self.objects[o].base.rect;
        if rect.width <= 0 || rect.height <= 0 {
            return;
        }
        let alpha = self.objects[o].base.effective_alpha;
        self.themes_follow_current(o);
        let text = self.color("wasabi.list.text").unwrap_or(Rgb(0xFFFFFF));
        let sel_text = self
            .color("wasabi.list.text.selected")
            .or_else(|| self.color("wasabi.list.item.selected.fg"))
            .unwrap_or(text);
        let sel_back = self
            .color("wasabi.list.text.selected.background")
            .or_else(|| self.color("wasabi.list.item.selected"))
            .unwrap_or(Rgb(0x6788C9));
        let rows = self.themes_rows_area(o);
        let scroll = self.themes(o).scroll_px;
        // the background tile under the rows only: the scrollbars sit on whatever is behind the list
        // (MMD3's black group background), and the header paints the header color. The tile
        // scrolls with the rows: its origin is where row 0 would be (measured on MMD3's dot pattern)
        if let (Some(tile), Some((tw, th))) =
            (self.bitmap(BACKGROUND), self.bitmap_size(BACKGROUND))
        {
            out.push(DrawCmd::Clip(Rect::new(
                rect.left,
                rows.top,
                rows.right() - rect.left,
                rows.height,
            )));
            let phase = scroll.rem_euclid(th.max(1));
            tile_over(
                out,
                &tile,
                tw,
                th,
                Rect::new(
                    rect.left,
                    rows.top - phase,
                    rows.right() - rect.left,
                    rows.height + phase,
                ),
                alpha,
            );
            out.push(DrawCmd::Unclip);
        }
        out.push(DrawCmd::Clip(rows));
        let all = self.theme_names();
        let row_h = self.themes_row_h();
        let selected = self.themes(o).selected.clone();
        let current = self.color_theme().map(|s| s.to_string());
        let first = (scroll / row_h) as usize;
        for (i, name) in all.iter().enumerate().skip(first) {
            let y = rows.top + i as i32 * row_h - scroll;
            if y >= rows.bottom() {
                break;
            }
            let row = Rect::new(rows.left, y, rows.width, row_h);
            let is_selected = selected
                .as_ref()
                .is_some_and(|s| s.eq_ignore_ascii_case(name));
            if is_selected {
                out.push(DrawCmd::Fill {
                    rect: row,
                    color: sel_back,
                    alpha,
                });
            }
            let bold = current
                .as_ref()
                .is_some_and(|c| c.eq_ignore_ascii_case(name));
            out.push(text_cmd(
                name.clone(),
                None,
                LIST_FONT_SIZE,
                if is_selected { sel_text } else { text },
                Rect::new(
                    rect.left + TEXT_LEFT,
                    row.top,
                    row.right() - rect.left - TEXT_LEFT,
                    row.height,
                ),
                Align::Left,
                alpha,
                bold,
            ));
        }
        out.push(DrawCmd::Unclip);
        if self.themes(o).header {
            let bg = self
                .color("wasabi.list.column.background")
                .unwrap_or(Rgb(0x666666));
            let fg = self
                .color("wasabi.list.column.text")
                .unwrap_or(Rgb(0xFFFFFF));
            out.push(DrawCmd::Fill {
                rect: Rect::new(rect.left, rect.top, rect.width, HEADER),
                color: bg,
                alpha,
            });
            out.push(text_cmd(
                "Theme".into(),
                None,
                LIST_FONT_SIZE,
                fg,
                Rect::new(
                    rect.left + TEXT_LEFT,
                    rect.top,
                    rect.width - TEXT_LEFT,
                    HEADER,
                ),
                Align::Left,
                alpha,
                false,
            ));
        }
        self.draw_theme_scrollbars(o, out, alpha);
    }

    /// Winamp's list draws its scrollbars: arrows at the ends, the thumb along the track by
    /// how far the list is scrolled, all tinted like the arrows. The vertical bar stops above
    /// the horizontal one; the square between them is black.
    fn draw_theme_scrollbars(&mut self, o: ObjId, out: &mut Vec<DrawCmd>, alpha: i32) {
        let bw = self.themes_bar_w();
        let hh = self.themes_hbar_h(o);
        // a vertical bar with a picture missing leaves out the horizontal bar too
        if bw > 0 && !self.draw_theme_vertical_bar(o, out, bw, hh, alpha) {
            return;
        }
        if hh > 0 {
            self.draw_theme_horizontal_bar(o, out, bw, hh, alpha);
        }
    }

    fn draw_theme_vertical_bar(
        &mut self,
        o: ObjId,
        out: &mut Vec<DrawCmd>,
        bw: i32,
        hh: i32,
        alpha: i32,
    ) -> bool {
        let rect = self.objects[o].base.rect;
        let (Some(up), Some(down), Some(thumb)) =
            (self.bitmap(UP), self.bitmap(DOWN), self.bitmap(THUMB))
        else {
            return false;
        };
        let group = up.gamma_group.clone();
        let x = rect.right() - bw;
        let bar_h = rect.height - hh;
        let up_h = self.bitmap_size(UP).map(|s| s.1).unwrap_or(0);
        let down_h = self.bitmap_size(DOWN).map(|s| s.1).unwrap_or(0);
        let thumb_h = self.bitmap_size(THUMB).map(|s| s.1).unwrap_or(0);
        // the track runs under the arrows too, so their rounded corners show it
        if let Some(track) = self.bitmap(TRACK) {
            out.push(DrawCmd::image(
                tinted(track, group.as_ref()),
                Rect::new(x, rect.top, bw, bar_h),
                alpha,
            ));
        }
        let press = self.themes(o).bar_press;
        let up_bm = if press == ListBarPress::Up {
            self.bitmap(UP_PRESSED).unwrap_or(up)
        } else {
            up
        };
        let down_bm = if press == ListBarPress::Down {
            self.bitmap(DOWN_PRESSED).unwrap_or(down)
        } else {
            down
        };
        let thumb_bm = if press == ListBarPress::Thumb {
            self.bitmap(THUMB_PRESSED).unwrap_or(thumb)
        } else {
            thumb
        };
        out.push(DrawCmd::image(
            up_bm,
            Rect::new(x, rect.top, bw, up_h),
            alpha,
        ));
        out.push(DrawCmd::image(
            down_bm,
            Rect::new(x, rect.top + bar_h - down_h, bw, down_h),
            alpha,
        ));
        let travel = (bar_h - up_h - down_h - thumb_h).max(0);
        let max = self.themes_max_scroll(o);
        let scroll = self.themes(o).scroll_px;
        let thumb_top = rect.top + up_h + if max == 0 { 0 } else { travel * scroll / max };
        out.push(DrawCmd::image(
            thumb_bm,
            Rect::new(x, thumb_top, bw, thumb_h),
            alpha,
        ));
        true
    }

    fn draw_theme_horizontal_bar(
        &mut self,
        o: ObjId,
        out: &mut Vec<DrawCmd>,
        bw: i32,
        hh: i32,
        alpha: i32,
    ) {
        let rect = self.objects[o].base.rect;
        let (Some(left), Some(right), Some(thumb)) =
            (self.bitmap(LEFT), self.bitmap(RIGHT), self.bitmap(HTHUMB))
        else {
            return;
        };
        let group = left.gamma_group.clone();
        let y = rect.bottom() - hh;
        let bar_w = rect.width - bw;
        let left_w = self.bitmap_size(LEFT).map(|s| s.0).unwrap_or(0);
        let right_w = self.bitmap_size(RIGHT).map(|s| s.0).unwrap_or(0);
        let thumb_w = self.bitmap_size(HTHUMB).map(|s| s.0).unwrap_or(0);
        if let Some(track) = self.bitmap(HTRACK) {
            out.push(DrawCmd::image(
                tinted(track, group.as_ref()),
                Rect::new(rect.left, y, bar_w, hh),
                alpha,
            ));
        }
        out.push(DrawCmd::image(
            left,
            Rect::new(rect.left, y, left_w, hh),
            alpha,
        ));
        out.push(DrawCmd::image(
            right,
            Rect::new(rect.left + bar_w - right_w, y, right_w, hh),
            alpha,
        ));
        // nothing scrolls sideways here: the thumb sits at the start
        out.push(DrawCmd::image(
            thumb,
            Rect::new(rect.left + left_w, y, thumb_w, hh),
            alpha,
        ));
        if bw > 0 {
            out.push(DrawCmd::Fill {
                rect: Rect::new(rect.right() - bw, y, bw, hh),
                color: Rgb(0),
                alpha,
            });
        }
    }

    /// Vertical scrollbar geometry for a color themes list, or `None` when no vertical bar draws.
    fn themes_vbar_metrics(&mut self, o: ObjId) -> Option<VBar> {
        let bw = self.themes_bar_w();
        if bw <= 0
            || self.bitmap(UP).is_none()
            || self.bitmap(DOWN).is_none()
            || self.bitmap(THUMB).is_none()
        {
            return None;
        }
        let rect = self.objects[o].base.rect;
        let hh = self.themes_hbar_h(o);
        let bar_h = rect.height - hh;
        if bar_h <= 0 {
            return None;
        }
        let up_h = self.bitmap_size(UP).map(|s| s.1).unwrap_or(0);
        let down_h = self.bitmap_size(DOWN).map(|s| s.1).unwrap_or(0);
        let thumb_h = self.bitmap_size(THUMB).map(|s| s.1).unwrap_or(0);
        let travel = (bar_h - up_h - down_h - thumb_h).max(0);
        let max = self.themes_max_scroll(o);
        let scroll = self.themes(o).scroll_px;
        let thumb_top = rect.top + up_h + if max == 0 { 0 } else { travel * scroll / max };
        Some(VBar {
            x: rect.right() - bw,
            top: rect.top,
            h: bar_h,
            up_h,
            down_h,
            thumb_top,
            thumb_h,
            travel,
        })
    }

    pub(crate) fn themes_pointer_down(&mut self, o: ObjId, px: i32, py: i32) {
        if let Some(b) = self.themes_vbar_metrics(o) {
            if px >= b.x && py >= b.top && py < b.top + b.h {
                let max = self.themes_max_scroll(o).max(0);
                let row_h = self.themes_row_h();
                let page = (self.themes_rows_area(o).height - row_h).max(row_h);
                let scroll = self.themes(o).scroll_px;
                let (press, next) = if py < b.top + b.up_h {
                    (ListBarPress::Up, (scroll - row_h).clamp(0, max))
                } else if py >= b.top + b.h - b.down_h {
                    (ListBarPress::Down, (scroll + row_h).clamp(0, max))
                } else if py >= b.thumb_top && py < b.thumb_top + b.thumb_h {
                    (ListBarPress::Thumb, scroll)
                } else if py < b.thumb_top {
                    (ListBarPress::Track, (scroll - page).clamp(0, max))
                } else {
                    (ListBarPress::Track, (scroll + page).clamp(0, max))
                };
                let t = self.themes_mut(o);
                t.bar_press = press;
                t.down_y = py;
                t.down_scroll = next;
                t.scroll_px = next;
                t.dragged = false;
                self.repaint();
                return;
            }
        }
        let t = self.themes_mut(o);
        t.bar_press = ListBarPress::None;
        t.down_y = py;
        t.down_scroll = t.scroll_px;
        t.dragged = false;
    }

    pub(crate) fn themes_pointer_move(&mut self, o: ObjId, py: i32) {
        match self.themes(o).bar_press {
            ListBarPress::Thumb => {
                let Some(b) = self.themes_vbar_metrics(o) else {
                    return;
                };
                let max = self.themes_max_scroll(o).max(0);
                if b.travel > 0 && max > 0 {
                    let t = self.themes_mut(o);
                    let to = (t.down_scroll + (py - t.down_y) * max / b.travel).clamp(0, max);
                    if to != t.scroll_px {
                        t.scroll_px = to;
                        self.repaint();
                    }
                }
                return;
            }
            ListBarPress::Up | ListBarPress::Down | ListBarPress::Track => return,
            ListBarPress::None => {}
        }
        let t = self.themes(o);
        if !t.dragged && (py - t.down_y).abs() < DRAG_SLOP {
            return;
        }
        let max = self.themes_max_scroll(o);
        let t = self.themes_mut(o);
        t.dragged = true;
        t.scroll_px = (t.down_scroll - (py - t.down_y)).clamp(0, max.max(0));
        self.repaint();
    }

    pub(crate) fn themes_pointer_up(&mut self, o: ObjId, py: i32, inside: bool) {
        let press = std::mem::take(&mut self.themes_mut(o).bar_press);
        if press != ListBarPress::None {
            self.repaint();
            return;
        }
        if self.themes(o).dragged || !inside {
            return;
        }
        let rows = self.themes_rows_area(o);
        if py < rows.top || py >= rows.bottom() {
            return;
        }
        let row_h = self.themes_row_h();
        let index = ((py - rows.top + self.themes(o).scroll_px) / row_h) as usize;
        let Some(name) = self.theme_names().get(index).cloned() else {
            return;
        };
        if self
            .themes(o)
            .selected
            .as_ref()
            .is_some_and(|s| s.eq_ignore_ascii_case(&name))
        {
            self.themes_switch_to_selected(o);
        } else {
            self.themes_mut(o).selected = Some(name);
        }
        self.invalidate();
    }

    /// Switches to the highlighted theme.
    pub(crate) fn themes_switch_to_selected(&mut self, o: ObjId) {
        if let Some(s) = self.themes(o).selected.clone() {
            self.select_color_theme(&s);
        }
        self.themes_mut(o).shown_for = self.color_theme().map(|s| s.to_string());
    }

    /// Previous and next switch straight to the neighboring theme, with wraparound.
    pub(crate) fn themes_step(&mut self, o: ObjId, delta: i32) {
        let all = self.theme_names();
        if all.is_empty() {
            return;
        }
        let current = self.color_theme().map(|s| s.to_string());
        let index = all
            .iter()
            .position(|n| current.as_ref().is_some_and(|c| c.eq_ignore_ascii_case(n)))
            .map(|i| i as i32)
            .unwrap_or(-1);
        let next = all[(index + delta).rem_euclid(all.len() as i32) as usize].clone();
        self.select_color_theme(&next);
        self.themes_mut(o).shown_for = None;
    }

    // ---- the playlist editor's list ----------------------------------------------------------

    fn pl(&self, o: ObjId) -> &crate::gui::PlaylistData {
        match &self.objects[o].kind {
            Kind::PlaylistView(p) => p,
            _ => panic!("not a playlist view"),
        }
    }

    fn pl_mut(&mut self, o: ObjId) -> &mut crate::gui::PlaylistData {
        match &mut self.objects[o].kind {
            Kind::PlaylistView(p) => p,
            _ => panic!("not a playlist view"),
        }
    }

    /// The rows' area, as Winamp 5.666 frames it.
    fn pl_list_rect(&self, o: ObjId) -> Rect {
        let rect = self.objects[o].base.rect;
        Rect::new(
            rect.left + PL_LEFT_BORDER,
            rect.top,
            rect.width - PL_LEFT_BORDER - PL_BAR,
            rect.height,
        )
    }

    fn pl_max_scroll(&self, o: ObjId) -> i32 {
        (PL_TOP + self.tracks().len() as i32 * PL_ROW - self.pl_list_rect(o).height).max(0)
    }

    /// The playlist's background: the skin's list color, else the top-left pixel of its list
    /// picture under the picture's tint, else black. 5.666 fills MMD3's list flat in its tile's
    /// main tone (a45d01) where the color themes list tiles the dotted picture; Winamp Modern,
    /// with both, shows its color.
    fn pl_background(&mut self) -> Rgb {
        if let Some(c) = self.color(BACKGROUND) {
            return c;
        }
        let Some(def) = self.bitmap(BACKGROUND) else {
            return Rgb(0);
        };
        let Some(p) = self.host.pixel(&def.file, def.x, def.y) else {
            return Rgb(0);
        };
        match self.gamma(def.gamma_group.as_deref()) {
            Some(g) => Rgb(g.apply(p | 0xff00_0000) & 0xff_ffff),
            None => Rgb(p & 0xff_ffff),
        }
    }

    /// The list's drawing: rows in the skin's list colors, the current entry in its color, a
    /// narrow scrollbar at the right edge.
    pub(crate) fn draw_playlist(&mut self, o: ObjId, out: &mut Vec<DrawCmd>) {
        let rect = self.objects[o].base.rect;
        if rect.width <= PL_BAR || rect.height <= 0 {
            return;
        }
        let alpha = self.objects[o].base.effective_alpha;
        let tracks = self.tracks();
        let bar = if self.wal_version < 1.0 {
            self.old_bar_colors(o, out)
        } else {
            BarColors {
                border: self.color("wasabi.window.background").unwrap_or(PL_BORDER),
                light: self.color("wasabi.border.sunken").unwrap_or(PL_LIGHT),
                // without a skin color the channel is dark gray (Winamp3)
                channel: self
                    .color("wasabi.scrollbar.background")
                    .unwrap_or(Rgb(0x333333)),
            }
        };
        let border = bar.border;
        let back = self.pl_background();
        let text = self.color("wasabi.list.text").unwrap_or(Rgb(0xFFFFFF));
        // without a current color the current entry is white at half strength, whatever the
        // text color: 7f7f7f on a Winamp3 skin's black, d1ad7f on MMD3's orange (a45d01)
        let current = self.color("wasabi.list.text.current");
        let sel_text = self.color("wasabi.list.text.selected").unwrap_or(text);
        let sel_back = self
            .color("wasabi.list.text.selected.background")
            .unwrap_or(Rgb(0x6788C9));
        let list = self.pl_list_rect(o);
        out.push(DrawCmd::Fill {
            rect,
            color: border,
            alpha,
        });
        out.push(DrawCmd::Fill {
            rect: list,
            color: back,
            alpha,
        });
        out.push(DrawCmd::Clip(list));
        let scroll = self.pl(o).scroll_px;
        let track_index = self.player.track_index();
        let rows_top = rect.top + PL_TOP;
        let digits = tracks.len().to_string().len();
        let first = (scroll / PL_ROW) as usize;
        for (i, t) in tracks.iter().enumerate().skip(first) {
            let y = rows_top + i as i32 * PL_ROW - scroll;
            // only rows that fit whole are drawn (WinampModern-pllong)
            if y + PL_ROW > list.bottom() {
                break;
            }
            let row = Rect::new(list.left, y, list.width, PL_ROW);
            let selected = self.pl_row_selected(o, i as i32);
            let (color, row_alpha) = if selected {
                (sel_text, alpha)
            } else if i as i32 == track_index {
                current.map_or((Rgb(0xFF_FFFF), alpha * 127 / 255), |c| (c, alpha))
            } else {
                (text, alpha)
            };
            if selected {
                out.push(DrawCmd::Fill {
                    rect: row,
                    color: sel_back,
                    alpha,
                });
            }
            // text from `PL_TEXT_LEFT` inside the component's left edge to `PL_TEXT_RIGHT` inside
            // its right edge
            let inner = Rect::new(
                rect.left + PL_TEXT_LEFT,
                row.top,
                rect.width - PL_TEXT_LEFT - PL_TEXT_RIGHT,
                row.height,
            );
            let length = time(t.length_ms);
            // a title that does not fit before the time ends in "..." a few px short of it
            let room = inner.width
                - self.host.text_width(&length, None, LIST_FONT_SIZE, false)
                - PL_TITLE_GAP;
            // the numbers padded to the longest one's digits, with spaces (" 1." in a list of 20)
            let number = format!("{:>width$}", i + 1, width = digits);
            let title = self.fitted(&format!("{number}. {}", t.title), room);
            out.push(text_cmd(
                title,
                None,
                LIST_FONT_SIZE,
                color,
                inner,
                Align::Left,
                row_alpha,
                false,
            ));
            out.push(text_cmd(
                length,
                None,
                LIST_FONT_SIZE,
                color,
                inner,
                Align::Right,
                row_alpha,
                false,
            ));
        }
        out.push(DrawCmd::Unclip);
        self.draw_playlist_scrollbar(o, out, &bar, alpha);
    }

    /// The scrollbar's colors for a skin older than version 1, which Winamp works out from the
    /// skin's window background instead of reading its `wasabi.*` colors (`gen_ff`, checked
    /// against every MMD3 color theme and Winamp3's default skin):
    /// - the window background is the skin's color, or else the frame's own color where the list
    ///   sits: Winamp draws a frame in memory and takes the pixel in its middle, and the
    ///   window's drawing behind the list's middle stands in for that;
    /// - the light lines are half the window background plus 7f7f7f, or only half from e1 up;
    /// - the channel is half the list header color. A header darker than 1f gives way to half
    ///   the window background with red and blue swapped, as Winamp shows it: MMD3's orange
    ///   a45d01 gives a navy 001729.
    fn old_bar_colors(&mut self, o: ObjId, drawn: &[DrawCmd]) -> BarColors {
        let rect = self.objects[o].base.rect;
        let border = self
            .color("wasabi.window.background")
            .or_else(|| {
                self.drawn_color_at(
                    drawn,
                    rect.left + rect.width / 2,
                    rect.top + rect.height / 2,
                )
            })
            .unwrap_or(PL_BORDER);
        let half = (border.0 >> 1) & 0x7F_7F7F;
        let light = if brightest(border.0) < 0xE1 {
            half + 0x7F_7F7F
        } else {
            half
        };
        let column = self
            .color("wasabi.list.column.background")
            .unwrap_or(PL_COLUMN);
        let column = if brightest(column.0) < 0x1F {
            swap_red_blue(half)
        } else {
            column.0
        };
        BarColors {
            border,
            light: Rgb(light),
            channel: Rgb((column >> 1) & 0x7F_7F7F),
        }
    }

    /// The color the commands drawn so far leave at `x`, `y`: the last solid fill or picture
    /// pixel over the point, inside the clips around it. `None` where nothing solid is drawn.
    fn drawn_color_at(&mut self, drawn: &[DrawCmd], x: i32, y: i32) -> Option<Rgb> {
        // whether the point is inside each clip still open
        let mut clips: Vec<bool> = Vec::new();
        let mut found = None;
        for cmd in drawn {
            let shown = clips.iter().all(|inside| *inside);
            match cmd {
                DrawCmd::Clip(r) => clips.push(r.contains(x, y)),
                DrawCmd::Unclip => {
                    clips.pop();
                }
                DrawCmd::Fill { rect, color, alpha }
                    if shown && *alpha == 255 && rect.contains(x, y) =>
                {
                    found = Some(*color);
                }
                DrawCmd::Image {
                    bitmap,
                    dst,
                    alpha,
                    gamma,
                    ..
                } if shown && *alpha == 255 && dst.contains(x, y) => {
                    if let Some(c) = self.picture_color_at(bitmap, *dst, *gamma, x, y) {
                        found = Some(c);
                    }
                }
                _ => {}
            }
        }
        found
    }

    /// The pixel of `bitmap`, stretched over `dst`, that lands on `x`, `y`, tinted; `None`
    /// where the picture is clear there or cannot be read.
    fn picture_color_at(
        &mut self,
        bitmap: &BitmapDef,
        dst: Rect,
        gamma: Option<Gamma>,
        x: i32,
        y: i32,
    ) -> Option<Rgb> {
        let (w, h) = if let (Some(w), Some(h)) = (bitmap.w, bitmap.h) {
            (w, h)
        } else {
            let full = self.image_size(&bitmap.file)?;
            (
                bitmap.w.unwrap_or(full.0 - bitmap.x),
                bitmap.h.unwrap_or(full.1 - bitmap.y),
            )
        };
        if w <= 0 || h <= 0 || dst.width <= 0 || dst.height <= 0 {
            return None;
        }
        let px = bitmap.x + ((x - dst.left) * w / dst.width).min(w - 1);
        let py = bitmap.y + ((y - dst.top) * h / dst.height).min(h - 1);
        let argb = match crate::generated::solid_spec(&bitmap.file) {
            Some((_, _, argb)) => argb,
            None => self.host.pixel(&bitmap.file, px, py)?,
        };
        if argb >> 24 == 0 {
            return None;
        }
        let tint = gamma.or_else(|| self.gamma(bitmap.gamma_group.as_deref()));
        Some(Rgb(match tint {
            Some(g) => g.apply(argb | 0xFF00_0000) & 0xFF_FFFF,
            None => argb & 0xFF_FFFF,
        }))
    }

    /// Winamp's list scrollbar, as 5.666 draws it: 5 px of the frame's color, a light line, a
    /// 6 px channel, a light line and 2 px of border; no arrows. The thumb is 8 by 18 px over
    /// the channel and its two light lines, from the list's top when nothing scrolls: the
    /// skin's framed button (the nine `wasabi.button` pictures, not its scrollbar thumb
    /// picture), see-through where the button is, and the grip picture at its own size in the
    /// middle (Winamp Modern, MMD3).
    fn draw_playlist_scrollbar(
        &mut self,
        o: ObjId,
        out: &mut Vec<DrawCmd>,
        bar: &BarColors,
        alpha: i32,
    ) {
        let rect = self.objects[o].base.rect;
        let (border, light, channel) = (bar.border, bar.light, bar.channel);
        let x = rect.right() - PL_BAR;
        out.push(DrawCmd::Fill {
            rect: Rect::new(x, rect.top, PL_CHANNEL_X - 1, rect.height),
            color: border,
            alpha,
        });
        out.push(DrawCmd::Fill {
            rect: Rect::new(x + PL_CHANNEL_X - 1, rect.top, 1, rect.height),
            color: light,
            alpha,
        });
        out.push(DrawCmd::Fill {
            rect: Rect::new(x + PL_CHANNEL_X, rect.top, PL_CHANNEL_W, rect.height),
            color: channel,
            alpha,
        });
        out.push(DrawCmd::Fill {
            rect: Rect::new(x + PL_CHANNEL_X + PL_CHANNEL_W, rect.top, 1, rect.height),
            color: light,
            alpha,
        });
        // the thumb keeps its size however long the list (Wasabi SDK scrollbar; WinampModern-pllong)
        let thumb_h = PL_THUMB_H;
        let travel = (rect.height - thumb_h).max(0);
        let max = self.pl_max_scroll(o);
        let scroll = self.pl(o).scroll_px;
        let top = rect.top + if max == 0 { 0 } else { travel * scroll / max };
        let thumb = Rect::new(x + PL_CHANNEL_X - 1, top, PL_CHANNEL_W + 2, thumb_h);
        if self.bitmap("wasabi.button.top.left").is_some() {
            // the button's see-through edges show the border color, not the channel's lines
            out.push(DrawCmd::Fill {
                rect: thumb,
                color: border,
                alpha,
            });
            self.draw_framed_button(out, thumb, alpha, false);
        } else if let Some(picture) = self.bitmap(THUMB) {
            out.push(DrawCmd::Image {
                bitmap: picture,
                dst: thumb,
                alpha,
                gamma: None,
                smooth: true,
            });
        } else {
            out.push(DrawCmd::Fill {
                rect: Rect::new(thumb.left + 1, top, thumb.width - 2, thumb_h),
                color: light,
                alpha,
            });
        }
        // the skin's grip picture at the picture's size, centered on the thumb
        if let Some(g) = self.bitmap(PL_GRIP) {
            let (gw, gh) = self.bitmap_size(PL_GRIP).unwrap_or((0, 0));
            let gx = thumb.left + (thumb.width - gw) / 2;
            let gy = top + (thumb_h - gh) / 2;
            out.push(DrawCmd::image(g, Rect::new(gx, gy, gw, gh), alpha));
        }
    }

    /// `text` as it fits in `width` px: whole, or cut with "..." after it.
    fn fitted(&mut self, text: &str, width: i32) -> String {
        if self.host.text_width(text, None, LIST_FONT_SIZE, false) <= width {
            return text.to_string();
        }
        let chars: Vec<char> = text.chars().collect();
        let mut end = chars.len();
        while end > 0 {
            let cut: String = chars[..end].iter().collect();
            let cut = format!("{}...", cut.trim_end());
            if self.host.text_width(&cut, None, LIST_FONT_SIZE, false) <= width {
                break;
            }
            end -= 1;
        }
        let cut: String = chars[..end].iter().collect();
        format!("{}...", cut.trim_end())
    }

    pub(crate) fn pl_pointer_down(&mut self, o: ObjId, px: i32, py: i32) {
        let rect = self.objects[o].base.rect;
        if px >= rect.right() - PL_BAR && py >= rect.top && py < rect.bottom() {
            let max = self.pl_max_scroll(o);
            let travel = (rect.height - PL_THUMB_H).max(0);
            let scroll = self.pl(o).scroll_px;
            let thumb_top = rect.top + if max == 0 { 0 } else { travel * scroll / max };
            let page = ((rect.height - PL_TOP) - PL_ROW).max(PL_ROW);
            let (press, next) = if py >= thumb_top && py < thumb_top + PL_THUMB_H {
                (ListBarPress::Thumb, scroll)
            } else if py < thumb_top {
                (ListBarPress::Track, (scroll - page).clamp(0, max))
            } else {
                (ListBarPress::Track, (scroll + page).clamp(0, max))
            };
            let p = self.pl_mut(o);
            p.bar_press = press;
            p.down_y = py;
            p.down_scroll = next;
            p.scroll_px = next;
            p.dragged = false;
            self.repaint();
            return;
        }
        let p = self.pl_mut(o);
        p.bar_press = ListBarPress::None;
        p.down_y = py;
        p.down_scroll = p.scroll_px;
        p.dragged = false;
    }

    pub(crate) fn pl_pointer_move(&mut self, o: ObjId, py: i32) {
        match self.pl(o).bar_press {
            ListBarPress::Thumb => {
                let rect = self.objects[o].base.rect;
                let travel = (rect.height - PL_THUMB_H).max(0);
                let max = self.pl_max_scroll(o);
                if travel > 0 && max > 0 {
                    let p = self.pl_mut(o);
                    let to = (p.down_scroll + (py - p.down_y) * max / travel).clamp(0, max);
                    if to != p.scroll_px {
                        p.scroll_px = to;
                        self.repaint();
                    }
                }
                return;
            }
            ListBarPress::Up | ListBarPress::Down | ListBarPress::Track => return,
            ListBarPress::None => {}
        }
        let p = self.pl(o);
        if !p.dragged && (py - p.down_y).abs() < DRAG_SLOP {
            return;
        }
        let max = self.pl_max_scroll(o);
        let p = self.pl_mut(o);
        p.dragged = true;
        p.scroll_px = (p.down_scroll - (py - p.down_y)).clamp(0, max.max(0));
        self.repaint();
    }

    pub(crate) fn pl_pointer_up(&mut self, o: ObjId, py: i32, inside: bool) {
        let press = std::mem::take(&mut self.pl_mut(o).bar_press);
        if press != ListBarPress::None {
            self.repaint();
            return;
        }
        if self.pl(o).dragged || !inside {
            return;
        }
        let Some(index) = self.pl_row_at(o, py) else {
            return;
        };
        if self.pointer.ctrl || self.pointer.shift {
            // the selection grows or shrinks as a classic playlist's does: in Winamp a modern
            // skin's playlist is the same window
            self.classic_extend_selection(o, index);
            self.pl_follow_shared_selection();
        } else if index == self.pl(o).selected && self.classic_selected_more.is_empty() {
            self.player.play_track(index);
        } else {
            self.pl_select(o, index);
        }
        self.pl_selection_changed(o);
    }

    /// Whether row `i` of the modern playlist `o` shows as selected: its own selected row, and
    /// with it the other rows of the selection the classic playlist and the modern one share.
    pub(crate) fn pl_row_selected(&self, o: ObjId, i: i32) -> bool {
        let selected = self.pl(o).selected;
        i == selected
            || (selected >= 0
                && self.classic_selected_row == Some(selected)
                && self.classic_selected_more.contains(&i))
    }

    /// The modern playlists show the first row of the shared selection as their own.
    pub(crate) fn pl_follow_shared_selection(&mut self) {
        let first = self.classic_selected_row.unwrap_or(-1);
        let views: Vec<ObjId> = (0..self.objects.len())
            .filter(|&o| matches!(self.objects[o].kind, Kind::PlaylistView(_)))
            .collect();
        for o in views {
            if self.pl(o).selected != first {
                self.pl_mut(o).selected = first;
                self.pl_selection_changed(o);
            }
        }
        self.repaint();
    }

    /// The second tap of a double tap: the row under it is selected and plays.
    pub(crate) fn pl_double_tap(&mut self, o: ObjId, px: i32, py: i32) {
        if px >= self.objects[o].base.rect.right() - PL_BAR {
            return;
        }
        self.dispatch(
            Handle::Gui(o),
            "onleftbuttondblclk",
            &[Value::Int(px), Value::Int(py)],
        );
        if let Some(a) = self.objects[o].base.dbl_click_action.clone() {
            self.run_action(o, &a);
        }
        let Some(index) = self.pl_row_at(o, py) else {
            return;
        };
        self.pl_select(o, index);
        self.player.play_track(index);
        self.pl_selection_changed(o);
    }

    /// Selects entry `index` and tells the host, which keeps the selection its playlist menus act
    /// on, as a classic skin's playlist does (`PLAYLIST_SELECT` with the entry).
    fn pl_select(&mut self, o: ObjId, index: i32) {
        // a plain press leaves one row selected, and the next press with Shift counts from it
        self.classic_select_anchor = Some(index);
        let more = !self.classic_selected_more.is_empty();
        self.classic_selected_more.clear();
        self.classic_selected_row = Some(index);
        if self.pl(o).selected == index && !more {
            return;
        }
        self.pl_mut(o).selected = index;
        self.action(o, "PLAYLIST_SELECT", Some(&index.to_string()), None);
    }

    /// Scrolls a modern skin's playlists by `rows`, down for more than 0, within their songs:
    /// what a host does for its mouse wheel over one. A classic playlist has
    /// [`SkinRuntime::scroll_classic_playlist`], and [`SkinRuntime::scroll_at`] finds the
    /// list under a point.
    pub fn scroll_playlist(&mut self, rows: i32) {
        let views: Vec<ObjId> = (0..self.objects.len())
            .filter(|&o| matches!(self.objects[o].kind, Kind::PlaylistView(_)))
            .collect();
        let mut moved = false;
        for o in views {
            moved |= self.pl_scroll_by(o, rows);
        }
        if moved {
            self.repaint();
        }
    }

    /// Scrolls playlist `o` by `rows` within its songs; true when it moved.
    fn pl_scroll_by(&mut self, o: ObjId, rows: i32) -> bool {
        let max = self.pl_max_scroll(o);
        let to = (self.pl(o).scroll_px + rows * PL_ROW).clamp(0, max);
        let moved = to != self.pl(o).scroll_px;
        self.pl_mut(o).scroll_px = to;
        moved
    }

    /// Scrolls the playlists as little as brings song `row` into view, as Winamp's playlist does
    /// for a selection the keys moved: to the top row when it lies above what shows, to the
    /// bottom row when it lies below, and not at all when it shows already. Both a classic
    /// skin's playlist and a modern skin's, which in Winamp is the same window. A row past
    /// the list counts as the last song.
    pub fn show_playlist_row(&mut self, row: i32) {
        self.bring_row_into_view(row, false);
    }

    /// Scrolls the playlists so that song `row`, the one that plays now, shows in the middle
    /// when it does not show already, as Winamp's playlist follows the song: the list's first
    /// row is `row` less half the rows shown, kept within the songs. Nothing moves while the
    /// song shows. Both a classic skin's playlist and a modern skin's.
    pub fn follow_playlist_song(&mut self, row: i32) {
        self.bring_row_into_view(row, true);
    }

    fn bring_row_into_view(&mut self, row: i32, centre: bool) {
        let len = self.tracks().len() as i32;
        if len == 0 {
            return;
        }
        let row = row.clamp(0, len - 1);
        if let Some(h) = self.object_info("classic.pl").map(|o| o.rect.height) {
            let rows = self.classic_pl_rows(h).max(1);
            let top = self.classic_pl_scroll(h);
            if let Some(to) = row_into_view(row, top, rows, len, centre) {
                self.scroll_classic_playlist(to - top);
            }
        }
        let views: Vec<ObjId> = (0..self.objects.len())
            .filter(|&o| matches!(self.objects[o].kind, Kind::PlaylistView(_)))
            .collect();
        let mut moved = false;
        for o in views {
            let rows = ((self.pl_list_rect(o).height - PL_TOP) / PL_ROW).max(1);
            let top = self.pl(o).scroll_px / PL_ROW;
            if let Some(to) = row_into_view(row, top, rows, len, centre) {
                let px = (to * PL_ROW).clamp(0, self.pl_max_scroll(o));
                if px != self.pl(o).scroll_px {
                    self.pl_mut(o).scroll_px = px;
                    moved = true;
                }
            }
        }
        if moved {
            self.repaint();
        }
    }

    /// Scrolls the list under the point (`x`, `y`) of the stack by `rows`, down for more than
    /// 0: what a host does for its mouse wheel, wherever a skin shows its lists. The list is a
    /// modern skin's playlist, its list of color themes, or a classic playlist window, and
    /// each scrolls within what it holds. False when no list is under the point: the wheel
    /// is then the host's to use for something else.
    pub fn scroll_at(&mut self, x: i32, y: i32, rows: i32) -> bool {
        let Some(o) = self.hit_test_stack(x, y) else {
            return false;
        };
        match self.objects[o].kind {
            Kind::PlaylistView(_) => {
                if self.pl_scroll_by(o, rows) {
                    self.repaint();
                }
            }
            Kind::ColorThemeList(_) => {
                let max = self.themes_max_scroll(o).max(0);
                let to = (self.themes(o).scroll_px + rows * self.themes_row_h()).clamp(0, max);
                if to != self.themes(o).scroll_px {
                    self.themes_mut(o).scroll_px = to;
                    self.repaint();
                }
            }
            Kind::ClassicWindow(crate::classic::ClassicWindow::Playlist) => {
                self.scroll_classic_playlist(rows);
            }
            _ => {
                if rows == 0 {
                    return false;
                }
                let event = if rows < 0 {
                    "onmousewheelup"
                } else {
                    "onmousewheeldown"
                };
                let args = [Value::Int(0), Value::Int(rows.abs())];
                let mut cur = Some(o);
                while let Some(id) = cur {
                    if self
                        .dispatch_for_result(Handle::Gui(id), event, &args)
                        .truthy()
                    {
                        return true;
                    }
                    cur = self.objects[id].base.parent;
                }
                return false;
            }
        }
        true
    }

    /// Shows entry `index` (or none) as the playlists' selection, as the host's playlist
    /// has it after it changed the selection or the list itself; the host is not told back.
    pub fn set_playlist_selection(&mut self, index: Option<i32>) {
        let row = index.filter(|&i| i >= 0 && (i as usize) < self.tracks().len());
        let views: Vec<ObjId> = (0..self.objects.len())
            .filter(|&o| matches!(self.objects[o].kind, Kind::PlaylistView(_)))
            .collect();
        for o in views {
            let selected = row.unwrap_or(-1);
            if self.pl(o).selected != selected {
                self.pl_mut(o).selected = selected;
                self.pl_selection_changed(o);
            }
        }
        if self.classic_selected_row != row || !self.classic_selected_more.is_empty() {
            self.classic_selected_row = row;
            self.classic_selected_more.clear();
            self.repaint();
        }
    }

    /// The entry whose row is at `py`, a point of the window, or `None` past the last one.
    fn pl_row_at(&self, o: ObjId, py: i32) -> Option<i32> {
        let rows_top = self.objects[o].base.rect.top + PL_TOP;
        let index = (py - rows_top + self.pl(o).scroll_px) / PL_ROW;
        if index >= 0 && (index as usize) < self.tracks().len() {
            Some(index)
        } else {
            None
        }
    }

    fn pl_selection_changed(&mut self, o: ObjId) {
        let selected = self.pl(o).selected;
        self.playlist_selected_ms = usize::try_from(selected)
            .ok()
            .and_then(|i| self.tracks().get(i).map(|t| t.length_ms))
            .unwrap_or(0);
        self.invalidate();
    }

    // ---- the status bar ----------------------------------------------------------------------

    /// The status bar's attributes beyond the base ones.
    pub(crate) fn status_bar_set_param(&mut self, o: ObjId, k: &str, value: &str) -> bool {
        let ids = |v: &str| -> Vec<String> {
            v.split([';', ','])
                .map(|s| s.trim().trim_matches(['{', '}']).to_lowercase())
                .filter(|s| !s.is_empty())
                .collect()
        };
        let Kind::LayoutStatus(d) = &mut self.objects[o].kind else {
            return false;
        };
        match k {
            "includeonly" => d.include_only = Some(ids(value)),
            "exclude" => d.exclude = ids(value),
            "bg" => d.background = to_bool(value),
            _ => return false,
        }
        true
    }

    /// The commands of the components in this window: left-hand ones, right-hand ones.
    fn status_commands(&self, o: ObjId) -> (Vec<&'static str>, Vec<&'static str>) {
        fn has_playlist(rt: &SkinRuntime, o: ObjId) -> bool {
            matches!(rt.objects[o].kind, Kind::PlaylistView(_))
                || rt.objects[o]
                    .children()
                    .iter()
                    .any(|c| has_playlist(rt, *c))
        }
        let Kind::LayoutStatus(d) = &self.objects[o].kind else {
            return (Vec::new(), Vec::new());
        };
        let shows = d
            .include_only
            .as_ref()
            .is_none_or(|i| i.iter().any(|s| s == STATUS_PLAYLIST))
            && !d.exclude.iter().any(|s| s == STATUS_PLAYLIST);
        let Some(window) = self.layout_object(o) else {
            return (Vec::new(), Vec::new());
        };
        if has_playlist(self, window) && shows {
            (STATUS_LEFT.to_vec(), STATUS_RIGHT.to_vec())
        } else {
            (Vec::new(), Vec::new())
        }
    }

    /// A command button's cell: its name between two "j"s, 11/10 of that, at least 8 (Wasabi SDK buttwnd).
    fn status_button_width(&mut self, text: &str) -> i32 {
        (self.host.text_width(
            &format!("j{text}j"),
            Some(&FontDef::new("arial", "")),
            STATUS_FONT_SIZE,
            false,
        ) * 11
            / 10)
            .max(STATUS_MIN_W)
    }

    /// The command buttons, left ones then right ones, each with its box, and the field
    /// between the two groups. The buttons fill the bar's height and sit edge to edge from
    /// its ends, as the reference VM shows in MMD3 and the wasabi base alike.
    fn status_cells(&mut self, o: ObjId) -> (Vec<(&'static str, Rect)>, Rect) {
        let rect = self.objects[o].base.rect;
        let (left, right) = self.status_commands(o);
        let (top, h) = (rect.top, rect.height);
        let mut cells = Vec::new();
        let mut x = rect.left;
        for c in left {
            let w = self.status_button_width(c);
            cells.push((c, Rect::new(x, top, w, h)));
            x += w;
        }
        let mut r = rect.right();
        let mut right_cells = Vec::new();
        for c in right.into_iter().rev() {
            let w = self.status_button_width(c);
            r -= w;
            right_cells.push((c, Rect::new(r, top, w, h)));
        }
        right_cells.reverse();
        cells.extend(right_cells);
        (cells, Rect::new(x, top, (r - x).max(0), h))
    }

    /// Lays the status bar's field group out between its two groups of buttons.
    pub(crate) fn status_lay_out_field(&mut self, o: ObjId) {
        let alpha = self.objects[o].base.effective_alpha;
        let (_, field) = self.status_cells(o);
        for c in self.objects[o].children().to_vec() {
            self.layout_in(c, field, alpha);
        }
    }

    /// The status bar's command buttons, drawn over its field.
    pub(crate) fn draw_status_bar(&mut self, o: ObjId, out: &mut Vec<DrawCmd>) {
        let rect = self.objects[o].base.rect;
        if rect.width <= 0 || rect.height <= 0 {
            return;
        }
        let alpha = self.objects[o].base.effective_alpha;
        let pressed = match &self.objects[o].kind {
            Kind::LayoutStatus(d) => d.pressed,
            _ => None,
        };
        let (cells, _) = self.status_cells(o);
        for (i, (c, r)) in cells.into_iter().enumerate() {
            self.status_button(out, c, r, alpha, pressed == Some(i));
        }
    }

    /// The command button at a point of the bar: its place among the buttons, its command.
    pub(crate) fn status_button_at(
        &mut self,
        o: ObjId,
        px: i32,
        py: i32,
    ) -> Option<(usize, &'static str)> {
        let (cells, _) = self.status_cells(o);
        cells
            .into_iter()
            .enumerate()
            .find(|(_, (_, r))| r.contains(px, py))
            .map(|(i, (c, _))| (i, c))
    }

    /// The command of the first status bar's button under a point, for the tests.
    #[cfg(test)]
    pub(crate) fn status_button_at_for_test(&mut self, px: i32, py: i32) -> Option<&'static str> {
        let bar = (0..self.objects.len())
            .find(|&o| matches!(self.objects[o].kind, Kind::LayoutStatus(_)))?;
        self.status_button_at(bar, px, py).map(|(_, c)| c)
    }

    fn status_set_pressed(&mut self, o: ObjId, pressed: Option<usize>) {
        if let Kind::LayoutStatus(d) = &mut self.objects[o].kind {
            if d.pressed != pressed {
                d.pressed = pressed;
                self.repaint();
            }
        }
    }

    pub(crate) fn status_pointer_down(&mut self, o: ObjId, px: i32, py: i32) {
        let at = self.status_button_at(o, px, py).map(|(i, _)| i);
        self.status_set_pressed(o, at);
    }

    /// A release on the button it went down on runs that button's command: the playlist's
    /// Add, Rem, Sel, Misc and List ask the app for their menus, as a modern skin's
    /// playlist buttons do (`PE_ADD`..`PE_LIST`), with the button's box for the menu to open at.
    pub(crate) fn status_pointer_up(&mut self, o: ObjId, px: i32, py: i32) {
        let held = match &self.objects[o].kind {
            Kind::LayoutStatus(d) => d.pressed,
            _ => None,
        };
        self.status_set_pressed(o, None);
        let Some((i, command)) = self.status_button_at(o, px, py) else {
            return;
        };
        if held != Some(i) || self.pointer.press_ended {
            return;
        }
        let action = match command {
            "Add" => "PE_ADD",
            "Rem" => "PE_REM",
            "Sel" => "PE_SEL",
            "Misc" => "PE_MISC",
            "List" => "PE_LIST",
            _ => return,
        };
        let (cells, _) = self.status_cells(o);
        let cell = cells[i].1;
        self.action_from = self.layout_object(o).map(|l| self.stack_rect_in(l, cell));
        self.action(o, action, None, None);
    }

    fn status_button(
        &mut self,
        out: &mut Vec<DrawCmd>,
        text: &str,
        r: Rect,
        alpha: i32,
        pressed: bool,
    ) {
        self.draw_framed_button(out, r, alpha, pressed);
        let color = self.color("wasabi.button.text").unwrap_or(Rgb(0));
        out.push(text_cmd(
            text.to_string(),
            Some(FontDef::new("arial", "")),
            STATUS_FONT_SIZE,
            color,
            r,
            Align::Center,
            alpha,
            false,
        ));
    }
}

/// `tile` repeated over `area`, each tile `tw` x `th`, the last column and row cut to fit.
fn tile_over(out: &mut Vec<DrawCmd>, tile: &BitmapDef, tw: i32, th: i32, area: Rect, alpha: i32) {
    if tw <= 0 || th <= 0 {
        return;
    }
    let mut y = area.top;
    while y < area.bottom() {
        let mut x = area.left;
        while x < area.right() {
            let w = tw.min(area.right() - x);
            let h = th.min(area.bottom() - y);
            let part = if w == tw && h == th {
                tile.clone()
            } else {
                tile.part(tile.x, tile.y, Some(w), Some(h))
            };
            out.push(DrawCmd::image(part, Rect::new(x, y, w, h), alpha));
            x += tw;
        }
        y += th;
    }
}

/// A scrollbar part tinted like the arrows: a track picture names no gammagroup, and Winamp
/// still tints it "Scrollbar Buttons".
fn tinted(b: BitmapDef, group: Option<&std::rc::Rc<str>>) -> BitmapDef {
    if b.gamma_group.is_some() {
        b
    } else {
        BitmapDef {
            gamma_group: group.cloned(),
            ..b
        }
    }
}

/// Where a list showing `rows` rows from row `top`, of `len` songs, starts for row `row` to
/// show: `None` when it shows already. As little as brings it into view, or with `centre`
/// in the middle, as Winamp's playlist follows the song that plays.
fn row_into_view(row: i32, top: i32, rows: i32, len: i32, centre: bool) -> Option<i32> {
    if (top..top + rows).contains(&row) {
        return None;
    }
    if !centre {
        return Some(if row < top { row } else { row - rows + 1 });
    }
    let to = (row - rows / 2).min(len - rows);
    Some(to.max(0))
}

/// The colors of a playlist's scrollbar: the border around the channel, the light lines at its
/// sides and the channel.
struct BarColors {
    border: Rgb,
    light: Rgb,
    channel: Rgb,
}

/// The largest of an RGB color's three parts.
fn brightest(rgb: u32) -> u32 {
    (rgb >> 16 & 0xFF).max(rgb >> 8 & 0xFF).max(rgb & 0xFF)
}

/// `rgb` with its red and blue parts traded.
fn swap_red_blue(rgb: u32) -> u32 {
    (rgb & 0xFF) << 16 | (rgb & 0xFF00) | (rgb >> 16 & 0xFF)
}
