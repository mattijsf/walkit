// SPDX-License-Identifier: GPL-3.0-or-later

//! Tests for MAKI window helpers, triggerAction, hover queries, layout scale/center,
//! Region/Map, newGroupAsLayout, mouse wheel events, and keyboard events.

use std::rc::Rc;

use super::{runtime, SkinRuntime};
use crate::draw::FontDef;
use crate::files::MemoryFiles;
use crate::host::{Clock, SkinHost, SkinSetup};
use crate::maki::program::{op, Binding, MethodRef, Op, Program, VarDecl};
use crate::maki::{Handle, Kind, Script, SystemObject, Value};
use crate::player::FakePlayer;

fn attach_system(rt: &mut SkinRuntime) -> Handle {
    rt.systems.push(SystemObject {
        group: None,
        param: String::new(),
        script_id: "test".into(),
        started: true,
    });
    Handle::System(rt.systems.len() - 1)
}

fn call(rt: &mut SkinRuntime, h: Handle, method: &str, args: &[Value]) -> Value {
    rt.maki_call(h, method, args)
        .unwrap_or_else(|| panic!("maki method {method} missing"))
}

#[test]
fn get_token_preserves_empty_fields_and_handles_missing_tokens() {
    let mut rt = runtime("");
    let sys = attach_system(&mut rt);
    for (separator, index, expected) in [
        ("::", 0, "α"),
        ("::", 1, ""),
        ("::", 2, "β"),
        ("::", 3, ""),
        ("::", -1, ""),
        ("::", i32::MAX, ""),
        ("", 0, "α::::β"),
        ("", 1, ""),
    ] {
        let args = [
            Value::str("α::::β"),
            Value::str(separator),
            Value::Int(index),
        ];
        assert_eq!(
            call(&mut rt, sys, "gettoken", &args).as_string().as_ref(),
            expected
        );
    }
}

#[test]
fn system_show_hide_and_hide_named_window() {
    let mut rt = runtime(concat!(
        r#"<container id="main" name="Main" default_visible="1">"#,
        r#"<layout id="normal" w="200" h="100"/>"#,
        r#"</container>"#,
        r#"<container id="eq" name="Equalizer" default_visible="0">"#,
        r#"<layout id="normal" w="200" h="80"/>"#,
        r#"</container>"#,
        r#"<container id="notifier" name="Notifier" dynamic="1" default_visible="0">"#,
        r#"<layout id="normal" w="140" h="50"/>"#,
        r#"</container>"#,
    ));
    rt.set_view_size(Some((800, 600)));
    rt.load();
    rt.ensure_layout();
    let sys = attach_system(&mut rt);

    assert_eq!(rt.windows().len(), 1);

    let eq_layout = call(
        &mut rt,
        sys,
        "showwindow",
        &[Value::str("eq"), Value::str(""), Value::Int(0)],
    );
    let eq_handle = eq_layout.as_object().expect("eq layout handle");
    rt.ensure_layout();
    assert_eq!(rt.windows().len(), 2);

    call(&mut rt, sys, "hidewindow", &[Value::Obj(eq_handle)]);
    rt.ensure_layout();
    assert_eq!(rt.windows().len(), 1);

    call(
        &mut rt,
        sys,
        "showwindow",
        &[Value::str("eq"), Value::str(""), Value::Int(0)],
    );
    rt.ensure_layout();
    assert_eq!(rt.windows().len(), 2);

    call(&mut rt, sys, "hidenamedwindow", &[Value::str("eq")]);
    rt.ensure_layout();
    assert_eq!(rt.windows().len(), 1);

    // dynamic template opened via showWindow
    let dyn_layout = call(
        &mut rt,
        sys,
        "showwindow",
        &[Value::str("notifier"), Value::str(""), Value::Int(0)],
    );
    let dyn_handle = dyn_layout.as_object().expect("dynamic layout handle");
    rt.ensure_layout();
    assert_eq!(rt.windows().len(), 2);

    call(&mut rt, sys, "hidewindow", &[Value::Obj(dyn_handle)]);
    rt.ensure_layout();
    assert_eq!(rt.windows().len(), 1);
}

