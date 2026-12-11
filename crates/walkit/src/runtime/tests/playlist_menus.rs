// SPDX-License-Identifier: GPL-3.0-or-later

//! What the app's playlist menus need from a modern skin: its playlist buttons (Winamp Modern's
//! Add, Rem, Sel, Misc and Manage Playlist) asking for their menus, and the entry the list has
//! selected for their items to act on.

use std::cell::RefCell;
use std::rc::Rc;

use super::{Froms, RecordingHost, SKIN_XML};
use crate::draw::Rect;
use crate::files::MemoryFiles;
use crate::host::{ActionFrom, Clock, SkinSetup};
use crate::player::{FakePlayer, Track};
use crate::runtime::SkinRuntime;

const PLAYER_XML: &str = concat!(
    r#"<container id="main" name="t" default_visible="1"><layout id="normal" w="200" h="120">"#,
    r#"<button id="pl.add" action="PE_Add" x="3" y="4" w="30" h="12"/>"#,
    r#"<button id="pl.rem" action="PE_Rem" x="46" y="4" w="30" h="12"/>"#,
    r#"<button id="pl.sel" action="PE_Sel" x="90" y="4" w="30" h="12"/>"#,
    r#"<button id="pl.misc" action="PE_Misc" x="127" y="4" w="30" h="12"/>"#,
    r#"<button id="pl.list" action="PE_List" x="160" y="4" w="30" h="12"/>"#,
    r#"<component id="list" param="guid:{45F3F7C1-A6F3-4ee6-A15E-125E92FC3F8D}" "#,
    r#"x="0" y="20" w="200" h="100"/>"#,
    r#"</layout></container>"#,
);

fn recording(host_actions: bool) -> (SkinRuntime, Rc<RefCell<Vec<String>>>, Froms) {
    recording_with(PLAYER_XML, host_actions)
}

fn recording_with(
    player_xml: &str,
    host_actions: bool,
) -> (SkinRuntime, Rc<RefCell<Vec<String>>>, Froms) {
    let actions = Rc::new(RefCell::new(Vec::new()));
    let froms: Froms = Rc::default();
    let mut files = MemoryFiles::new();
    files.insert("skin.xml", SKIN_XML.as_bytes());
    files.insert("player.xml", player_xml.as_bytes());
    let clock: Clock = Rc::new(|| 0);
    let mut player = FakePlayer::new(clock.clone());
    player.playlist = ["One", "Two", "Three"]
        .map(|title| Track {
            title: title.into(),
            length_ms: 60_000,
        })
        .into();
    let mut rt = SkinRuntime::new(
        Box::new(files),
        Box::new(RecordingHost(actions.clone(), froms.clone())),
        Box::new(player),
        SkinSetup {
            host_actions,
            ..SkinSetup::default()
        },
        clock,
    );
    rt.load();
    rt.ensure_layout();
    (rt, actions, froms)
}

fn tap_each(rt: &mut SkinRuntime) {
    for (seq, x) in [10, 50, 100, 130, 170].into_iter().enumerate() {
        rt.pointer_down(x, 8, seq as i32 + 1);
        rt.pointer_up(x, 8);
    }
}

#[test]
fn the_playlist_buttons_ask_the_host_for_their_menus_from_their_box() {
    let (mut rt, actions, froms) = recording(true);
    tap_each(&mut rt);
    assert_eq!(
        *actions.borrow(),
        vec!["PE_ADD", "PE_REM", "PE_SEL", "PE_MISC", "PE_LIST"]
    );
    assert_eq!(
        froms.borrow()[1],
        Some(ActionFrom {
            rect: Rect::new(46, 4, 30, 12),
            point: Some((50, 8)),
        })
    );
}

#[test]
fn without_host_actions_the_playlist_buttons_send_nothing() {
    let (mut rt, actions, _) = recording(false);
    tap_each(&mut rt);
    assert!(actions.borrow().is_empty());
}

