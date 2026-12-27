//! What the Edit, Tools and View menus hold and in what order, and how a row of any menu draws.

use mapcraft_engine::SelectMode;
use mapcraft_render::RenderMode;

use crate::app::MapCraftApp;
use crate::grab::Pivot;
use crate::icons;
use crate::vertex::HandleKind;

/// One row of a menu.
pub(crate) enum Row {
    /// An action or engine command under its own label.
    Item(&'static str),
    /// An action under a label that fits the menu, such as one ending in an ellipsis.
    Named(&'static str, &'static str),
    Separator,
    /// A submenu: title, icon and rows.
    Sub(&'static str, &'static str, &'static [Row]),
}

use Row::{Item, Named, Separator, Sub};

const EDIT: &[Row] = &[
    Item("edit.undo"),
    Item("edit.redo"),
    Item("edit.undo_selection"),
    Item("edit.redo_selection"),
    Separator,
    Item("edit.cut"),
    Item("edit.copy"),
    Item("edit.paste"),
    Item("edit.paste_in_place"),
    Item("view.paste_at_pointer"),
    Separator,
    Item("edit.duplicate"),
    Item("edit.duplicate_linked"),
    Item("edit.delete"),
    Separator,
    Item("edit.select_all"),
    Item("edit.select_none"),
    Item("face.select_loop"),
    Sub("Select by Material", "swatches", &[Item("edit.select_faces_by_material"), Item("edit.select_brushes_by_material")]),
    Sub("Selection Mode", "cursor", &[Item("edit.select_groups"), Item("edit.select_objects"), Item("edit.select_solids")]),
    Separator,
    Named("edit.search", "Search Commands…"),
    Named("edit.preferences", "Preferences…"),
    Item("edit.open_data_folder"),
];

const TOOLS: &[Row] = &[
    Item("tools.check_problems"),
    Separator,
    Sub(
        "Transform",
        "arrow_axes",
        &[
            Item("transform.grab"),
            Item("transform.rotate"),
            Item("transform.scale"),
            Item("transform.duplicate"),
            Separator,
            Named("tools.transform", "Transform…"),
            Item("tools.move_to_pointer"),
            Named("tools.array", "Array…"),
            Named("tools.randomize", "Randomize Transform…"),
            Separator,
            Item("tools.rotate_cw"),
            Item("tools.rotate_ccw"),
            Item("tools.flip_x"),
            Item("tools.flip_y"),
            Item("tools.flip_z"),
            Separator,
            Item("tools.snap_to_grid"),
            Item("tools.snap_vertices_to_integers"),
            Item("tools.drop_to_floor"),
        ],
    ),
    Sub(
        "Brush",
        "cube",
        &[
            Item("tools.carve"),
            Item("tools.hollow"),
            Item("tools.merge"),
            Item("face.merge"),
            Item("tools.fix_z_fighting"),
            Item("tools.collision_to_brushes"),
            Separator,
            Item("tools.toggle_extrude_top_level"),
        ],
    ),
    Sub("Boolean", "box_wireframe", &[Item("tools.boolean_subtract"), Item("tools.boolean_add"), Item("tools.boolean_release"), Item("tools.boolean_apply")]),
    Sub("Curves", "itinerary", &[Item("tools.sweep"), Item("tools.spin"), Item("tools.tube"), Item("tools.array_path"), Item("tools.curve_make_real")]),
    Separator,
    Sub(
        "Organize",
        "folder",
        &[
            Item("tools.group"),
            Item("tools.ungroup"),
            Separator,
            Item("tools.tie_to_entity"),
            Item("tools.move_to_world"),
            Item("tools.center_origins"),
            Item("tools.zone_from_selection"),
            Separator,
            Item("tools.mirror"),
            Item("tools.mirror_make_real"),
            Separator,
            Item("tools.edit_link_here"),
            Item("tools.make_link_real"),
        ],
    ),
    Sub(
        "Prefab",
        "PackedScene",
        &[Named("prefab.save", "Save Selection as Prefab…"), Named("prefab.insert", "Insert Prefab…"), Item("prefab.make_local"), Item("prefab.reload")],
    ),
    Separator,
    Sub(
        "Material",
        "swatches",
        &[
            Item("tools.apply_material"),
            Item("tools.clear_material"),
            Named("tools.replace_materials", "Replace Materials…"),
            Item("tools.reset_painted_faces"),
            Item("tools.place_decal"),
            Separator,
            Item("tools.toggle_texture_lock"),
        ],
    ),
    Sub("UV", "unwrap", &[Item("uv.unwrap"), Item("uv.project_from_view"), Item("uv.cube_projection"), Item("uv.reset")]),
    Sub(
        "Displacement",
        "mountains",
        &[Item("disp.blend_use_current"), Item("disp.blend_remove"), Item("disp.blend_fill"), Item("disp.blend_invert"), Item("disp.blend_clear")],
    ),
    Sub("Shader", "wave", &[Item("shader.add"), Sub("Library", "layers", SHADER_LIBRARY), Item("shader.remove"), Separator, Item("shader.select_same")]),
];

/// The shaders MapCraft ships, also under Shader library in the inspector.
pub(crate) const SHADER_LIBRARY: &[Row] = &[
    Item("shader.water"),
    Item("shader.lava"),
    Item("shader.flowing_texture"),
    Separator,
    Item("shader.frosted_glass"),
    Item("shader.crystal"),
    Separator,
    Item("shader.portal"),
    Item("shader.force_field"),
    Item("shader.hologram"),
    Item("shader.heat_haze"),
    Separator,
    Item("shader.grid"),
    Item("shader.arrows"),
];

const VIEW: &[Row] = &[
    Sub(
        "Render Mode",
        "aperture",
        &[Item("view.render_textured"), Item("view.render_flat"), Item("view.render_wireframe"), Item("view.render_lit"), Separator, Item("view.render_cycle")],
    ),
    Sub(
        "Show",
        "eye",
        &[
            Named("view.sky", "Sky"),
            Named("view.nodraw", "Nodraw"),
            Named("view.triggers_in_lit", "Triggers in Lit"),
            Named("view.grid_3d", "Grid in 3D"),
            Named("view.show_fps", "FPS"),
            Separator,
            Item("view.heights_2d"),
            Item("view.colorize"),
            Item("view.slope"),
        ],
    ),
    Separator,
    Item("view.frame_all"),
    Item("view.frame_selection"),
    Item("view.origin"),
    Separator,
    Sub("Layout", "windows", &[Item("view.maximize"), Item("view.single"), Item("view.two"), Separator, Item("view.link_zoom")]),
    Sub(
        "Panels",
        "sliders",
        &[
            Named("panel.scene", "Scene"),
            Named("panel.tags", "Tags"),
            Named("panel.maps", "Maps"),
            Named("panel.materials", "Materials"),
            Named("panel.entities", "Entities"),
            Named("panel.models", "Models"),
            Named("panel.shaders", "Shaders"),
            Named("panel.history", "History"),
            Named("panel.output", "Output"),
            Named("panel.logic", "Logic Graph"),
        ],
    ),
    Separator,
    Item("view.hide_selected"),
    Item("view.isolate"),
    Item("view.show_all"),
    Item("view.lock_selected"),
    Item("view.unlock_all"),
    Separator,
    Sub(
        "Snapping",
        "magnet",
        &[
            Item("view.snap_grid"),
            Item("view.snap_vertices"),
            Item("view.snap_surfaces"),
            Item("view.align_to_surface"),
            Separator,
            Item("view.grid_smaller"),
            Item("view.grid_larger"),
        ],
    ),
    Sub(
        "Pivot",
        "pivot",
        &[Item("view.pivot_center"), Item("view.pivot_origin"), Item("view.pivot_placed"), Item("tools.place_pivot"), Separator, Item("view.local_axes")],
    ),
    Separator,
    Item("view.find_entities"),
    Item("panel.scene_search"),
];

/// The menu bar's menus that are laid out here, by title.
pub(crate) const MENUS: &[(&str, &[Row])] = &[("Edit", EDIT), ("Tools", TOOLS), ("View", VIEW)];

/// An action's own label: the last part of an engine command's menu path, else the editor action's label.
fn label(id: &str) -> &'static str {
    match mapcraft_engine::find(id) {
        Some(c) => c.menu.rsplit('/').next().unwrap_or(c.label),
        None => crate::shortcuts::UI_ACTIONS.iter().find(|a| a.0 == id).map_or("", |a| a.1),
    }
}

impl MapCraftApp {
    /// Whether an action can run now; engine commands answer for themselves.
    pub(crate) fn action_enabled(&self, id: &str) -> bool {
        if let Some(c) = mapcraft_engine::find(id) {
            return (c.enabled)(&self.session);
        }
        let running = self.compile.is_some();
        match id {
            "tools.transform" | "tools.move_to_pointer" | "tools.array" | "tools.randomize" | "prefab.save" | "prefab.make_local" => {
                !self.session.selection.is_empty()
            }
            "edit.cut" | "edit.copy" => !self.session.selection.is_empty() || self.tool == crate::viewport::Tool::Face,
            "transform.grab" | "transform.rotate" | "transform.scale" | "transform.duplicate" => !self.session.selection.is_empty(),
            "tools.reset_painted_faces" => !self.painted_by_hand().is_empty(),
            "file.revert" => self.session.path.is_some(),
            "file.refresh_port" => self.project.plugins.iter().flat_map(|p| &p.manifest.importers).any(|i| self.ports(i)),
            "run.bake_lighting" => !self.baking(),
            "run.again" => !running && self.project.sdk.as_ref().is_some_and(|s| !s.manifest.compile.is_empty()),
            "run.cancel" => running || self.baking(),
            "run.point_next" | "run.point_prev" | "run.unload_pointfile" => self.pointfile.is_some(),
            _ => true,
        }
    }

