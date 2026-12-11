// SPDX-License-Identifier: GPL-3.0-or-later

//! A frame's divider dragged between its panes.

use super::runtime;
use crate::host::PointerShape;
use crate::runtime::SkinRuntime;

const PLAYER_XML: &str = r#"
<groupdef id="pane.a"><button id="a.btn" x="0" y="0" w="10" h="10"/></groupdef>
<groupdef id="pane.b"><button id="b.btn" x="0" y="0" w="10" h="10"/></groupdef>
<groupdef id="pane.c"><button id="c.btn" x="0" y="0" w="10" h="10"/></groupdef>
<groupdef id="pane.d"><button id="d.btn" x="0" y="0" w="10" h="10"/></groupdef>
<groupdef id="pane.e"><button id="e.btn" x="0" y="0" w="10" h="10"/></groupdef>
<groupdef id="pane.f"><button id="f.btn" x="0" y="0" w="10" h="10"/></groupdef>
<container id="main" name="t" default_visible="1"><layout id="normal" w="300" h="340">
<Wasabi:Frame id="side" x="0" y="0" w="300" h="100" orientation="v" from="right" width="100"
  minwidth="40" maxwidth="-60" left="pane.a" right="pane.b"/>
<Wasabi:Frame id="stack" x="0" y="110" w="100" h="100" orientation="h" from="bottom" height="30"
  minheight="20" top="pane.c" bottom="pane.d"/>
<Wasabi:Frame id="fixed" x="0" y="220" w="300" h="100" orientation="v" from="left" width="100"
  resizable="0" left="pane.e" right="pane.f"/>
</layout></container>"#;

fn loaded() -> SkinRuntime {
    let mut rt = runtime(PLAYER_XML);
    rt.load();
    rt.ensure_layout();
    rt
}

/// Where the pane that holds button `id` starts, across and down.
fn pane(rt: &mut SkinRuntime, id: &str) -> (i32, i32) {
    rt.ensure_layout();
    let rect = rt.object_info(id).expect("the pane's button").rect;
    (rect.left, rect.top)
}

#[test]
fn a_divider_goes_where_the_pointer_is_between_the_frames_limits() {
    let mut rt = loaded();
    // 100 from the right of 300: the divider's 8 pixels end where the right pane starts
    assert_eq!(pane(&mut rt, "b.btn"), (200, 0));
    // a press moves nothing; with the first move the right pane starts under the pointer
    rt.pointer_down(195, 50, 1);
    assert_eq!(pane(&mut rt, "b.btn"), (200, 0));
    rt.pointer_move(155, 50);
    assert_eq!(pane(&mut rt, "b.btn"), (155, 0));
    // no wider than the frame less 60
    rt.pointer_move(10, 50);
    assert_eq!(pane(&mut rt, "b.btn"), (60, 0));
    // under its 40 the pane counted from the right shuts to nothing, the divider at the
    // frame's edge, and opens again from 40 on
    rt.pointer_move(261, 50);
    assert_eq!(pane(&mut rt, "b.btn"), (300, 0));
    rt.pointer_move(298, 50);
    assert_eq!(pane(&mut rt, "b.btn"), (300, 0));
    rt.pointer_move(260, 50);
    assert_eq!(pane(&mut rt, "b.btn"), (260, 0));
    rt.pointer_move(205, 50);
    rt.pointer_up(205, 50);
    assert_eq!(pane(&mut rt, "b.btn"), (205, 0));
    // let go, it stays
    rt.pointer_move(100, 50);
    assert_eq!(pane(&mut rt, "b.btn"), (205, 0));
    // the left pane never moved
    assert_eq!(pane(&mut rt, "a.btn"), (0, 0));
}

#[test]
fn a_shut_pane_is_pulled_open_by_the_divider_at_the_frames_edge() {
    let mut rt = loaded();
    rt.pointer_down(195, 50, 1);
    rt.pointer_move(299, 50);
    rt.pointer_up(299, 50);
    assert_eq!(pane(&mut rt, "b.btn"), (300, 0));
    // the divider is the frame's last 8 pixels now
    assert_eq!(rt.pointer_shape_at(295, 50), PointerShape::LeftRight);
    rt.pointer_down(295, 50, 2);
    rt.pointer_move(240, 50);
    rt.pointer_up(240, 50);
    assert_eq!(pane(&mut rt, "b.btn"), (240, 0));
}

