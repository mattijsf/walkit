// SPDX-License-Identifier: GPL-3.0-or-later

//! Touches: what a finger at a point of the stack means, presses, moves and releases, the
//! skin's menus, and the button actions and config values the objects drive.

use std::collections::HashMap;

use super::{SkinRuntime, HOST_WINDOWS};
use crate::draw::Rect;
use crate::gui::{Kind, ObjId};
use crate::host::SkinMenu;
use crate::maki::{Handle, Value};

/// How long the mouse rests on an object before its tooltip shows, in ms.
const TOOLTIP_DELAY: i64 = 350;
/// How long a tooltip shows, in ms.
const TOOLTIP_SHOWN: i64 = 3000;
/// Menus a script may pop in reply to one touch; more answer 0 without showing.
const MAX_MENUS_PER_GESTURE: i32 = 3;
/// The id of a wasabi title bar's group, and of the layer over the whole bar that takes its drags.
const TITLE_BAR: &str = "wasabi.titlebar";
const TITLE_BAR_TRAP: &str = "mousetrap";
/// The edges a resize grip's `resize` names.
const GRIP_EDGES: [&str; 4] = ["left", "right", "top", "bottom"];
/// Maps a key name (e.g. `"a"`, `"ctrl+p"`, `"Escape"`, `"Enter"`) to a Windows virtual-key code.
fn virtual_key_code(key: &str) -> i32 {
    let base = key.rsplit('+').next().unwrap_or(key).trim();
    match base.to_lowercase().as_str() {
        "backspace" => 8,
        "tab" => 9,
        "enter" | "return" => 13,
        "escape" | "esc" => 27,
        "space" | " " => 32,
        "pageup" => 33,
        "pagedown" => 34,
        "end" => 35,
        "home" => 36,
        "arrowleft" | "left" => 37,
        "arrowup" | "up" => 38,
        "arrowright" | "right" => 39,
        "arrowdown" | "down" => 40,
        "insert" => 45,
        "delete" | "del" => 46,
        "shift" => 16,
        "control" | "ctrl" => 17,
        "alt" | "menu" => 18,
        "meta" | "super" => 91,
        _ => {
            let mut chars = base.chars();
            match (chars.next(), chars.next()) {
                (Some(c), None) => c.to_ascii_uppercase() as i32,
                _ => 0,
            }
        }
    }
}

/// The actions whose state `action_state` reads.
const STATE_ACTIONS: [&str; 3] = ["TOGGLE", "EQ_TOGGLE", "EQ_AUTO"];
/// The events of a press or a move; an object a script watches only for others takes no touch beside it.
const POINTER_EVENTS: [&str; 9] = [
    "onleftbuttondown",
    "onleftbuttonup",
    "onrightbuttondown",
    "onrightbuttonup",
    "onleftbuttondblclk",
    "onrightbuttondblclk",
    "onmousemove",
    "onleftclick",
    "onrightclick",
];
/// The events a tap fires on an object that is not a control: the left button going down and up.
const TAP_EVENTS: [&str; 2] = ["onleftbuttondown", "onleftbuttonup"];
/// The event of a finger moving while it presses.
const FOLLOW_EVENTS: [&str; 1] = ["onmousemove"];
/// The event of the left button going down.
const PRESS_EVENTS: [&str; 1] = ["onleftbuttondown"];

/// A drag on a resize grip: the window it resizes, the edges it moves, and where the finger
/// went down and the window's size then, in the window's pixels.
#[derive(Debug, Clone)]
struct Resize {
    window: ObjId,
    edges: String,
    x: i32,
    y: i32,
    size: (i32, i32),
    /// The steps the size takes, for a classic skin's grip.
    steps: Option<(i32, i32)>,
}

/// A press its object has not heard yet: the object, and the point of the stack the finger went down on.
#[derive(Debug, Clone, Copy)]
struct DeferredPress {
    target: ObjId,
    sx: i32,
    sy: i32,
}

/// The object with a skin menu a touch landed on: the touch's seq, and the point in the object's window.
#[derive(Debug, Clone, Copy)]
struct MenuAim {
    seq: i32,
    target: ObjId,
    x: i32,
    y: i32,
}

/// What the pointer machinery keeps between calls.
#[derive(Debug, Default)]
pub(crate) struct PointerState {
    captured_origin: Rect,
    /// The scale of the window the press went down in; 0 before any press.
    captured_scale: f32,
    /// Where the last touch went down, in the stack.
    down_at: Option<(i32, i32)>,
    deferred: Option<DeferredPress>,
    resizing: Option<Resize>,
    menu_aim: Option<MenuAim>,
    move_seq: Option<i32>,
    aimed: Option<ObjId>,
    pub(crate) gesture_depth: i32,
    menus_this_gesture: i32,
    menus_ended: bool,
    pub(crate) picked_this_gesture: bool,
    pub(crate) press_ended: bool,
    entered: bool,
    /// The object the pointer is over with no button held, for a host with a mouse.
    pub(crate) hovered: Option<ObjId>,
    /// Last known pointer position as `(layout, x, y)` in layout pixels; `None` after `pointer_leave`.
    pub(crate) over: Option<(ObjId, i32, i32)>,
    /// Whether the host has a mouse: it said where the pointer is with no button held.
    mouse: bool,
    /// When the mouse came onto the hovered object, for its tooltip.
    tip_since: Option<i64>,
    cancelling: bool,
    menu_refusals_logged: Vec<String>,
    /// What `has_skin_menu` answered for each object since the last layout pass.
    pub(crate) skin_menus: HashMap<ObjId, bool>,
    skin_menu_reads: i64,
    /// Whether the moves and the release of the press now held land exactly where they say: a
    /// host's magnifier steers them, so no touch slop keeps the press on its control.
    pub(crate) precise: bool,
    /// The keys held with the press now held, as the host said before it went down: Ctrl, and Shift.
    pub(crate) ctrl: bool,
    pub(crate) shift: bool,
}

impl SkinRuntime {
    /// The window under a point of the stack, or the nearest within the touch slop.
    pub(crate) fn window_at(&mut self, x: i32, y: i32) -> Option<ObjId> {
        if self.needs_layout {
            self.do_layout();
        }
        if let Some(a) = self.pointer.aimed {
            return Some(a);
        }
        let windows = self.z_windows();
        // apart, a window takes a touch only where it docks: Winamp Modern's main window is
        // shaped around its closed drawer, and a touch there reaches the window under it
        if self.free_windows() {
            if let Some(w) = windows
                .iter()
                .rev()
                .find(|l| self.docking_rect(**l).contains(x, y))
            {
                return Some(*w);
            }
        }
        let distance2 = |r: Rect| -> i64 {
            let dx = (r.left - x).max(0).max(x - (r.right() - 1)) as i64;
            let dy = (r.top - y).max(0).max(y - (r.bottom() - 1)) as i64;
            dx * dx + dy * dy
        };
        if let Some(w) = windows
            .iter()
            .rev()
            .find(|l| self.window_rect_of(**l).contains(x, y))
        {
            return Some(*w);
        }
        let slop = self.touch_slop as i64;
        windows
            .iter()
            .copied()
            .min_by_key(|l| distance2(self.window_rect_of(*l)))
            .filter(|l| distance2(self.window_rect_of(*l)) <= slop * slop)
    }

    /// Runs `block` with the point `x`, `y` of `window` as a point of the stack, the touch kept to that window.
    fn in_window<T>(
        &mut self,
        window: crate::host::WindowId,
        x: i32,
        y: i32,
        block: impl FnOnce(&mut Self, i32, i32) -> T,
    ) -> T {
        let l = self.layouts_by_id_lookup(window);
        if self.needs_layout {
            self.do_layout();
        }
        let origin = self.window_rect_of(l);
        let before = self.pointer.aimed;
        self.pointer.aimed = Some(l);
        let r = block(self, origin.left + x, origin.top + y);
        self.pointer.aimed = before;
        r
    }