#[test]
fn system_trigger_action_runs_player_and_toggle_actions() {
    let mut rt = runtime(concat!(
        r#"<container id="main" name="Main" default_visible="1">"#,
        r#"<layout id="normal" w="200" h="100">"#,
        r#"<button id="btn" x="10" y="10" w="20" h="20"/>"#,
        r#"</layout></container>"#,
        r#"<container id="eq" name="EQ" default_visible="0">"#,
        r#"<layout id="normal" w="200" h="80"/>"#,
        r#"</container>"#,
    ));
    rt.set_view_size(Some((800, 600)));
    rt.load();
    rt.ensure_layout();
    let sys = attach_system(&mut rt);

    let main_c = call(&mut rt, sys, "getcontainer", &[Value::str("main")])
        .as_object()
        .unwrap();
    let normal = call(&mut rt, main_c, "getlayout", &[Value::str("normal")])
        .as_object()
        .unwrap();
    let btn = call(&mut rt, normal, "getobject", &[Value::str("btn")])
        .as_object()
        .unwrap();

    assert_eq!(call(&mut rt, sys, "getstatus", &[]).as_int(), 0);
    call(
        &mut rt,
        sys,
        "triggeraction",
        &[Value::Obj(btn), Value::str("PLAY"), Value::str("")],
    );
    assert_eq!(call(&mut rt, sys, "getstatus", &[]).as_int(), 1);

    assert_eq!(rt.windows().len(), 1);
    call(
        &mut rt,
        sys,
        "triggeraction",
        &[Value::Obj(btn), Value::str("TOGGLE"), Value::str("eq")],
    );
    rt.ensure_layout();
    assert_eq!(rt.windows().len(), 2);
}

#[test]
fn gui_object_is_mouse_over_rect_and_is_mouse_over() {
    let mut rt = runtime(concat!(
        r#"<container id="main" name="Main" default_visible="1">"#,
        r#"<layout id="normal" w="200" h="100">"#,
        r#"<button id="btn" x="20" y="30" w="40" h="20"/>"#,
        r#"</layout></container>"#,
    ));
    rt.load();
    rt.ensure_layout();
    let sys = attach_system(&mut rt);

    let main_c = call(&mut rt, sys, "getcontainer", &[Value::str("main")])
        .as_object()
        .unwrap();
    let normal = call(&mut rt, main_c, "getlayout", &[Value::str("normal")])
        .as_object()
        .unwrap();
    let btn = call(&mut rt, normal, "getobject", &[Value::str("btn")])
        .as_object()
        .unwrap();

    assert_eq!(
        call(
            &mut rt,
            btn,
            "ismouseover",
            &[Value::Int(25), Value::Int(35)]
        )
        .as_int(),
        1
    );
    assert_eq!(
        call(&mut rt, btn, "ismouseover", &[Value::Int(5), Value::Int(5)]).as_int(),
        0
    );

    assert_eq!(call(&mut rt, btn, "ismouseoverrect", &[]).as_int(), 0);

    rt.pointer_hover(30, 40);
    assert_eq!(call(&mut rt, btn, "ismouseoverrect", &[]).as_int(), 1);

    rt.pointer_hover(5, 5);
    assert_eq!(call(&mut rt, btn, "ismouseoverrect", &[]).as_int(), 0);

    rt.pointer_hover(30, 40);
    assert_eq!(call(&mut rt, btn, "ismouseoverrect", &[]).as_int(), 1);

    // outside all windows clears hover state
    rt.pointer_hover(500, 500);
    assert_eq!(call(&mut rt, btn, "ismouseoverrect", &[]).as_int(), 0);

    rt.pointer_hover(30, 40);
    rt.pointer_leave();
    assert_eq!(call(&mut rt, btn, "ismouseoverrect", &[]).as_int(), 0);
}

#[test]
fn layout_set_scale_center_and_container_center_layouts() {
    let mut rt = runtime(concat!(
        r#"<container id="main" name="Main" default_visible="1">"#,
        r#"<layout id="normal" w="200" h="100"/>"#,
        r#"<layout id="shade" w="200" h="20"/>"#,
        r#"</container>"#,
    ));
    rt.set_view_size(Some((800, 600)));
    rt.load();
    rt.ensure_layout();
    let sys = attach_system(&mut rt);

    let main_c = call(&mut rt, sys, "getcontainer", &[Value::str("main")])
        .as_object()
        .unwrap();
    let normal = call(&mut rt, main_c, "getlayout", &[Value::str("normal")])
        .as_object()
        .unwrap();
    let shade = call(&mut rt, main_c, "getlayout", &[Value::str("shade")])
        .as_object()
        .unwrap();

    assert!((call(&mut rt, normal, "getscale", &[]).as_double() - 1.0).abs() < 1e-6);

    call(&mut rt, normal, "setscale", &[Value::Num(2.0)]);
    assert!((call(&mut rt, normal, "getscale", &[]).as_double() - 2.0).abs() < 1e-6);

    // clamped to [0.25, 8.0]
    call(&mut rt, normal, "setscale", &[Value::Num(0.1)]);
    assert!((call(&mut rt, normal, "getscale", &[]).as_double() - 0.25).abs() < 1e-6);
    call(&mut rt, normal, "setscale", &[Value::Num(20.0)]);
    assert!((call(&mut rt, normal, "getscale", &[]).as_double() - 8.0).abs() < 1e-6);
    call(&mut rt, normal, "setscale", &[Value::Num(1.0)]);

    call(&mut rt, normal, "center", &[]);
    assert_eq!(call(&mut rt, normal, "getleft", &[]).as_int(), 300);
    assert_eq!(call(&mut rt, normal, "gettop", &[]).as_int(), 250);

    call(&mut rt, main_c, "centerlayouts", &[]);
    assert_eq!(call(&mut rt, shade, "getleft", &[]).as_int(), 300);
    assert_eq!(call(&mut rt, shade, "gettop", &[]).as_int(), 290);
}