#[test]
fn a_divider_is_taken_from_beside_it_where_nothing_else_takes_the_press() {
    let mut rt = loaded();
    // 4 pixels right of the divider, in the pane's empty part
    rt.pointer_down(203, 50, 1);
    rt.pointer_move(183, 50);
    rt.pointer_up(183, 50);
    assert_eq!(pane(&mut rt, "b.btn"), (183, 0));
    // on the pane's button, as near the divider: the button's press, and nothing moves
    rt.pointer_down(185, 5, 2);
    rt.pointer_move(150, 5);
    rt.pointer_up(150, 5);
    assert_eq!(pane(&mut rt, "b.btn"), (183, 0));
    // further off than a touch may land
    rt.pointer_down(195, 50, 3);
    rt.pointer_move(150, 50);
    rt.pointer_up(150, 50);
    assert_eq!(pane(&mut rt, "b.btn"), (183, 0));
    // with no slop, as a host with a mouse sets it, beside the divider is beside it
    rt.set_touch_slop(0);
    rt.pointer_down(184, 50, 4);
    rt.pointer_move(150, 50);
    rt.pointer_up(150, 50);
    assert_eq!(pane(&mut rt, "b.btn"), (183, 0));
}

#[test]
fn a_stacked_frames_divider_goes_up_and_down() {
    let mut rt = loaded();
    // 30 from the bottom of 100: the top pane is 70 high, the divider under it
    assert_eq!(pane(&mut rt, "d.btn"), (0, 188));
    // the divider's top comes under the pointer
    rt.pointer_down(20, 184, 1);
    rt.pointer_move(20, 164);
    assert_eq!(pane(&mut rt, "d.btn"), (0, 172));
    // the bottom pane is 20 high at least
    rt.pointer_move(20, 330);
    rt.pointer_up(20, 330);
    assert_eq!(pane(&mut rt, "d.btn"), (0, 198));
}

#[test]
fn a_press_beside_a_divider_or_on_a_fixed_frame_moves_no_pane() {
    let mut rt = loaded();
    // in a pane, off the divider
    rt.pointer_down(100, 50, 1);
    rt.pointer_move(60, 50);
    rt.pointer_up(60, 50);
    assert_eq!(pane(&mut rt, "b.btn"), (200, 0));
    // a frame that is not resizable has no divider: its panes meet at its position
    assert_eq!(pane(&mut rt, "f.btn"), (100, 220));
    rt.pointer_down(100, 270, 2);
    rt.pointer_move(150, 270);
    rt.pointer_up(150, 270);
    assert_eq!(pane(&mut rt, "f.btn"), (100, 220));
}

#[test]
fn the_pointer_over_a_divider_has_the_shape_of_its_drag() {
    let mut rt = loaded();
    // side by side: left and right, over the divider's 8 pixels and as far beside them as a
    // touch may land, 6 pixels
    assert_eq!(rt.pointer_shape_at(185, 50), PointerShape::Arrow);
    assert_eq!(rt.pointer_shape_at(186, 50), PointerShape::LeftRight);
    assert_eq!(rt.pointer_shape_at(192, 50), PointerShape::LeftRight);
    assert_eq!(rt.pointer_shape_at(199, 50), PointerShape::LeftRight);
    assert_eq!(rt.pointer_shape_at(205, 50), PointerShape::LeftRight);
    assert_eq!(rt.pointer_shape_at(206, 50), PointerShape::Arrow);
    // a button beside the divider is the button's
    assert_eq!(rt.pointer_shape_at(201, 5), PointerShape::Arrow);
    // a host with a mouse that allows no slop: the 8 pixels and nowhere else
    rt.set_touch_slop(0);
    assert_eq!(rt.pointer_shape_at(191, 50), PointerShape::Arrow);
    assert_eq!(rt.pointer_shape_at(192, 50), PointerShape::LeftRight);
    assert_eq!(rt.pointer_shape_at(199, 50), PointerShape::LeftRight);
    assert_eq!(rt.pointer_shape_at(200, 50), PointerShape::Arrow);
    rt.set_touch_slop(6);
    // one over the other: up and down
    assert_eq!(rt.pointer_shape_at(20, 184), PointerShape::UpDown);
    // a frame that is not resizable, and a place off the window
    assert_eq!(rt.pointer_shape_at(100, 270), PointerShape::Arrow);
    assert_eq!(rt.pointer_shape_at(900, 900), PointerShape::Arrow);
    // while the divider is dragged the shape stays, wherever the pointer is
    rt.pointer_down(195, 50, 1);
    rt.pointer_move(120, 80);
    assert_eq!(rt.pointer_shape_at(120, 80), PointerShape::LeftRight);
    assert_eq!(rt.pointer_shape_at(900, 900), PointerShape::LeftRight);
    rt.pointer_up(120, 80);
    // let go, the divider lies just left of the pointer; further off the arrow is back
    assert_eq!(rt.pointer_shape_at(116, 80), PointerShape::LeftRight);
    assert_eq!(rt.pointer_shape_at(60, 80), PointerShape::Arrow);
}

