//! Several maps open at once: what each keeps while another shows, and opening, switching, closing and quitting.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::time::Instant;

use egui::RichText;
use mapcraft_engine::{EngineError, Issue, Session};
use mapcraft_map::{Map, NodeId, NodeKind, ROOT};
use mapcraft_render::Camera;

use crate::app::{MapCraftApp, Pointfile, autosave_name};
use crate::chrome::{TEXT_WEAK, icon_button};
use crate::viewport::Drag;

/// Tab labels longer than this are cut short.
const MAX_LABEL: usize = 28;

/// An open map; the shown one's state is the app's own.
pub(crate) struct MapTab {
    id: u64,
    parked: Option<Box<Parked>>,
}

/// What a map keeps while another one shows.
struct Parked {
    session: Session,
    cameras: [Camera; 4],
    expanded: BTreeSet<NodeId>,
    pointfile: Option<Pointfile>,
    recovered: Option<PathBuf>,
    prefabs: HashMap<String, Option<Map>>,
    issues: Vec<Issue>,
    pivot: Option<mapcraft_geom::DVec3>,
    logic: crate::logic::LogicView,
    /// Its autosave holds the map as it is.
    autosaved: bool,
}

/// The maps open in the editor, of which one shows.
pub(crate) struct Tabs {
    all: Vec<MapTab>,
    /// Which map shows; another map opened in its place gets another number.
    shown: u64,
    next: u64,
    /// The strip scrolls to the shown tab when next drawn.
    reveal: bool,
    /// Maps whose changes the user chose to lose while quitting.
    discarded: BTreeSet<u64>,
}

impl Default for Tabs {
    fn default() -> Self {
        Self { all: vec![MapTab { id: 0, parked: None }], shown: 0, next: 1, reveal: false, discarded: BTreeSet::new() }
    }
}

impl Tabs {
    pub(crate) fn shown(&self) -> u64 {
        self.shown
    }

    fn fresh(&mut self) -> u64 {
        let id = self.next;
        self.next += 1;
        id
    }

    /// Gives the shown tab a new number, for another map opened in it.
    fn renumber(&mut self) {
        let id = self.fresh();
        if let Some(t) = self.all.iter_mut().find(|t| t.id == self.shown) {
            t.id = id;
        }
        self.shown = id;
    }
}

/// What the user is asked to save changes for.
#[derive(Clone, Copy)]
pub(crate) enum Pending {
    Close(u64),
    Quit,
}

/// What decides which materials, classes and models a map gets.
pub(crate) type ProjectKey = (Option<String>, Vec<PathBuf>);

pub(crate) fn project_key(s: &Session) -> ProjectKey {
    (s.sdk.clone(), crate::assets::folders(&s.view))
}

/// Editing settings the toolbar shows stay as they are when another map shows.
fn carry_settings(from: &Session, to: &mut Session) {
    to.grid = from.grid;
    to.texture_lock = from.texture_lock;
    to.extrude_top_level = from.extrude_top_level;
    to.select_mode = from.select_mode;
    to.default_solid_entity.clone_from(&from.default_solid_entity);
}

pub(crate) fn same_file(a: &Path, b: &Path) -> bool {
    a == b || matches!((a.canonicalize(), b.canonicalize()), (Ok(a), Ok(b)) if a == b)
}

fn map_name(path: Option<&Path>) -> String {
    path.and_then(Path::file_stem).map_or("Untitled".into(), |n| n.to_string_lossy().into_owned())
}

fn write_autosave(dir: &Path, id: u64, s: &Session) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let path = dir.join(autosave_name(s.path.as_deref(), id, std::process::id()));
    mapcraft_format::save_with(&path, &s.map, s.sdk.as_deref(), &s.view, &s.see_through).map_err(|e| e.to_string())
}

impl MapCraftApp {
    /// Every open map with its number, in tab order.
    pub(crate) fn open_maps(&self) -> impl Iterator<Item = (u64, &Session)> {
        self.tabs.all.iter().map(|t| (t.id, t.parked.as_ref().map_or(&self.session, |p| &p.session)))
    }

    fn tab_of(&self, path: &Path) -> Option<u64> {
        self.open_maps().find(|(_, s)| s.path.as_deref().is_some_and(|p| same_file(p, path))).map(|(id, _)| id)
    }