struct PixelHost {
    pixels: Vec<u32>,
}

impl SkinHost for PixelHost {
    fn image_size(&mut self, file: &str) -> Option<(i32, i32)> {
        (file == "mask.png").then_some((10, 10))
    }

    fn pixels(&mut self, file: &str, x: i32, y: i32, w: i32, h: i32) -> Option<Vec<u32>> {
        if file != "mask.png" || x != 0 || y != 0 || w != 10 || h != 10 {
            return None;
        }
        Some(self.pixels.clone())
    }

    fn text_width(&mut self, text: &str, _font: Option<&FontDef>, size: i32, _bold: bool) -> i32 {
        text.chars().count() as i32 * size * 6 / 10
    }

    fn log(&mut self, _message: &str) {}
    fn invalidate(&mut self) {}
}

#[test]
fn region_and_map_get_region_operations() {
    const MAP_GUID: &str = "38603665461b42a7aa75d83f6667bf73";
    const REGION_GUID: &str = "3a370c023cbf439f84f186885bcf1e36";

    // 10x10 bitmap: non-transparent in x in 2..6, y in 3..8; bright red (>= 128) in x in 3..5, y in 4..7
    let mut pixels = vec![0x00_00_00_00u32; 100];
    for y in 3..8 {
        for x in 2..6 {
            let r = if (3..5).contains(&x) && (4..7).contains(&y) {
                200u32
            } else {
                50u32
            };
            pixels[y * 10 + x] = 0xFF_00_00_00 | (r << 16);
        }
    }

    let mut files = MemoryFiles::new();
    files.insert(
        "skin.xml",
        &br#"<WinampAbstractionLayer version="0.8"><include file="player.xml"/></WinampAbstractionLayer>"#[..],
    );
    files.insert(
        "player.xml",
        concat!(
            r#"<elements><bitmap id="mask" file="mask.png"/></elements>"#,
            r#"<container id="main" name="Main" default_visible="1"><layout id="normal" w="100" h="100"/></container>"#,
        )
        .as_bytes(),
    );
    let clock: Clock = Rc::new(|| 0);
    let mut rt = SkinRuntime::new(
        Box::new(files),
        Box::new(PixelHost { pixels }),
        Box::new(FakePlayer::new(clock.clone())),
        SkinSetup::default(),
        clock,
    );
    rt.load();
    rt.ensure_layout();

    let map = rt.create(MAP_GUID).expect("Map");
    call(&mut rt, map, "loadmap", &[Value::str("mask")]);

    let reg = call(&mut rt, map, "getregion", &[])
        .as_object()
        .expect("Map.getRegion()");
    assert_eq!(call(&mut rt, reg, "getboundingboxx", &[]).as_int(), 2);
    assert_eq!(call(&mut rt, reg, "getboundingboxy", &[]).as_int(), 3);
    assert_eq!(call(&mut rt, reg, "getboundingboxw", &[]).as_int(), 4);
    assert_eq!(call(&mut rt, reg, "getboundingboxh", &[]).as_int(), 5);

    let r2 = rt.create(REGION_GUID).expect("Region");
    call(
        &mut rt,
        r2,
        "loadfrommap",
        &[Value::Obj(map), Value::Int(128), Value::Int(0)],
    );
    assert_eq!(call(&mut rt, r2, "getboundingboxx", &[]).as_int(), 3);
    assert_eq!(call(&mut rt, r2, "getboundingboxy", &[]).as_int(), 4);
    assert_eq!(call(&mut rt, r2, "getboundingboxw", &[]).as_int(), 2);
    assert_eq!(call(&mut rt, r2, "getboundingboxh", &[]).as_int(), 3);

    call(&mut rt, r2, "offset", &[Value::Int(10), Value::Int(20)]);
    assert_eq!(call(&mut rt, r2, "getboundingboxx", &[]).as_int(), 13);
    assert_eq!(call(&mut rt, r2, "getboundingboxy", &[]).as_int(), 24);

    call(&mut rt, reg, "add", &[Value::Obj(r2)]);
    assert_eq!(call(&mut rt, reg, "getboundingboxx", &[]).as_int(), 2);
    assert_eq!(call(&mut rt, reg, "getboundingboxy", &[]).as_int(), 3);
    assert_eq!(call(&mut rt, reg, "getboundingboxw", &[]).as_int(), 13);
    assert_eq!(call(&mut rt, reg, "getboundingboxh", &[]).as_int(), 24);

    let r3 = rt.create(REGION_GUID).expect("Region");
    call(&mut rt, r3, "copy", &[Value::Obj(reg)]);
    call(&mut rt, r3, "stretch", &[Value::Num(2.0)]);
    assert_eq!(call(&mut rt, r3, "getboundingboxw", &[]).as_int(), 26);
    assert_eq!(call(&mut rt, r3, "getboundingboxh", &[]).as_int(), 48);

    call(&mut rt, r3, "offset", &[Value::Int(-4), Value::Int(-6)]);
    call(&mut rt, reg, "sub", &[Value::Obj(r3)]);
    assert_eq!(call(&mut rt, reg, "getboundingboxw", &[]).as_int(), 0);
    assert_eq!(call(&mut rt, reg, "getboundingboxh", &[]).as_int(), 0);
}