    fn layouts_by_id_lookup(&self, id: crate::host::WindowId) -> ObjId {
        self.layouts_by_id[(id.0 as usize).wrapping_sub(1)]
    }

    /// `pointer_down` at a point of `window`, in that window's pixels.
    pub fn pointer_down_in(&mut self, window: crate::host::WindowId, x: i32, y: i32, seq: i32) {
        self.in_window(window, x, y, |rt, sx, sy| rt.pointer_down(sx, sy, seq));
    }

    /// `pointer_move` at a point of `window`, in that window's pixels.
    pub fn pointer_move_in(&mut self, window: crate::host::WindowId, x: i32, y: i32) {
        self.in_window(window, x, y, |rt, sx, sy| rt.pointer_move(sx, sy));
    }

    /// `pointer_up` at a point of `window`, in that window's pixels.
    pub fn pointer_up_in(&mut self, window: crate::host::WindowId, x: i32, y: i32) {
        self.in_window(window, x, y, |rt, sx, sy| rt.pointer_up(sx, sy));
    }

    /// The pointer moves over the skin with no button held, at a point of the stack: for a host
    /// with a mouse. The object under it hears `onEnterArea`, the one it left `onLeaveArea`, and
    /// the one under it `onMouseMove`, as Winamp's do; a button shows its `hoverimage`. While a
    /// press is held its own moves go to `pointer_move`, and this does nothing.
    pub fn pointer_hover(&mut self, sx: i32, sy: i32) {
        self.hover_at(Some((sx, sy)));
    }

    /// `pointer_hover` at a point of `window`, in that window's pixels.
    pub fn pointer_hover_in(&mut self, window: crate::host::WindowId, x: i32, y: i32) {
        self.in_window(window, x, y, |rt, sx, sy| rt.hover_at(Some((sx, sy))));
    }

    /// The pointer has left the skin's windows: the object it was over hears `onLeaveArea`.
    pub fn pointer_leave(&mut self) {
        self.hover_at(None);
    }

    /// A key went down: notifies `System.onKeyDown(key)` and the focused window's `onKeyDown`.
    /// Returns whether any script handler ran.
    pub fn key_down(&mut self, key: &str) -> bool {
        if key.is_empty() {
            return false;
        }
        let code = virtual_key_code(key);
        if code != 0 {
            self.held_keys.insert(code);
        }
        let mut ran = 0;
        let key_val = Value::string(key.to_string());
        for s in 0..self.systems.len() {
            if self.systems[s].started {
                ran += self.dispatch(
                    Handle::System(s),
                    "onkeydown",
                    std::slice::from_ref(&key_val),
                );
            }
        }
        if let Some(target) = self.focused.or_else(|| self.main_layout()) {
            ran += self.dispatch(Handle::Gui(target), "onkeydown", &[Value::Int(code)]);
        }
        ran > 0
    }

    /// A key went up: notifies the focused window's `onKeyUp`. Returns whether any handler ran.
    pub fn key_up(&mut self, key: &str) -> bool {
        if key.is_empty() {
            return false;
        }
        let code = virtual_key_code(key);
        if code != 0 {
            self.held_keys.remove(&code);
        }
        let Some(target) = self.focused.or_else(|| self.main_layout()) else {
            return false;
        };
        self.dispatch(Handle::Gui(target), "onkeyup", &[Value::Int(code)]) > 0
    }

    /// A character was typed: notifies the focused window's `onChar`. Returns whether any handler ran.
    pub fn key_char(&mut self, ch: &str) -> bool {
        if ch.is_empty() {
            return false;
        }
        let Some(target) = self.focused.or_else(|| self.main_layout()) else {
            return false;
        };
        self.dispatch(
            Handle::Gui(target),
            "onchar",
            &[Value::string(ch.to_string())],
        ) > 0
    }

    /// The object the pointer is over with no button held, after `pointer_hover`.
    fn hover_at(&mut self, at: Option<(i32, i32)>) {
        self.pointer.mouse = true;
        if self.captured.is_some() || self.pointer.deferred.is_some() {
            return;
        }
        if self.needs_layout {
            self.do_layout();
        }
        self.pointer.over = None;
        let under = at.and_then(|(sx, sy)| {
            let l = self.pointer.aimed.or_else(|| self.window_under(sx, sy))?;
            let (x, y) = self.layout_point(l, sx, sy);
            self.pointer.over = Some((l, x, y));
            self.hit_test(l, x, y).map(|o| (o, x, y))
        });
        let now = under.map(|(o, _, _)| o);
        // as in Winamp, the move that leaves an object is that object's last, and the object
        // the pointer came onto hears it come in with the next move
        if let Some(was) = self.pointer.hovered.filter(|was| Some(*was) != now) {
            self.pointer.hovered = None;
            if self.all_objects.contains(&was) {
                self.hover_shown(was);
                self.dispatch(Handle::Gui(was), "onleavearea", &[]);
                if let Some((sx, sy)) = at {
                    let (x, y) = self
                        .layout_object(was)
                        .map_or((sx, sy), |l| self.layout_point(l, sx, sy));
                    self.dispatch(
                        Handle::Gui(was),
                        "onmousemove",
                        &[Value::Int(x), Value::Int(y)],
                    );
                }
            }
            return;
        }
        let Some((o, x, y)) = under else { return };
        if self.pointer.hovered.is_none() {
            self.pointer.hovered = Some(o);
            self.pointer.tip_since = Some(self.now());
            self.hover_shown(o);
            self.dispatch(Handle::Gui(o), "onenterarea", &[]);
        }
        if self.pointer.hovered == Some(o) {
            self.dispatch(
                Handle::Gui(o),
                "onmousemove",
                &[Value::Int(x), Value::Int(y)],
            );
        }
    }

    /// A mouse held on `o` moved to a point of the stack: off the object it hears
    /// `onLeaveArea` and a button shows itself up, back on it hears `onEnterArea` and shows
    /// itself down again, as Winamp's objects do while they hold the mouse. A slider, a list
    /// and a divider being dragged hear nothing of it until the release.
    fn held_over(&mut self, o: ObjId, sx: i32, sy: i32) {
        if matches!(
            self.objects[o].kind,
            Kind::Slider(_)
                | Kind::ClassicWindow(_)
                | Kind::PlaylistView(_)
                | Kind::ColorThemeList(_)
                | Kind::LayoutStatus(_)
                | Kind::Menu(_)
                | Kind::Frame(_)
        ) || self.pointer.resizing.is_some()
        {
            return;
        }
        let over = self
            .pointer
            .aimed
            .or_else(|| self.window_under(sx, sy))
            .and_then(|l| {
                let (x, y) = self.layout_point(l, sx, sy);
                self.hit_test(l, x, y)
            })
            == Some(o);
        if over == self.pointer.entered {
            return;
        }
        if let Kind::Button(b) = &mut self.objects[o].kind {
            b.pressed = over;
            self.repaint();
        }
        if over {
            self.pointer.entered = true;
            self.dispatch(Handle::Gui(o), "onenterarea", &[]);
        } else {
            self.leave_area(o);
        }
    }

    /// The tooltip to show now: the hovered object's `tooltip`, from 350 ms after the mouse came
    /// onto it until 3 s later, as Winamp 5.666 shows it. None during a press, and after one until
    /// the mouse comes onto an object again. The host draws it beside the mouse and asks again
    /// at [`SkinRuntime::next_due_at`].
    pub fn tooltip(&mut self) -> Option<String> {
        let since = self.pointer.tip_since?;
        let o = self
            .pointer
            .hovered
            .filter(|o| self.all_objects.contains(o))?;
        if self.captured.is_some() || !self.objects[o].base.visible {
            return None;
        }
        let held = self.now() - since;
        if !(TOOLTIP_DELAY..TOOLTIP_DELAY + TOOLTIP_SHOWN).contains(&held) {
            return None;
        }
        self.objects[o]
            .base
            .tooltip
            .clone()
            .filter(|t| !t.trim().is_empty())
    }

