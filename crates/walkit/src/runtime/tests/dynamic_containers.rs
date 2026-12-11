// SPDX-License-Identifier: GPL-3.0-or-later

//! Dynamic containers: `System.newDynamicContainer`, `hold="@all@"` fallback from Wasabi base,
//! `Container.close` cleanup, and the host's `open_dynamic_window` / `window_content_rect` API.

use std::rc::Rc;

use super::{runtime, QuietHost, SkinRuntime};
use crate::draw::Rect;
use crate::files::{MemoryFiles, BASE_PREFIX};
use crate::host::{Clock, SkinSetup};
use crate::maki::{Handle, Value};
use crate::player::FakePlayer;
use crate::runtime::MAX_DYNAMIC_CONTAINERS;

const WASABI_BASE_XML: &str = concat!(
    r#"<WasabiXML version="1.0">"#,
    r#"<groupdef id="component.content.group">"#,
    r#"<WindowHolder id="holder" x="8" y="20" w="-16" h="-28" relatw="1" relath="1" hold="@ALL@"/>"#,
    r#"</groupdef>"#,
    r#"<container id="resizable_status" name=":componenttitle" dynamic="1" hold="@all@" default_x="275" default_y="0">"#,
    r#"<layout id="normal" minimum_w="275" minimum_h="120" w="275" h="120">"#,
    r#"<text id="title" text=":componenttitle" x="0" y="0" w="275" h="16"/>"#,
    r#"<group id="component.content.group" x="0" y="0" w="0" h="0" relatw="1" relath="1"/>"#,
    r#"</layout>"#,
    r#"</container>"#,
    r#"<container id="modal" name=":componenttitle" dynamic="1" hold="@all@">"#,
    r#"<layout id="normal" w="100" h="60"/>"#,
    r#"</container>"#,
    r#"</WasabiXML>"#,
);

fn runtime_with_wasabi(player_xml: &str, host_actions: bool) -> SkinRuntime {
    let mut files = MemoryFiles::new();
    let base_path = format!("{BASE_PREFIX}wasabi.xml");
    files.insert(&base_path, WASABI_BASE_XML.as_bytes());
    files.insert(
        "skin.xml",
        &br#"<WinampAbstractionLayer version="0.8"><include file="player.xml"/></WinampAbstractionLayer>"#[..],
    );
    files.insert("player.xml", player_xml.as_bytes());
    let clock: Clock = Rc::new(|| 0);
    let mut rt = SkinRuntime::new(
        Box::new(files),
        Box::new(QuietHost),
        Box::new(FakePlayer::new(clock.clone())),
        SkinSetup {
            host_actions,
            ..SkinSetup::default()
        },
        clock,
    );
    rt.set_view_size(Some((800, 600)));
    rt.load();
    rt.ensure_layout();
    rt
}

