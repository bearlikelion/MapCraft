use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use egui::{Align, Layout, RichText};
use mapcraft_geom::{DMat4, DQuat, DVec3};
use mapcraft_map::NodeId;

use crate::app::MapCraftApp;
use crate::chrome::{ACCENT_DIM, TEXT_WEAK};
use crate::icons;
use crate::inspect;
use crate::project::Material;
use crate::shortcuts::Preset;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum TransformMode {
    #[default]
    Move,
    Rotate,
    Scale,
}

#[derive(Default)]
pub(crate) struct TransformDialog {
    pub open: bool,
    mode: TransformMode,
    values: [f64; 3],
}

/// Copies of the selection, each one step on: an offset, then a turn about a pivot.
pub(crate) struct ArrayDialog {
    pub open: bool,
    copies: usize,
    offset: [f64; 3],
    rotation: [f64; 3],
    pivot: [f64; 3],
    live: bool,
}

impl Default for ArrayDialog {
    fn default() -> Self {
        Self { open: false, copies: 4, offset: [128.0, 0.0, 0.0], rotation: [0.0; 3], pivot: [0.0; 3], live: false }
    }
}

impl ArrayDialog {
    /// How many copies the open window would make, and the step from each to the next.
    pub fn steps(&self) -> Option<(usize, DMat4)> {
        let [offset, turn, pivot] = [self.offset, self.rotation, self.pivot].map(DVec3::from_array);
        self.open.then(|| (self.copies, mapcraft_map::curve::step(offset, turn, pivot)))
    }

    /// The axis the copies run along and which way, unless they run at an angle.
    fn heading(&self) -> Option<(usize, f64)> {
        let axis = self.offset.iter().position(|v| *v != 0.0)?;
        (self.offset.iter().filter(|v| **v != 0.0).count() == 1).then(|| (axis, self.offset[axis].signum()))
    }

    /// The space between copies of something `size` big.
    fn gap(&self, size: DVec3) -> Option<f64> {
        self.heading().map(|(axis, _)| self.offset[axis].abs() - size[axis])
    }

    /// Lines the copies up along `axis`, `gap` apart.
    fn aim(&mut self, (axis, way): (usize, f64), gap: f64, size: DVec3) {
        self.offset = [0.0; 3];
        // Copies on top of each other would lose the direction, so they stay a unit apart at least.
        self.offset[axis] = way * (size[axis] + gap).max(1.0);
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum MaterialSort {
    #[default]
    Name,
    Usage,
}

fn labeled(ui: &mut egui::Ui, label: &str, fields: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(egui::vec2(64.0, inspect::ROW_H), Layout::left_to_right(Align::Center), |ui| {
            ui.set_min_width(64.0);
            ui.label(label);
        });
        ui.vertical(|ui| {
            ui.set_width(ui.available_width());
            fields(ui);
        });
    });
}

/// One of the Replace Materials window's two browsers.
#[derive(Default)]
struct ReplaceSide {
    name: String,
    search: String,
    /// Lists only the materials in use.
    used: bool,
    sort: MaterialSort,
    /// The grid scrolls to `name` when next drawn.
    reveal: bool,
}

pub(crate) struct ReplaceDialog {
    pub open: bool,
    find: ReplaceSide,
    replace: ReplaceSide,
    partial: bool,
    selected_only: bool,
}

impl Default for ReplaceDialog {
    fn default() -> Self {
        let find = ReplaceSide { used: true, ..Default::default() };
        Self { open: false, find, replace: ReplaceSide::default(), partial: false, selected_only: false }
    }
}

/// The F3 popup that runs any action by name.
pub(crate) struct CommandSearch {
    query: String,
    cursor: usize,
    /// Set the frame it opens, so the click that opened it does not close it.
    fresh: bool,
}

impl Default for CommandSearch {
    fn default() -> Self {
        Self { query: String::new(), cursor: 0, fresh: true }
    }
}

/// Lower is better: label prefix, inside the label, inside the menu path, then the query's letters in order; `None` for no match.
fn search_rank(query: &str, label: &str, path: &str) -> Option<u8> {
    let (q, l) = (query.trim().to_lowercase(), label.to_lowercase());
    let mut letters = l.chars();
    Some(if l.starts_with(&q) {
        0
    } else if l.contains(&q) {
        1
    } else if path.to_lowercase().contains(&q) {
        2
    } else if q.chars().filter(|c| !c.is_whitespace()).all(|c| letters.any(|x| x == c)) {
        3
    } else {
        return None;
    })
}

/// The build's version: the `MAPCRAFT_VERSION` a release sets, else `git describe`, else the crate's.
fn build_version() -> &'static str {
    pick_version(option_env!("MAPCRAFT_VERSION"), option_env!("MAPCRAFT_GIT_VERSION"), env!("CARGO_PKG_VERSION"))
}

fn pick_version<'a>(release: Option<&'a str>, git: Option<&'a str>, fallback: &'a str) -> &'a str {
    [release, git].into_iter().flatten().map(|v| v.strip_prefix('v').unwrap_or(v)).find(|v| !v.is_empty()).unwrap_or(fallback)
}

#[derive(Default)]
pub(crate) struct RandomizeDialog {
    pub open: bool,
    ranges: mapcraft_engine::Randomize,
    /// What the dialog last applied and to which selection; changing a range redoes that step.
    applied: Option<(mapcraft_engine::Randomize, BTreeSet<NodeId>)>,
}

#[derive(Default)]
pub(crate) struct Dialogs {
    pub preferences: bool,
    pub shortcuts: bool,
    pub about: bool,
    pub shortcut_filter: String,
    /// A registry URL or path being typed in Preferences.
    pub new_registry: String,
    /// A texture folder being typed in SDK Settings.
    pub new_texture_dir: String,
    pub transform: TransformDialog,
    pub array: ArrayDialog,
    pub replace: ReplaceDialog,
    /// Autosaves left behind by a session that did not close cleanly.
    pub recovery: Vec<PathBuf>,
    /// This editor's running marker, locked while it stays open.
    pub running: Option<std::fs::File>,
    pub switch_sdk: bool,
    pub search: Option<CommandSearch>,
    /// Actions run from the search, newest first, listed first.
    pub recent_commands: Vec<String>,
    pub randomize: RandomizeDialog,
    /// Asking before File > Revert throws away unsaved changes.
    pub revert: bool,
}