    /// When the tooltip next shows or goes, for `next_due_at`.
    pub(crate) fn tooltip_due_at(&self) -> Option<i64> {
        let since = self.pointer.tip_since?;
        let o = self.pointer.hovered?;
        self.objects.get(o)?.base.tooltip.as_ref()?;
        let now = self.now();
        [since + TOOLTIP_DELAY, since + TOOLTIP_DELAY + TOOLTIP_SHOWN]
            .into_iter()
            .find(|t| *t > now)
    }

    /// Whether the pointer is over `o` with no button held.
    pub(crate) fn hovered(&self, o: ObjId) -> bool {
        self.pointer.hovered == Some(o) && self.captured.is_none()
    }

    /// Draws `o` again when it shows the pointer over it.
    fn hover_shown(&mut self, o: ObjId) {
        let shows = match &self.objects[o].kind {
            Kind::Button(b) => b.hover_image.is_some(),
            Kind::Slider(s) => s.hover_thumb.is_some(),
            _ => false,
        };
        if shows {
            self.repaint();
        }
    }

    /// `double_tap` at a point of `window`, in that window's pixels.
    pub fn double_tap_in(&mut self, window: crate::host::WindowId, x: i32, y: i32, seq: i32) {
        self.in_window(window, x, y, |rt, sx, sy| rt.double_tap(sx, sy, seq));
    }

    /// A point of the stack in the pressed window's layout pixels.
    fn captured_local(&self, sx: i32, sy: i32) -> (i32, i32) {
        let at = self.pointer.captured_origin;
        let s = if self.pointer.captured_scale > 0.0 {
            self.pointer.captured_scale
        } else {
            1.0
        };
        (
            ((sx - at.left) as f32 / s).floor() as i32,
            ((sy - at.top) as f32 / s).floor() as i32,
        )
    }

    /// The topmost object at a point of the stack.
    pub(crate) fn hit_test_stack(&mut self, x: i32, y: i32) -> Option<ObjId> {
        let l = self.window_at(x, y)?;
        let (x, y) = self.layout_point(l, x, y);
        self.hit_test(l, x, y)
    }

    /// What a press at a point of the stack would take hold of in a modern skin: a frame's
    /// divider or a window's resize grip, by the way it is dragged, else the arrow. While a
    /// divider or a grip is dragged the answer is its shape wherever the pointer is. For the
    /// cursor of a host with a mouse.
    pub fn pointer_shape_at(&mut self, x: i32, y: i32) -> crate::host::PointerShape {
        use crate::host::PointerShape;
        if let Some(held) = self.captured {
            if self.frame_dragging(held) {
                return self.frame_pointer_shape(held);
            }
            if self.pointer.resizing.is_some() {
                return self.grip_pointer_shape(held);
            }
        }
        if self.needs_layout {
            self.do_layout();
        }
        let Some(l) = self.window_under(x, y) else {
            return PointerShape::Arrow;
        };
        let (px, py) = self.layout_point(l, x, y);
        match self.hit_test(l, px, py) {
            Some(o) if self.frame_divider_at(o, px, py) => self.frame_pointer_shape(o),
            Some(o) if self.is_grip(o) => self.grip_pointer_shape(o),
            // beside a divider a press takes it unless something else is nearer to hand
            _ if self.frame_divider_near(l, px, py).is_some() => match self.touch_target(x, y) {
                Some(o) if self.frame_divider_in_reach(o, px, py) => self.frame_pointer_shape(o),
                _ => PointerShape::Arrow,
            },
            _ => PointerShape::Arrow,
        }
    }

    /// Whether a point of the window is on frame `o`'s divider or within the touch slop of it.
    pub(crate) fn frame_divider_in_reach(&self, o: ObjId, px: i32, py: i32) -> bool {
        let slop2 = (self.touch_slop as i64) * (self.touch_slop as i64);
        self.frame_divider_distance2(o, px, py)
            .is_some_and(|d| d <= slop2)
    }

    /// The frame of `window` whose divider is nearest a point, within the touch slop.
    fn frame_divider_near(&mut self, window: ObjId, px: i32, py: i32) -> Option<ObjId> {
        let mut best: Option<(ObjId, i64)> = None;
        for o in self.all_objects.clone() {
            if !matches!(self.objects[o].kind, Kind::Frame(_))
                || !self.frame_divider_in_reach(o, px, py)
                || self.layout_object(o) != Some(window)
                || !self.touchable(o, true)
            {
                continue;
            }
            let d = self.frame_divider_distance2(o, px, py).unwrap_or(i64::MAX);
            if best.is_none_or(|(_, bd)| d < bd) {
                best = Some((o, d));
            }
        }
        best.map(|(o, _)| o)
    }

    /// The cursor over a resize grip, by the edges its `resize` names.
    fn grip_pointer_shape(&self, o: ObjId) -> crate::host::PointerShape {
        use crate::host::PointerShape;
        let edges = self.objects[o]
            .base
            .attr("resize")
            .map(|e| e.to_lowercase())
            .unwrap_or_default();
        let has = |edge: &str| edges.contains(edge);
        let across = has("left") || has("right");
        let down = has("top") || has("bottom");
        match (across, down) {
            (true, true) if has("left") == has("top") => PointerShape::Diagonal,
            (true, true) => PointerShape::OtherDiagonal,
            (true, false) => PointerShape::LeftRight,
            (false, true) => PointerShape::UpDown,
            (false, false) => PointerShape::Arrow,
        }
    }

    /// Whether a touch on `o` does something: a control, or an object a script listens to.
    fn reacts(&self, o: ObjId) -> bool {
        self.is_control(o) || self.scripts.iter().any(|s| s.listens_to(Handle::Gui(o)))
    }

    fn is_control(&self, o: ObjId) -> bool {
        matches!(
            self.objects[o].kind,
            Kind::Button(_)
                | Kind::Slider(_)
                | Kind::ColorThemeList(_)
                | Kind::PlaylistView(_)
                | Kind::ClassicWindow(_)
        ) || self.is_grip(o)
    }

    /// Whether a classic stack stretches to fill the view, where its grips size nothing.
    pub(crate) fn classic_filled(&self) -> bool {
        self.stretch_last && self.view_size.is_some() && !self.free_windows()
    }

    /// Whether `o` is a window's resize grip: its `resize`, as a script last set it, names an edge, and it lies in a window.
    pub(crate) fn is_grip(&self, o: ObjId) -> bool {
        let Some(edges) = self.objects[o]
            .base
            .attr("resize")
            .map(|e| e.to_lowercase())
        else {
            return false;
        };
        self.layout_object(o).is_some() && GRIP_EDGES.iter().any(|e| edges.contains(e))
    }

