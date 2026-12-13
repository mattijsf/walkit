// SPDX-License-Identifier: GPL-3.0-or-later

//! Read/write inspection of a loaded skin's live containers, GUI tree, bitmaps, and MAKI scripts.
//! Used by tooling such as `walkit-studio` to inspect, highlight, debug, and tweak loaded skins.

use std::rc::Rc;

use crate::draw::{BitmapDef, Rect};
use crate::gui::ObjId;
use crate::host::WindowId;
use crate::maki::{Handle, Program, Value};

use super::SkinRuntime;

/// Summary of one `<container>` in the loaded skin.
#[derive(Debug, Clone)]
pub struct InspectContainer {
    /// Container XML id.
    pub id: String,
    /// Human-readable container name.
    pub name: String,
    /// All layout ids declared inside this container.
    pub layouts: Vec<String>,
    /// Currently selected layout id, if any.
    pub active_layout: Option<String>,
    /// Whether the container is currently open/visible.
    pub visible: bool,
}

/// One node of a window's live GUI object tree.
#[derive(Debug, Clone)]
pub struct InspectNode {
    /// Arena index of the object.
    pub obj_id: ObjId,
    /// XML `id` attribute (lowercase).
    pub id: String,
    /// XML tag name (`button`, `slider`, `layer`, `group`, etc.).
    pub tag: String,
    /// MAKI runtime class name (`Button`, `Slider`, `Group`, `Layout`, etc.).
    pub class_name: String,
    /// Resolved rectangle in window-local layout pixels.
    pub rect: Rect,
    /// Whether the object is visible.
    pub visible: bool,
    /// Active alpha (0..255).
    pub alpha: i32,
    /// Whether pointer events pass through (`ghost="1"`).
    pub ghost: bool,
    /// All XML attributes currently set on this object.
    pub attrs: Vec<(String, String)>,
    /// Child nodes, for groups and layouts.
    pub children: Vec<InspectNode>,
}

/// One event binding inside a loaded MAKI script.
#[derive(Debug, Clone)]
pub struct InspectBinding {
    /// Index of the bound variable in the script.
    pub var_index: usize,
    /// Arena index of the bound GUI object, if the variable currently holds a `Handle::Gui`.
    pub bound_obj_id: Option<ObjId>,
    /// XML id of the bound GUI object, if known.
    pub bound_obj_xml_id: Option<String>,
    /// Class name of the bound event method.
    pub class_name: String,
    /// Lowercase event name (`onleftclick`, `onplay`, etc.).
    pub event_name: String,
    /// Starting instruction index in `program.code`.
    pub code_index: usize,
}

/// Snapshot of one global variable inside a loaded MAKI script.
#[derive(Debug, Clone)]
pub struct InspectVar {
    /// Variable index in the script's cell table.
    pub index: usize,
    /// Human-readable type or class name.
    pub type_name: String,
    /// Formatted current value.
    pub value: String,
    /// If the value points to a live GUI object, its arena index.
    pub gui_obj: Option<ObjId>,
}

/// Summary of one loaded MAKI script instance.
#[derive(Debug, Clone)]
pub struct InspectScript {
    /// Index in `SkinRuntime::scripts`.
    pub script_index: usize,
    /// Script file path / id.
    pub id: String,
    /// Group or layout owning this `<script>`.
    pub group_obj_id: Option<ObjId>,
    /// XML id of the owning group/layout.
    pub group_xml_id: Option<String>,
    /// Whether the script has been disabled due to repeated failures.
    pub disabled: bool,
    /// Event bindings declared by the script.
    pub bindings: Vec<InspectBinding>,
    /// Global variables and their live values.
    pub globals: Vec<InspectVar>,
    /// Parsed MAKI program (for bytecode disassembly).
    pub program: Rc<Program>,
}