#[test]
fn the_list_tells_the_host_the_entry_it_selects_once() {
    let (mut rt, actions, _) = recording(true);
    // the list's rows start 3 px into it, 15 px each: the second is at y 38..53 of the window
    for seq in 1..=2 {
        rt.pointer_down(50, 45, seq);
        rt.pointer_up(50, 45);
    }
    assert_eq!(*actions.borrow(), vec!["PLAYLIST_SELECT 1"]);
}

#[test]
fn the_host_scrolls_the_list_for_its_wheel() {
    let actions = Rc::new(RefCell::new(Vec::new()));
    let mut files = MemoryFiles::new();
    files.insert("skin.xml", SKIN_XML.as_bytes());
    files.insert("player.xml", PLAYER_XML.as_bytes());
    let clock: Clock = Rc::new(|| 0);
    let mut player = FakePlayer::new(clock.clone());
    player.playlist = (0..30)
        .map(|i| Track {
            title: format!("song {i}"),
            length_ms: 60_000,
        })
        .collect();
    let mut rt = SkinRuntime::new(
        Box::new(files),
        Box::new(RecordingHost(actions.clone(), Rc::default())),
        Box::new(player),
        SkinSetup {
            host_actions: true,
            ..SkinSetup::default()
        },
        clock,
    );
    rt.load();
    rt.ensure_layout();
    // the row under a press at the list's top says how far it scrolled: rows start 3 px into
    // the list, 15 px each
    let mut seq = 0;
    let mut top_row = |rt: &mut SkinRuntime| {
        seq += 1;
        rt.set_playlist_selection(None);
        actions.borrow_mut().clear();
        rt.pointer_down(50, 30, seq);
        rt.pointer_up(50, 30);
        actions.borrow().first().cloned().unwrap_or_default()
    };
    assert_eq!(top_row(&mut rt), "PLAYLIST_SELECT 0");
    rt.scroll_playlist(4);
    assert_eq!(top_row(&mut rt), "PLAYLIST_SELECT 4");
    rt.scroll_playlist(-1);
    assert_eq!(top_row(&mut rt), "PLAYLIST_SELECT 3");
    // within its songs: up past the first, down past the last
    rt.scroll_playlist(-100);
    assert_eq!(top_row(&mut rt), "PLAYLIST_SELECT 0");
    rt.scroll_playlist(1000);
    let end = top_row(&mut rt);
    rt.scroll_playlist(1);
    assert_eq!(top_row(&mut rt), end);
    assert_ne!(end, "PLAYLIST_SELECT 0");

    // by the point the wheel is at: over the list it scrolls, over a button or off the
    // window it is not the list's
    rt.scroll_playlist(-1000);
    assert!(rt.scroll_at(50, 60, 2));
    assert_eq!(top_row(&mut rt), "PLAYLIST_SELECT 2");
    assert!(!rt.scroll_at(10, 8, 2), "over a button");
    assert!(!rt.scroll_at(900, 900, 2), "off the window");
    assert_eq!(top_row(&mut rt), "PLAYLIST_SELECT 2");
    assert!(
        rt.scroll_at(50, 60, -100),
        "at its start it is still the list's"
    );
    assert_eq!(top_row(&mut rt), "PLAYLIST_SELECT 0");
}