    /// Sizes the window as the finger at `x`, `y` drags its grip, as Winamp sizes it. Apart,
    /// the edges the grip moves snap to the viewport and to the other windows, and a window
    /// whose left or top edge moves keeps its right or bottom edge where it was.
    fn drag_grip(&mut self, r: &Resize, x: i32, y: i32) {
        let l = r.window;
        let (mut w, mut h) = r.size;
        if r.edges.contains("right") {
            w += x - r.x;
        }
        if r.edges.contains("left") {
            w -= x - r.x;
        }
        if r.edges.contains("bottom") {
            h += y - r.y;
        }
        if r.edges.contains("top") {
            h -= y - r.y;
        }
        let apart = self.free_windows();
        let at = self.window_rect_of(l);
        let scale = self.layout_scale(l);
        let on_screen = |v: i32| (v as f32 * scale).round() as i32;
        let in_layout = |v: i32| (v as f32 / scale).round() as i32;
        if apart {
            let mut want = Rect::new(at.left, at.top, on_screen(w), on_screen(h));
            if r.edges.contains("left") {
                want.left = at.right() - want.width;
            }
            if r.edges.contains("top") {
                want.top = at.bottom() - want.height;
            }
            let got = self.autodock_edges(l, want, &r.edges);
            w = in_layout(got.width);
            h = in_layout(got.height);
        }
        let (vw, vh) = self.viewport();
        let (vw, vh) = (in_layout(vw).max(r.size.0), in_layout(vh).max(r.size.1));
        let d = self.objects[l].layout().expect("a layout");
        let mut size = (
            within(w, d.min_w, d.max_w, vw),
            within(h, d.min_h, d.max_h, vh),
        );
        if let Some((sw, sh)) = r.steps {
            let horizontal = r.edges.contains("left") || r.edges.contains("right");
            let vertical = r.edges.contains("top") || r.edges.contains("bottom");
            if horizontal {
                size.0 = stepped(size.0, sw, |v| within(v, d.min_w, d.max_w, vw));
            }
            if vertical {
                size.1 = stepped(size.1, sh, |v| within(v, d.min_h, d.max_h, vh));
            }
        }
        if Some(l) != self.main_layout() {
            let d = self.objects[l].layout_mut().expect("a layout");
            d.user_size = Some(size);
            d.script_size = None;
        }
        if apart {
            let x = if r.edges.contains("left") {
                at.right() - on_screen(size.0)
            } else {
                at.left
            };
            let y = if r.edges.contains("top") {
                at.bottom() - on_screen(size.1)
            } else {
                at.top
            };
            let d = self.objects[l].layout_mut().expect("a layout");
            d.view_x = x;
            d.view_y = y;
        }
        if size != self.layout_size(l) {
            self.resize_layout_to(l, size.0, size.1);
        }
    }

    /// The grip drag ends: the window hears that the user resized it.
    fn end_grip(&mut self) {
        let Some(r) = self.pointer.resizing.take() else {
            return;
        };
        let l = r.window;
        let (w, h) = self.layout_size(l);
        let d = self.objects[l].layout().expect("a layout");
        let (vx, vy) = (d.view_x, d.view_y);
        self.dispatch(
            Handle::Gui(l),
            "onuserresize",
            &[Value::Int(vx), Value::Int(vy), Value::Int(w), Value::Int(h)],
        );
    }

    /// Whether a script hears a tap on `o`: one listens to it for the tap events, or to the group
    /// that exposes it as its xui child.
    fn hears_tap(&self, o: ObjId) -> bool {
        self.dispatch_chain(o).iter().any(|c| {
            self.scripts
                .iter()
                .any(|s| s.listens_to_any(Handle::Gui(*c), &TAP_EVENTS))
        })
    }

    /// Whether a script follows the finger across `o`, or across the group that exposes it.
    fn follows_finger(&mut self, o: ObjId) -> bool {
        let chain = self.dispatch_chain(o);
        let mut any = false;
        for c in &chain {
            for s in 0..self.scripts.len() {
                if self.scripts[s].listens_to_any(Handle::Gui(*c), &FOLLOW_EVENTS)
                    || self.scripts[s].reads_mouse(Handle::Gui(*c), &PRESS_EVENTS)
                {
                    any = true;
                }
            }
        }
        self.take_script_logs();
        any
    }

    /// Whether a mouse could click `o` in `window` at one of a few of its points.
    fn clickable(&mut self, o: ObjId, window: ObjId, x: i32, y: i32) -> bool {
        let r = self.objects[o].base.rect;
        let right = r.right() - 1;
        let bottom = r.bottom() - 1;
        let points = [
            (
                x.clamp(r.left, right.max(r.left)),
                y.clamp(r.top, bottom.max(r.top)),
            ),
            ((r.left + right) / 2, (r.top + bottom) / 2),
            (r.left, r.top),
            (right, r.top),
            (r.left, bottom),
            (right, bottom),
        ];
        points.iter().any(|(px, py)| {
            let mut at = self.hit_test(window, *px, *py);
            while let Some(h) = at {
                if h == o {
                    return true;
                }
                at = self.objects[h].base.parent;
            }
            false
        })
    }

    /// Squared distance from a point to `o`'s rectangle; 0 inside.
    pub(crate) fn distance2(&self, o: ObjId, x: i32, y: i32) -> i64 {
        let r = self.objects[o].base.rect;
        let dx = (r.left - x).max(0).max(x - (r.right() - 1)) as i64;
        let dy = (r.top - y).max(0).max(y - (r.bottom() - 1)) as i64;
        dx * dx + dy * dy
    }

    /// What a finger at a point means, in the order the checks below run.
    pub(crate) fn touch_target(&mut self, sx: i32, sy: i32) -> Option<ObjId> {
        let window = self.window_at(sx, sy)?;
        let (x, y) = self.layout_point(window, sx, sy);
        let hit = self.hit_test(window, x, y);
        if let Some(h) = hit {
            if let Some(grip) = self.classic_grip_near(h, x, y) {
                return Some(grip);
            }
            // a status bar is hit only on its command buttons, which sit over the frame's
            // resize corner in MMD3; a move area (like Wasabi:TitleBar's mousetrap) sits over
            // window.top's resize layer so dragging the title bar moves instead of resizing
            if self.is_control(h)
                || self.is_move_area(h)
                || matches!(self.objects[h].kind, Kind::Menu(_) | Kind::LayoutStatus(_))
                || self.frame_divider_at(h, x, y)
            {
                return Some(h);
            }
        }
        if self.touch_slop <= 0 {
            return hit;
        }
        let slop2 = (self.touch_slop as i64) * (self.touch_slop as i64);
        let objects = self.all_objects.clone();
        let nearest = |rt: &mut SkinRuntime,
                       shown: bool,
                       pick: &dyn Fn(&SkinRuntime, ObjId) -> bool|
         -> Option<ObjId> {
            let mut best: Option<(ObjId, i64)> = None;
            for o in objects.iter().rev().copied() {
                if rt.layout_object(o) != Some(window) || !rt.touchable(o, shown) {
                    continue;
                }
                let d = rt.distance2(o, x, y);
                if d > slop2 || !pick(rt, o) {
                    continue;
                }
                if shown && !rt.clickable(o, window, x, y) {
                    continue;
                }
                if best.is_none_or(|(_, bd)| d < bd) {
                    best = Some((o, d));
                }
            }
            best.map(|(o, _)| o)
        };
        let control = nearest(self, true, &|rt, o| rt.is_control(o));
        if let Some(h) = hit {
            if self.hears_tap(h)
                && !control.is_some_and(|c| {
                    self.objects[c]
                        .base
                        .rect
                        .overlaps(&self.objects[h].base.rect)
                })
            {
                return Some(h);
            }
        }
        if let Some(c) = control {
            return Some(c);
        }
        if let Some(h) = hit.filter(|h| self.reacts(*h)) {
            return Some(h);
        }
        // a divider beside the touch, where nothing else takes it
        if let Some(f) = self.frame_divider_near(window, x, y) {
            return Some(f);
        }
        if let Some(o) = nearest(self, false, &|rt, o| {
            !rt.is_control(o)
                && rt
                    .scripts
                    .iter()
                    .any(|s| s.listens_to_any(Handle::Gui(o), &POINTER_EVENTS))
        }) {
            return Some(o);
        }
        hit
    }