    /// Whether another tab than the shown one holds `path`.
    pub(crate) fn open_elsewhere(&self, path: &Path) -> bool {
        self.tab_of(path).is_some_and(|id| id != self.tabs.shown)
    }

    pub(crate) fn any_unsaved(&self) -> bool {
        self.open_maps().any(|(_, s)| s.is_dirty())
    }

    /// Takes back edits the pointer is in the middle of and forgets everything that points into the shown map.
    fn let_go(&mut self) {
        self.cancel_running_grab();
        if self.uv_modal.take().is_some() {
            self.session.cancel_coalesce("uv-transform");
        }
        if self.vertex.bevel.take().is_some() {
            self.session.cancel_coalesce("bevel");
        }
        if matches!(self.drag, Drag::Extrude { .. }) {
            self.cancel_extrude();
        }
        self.session.end_coalesce();
        self.drag = Drag::None;
        self.vertex.selected.clear();
        self.vertex.last = None;
        self.tree_drag.clear();
        self.tree_revealed.clear();
        (self.tree_anchor, self.tree_rename, self.picked_mesh, self.reposition) = (None, None, None, None);
        self.clip_points.clear();
        self.ruler = Default::default();
        (self.clip_view_axis, self.clip_view, self.last_click, self.transfer_step) = (None, None, None, None);
        (self.snap_mark, self.extrude_hover, self.sculpt_at, self.ghost_at, self.orbit) = (None, None, None, None, None);
        (self.cursor_world, self.paste_spot, self.blend_readout) = (None, None, None);
        (self.pointfile, self.pivot_point, self.missing_assets) = (None, None, None);
        self.dialogs.randomize = Default::default();
        self.dialogs.revert = false;
        self.shader_editor.target = None;
        self.shader_editor.show_viewport();
    }

    /// Takes the shown map's state out of the app.
    fn park(&mut self) -> Parked {
        let (pointfile, pivot) = (self.pointfile.take(), self.pivot_point);
        self.let_go();
        Parked {
            session: std::mem::take(&mut self.session),
            cameras: self.panes.each_ref().map(|p| p.camera),
            expanded: std::mem::replace(&mut self.expanded, BTreeSet::from([ROOT])),
            pointfile,
            recovered: self.recovered.take(),
            prefabs: std::mem::take(&mut self.prefab_cache),
            issues: std::mem::take(&mut self.issues),
            pivot,
            logic: std::mem::take(&mut self.logic),
            autosaved: false,
        }
    }

    /// Makes room for another map: an untouched new map gives way to it, any other keeps its tab.
    fn free_tab(&mut self) {
        if self.session.path.is_none() && !self.session.is_dirty() {
            self.clear_tab();
            return;
        }
        let parked = self.park();
        carry_settings(&parked.session, &mut self.session);
        let id = self.tabs.fresh();
        let at = self.tabs.all.iter().position(|t| t.id == self.tabs.shown).unwrap_or(0);
        if let Some(t) = self.tabs.all.get_mut(at) {
            t.parked = Some(Box::new(parked));
        }
        self.tabs.all.insert((at + 1).min(self.tabs.all.len()), MapTab { id, parked: None });
        self.tabs.shown = id;
        self.frame_pending = true;
    }

    /// Empties the shown tab, losing its map.
    pub(crate) fn clear_tab(&mut self) {
        self.remove_autosave();
        let gone = self.park();
        carry_settings(&gone.session, &mut self.session);
        self.tabs.renumber();
    }

    /// Everything measured or built from the map that showed before is out of date.
    fn map_shown(&mut self) {
        self.tabs.reveal = true;
        self.display = None;
        self.scene_dirty = true;
        self.forget_scene();
        self.snap_points = None;
        self.snap_stale.clear();
        self.boxes.take();
        self.mark_changed();
    }

    /// Loads the shown map's SDK and asset folders, or keeps what is loaded when it is the same.
    fn show_project(&mut self) {
        if self.loaded_for.as_ref() == Some(&project_key(&self.session)) {
            self.adopt_sdk();
        } else {
            self.load_project(self.session.sdk.clone());
        }
    }

