//! The right click menu in the views: the tools that fit what is selected, as in Blender.

use egui::RichText;
use mapcraft_map::NodeId;

use crate::app::MapCraftApp;
use crate::chrome::TEXT_WEAK;
use crate::icons;
use crate::viewport::Tool;

/// `zone_start` as `Start` and `trigger_push` as `Push`.
fn zone_label(class: &str) -> String {
    let short = ["zone_", "trigger_", "func_"].iter().find_map(|p| class.strip_prefix(p)).or_else(|| class.strip_suffix("_zone")).unwrap_or(class);
    let mut label = short.replace('_', " ");
    if let Some(first) = label.get_mut(..1) {
        first.make_ascii_uppercase();
    }
    label
}

impl MapCraftApp {
    /// Runs a UV command, first picking the selected brushes' faces when none are picked.
    fn uv_action(&mut self, id: &str) {
        if self.session.face_selection.is_empty() && !self.session.selection.is_empty() {
            self.run_action("tool.face");
        }
        self.run_action(id);
    }

    fn uv_menu(&mut self, ui: &mut egui::Ui, index: usize) {
        let can = !self.session.face_selection.is_empty() || !self.session.selected_brushes().is_empty();
        ui.menu_button((icons::slot(Some("unwrap")), "UV"), |ui| {
            for (id, label) in
                [("uv.unwrap", "Unwrap"), ("uv.project_from_view", "Project from View"), ("uv.cube_projection", "Cube Projection"), ("uv.reset", "Reset")]
            {
                let button = icons::action_button(id, label).shortcut_text(icons::chord_text(self.chord(id)));
                if ui.add_enabled(can, button).clicked() {
                    self.uv_action(id);
                }
            }
            ui.separator();
            if ui.add_enabled(can, icons::button(Some("pencil"), "Edit UVs in This View")).clicked() {
                if self.session.face_selection.is_empty() {
                    self.run_action("tool.face");
                }
                if let Some(p) = self.panes.get_mut(index) {
                    p.uv = Some(crate::uv::UvCamera::default());
                }
            }
        });
    }

    fn face_menu(&mut self, ui: &mut egui::Ui, index: usize) {
        ui.label(RichText::new(format!("{} faces", self.session.face_selection.len())).color(TEXT_WEAK));
        self.action_item(ui, "tools.apply_material", "Apply Current Material");
        self.action_item(ui, "tools.clear_material", "Clear Material");
        self.action_item(ui, "tools.reset_painted_faces", "Reset Painted Faces");
        self.action_item(ui, "face.select_loop", "Select Face Loop");
        if ui.add(icons::button(Some("ActionCopy"), "Copy Face").shortcut_text("Ctrl+C")).clicked() {
            self.copy_face();
        }
        if ui.add_enabled(self.picked_face.is_some(), icons::button(Some("clipboard"), "Paste Face").shortcut_text("Ctrl+V")).clicked() {
            self.paste_face();
        }
        self.uv_menu(ui, index);
        ui.separator();
        self.action_item(ui, "tools.sweep", "Sweep Along Path");
        self.action_item(ui, "tools.spin", "Spin");
    }

    fn vertex_menu(&mut self, ui: &mut egui::Ui) {
        ui.menu_button((icons::slot(Some("cursor")), "Select Mode"), |ui| {
            self.action_item(ui, "vertex.mode_vertex", "Vertex");
            self.action_item(ui, "vertex.mode_edge", "Edge");
            self.action_item(ui, "vertex.mode_face", "Face");
        });
        if self.vertex.mode == crate::vertex::HandleKind::Edge {
            self.action_item(ui, "vertex.select_loop", "Select Edge Loop");
        }
        self.action_item(ui, "vertex.merge", "Merge at Center");
        self.action_item(ui, "vertex.merge_by_distance", "Merge by Distance");
        self.action_item(ui, "vertex.bevel", "Bevel Edges");
        let delete = if self.vertex.mode == crate::vertex::HandleKind::Face { "Dissolve Faces" } else { "Delete Vertices" };
        self.action_item(ui, "vertex.delete", delete);
        if !self.session.selected_brush_entities().is_empty() {
            self.action_item(ui, "vertex.origin_to_corners", "Set Origin to Selected Corners");
        }
    }

    /// Makes the selected brushes one entity of `class` with its defaults, or world brushes when `None`.
    pub(crate) fn make_brush_class(&mut self, class: Option<&str>) {
        let keys = class.and_then(|c| self.project.game.class(c)).map(|c| mapcraft_engine::class_defaults(&c)).unwrap_or_default();
        if let Err(e) = self.session.set_brush_class(class, keys) {
            self.status = e.to_string();
        }
        self.mark_changed();
    }