    /// Pointer events take points of the stack; objects hear points of their window. `seq`
    /// names this touch for the menu and move targets and `right_click`.
    pub fn pointer_down(&mut self, sx: i32, sy: i32, seq: i32) {
        self.gesture(true, |rt| {
            rt.aim_menu(sx, sy, seq);
            rt.pointer.move_seq = None;
            rt.pointer.precise = false;
            // apart, a press raises its window; a press on the desktop between the windows
            // reaches no window (window_at falls back to the nearest one for the stack)
            if rt.free_windows() {
                if let Some(w) = rt.window_under(sx, sy) {
                    rt.raise_window(w);
                }
            }
            let touched = rt.pointer_down_at(sx, sy);
            // a press on no object moves the window; a press that opened a menu has been let go of, and
            // moves nothing; a press held back from an object with a skin menu moves the window as a
            // press on that object would
            let held = rt.captured.or(rt.pointer.deferred.map(|d| d.target));
            if touched.is_none() || held.is_some_and(|h| rt.moves_window(h)) {
                rt.pointer.move_seq = Some(seq);
                // set out apart, the window under the finger moves with it
                if rt.free_windows() {
                    if let Some(w) = rt.window_under(sx, sy) {
                        rt.free_drag_begin(w, sx, sy);
                    }
                }
            }
        });
    }

    /// Presses what a finger at a point of the stack means, and returns it; `None` for nothing.
    fn pointer_down_at(&mut self, sx: i32, sy: i32) -> Option<ObjId> {
        self.drop_deferred();
        if self.needs_layout {
            self.do_layout();
        }
        let Some(target) = self.touch_target(sx, sy) else {
            self.focused_part = None;
            return None;
        };
        // the touched part takes the keys, as Winamp's playlist window takes them on a press
        self.focused_part = self.part_of(target);
        // the touched window takes the focus, as a press of either mouse button gives it
        if let Some(l) = self.layout_object(target) {
            self.take_focus(l);
        }
        if self.pointer.menu_aim.is_some_and(|a| a.target == target)
            && !matches!(self.objects[target].kind, Kind::Slider(_))
        {
            self.pointer.deferred = Some(DeferredPress { target, sx, sy });
            self.show_pressed(target, true);
            return Some(target);
        }
        self.press(target, sx, sy);
        Some(target)
    }

    /// Shows a held press's button pressed, or no longer; its scripts hear nothing of it.
    fn show_pressed(&mut self, target: ObjId, pressed: bool) {
        if let Kind::Button(b) = &mut self.objects[target].kind {
            b.pressed = pressed;
            self.repaint();
        }
    }

    /// The object hears the button go down at a point of the stack, and the finger come in.
    fn press(&mut self, target: ObjId, sx: i32, sy: i32) {
        // a press hides the tooltip until the mouse comes onto an object again
        self.pointer.tip_since = None;
        let window = self.layout_object(target);
        self.pointer.captured_origin = window.map_or(Rect::EMPTY, |l| self.window_rect_of(l));
        self.pointer.captured_scale = window.map_or(1.0, |l| self.layout_scale(l));
        let (x, y) = self.captured_local(sx, sy);
        self.last_pointer = (x, y);
        self.pointer.over = window.map(|l| (l, x, y));
        self.captured = Some(target);
        if let Some(window) = self.layout_object(target) {
            // a classic stack stretched to fill the view keeps its size: its grip sizes nothing
            let filled =
                self.classic_filled() && self.objects[target].base.id.starts_with("classic.");
            if self.is_grip(target) && !filled {
                let edges = self.objects[target]
                    .base
                    .attr("resize")
                    .unwrap_or("")
                    .to_lowercase();
                let size = self.layout_size(window);
                let steps = self.objects[target]
                    .base
                    .id
                    .starts_with("classic.")
                    .then_some(crate::classic::touch::CLASSIC_SIZE_STEP);
                self.pointer.resizing = Some(Resize {
                    window,
                    edges,
                    x,
                    y,
                    size,
                    steps,
                });
            }
        }
        self.object_pointer_down(target, x, y);
        // a menu the press opened has let go of it already; a mouse over the object has
        // entered it already
        if self.captured == Some(target) {
            let hovered = self.pointer.hovered.take();
            if hovered != Some(target) {
                if let Some(was) = hovered {
                    self.hover_shown(was);
                    self.dispatch(Handle::Gui(was), "onleavearea", &[]);
                }
                self.dispatch(Handle::Gui(target), "onenterarea", &[]);
            }
            self.pointer.entered = true;
        }
    }

    /// The finger moves to a point of the stack.
    pub fn pointer_move(&mut self, sx: i32, sy: i32) {
        self.gesture(false, |rt| rt.pointer_move_at(sx, sy));
    }

    /// Sends the deferred press where the finger went down, unless its object has gone from the skin.
    fn send_deferred(&mut self) {
        let Some(d) = self.pointer.deferred else {
            return;
        };
        self.drop_deferred();
        if self.needs_layout {
            self.do_layout();
        }
        if self.all_objects.contains(&d.target) {
            self.press(d.target, d.sx, d.sy);
        }
    }

    /// Lets the deferred press go unsent: its object hears nothing of it.
    fn drop_deferred(&mut self) {
        let Some(d) = self.pointer.deferred.take() else {
            return;
        };
        self.show_pressed(d.target, false);
    }

    fn pointer_move_at(&mut self, sx: i32, sy: i32) {
        if self.free_dragging() {
            self.free_drag_to(sx, sy);
        }
        if let Some(d) = self.pointer.deferred {
            let dx = sx - d.sx;
            let dy = sy - d.sy;
            // still a tap or a long press
            if !self.pointer.precise && dx * dx + dy * dy <= self.touch_slop * self.touch_slop {
                return;
            }
            self.send_deferred();
        }
        let (x, y) = self.captured_local(sx, sy);
        self.last_pointer = (x, y);
        self.pointer.over = self
            .captured
            .and_then(|c| self.layout_object(c))
            .map(|l| (l, x, y));
        if let Some(r) = self.pointer.resizing.clone() {
            self.drag_grip(&r, x, y);
        }
        if let Some(c) = self.captured {
            if self.pointer.mouse {
                self.held_over(c, sx, sy);
            }
            if let Some(next) = self.eq_band_reached(c, sx, sy) {
                // the band lets go and the one the finger reached takes the drag, as pressed there
                self.object_pointer_up(c, x, y, true);
                self.leave_area(c);
                self.captured = Some(next);
                self.object_pointer_down(next, x, y);
                if self.captured == Some(next) {
                    self.pointer.entered = true;
                    self.dispatch(Handle::Gui(next), "onenterarea", &[]);
                }
                return;
            }
            self.object_pointer_move(c, x, y);
        }
    }

    /// The finger lifts at a point of the stack.
    pub fn pointer_up(&mut self, sx: i32, sy: i32) {
        self.gesture(false, |rt| rt.pointer_up_at(sx, sy));
    }

    fn pointer_up_at(&mut self, sx: i32, sy: i32) {
        // the browser may fold the last move into the release
        if self.free_dragging() {
            self.free_drag_to(sx, sy);
        }
        self.free_drag_end();
        self.send_deferred();
        let (x, y) = self.captured_local(sx, sy);
        self.last_pointer = (x, y);
        if let Some(r) = self.pointer.resizing.clone() {
            self.drag_grip(&r, x, y);
        }
        self.end_grip();
        let Some(target) = self.captured.take() else {
            return;
        };
        // a press a host's magnifier steered onto another control is let go as a click on
        // that control: the one it began on lets go outside, and the one under it is pressed
        // and let go
        if self.pointer.precise {
            if let Some(under) = self.hit_test_stack(sx, sy).filter(|u| {
                *u != target
                    && self.reacts(*u)
                    && !matches!(self.objects[*u].kind, Kind::ClassicWindow(_))
            }) {
                self.object_pointer_up(target, x, y, false);
                self.leave_area(target);
                self.pointer.precise = false;
                self.press(under, sx, sy);
                return self.pointer_up_at(sx, sy);
            }
        }
        // a finger that drifts a little still counts as on the control
        let r = self.objects[target].base.rect;
        let slop = if self.pointer.precise {
            0
        } else {
            self.touch_slop
        };
        let inside = x >= r.left - slop
            && x < r.right() + slop
            && y >= r.top - slop
            && y < r.bottom() + slop;
        self.object_pointer_up(target, x, y, inside);
        if self.pointer.mouse && self.pointer.entered {
            // a mouse let go over the object is still over it: no leave, and it shows so
            self.pointer.entered = false;
            self.pointer.hovered = Some(target);
            self.hover_shown(target);
        } else {
            // off it, the next move of the mouse finds what is under it
            self.leave_area(target);
        }
    }