#[test]
fn system_new_dynamic_container_creates_shows_renames_and_closes_cleanly() {
    let mut rt = runtime(concat!(
        r#"<container id="main" name="Main" default_visible="1">"#,
        r#"<layout id="normal" w="200" h="100"/>"#,
        r#"</container>"#,
        r#"<container id="notifier" name="Notifier" dynamic="1" default_visible="0">"#,
        r#"<layout id="normal" w="160" h="60">"#,
        r#"<text id="heading" text=":componenttitle" x="0" y="0" w="160" h="16"/>"#,
        r#"</layout>"#,
        r#"</container>"#,
    ));
    rt.set_view_size(Some((800, 600)));
    rt.load();
    rt.ensure_layout();

    // attach a synthetic system entry so we can invoke System methods directly
    rt.systems.push(crate::maki::SystemObject {
        group: None,
        param: String::new(),
        script_id: "test".into(),
        started: true,
    });
    let sys = Handle::System(rt.systems.len() - 1);

    let call = |rt: &mut SkinRuntime, h: Handle, m: &str, args: &[Value]| -> Value {
        rt.maki_call(h, m, args)
            .unwrap_or_else(|| panic!("maki method {m} missing"))
    };

    let before = call(&mut rt, sys, "getnumcontainers", &[]).as_int();
    let created = call(
        &mut rt,
        sys,
        "newdynamiccontainer",
        &[Value::str("notifier")],
    );
    let c_handle = created.as_object().expect("dynamic container handle");

    assert_eq!(call(&mut rt, c_handle, "isdynamic", &[]).as_int(), 1);
    assert_eq!(
        call(
            &mut rt,
            sys,
            "isobjectvalid",
            std::slice::from_ref(&created)
        )
        .as_int(),
        1
    );
    assert_eq!(
        call(&mut rt, sys, "getnumcontainers", &[]).as_int(),
        before + 1
    );
    assert_eq!(rt.windows().len(), 1, "starts hidden until shown");

    let layout = call(&mut rt, c_handle, "getlayout", &[Value::str("normal")])
        .as_object()
        .expect("normal layout");
    assert_eq!(call(&mut rt, layout, "isvisible", &[]).as_int(), 0);

    // Layout.show() opens the dynamic container (as Winamp Modern's notifier.maki does)
    call(&mut rt, layout, "show", &[]);
    rt.ensure_layout();
    assert_eq!(call(&mut rt, layout, "isvisible", &[]).as_int(), 1);
    assert_eq!(rt.windows().len(), 2);

    call(&mut rt, c_handle, "setname", &[Value::str("Now Playing")]);
    assert_eq!(
        call(&mut rt, c_handle, "getname", &[]).as_string().as_ref(),
        "Now Playing"
    );

    // Container.close() closes and marks the dynamic instance invalid
    call(&mut rt, c_handle, "close", &[]);
    rt.ensure_layout();
    assert_eq!(rt.windows().len(), 1);
    assert_eq!(call(&mut rt, sys, "isobjectvalid", &[created]).as_int(), 0);
    assert_eq!(call(&mut rt, sys, "getnumcontainers", &[]).as_int(), before);

    // a second instantiation works cleanly
    let second = call(
        &mut rt,
        sys,
        "newdynamiccontainer",
        &[Value::str("notifier")],
    );
    let second_handle = second.as_object().expect("second dynamic container");
    assert_ne!(second_handle, c_handle);
    assert_eq!(call(&mut rt, sys, "isobjectvalid", &[second]).as_int(), 1);
}

#[test]
fn toggle_guid_falls_back_to_wasabi_base_hold_all_template() {
    let mut rt = runtime_with_wasabi(
        concat!(
            r#"<container id="main" name="Main" default_visible="1"><layout id="normal" w="200" h="40">"#,
            r#"<button id="ml" action="TOGGLE" param="guid:ml" x="0" y="0" w="30" h="20"/>"#,
            r#"<button id="flag" action="TOGGLE" param="not_a_window" x="40" y="0" w="30" h="20"/>"#,
            r#"</layout></container>"#,
        ),
        true,
    );
    assert_eq!(rt.windows().len(), 1);

    // clicking a non-window TOGGLE flips a flag without spawning a dynamic container
    rt.pointer_down(50, 10, 1);
    rt.pointer_up(50, 10);
    rt.ensure_layout();
    assert_eq!(rt.windows().len(), 1);

    // clicking TOGGLE guid:ml spawns Wasabi base's resizable_status container
    rt.pointer_down(10, 10, 2);
    rt.pointer_up(10, 10);
    rt.ensure_layout();
    assert_eq!(rt.windows().len(), 2, "dynamic Media Library window opens");
    let ml_btn = rt
        .objects
        .iter()
        .position(|o| o.base.id == "ml")
        .expect("ml button");
    assert!(rt.button_is_active(ml_btn), "ML toggle button lights up");

    let win_ids = rt.window_ids();
    let ml_win = win_ids[1];
    let info = rt.window_info(ml_win);
    assert_eq!(info.container, "resizable_status");
    assert_eq!(info.size, (275, 120));

    let content = rt
        .window_content_rect(ml_win)
        .expect("windowholder content rect");
    assert_eq!(content.width, 275 - 16);
    assert_eq!(content.height, 120 - 28);

    // clicking TOGGLE guid:ml again closes the dynamic container
    rt.pointer_down(10, 10, 3);
    rt.pointer_up(10, 10);
    rt.ensure_layout();
    assert_eq!(rt.windows().len(), 1, "dynamic Media Library window closes");
    assert!(!rt.button_is_active(ml_btn));
}

