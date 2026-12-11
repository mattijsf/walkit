// SPDX-License-Identifier: GPL-3.0-or-later
//! The windows set out apart, moved by a drag, docking and snapping as Winamp 5.666 does: the
//! numbers were measured with Winamp Modern on Winamp 5.666 in a VM.

use super::runtime;
use crate::draw::Rect;
use crate::host::Presentation;
use crate::runtime::SkinRuntime;

// a main window 300x200 with a closed drawer under its body (a snap margin of 80 at the
// bottom, as Winamp Modern's main window keeps), a playlist 300x100 and an equalizer 300x60
const PLAYER_XML: &str = concat!(
    r#"<container id="main" name="t" default_visible="1">"#,
    r#"<layout id="normal" w="300" h="200" snapadjustbottom="80">"#,
    r#"<group id="body" x="0" y="0" w="300" h="120" sysregion="1" rectrgn="1"/>"#,
    r#"</layout><layout id="shade" w="300" h="25"/></container>"#,
    r#"<container id="pl" name="Playlist" default_visible="0">"#,
    r#"<layout id="normal" w="300" h="100" linkwidth="shade">"#,
    r#"<layer id="pl.sizer" resize="bottomright" x="-10" relatx="1" y="-10" relaty="1" w="10" h="10"/>"#,
    r#"</layout><layout id="shade" w="200" h="25" linkwidth="normal"/></container>"#,
    r#"<container id="eq" name="Equalizer" default_visible="0"><layout id="normal" w="300" h="60"/></container>"#,
    r#"<container id="ml" name="Library" default_visible="0" default_x="300" default_y="900"><layout id="normal" w="400" h="200"/></container>"#,
);

fn free() -> SkinRuntime {
    let mut rt = runtime(PLAYER_XML);
    rt.load();
    rt.set_presentation(&Presentation {
        viewport: (1000, 1000),
        free_windows: true,
        ..Presentation::default()
    });
    rt
}

fn rect_of(rt: &mut SkinRuntime, id: &str) -> Rect {
    rt.ensure_layout();
    let c = rt.container(id).expect("the container");
    let l = rt.containers[c].current.expect("a layout");
    rt.window_rect_of(l)
}

fn id_of(rt: &SkinRuntime, id: &str) -> crate::host::WindowId {
    let c = rt.container(id).expect("the container");
    let l = rt.containers[c].current.expect("a layout");
    rt.window_id_of(l)
}

/// Drags window `id` by its top-left area (a press on no object moves the window) so that its
/// top-left corner lands at `x`, `y`, in a few steps as a finger moves.
fn drag_to(rt: &mut SkinRuntime, id: &str, x: i32, y: i32) {
    let r = rect_of(rt, id);
    let (gx, gy) = (r.left + 150, r.top + 5);
    let (dx, dy) = (x - r.left, y - r.top);
    rt.pointer_down(gx, gy, 1);
    for i in 1..=4 {
        rt.pointer_move(gx + dx * i / 4, gy + dy * i / 4);
    }
    rt.pointer_up(gx + dx, gy + dy);
}

/// Drags window `id`'s grip (its bottom-right 10x10 sizer) by `dx`, `dy`, in a few steps.
fn resize_by(rt: &mut SkinRuntime, id: &str, dx: i32, dy: i32) {
    let r = rect_of(rt, id);
    let (gx, gy) = (r.right() - 5, r.bottom() - 5);
    rt.pointer_down(gx, gy, 1);
    for i in 1..=4 {
        rt.pointer_move(gx + dx * i / 4, gy + dy * i / 4);
    }
    rt.pointer_up(gx + dx, gy + dy);
}

#[test]
fn windows_start_where_the_stack_puts_them_and_keep_their_sizes() {
    let mut rt = free();
    assert!(rt.open_window("pl"));
    assert_eq!(rect_of(&mut rt, "main"), Rect::new(0, 0, 300, 200));
    assert_eq!(
        rect_of(&mut rt, "pl"),
        Rect::new(0, 120, 300, 100),
        "under the body"
    );
    assert_eq!(rt.stack_size(), (1000, 1000), "the viewport is the stack");
}