impl SkinRuntime {
    /// Lists every `<container>` in the loaded skin and its layouts.
    pub fn inspect_containers(&self) -> Vec<InspectContainer> {
        let main_c = self.main_container();
        self.containers
            .iter()
            .enumerate()
            .filter(|(_, c)| !c.closed)
            .map(|(idx, c)| {
                let layouts = c
                    .layouts
                    .iter()
                    .filter_map(|&l| self.objects.get(l).map(|o| o.base.id.clone()))
                    .collect();
                let active_layout = c
                    .current
                    .and_then(|l| self.objects.get(l))
                    .map(|o| o.base.id.clone());
                let is_open = Some(idx) == main_c || self.opened.contains(&idx);
                InspectContainer {
                    id: c.id.clone(),
                    name: c.name.clone(),
                    layouts,
                    active_layout,
                    visible: is_open,
                }
            })
            .collect()
    }

    /// Returns the full live GUI object tree for `id`, with resolved window-local rectangles.
    pub fn inspect_window_tree(&mut self, id: WindowId) -> Option<InspectNode> {
        let layout_id = self
            .layouts_by_id
            .get(id.0.saturating_sub(1) as usize)
            .copied()?;
        self.ensure_layout();
        Some(self.build_inspect_node(layout_id, true))
    }

    /// Returns a snapshot of a single GUI object (without children).
    pub fn inspect_object(&self, obj_id: ObjId) -> Option<InspectNode> {
        self.objects.get(obj_id)?;
        Some(self.build_inspect_node(obj_id, false))
    }

    /// Finds the deepest visible GUI object covering window-local point `(x, y)` inside `id`.
    pub fn inspect_hit(&mut self, id: WindowId, x: i32, y: i32) -> Option<ObjId> {
        let layout_id = self
            .layouts_by_id
            .get(id.0.saturating_sub(1) as usize)
            .copied()?;
        self.ensure_layout();
        self.hit_inspect_node(layout_id, x, y)
    }

    /// Updates an XML parameter on `obj_id` live (for interactive tweaking in the inspector).
    pub fn inspect_set_param(&mut self, obj_id: ObjId, key: &str, value: &str) -> bool {
        if obj_id >= self.objects.len() {
            return false;
        }
        self.set_xml_param(obj_id, key, value);
        self.invalidate();
        true
    }

    /// Snapshots every loaded MAKI script, its live event bindings, and its global variables.
    pub fn inspect_scripts(&self) -> Vec<InspectScript> {
        self.scripts
            .iter()
            .enumerate()
            .map(|(idx, s)| {
                let sys = self.systems.get(idx);
                let group_obj_id = sys.and_then(|so| so.group);
                let group_xml_id = group_obj_id
                    .and_then(|gid| self.objects.get(gid))
                    .map(|o| o.base.id.clone());

                let bindings = s
                    .program
                    .bindings
                    .iter()
                    .map(|b| {
                        let bound_obj_id = s.cells.get(b.variable).and_then(|c| match &c.value {
                            Value::Obj(Handle::Gui(oid)) => Some(*oid),
                            _ => None,
                        });
                        let bound_obj_xml_id = bound_obj_id
                            .and_then(|oid| self.objects.get(oid))
                            .map(|o| o.base.id.clone());
                        let (class_name, event_name) = s.program.methods.get(b.method).map_or_else(
                            || ("?".into(), "?".into()),
                            |mr| (s.program.class_name(mr.class_index), mr.name.clone()),
                        );
                        InspectBinding {
                            var_index: b.variable,
                            bound_obj_id,
                            bound_obj_xml_id,
                            class_name,
                            event_name,
                            code_index: b.code_index,
                        }
                    })
                    .collect();

                let globals = s
                    .program
                    .variables
                    .iter()
                    .enumerate()
                    .filter(|(_, decl)| decl.global)
                    .map(|(vi, decl)| {
                        let type_name = decl
                            .guid
                            .as_deref()
                            .and_then(crate::maki::stdapi::class)
                            .map_or_else(|| format!("{:?}", decl.kind), |c| c.name.to_string());
                        let val = s.cells.get(vi).map(|c| &c.value);
                        let (formatted, gui_obj) = match val {
                            Some(Value::Obj(Handle::Gui(oid))) => {
                                let label = self.objects.get(*oid).map_or_else(
                                    || format!("Gui#{oid}"),
                                    |o| format!("{}#\"{}\"", o.class_name(), o.base.id),
                                );
                                (label, Some(*oid))
                            }
                            Some(Value::Obj(Handle::Container(cid))) => {
                                let label = self.containers.get(*cid).map_or_else(
                                    || format!("Container#{cid}"),
                                    |c| format!("Container(\"{}\")", c.id),
                                );
                                (label, None)
                            }
                            Some(Value::Obj(Handle::System(_))) => ("System".into(), None),
                            Some(Value::Obj(Handle::Made(mid))) => (format!("Made#{mid}"), None),
                            Some(Value::Int(v)) => (v.to_string(), None),
                            Some(Value::Num(v)) => (format!("{v:.3}"), None),
                            Some(Value::Bool(v)) => (v.to_string(), None),
                            Some(Value::Str(st)) => (format!("\"{st}\""), None),
                            Some(Value::Null) | None => ("null".into(), None),
                        };
                        InspectVar {
                            index: vi,
                            type_name,
                            value: formatted,
                            gui_obj,
                        }
                    })
                    .collect();

                InspectScript {
                    script_index: idx,
                    id: s.program.id.clone(),
                    group_obj_id,
                    group_xml_id,
                    disabled: s.disabled,
                    bindings,
                    globals,
                    program: Rc::clone(&s.program),
                }
            })
            .collect()
    }