#[test]
fn system_new_group_as_layout_instantiates_groupdef() {
    let mut rt = runtime(concat!(
        r#"<groupdef id="panel" w="120" h="40">"#,
        r#"<text id="lbl" text="Hello" x="4" y="4" w="100" h="16"/>"#,
        r#"</groupdef>"#,
        r#"<container id="main" name="Main" default_visible="1"><layout id="normal" w="200" h="100"/></container>"#,
    ));
    rt.load();
    rt.ensure_layout();
    let sys = attach_system(&mut rt);

    let layout = call(&mut rt, sys, "newgroupaslayout", &[Value::str("panel")])
        .as_object()
        .expect("layout handle");
    assert_eq!(call(&mut rt, layout, "islayout", &[]).as_int(), 1);
    let lbl = call(&mut rt, layout, "getobject", &[Value::str("lbl")])
        .as_object()
        .expect("child text object");
    assert_eq!(
        call(&mut rt, lbl, "gettext", &[]).as_string().as_ref(),
        "Hello"
    );
}

fn var(kind: Kind, initial: Value) -> VarDecl {
    VarDecl {
        kind,
        guid: None,
        class_var: None,
        global: true,
        initial,
        system: false,
        constant: None,
    }
}

fn ins(opcode: u8, arg: i32) -> Op {
    Op {
        opcode,
        arg,
        argc: -1,
        offset: 0,
    }
}

#[test]
fn mouse_wheel_and_key_events_dispatch_to_maki_scripts() {
    let mut rt = runtime(concat!(
        r#"<container id="main" name="Main" default_visible="1">"#,
        r#"<layout id="normal" w="200" h="100">"#,
        r#"<button id="btn" x="10" y="10" w="40" h="40"/>"#,
        r#"</layout></container>"#,
    ));
    rt.load();
    rt.ensure_layout();
    let sys = attach_system(&mut rt);

    let main_c = call(&mut rt, sys, "getcontainer", &[Value::str("main")])
        .as_object()
        .unwrap();
    let normal = call(&mut rt, main_c, "getlayout", &[Value::str("normal")])
        .as_object()
        .unwrap();

    // Variables:
    // 0: system handle
    // 1: layout handle
    // 2: captured wheel_up lines (int)
    // 3: captured wheel_down lines (int)
    // 4: captured wheel_clicked (int)
    // 5: wheel return value (int, starts 1)
    // 6: captured System.onKeyDown string
    // 7: captured Layout.onKeyDown keycode (int)
    // 8: captured Layout.onKeyUp keycode (int)
    // 9: captured Layout.onChar string
    let program = Program {
        id: "events.maki".into(),
        version: 1024,
        classes: vec![],
        methods: vec![
            MethodRef {
                class_index: 0,
                name: "onmousewheelup".into(),
            },
            MethodRef {
                class_index: 0,
                name: "onmousewheeldown".into(),
            },
            MethodRef {
                class_index: 0,
                name: "onkeydown".into(),
            },
            MethodRef {
                class_index: 0,
                name: "onkeyup".into(),
            },
            MethodRef {
                class_index: 0,
                name: "onchar".into(),
            },
        ],
        variables: vec![
            var(Kind::Object, Value::Obj(sys)),
            var(Kind::Object, Value::Obj(normal)),
            var(Kind::Int, Value::Int(0)),
            var(Kind::Int, Value::Int(0)),
            var(Kind::Int, Value::Int(-1)),
            var(Kind::Int, Value::Int(1)),
            var(Kind::String, Value::str("")),
            var(Kind::Int, Value::Int(0)),
            var(Kind::Int, Value::Int(0)),
            var(Kind::String, Value::str("")),
        ],
        bindings: vec![
            Binding {
                variable: 1,
                method: 0,
                code_index: 0,
            },
            Binding {
                variable: 1,
                method: 1,
                code_index: 4,
            },
            Binding {
                variable: 0,
                method: 2,
                code_index: 8,
            },
            Binding {
                variable: 1,
                method: 2,
                code_index: 10,
            },
            Binding {
                variable: 1,
                method: 3,
                code_index: 12,
            },
            Binding {
                variable: 1,
                method: 4,
                code_index: 14,
            },
        ],
        code: vec![
            // 0: onmousewheelup(clicked, lines) -> return var 5
            ins(op::POP_TO, 4),
            ins(op::POP_TO, 2),
            ins(op::PUSH, 5),
            ins(op::RETURN, 0),
            // 4: onmousewheeldown(clicked, lines) -> return var 5
            ins(op::POP_TO, 4),
            ins(op::POP_TO, 3),
            ins(op::PUSH, 5),
            ins(op::RETURN, 0),
            // 8: System.onkeydown(key)
            ins(op::POP_TO, 6),
            ins(op::RETURN, 0),
            // 10: Layout.onkeydown(vk)
            ins(op::POP_TO, 7),
            ins(op::RETURN, 0),
            // 12: Layout.onkeyup(vk)
            ins(op::POP_TO, 8),
            ins(op::RETURN, 0),
            // 14: Layout.onchar(ch)
            ins(op::POP_TO, 9),
            ins(op::RETURN, 0),
        ],
    };

    let script = Script::new(Rc::new(program), sys, |_| None);
    rt.scripts.push(script);

    // wheel up over child button bubbles up to layout
    assert!(rt.scroll_at(20, 20, -3));
    assert_eq!(rt.scripts[0].cells[4].value.as_int(), 0);
    assert_eq!(rt.scripts[0].cells[2].value.as_int(), 3);

    // wheel down
    assert!(rt.scroll_at(20, 20, 2));
    assert_eq!(rt.scripts[0].cells[3].value.as_int(), 2);

    // returning 0 from wheel handler reports unhandled
    rt.scripts[0].cells[5].assign(Value::Int(0));
    assert!(!rt.scroll_at(20, 20, 1));

    // key events
    assert!(rt.key_down("ctrl+a"));
    assert_eq!(rt.scripts[0].cells[6].value.as_string().as_ref(), "ctrl+a");
    assert_eq!(rt.scripts[0].cells[7].value.as_int(), 65);

    assert!(rt.key_up("escape"));
    assert_eq!(rt.scripts[0].cells[8].value.as_int(), 27);

    assert!(rt.key_char("x"));
    assert_eq!(rt.scripts[0].cells[9].value.as_string().as_ref(), "x");
}