#[test]
fn a_window_snaps_under_another_from_nine_pixels_but_not_from_ten() {
    let mut rt = free();
    assert!(rt.open_window("pl"));
    drag_to(&mut rt, "pl", 0, 400);
    assert_eq!(rect_of(&mut rt, "pl").top, 400);
    // the main window docks by its visible bottom, 120, not by its rect's bottom
    drag_to(&mut rt, "pl", 0, 130);
    assert_eq!(rect_of(&mut rt, "pl").top, 130, "ten away: no snap");
    drag_to(&mut rt, "pl", 0, 129);
    assert_eq!(rect_of(&mut rt, "pl").top, 120, "nine away: docked");
}

#[test]
fn edges_align_within_the_distance_only_while_touching() {
    let mut rt = free();
    assert!(rt.open_window("pl"));
    drag_to(&mut rt, "pl", 7, 120);
    assert_eq!(rect_of(&mut rt, "pl").left, 0, "left edges align");
    drag_to(&mut rt, "pl", 15, 120);
    assert_eq!(rect_of(&mut rt, "pl").left, 15, "past the distance");
    drag_to(&mut rt, "pl", 105, 400);
    assert_eq!(
        rect_of(&mut rt, "pl"),
        Rect::new(105, 400, 300, 100),
        "far below: no align"
    );
}

#[test]
fn a_window_docks_beside_another() {
    let mut rt = free();
    assert!(rt.open_window("pl"));
    drag_to(&mut rt, "pl", 306, 20);
    assert_eq!(rect_of(&mut rt, "pl"), Rect::new(300, 20, 300, 100));
}

#[test]
fn the_main_window_carries_its_group_and_another_window_moves_alone() {
    let mut rt = free();
    assert!(rt.open_window("pl"));
    assert!(rt.open_window("eq"));
    // the equalizer opens under the playlist: a chain main - playlist - equalizer
    assert_eq!(rect_of(&mut rt, "eq"), Rect::new(0, 220, 300, 60));
    drag_to(&mut rt, "main", 50, 30);
    assert_eq!(rect_of(&mut rt, "main"), Rect::new(50, 30, 300, 200));
    assert_eq!(
        rect_of(&mut rt, "pl"),
        Rect::new(50, 150, 300, 100),
        "follows the main window"
    );
    assert_eq!(
        rect_of(&mut rt, "eq"),
        Rect::new(50, 250, 300, 60),
        "and so does the chain"
    );
    drag_to(&mut rt, "pl", 50, 190);
    assert_eq!(rect_of(&mut rt, "pl").top, 190, "moved alone");
    assert_eq!(rect_of(&mut rt, "eq").top, 250, "what hung under it stays");
    assert_eq!(rect_of(&mut rt, "main").top, 30);
}

#[test]
fn a_member_snapping_to_the_viewport_shifts_the_group() {
    let mut rt = free();
    assert!(rt.open_window("pl"));
    drag_to(&mut rt, "main", 100, 100);
    assert_eq!(rect_of(&mut rt, "pl"), Rect::new(100, 220, 300, 100));
    // the playlist's bottom comes within the distance of the viewport's bottom first
    drag_to(&mut rt, "main", 100, 1000 - 220 - 5);
    assert_eq!(
        rect_of(&mut rt, "pl").bottom(),
        1000,
        "the playlist snapped to the bottom"
    );
    assert_eq!(
        rect_of(&mut rt, "main").top,
        1000 - 220,
        "and took the main window along"
    );
}

#[test]
fn snap_margins_set_by_a_script_move_the_docking_edge() {
    let mut rt = free();
    assert!(rt.open_window("pl"));
    drag_to(&mut rt, "pl", 0, 400);
    let pl = rt
        .container("pl")
        .and_then(|c| rt.containers[c].current)
        .expect("the playlist");
    rt.snap_adjust(pl, 0, 0, 0, 16);
    // the playlist's docking bottom is 16 above its rect's: 5 above the main window's top docks it
    drag_to(&mut rt, "main", 0, 400 + 100 - 16 + 5);
    assert_eq!(
        rect_of(&mut rt, "main").top,
        400 + 100 - 16,
        "docked under the playlist's margin"
    );
}