    /// A second tap of a double tap, at a point of the stack.
    pub fn double_tap(&mut self, sx: i32, sy: i32, seq: i32) {
        self.gesture(true, |rt| {
            rt.aim_menu(sx, sy, seq);
            rt.pointer.move_seq = None;
            rt.double_tap_at(sx, sy);
        });
    }

    fn double_tap_at(&mut self, sx: i32, sy: i32) {
        self.drop_deferred();
        let Some(target) = self.hit_test_stack(sx, sy) else {
            return;
        };
        let (x, y) = match self.layout_object(target) {
            Some(l) => self.layout_point(l, sx, sy),
            None => (sx, sy),
        };
        self.object_double_tap(target, x, y);
    }

    /// The seq of the last press when it landed on an object with a skin menu, else `None`.
    pub fn menu_target(&self) -> Option<i32> {
        self.pointer.menu_aim.map(|a| a.seq)
    }

    /// The seq of the last press when it landed on no object, or the object it pressed moves the
    /// window; none while the windows are apart, where the engine moves them itself.
    pub fn move_target(&self) -> Option<i32> {
        if self.free.on {
            return None;
        }
        self.pointer.move_seq
    }

    /// Whether a drag that starts on `o` moves the window.
    pub(crate) fn moves_window(&mut self, o: ObjId) -> bool {
        if matches!(self.objects[o].kind, Kind::ClassicWindow(_)) {
            return self.classic_moves_window(o);
        }
        if matches!(
            self.objects[o].kind,
            Kind::Slider(_) | Kind::ColorThemeList(_) | Kind::PlaylistView(_)
        ) {
            return false;
        }
        if self.is_grip(o) || self.frame_dragging(o) {
            return false;
        }
        if matches!(self.objects[o].kind, Kind::Button(_) | Kind::Menu(_)) {
            return !self.follows_finger(o);
        }
        self.is_move_area(o) || !self.follows_finger(o)
    }

    /// Whether Winamp moves the window by a drag on `o`: what `o` writes in `move`, else what the
    /// nearest group around it writes; a wasabi title bar's mousetrap moves it unless it says otherwise.
    fn is_move_area(&self, o: ObjId) -> bool {
        if let Some(m) = self.objects[o].base.move_window {
            return m;
        }
        let b = &self.objects[o].base;
        if b.id == TITLE_BAR_TRAP
            && b.parent
                .is_some_and(|p| self.objects[p].base.id == TITLE_BAR)
        {
            return true;
        }
        let mut p = b.parent;
        while let Some(g) = p {
            if let Some(m) = self.objects[g].base.move_window {
                return m;
            }
            p = self.objects[g].base.parent;
        }
        false
    }

    /// Remembers the object with a skin menu under a touch at a point of the stack, or none.
    fn aim_menu(&mut self, sx: i32, sy: i32, seq: i32) {
        if self.needs_layout {
            self.do_layout();
        }
        self.pointer.menu_aim = self.menu_aim_at(sx, sy, seq);
        self.pointer.down_at = Some((sx, sy));
    }

    /// Where the touch going on went down, in the stack; `None` outside a touch.
    pub(crate) fn press_point(&self) -> Option<(i32, i32)> {
        self.pointer
            .down_at
            .filter(|_| self.pointer.gesture_depth > 0)
    }

    fn menu_aim_at(&mut self, sx: i32, sy: i32, seq: i32) -> Option<MenuAim> {
        let window = self.window_at(sx, sy)?;
        let (x, y) = self.layout_point(window, sx, sy);
        if let Some(target) = self.classic_row_menu_at(window, x, y) {
            return Some(MenuAim { seq, target, x, y });
        }
        let target = self.menu_object_at(window, x, y)?;
        Some(MenuAim { seq, target, x, y })
    }

    /// The object a right click at a point of `window` means, among objects with a skin menu only.
    fn menu_object_at(&mut self, window: ObjId, x: i32, y: i32) -> Option<ObjId> {
        let slop2 = (self.touch_slop as i64) * (self.touch_slop as i64);
        let mut best: Option<(ObjId, i64)> = None;
        for o in self.all_objects.clone().into_iter().rev() {
            if self.layout_object(o) != Some(window)
                || self.objects[o].base.ghost
                || !self.touchable(o, true)
            {
                continue;
            }
            let d = self.distance2(o, x, y);
            if d > slop2 {
                continue;
            }
            let has = if let Some(h) = self.pointer.skin_menus.get(&o) {
                *h
            } else {
                let h = self.has_skin_menu(o);
                self.pointer.skin_menus.insert(o, h);
                h
            };
            if has && best.is_none_or(|(_, bd)| d < bd) {
                best = Some((o, d));
            }
        }
        best.map(|(o, _)| o)
    }

    /// Whether a right click on `o` can open a menu of the skin's, read from the scripts'
    /// bytecode without running them.
    pub(crate) fn has_skin_menu(&mut self, o: ObjId) -> bool {
        self.pointer.skin_menu_reads += 1;
        let chain = self.dispatch_chain(o);
        let is_button = matches!(self.objects[o].kind, Kind::Button(_));
        let events = crate::maki::script::right_click_events(is_button);
        let mut reaches = false;
        for c in &chain {
            for s in 0..self.scripts.len() {
                if self.scripts[s].reaches_menu(Handle::Gui(*c), &events) {
                    reaches = true;
                }
            }
        }
        self.take_script_logs();
        if reaches {
            return true;
        }
        let mut called: Vec<String> = Vec::new();
        for c in &chain {
            for s in 0..self.scripts.len() {
                for e in self.scripts[s].events_called(Handle::Gui(*c), &events) {
                    if !called.contains(&e) {
                        called.push(e);
                    }
                }
            }
        }
        let called: Vec<&str> = called.iter().map(|s| s.as_str()).collect();
        let mut any = false;
        if !called.is_empty() {
            for c in &chain {
                for s in 0..self.scripts.len() {
                    if self.scripts[s].reaches_menu(Handle::Gui(*c), &called) {
                        any = true;
                    }
                }
            }
        }
        self.take_script_logs();
        any
    }

    /// Writes the lines the scripts' bytecode walks asked to log.
    fn take_script_logs(&mut self) {
        for s in 0..self.scripts.len() {
            if let Some(line) = self.scripts[s].pending_log.take() {
                self.host.log(&line);
            }
        }
    }

    /// The objects an event on `o` fires on: `o`, then each group that exposes the one before as its xui child.
    fn dispatch_chain(&self, o: ObjId) -> Vec<ObjId> {
        let mut chain = vec![o];
        let mut at = o;
        while let Some(p) = self.objects[at].base.parent {
            let exposes = self.objects[p]
                .group
                .as_ref()
                .is_some_and(|g| g.embed_xui.as_deref() == Some(self.objects[at].base.id.as_str()));
            if !exposes || chain.contains(&p) {
                break;
            }
            chain.push(p);
            at = p;
        }
        chain
    }