#[test]
fn a_modern_playlist_brings_a_row_into_view_and_follows_the_song() {
    let actions = Rc::new(RefCell::new(Vec::new()));
    let mut files = MemoryFiles::new();
    files.insert("skin.xml", SKIN_XML.as_bytes());
    files.insert("player.xml", PLAYER_XML.as_bytes());
    let clock: Clock = Rc::new(|| 0);
    let mut player = FakePlayer::new(clock.clone());
    player.playlist = (0..30)
        .map(|i| Track {
            title: format!("song {i}"),
            length_ms: 60_000,
        })
        .collect();
    let mut rt = SkinRuntime::new(
        Box::new(files),
        Box::new(RecordingHost(actions.clone(), Rc::default())),
        Box::new(player),
        SkinSetup {
            host_actions: true,
            ..SkinSetup::default()
        },
        clock,
    );
    rt.load();
    rt.ensure_layout();
    // the row under a press at the list's top: the first row shown. The list is 100 high,
    // six rows of 15 under its 3 pixels at the top
    let mut seq = 0;
    let mut top_row = |rt: &mut SkinRuntime| -> i32 {
        seq += 1;
        rt.set_playlist_selection(None);
        actions.borrow_mut().clear();
        rt.pointer_down(50, 30, seq);
        rt.pointer_up(50, 30);
        let first = actions.borrow().first().cloned().unwrap_or_default();
        first["PLAYLIST_SELECT ".len()..].parse().unwrap()
    };
    // a row that shows moves nothing; one below comes in as the bottom row, one above as
    // the top row
    rt.show_playlist_row(3);
    assert_eq!(top_row(&mut rt), 0);
    rt.show_playlist_row(10);
    assert_eq!(top_row(&mut rt), 5);
    rt.show_playlist_row(11);
    assert_eq!(top_row(&mut rt), 6);
    rt.show_playlist_row(2);
    assert_eq!(top_row(&mut rt), 2);
    // the song that plays comes into the middle when it does not show, and stays put when
    // it does
    rt.follow_playlist_song(20);
    assert_eq!(top_row(&mut rt), 17);
    rt.follow_playlist_song(22);
    assert_eq!(top_row(&mut rt), 17, "shows already");
    // near the ends it stops at the list's ends
    rt.follow_playlist_song(29);
    assert_eq!(top_row(&mut rt), 24);
    rt.follow_playlist_song(1);
    assert_eq!(top_row(&mut rt), 0);
}

#[test]
fn a_modern_playlist_selects_rows_as_a_classic_one_does() {
    let (mut rt, actions, _) = recording(true);
    // the three songs from y 23, 15 high; which rows show as selected
    let list = (0..rt.objects.len())
        .find(|&o| matches!(rt.objects[o].kind, crate::gui::Kind::PlaylistView(_)))
        .expect("the playlist");
    let shown = |rt: &SkinRuntime| -> Vec<i32> {
        (0..3).filter(|&i| rt.pl_row_selected(list, i)).collect()
    };
    let press = |rt: &mut SkinRuntime, row: i32, seq: i32, ctrl: bool, shift: bool| {
        rt.set_pointer_modifiers(ctrl, shift);
        rt.pointer_down(50, 30 + row * 15, seq);
        rt.pointer_up(50, 30 + row * 15);
        rt.set_pointer_modifiers(false, false);
    };
    press(&mut rt, 0, 1, false, false);
    assert_eq!(shown(&rt), [0]);
    // Ctrl adds a row, and takes it out again
    press(&mut rt, 2, 2, true, false);
    assert_eq!(shown(&rt), [0, 2]);
    assert_eq!(
        actions.borrow().last().map(String::as_str),
        Some("PLAYLIST_SELECTION 0,2")
    );
    press(&mut rt, 0, 3, true, false);
    assert_eq!(shown(&rt), [2]);
    // Shift selects from the row picked last to this one
    press(&mut rt, 1, 4, false, false);
    press(&mut rt, 2, 5, false, true);
    assert_eq!(shown(&rt), [1, 2]);
    // a plain press leaves one row, and does not play the song while others were selected
    press(&mut rt, 1, 6, false, false);
    assert_eq!(shown(&rt), [1]);
    assert_ne!(rt.player.status(), crate::player::Status::Playing);
    // the host's select all shows in the modern list too
    rt.set_classic_playlist_selection(&[0, 1, 2]);
    assert_eq!(shown(&rt), [0, 1, 2]);
    rt.set_playlist_selection(Some(2));
    assert_eq!(shown(&rt), [2]);
}