#[test]
fn host_can_open_and_close_dynamic_windows_and_query_content_rect() {
    let mut rt = runtime_with_wasabi(
        r#"<container id="main" name="Main" default_visible="1"><layout id="normal" w="200" h="40"/></container>"#,
        true,
    );
    rt.set_free_windows(true);

    let first = rt
        .open_dynamic_window("", "guid:{11111111-2222-3333-4444-555555555555}", "Lyrics")
        .expect("first dynamic window");
    let second = rt
        .open_dynamic_window("resizable_status", "", "Custom Panel")
        .expect("second dynamic window");
    assert_ne!(first, second);
    assert_eq!(rt.windows().len(), 3);

    let rect = rt.window_content_rect(first).expect("content rect");
    let win_rect = rt.window_rect(first);
    assert_eq!(
        rect,
        Rect::new(
            win_rect.left + 8,
            win_rect.top + 20,
            win_rect.width - 16,
            win_rect.height - 28,
        )
    );

    assert!(rt.close_window_by_id(first));
    assert_eq!(rt.windows().len(), 2);
    assert!(rt.window_content_rect(first).is_none());
    assert!(!rt.close_window_by_id(first), "already closed");
    assert!(rt.close_window_by_id(second));
    assert_eq!(rt.windows().len(), 1);
}

#[test]
fn dynamic_containers_respect_live_cap() {
    let mut rt = runtime_with_wasabi(
        r#"<container id="main" name="Main" default_visible="1"><layout id="normal" w="200" h="40"/></container>"#,
        false,
    );
    let mut opened = Vec::new();
    for i in 0..MAX_DYNAMIC_CONTAINERS {
        let win = rt
            .open_dynamic_window("modal", "", &format!("w{i}"))
            .expect("within cap");
        opened.push(win);
    }
    assert!(
        rt.open_dynamic_window("modal", "", "overflow").is_none(),
        "capped at MAX_DYNAMIC_CONTAINERS live instances"
    );
    assert!(rt.close_window_by_id(opened[0]));
    assert!(
        rt.open_dynamic_window("modal", "", "reclaimed").is_some(),
        "closing a dynamic window frees a slot"
    );
}