#[test]
fn redock_keeps_the_docked_windows_on_an_edge_the_script_moves() {
    let mut rt = free();
    assert!(rt.open_window("pl"));
    let main = rt.main_layout().expect("the main window");
    rt.before_redock(main);
    // the drawer opens: the main window's docking bottom goes from 120 to 200
    rt.snap_adjust(main, 0, 0, 0, 0);
    rt.redock(main);
    assert_eq!(
        rect_of(&mut rt, "pl").top,
        200,
        "the playlist followed the drawer"
    );
    rt.before_redock(main);
    rt.snap_adjust(main, 0, 0, 0, 80);
    rt.redock(main);
    assert_eq!(rect_of(&mut rt, "pl").top, 120, "and came back up");
}

#[test]
fn the_host_places_a_window_where_it_kept_it() {
    let mut rt = free();
    assert!(rt.open_window("pl"));
    let pl = id_of(&rt, "pl");
    rt.place_window(pl, 400, 500);
    assert_eq!(rect_of(&mut rt, "pl"), Rect::new(400, 500, 300, 100));
    assert_eq!(rt.window_rect(pl), Rect::new(400, 500, 300, 100));
}

#[test]
fn as_one_stack_nothing_moves_by_a_drag() {
    let mut rt = runtime(PLAYER_XML);
    rt.load();
    assert!(rt.open_window("pl"));
    drag_to(&mut rt, "pl", 0, 400);
    assert_eq!(rect_of(&mut rt, "pl"), Rect::new(0, 120, 300, 100));
}

fn z_order(rt: &mut SkinRuntime) -> Vec<&'static str> {
    rt.ensure_layout();
    let names = [("main", "main"), ("pl", "pl"), ("eq", "eq")];
    rt.z_windows()
        .into_iter()
        .map(|l| {
            names
                .iter()
                .find(|(id, _)| rt.container(id).and_then(|c| rt.containers[c].current) == Some(l))
                .map(|(_, n)| *n)
                .unwrap_or("?")
        })
        .collect()
}

#[test]
fn a_window_that_opens_comes_on_top_and_a_press_raises_a_window() {
    let mut rt = free();
    assert_eq!(z_order(&mut rt), vec!["main"]);
    assert!(rt.open_window("pl"));
    assert_eq!(z_order(&mut rt), vec!["main", "pl"], "opened: on top");
    assert!(rt.open_window("eq"));
    assert_eq!(z_order(&mut rt), vec!["main", "pl", "eq"]);
    // a press on the main window raises it with the chain docked to it, in its order
    rt.pointer_down(250, 50, 1);
    rt.pointer_up(250, 50);
    assert_eq!(z_order(&mut rt), vec!["pl", "eq", "main"]);
    // a press on a docked window raises that window alone
    drag_to(&mut rt, "pl", 0, 400);
    rt.pointer_down(150, 405, 2);
    rt.pointer_up(150, 405);
    assert_eq!(z_order(&mut rt), vec!["eq", "main", "pl"]);
    // the main window's group is what touches it: nothing now, the equalizer hung under the playlist
    rt.pointer_down(250, 50, 3);
    rt.pointer_up(250, 50);
    assert_eq!(z_order(&mut rt), vec!["eq", "pl", "main"]);
    // drawing follows the order
    let drawn = rt.draw_windows();
    assert_eq!(drawn.len(), 3);
    assert_eq!(
        drawn[2].0,
        rect_of(&mut rt, "main"),
        "the main window drawn last, on top"
    );
}

#[test]
fn a_press_on_the_desktop_between_the_windows_moves_nothing() {
    let mut rt = free();
    assert!(rt.open_window("pl"));
    rt.pointer_down(700, 700, 1);
    rt.pointer_move(600, 600);
    rt.pointer_up(600, 600);
    assert_eq!(rect_of(&mut rt, "main"), Rect::new(0, 0, 300, 200));
    assert_eq!(rect_of(&mut rt, "pl"), Rect::new(0, 120, 300, 100));
    // nor a press on the main window's closed drawer area, which its shape leaves open
    rt.pointer_down(250, 180, 2);
    rt.pointer_move(250, 280);
    rt.pointer_up(250, 280);
    assert_eq!(rect_of(&mut rt, "main").top, 0);
}