    /// World, then every brush class, those sharing a prefix such as `func_` or `trigger_` in a submenu of their own, as TrenchBroom lists them.
    fn brush_type_menu(&mut self, ui: &mut egui::Ui) {
        let mut groups: std::collections::BTreeMap<String, Vec<(String, Option<egui::Color32>)>> = std::collections::BTreeMap::new();
        for c in self
            .project
            .game
            .class_names()
            .filter_map(|n| self.project.game.class(n))
            .filter(|c| c.kind.is_solid() && !c.name.eq_ignore_ascii_case("worldspawn"))
        {
            let prefix = c.name.split_once('_').map_or(String::new(), |(p, _)| p.to_string());
            let color = c.color().map(|[r, g, b]| egui::Color32::from_rgb(r, g, b));
            groups.entry(prefix).or_default().push((c.name, color));
        }
        let any = !self.session.selected_brushes().is_empty();
        let mut pick = None;
        let item = |ui: &mut egui::Ui, name: &str, color: Option<egui::Color32>, pick: &mut Option<String>| {
            let (icon, tint) = icons::class_icon(true, color);
            if ui.add_enabled(any, egui::Button::new((icons::icon(icon).tint(tint), name))).clicked() {
                *pick = Some(name.to_string());
            }
        };
        let mut world = false;
        ui.menu_button((icons::slot(Some("cube")), "Brush Type"), |ui| {
            world = ui.add_enabled(any, icons::button(Some("globe"), "World")).clicked();
            if !groups.is_empty() {
                ui.separator();
            }
            let (nested, single): (Vec<_>, Vec<_>) = groups.iter().partition(|(prefix, classes)| classes.len() > 1 && !prefix.is_empty());
            for (prefix, classes) in nested {
                let mut title = prefix.clone();
                if let Some(first) = title.get_mut(..1) {
                    first.make_ascii_uppercase();
                }
                ui.menu_button(title, |ui| classes.iter().for_each(|(n, c)| item(ui, n, *c, &mut pick)));
            }
            single.into_iter().flat_map(|(_, classes)| classes).for_each(|(n, c)| item(ui, n, *c, &mut pick));
        });
        if world {
            self.make_brush_class(None);
        } else if let Some(class) = pick {
            self.session.default_solid_entity = class.clone();
            self.make_brush_class(Some(&class));
        }
    }

    /// The SDK's zone classes, each making a zone over `brush`, or over every selected brush when it is one of them.
    pub(crate) fn zone_menu(&mut self, ui: &mut egui::Ui, brush: Option<NodeId>) {
        let Some(brush) = brush.filter(|b| self.session.takes_zone(*b)) else { return };
        let game = &self.project.game;
        let classes: Vec<_> = game
            .class_names()
            .filter(|n| mapcraft_engine::is_trigger(&self.session.triggers, n))
            .filter_map(|n| game.class(n))
            .filter(|c| c.kind.is_solid())
            .collect();
        if classes.is_empty() {
            return;
        }
        let mut pick = None;
        ui.menu_button((icons::slot(Some("flag_checkered")), "Generate Zone"), |ui| {
            for c in &classes {
                let (icon, tint) = icons::class_icon(true, c.color().map(|[r, g, b]| egui::Color32::from_rgb(r, g, b)));
                if ui.button((icons::icon(icon).tint(tint), zone_label(&c.name))).on_hover_text(format!("{} ({})", c.description, c.name)).clicked() {
                    pick = Some(c);
                }
            }
        });
        let Some(class) = pick else { return };
        let selected = &self.session.selection;
        let brushes = if selected.contains(&brush) { selected.iter().copied().filter(|b| self.session.takes_zone(*b)).collect() } else { vec![brush] };
        match self.session.generate_zone(&brushes, &class.name, mapcraft_engine::class_defaults(class), mapcraft_engine::ZONE_HEIGHT) {
            Ok(_) => self.status = format!("{} made: Zone Shape in the inspector sets its height and sides", class.name),
            Err(e) => self.status = e.to_string(),
        }
        self.mark_changed();
    }