    pub(crate) fn new_now(&mut self, sdk: Option<String>) {
        self.free_tab();
        self.session.sdk.clone_from(&sdk);
        self.prefs.update(|p| p.last_sdk = sdk);
        self.status = "New map".into();
        self.show_project();
        self.map_shown();
    }

    pub(crate) fn open_now(&mut self, path: &Path) {
        if let Err(e) = self.open_file(path) {
            self.status = format!("Cannot open {}: {e}", path.display());
        }
    }

    /// Opens `path` in a tab of its own, or shows the tab it is already open in.
    pub(crate) fn open_file(&mut self, path: &Path) -> Result<(), EngineError> {
        if let Some(id) = self.tab_of(path) {
            self.switch_tab(id);
            self.status = format!("{} is already open", path.display());
            return Ok(());
        }
        let s = Session::open(path)?;
        self.free_tab();
        self.show_opened(s, path);
        Ok(())
    }

    /// Opens `path` in place of the shown map, whose changes are lost.
    pub(crate) fn open_here(&mut self, path: &Path) -> Result<(), EngineError> {
        let s = Session::open(path)?;
        self.clear_tab();
        self.show_opened(s, path);
        Ok(())
    }

    fn show_opened(&mut self, mut s: Session, path: &Path) {
        carry_settings(&self.session, &mut s);
        // Layers are the map's outline, so the tree opens with them unfolded.
        self.expanded = s.map.nodes().filter(|(_, n)| matches!(n.kind, NodeKind::Layer(_))).map(|(id, _)| id).chain([ROOT]).collect();
        self.session = s;
        let autosave = self.autosave_dir().is_some_and(|d| path.starts_with(d));
        if !autosave {
            self.prefs.update(|p| p.push_recent(&path.to_string_lossy()));
        }
        self.status = format!("Opened {}", path.display());
        self.show_project();
        self.map_shown();
        self.frame_pending = true;
    }

    pub(crate) fn switch_tab(&mut self, id: u64) {
        let Some(mut next) = self.tabs.all.iter_mut().find(|t| t.id == id).and_then(|t| t.parked.take()) else { return };
        let graph = self.logic.active;
        let parked = self.park();
        carry_settings(&parked.session, &mut next.session);
        if let Some(t) = self.tabs.all.iter_mut().find(|t| t.id == self.tabs.shown) {
            t.parked = Some(Box::new(parked));
        }
        self.tabs.shown = id;
        let next = *next;
        self.session = next.session;
        for (pane, camera) in self.panes.iter_mut().zip(next.cameras) {
            pane.camera = camera;
        }
        self.expanded = next.expanded;
        self.pointfile = next.pointfile;
        self.recovered = next.recovered;
        self.prefab_cache = next.prefabs;
        self.issues = next.issues;
        self.pivot_point = next.pivot;
        self.logic = next.logic;
        self.logic.active = graph;
        let material = self.session.tex.clone();
        self.show_project();
        self.session.tex = material;
        self.map_shown();
    }

    /// Shows the tab `step` places on, going around at the ends.
    pub(crate) fn step_tab(&mut self, step: isize) {
        let count = self.tabs.all.len();
        let at = self.tabs.all.iter().position(|t| t.id == self.tabs.shown).unwrap_or(0);
        let to = (at as isize + step).rem_euclid(count.max(1) as isize) as usize;
        if let Some(id) = self.tabs.all.get(to).map(|t| t.id) {
            self.switch_tab(id);
        }
    }

    /// Closes a tab, asking first when its map has unsaved changes.
    pub(crate) fn close_tab(&mut self, id: u64) {
        let Some(dirty) = self.open_maps().find(|(i, _)| *i == id).map(|(_, s)| s.is_dirty()) else { return };
        if dirty {
            self.switch_tab(id);
            self.pending = Some(Pending::Close(id));
        } else {
            self.drop_tab(id);
        }
    }

    pub(crate) fn close_shown_tab(&mut self) {
        self.close_tab(self.tabs.shown);
    }

    /// Closes every tab but `keep` and those with unsaved changes.
    fn close_others(&mut self, keep: u64) {
        let (dirty, saved): (Vec<_>, Vec<_>) = self.open_maps().filter(|(id, _)| *id != keep).map(|(id, s)| (id, s.is_dirty())).partition(|(_, d)| *d);
        for (id, _) in saved {
            self.drop_tab(id);
        }
        if !dirty.is_empty() {
            self.status = "Maps with unsaved changes stay open".into();
        }
    }