    /// A right click on the object the touch `seq` landed on, at the point it landed, as a separate touch.
    pub fn right_click(&mut self, seq: i32) {
        self.gesture(true, |rt| {
            if let Some(aim) = rt.pointer.menu_aim.filter(|a| a.seq == seq) {
                rt.right_click_at(aim);
            }
        });
    }

    fn right_click_at(&mut self, aim: MenuAim) {
        // the touch was a long press: a deferred press goes nowhere
        self.drop_deferred();
        if self.needs_layout {
            self.do_layout();
        }
        if !self.all_objects.contains(&aim.target) {
            return;
        }
        // a press still held lets go first, as a right click takes the mouse
        if self.captured.is_some() {
            self.end_press();
        }
        self.last_pointer = (aim.x, aim.y);
        self.object_right_click(aim.target, aim.x, aim.y);
        if matches!(self.objects[aim.target].kind, Kind::Button(_)) {
            self.dispatch(Handle::Gui(aim.target), "onrightclick", &[]);
        }
    }

    /// Runs `block` as a touch the listener made, from which a script may pop a menu. `fresh`
    /// starts a new touch, whose menu count starts over.
    pub fn gesture<T>(&mut self, fresh: bool, block: impl FnOnce(&mut Self) -> T) -> T {
        self.gesture_begin(fresh);
        let r = block(self);
        self.gesture_end();
        r
    }

    /// Starts a touch the listener made, as [`SkinRuntime::gesture`] does around its block, for
    /// a host across a boundary that cannot pass the block; [`SkinRuntime::gesture_end`] ends it.
    pub fn gesture_begin(&mut self, fresh: bool) {
        if fresh {
            self.pointer.menus_this_gesture = 0;
            self.pointer.menus_ended = false;
            self.pointer.picked_this_gesture = false;
            self.pointer.press_ended = false;
        }
        self.pointer.gesture_depth += 1;
    }

    /// Ends the touch [`SkinRuntime::gesture_begin`] started; one that was not started ends nothing.
    pub fn gesture_end(&mut self) {
        self.pointer.gesture_depth = self.pointer.gesture_depth.saturating_sub(1);
    }

    /// The listener's pick from a menu a script popped, by command id, or 0.
    pub fn menu_choice(&mut self, menu: &SkinMenu) -> i32 {
        let refusal = if self.pointer.gesture_depth == 0 {
            Some("outside a touch".to_string())
        } else if self.pointer.menus_ended {
            Some("after one closed without the listener".to_string())
        } else if self.pointer.cancelling {
            Some("while a press ends without a release".to_string())
        } else if self.pointer.menus_this_gesture >= MAX_MENUS_PER_GESTURE {
            Some(format!("more than {MAX_MENUS_PER_GESTURE} in one touch"))
        } else {
            None
        };
        if let Some(refusal) = refusal {
            if !self.pointer.menu_refusals_logged.contains(&refusal) {
                self.pointer.menu_refusals_logged.push(refusal.clone());
                self.host.log(&format!("popup menu {refusal}: not shown"));
            }
            return 0;
        }
        self.pointer.menus_this_gesture += 1;
        self.end_press();
        let picked = self.host.choose_from_menu(menu);
        if picked.is_none() {
            self.pointer.menus_ended = true;
        }
        if picked.unwrap_or(0) != 0 {
            self.pointer.picked_this_gesture = true;
        }
        picked.unwrap_or(0)
    }

    /// Makes the moves and the release of the press now held land exactly where they say, as a
    /// mouse's do: no touch slop keeps the press on its control or a finger on a button. For a
    /// host's magnifier, which steers the press with a finger geared down; the next
    /// `pointer_down` turns it off.
    pub fn set_pointer_precise(&mut self, precise: bool) {
        self.pointer.precise = precise;
    }

    /// The keys held with the next press, from a keyboard beside a mouse or a finger: Ctrl and
    /// Shift. A classic playlist's row takes them as Winamp's does, Ctrl adding a row to the
    /// selection or taking it out, Shift selecting the rows from the last one picked. They hold
    /// until the host says again.
    pub fn set_pointer_modifiers(&mut self, ctrl: bool, shift: bool) {
        self.pointer.ctrl = ctrl;
        self.pointer.shift = shift;
    }

    /// The controls of the window the press now held is on, in stack pixels, for a host's
    /// magnifier to show and to steer the press between; empty without a press. A classic
    /// window lists each control by the box it answers in, and, while one of its playlist
    /// buttons is held, the pictures of its menu, which ask for the magnifier.
    pub fn press_controls(&mut self) -> Vec<crate::host::TouchControl> {
        if let Some(press) = self.classic_press {
            return self.classic_controls(press);
        }
        let Some(held) = self.captured else {
            return Vec::new();
        };
        let Some(window) = self.layout_object(held) else {
            return Vec::new();
        };
        let at = self.window_rect_of(window);
        self.all_objects
            .clone()
            .into_iter()
            .filter(|o| {
                self.layout_object(*o) == Some(window)
                    && self.is_control(*o)
                    && self.touchable(*o, false)
            })
            .map(|o| {
                let r = self.objects[o].base.rect;
                crate::host::TouchControl {
                    rect: Rect::new(at.left + r.left, at.top + r.top, r.width, r.height),
                    magnify: false,
                }
            })
            .collect()
    }

    /// Ends the press under the finger without a release.
    pub fn pointer_cancel(&mut self) {
        self.gesture(false, |rt| rt.end_press());
    }

    /// Lets go of the pressed object without a release, and tells it the finger left.
    fn end_press(&mut self) {
        self.pointer.press_ended = true;
        self.drop_deferred();
        self.end_grip();
        let Some(held) = self.captured.take() else {
            return;
        };
        self.pointer.cancelling = true;
        self.object_pointer_cancel(held);
        self.pointer.cancelling = false;
        self.leave_area(held);
    }

    /// `onLeaveArea` for `o`, once per press that sent it `onEnterArea`.
    fn leave_area(&mut self, o: ObjId) {
        if !self.pointer.entered {
            return;
        }
        self.pointer.entered = false;
        self.dispatch(Handle::Gui(o), "onleavearea", &[]);
    }

    // ---- actions -----------------------------------------------------------------------------