#[test]
fn a_layout_switch_keeps_the_place_and_the_docked_windows_follow_the_new_edges() {
    let mut rt = free();
    assert!(rt.open_window("pl"));
    drag_to(&mut rt, "main", 50, 30);
    assert_eq!(rect_of(&mut rt, "pl"), Rect::new(50, 150, 300, 100));
    let c = rt.container("main").expect("the main container");
    rt.switch_to(c, "shade");
    assert_eq!(
        rect_of(&mut rt, "main"),
        Rect::new(50, 30, 300, 25),
        "the shade bar where the window was"
    );
    assert_eq!(
        rect_of(&mut rt, "pl").top,
        55,
        "the playlist under the shade bar"
    );
    rt.switch_to(c, "normal");
    assert_eq!(
        rect_of(&mut rt, "main"),
        Rect::new(50, 30, 300, 200),
        "back where it was"
    );
    assert_eq!(
        rect_of(&mut rt, "pl").top,
        150,
        "the playlist back under the window"
    );
    // the switched window keeps its place on top
    assert_eq!(z_order(&mut rt), vec!["pl", "main"]);
}

#[test]
fn layouts_that_link_their_widths_share_it_through_a_switch() {
    let mut rt = free();
    assert!(rt.open_window("pl"));
    let c = rt.container("pl").expect("the playlist container");
    rt.switch_to(c, "shade");
    assert_eq!(
        rect_of(&mut rt, "pl"),
        Rect::new(0, 120, 300, 25),
        "the bar as wide as the window was"
    );
    rt.switch_to(c, "normal");
    assert_eq!(rect_of(&mut rt, "pl"), Rect::new(0, 120, 300, 100));
}

#[test]
fn apart_in_a_view_smaller_than_the_viewport_the_view_edges_snap() {
    let mut rt = runtime(PLAYER_XML);
    rt.load();
    // the host's view is the screen the windows are drawn on; the viewport keeps its default
    rt.set_presentation(&Presentation {
        viewport: (1080, 1920),
        view_size: Some((360, 729)),
        free_windows: true,
        ..Presentation::default()
    });
    assert_eq!(rt.stack_size(), (360, 729), "the view is the stack");
    // 5 px from the view's right edge and its docking bottom (the body, 120 high) 4 from the
    // view's bottom lands against both
    drag_to(&mut rt, "main", 360 - 300 - 5, 729 - 120 - 4);
    assert_eq!(rect_of(&mut rt, "main"), Rect::new(60, 729 - 120, 300, 200));
}

#[test]
fn a_resized_edge_snaps_to_the_viewport() {
    let mut rt = free();
    assert!(rt.open_window("pl"));
    drag_to(&mut rt, "pl", 0, 400);
    // the right edge dragged to 7 px from the viewport's right edge lands on it
    resize_by(&mut rt, "pl", 693, 0);
    assert_eq!(rect_of(&mut rt, "pl"), Rect::new(0, 400, 1000, 100));
    // and 12 px from the bottom edge is too far
    resize_by(&mut rt, "pl", 0, 488);
    assert_eq!(rect_of(&mut rt, "pl").height, 588);
}

#[test]
fn a_resized_edge_snaps_to_the_same_edge_of_a_window_it_touches() {
    let mut rt = free();
    assert!(rt.open_window("pl"));
    // docked under the main window's body; its right edge dragged away, then back to 6 px
    resize_by(&mut rt, "pl", 40, 0);
    assert_eq!(rect_of(&mut rt, "pl").width, 340);
    resize_by(&mut rt, "pl", -34, 0);
    assert_eq!(
        rect_of(&mut rt, "pl").width,
        300,
        "on the main window's right edge"
    );
}