    /// Closes a tab, losing any changes; the last one leaves a new map on its SDK.
    fn drop_tab(&mut self, id: u64) {
        if id != self.tabs.shown {
            self.tabs.all.retain(|t| t.id != id);
            return;
        }
        self.remove_autosave();
        if self.tabs.all.len() > 1 {
            let at = self.tabs.all.iter().position(|t| t.id == id).unwrap_or(0);
            self.step_tab(if at + 1 < self.tabs.all.len() { 1 } else { -1 });
            self.tabs.all.retain(|t| t.id != id);
        } else {
            let sdk = self.session.sdk.clone();
            self.clear_tab();
            self.new_now(sdk);
        }
    }

    /// Asks about the next map with unsaved changes, and quits once none is left to ask about.
    pub(crate) fn quit_next(&mut self) {
        let asks = |id: u64, s: &Session| s.is_dirty() && !self.tabs.discarded.contains(&id);
        let shown = asks(self.tabs.shown, &self.session).then_some(self.tabs.shown);
        match shown.or_else(|| self.open_maps().find(|(id, s)| asks(*id, s)).map(|(id, _)| id)) {
            Some(id) => {
                self.switch_tab(id);
                self.pending = Some(Pending::Quit);
            }
            None => self.quit_confirmed = true,
        }
    }

    /// Asks what to do with the shown map's changes before it closes.
    pub(crate) fn save_changes_dialog(&mut self, ctx: &egui::Context) {
        let Some(action) = self.pending.take() else { return };
        if let Pending::Close(id) = action {
            self.switch_tab(id);
        }
        let name = map_name(self.session.path.as_deref());
        let mut choice = None;
        egui::Modal::new(egui::Id::new("save-changes")).show(ctx, |ui| {
            ui.heading(format!("Save changes to {name}?"));
            ui.horizontal(|ui| {
                for (label, value) in [("Save", Some(true)), ("Don't Save", Some(false)), ("Cancel", None)] {
                    if ui.button(label).clicked() {
                        choice = Some(value);
                    }
                }
            });
        });
        match (choice, action) {
            (None, _) => self.pending = Some(action),
            (Some(Some(save)), _) if !save || self.save(false) => match action {
                Pending::Close(id) => self.drop_tab(id),
                Pending::Quit => {
                    self.tabs.discarded.insert(self.tabs.shown);
                    self.quit_next();
                }
            },
            _ => {
                self.tabs.discarded.clear();
                self.shader_quit_approved = false;
                self.updates.relaunch = false;
            }
        }
    }

    pub(crate) fn autosave_dir(&self) -> Option<PathBuf> {
        Some(self.data_dir.as_ref()?.join("autosave"))
    }

    pub(crate) fn autosave_path(&self) -> Option<PathBuf> {
        Some(self.autosave_dir()?.join(autosave_name(self.session.path.as_deref(), self.tabs.shown, std::process::id())))
    }

    /// Deletes the shown map's autosave and the one it was recovered from.
    fn remove_autosave(&mut self) {
        for a in self.autosave_path().into_iter().chain(self.recovered.take()) {
            let _ = std::fs::remove_file(a);
        }
    }

    /// Deletes every open map's autosave, as the editor closes.
    pub(crate) fn remove_autosaves(&mut self) {
        self.remove_autosave();
        let Some(dir) = self.autosave_dir() else { return };
        for t in &mut self.tabs.all {
            let Some(p) = &mut t.parked else { continue };
            for a in [dir.join(autosave_name(p.session.path.as_deref(), t.id, std::process::id()))].into_iter().chain(p.recovered.take()) {
                let _ = std::fs::remove_file(a);
            }
        }
    }