#[test]
fn a_press_on_a_playlist_inside_another_window_gives_it_the_keys() {
    use crate::host::FocusedPart;
    let (mut rt, _, _) = recording(true);
    // the window holds five buttons over a playlist, as Bento's main window holds one
    assert_eq!(rt.focused_part(), None, "the window has the keys at first");
    rt.pointer_down(50, 40, 1);
    rt.pointer_up(50, 40);
    assert_eq!(rt.focused_part(), Some(FocusedPart::Playlist));
    // a press on a button of the same window takes them back
    rt.pointer_down(100, 9, 2);
    rt.pointer_up(100, 9);
    assert_eq!(rt.focused_part(), None);
    rt.pointer_down(50, 40, 3);
    rt.pointer_up(50, 40);
    assert_eq!(rt.focused_part(), Some(FocusedPart::Playlist));
    // the host giving the window the keys, by another way than a press, gives them to the
    // window itself
    let main = rt.main_window().expect("the main window");
    rt.focus_window(main);
    assert_eq!(rt.focused_part(), None);
}

#[test]
fn the_host_sets_the_selection_without_hearing_it_back() {
    let (mut rt, actions, _) = recording(true);
    rt.set_playlist_selection(Some(1));
    // the entry the host selected plays on the next tap, as one the list selected itself
    rt.pointer_down(50, 45, 1);
    rt.pointer_up(50, 45);
    assert!(actions.borrow().is_empty());
    // with none selected, a tap selects again and tells the host
    rt.set_playlist_selection(None);
    rt.pointer_down(50, 45, 2);
    rt.pointer_up(50, 45);
    assert_eq!(*actions.borrow(), vec!["PLAYLIST_SELECT 1"]);
}

/// A skin without playlist buttons (MMD3): Wasabi's status bar shows the playlist's
/// Add, Rem, Sel, Misc and List under the list, List over the frame's resize corner.
const STATUS_XML: &str = concat!(
    r#"<container id="main" name="t" default_visible="1"><layout id="normal" w="300" h="140">"#,
    r#"<component id="list" param="guid:{45F3F7C1-A6F3-4ee6-A15E-125E92FC3F8D}" "#,
    r#"x="0" y="0" w="300" h="110"/>"#,
    r#"<layer id="corner" x="200" y="100" w="100" h="40" resize="bottomright"/>"#,
    r#"<LayoutStatus id="status" x="10" y="120" w="280" h="17"/>"#,
    r#"</layout></container>"#,
);

#[test]
fn the_status_bar_buttons_ask_the_host_for_the_same_menus() {
    let (mut rt, actions, froms) = recording_with(STATUS_XML, true);
    // Add is the first button, List the last; between them the field takes no touch
    for (seq, x) in [13, 260, 220].into_iter().enumerate() {
        rt.pointer_down(x, 128, seq as i32 + 1);
        rt.pointer_up(x, 128);
    }
    assert_eq!(*actions.borrow(), vec!["PE_ADD", "PE_LIST"]);
    // the menu opens at the button, which fills the bar's height from its left end
    let add = froms.borrow()[0].unwrap().rect;
    assert_eq!((add.left, add.top, add.height), (10, 120, 17));
}

/// A skin with its own status bar field and old-style button pictures (MMD3): the field fills
/// the bar between Misc and List, and the picture defined under the old name is the one used.
const FIELD_XML: &str = concat!(
    r#"<elements>"#,
    r#"<elementalias id="studio.button.upperLeft" target="wasabi.button.top.left"/>"#,
    r#"<bitmap id="wasabi.button.top.left" file="b.png" x="0" y="0" w="4" h="4"/>"#,
    r#"<bitmap id="studio.button.upperLeft" file="b.png" x="1" y="1" w="2" h="2"/>"#,
    r#"</elements>"#,
    r#"<groupdef id="wasabi.statusbar">"#,
    r#"<layer id="field" x="0" y="0" w="0" h="0" relatw="1" relath="1"/>"#,
    r#"</groupdef>"#,
    r#"<container id="main" name="t" default_visible="1"><layout id="normal" w="300" h="140">"#,
    r#"<component id="list" param="guid:{45F3F7C1-A6F3-4ee6-A15E-125E92FC3F8D}" "#,
    r#"x="0" y="0" w="300" h="110"/>"#,
    r#"<LayoutStatus id="status" x="10" y="120" w="280" h="17"/>"#,
    r#"</layout></container>"#,
);