/// Prefix of each editor's `running-<pid>` marker, locked while it runs; finding one unlocked means that session did not close cleanly.
const RUNNING: &str = "running";

/// The process an autosave named by `autosave_name` belongs to.
pub(crate) fn autosave_owner(name: &str) -> Option<&str> {
    name.strip_suffix(".autosave.mcmap")?.rsplit_once('-').map(|(_, pid)| pid)
}

/// Autosaves to offer back when an earlier session crashed, leaving out those of editors still running, and this session's marker to keep open.
pub(crate) fn start_session(data: &Path) -> (Vec<PathBuf>, Option<std::fs::File>) {
    let mut live = BTreeSet::new();
    let mut crashed = false;
    for entry in std::fs::read_dir(data).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let Some(pid) = name.strip_prefix(RUNNING) else { continue };
        let held = std::fs::File::open(entry.path()).is_ok_and(|f| matches!(f.try_lock(), Err(std::fs::TryLockError::WouldBlock)));
        if held {
            live.insert(pid.trim_start_matches('-').to_string());
        } else {
            crashed = true;
            let _ = std::fs::remove_file(entry.path());
        }
    }
    let marker = data.join(format!("{RUNNING}-{}", std::process::id()));
    // Windows only locks handles opened for reading or writing, so an append-only handle never holds the lock.
    let running = match std::fs::create_dir_all(data).and_then(|()| std::fs::File::options().read(true).write(true).create(true).truncate(false).open(&marker))
    {
        Ok(f) => {
            if let Err(e) = f.try_lock() {
                log::warn!("{}: {e}", marker.display());
            }
            Some(f)
        }
        Err(e) => {
            log::warn!("{}: {e}", marker.display());
            None
        }
    };
    if !crashed {
        return (Vec::new(), running);
    }
    let mut found: Vec<(std::time::SystemTime, PathBuf)> = std::fs::read_dir(data.join("autosave"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == mapcraft_format::EXTENSION))
        .filter(|p| !p.file_name().and_then(|n| n.to_str()).and_then(autosave_owner).is_some_and(|pid| live.contains(pid)))
        .filter_map(|p| Some((p.metadata().ok()?.modified().ok()?, p)))
        .collect();
    found.sort_by_key(|f| std::cmp::Reverse(f.0));
    (found.into_iter().map(|(_, p)| p).collect(), running)
}

pub(crate) fn end_session(data: &Path) {
    let _ = std::fs::remove_file(data.join(format!("{RUNNING}-{}", std::process::id())));
}

impl MapCraftApp {
    pub(crate) fn open_replace_materials(&mut self) {
        let d = &mut self.dialogs.replace;
        d.open = true;
        d.selected_only = !self.session.selection.is_empty();
        d.replace.name = self.session.tex.material.clone();
        if let Some(m) =
            self.session.selected_brushes().first().and_then(|id| self.session.map.get(*id)?.kind.brush()?.faces.first().map(|f| f.material.clone()))
        {
            d.find.name = m;
        }
        (d.find.reveal, d.replace.reveal) = (true, true);
    }

    pub(crate) fn extra_dialogs(&mut self, ctx: &egui::Context) {
        self.transform_dialog(ctx);
        self.array_dialog(ctx);
        self.replace_dialog(ctx);
        self.preferences_dialog(ctx);
        self.shortcuts_dialog(ctx);
        self.about_dialog(ctx);
        self.recovery_dialog(ctx);
        self.switch_sdk_dialog(ctx);
        self.randomize_dialog(ctx);
        self.revert_dialog(ctx);
        self.command_search(ctx);
    }