    /// Lists all `<bitmap>` definitions registered in the loaded skin, sorted by id.
    pub fn inspect_bitmaps(&self) -> Vec<BitmapDef> {
        let mut out: Vec<BitmapDef> = self.bitmaps.values().cloned().collect();
        out.sort_by(|a, b| a.id.cmp(&b.id));
        out
    }

    /// Returns the draw command list for a specific window.
    pub fn inspect_window_draw(&mut self, id: WindowId) -> Vec<crate::draw::DrawCmd> {
        let Some(&layout_id) = self.layouts_by_id.get((id.0 as usize).wrapping_sub(1)) else {
            return Vec::new();
        };
        self.draw_layout(layout_id)
    }

    /// Returns the draw command list for a window alongside the `ObjId` that emitted each command.
    pub fn inspect_window_draw_owned(
        &mut self,
        id: WindowId,
    ) -> (Vec<crate::draw::DrawCmd>, Vec<Option<ObjId>>) {
        let Some(&layout_id) = self.layouts_by_id.get((id.0 as usize).wrapping_sub(1)) else {
            return (Vec::new(), Vec::new());
        };
        let drawn = self.draw_layout_owned(layout_id);
        (
            std::rc::Rc::unwrap_or_clone(drawn.cmds),
            std::rc::Rc::unwrap_or_clone(drawn.owners),
        )
    }

    fn build_inspect_node(&self, obj_id: ObjId, recurse: bool) -> InspectNode {
        let obj = &self.objects[obj_id];
        let children = if recurse {
            obj.group
                .as_ref()
                .map(|g| {
                    g.children
                        .iter()
                        .map(|&cid| self.build_inspect_node(cid, true))
                        .collect()
                })
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        InspectNode {
            obj_id,
            id: obj.base.id.clone(),
            tag: obj.base.tag.clone(),
            class_name: obj.class_name().to_string(),
            rect: obj.base.rect,
            visible: obj.base.visible,
            alpha: obj.base.active_alpha,
            ghost: obj.base.ghost,
            attrs: obj.base.attrs.clone(),
            children,
        }
    }

    fn hit_inspect_node(&self, obj_id: ObjId, x: i32, y: i32) -> Option<ObjId> {
        let obj = self.objects.get(obj_id)?;
        if !obj.base.visible || !obj.base.rect.contains(x, y) {
            return None;
        }
        if let Some(group) = &obj.group {
            for &cid in group.children.iter().rev() {
                if let Some(hit) = self.hit_inspect_node(cid, x, y) {
                    return Some(hit);
                }
            }
        }
        Some(obj_id)
    }
}