    fn selection_menu(&mut self, ui: &mut egui::Ui, index: usize) {
        ui.label(RichText::new(format!("{} selected", self.session.selection.len())).color(TEXT_WEAK));
        self.action_item(ui, "edit.duplicate", "Duplicate");
        self.action_item(ui, "edit.duplicate_linked", "Duplicate Linked");
        self.action_item(ui, "edit.delete", "Delete");
        ui.separator();
        self.action_item(ui, "tools.apply_material", "Apply Current Material");
        self.action_item(ui, "tools.clear_material", "Clear Material");
        ui.separator();
        self.action_item(ui, "tools.hollow", "Hollow");
        self.action_item(ui, "tools.carve", "Subtract (Carve)");
        ui.menu_button((icons::slot(Some("box_wireframe")), "Boolean"), |ui| {
            self.action_item(ui, "tools.boolean_subtract", "Subtract");
            self.action_item(ui, "tools.boolean_add", "Add");
            self.action_item(ui, "tools.boolean_release", "Release from Boolean");
            self.action_item(ui, "tools.boolean_apply", "Apply Boolean");
        });
        self.action_item(ui, "tools.merge", "Merge Brushes");
        self.action_item(ui, "tool.clip", "Clip");
        self.brush_type_menu(ui);
        self.zone_menu(ui, self.menu_brush);
        ui.menu_button((icons::slot(Some("arrow_axes")), "Transform"), |ui| {
            self.action_item(ui, "tools.rotate_cw", "Rotate 90° Clockwise");
            self.action_item(ui, "tools.rotate_ccw", "Rotate 90° Counter-Clockwise");
            self.action_item(ui, "tools.flip_x", "Flip X");
            self.action_item(ui, "tools.flip_y", "Flip Y");
            self.action_item(ui, "tools.flip_z", "Flip Z");
            self.action_item(ui, "tools.snap_to_grid", "Snap to Grid");
            self.action_item(ui, "tools.drop_to_floor", "Drop to Floor");
            ui.separator();
            self.action_item(ui, "tools.place_pivot", "Place Pivot Here");
            self.action_item(ui, "tools.transform", "Transform…");
            self.action_item(ui, "tools.array", "Array…");
            self.action_item(ui, "tools.randomize", "Randomize…");
        });
        self.uv_menu(ui, index);
        ui.menu_button((icons::slot(Some("folder")), "Organize"), |ui| {
            self.action_item(ui, "tools.group", "Group");
            self.action_item(ui, "tools.ungroup", "Ungroup");
            self.action_item(ui, "tools.tie_to_entity", "Tie to Entity");
            self.action_item(ui, "tools.move_to_world", "Move to World");
            self.action_item(ui, "tools.center_origins", "Center Origins");
            self.action_item(ui, "tools.mirror", "Make Mirror Group");
            self.action_item(ui, "tools.zone_from_selection", "Zone from Selection");
        });
        ui.menu_button((icons::slot(Some("itinerary")), "Curves"), |ui| {
            self.action_item(ui, "tools.tube", "Tube Along Path");
            self.action_item(ui, "tools.array_path", "Array Along Path");
            let path = self.free_path();
            for (plugin, c) in self.path_generators() {
                if ui.add_enabled(path.is_some(), icons::button(Some("road"), &c.label)).clicked() {
                    self.convert_path(&plugin, &c);
                }
            }
            self.action_item(ui, "tools.curve_make_real", "Make Curve Real");
        });
        let one_copy =
            self.session.selection.len() == 1 && self.session.selection.iter().all(|id| mapcraft_map::link::copy_of(&self.session.map, *id).is_some());
        if one_copy {
            ui.separator();
            self.action_item(ui, "tools.edit_link_here", "Edit Linked Copy Here");
            self.action_item(ui, "tools.make_link_real", "Make Linked Copy Real");
        }
        ui.separator();
        self.action_item(ui, "view.frame_selection", "Focus Selection");
        self.action_item(ui, "view.hide_selected", "Hide");
        self.action_item(ui, "view.isolate", "Isolate");
        self.action_item(ui, "view.lock_selected", "Lock");
    }

    fn empty_menu(&mut self, ui: &mut egui::Ui) {
        ui.menu_button((icons::slot(Some("plus")), "Add"), |ui| {
            let pick = self.shape_menu(ui);
            ui.separator();
            self.action_item(ui, "tool.entity", "Entity");
            self.action_item(ui, "tool.path", "Path");
            if let Some((shape, generator)) = pick {
                self.pick_block_shape(shape, generator);
            }
        });
        self.zone_menu(ui, self.menu_brush);
        ui.separator();
        self.action_item(ui, "edit.select_all", "Select All");
        self.action_item(ui, "view.show_all", "Show All");
        self.action_item(ui, "view.unlock_all", "Unlock All");
        ui.separator();
        self.action_item(ui, "view.frame_all", "Frame All");
        self.action_item(ui, "view.origin", "Go to Origin");
    }

    /// The right click menu for view `index`.
    pub(crate) fn viewport_menu(&mut self, ui: &mut egui::Ui, index: usize) {
        ui.set_min_width(220.0);
        if self.tool == Tool::Face && !self.session.face_selection.is_empty() {
            self.face_menu(ui, index);
            return;
        }
        if self.tool == Tool::Vertex {
            self.vertex_menu(ui);
            ui.separator();
        }
        if self.session.selection.is_empty() {
            self.empty_menu(ui);
        } else {
            self.selection_menu(ui, index);
        }
    }
}