#[test]
fn a_resized_edge_snaps_to_the_facing_edge_of_a_window_beside_it() {
    let mut rt = free();
    assert!(rt.open_window("pl"));
    assert!(rt.open_window("eq"));
    drag_to(&mut rt, "eq", 400, 130);
    // the playlist's right edge (300) dragged to 394 lands on the equalizer's left edge
    resize_by(&mut rt, "pl", 94, 0);
    assert_eq!(rect_of(&mut rt, "pl").width, 400);
    // a window below that the playlist would not touch is no target: its bottom edge passes
    // 6 px short of the equalizer's top, off to the side
    drag_to(&mut rt, "eq", 600, 600);
    resize_by(&mut rt, "pl", 0, 374);
    assert_eq!(rect_of(&mut rt, "pl").height, 474);
}

#[test]
fn a_window_docked_under_a_resized_one_stays_where_it_is() {
    let mut rt = free();
    assert!(rt.open_window("pl"));
    assert!(rt.open_window("eq"));
    drag_to(&mut rt, "eq", 0, 224);
    assert_eq!(rect_of(&mut rt, "eq").top, 220, "docked under the playlist");
    resize_by(&mut rt, "pl", 0, 40);
    assert_eq!(rect_of(&mut rt, "pl").height, 140);
    assert_eq!(
        rect_of(&mut rt, "eq").top,
        220,
        "not carried by the playlist's bottom edge"
    );
}

#[test]
fn a_window_with_a_default_spot_opens_there_inside_the_viewport() {
    let mut rt = free();
    assert!(rt.open_window("eq"));
    assert_eq!(
        rect_of(&mut rt, "eq"),
        Rect::new(0, 120, 300, 60),
        "a container without a spot takes the stack's"
    );
    assert!(rt.open_window("ml"));
    // default_x 300 holds; default_y 900 would put 100 of its 200 rows off the viewport
    assert_eq!(rect_of(&mut rt, "ml"), Rect::new(300, 800, 400, 200));
    assert_eq!(rect_of(&mut rt, "eq").top, 120, "and the others stay");
}

#[test]
fn a_window_open_as_the_mode_comes_on_keeps_the_stack_spot_and_a_reopened_one_its_own() {
    let mut rt = free();
    assert!(rt.open_window("ml"));
    assert_eq!(rect_of(&mut rt, "ml"), Rect::new(0, 120, 400, 200));
    drag_to(&mut rt, "ml", 500, 500);
    assert!(rt.close_window("ml"));
    assert!(rt.open_window("ml"));
    assert_eq!(rect_of(&mut rt, "ml").left, 500, "where it was closed");
}

#[test]
fn a_window_the_host_sizes_apart_keeps_that_size() {
    let mut rt = free();
    assert!(rt.open_window("pl"));
    let pl = id_of(&rt, "pl");
    rt.resize_window(pl, 360, 140);
    rt.place_window(pl, 20, 300);
    assert_eq!(rect_of(&mut rt, "pl"), Rect::new(20, 300, 360, 140));
    // and through the next arrangement
    assert!(rt.open_window("eq"));
    assert_eq!(rect_of(&mut rt, "pl"), Rect::new(20, 300, 360, 140));
}

#[test]
fn a_mouse_press_beside_a_grip_moves_the_window_where_a_finger_takes_the_grip() {
    for (touch_slop, moved) in [(6, false), (0, true)] {
        let mut rt = free();
        rt.set_presentation(&Presentation {
            touch_slop,
            ..rt.presentation()
        });
        assert!(rt.open_window("pl"));
        let r = rect_of(&mut rt, "pl");
        // 5 px left of the playlist's corner grip
        let (x, y) = (r.left + 285, r.top + 95);
        rt.pointer_down(x, y, 1);
        rt.pointer_move(x + 20, y + 30);
        rt.pointer_up(x + 20, y + 30);
        let after = rect_of(&mut rt, "pl");
        assert_eq!(
            (after.left != r.left, after.width == r.width),
            (moved, moved),
            "slop {touch_slop}: {r:?} to {after:?}"
        );
    }
}

#[test]
fn a_window_docks_inside_its_snap_margins() {
    let mut rt = free();
    let main = id_of(&rt, "main");
    // the main window leaves out its 80 px closed drawer
    assert_eq!(rt.window_docking_rect(main), Rect::new(0, 0, 300, 120));
}