    pub(crate) fn autosave(&mut self) {
        let minutes = self.prefs.get().view.autosave_minutes;
        let due = self.last_autosave.elapsed().as_secs() >= u64::from(minutes) * 60;
        if minutes == 0 || !due || !matches!(self.drag, Drag::None) || !self.any_unsaved() {
            return;
        }
        self.last_autosave = Instant::now();
        let Some(dir) = self.autosave_dir() else { return };
        let mut failed = if self.session.is_dirty() { write_autosave(&dir, self.tabs.shown, &self.session).err() } else { None };
        for t in &mut self.tabs.all {
            let Some(p) = t.parked.as_mut().filter(|p| p.session.is_dirty() && !p.autosaved) else { continue };
            match write_autosave(&dir, t.id, &p.session) {
                Ok(()) => p.autosaved = true,
                Err(e) => failed = Some(e),
            }
        }
        if let Some(e) = failed {
            self.status = format!("Autosave failed: {e}");
        }
    }

    /// The open maps as tabs, and a button that starts another.
    pub(crate) fn map_tabs(&mut self, ui: &mut egui::Ui) {
        struct Tab {
            id: u64,
            name: String,
            path: Option<PathBuf>,
            dirty: bool,
        }
        let mut tabs: Vec<Tab> =
            self.open_maps().map(|(id, s)| Tab { id, name: map_name(s.path.as_deref()), path: s.path.clone(), dirty: s.is_dirty() }).collect();
        let mut uses: BTreeMap<String, usize> = BTreeMap::new();
        for t in &tabs {
            *uses.entry(t.name.clone()).or_default() += 1;
        }
        for t in &mut tabs {
            let folder = t.path.as_ref().and_then(|p| p.parent()?.file_name()).map(|f| f.to_string_lossy().into_owned());
            if let Some(folder) = folder.filter(|_| uses.get(&t.name).is_some_and(|n| *n > 1)) {
                t.name = format!("{} ({folder})", t.name);
            }
        }
        let (mut show, mut close, mut others) = (None, None, None);
        ui.spacing_mut().item_spacing.x = 2.0;
        for t in &tabs {
            let on = t.id == self.tabs.shown;
            let short: String = if t.name.chars().count() > MAX_LABEL { t.name.chars().take(MAX_LABEL).chain(['…']).collect() } else { t.name.clone() };
            let text = RichText::new(format!("{}{short}", if t.dirty { "*" } else { "" }));
            let tab = ui.add(crate::icons::selectable(on, Some("map"), if on { text } else { text.color(TEXT_WEAK) }));
            if on && std::mem::take(&mut self.tabs.reveal) {
                tab.scroll_to_me(None);
            }
            if tab.clicked() {
                show = Some(t.id);
            }
            if tab.middle_clicked() {
                close = Some(t.id);
            }
            tab.context_menu(|ui| {
                if ui.add(crate::icons::button(Some("cross_in_square"), "Close")).clicked() {
                    close = Some(t.id);
                }
                if ui.add_enabled(tabs.len() > 1, crate::icons::button(Some("windows"), "Close Others")).clicked() {
                    others = Some(t.id);
                }
                let folder = t.path.as_ref().and_then(|p| p.parent());
                if ui.add_enabled(folder.is_some(), crate::icons::button(Some("folder_open"), "Show in Folder")).clicked()
                    && let Some(Err(e)) = folder.map(crate::sdk_manager::open_folder)
                {
                    self.status = e;
                }
            });
            let tip = t.path.as_ref().map_or("Not saved yet".into(), |p| p.display().to_string());
            tab.on_hover_text(if t.dirty { format!("{tip}\nUnsaved changes") } else { tip });
            if crate::chrome::close_button(ui, &format!("Close {}", t.name)).on_hover_text("Close").clicked() {
                close = Some(t.id);
            }
            ui.add_space(4.0);
        }
        if icon_button(ui, "plus", "New map tab", 20.0, false).on_hover_text("New map").clicked() {
            self.run_action("file.new");
        }
        if let Some(id) = show {
            self.switch_tab(id);
        }
        if let Some(id) = close {
            self.close_tab(id);
        }
        if let Some(id) = others {
            self.close_others(id);
        }
    }

    pub fn save_to_for_test(&mut self, path: &Path) -> Result<(), EngineError> {
        self.save_to(path)
    }

    /// The names of the open maps in tab order and which one shows, for tests.
    pub fn tabs_for_test(&self) -> (Vec<String>, usize) {
        let names = self.open_maps().map(|(_, s)| map_name(s.path.as_deref())).collect();
        (names, self.tabs.all.iter().position(|t| t.id == self.tabs.shown).unwrap_or(0))
    }
}