    /// A button action, as Winamp does it.
    pub(crate) fn action(
        &mut self,
        source: ObjId,
        action: &str,
        param: Option<&str>,
        target: Option<&str>,
    ) {
        let a = action.to_uppercase();
        let point = self.press_point();
        let from = self
            .action_from
            .take()
            .or_else(|| self.stack_rect_of(source))
            .map(|rect| crate::host::ActionFrom { rect, point });
        let source_id = self.objects[source].base.id.clone();
        self.host.log(&format!(
            "action {a} {} from {source_id}",
            param.unwrap_or("")
        ));
        match a.as_str() {
            "PLAY" => self.player.play(),
            "PAUSE" => self.player.pause(),
            "STOP" => self.player.stop(),
            "PREV" => self.player.previous(),
            "NEXT" => self.player.next(),
            "EJECT" => self.player.eject(),
            "VOLUME_UP" => {
                let v = (self.player.volume() + 10).min(255);
                self.player.set_volume(v);
            }
            "VOLUME_DOWN" => {
                let v = (self.player.volume() - 10).max(0);
                self.player.set_volume(v);
            }
            "TOGGLE" => {
                let Some(param) = param else { return };
                let id = param.to_lowercase();
                let id = id.strip_prefix("guid:").unwrap_or(&id).to_string();
                let kind = Self::window_kind(&id);
                let host_owned = self.host.window_open(&kind).is_some();
                let answers = self.host_actions
                    && (host_owned
                        || HOST_WINDOWS.contains(&kind.as_str())
                        || self.toggle_target(&id).is_none());
                if answers {
                    self.host.host_action(&a, Some(&kind), from);
                    // the host owns this window (reports its open state): the skin's frame stays shut
                    if host_owned {
                        self.invalidate();
                        return;
                    }
                }
                self.toggle_window(&id, param);
                self.invalidate();
            }
            "SWITCH" => {
                if let (Some(p), Some(c)) = (
                    param,
                    self.layout_object(source)
                        .and_then(|l| self.objects[l].layout().and_then(|d| d.container)),
                ) {
                    self.switch_to(c, p);
                }
            }
            "CB_PREVPAGE" | "CB_PREV" | "CB_NEXTPAGE" | "CB_NEXT" => {
                if let Some(b) = self.bucket_for(source, target) {
                    self.bucket_page(b, if a.starts_with("CB_PREV") { -1 } else { 1 });
                }
            }
            // a docked window's close button puts it away, unless canclose="0"; the main window stays
            "CLOSE" => {
                let c = self
                    .layout_object(source)
                    .and_then(|l| self.objects[l].layout().and_then(|d| d.container));
                if c.is_some() && c == self.main_container() {
                    if self.host_actions {
                        self.host.host_action(&a, param, from);
                    }
                } else if let Some(c) = c.filter(|c| self.containers[*c].can_close()) {
                    self.close_container(c);
                }
            }
            // VID_1X..ABOUT are a classic skin's: its video window's buttons, its presets
            // button, its playlist's bottom buttons, selections and row menu, the clutter bar's A
            // and D, its logo;
            // PE_ADD..PE_LIST are a modern skin's playlist buttons, whose menus the app shows
            "MINIMIZE" | "SYSMENU" | "CONTROLMENU" | "MENU" | "TRACKINFO" | "VIS_NEXT"
            | "VIS_PREV" | "VIS_MENU" | "VIS_FS" | "VID_FS" | "VID_1X" | "VID_2X" | "VID_TV"
            | "VID_MISC" | "EQ_PRESETS" | "PLAYLIST" | "PLAYLIST_SELECT" | "PLAYLIST_SELECTION"
            | "PLAYLIST_MENU" | "ALWAYS_ON_TOP" | "DOUBLESIZE" | "ABOUT" | "PE_ADD" | "PE_REM"
            | "PE_SEL" | "PE_MISC" | "PE_LIST" => {
                if self.host_actions {
                    self.host.host_action(&a, param, from);
                }
            }
            "EQ_TOGGLE" => {
                let on = !self.player.eq_enabled();
                self.player.set_eq_enabled(on);
            }
            "EQ_AUTO" => {
                let on = !self.config_flags.get("eq_auto").copied().unwrap_or(false);
                self.config_flags.insert("eq_auto".into(), on);
            }
            "TEXT_LARGER" | "TEXT_SMALLER" => {}
            "COLORTHEMES_SWITCH" | "COLORTHEMES_PREVIOUS" | "COLORTHEMES_NEXT" => {
                let parent = self.objects[source].base.parent;
                let named = target.and_then(|t| {
                    parent.and_then(|p| self.find_object(p, t)).or_else(|| {
                        let windows = self.windows();
                        windows.iter().find_map(|l| self.find_object(*l, t))
                    })
                });
                let list = named
                    .filter(|l| matches!(self.objects[*l].kind, Kind::ColorThemeList(_)))
                    .or_else(|| {
                        self.all_objects
                            .iter()
                            .copied()
                            .find(|o| matches!(self.objects[*o].kind, Kind::ColorThemeList(_)))
                    });
                let Some(list) = list else { return };
                match a.as_str() {
                    "COLORTHEMES_SWITCH" => self.themes_switch_to_selected(list),
                    "COLORTHEMES_PREVIOUS" => self.themes_step(list, -1),
                    _ => self.themes_step(list, 1),
                }
                self.invalidate();
            }
            _ => {
                let parent = self.objects[source].base.parent;
                let t = target.and_then(|t| {
                    parent.and_then(|p| self.find_object(p, t)).or_else(|| {
                        let windows = self.windows();
                        windows.iter().find_map(|l| self.find_object(*l, t))
                    })
                });
                if let Some(t) = t {
                    self.dispatch(
                        Handle::Gui(t),
                        "onaction",
                        &[
                            Value::str(action),
                            Value::str(param.unwrap_or("")),
                            Value::Int(0),
                            Value::Int(0),
                            Value::Int(0),
                            Value::Int(0),
                            Value::Obj(Handle::Gui(source)),
                        ],
                    );
                }
            }
        }
        self.invalidate();
    }

    /// A TOGGLE action: opens or closes the window `id` names (falling back to a dynamic
    /// `hold="@all@"` container template when the skin has no dedicated container), or flips a
    /// flag of that name when there is no such window or template.
    fn toggle_window(&mut self, id: &str, param: &str) {
        if let Some(c) = self.toggle_target(id) {
            if self.opened.contains(&c) {
                self.close_container(c);
            } else {
                // a component opened by its GUID takes the focus (Winamp Modern's playlist
                // editor, autofocus); a container shown for the first time does not
                // (Winamp3's EQ), one shown again does
                let takes_focus =
                    param.to_lowercase().contains("guid:") || self.shown_before.contains(&c);
                self.open_container(c);
                if takes_focus {
                    self.focused = self.containers[c].current;
                }
            }
        } else if let Some(template) = self.dynamic_template_for_toggle(id, param) {
            let title = super::build::default_component_title(id);
            if let Some(c) = self.instantiate_dynamic_container(&template, Some(id), title) {
                let takes_focus = param.to_lowercase().contains("guid:");
                self.open_container(c);
                if takes_focus {
                    self.focused = self.containers[c].current;
                }
            }
        } else {
            let key = format!("window:{id}");
            let on = !self.config_flags.get(&key).copied().unwrap_or(false);
            self.config_flags.insert(key, on);
        }
    }

    /// Whether the window or switch a button's action names is on, for its active image.
    pub(crate) fn action_state(&mut self, action: Option<&str>, param: Option<&str>) -> bool {
        match action.map(|a| a.to_uppercase()).as_deref() {
            Some("TOGGLE") => {
                let Some(param) = param else { return false };
                let id = param.to_lowercase();
                let id = id.strip_prefix("guid:").unwrap_or(&id).to_string();
                let kind = Self::window_kind(&id);
                if let Some(open) = self.host.window_open(&kind) {
                    return open;
                }
                match self.toggle_target(&id) {
                    Some(c) => self.is_open(c),
                    None => self
                        .config_flags
                        .get(&format!("window:{id}"))
                        .copied()
                        .unwrap_or(false),
                }
            }
            Some("EQ_TOGGLE") => self.player.eq_enabled(),
            Some("EQ_AUTO") => self.config_flags.get("eq_auto").copied().unwrap_or(false),
            _ => false,
        }
    }

    /// Whether `action_state` reads the state of `action`: a window, EQ on, EQ auto.
    pub(crate) fn has_action_state(action: Option<&str>) -> bool {
        action.is_some_and(|a| STATE_ACTIONS.contains(&a.to_uppercase().as_str()))
    }
}

/// `v` rounded up to a whole number of `step`s, or down when the next step does not fit.
fn stepped(v: i32, step: i32, fit: impl Fn(i32) -> i32) -> i32 {
    let up = crate::classic::touch::classic_step_up(v, step);
    if fit(up) == up {
        up
    } else {
        (v / step * step).max(step)
    }
}

/// `v` kept to at least `min` and at most `max` (none when 0) and `view`, the view's side winning
/// over a minimum.
fn within(v: i32, min: i32, max: i32, view: i32) -> i32 {
    let top = if max > 0 { max.min(view) } else { view };
    v.min(top).max(min.min(top)).max(1)
}