#[test]
fn window_content_identifies_ml_video_thinger_browser_and_skips_playlist_and_populated_buckets() {
    let mut rt = runtime(concat!(
        r#"<groupdef id="drawer.item" w="20" h="20" windowtype="custom.strip"/>"#,
        r#"<container id="main" name="Main" default_visible="1"><layout id="normal" w="200" h="40"/></container>"#,
        r#"<container id="video" name="Video" default_visible="1"><layout id="normal" w="200" h="120">"#,
        r#"<component id="vid" x="4" y="16" w="192" h="80" param="guid:{F0816D7B-FFFC-4343-80F2-E8199AA15CC3}"/>"#,
        r#"</layout></container>"#,
        r#"<container id="ml" name="Library" default_visible="1"><layout id="normal" w="200" h="120">"#,
        r#"<component id="lib" x="6" y="18" w="188" h="90" param="guid:ml"/>"#,
        r#"</layout></container>"#,
        r#"<container id="pl" name="Playlist" default_visible="1"><layout id="normal" w="200" h="120">"#,
        r#"<component id="plist" x="4" y="16" w="192" h="90" param="guid:pl"/>"#,
        r#"</layout></container>"#,
        r#"<container id="thinger" name="Thinger" default_visible="1"><layout id="normal" w="275" h="70">"#,
        r#"<componentbucket id="Component list" x="15" y="10" w="245" h="34"/>"#,
        r#"</layout></container>"#,
        r#"<container id="strip" name="Strip" default_visible="1"><layout id="normal" w="200" h="40">"#,
        r#"<componentbucket id="populated" wndtype="custom.strip" x="0" y="0" w="200" h="40"/>"#,
        r#"</layout></container>"#,
        r#"<container id="web" name="Browser" default_visible="1"><layout id="normal" w="300" h="200">"#,
        r#"<browser id="br" x="5" y="20" w="290" h="170"/>"#,
        r#"</layout></container>"#,
    ));
    rt.set_view_size(Some((800, 600)));
    rt.set_free_windows(true);
    rt.load();
    for id in ["video", "ml", "pl", "thinger", "strip", "web"] {
        assert!(rt.open_window(id), "open {id}");
    }
    rt.ensure_layout();

    let by_container = |rt: &mut SkinRuntime, id: &str| {
        rt.window_ids()
            .into_iter()
            .find(|&w| rt.window_info(w).container == id)
            .unwrap_or_else(|| panic!("window for container {id}"))
    };

    let vid_w = by_container(&mut rt, "video");
    let vid = rt.window_content(vid_w).expect("video content");
    assert_eq!(vid.tag, "component");
    assert_eq!(vid.kind, "video");
    assert_eq!(vid.guid, "f0816d7b-fffc-4343-80f2-e8199aa15cc3");
    assert_eq!(vid.rect.width, 192);
    assert_eq!(vid.rect.height, 80);

    let ml_w = by_container(&mut rt, "ml");
    let ml = rt.window_content(ml_w).expect("ml content");
    assert_eq!(ml.tag, "component");
    assert_eq!(ml.kind, "ml");
    assert_eq!(ml.guid, "6b0edf80-c9a5-11d3-9f26-00c04f39ffc6");

    let pl_w = by_container(&mut rt, "pl");
    assert!(
        rt.window_content(pl_w).is_none(),
        "built-in playlist view is drawn by walkit"
    );

    let thinger_w = by_container(&mut rt, "thinger");
    let thinger = rt.window_content(thinger_w).expect("thinger content");
    assert_eq!(thinger.tag, "componentbucket");
    assert_eq!(thinger.kind, "thinger");
    assert_eq!(thinger.guid, "");
    assert_eq!(thinger.rect.width, 245);
    assert_eq!(thinger.rect.height, 34);

    let strip_w = by_container(&mut rt, "strip");
    assert!(
        rt.window_content(strip_w).is_none(),
        "skin-populated componentbucket is drawn by walkit"
    );

    let web_w = by_container(&mut rt, "web");
    let web = rt.window_content(web_w).expect("browser content");
    assert_eq!(web.tag, "browser");
    assert_eq!(web.kind, "browser");
    assert_eq!(web.guid, "");
    assert_eq!(web.rect.width, 290);
    assert_eq!(web.rect.height, 170);
}

#[test]
fn window_contents_returns_all_visible_slots_and_skin_color_reads_named_colors() {
    let mut rt = runtime(concat!(
        r#"<elements><color id="wasabi.list.background" value="18,34,56"/>"#,
        r#"<color id="wasabi.list.text" value="220,230,240"/></elements>"#,
        r#"<container id="main" name="Main" default_visible="1"><layout id="normal" w="400" h="200">"#,
        r#"<component id="vid" x="0" y="0" w="180" h="120" param="guid:video"/>"#,
        r#"<component id="hidden" x="0" y="0" w="100" h="50" param="guid:avs" visible="0"/>"#,
        r#"<group id="collapsed" x="0" y="0" w="100" h="0">"#,
        r#"<component id="zero" x="0" y="0" w="100" h="50" param="guid:ml"/>"#,
        r#"</group>"#,
        r#"<browser id="br" x="200" y="10" w="190" h="180"/>"#,
        r#"</layout></container>"#,
    ));
    rt.set_view_size(Some((800, 600)));
    rt.load();
    rt.ensure_layout();

    let main = rt.main_window().expect("main window");
    let slots = rt.window_contents(main);
    assert_eq!(slots.len(), 2);
    assert_eq!(slots[0].kind, "video");
    assert_eq!(slots[0].rect, Rect::new(0, 0, 180, 120));
    assert_eq!(slots[1].kind, "browser");
    assert_eq!(slots[1].rect, Rect::new(200, 10, 190, 180));

    assert_eq!(
        rt.skin_color("wasabi.list.background"),
        Some(crate::draw::Rgb(0x12_22_38))
    );
    assert_eq!(
        rt.skin_color("wasabi.list.text"),
        Some(crate::draw::Rgb(0xDC_E6_F0))
    );
    assert_eq!(rt.skin_color("does.not.exist"), None);
}