#[test]
fn dragging_a_titlebar_mousetrap_over_a_top_resize_layer_moves_the_window() {
    for touch_slop in [0, 6] {
        let mut rt = runtime(concat!(
            r#"<container id="main" name="Main" default_visible="1"><layout id="normal" w="200" h="100"/></container>"#,
            r#"<container id="ml" name="ML" default_visible="0" default_x="260" default_y="20">"#,
            r#"<layout id="normal" w="320" h="200" minimum_w="200" minimum_h="120">"#,
            r#"<layer id="window.top" x="15" y="0" w="-30" h="15" relatw="1" resize="top"/>"#,
            r#"<layer id="window.resize.disabler" x="5" y="5" w="-10" h="-10" relatw="1" relath="1"/>"#,
            r#"<group id="wasabi.titlebar" x="22" y="2" w="-42" h="11" relatw="1">"#,
            r#"<layer id="mousetrap" x="0" y="0" w="0" h="0" relatw="1" relath="1" move="1"/>"#,
            r#"</group>"#,
            r#"</layout></container>"#,
        ));
        rt.set_presentation(&Presentation {
            view_size: Some((800, 600)),
            free_windows: true,
            touch_slop,
            ..Presentation::default()
        });
        rt.load();
        assert!(rt.open_window("ml"));
        rt.ensure_layout();

        let before = rect_of(&mut rt, "ml");
        // drag the titlebar mousetrap (y = top + 7)
        let (x, y) = (before.left + 120, before.top + 7);
        rt.pointer_down(x, y, 1);
        rt.pointer_move(x + 40, y + 30);
        rt.pointer_up(x + 40, y + 30);
        let after = rect_of(&mut rt, "ml");
        assert_eq!(
            after,
            Rect::new(
                before.left + 40,
                before.top + 30,
                before.width,
                before.height
            ),
            "touch_slop {touch_slop}: titlebar drag should move without resizing"
        );

        // dragging the exposed top border (y = top + 0) still resizes from the top
        let (rx, ry) = (after.left + 120, after.top);
        rt.pointer_down(rx, ry, 2);
        rt.pointer_move(rx, ry + 20);
        rt.pointer_up(rx, ry + 20);
        let resized = rect_of(&mut rt, "ml");
        assert_eq!(resized.top, after.top + 20);
        assert_eq!(resized.height, after.height - 20);
    }
}

#[test]
fn grid_sysregion_shapes_window_from_grid_bitmaps() {
    use crate::draw::{DrawCmd, Region};

    fn has_pic(r: &Region) -> bool {
        match r {
            Region::Pic(_) => true,
            Region::Box(_) => false,
            Region::Op {
                base,
                add,
                keep,
                cut,
            } => {
                base.as_deref().is_some_and(has_pic)
                    || add.iter().any(has_pic)
                    || keep.iter().any(has_pic)
                    || cut.iter().any(has_pic)
            }
        }
    }

    let mut rt = runtime(concat!(
        r#"<elements>"#,
        r#"<bitmap id="g.l" file="n.png" x="0" y="0" w="10" h="40"/>"#,
        r#"<bitmap id="g.m" file="n.png" x="10" y="0" w="20" h="40"/>"#,
        r#"<bitmap id="g.r" file="n.png" x="30" y="0" w="10" h="40"/>"#,
        r#"</elements>"#,
        r#"<container id="main" name="Main" default_visible="1">"#,
        r#"<layout id="normal" w="120" h="40">"#,
        r#"<grid left="g.l" middle="g.m" right="g.r" fitparent="1" sysregion="1" rectrgn="0"/>"#,
        r#"</layout></container>"#,
    ));
    rt.load();
    rt.ensure_layout();
    let main = rt.main_layout().expect("main layout");
    let cmds = rt.draw_layout(main);
    let Some(DrawCmd::WindowStart(shape)) = cmds.first() else {
        panic!("expected shaped window start, got {cmds:?}");
    };
    assert!(
        has_pic(shape),
        "grid sysregion should shape from grid bitmaps, got {shape:?}"
    );
}