#[test]
fn the_status_bar_field_lies_between_the_buttons_and_old_button_names_win() {
    let (mut rt, actions, froms) = recording_with(FIELD_XML, true);
    // Misc is the last button on the left, List the one on the right
    let (misc_x, list_x) = (
        (10..290)
            .rev()
            .find(|&x| rt.status_button_at_for_test(x, 128) == Some("Misc")),
        (10..290).find(|&x| rt.status_button_at_for_test(x, 128) == Some("List")),
    );
    let (misc_x, list_x) = (misc_x.unwrap(), list_x.unwrap());
    for (seq, x) in [misc_x, list_x].into_iter().enumerate() {
        rt.pointer_down(x, 128, seq as i32 + 1);
        rt.pointer_up(x, 128);
    }
    assert_eq!(*actions.borrow(), vec!["PE_MISC", "PE_LIST"]);
    let misc = froms.borrow()[0].unwrap().rect;
    let list = froms.borrow()[1].unwrap().rect;
    let field = rt
        .objects
        .iter()
        .find(|o| o.base.id == "field")
        .expect("the field group's layer")
        .base
        .rect;
    assert_eq!(
        (field.left, field.right(), field.top, field.height),
        (misc.right(), list.left, 120, 17)
    );
    assert_eq!(rt.bitmap_size("wasabi.button.top.left"), Some((2, 2)));
}

#[test]
fn a_press_a_magnifier_steers_onto_another_button_clicks_that_one() {
    let (mut rt, actions, _) = recording(true);
    rt.pointer_down(10, 8, 1);
    rt.set_pointer_precise(true);
    rt.pointer_move(30, 8);
    rt.pointer_move(55, 8);
    rt.pointer_up(55, 8);
    assert_eq!(*actions.borrow(), vec!["PE_REM"]);
    // let go where it began, the press clicks its own button
    rt.pointer_down(10, 8, 2);
    rt.set_pointer_precise(true);
    rt.pointer_move(12, 9);
    rt.pointer_up(12, 9);
    assert_eq!(*actions.borrow(), vec!["PE_REM", "PE_ADD"]);
    // between two buttons, on no control, a steered release clicks nothing
    rt.pointer_down(10, 8, 3);
    rt.set_pointer_precise(true);
    rt.pointer_move(40, 8);
    rt.pointer_up(40, 8);
    assert_eq!(actions.borrow().len(), 2, "{:?}", actions.borrow());
}

struct LibraryHost(Rc<RefCell<Vec<String>>>);

impl crate::host::SkinHost for LibraryHost {
    fn image_size(&mut self, _file: &str) -> Option<(i32, i32)> {
        None
    }

    fn text_width(
        &mut self,
        text: &str,
        _font: Option<&crate::draw::FontDef>,
        size: i32,
        _bold: bool,
    ) -> i32 {
        text.chars().count() as i32 * size / 2
    }

    fn log(&mut self, _message: &str) {}

    fn invalidate(&mut self) {}

    fn window_open(&mut self, kind: &str) -> Option<bool> {
        (kind == "ml").then_some(false)
    }

    fn host_action(
        &mut self,
        action: &str,
        param: Option<&str>,
        _from: Option<crate::host::ActionFrom>,
    ) {
        self.0.borrow_mut().push(match param {
            Some(p) => format!("{action} {p}"),
            None => action.to_string(),
        });
    }
}