    /// Whether a toggle, or one choice of several, is on; `None` for an action that is neither.
    pub(crate) fn action_checked(&self, id: &str) -> Option<bool> {
        let view = &self.prefs.get().view;
        let (render, select) = (self.render_mode, self.session.select_mode);
        Some(match id {
            "view.render_textured" => render == RenderMode::Textured,
            "view.render_flat" => render == RenderMode::Flat,
            "view.render_wireframe" => render == RenderMode::Wireframe,
            "view.render_lit" => render == RenderMode::Lit,
            "view.sky" => view.sky,
            "view.nodraw" => view.nodraw,
            "view.triggers_in_lit" => view.triggers_in_lit,
            "view.grid_3d" => view.grid_3d,
            "view.show_fps" => view.show_fps,
            "view.heights_2d" => view.heights_2d,
            "view.colorize" => view.colorize,
            "view.slope" => view.slope_colors,
            "view.link_zoom" => view.link_zoom,
            "view.single" => view.single_view,
            "view.two" => view.two_view && !view.single_view,
            "view.snap_grid" => view.snap_grid,
            "view.snap_vertices" => view.snap_vertices,
            "view.snap_surfaces" => view.snap_surfaces,
            "view.align_to_surface" => view.align_to_surface,
            "view.pivot_center" => view.pivot == Pivot::Center,
            "view.pivot_origin" => view.pivot == Pivot::Origin,
            "view.pivot_placed" => view.pivot == Pivot::Placed,
            "view.local_axes" => view.local_axes,
            "view.paste_at_pointer" => view.paste_at_pointer,
            "run.auto_bake" => view.auto_bake,
            "edit.select_groups" => select == SelectMode::Groups,
            "edit.select_objects" => select == SelectMode::Objects,
            "edit.select_solids" => select == SelectMode::Solids,
            "vertex.mode_vertex" => self.vertex.mode == HandleKind::Vertex,
            "vertex.mode_edge" => self.vertex.mode == HandleKind::Edge,
            "vertex.mode_face" => self.vertex.mode == HandleKind::Face,
            "inspector.smart_edit" => self.smart_edit,
            "inspector.changed_only" => self.inspector_changed,
            "tools.toggle_texture_lock" => self.session.texture_lock,
            "tools.toggle_extrude_top_level" => self.session.extrude_top_level,
            _ => return None,
        })
    }