#[test]
fn album_art_renders_pixels_and_falls_back_to_notfound() {
    use crate::draw::{DrawCmd, Rect};
    use crate::player::AlbumArt;
    use std::cell::RefCell;

    struct ArtPlayer {
        inner: FakePlayer,
        art: Rc<RefCell<Option<AlbumArt>>>,
    }
    impl crate::player::Player for ArtPlayer {
        fn status(&self) -> crate::player::Status {
            self.inner.status()
        }
        fn position_ms(&self) -> i32 {
            self.inner.position_ms()
        }
        fn length_ms(&self) -> i32 {
            self.inner.length_ms()
        }
        fn title(&self) -> String {
            self.inner.title()
        }
        fn bitrate_kbps(&self) -> i32 {
            self.inner.bitrate_kbps()
        }
        fn sample_rate_khz(&self) -> i32 {
            self.inner.sample_rate_khz()
        }
        fn channels(&self) -> i32 {
            self.inner.channels()
        }
        fn volume(&self) -> i32 {
            self.inner.volume()
        }
        fn set_volume(&mut self, v: i32) {
            self.inner.set_volume(v);
        }
        fn shuffle(&self) -> bool {
            self.inner.shuffle()
        }
        fn set_shuffle(&mut self, on: bool) {
            self.inner.set_shuffle(on);
        }
        fn repeat(&self) -> bool {
            self.inner.repeat()
        }
        fn set_repeat(&mut self, on: bool) {
            self.inner.set_repeat(on);
        }
        fn crossfade(&self) -> bool {
            self.inner.crossfade()
        }
        fn set_crossfade(&mut self, on: bool) {
            self.inner.set_crossfade(on);
        }
        fn eq_enabled(&self) -> bool {
            self.inner.eq_enabled()
        }
        fn set_eq_enabled(&mut self, on: bool) {
            self.inner.set_eq_enabled(on);
        }
        fn eq_bands(&self) -> Vec<i32> {
            self.inner.eq_bands()
        }
        fn eq_preamp(&self) -> i32 {
            self.inner.eq_preamp()
        }
        fn set_eq_preamp(&mut self, v: i32) {
            self.inner.set_eq_preamp(v);
        }
        fn pan(&self) -> i32 {
            self.inner.pan()
        }
        fn set_pan(&mut self, v: i32) {
            self.inner.set_pan(v);
        }
        fn play(&mut self) {
            self.inner.play();
        }
        fn pause(&mut self) {
            self.inner.pause();
        }
        fn stop(&mut self) {
            self.inner.stop();
        }
        fn next(&mut self) {
            self.inner.next();
        }
        fn previous(&mut self) {
            self.inner.previous();
        }
        fn eject(&mut self) {
            self.inner.eject();
        }
        fn seek_to(&mut self, ms: i32) {
            self.inner.seek_to(ms);
        }
        fn set_eq_band(&mut self, band: i32, value: i32) {
            self.inner.set_eq_band(band, value);
        }
        fn spectrum(&self) -> Vec<f32> {
            self.inner.spectrum()
        }
        fn vu(&self) -> (i32, i32) {
            self.inner.vu()
        }
        fn album_art(&self) -> Option<AlbumArt> {
            self.art.borrow().clone()
        }
    }

    let mut files = MemoryFiles::new();
    files.insert(
        "skin.xml",
        &br#"<WinampAbstractionLayer version="0.8"><include file="player.xml"/></WinampAbstractionLayer>"#[..],
    );
    files.insert(
        "player.xml",
        concat!(
            r#"<elements><bitmap id="nf" file="nf.png" w="40" h="40"/></elements>"#,
            r#"<container id="main" name="Main" default_visible="1"><layout id="normal" w="120" h="120">"#,
            r#"<AlbumArt id="art" x="10" y="10" w="100" h="100" notfoundImage="nf"/>"#,
            r#"</layout></container>"#,
        )
        .as_bytes(),
    );
    let art_slot = Rc::new(RefCell::new(None));
    let clock: Clock = Rc::new(|| 0);
    let mut rt = SkinRuntime::new(
        Box::new(files),
        Box::new(PixelHost { pixels: Vec::new() }),
        Box::new(ArtPlayer {
            inner: FakePlayer::new(clock.clone()),
            art: art_slot.clone(),
        }),
        SkinSetup::default(),
        clock,
    );
    rt.load();
    let art_id = rt.find_object(rt.main_layout().unwrap(), "art").unwrap();

    // Without cover art: isInvalid is true, draws notfoundImage
    assert_eq!(
        call(&mut rt, Handle::Gui(art_id), "isinvalid", &[]).as_int(),
        1
    );
    let cmds = rt.draw_main();
    assert!(cmds
        .iter()
        .any(|c| matches!(c, DrawCmd::Image { bitmap, .. } if bitmap.file.as_ref() == "nf.png")));

    // With 4x2 cover art: isInvalid is false, draws aspect-fitted stable Pixels (100x50 centered at y=35)
    *art_slot.borrow_mut() = Some(AlbumArt {
        w: 4,
        h: 2,
        argb: Rc::from(vec![0xFF11_2233u32; 8]),
    });
    assert!(rt.tick());
    assert_eq!(
        call(&mut rt, Handle::Gui(art_id), "isinvalid", &[]).as_int(),
        0
    );
    let cmds = rt.draw_main();
    assert!(cmds.iter().any(|c| matches!(
        c,
        DrawCmd::Pixels {
            rect,
            w: 4,
            h: 2,
            stable: true,
            ..
        } if *rect == Rect::new(10, 35, 100, 50)
    )));
}