#[test]
fn toggling_a_library_container_opens_it_unless_the_host_owns_that_window() {
    const ML_XML: &str = concat!(
        r#"<container id="main" name="t" default_visible="1"><layout id="normal" w="200" h="40">"#,
        r#"<button id="ml" action="TOGGLE" param="guid:ml" x="0" y="0" w="30" h="20"/>"#,
        r#"</layout></container>"#,
        r#"<container id="MLibrary" name="Media Library" dynamic="1" "#,
        r#"component="guid:{6B0EDF80-C9A5-11D3-9F26-00C04F39FFC6}" default_visible="0">"#,
        r#"<layout id="normal" w="200" h="100"/></container>"#,
    );

    // default window_open -> None: host hears TOGGLE ml, and the skin opens its own container
    let (mut rt, actions, _) = recording_with(ML_XML, true);
    assert_eq!(rt.windows().len(), 1);
    rt.pointer_down(10, 10, 1);
    rt.pointer_up(10, 10);
    assert_eq!(*actions.borrow(), vec!["TOGGLE ml"]);
    assert_eq!(rt.windows().len(), 2, "the skin's library container opens");
    rt.pointer_down(10, 10, 2);
    rt.pointer_up(10, 10);
    assert_eq!(rt.windows().len(), 1, "and closes again");

    // window_open("ml") -> Some(false): host owns the library, so the skin's container stays shut
    let owned_actions = Rc::new(RefCell::new(Vec::new()));
    let mut files = MemoryFiles::new();
    files.insert("skin.xml", SKIN_XML.as_bytes());
    files.insert("player.xml", ML_XML.as_bytes());
    let clock: Clock = Rc::new(|| 0);
    let mut owned = SkinRuntime::new(
        Box::new(files),
        Box::new(LibraryHost(owned_actions.clone())),
        Box::new(FakePlayer::new(clock.clone())),
        SkinSetup {
            host_actions: true,
            ..SkinSetup::default()
        },
        clock,
    );
    owned.load();
    owned.ensure_layout();
    owned.pointer_down(10, 10, 1);
    owned.pointer_up(10, 10);
    assert_eq!(*owned_actions.borrow(), vec!["TOGGLE ml"]);
    assert_eq!(owned.windows().len(), 1, "the skin's library stays shut");
}

#[test]
fn theme_list_scrollbar_arrows_track_and_thumb_scroll_without_selecting_rows() {
    use crate::gui::Kind;

    const THEMES_XML: &str = concat!(
        r#"<elements>"#,
        r#"<bitmap id="wasabi.scrollbar.vertical.left" file="sb.png" x="0" y="0" w="13" h="14"/>"#,
        r#"<bitmap id="wasabi.scrollbar.vertical.right" file="sb.png" x="0" y="14" w="13" h="14"/>"#,
        r#"<bitmap id="wasabi.scrollbar.vertical.button" file="sb.png" x="0" y="28" w="13" h="20"/>"#,
        r#"<gammaset id="Default"><gammagroup id="g" value="0,0,0"/></gammaset>"#,
        r#"<gammaset id="Green"><gammagroup id="g" value="0,0,0"/></gammaset>"#,
        r#"<gammaset id="Orange"><gammagroup id="g" value="0,0,0"/></gammaset>"#,
        r#"<gammaset id="Purple"><gammagroup id="g" value="0,0,0"/></gammaset>"#,
        r#"<gammaset id="Blue"><gammagroup id="g" value="0,0,0"/></gammaset>"#,
        r#"<gammaset id="Red"><gammagroup id="g" value="0,0,0"/></gammaset>"#,
        r#"<gammaset id="Gold"><gammagroup id="g" value="0,0,0"/></gammaset>"#,
        r#"<gammaset id="Silver"><gammagroup id="g" value="0,0,0"/></gammaset>"#,
        r#"</elements>"#,
        r#"<container id="main" name="t" default_visible="1"><layout id="normal" w="200" h="80">"#,
        r#"<ColorThemes:List id="themes" x="0" y="0" w="200" h="80" noheader="1" nohscroll="1"/>"#,
        r#"</layout></container>"#,
    );

    let (mut rt, _, _) = recording_with(THEMES_XML, false);
    let list = (0..rt.objects.len())
        .find(|&o| matches!(rt.objects[o].kind, Kind::ColorThemeList(_)))
        .expect("theme list");
    let scroll_of = |rt: &SkinRuntime| match &rt.objects[list].kind {
        Kind::ColorThemeList(t) => (t.scroll_px, t.selected.clone()),
        _ => panic!("not a theme list"),
    };

    assert_eq!(scroll_of(&rt).0, 0);

    // tap the down arrow (x in 187..200, y in 66..80)
    rt.pointer_down(193, 73, 1);
    rt.pointer_up(193, 73);
    let (after_down, sel_after_down) = scroll_of(&rt);
    assert!(
        after_down > 0,
        "down arrow should scroll down: {after_down}"
    );
    assert_eq!(
        sel_after_down, None,
        "tapping down arrow must not select a row"
    );

    // tap the up arrow (x in 187..200, y in 0..14)
    rt.pointer_down(193, 7, 2);
    rt.pointer_up(193, 7);
    assert_eq!(scroll_of(&rt).0, 0, "up arrow should scroll back to top");

    // tap the track below the thumb (thumb at y=14..34, track below at y=34..66)
    rt.pointer_down(193, 55, 3);
    rt.pointer_up(193, 55);
    let after_page = scroll_of(&rt).0;
    assert!(
        after_page > after_down,
        "track below thumb should page down: {after_page} vs {after_down}"
    );

    // drag the thumb back up to the top
    rt.pointer_down(193, 45, 4);
    rt.pointer_move(193, 14);
    rt.pointer_up(193, 14);
    assert_eq!(scroll_of(&rt).0, 0, "dragging thumb up scrolls toward top");
}