#[test]
fn fading_layout_omits_opaque_black_backdrop_and_clears_at_zero_alpha() {
    use crate::draw::{DrawCmd, Rgb};
    use crate::maki::{Handle, Value};

    let mut rt = runtime(concat!(
        r#"<elements><bitmap id="bg" file="n.png" x="0" y="0" w="100" h="40"/></elements>"#,
        r#"<container id="main" name="Main" default_visible="1">"#,
        r#"<layout id="normal" w="100" h="40">"#,
        r#"<layer id="l" x="0" y="0" image="bg" sysregion="1"/>"#,
        r#"</layout></container>"#,
    ));
    rt.load();
    rt.ensure_layout();
    let main = rt.main_layout().expect("main layout");

    let has_black_fill = |cmds: &[DrawCmd]| {
        cmds.iter()
            .any(|c| matches!(c, DrawCmd::Fill { color: Rgb(0), .. }))
    };

    let full = rt.draw_layout(main);
    assert!(has_black_fill(&full), "opaque layout keeps black backdrop");

    rt.maki_call(Handle::Gui(main), "setalpha", &[Value::Int(128)]);
    let fading = rt.draw_layout(main);
    assert!(
        !has_black_fill(&fading),
        "translucent layout must not emit opaque black backdrop: {fading:?}"
    );
    assert!(
        fading
            .iter()
            .any(|c| matches!(c, DrawCmd::Image { alpha: 128, .. })),
        "translucent layout still draws its images at layout alpha"
    );

    rt.maki_call(Handle::Gui(main), "setalpha", &[Value::Int(0)]);
    let hidden = rt.draw_layout(main);
    assert!(
        hidden.is_empty(),
        "zero-alpha layout should draw nothing: {hidden:?}"
    );
}

#[test]
fn script_layout_resize_and_target_keep_size_and_position_in_free_mode() {
    use crate::maki::{Handle, SystemObject, Value};

    let mut rt = runtime(concat!(
        r#"<container id="main" name="Main" default_visible="1"><layout id="normal" w="300" h="200"/></container>"#,
        r#"<container id="notifier" name="Notifier" dynamic="1" default_visible="0">"#,
        r#"<layout id="normal" w="128" h="80"/>"#,
        r#"</container>"#,
    ));
    rt.load();
    rt.set_presentation(&Presentation {
        viewport: (1200, 760),
        free_windows: true,
        ..Presentation::default()
    });
    rt.ensure_layout();
    rt.systems.push(SystemObject {
        group: None,
        param: String::new(),
        script_id: "test".into(),
        started: true,
    });
    let sys = Handle::System(rt.systems.len() - 1);

    let Value::Obj(c) = rt
        .maki_call(sys, "newdynamiccontainer", &[Value::str("notifier")])
        .expect("dynamic notifier container")
    else {
        panic!("expected dynamic notifier container handle");
    };
    let Value::Obj(l) = rt
        .maki_call(c, "getlayout", &[Value::str("normal")])
        .expect("notifier normal layout")
    else {
        panic!("expected notifier normal layout handle");
    };

    // script resizes and positions the notifier before showing it (as Bento's notifier.maki does)
    rt.maki_call(
        l,
        "resize",
        &[
            Value::Int(978),
            Value::Int(678),
            Value::Int(220),
            Value::Int(80),
        ],
    );
    rt.maki_call(l, "show", &[]);
    rt.ensure_layout();

    let Handle::Gui(lid) = l else {
        panic!("expected gui layout handle");
    };
    assert_eq!(rt.window_rect_of(lid), Rect::new(978, 678, 220, 80));
    assert_eq!(rt.maki_call(l, "getguix", &[]).unwrap().as_int(), 978);
    assert_eq!(rt.maki_call(l, "getguiy", &[]).unwrap().as_int(), 678);
    assert_eq!(rt.maki_call(l, "getguiw", &[]).unwrap().as_int(), 220);

    // target animation moves and resizes the layout cleanly in free mode
    rt.maki_call(l, "settargetx", &[Value::Int(900)]);
    rt.maki_call(l, "settargety", &[Value::Int(670)]);
    rt.maki_call(l, "settargetw", &[Value::Int(260)]);
    rt.maki_call(l, "settargetspeed", &[Value::Num(0.0)]);
    rt.maki_call(l, "gototarget", &[]);
    rt.ensure_layout();

    assert_eq!(rt.window_rect_of(lid), Rect::new(900, 670, 260, 80));
}