fn attach_rating_listener(rt: &mut SkinRuntime, sys: Handle) -> usize {
    let program = Program {
        id: "rating.maki".into(),
        version: 1024,
        classes: vec!["d6f50f6493fa49b793f1ba66efae3e98".into()],
        methods: vec![
            MethodRef {
                class_index: 0,
                name: "oncurrenttrackrated".into(),
            },
            MethodRef {
                class_index: 0,
                name: "getcurrenttrackrating".into(),
            },
        ],
        variables: vec![
            var(Kind::Object, Value::Obj(sys)),
            var(Kind::Int, Value::Int(-1)),
            var(Kind::Int, Value::Int(-1)),
            var(Kind::Int, Value::Int(0)),
            var(Kind::Int, Value::Int(1)),
        ],
        bindings: vec![Binding {
            variable: 0,
            method: 0,
            code_index: 0,
        }],
        code: vec![
            // onCurrentTrackRated(int rating):
            // cells[1] = rating; cells[2] = System.getCurrentTrackRating(); cells[3] += 1;
            ins(op::POP_TO, 1),
            ins(op::PUSH, 0),
            ins(op::CALL, 1),
            ins(op::POP_TO, 2),
            ins(op::PUSH, 3),
            ins(op::PUSH, 4),
            ins(op::ADD, 0),
            ins(op::POP_TO, 3),
            ins(op::RETURN, 0),
        ],
    };
    let idx = rt.scripts.len();
    rt.scripts
        .push(Script::new(Rc::new(program), sys, |_| None));
    idx
}