#[test]
fn playlist_view_scrollbar_thumb_and_track_scroll_without_selecting_tracks() {
    use crate::gui::Kind;

    const PL_XML: &str = concat!(
        r#"<container id="main" name="t" default_visible="1"><layout id="normal" w="200" h="60">"#,
        r#"<windowholder id="pl" x="0" y="0" w="200" h="60" hold="guid:{45f3f7c1-a6f3-4ee6-a15e-125e92fc3f8d}"/>"#,
        r#"</layout></container>"#,
    );

    let mut files = MemoryFiles::new();
    files.insert("skin.xml", SKIN_XML.as_bytes());
    files.insert("player.xml", PL_XML.as_bytes());
    let clock: Clock = Rc::new(|| 0);
    let mut player = FakePlayer::new(clock.clone());
    player.playlist = (0..12)
        .map(|i| Track {
            title: format!("Track {i}"),
            length_ms: 120_000,
        })
        .collect();
    let mut rt = SkinRuntime::new(
        Box::new(files),
        Box::new(LibraryHost(Rc::new(RefCell::new(Vec::new())))),
        Box::new(player),
        SkinSetup::default(),
        clock,
    );
    rt.load();
    rt.ensure_layout();

    let pl = (0..rt.objects.len())
        .find(|&o| matches!(rt.objects[o].kind, Kind::PlaylistView(_)))
        .expect("playlist view");
    let state = |rt: &SkinRuntime| match &rt.objects[pl].kind {
        Kind::PlaylistView(p) => (p.scroll_px, p.selected),
        _ => panic!("not a playlist view"),
    };

    assert_eq!(state(&rt), (0, -1));

    // click track below thumb (scrollbar x in 185..200, thumb y in 0..18)
    rt.pointer_down(192, 45, 1);
    rt.pointer_up(192, 45);
    let (after_track, sel) = state(&rt);
    assert!(after_track > 0, "track click should scroll playlist down");
    assert_eq!(sel, -1, "clicking scrollbar must not select a track");

    // drag thumb down to the bottom (thumb moves down -> scroll increases)
    rt.pointer_down(192, 10, 2);
    rt.pointer_up(192, 10); // page up to 0
    assert_eq!(state(&rt).0, 0);
    rt.pointer_down(192, 8, 3);
    rt.pointer_move(192, 50);
    rt.pointer_up(192, 50);
    assert!(
        state(&rt).0 > after_track,
        "dragging thumb down should scroll down, got {}",
        state(&rt).0
    );
    assert_eq!(state(&rt).1, -1);
}