    fn command_search(&mut self, ctx: &egui::Context) {
        const ROWS: usize = 14;
        let Some(mut search) = self.dialogs.search.take() else { return };
        let prefs = self.prefs.get().clone();
        let recent = &self.dialogs.recent_commands;
        let mut rows: Vec<(u8, usize, &'static str, &'static str)> = crate::shortcuts::actions()
            .filter_map(|(id, label)| {
                let rank = search_rank(&search.query, label, mapcraft_engine::find(id).map_or("", |c| c.menu))?;
                Some((rank, recent.iter().position(|r| r == id).unwrap_or(usize::MAX), id, label))
            })
            .collect();
        rows.sort_by_key(|r| (r.0, r.1));
        rows.truncate(ROWS);
        let none = egui::Modifiers::NONE;
        let (down, up, enter, escape) = ctx.input_mut(|i| {
            (
                i.consume_key(none, egui::Key::ArrowDown),
                i.consume_key(none, egui::Key::ArrowUp),
                i.consume_key(none, egui::Key::Enter),
                i.consume_key(none, egui::Key::Escape),
            )
        });
        if down {
            search.cursor += 1;
        }
        if up {
            search.cursor = search.cursor.saturating_sub(1);
        }
        search.cursor = search.cursor.min(rows.len().saturating_sub(1));
        let mut run = rows.get(search.cursor).filter(|_| enter).map(|r| r.2);
        let area = egui::Area::new(egui::Id::new("command-search"))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_TOP, egui::vec2(0.0, 72.0))
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_width(460.0);
                    let edit = ui.add(egui::TextEdit::singleline(&mut search.query).hint_text("Search commands").desired_width(f32::INFINITY));
                    edit.request_focus();
                    if edit.changed() {
                        search.cursor = 0;
                    }
                    ui.separator();
                    if rows.is_empty() {
                        ui.label(RichText::new("No command matches").color(TEXT_WEAK));
                    }
                    ui.with_layout(egui::Layout::top_down_justified(egui::Align::LEFT), |ui| {
                        for (i, (_, _, id, label)) in rows.iter().enumerate() {
                            let spec = mapcraft_engine::find(id);
                            let enabled = spec.is_none_or(|c| (c.enabled)(&self.session));
                            let chord = crate::shortcuts::chord(id, prefs.keymap, &prefs.shortcuts).unwrap_or_default();
                            let row = icons::selectable(i == search.cursor, icons::action_icon(id), *label).shortcut_text(chord);
                            let r = ui.add_enabled(enabled, row);
                            let r = match spec {
                                Some(c) => r.on_hover_text(c.menu.replace('/', " > ")),
                                None => r,
                            };
                            if r.clicked() {
                                run = Some(id);
                            }
                        }
                    });
                });
            });
        let close = escape || (!search.fresh && area.response.clicked_elsewhere());
        search.fresh = false;
        match run {
            Some(id) => {
                self.dialogs.recent_commands.retain(|r| r != id);
                self.dialogs.recent_commands.insert(0, id.to_string());
                self.dialogs.recent_commands.truncate(10);
                self.run_action(id);
            }
            None if !close => self.dialogs.search = Some(search),
            None => {}
        }
    }

    /// Ranges for Randomize Transform; changing one while the dialog is open redoes its last step.
    fn randomize_dialog(&mut self, ctx: &egui::Context) {
        let mut open = self.dialogs.randomize.open;
        if !open {
            return;
        }
        let any = !self.session.selection.is_empty();
        let mut roll = false;
        egui::Window::new("Randomize Transform").open(&mut open).resizable(false).collapsible(false).show(ctx, |ui| {
            let r = &mut self.dialogs.randomize.ranges;
            egui::Grid::new("randomize-grid").num_columns(2).show(ui, |ui| {
                ui.label("Turn up to");
                crate::inspect::number(ui, egui::DragValue::new(&mut r.yaw).range(0.0..=180.0).suffix("°"));
                ui.end_row();
                ui.label("Tilt up to");
                crate::inspect::number(ui, egui::DragValue::new(&mut r.tilt).range(0.0..=90.0).suffix("°"));
                ui.end_row();
                ui.label("Scale up to");
                let mut percent = r.scale * 100.0;
                if crate::inspect::number(ui, egui::DragValue::new(&mut percent).range(0.0..=90.0).suffix("%")).changed() {
                    r.scale = percent / 100.0;
                }
                ui.end_row();
                ui.label("Seed");
                crate::inspect::number(ui, egui::DragValue::new(&mut r.seed));
                ui.end_row();
            });
            ui.label(RichText::new("Each object turns and scales about its own center by up to these amounts either way.").color(TEXT_WEAK));
            roll = ui.add_enabled(any, icons::button(Some("dice"), "Randomize")).on_hover_text("Click again for another roll").clicked();
        });
        let d = &mut self.dialogs.randomize;
        let moved_on = d.applied.as_ref().is_some_and(|(_, sel)| *sel != self.session.selection);
        if moved_on || !open {
            d.applied = None;
        }
        if roll && d.applied.is_some() {
            d.ranges.seed = d.ranges.seed.wrapping_add(1);
        }
        let redo = d.applied.as_ref().is_some_and(|(r, _)| *r != d.ranges);
        let (ranges, replace) = (d.ranges, d.applied.is_some());
        d.open = open;
        if moved_on || !open {
            self.session.end_coalesce();
        }
        if !(roll || redo) {
            return;
        }
        if replace {
            self.session.cancel_coalesce("randomize");
        }
        match self.session.randomize_selection(&ranges, Some("randomize")) {
            Ok(()) => self.dialogs.randomize.applied = Some((ranges, self.session.selection.clone())),
            Err(e) => self.status = e.to_string(),
        }
        self.mark_changed();
    }

    fn revert_dialog(&mut self, ctx: &egui::Context) {
        if !self.dialogs.revert {
            return;
        }
        let mut choice = None;
        egui::Modal::new(egui::Id::new("revert")).show(ctx, |ui| {
            ui.heading("Revert to the saved map?");
            ui.label("Unsaved changes and the undo history are lost.");
            ui.horizontal(|ui| {
                if ui.button("Revert").clicked() {
                    choice = Some(true);
                }
                if ui.button("Cancel").clicked() {
                    choice = Some(false);
                }
            });
        });
        if let Some(revert) = choice {
            self.dialogs.revert = false;
            if let (true, Some(p)) = (revert, self.session.path.clone()) {
                self.revert_to(&p);
            }
        }
    }

    fn switch_sdk_dialog(&mut self, ctx: &egui::Context) {
        let mut open = self.dialogs.switch_sdk;
        let mut picked = false;
        egui::Window::new("Switch SDK").open(&mut open).resizable(false).collapsible(false).show(ctx, |ui| {
            ui.label(egui::RichText::new("The map keeps its brushes and entities and is saved with the SDK picked.").color(crate::chrome::TEXT_WEAK));
            ui.label(
                egui::RichText::new("Convert also turns its entities and materials into that SDK's, when the SDK has rules for this one.")
                    .color(crate::chrome::TEXT_WEAK),
            );
            picked = self.sdk_choices(ui);
        });
        self.dialogs.switch_sdk = open && !picked;
    }

    fn shortcuts_dialog(&mut self, ctx: &egui::Context) {
        let mut open = self.dialogs.shortcuts;
        let prefs = self.prefs.get().clone();
        let mut edit = false;
        egui::Window::new("Keyboard Shortcuts").open(&mut open).default_width(420.0).show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut self.dialogs.shortcut_filter).hint_text("Search").desired_width(220.0));
                edit = ui.button("Edit in Preferences").clicked();
            });
            let needle = self.dialogs.shortcut_filter.to_lowercase();
            const FIXED: [(&str, &str); 49] = [
                ("Copy, or copy the active face in the Face tool", "Ctrl+C"),
                ("Cut", "Ctrl+X"),
                ("Paste, or paste a face on the picked faces in the Face tool", "Ctrl+V"),
                ("Paste where it was copied, in this map or another tab's", "Ctrl+Shift+V"),
                ("Keep a grab, turn or scale to an axis, or with Shift to the other two", "X, Y, Z"),
                ("Move, turn or scale by an exact amount", "Type a number during a grab"),
                ("Apply a grab, turn or scale", "Click, Enter"),
                ("Cancel a grab, turn or scale", "Escape, Right Click"),
                ("Cancel the current drag or tool step, leave the tool, then deselect", "Escape"),
                ("Apply the clip", "Enter"),
                ("Extrude a face", "Shift+Drag"),
                ("Slide a face, keeping its shape", "Alt+Shift+Drag"),
                ("Extrude into a new brush", "Ctrl+Shift+Drag"),
                ("Extrude a new brush along a face's normal", "Ctrl+Alt+Shift+Drag"),
                ("Pick a face's material, unless a face is picked in the Face tool", "Alt+Click"),
                ("Transfer the active face's material and alignment as it is, in the Face tool", "Alt+Click, Alt+Drag, Alt+Double-click"),
                (
                    "Transfer the active face's material and alignment wrapped around corners, in the Face tool",
                    "Alt+Shift+Click, Alt+Shift+Drag, Alt+Shift+Double-click",
                ),
                ("Transfer only the active face's material, in the Face tool", "Ctrl+Alt+Click, Ctrl+Alt+Drag, Ctrl+Alt+Double-click"),
                ("Apply or wrap the picked material", "Alt+Right Click, Alt+Shift+Right Click"),
                ("Fly the 3D camera", "Right Drag + WASD"),
                ("Change the fly speed", "Right Drag + Scroll"),
                ("Lock a UV grab or scale to U or V", "X, Y"),
                ("Snap a UV grab, rotate or scale", "Ctrl"),
                ("Apply a UV grab, rotate or scale", "Click, Enter"),
                ("Cancel a UV grab, rotate or scale", "Escape, Right Click"),
                ("Move the picked faces' UVs", "Drag a picked face in a UV editor"),
                ("Scale UVs; Shift keeps a corner's aspect", "Drag a square handle in a UV editor"),
                ("Rotate UVs", "Drag the round handle in a UV editor"),
                ("Nudge the picked faces' UVs one grid step, or one texel with Shift", "Arrow keys over a UV editor"),
                ("Change a bevel's segments while sizing it", "Scroll"),
                ("Apply a bevel being sized", "Click, Enter"),
                ("Cancel a bevel being sized", "Escape, Right Click"),
                ("Move a 3D vertex handle or block height up and down", "Shift+Drag, Alt+Drag"),
                ("Move the selection up and down in the 3D view", "Alt+Drag"),
                ("Add a third clip point that tilts the cut", "Click in another view"),
                ("Clip along a face", "Double-click the face in the 3D view"),
                ("Move a clip point", "Drag the point"),
                ("Move a brush entity's origin", "Drag its handle in a 2D view"),
                ("Nudge the selection one grid step, or the picked handles in the Vertex tool", "Arrow keys"),
                ("Nudge the selection along the ground or up and down, whichever the 3D view's arrows do not", "Alt+Up, Alt+Down"),
                ("Nudge the selection one unit", "Shift+Arrow keys"),
                ("Nudge a copy of the selection, leaving the original", "Ctrl+Arrow keys"),
                ("Move a copy of the selection, leaving the original", "Ctrl+Drag"),
                ("Pick a face from the Select or Move tool", "Shift+Click in the 3D view"),
                ("Select the loop of edges through an edge in the Edge tool", "Double-click the edge"),
                ("Select the loop of faces through a face in the Face tool, across its edge nearest the pointer", "Double-click the face"),
                ("Select the row of faces from the active face to another, in the Face tool", "Shift+Click the other face"),
                ("Extrude the picked faces together, in the Face tool; Ctrl or Ctrl+Alt makes new brushes", "Shift+Drag"),
                ("Orbit the 3D camera around the point under the pointer", "Alt+Right Drag"),
            ];
            let bound = crate::shortcuts::actions().filter_map(|(id, label)| Some((label, crate::shortcuts::chord(id, prefs.keymap, &prefs.shortcuts)?)));
            let rows: Vec<(&str, String)> = bound
                .chain(FIXED.iter().map(|(l, c)| (*l, c.to_string())))
                .filter(|(l, c)| needle.is_empty() || l.to_lowercase().contains(&needle) || c.to_lowercase().contains(&needle))
                .collect();
            egui::ScrollArea::vertical().max_height(480.0).show(ui, |ui| {
                egui::Grid::new("shortcut-list").num_columns(2).striped(true).show(ui, |ui| {
                    for (label, chord) in rows {
                        ui.label(label);
                        ui.monospace(chord);
                        ui.end_row();
                    }
                });
            });
        });
        self.dialogs.shortcuts = open && !edit;
        self.dialogs.preferences |= edit;
    }

    fn about_dialog(&mut self, ctx: &egui::Context) {
        let mut open = self.dialogs.about;
        egui::Window::new(format!("About {}", crate::BRAND))
            .open(&mut open)
            .default_width(360.0)
            .resizable(false)
            .collapsible(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.heading(format!("{} {}", crate::BRAND, build_version()));
                if crate::BRAND != "MapCraft" {
                    ui.label("Powered by MapCraft.");
                }
                ui.label("An open-source level editor by Mark Arneman (bearlikelion), released under the MIT license.");
                ui.label("Thanks to any_other.");
                ui.hyperlink("https://github.com/bearlikelion/MapCraft");
                let plugins: Vec<(&str, &str)> = self.project.plugins.iter().map(|p| (p.manifest.name.as_str(), p.manifest.version.as_str())).collect();
                let sdks: Vec<(&str, &str)> =
                    self.sdks.iter().filter_map(|i| i.sdk.as_ref().ok()).map(|s| (s.manifest.name.as_str(), s.manifest.version.as_str())).collect();
                let plugins_title = format!("Plugins, API {}", mapcraft_plugin_host::API);
                for (title, rows) in [(plugins_title.as_str(), plugins), ("SDKs", sdks)] {
                    ui.separator();
                    ui.label(RichText::new(title).strong());
                    if rows.is_empty() {
                        ui.label(RichText::new("None").color(TEXT_WEAK));
                    }
                    egui::Grid::new(title).num_columns(2).striped(true).show(ui, |ui| {
                        for (name, version) in rows {
                            ui.label(name);
                            ui.monospace(version);
                            ui.end_row();
                        }
                    });
                }
            });
        self.dialogs.about = open;
    }

    fn transform_dialog(&mut self, ctx: &egui::Context) {
        let mut open = self.dialogs.transform.open;
        let mut apply = false;
        egui::Window::new("Transform").open(&mut open).resizable(false).collapsible(false).show(ctx, |ui| {
            let d = &mut self.dialogs.transform;
            ui.horizontal(|ui| {
                for (m, label, icon) in
                    [(TransformMode::Move, "Move", "arrow_cross"), (TransformMode::Rotate, "Rotate", "rotate"), (TransformMode::Scale, "Scale", "resize")]
                {
                    if ui.add(crate::icons::selectable(d.mode == m, Some(icon), label)).clicked() && d.mode != m {
                        d.mode = m;
                        d.values = if m == TransformMode::Scale { [1.0; 3] } else { [0.0; 3] };
                    }
                }
            });
            let (speed, unit) = match d.mode {
                TransformMode::Move => (1.0, ""),
                TransformMode::Rotate => (1.0, "°"),
                TransformMode::Scale => (0.01, "×"),
            };
            ui.vertical(|ui| {
                ui.set_width(240.0);
                inspect::vec(ui, &mut d.values, inspect::XYZ, -inspect::LIMIT..=inspect::LIMIT, speed, unit, [false; 3]);
            });
            ui.label(match d.mode {
                TransformMode::Move => "Units along each axis.",
                TransformMode::Rotate => "Degrees about each axis, through the selection's center.",
                TransformMode::Scale => "Factors along each axis, from the selection's center.",
            });
            apply = ui.add_enabled(!self.session.selection.is_empty(), egui::Button::new("Apply")).clicked();
        });
        self.dialogs.transform.open = open;
        if !apply {
            return;
        }
        let d = &self.dialogs.transform;
        let v = DVec3::from_array(d.values);
        let c = self.session.selection_center().unwrap_or_default();
        let about = |m: DMat4| DMat4::from_translation(c) * m * DMat4::from_translation(-c);
        let (m, label) = match d.mode {
            TransformMode::Move => (DMat4::from_translation(v), "Move"),
            TransformMode::Rotate => {
                let r = DQuat::from_rotation_z(v.z.to_radians()) * DQuat::from_rotation_y(v.y.to_radians()) * DQuat::from_rotation_x(v.x.to_radians());
                (about(DMat4::from_quat(r)), "Rotate")
            }
            TransformMode::Scale => (about(DMat4::from_scale(v)), "Scale"),
        };
        if let Err(e) = self.session.transform_selection(&m, label, None) {
            self.status = e.to_string();
        }
        self.mark_changed();
    }

    pub(crate) fn open_array(&mut self) {
        self.dialogs.array.open = true;
        if let Some(b) = self.selection_bounds() {
            let d = &mut self.dialogs.array;
            d.pivot = b.center().to_array();
            if let (Some(heading), Some(gap)) = (d.heading(), d.gap(b.size())) {
                d.aim(heading, gap.max(0.0), b.size());
            }
        }
    }

    fn array_dialog(&mut self, ctx: &egui::Context) {
        let mut open = self.dialogs.array.open;
        let mut apply = false;
        let bounds = if open { self.selection_bounds() } else { None };
        let center = bounds.map(|b| b.center());
        let window = egui::Window::new("Array").open(&mut open).resizable(false).collapsible(false);
        let corner = self.panes.iter().map(|p| p.rect.min).find(|p| p.is_finite()).unwrap_or_default() + egui::vec2(12.0, 36.0);
        window.default_pos(corner).show(ctx, |ui| {
            let d = &mut self.dialogs.array;
            let size = bounds.map(|b| b.size()).unwrap_or_default();
            let (heading, gap) = (d.heading(), d.gap(size));
            labeled(ui, "Direction", |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 1.0;
                    let width = (ui.available_width() - 5.0) / 6.0;
                    for (axis, (letter, color)) in inspect::XYZ.into_iter().enumerate() {
                        for (sign, way) in [("-", -1.0), ("+", 1.0)] {
                            let on = heading == Some((axis, way));
                            let name = format!("{sign}{letter}");
                            let button = egui::Button::selectable(on, RichText::new(&name).color(color)).frame_when_inactive(true);
                            if ui.add_sized([width, inspect::ROW_H], button).clicked() {
                                d.aim((axis, way), gap.unwrap_or(0.0), size);
                            }
                        }
                    }
                });
            });
            labeled(ui, "Copies", |ui| {
                inspect::num(ui, &mut d.copies, 1..=mapcraft_map::curve::MAX_COPIES, 0.1, "", None).on_hover_text("Not counting the original");
            });
            labeled(ui, "Gap", |ui| {
                ui.add_enabled_ui(heading.is_some(), |ui| {
                    let mut between = gap.unwrap_or(0.0);
                    let field = inspect::num(ui, &mut between, -inspect::LIMIT..=inspect::LIMIT, 1.0, "", None);
                    if let (true, Some(heading)) = (field.changed(), heading) {
                        d.aim(heading, between, size);
                    }
                    field.on_hover_text("Empty space between one and the next").on_disabled_hover_text("Pick a direction first");
                });
            });
            egui::CollapsingHeader::new("Offset, turn and pivot").show_unindented(ui, |ui| {
                let rows = [
                    ("Offset", &mut d.offset, inspect::LIMIT, "", "How far each copy moves from the one before it"),
                    ("Turn", &mut d.rotation, inspect::ANGLE_LIMIT, "°", "Degrees each copy turns from the one before it"),
                    ("Pivot", &mut d.pivot, inspect::LIMIT, "", "The point the turns go through"),
                ];
                for (label, values, limit, unit, tip) in rows {
                    labeled(ui, label, |ui| {
                        inspect::vec(ui, values, inspect::XYZ, -limit..=limit, 1.0, unit, [false; 3]).0.on_hover_text(tip);
                    });
                }
                labeled(ui, "", |ui| {
                    ui.horizontal(|ui| {
                        if ui.add_enabled(center.is_some(), egui::Button::new("Pivot at selection")).clicked()
                            && let Some(c) = center
                        {
                            d.pivot = c.to_array();
                        }
                        if ui.button("Pivot at origin").clicked() {
                            d.pivot = [0.0; 3];
                        }
                    });
                });
            });
            ui.horizontal(|ui| {
                ui.checkbox(&mut d.live, "Live").on_hover_text("Keep the copies in a group that follows the originals, with these settings in the inspector");
                ui.label(RichText::new("copies follow the original").color(TEXT_WEAK));
            });
            let make = egui::Button::new(RichText::new("Make copies").color(egui::Color32::WHITE)).fill(ACCENT_DIM);
            let wide = [ui.available_width(), 26.0];
            apply = ui.add_enabled_ui(center.is_some(), |ui| ui.add_sized(wide, make)).inner.clicked();
        });
        self.dialogs.array.open = open;
        if !apply {
            return;
        }
        let d = &self.dialogs.array;
        let [offset, turn, pivot] = [d.offset, d.rotation, d.pivot].map(DVec3::from_array);
        let made = if d.live {
            self.session.array_live(d.copies, offset, turn, pivot).map(|_| ())
        } else {
            self.session.array_selection(d.copies, &mapcraft_map::curve::step(offset, turn, pivot))
        };
        match made {
            // Left open, it would show copies of the copies.
            Ok(()) => self.dialogs.array.open = false,
            Err(e) => self.status = e.to_string(),
        }
        self.mark_changed();
    }

    fn replace_dialog(&mut self, ctx: &egui::Context) {
        if !self.dialogs.replace.open {
            return;
        }
        let mut d = std::mem::take(&mut self.dialogs.replace);
        let whole = self.used_materials();
        let scope = if d.selected_only {
            let map = &self.session.map;
            let brushes = self.session.selected_brushes();
            std::rc::Rc::new(crate::panels::count_materials(brushes.iter().filter_map(|id| map.get(*id)?.kind.brush())))
        } else {
            whole.clone()
        };
        let (mut open, mut run, mut close) = (true, false, false);
        let size = egui::vec2(780.0, 560.0);
        let window = egui::Window::new("Replace Materials").open(&mut open).collapsible(false).default_size(size).min_size([520.0, 320.0]);
        window.default_pos(ctx.content_rect().center() - size / 2.0).show(ctx, |ui| {
            ui.with_layout(Layout::bottom_up(Align::LEFT), |ui| {
                ui.horizontal(|ui| {
                    ui.radio_value(&mut d.selected_only, true, "Selection");
                    ui.radio_value(&mut d.selected_only, false, "Whole map");
                    ui.separator();
                    ui.checkbox(&mut d.partial, "Replace text inside names")
                        .on_hover_text("Replaces the Find text wherever a material's name holds it, such as a folder, instead of whole names");
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        close = ui.button("Close").clicked();
                        let ready = !d.find.name.is_empty() && (d.partial || !d.replace.name.is_empty());
                        run = ui.add_enabled(ready, egui::Button::new("Replace")).clicked();
                    });
                });
                ui.separator();
                ui.with_layout(Layout::top_down(Align::LEFT), |ui| {
                    ui.columns(2, |sides| {
                        let parts = [("Find", &mut d.find, &scope), ("Replace with", &mut d.replace, &whole)];
                        for (ui, (title, side, used)) in sides.iter_mut().zip(parts) {
                            ui.push_id(title, |ui| self.replace_side(ui, title, side, used));
                        }
                    });
                });
            });
        });
        d.open = open && !close;
        if run {
            self.status = match self.session.replace_materials(&d.find.name, &d.replace.name, d.partial, d.selected_only) {
                Ok(n) => format!("Replaced the material on {n} faces"),
                Err(e) => e.to_string(),
            };
            self.mark_changed();
        }
        self.dialogs.replace = d;
    }

    /// One browser of the Replace Materials window: the name it holds, over the materials to pick it from, over how they are listed.
    fn replace_side(&mut self, ui: &mut egui::Ui, title: &str, side: &mut ReplaceSide, used: &BTreeMap<String, usize>) {
        ui.with_layout(Layout::bottom_up(Align::LEFT), |ui| {
            ui.horizontal(|ui| {
                let sorts = [(MaterialSort::Name, "Name"), (MaterialSort::Usage, "Usage")];
                let shown = sorts.iter().find(|(s, _)| *s == side.sort).map_or("", |(_, label)| label);
                egui::ComboBox::from_id_salt("sort").width(64.0).selected_text(shown).show_ui(ui, |ui| {
                    for (sort, label) in sorts {
                        ui.selectable_value(&mut side.sort, sort, label);
                    }
                });
                ui.checkbox(&mut side.used, "Used").on_hover_text("Lists only the materials in use");
                ui.spacing_mut().text_edit_width = ui.available_width();
                crate::panels::search_field(ui, &mut side.search, "Search");
            });
            ui.with_layout(Layout::top_down(Align::LEFT), |ui| {
                let thumb = crate::inspect::material_thumb(&self.project, &mut self.thumbs, ui.ctx(), &side.name);
                ui.horizontal(|ui| {
                    let label = ui.label(RichText::new(title).strong());
                    let slot = crate::inspect::material_field(ui, thumb, &mut side.name, "pick one below, or type a name", false);
                    slot.response.labelled_by(label.id);
                    if let Some(m) = slot.dropped.or_else(|| slot.bucket.then(|| self.session.tex.material.clone())) {
                        (side.name, side.reveal) = (m, true);
                    }
                });
                self.replace_grid(ui, side, used);
            });
        });
    }

    /// The materials one side of the Replace Materials window offers; a click on one picks it.
    fn replace_grid(&mut self, ui: &mut egui::Ui, side: &mut ReplaceSide, used: &BTreeMap<String, usize>) {
        let filter = side.search.to_lowercase();
        let hidden = self.project.id().and_then(|id| self.prefs.get().hidden_textures.get(id).cloned()).unwrap_or_default();
        let shown = |m: &Material| if side.used && filter.is_empty() { true } else { crate::panels::material_listed(m, &filter, &hidden) };
        let mut items: Vec<Cow<Material>> =
            self.project.materials.iter().filter(|m| !side.used || used.contains_key(&m.name)).filter(|m| shown(m)).map(Cow::Borrowed).collect();
        if side.used {
            // A name the SDK does not list gets no picture: looking each up in the asset folders every frame would stall the grid.
            let unlisted = used.keys().filter(|n| self.project.material(n).is_none()).map(|n| Material { name: n.clone(), ..Material::default() });
            items.extend(unlisted.filter(|m| shown(m)).map(Cow::Owned));
            items.sort_by(|a, b| a.name.cmp(&b.name));
        }
        if side.sort == MaterialSort::Usage {
            items.sort_by_cached_key(|m| std::cmp::Reverse(used.get(&m.name).copied().unwrap_or(0)));
        }
        if items.is_empty() {
            let none = match (filter.is_empty(), side.used) {
                (false, _) => "No material matches the search",
                (true, true) => "No material is in use here",
                (true, false) => "The SDK lists no materials",
            };
            ui.label(RichText::new(none).color(TEXT_WEAK));
            return;
        }
        let reveal = std::mem::take(&mut side.reveal).then(|| items.iter().position(|m| m.name.eq_ignore_ascii_case(&side.name))).flatten();
        let mut pick = None;
        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
        crate::panels::tile_grid(ui, &items, reveal, |ui, m| {
            let r = crate::panels::material_tile(ui, &mut self.thumbs, m, m.name.eq_ignore_ascii_case(&side.name));
            let faces = match used.get(&m.name) {
                None => "not in use".to_string(),
                Some(1) => "on 1 face".to_string(),
                Some(n) => format!("on {n} faces"),
            };
            if r.on_hover_text(format!("{}\n{faces}", m.name)).clicked() {
                pick = Some(m.name.clone());
            }
        });
        if let Some(name) = pick {
            side.name = name;
        }
    }

    fn preferences_dialog(&mut self, ctx: &egui::Context) {
        let mut open = self.dialogs.preferences;
        let mut prefs = self.prefs.get().clone();
        let mut rescan = false;
        egui::Window::new("Preferences").open(&mut open).default_width(460.0).show(ctx, |ui| {
            let title = |ui: &mut egui::Ui, icon: &str, text: &str| {
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.add(crate::icons::icon(icon).tint(crate::chrome::ACCENT));
                    ui.label(egui::RichText::new(text).strong());
                });
            };
            // One width for the label column keeps the groups lined up.
            let grid = |id: &str| egui::Grid::new(id).num_columns(2).min_col_width(120.0);
            title(ui, "pencil", "Editing");
            grid("prefs-editing").show(ui, |ui| {
                ui.label("Grid size");
                crate::inspect::number(ui, egui::DragValue::new(&mut prefs.view.grid).range(0.125..=4096.0));
                ui.end_row();
                ui.label("History steps");
                crate::inspect::number(ui, egui::DragValue::new(&mut prefs.view.history_steps).range(1..=1000))
                    .on_hover_text("How many of the latest edits the History panel lists to undo or redo one at a time");
                ui.end_row();
                ui.label("Selection");
                ui.checkbox(&mut prefs.view.click_selects_group, "A click selects the whole group, a double click one brush");
                ui.end_row();
                ui.label("Materials");
                ui.checkbox(&mut prefs.view.apply_on_click, "Clicking a material applies it to the selection");
                ui.end_row();
            });
            title(ui, "floppy_disk", "Saving");
            grid("prefs-saving").show(ui, |ui| {
                ui.label("Autosave every");
                crate::inspect::number(ui, egui::DragValue::new(&mut prefs.view.autosave_minutes).range(0..=120).suffix(" min"));
                ui.end_row();
                ui.label("Keep backups");
                crate::inspect::number(ui, egui::DragValue::new(&mut prefs.view.backups).range(0..=20))
                    .on_hover_text("Earlier versions kept in a backups folder beside the map each time it is saved");
                ui.end_row();
            });
            title(ui, "eye", "Views");
            grid("prefs-views").show(ui, |ui| {
                ui.label("Fly speed");
                crate::inspect::number(ui, egui::DragValue::new(&mut prefs.view.fly_speed).range(16.0..=8192.0).suffix(" units/s"));
                ui.end_row();
                ui.label("Color by Slope");
                ui.horizontal(|ui| {
                    crate::inspect::number(
                        ui,
                        egui::DragValue::new(&mut prefs.view.slope_walkable).range(0.0..=90.0).speed(0.1).prefix("walkable to ").suffix("°"),
                    );
                    crate::inspect::number(
                        ui,
                        egui::DragValue::new(&mut prefs.view.slope_surfable).range(0.0..=90.0).speed(0.1).prefix("surfable to ").suffix("°"),
                    );
                });
                ui.end_row();
                ui.label("Show pressed keys");
                let shown = prefs.view.show_keys.map_or("Off", crate::keys::Corner::label);
                egui::ComboBox::from_id_salt("show-keys")
                    .selected_text(shown)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut prefs.view.show_keys, None, "Off");
                        for c in crate::keys::Corner::ALL {
                            ui.selectable_value(&mut prefs.view.show_keys, Some(c), c.label());
                        }
                    })
                    .response
                    .on_hover_text("Shows each shortcut you press over the views, for screen recordings");
                ui.end_row();
            });
            title(ui, "delivery_box", "SDKs");
            ui.label("Extra SDK folders");
            let mut remove = None;
            for (i, d) in prefs.sdk_dirs.iter().enumerate() {
                ui.horizontal(|ui| {
                    ui.monospace(d);
                    if crate::chrome::icon_button(ui, "trash_can", "Remove", 20.0, false).on_hover_text("Remove this folder").clicked() {
                        remove = Some(i);
                    }
                });
            }
            if let Some(i) = remove {
                prefs.sdk_dirs.remove(i);
                rescan = true;
            }
            if ui.button("Add folder…").clicked()
                && let Some(p) = rfd::FileDialog::new().pick_folder()
            {
                prefs.sdk_dirs.push(p.to_string_lossy().into_owned());
                rescan = true;
            }
            ui.add_space(4.0);
            ui.label("SDK registries");
            let mut remove = None;
            for (i, r) in prefs.registries.iter().enumerate() {
                ui.horizontal(|ui| {
                    ui.monospace(r);
                    if crate::chrome::icon_button(ui, "trash_can", "Remove", 20.0, false).on_hover_text("Remove this registry").clicked() {
                        remove = Some(i);
                    }
                });
            }
            if let Some(i) = remove {
                prefs.registries.remove(i);
            }
            ui.horizontal(|ui| {
                let typed = &mut self.dialogs.new_registry;
                ui.add(egui::TextEdit::singleline(typed).hint_text("https://… or a path to an index.json").desired_width(300.0));
                if ui.add_enabled(!typed.trim().is_empty(), egui::Button::new("Add")).clicked() {
                    prefs.registries.push(typed.trim().to_string());
                    typed.clear();
                }
                let default = mapcraft_sdk_manager::DEFAULT_REGISTRY;
                if !prefs.registries.iter().any(|r| r == default) && ui.button("Add the default").clicked() {
                    prefs.registries.insert(0, default.to_string());
                }
            });
            ui.checkbox(&mut prefs.check_updates, "Check for MapCraft and SDK updates at launch");
            title(ui, "globe", "Discord");
            ui.checkbox(&mut prefs.discord, "Show MapCraft as the game you are playing");
            ui.add_enabled(prefs.discord, egui::Checkbox::new(&mut prefs.discord_map_name, "Show the name of the open map"));
            title(ui, "keyboard", "Shortcuts");
            grid("prefs-shortcuts").show(ui, |ui| {
                ui.label("Preset");
                egui::ComboBox::from_id_salt("keymap").selected_text(prefs.keymap.label()).show_ui(ui, |ui| {
                    for p in Preset::ALL {
                        ui.selectable_value(&mut prefs.keymap, p, p.label());
                    }
                });
                ui.end_row();
            });
            egui::CollapsingHeader::new("Key bindings").show(ui, |ui| {
                ui.label("Type a chord such as Ctrl+Shift+K, or several with commas between; clear it to unbind.");
                egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                    egui::Grid::new("keys").num_columns(3).striped(true).show(ui, |ui| {
                        for (id, label) in crate::shortcuts::actions() {
                            ui.label(label);
                            let mut text = crate::shortcuts::chord(id, prefs.keymap, &prefs.shortcuts).unwrap_or_default();
                            let valid = text.is_empty() || crate::shortcuts::parse_all(&text).is_some();
                            let edit = egui::TextEdit::singleline(&mut text).desired_width(140.0);
                            let r = ui.add(if valid { edit } else { edit.text_color(egui::Color32::LIGHT_RED) });
                            if r.changed() {
                                prefs.shortcuts.insert(id.to_string(), text);
                            }
                            let reset =
                                ui.add_enabled_ui(prefs.shortcuts.contains_key(id), |ui| crate::chrome::icon_button(ui, "recover", "Reset", 20.0, false)).inner;
                            if reset.on_hover_text("Back to the preset's chord").clicked() {
                                prefs.shortcuts.remove(id);
                            }
                            ui.end_row();
                        }
                    });
                });
            });
        });
        self.dialogs.preferences = open;
        if &prefs != self.prefs.get() {
            if prefs.registries != self.prefs.get().registries {
                self.sdk_manager.registries_changed();
            }
            self.session.grid = prefs.view.grid;
            self.prefs.update(|p| *p = prefs);
            self.mark_changed();
        }
        if rescan {
            self.rescan_sdks();
        }
    }

    fn recovery_dialog(&mut self, ctx: &egui::Context) {
        if self.dialogs.recovery.is_empty() {
            return;
        }
        let mut open = None;
        let mut discard = false;
        let mut later = false;
        egui::Modal::new(egui::Id::new("recover")).show(ctx, |ui| {
            ui.heading("Recover unsaved work?");
            ui.label("MapCraft did not close cleanly last time. These autosaves were left behind:");
            for p in &self.dialogs.recovery {
                ui.horizontal(|ui| {
                    ui.monospace(p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default());
                    if ui.button("Open").clicked() {
                        open = Some(p.clone());
                    }
                });
            }
            ui.horizontal(|ui| {
                discard = ui.button("Delete autosaves").clicked();
                later = ui.button("Not now").clicked();
            });
        });
        if let Some(p) = open {
            self.open_now(&p);
            // A recovered map is unsaved work, not the autosave file itself.
            self.session.path = None;
            self.session.mark_unsaved();
            self.dialogs.recovery.retain(|r| *r != p);
            self.recovered = Some(p);
        } else if discard {
            for p in self.dialogs.recovery.drain(..) {
                let _ = std::fs::remove_file(p);
            }
        } else if later {
            self.dialogs.recovery.clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_search_ranks_prefixes_then_words_then_paths_then_letters() {
        assert_eq!(search_rank("", "Undo", "Edit/Undo"), Some(0));
        assert_eq!(search_rank("dup", "Duplicate", "Edit/Duplicate"), Some(0));
        assert_eq!(search_rank("linked", "Duplicate Linked", ""), Some(1));
        assert_eq!(search_rank("curves", "Spin", "Tools/Curves/Spin"), Some(2));
        assert_eq!(search_rank("dtf", "Drop to Floor", ""), Some(3));
        assert_eq!(search_rank("zzz", "Drop to Floor", "Tools/Drop to Floor"), None);
    }

    #[test]
    fn version_prefers_the_release_then_git_then_the_crate() {
        assert_eq!(pick_version(Some("0.0.5"), Some("v0.0.4-2-gabc1234"), "0.2.0"), "0.0.5");
        assert_eq!(pick_version(Some(""), Some("v0.0.5-7-gd235bb8-dirty"), "0.2.0"), "0.0.5-7-gd235bb8-dirty");
        assert_eq!(pick_version(None, None, "0.2.0"), "0.2.0");
    }

    #[test]
    fn crash_leaves_autosaves_to_recover() {
        let dir = tempfile::tempdir().unwrap();
        assert!(start_session(dir.path()).0.is_empty());
        std::fs::create_dir_all(dir.path().join("autosave")).unwrap();
        std::fs::write(dir.path().join("autosave/level.autosave.mcmap"), "{}").unwrap();
        assert_eq!(start_session(dir.path()).0.len(), 1, "the marker was left unlocked, so the last run crashed");
        end_session(dir.path());
        assert!(start_session(dir.path()).0.is_empty());
    }

    #[test]
    fn a_running_editor_keeps_its_autosaves() {
        let dir = tempfile::tempdir().unwrap();
        let (_, running) = start_session(dir.path());
        let autosave = dir.path().join("autosave");
        std::fs::create_dir_all(&autosave).unwrap();
        std::fs::write(autosave.join(format!("untitled-{}.autosave.mcmap", std::process::id())), "{}").unwrap();
        std::fs::write(dir.path().join("running-4000000000"), "").unwrap();
        std::fs::write(autosave.join("level-00ff-4000000000.autosave.mcmap"), "{}").unwrap();
        assert_eq!(start_session(dir.path()).0, vec![autosave.join("level-00ff-4000000000.autosave.mcmap")], "only the crashed editor's");
        drop(running);
    }
}