#[test]
fn system_track_rating_get_set_clamp_and_on_rated_events() {
    let mut rt = runtime(
        r#"<container id="main" name="Main" default_visible="1"><layout id="normal" w="200" h="100"/></container>"#,
    );
    rt.load();
    rt.ensure_layout();
    let sys = attach_system(&mut rt);
    let s = attach_rating_listener(&mut rt, sys);
    rt.draw_main();

    assert_eq!(call(&mut rt, sys, "getcurrenttrackrating", &[]).as_int(), 0);
    assert!(!rt.tick());
    assert_eq!(rt.scripts[s].cells[3].value.as_int(), 0);

    // Script-initiated rating updates Player, last_rating, and fires onCurrentTrackRated synchronously.
    call(&mut rt, sys, "setcurrenttrackrating", &[Value::Int(4)]);
    assert_eq!(rt.player().rating(), 4);
    assert_eq!(call(&mut rt, sys, "getcurrenttrackrating", &[]).as_int(), 4);
    assert_eq!(rt.scripts[s].cells[1].value.as_int(), 4);
    assert_eq!(rt.scripts[s].cells[2].value.as_int(), 4);
    assert_eq!(rt.scripts[s].cells[3].value.as_int(), 1);

    // Subsequent tick must not re-fire onCurrentTrackRated.
    assert!(!rt.tick());
    assert_eq!(rt.scripts[s].cells[3].value.as_int(), 1);

    // Out-of-range script values clamp to 0..=5.
    call(&mut rt, sys, "setcurrenttrackrating", &[Value::Int(9)]);
    assert_eq!(rt.player().rating(), 5);
    assert_eq!(rt.scripts[s].cells[1].value.as_int(), 5);
    assert_eq!(rt.scripts[s].cells[3].value.as_int(), 2);

    call(&mut rt, sys, "setcurrenttrackrating", &[Value::Int(-3)]);
    assert_eq!(rt.player().rating(), 0);
    assert_eq!(rt.scripts[s].cells[1].value.as_int(), 0);
    assert_eq!(rt.scripts[s].cells[3].value.as_int(), 3);

    // External Player change is visible immediately via getCurrentTrackRating and fires on tick.
    rt.player().set_rating(2);
    assert_eq!(call(&mut rt, sys, "getcurrenttrackrating", &[]).as_int(), 2);
    assert_eq!(rt.scripts[s].cells[3].value.as_int(), 3);
    assert!(rt.tick());
    assert_eq!(rt.scripts[s].cells[1].value.as_int(), 2);
    assert_eq!(rt.scripts[s].cells[2].value.as_int(), 2);
    assert_eq!(rt.scripts[s].cells[3].value.as_int(), 4);

    rt.draw_main();
    assert!(!rt.tick());
    assert_eq!(rt.scripts[s].cells[3].value.as_int(), 4);

    // External clear (0) fires onCurrentTrackRated(0) on tick.
    rt.player().set_rating(0);
    assert!(rt.tick());
    assert_eq!(rt.scripts[s].cells[1].value.as_int(), 0);
    assert_eq!(rt.scripts[s].cells[2].value.as_int(), 0);
    assert_eq!(rt.scripts[s].cells[3].value.as_int(), 5);
}