#[test]
fn where_a_drag_left_a_divider_is_kept_for_the_next_run() {
    let mut rt = loaded();
    let version = rt.settings_version();
    // a press and a release with no move between keep the place the skin gave
    rt.pointer_down(195, 50, 1);
    rt.pointer_up(195, 50);
    assert_eq!(
        rt.saved_settings().ints.get("framewnd/side,p"),
        Some(&100),
        "kept by the frame's id"
    );
    rt.pointer_down(195, 50, 2);
    rt.pointer_move(140, 50);
    assert_eq!(
        rt.saved_settings().ints.get("framewnd/side,p"),
        Some(&100),
        "not while it is dragged"
    );
    rt.pointer_up(140, 50);
    let saved = rt.saved_settings();
    assert_eq!(saved.ints.get("framewnd/side,p"), Some(&160));
    assert!(rt.settings_version() > version, "the host hears of it");
    // the pane shut by a drag far right is kept shut
    rt.pointer_down(136, 50, 3);
    rt.pointer_move(299, 50);
    rt.pointer_up(299, 50);
    let shut = rt.saved_settings();
    assert_eq!(shut.ints.get("framewnd/side,p"), Some(&0));

    // the next run: the divider is where it was left, the other frames where the skin has them
    let mut next = runtime(PLAYER_XML);
    next.restore_settings(&saved);
    next.load();
    assert_eq!(pane(&mut next, "b.btn"), (140, 0));
    assert_eq!(pane(&mut next, "d.btn"), (0, 188));
    let mut next = runtime(PLAYER_XML);
    next.restore_settings(&shut);
    next.load();
    assert_eq!(pane(&mut next, "b.btn"), (300, 0));
    // a place past what the frame allows now is brought within it
    let mut far = saved.clone();
    far.ints.insert("framewnd/side,p".into(), 5000);
    let mut next = runtime(PLAYER_XML);
    next.restore_settings(&far);
    next.load();
    assert_eq!(pane(&mut next, "b.btn"), (60, 0));
}

#[test]
fn component_bucket_uses_first_entry_size_for_every_slot() {
    use crate::draw::Rect;

    let mut rt = runtime(concat!(
        r#"<groupdef id="entry.0" windowtype="skin.config" w="72" h="14">"#,
        r#"<togglebutton id="btn0" fitparent="1"/>"#,
        r#"</groupdef>"#,
        r#"<groupdef id="entry.1" windowtype="skin.config" w="98" h="18">"#,
        r#"<togglebutton id="btn1" fitparent="1"/>"#,
        r#"</groupdef>"#,
        r#"<groupdef id="entry.2" windowtype="skin.config" w="98" h="18">"#,
        r#"<togglebutton id="btn2" fitparent="1"/>"#,
        r#"</groupdef>"#,
        r#"<container id="main" name="t" default_visible="1"><layout id="normal" w="200" h="100">"#,
        r#"<componentbucket id="my.bucket" x="0" y="0" w="72" h="90" vertical="1" spacing="0" wndtype="skin.config"/>"#,
        r#"</layout></container>"#,
    ));
    rt.load();
    rt.ensure_layout();

    assert_eq!(
        rt.object_info("btn0").unwrap().rect,
        Rect::new(0, 0, 72, 14)
    );
    assert_eq!(
        rt.object_info("btn1").unwrap().rect,
        Rect::new(0, 14, 72, 14)
    );
    assert_eq!(
        rt.object_info("btn2").unwrap().rect,
        Rect::new(0, 28, 72, 14)
    );
}