    /// A menu row for an action: greyed out when it cannot run, and marked when it is a toggle that is on.
    pub(crate) fn action_item(&mut self, ui: &mut egui::Ui, id: &str, label: &str) {
        let (enabled, chord) = (self.action_enabled(id), self.chord(id));
        let clicked = match self.action_checked(id) {
            Some(on) => ui.add_enabled(enabled, icons::check_item(on, icons::action_icon(id), label).shortcut_text(chord)).clicked(),
            None => ui.add_enabled(enabled, icons::action_button(id, label).shortcut_text(icons::chord_text(chord))).clicked(),
        };
        if clicked {
            self.run_action(id);
        }
    }

    pub(crate) fn menu_rows(&mut self, ui: &mut egui::Ui, rows: &[Row]) {
        for row in rows {
            match row {
                Item("view.maximize") => {
                    let single = self.prefs.get().view.single_view;
                    self.action_item(ui, "view.maximize", if single { "Next View" } else { "Maximize View Under Pointer" });
                }
                Item(id) => self.action_item(ui, id, label(id)),
                Named(id, label) => self.action_item(ui, id, label),
                Separator => {
                    ui.separator();
                }
                Sub(title, icon, rows) => {
                    ui.menu_button((icons::slot(Some(*icon)), *title), |ui| self.menu_rows(ui, rows));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every action under `rows` with the menu path that leads to it.
    fn walk(rows: &'static [Row], path: String, out: &mut Vec<(&'static str, String)>) {
        for row in rows {
            match row {
                Item(id) | Named(id, _) => out.push((id, path.clone())),
                Separator => {}
                Sub(title, _, rows) => walk(rows, format!("{path}/{title}"), out),
            }
        }
    }

    fn placed() -> Vec<(&'static str, String)> {
        let mut out = Vec::new();
        for (top, rows) in MENUS {
            walk(rows, top.to_string(), &mut out);
        }
        out
    }

    #[test]
    fn every_engine_command_sits_where_its_menu_path_says() {
        let placed = placed();
        for c in mapcraft_engine::commands() {
            let at: Vec<&String> = placed.iter().filter(|(id, _)| *id == c.id).map(|(_, path)| path).collect();
            let parent = c.menu.rsplit_once('/').map_or("", |(parent, _)| parent);
            assert_eq!(at, [parent], "{} is in the menus at {at:?} but its menu path is {}", c.id, c.menu);
        }
    }

    #[test]
    fn every_row_is_a_known_action_with_an_icon_and_a_label() {
        let placed = placed();
        for (id, path) in &placed {
            assert!(crate::shortcuts::actions().any(|(a, _)| a == *id), "{id} in {path} is not an action");
            assert!(icons::action_icon(id).is_some(), "{id} in {path} has no icon");
            assert!(!label(id).is_empty(), "{id} in {path} has no label");
            assert_eq!(placed.iter().filter(|(other, _)| other == id).count(), 1, "{id} is in the menus more than once");
        }
    }

    #[test]
    fn every_library_shader_draws_in_the_3d_views() {
        let mut session = mapcraft_engine::Session::default();
        let brush = session.create_brush(mapcraft_geom::Aabb::new(mapcraft_geom::DVec3::ZERO, mapcraft_geom::DVec3::splat(64.0))).unwrap();
        session.selection = [brush].into();
        for row in SHADER_LIBRARY {
            let Item(id) = row else { continue };
            mapcraft_engine::execute(&mut session, id).unwrap();
            let node = session.map.get(brush).unwrap();
            assert_eq!(mapcraft_render::shader_preview_error(node.shader.as_deref().unwrap(), &node.shader_params), None, "{id}");
        }
    }

    #[test]
    fn no_menu_is_longer_than_a_screen() {
        fn check(title: &str, rows: &[Row]) {
            let items = rows.iter().filter(|r| !matches!(r, Separator)).count();
            assert!(items <= 20, "{title} has {items} rows");
            for row in rows {
                if let Sub(title, _, rows) = row {
                    check(title, rows);
                }
            }
        }
        for (top, rows) in MENUS {
            check(top, rows);
        }
    }
}