#[test]
fn system_track_rating_snaps_back_when_host_ignores_set_rating() {
    use std::cell::{Cell, RefCell};

    struct ReadOnlyRatingPlayer {
        inner: FakePlayer,
        rating: Rc<Cell<i32>>,
        attempted: Rc<RefCell<Vec<i32>>>,
    }
    impl crate::player::Player for ReadOnlyRatingPlayer {
        fn status(&self) -> crate::player::Status {
            self.inner.status()
        }
        fn position_ms(&self) -> i32 {
            self.inner.position_ms()
        }
        fn length_ms(&self) -> i32 {
            self.inner.length_ms()
        }
        fn title(&self) -> String {
            self.inner.title()
        }
        fn bitrate_kbps(&self) -> i32 {
            self.inner.bitrate_kbps()
        }
        fn sample_rate_khz(&self) -> i32 {
            self.inner.sample_rate_khz()
        }
        fn channels(&self) -> i32 {
            self.inner.channels()
        }
        fn volume(&self) -> i32 {
            self.inner.volume()
        }
        fn set_volume(&mut self, v: i32) {
            self.inner.set_volume(v);
        }
        fn shuffle(&self) -> bool {
            self.inner.shuffle()
        }
        fn set_shuffle(&mut self, on: bool) {
            self.inner.set_shuffle(on);
        }
        fn repeat(&self) -> bool {
            self.inner.repeat()
        }
        fn set_repeat(&mut self, on: bool) {
            self.inner.set_repeat(on);
        }
        fn crossfade(&self) -> bool {
            self.inner.crossfade()
        }
        fn set_crossfade(&mut self, on: bool) {
            self.inner.set_crossfade(on);
        }
        fn eq_enabled(&self) -> bool {
            self.inner.eq_enabled()
        }
        fn set_eq_enabled(&mut self, on: bool) {
            self.inner.set_eq_enabled(on);
        }
        fn eq_bands(&self) -> Vec<i32> {
            self.inner.eq_bands()
        }
        fn eq_preamp(&self) -> i32 {
            self.inner.eq_preamp()
        }
        fn set_eq_preamp(&mut self, v: i32) {
            self.inner.set_eq_preamp(v);
        }
        fn pan(&self) -> i32 {
            self.inner.pan()
        }
        fn set_pan(&mut self, v: i32) {
            self.inner.set_pan(v);
        }
        fn play(&mut self) {
            self.inner.play();
        }
        fn pause(&mut self) {
            self.inner.pause();
        }
        fn stop(&mut self) {
            self.inner.stop();
        }
        fn next(&mut self) {
            self.inner.next();
        }
        fn previous(&mut self) {
            self.inner.previous();
        }
        fn eject(&mut self) {
            self.inner.eject();
        }
        fn seek_to(&mut self, ms: i32) {
            self.inner.seek_to(ms);
        }
        fn set_eq_band(&mut self, band: i32, value: i32) {
            self.inner.set_eq_band(band, value);
        }
        fn spectrum(&self) -> Vec<f32> {
            self.inner.spectrum()
        }
        fn vu(&self) -> (i32, i32) {
            self.inner.vu()
        }
        fn rating(&self) -> i32 {
            self.rating.get()
        }
        fn set_rating(&mut self, rating: i32) {
            self.attempted.borrow_mut().push(rating);
        }
    }

    let mut files = MemoryFiles::new();
    files.insert(
        "skin.xml",
        &br#"<WinampAbstractionLayer version="0.8"><include file="player.xml"/></WinampAbstractionLayer>"#[..],
    );
    files.insert(
        "player.xml",
        &br#"<container id="main" name="Main" default_visible="1"><layout id="normal" w="100" h="100"/></container>"#[..],
    );
    let rating = Rc::new(Cell::new(0));
    let attempted = Rc::new(RefCell::new(Vec::new()));
    let clock: Clock = Rc::new(|| 0);
    let mut rt = SkinRuntime::new(
        Box::new(files),
        Box::new(PixelHost { pixels: Vec::new() }),
        Box::new(ReadOnlyRatingPlayer {
            inner: FakePlayer::new(clock.clone()),
            rating: rating.clone(),
            attempted: attempted.clone(),
        }),
        SkinSetup::default(),
        clock,
    );
    rt.load();
    let sys = attach_system(&mut rt);
    let s = attach_rating_listener(&mut rt, sys);
    rt.draw_main();
    rt.record_events(true);

    // Host ignores set_rating(4): actual stays 0, yet onCurrentTrackRated(0) still fires so UI snaps back.
    call(&mut rt, sys, "setcurrenttrackrating", &[Value::Int(4)]);
    assert_eq!(*attempted.borrow(), vec![4]);
    assert_eq!(call(&mut rt, sys, "getcurrenttrackrating", &[]).as_int(), 0);
    assert_eq!(rt.scripts[s].cells[1].value.as_int(), 0);
    assert_eq!(rt.scripts[s].cells[2].value.as_int(), 0);
    assert_eq!(rt.scripts[s].cells[3].value.as_int(), 1);
    let events = rt.take_recorded_events();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].event, "oncurrenttrackrated");
    assert_eq!(events[0].args, vec![Value::Int(0)]);

    assert!(!rt.tick());
    assert!(rt.take_recorded_events().is_empty());

    // Out-of-range external host rating clamps to 0..=5 on read and on tick dispatch.
    rating.set(7);
    assert_eq!(call(&mut rt, sys, "getcurrenttrackrating", &[]).as_int(), 5);
    assert!(rt.tick());
    assert_eq!(rt.scripts[s].cells[1].value.as_int(), 5);
    assert_eq!(rt.scripts[s].cells[3].value.as_int(), 2);
    rt.take_recorded_events();

    // Host ignores change from 5 -> 2: snaps back to 5.
    call(&mut rt, sys, "setcurrenttrackrating", &[Value::Int(2)]);
    assert_eq!(*attempted.borrow(), vec![4, 2]);
    assert_eq!(rt.scripts[s].cells[1].value.as_int(), 5);
    assert_eq!(rt.scripts[s].cells[3].value.as_int(), 3);
}

#[test]
fn system_track_rating_initial_nonzero_does_not_fire_on_first_tick() {
    let mut files = MemoryFiles::new();
    files.insert(
        "skin.xml",
        &br#"<WinampAbstractionLayer version="0.8"><include file="player.xml"/></WinampAbstractionLayer>"#[..],
    );
    files.insert(
        "player.xml",
        &br#"<container id="main" name="Main" default_visible="1"><layout id="normal" w="100" h="100"/></container>"#[..],
    );
    let clock: Clock = Rc::new(|| 0);
    let mut player = FakePlayer::new(clock.clone());
    player.rating = 4;
    let mut rt = SkinRuntime::new(
        Box::new(files),
        Box::new(PixelHost { pixels: Vec::new() }),
        Box::new(player),
        SkinSetup::default(),
        clock,
    );
    rt.load();
    let sys = attach_system(&mut rt);
    let s = attach_rating_listener(&mut rt, sys);
    rt.draw_main();

    assert_eq!(call(&mut rt, sys, "getcurrenttrackrating", &[]).as_int(), 4);
    assert!(!rt.tick());
    assert_eq!(rt.scripts[s].cells[3].value.as_int(), 0);

    rt.player().set_rating(1);
    assert!(rt.tick());
    assert_eq!(rt.scripts[s].cells[1].value.as_int(), 1);
    assert_eq!(rt.scripts[s].cells[3].value.as_int(), 1);
}
