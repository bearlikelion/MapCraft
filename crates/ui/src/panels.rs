use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use egui::{Align, Color32, Layout, Rect, RichText};
use mapcraft_engine::{BlendFill, FractalType, HeightNoise, NoiseType, Severity};
use mapcraft_fgd::{EntityClass, Property};
use mapcraft_geom::DVec2;
use mapcraft_map::{
    AntiTile, Axis, Brush, Connection, Cordon, CurveOp, Entity, Face, FaceId, Group, Justify, Layer, Mirror, NodeId, NodeKind, Operation, Path, Prefab,
    PropertyOverride, ROOT,
};

use crate::app::{BottomTab, LeftTab, MapCraftApp};
use crate::chrome::{LINE, MIRROR, TEXT_WEAK, icon_button};
use crate::icons;
use crate::inspect::{self, Action, Change, HeaderButton, Note, Prop, Section, Slot, Title, Val, find_key};
use crate::viewport::Tool;

/// The point entity key naming the model animation Godot plays.
const ANIMATION_KEY: &str = "animation";
/// How that animation repeats: `linear` (the default), `pingpong` or `none`.
const ANIMATION_LOOP_KEY: &str = "animation_loop";

const ROW: f32 = 18.0;

/// What the inspector shows, picked once per frame; the first match wins.
enum InspectorView {
    Material,
    Shape,
    Faces,
    World,
    Entities(Vec<NodeId>),
    Brushes(Vec<NodeId>),
    Layer(NodeId, Layer),
    Group(NodeId, Group),
    Prefab(NodeId, Prefab),
    Path(NodeId, Path),
    Many(Vec<NodeId>),
}

impl InspectorView {
    /// Each node keeps its own scroll position.
    fn salt(&self) -> u64 {
        match self {
            Self::Material => u64::MAX - 3,
            Self::Shape => u64::MAX,
            Self::Faces => u64::MAX - 1,
            Self::World => u64::MAX - 2,
            Self::Entities(ids) | Self::Brushes(ids) | Self::Many(ids) => ids.first().map_or(0, |id| id.0),
            Self::Layer(id, _) | Self::Group(id, _) | Self::Prefab(id, _) | Self::Path(id, _) => id.0,
        }
    }
}

/// Whether none of `ents` sets `p` to something other than its default.
fn at_default(ents: &[(NodeId, Entity)], p: &Property) -> bool {
    ents.iter().all(|(_, e)| find_key(e, &p.name).is_none_or(|(_, v)| p.default.as_deref().is_some_and(|d| inspect::same(v, d))))
}

/// Property edits gathered while the rows draw, applied once they are done.
#[derive(Default)]
struct EntityEdits {
    changes: Vec<(String, Change)>,
    remove: Vec<String>,
    add: Option<String>,
}

impl EntityEdits {
    fn is_empty(&self) -> bool {
        self.changes.is_empty() && self.remove.is_empty() && self.add.is_none()
    }

    /// Applies each change to `e`'s own current-or-default value, under `e`'s own spelling of the key.
    fn apply(&self, e: &mut Entity, class: Option<&EntityClass>) {
        for (key, change) in &self.changes {
            let (spelling, old) = match find_key(e, key) {
                Some((k, v)) => (k.to_string(), v.to_string()),
                None => (key.clone(), class.and_then(|c| c.property(key)).and_then(|p| p.default.clone()).unwrap_or_default()),
            };
            if let Some(new) = change.apply(&old) {
                e.set(spelling, new);
            }
        }
        for key in &self.remove {
            if let Some(k) = find_key(e, key).map(|(k, _)| k.to_string()) {
                e.remove(&k);
            }
        }
        if let Some(key) = &self.add
            && find_key(e, key).is_none()
        {
            e.set(key.clone(), "");
        }
    }
}

/// The Displacement section's Blend fill choice and the numbers each kind takes.
pub(crate) struct BlendFillRows {
    kind: String,
    amount: f64,
    slope: [f64; 2],
    /// The picked faces' lowest and highest Z, filled in when Height is first shown.
    height: Option<[f64; 2]>,
    noise_size: f64,
    seed: u32,
    noise: [f64; 2],
}

impl Default for BlendFillRows {
    fn default() -> Self {
        Self { kind: "value".into(), amount: 100.0, slope: [30.0, 45.0], height: None, noise_size: 256.0, seed: 0, noise: [0.45, 0.55] }
    }
}

impl BlendFillRows {
    fn fill(&self) -> BlendFill {
        let ([sf, st], [nf, nt]) = (self.slope, self.noise);
        match (self.kind.as_str(), self.height) {
            ("slope", _) => BlendFill::Slope { from: sf, to: st },
            ("height", Some([from, to])) => BlendFill::Height { from, to },
            ("noise", _) => BlendFill::Noise { size: self.noise_size, seed: self.seed, from: nf, to: nt },
            _ => BlendFill::Value(self.amount / 100.0),
        }
    }
}

const NOISE_TYPES: [(NoiseType, &str); 6] = [
    (NoiseType::OpenSimplex2, "Simplex"),
    (NoiseType::OpenSimplex2S, "Simplex Smooth"),
    (NoiseType::Cellular, "Cellular"),
    (NoiseType::Perlin, "Perlin"),
    (NoiseType::ValueCubic, "Value Cubic"),
    (NoiseType::Value, "Value"),
];
const FRACTALS: [(FractalType, &str); 4] =
    [(FractalType::None, "None"), (FractalType::FBm, "FBM"), (FractalType::Ridged, "Ridged"), (FractalType::PingPong, "Ping-Pong")];

/// A choice cell for a small enum, matched by its options' labels.
fn pick<T: Copy + PartialEq>(ui: &mut egui::Ui, id: &str, value: &mut T, options: &[(T, &str)]) -> egui::Response {
    let labels: Vec<(&str, &str)> = options.iter().map(|(_, l)| (*l, *l)).collect();
    let mut shown = options.iter().find(|(v, _)| v == value).map_or("", |(_, l)| *l).to_string();
    let r = inspect::choice(ui, egui::Id::new(id), &mut shown, &labels, false);
    if let Some((v, _)) = options.iter().find(|(_, l)| *l == shown) {
        *value = *v;
    }
    r
}

const ANTI_TILE_TIP: &str =
    "Hides repeating textures in the views and in Godot; hex tiling suits rock, sand and grass, not bricks or tiles; Source exports these faces plain";
const ANTI_TILE_OPTIONS: [(&str, &str); 3] = [("", "Off"), ("macro", "Variation"), ("hex", "Hex tiling")];

fn anti_tile_value(mode: AntiTile) -> &'static str {
    match mode {
        AntiTile::Off => "",
        AntiTile::Macro => "macro",
        AntiTile::Hex => "hex",
    }
}

fn anti_tile_of(value: &str) -> AntiTile {
    match value {
        "macro" => AntiTile::Macro,
        "hex" => AntiTile::Hex,
        _ => AntiTile::Off,
    }
}

/// The Anti-tiling row for these faces; returns the mode picked.
fn anti_tile_row(ui: &mut egui::Ui, id: &str, modes: &BTreeSet<AntiTile>, pixelated: bool) -> Option<AntiTile> {
    let mixed = modes.len() > 1;
    let mut value = anti_tile_value(modes.first().copied().unwrap_or_default()).to_string();
    let prop = Prop { label: "Anti-tiling", key: "anti_tile", tip: ANTI_TILE_TIP, val: mixed_val(mixed), ..Default::default() };
    let changed = inspect::row(ui, &prop, |ui| inspect::choice(ui, egui::Id::new(id), &mut value, &ANTI_TILE_OPTIONS, mixed)).changed;
    if pixelated && !mixed && value == "hex" {
        inspect::note(ui, Note::Info, "Pixel textures use Variation instead.");
    }
    changed.then(|| anti_tile_of(&value))
}

#[derive(Default)]
pub(crate) struct FindState {
    query: String,
    replace: String,
    selected_only: bool,
}

#[derive(Default)]
pub(crate) struct TreeSearch {
    text: String,
    /// What the filter lists; everything when empty.
    show: BTreeSet<Show>,
    /// Set by the shortcut; the field takes focus when next drawn.
    pub(crate) focus: bool,
    /// How many times Enter has stepped through the current matches.
    next: usize,
    /// What the search and filter left at an edit, until the map changes.
    hits: Option<(u64, String, BTreeSet<Show>, Rc<TreeHits>)>,
}

impl TreeSearch {
    pub(crate) fn map_changed(&mut self) {
        self.hits = None;
    }
}

/// A node, its depth, and which of its model's nodes it is when it is a mesh.
type TreeRow = (NodeId, usize, Option<usize>);

/// What a search or filter leaves of the scene tree.
#[derive(Default)]
struct TreeHits {
    /// The matches, labeled where the search names what it found them by.
    found: BTreeMap<NodeId, Option<String>>,
    /// The matches and everything they are in.
    shown: BTreeSet<NodeId>,
    rows: Vec<TreeRow>,
}

/// One kind of node the scene tree's filter lists.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Show {
    Brushes,
    Entities,
    Props,
    Lights,
    Groups,
    Prefabs,
    Paths,
    Class(String),
}

static SHOW_KINDS: [(Show, &str, &str); 7] = [
    (Show::Brushes, "cube", "Brushes"),
    (Show::Entities, "diamond", "Entities"),
    (Show::Props, "box", "Props"),
    (Show::Lights, "lightbulb", "Lights"),
    (Show::Groups, "folder", "Groups"),
    (Show::Prefabs, "PackedScene", "Prefabs"),
    (Show::Paths, "itinerary", "Paths"),
];

impl Show {
    fn lists(&self, project: &crate::project::Project, map: &mapcraft_map::Map, id: NodeId, n: &mapcraft_map::Node) -> bool {
        match (self, &n.kind) {
            (Show::Brushes, NodeKind::Brush(_))
            | (Show::Entities, NodeKind::Entity(_))
            | (Show::Prefabs, NodeKind::Prefab(_))
            | (Show::Paths, NodeKind::Path(_)) => true,
            // A terrain's brushes have no rows of their own.
            (Show::Brushes, NodeKind::Group(_)) => map.is_terrain(id),
            (Show::Groups, NodeKind::Group(_)) => !map.is_terrain(id),
            (Show::Props, NodeKind::Entity(e)) => n.children.is_empty() && (e.classname.starts_with("prop") || project.own_model(e).is_some()),
            (Show::Lights, NodeKind::Entity(e)) => e.classname == "light" || e.classname.starts_with("light_"),
            (Show::Class(c), NodeKind::Entity(e)) => e.classname == *c,
            _ => false,
        }
    }
}

/// The Add and Subtract switch of what takes part in a boolean group; the operation it was switched to.
fn boolean_row(ui: &mut egui::Ui, mut op: Option<Operation>) -> Option<Operation> {
    let options = [
        (Some(Operation::Add), "Add", "Fills its shape; what subtracts in the group cuts it"),
        (Some(Operation::Subtract), "Subtract", "Cuts its shape out of what adds in the group and lines the hole with its faces"),
    ];
    let mut switched = false;
    inspect::row(ui, &Prop { label: "Boolean", key: "boolean", tip: "What this does in its boolean group", wide: true, ..Default::default() }, |ui| {
        let mut r = ui.scope(|ui| switched = MapCraftApp::segmented(ui, &mut op, &options)).response;
        if switched {
            r.mark_changed();
        }
        r
    });
    op.filter(|_| switched)
}

impl MapCraftApp {
    /// What the map holds above, and what can go into it below.
    pub(crate) fn left_panel(&mut self, ui: &mut egui::Ui) {
        const LEAST: f32 = 90.0;
        let height = ui.available_height();
        let assets = egui::Panel::bottom("assets").resizable(true).default_size(height * 0.5).size_range(LEAST..=(height - LEAST).max(LEAST));
        assets.frame(egui::Frame::NONE.inner_margin(egui::Margin { top: 6, ..egui::Margin::ZERO })).show(ui, |ui| {
            let tabs = [
                (LeftTab::Maps, "Maps", "panel.maps"),
                (LeftTab::Materials, "Materials", "panel.materials"),
                (LeftTab::Entities, "Entities", "panel.entities"),
                (LeftTab::Models, "Models", "panel.models"),
                (LeftTab::Shaders, "Shaders", "panel.shaders"),
            ];
            // A panel shrinks around what it holds, which changes from tab to tab.
            ui.set_min_height(ui.available_height());
            self.panel_tabs(ui, &tabs, self.asset_tab);
            ui.push_id("assets", |ui| self.panel_content(ui, self.asset_tab));
        });
        let tabs = [(LeftTab::Scene, "Scene", "panel.scene"), (LeftTab::Tags, "Tags", "panel.tags"), (LeftTab::History, "History", "panel.history")];
        self.panel_tabs(ui, &tabs, self.left_tab);
        self.panel_content(ui, self.left_tab);
    }

    fn panel_tabs(&mut self, ui: &mut egui::Ui, tabs: &[(LeftTab, &str, &str)], current: LeftTab) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            for (tab, label, id) in tabs {
                let chord = self.chord(id);
                let tip = if chord.is_empty() { label.to_string() } else { format!("{label}  ({chord})") };
                if icon_button(ui, icons::action_icon(id).unwrap_or("help"), label, 26.0, current == *tab).on_hover_text(tip).clicked() {
                    self.run_action(id);
                }
            }
        });
        ui.separator();
    }

    fn panel_content(&mut self, ui: &mut egui::Ui, tab: LeftTab) {
        match tab {
            LeftTab::Scene => self.scene_tree(ui),
            LeftTab::Tags => self.tags_panel(ui),
            LeftTab::Maps => self.maps_panel(ui),
            LeftTab::Materials => self.material_browser(ui),
            LeftTab::Entities => self.entity_browser(ui),
            LeftTab::Models => self.model_browser(ui),
            LeftTab::Shaders => {
                let errors = self.shader_errors();
                let out = self.shader_editor.shader_list(ui, &mut self.session, &errors);
                self.shader_outcome(out);
            }
            LeftTab::History => self.history_panel(ui),
        }
    }

    /// The latest edits, newest first, each with a button that undoes or redoes it alone.
    fn history_panel(&mut self, ui: &mut egui::Ui) {
        let steps = self.session.history(self.prefs.get().view.history_steps as usize);
        if steps.is_empty() {
            ui.label(RichText::new("No edits yet").color(TEXT_WEAK));
        }
        let mut run = None;
        egui::ScrollArea::vertical().auto_shrink(false).show_rows(ui, 20.0, steps.len(), |ui, range| {
            for step in steps.get(range).unwrap_or_default() {
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled_ui(step.can_undo, |ui| icon_button(ui, "arrow_uturn_up_left", "Undo", 20.0, false))
                        .inner
                        .on_hover_text("Undo this edit alone")
                        .clicked()
                    {
                        run = Some((step.serial, false));
                    }
                    if ui
                        .add_enabled_ui(step.can_redo, |ui| icon_button(ui, "arrow_uturn_up_right", "Redo", 20.0, false))
                        .inner
                        .on_hover_text("Redo this edit")
                        .clicked()
                    {
                        run = Some((step.serial, true));
                    }
                    let text = RichText::new(&step.label);
                    ui.add(egui::Label::new(if step.can_undo { text } else { text.color(TEXT_WEAK).strikethrough() }).truncate());
                });
            }
        });
        if let Some((serial, redo)) = run {
            let done = if redo { self.session.redo_step(serial) } else { self.session.undo_step(serial) };
            if let Err(e) = done {
                self.status = e.to_string();
            }
            self.mark_changed();
        }
    }

    /// The tree's rows, with the model node of an editable prop's mesh rows; with `shown`, only those nodes, all unfolded.
    fn scene_rows(&self, shown: Option<&BTreeSet<NodeId>>) -> Vec<TreeRow> {
        let mut rows = Vec::new();
        let mut stack = vec![(ROOT, 0usize)];
        while let Some((id, depth)) = stack.pop() {
            let Some(n) = self.session.map.get(id) else { continue };
            if shown.is_some_and(|s| !s.contains(&id)) {
                continue;
            }
            rows.push((id, depth, None));
            if shown.is_none()
                && self.expanded.contains(&id)
                && self.editable_children(id)
                && let Some((_, model)) = self.prop_model(id)
            {
                let mut depths: Vec<usize> = Vec::with_capacity(model.nodes.len());
                for (i, node) in model.nodes.iter().enumerate() {
                    let d = node.parent.and_then(|p| depths.get(p)).map_or(depth + 1, |d| d + 1);
                    depths.push(d);
                    rows.push((id, d.min(64), Some(i)));
                }
            }
            if (shown.is_some() || self.expanded.contains(&id)) && depth < 64 && !self.session.map.is_terrain(id) {
                stack.extend(n.children.iter().rev().map(|c| (*c, depth + 1)));
            }
        }
        rows
    }

    /// The picked mesh's changes, edited in place of its prop's keys.
    fn mesh_inspector(&mut self, ui: &mut egui::Ui, id: NodeId, name: &str) {
        if !self.section(ui, &Section { key: "mesh.transform", title: "Mesh", icon: Some(("arrow_axes", TEXT_WEAK)), ..Default::default() }) {
            return;
        }
        let before = self.mesh_edit(id, name);
        let mut edit = before.clone();
        let prop_collision = self.session.map.get(id).and_then(|n| n.kind.entity()?.get("collision").map(str::to_string)).unwrap_or_else(|| "convex".into());
        crate::inspect::weak(ui, name).on_hover_text("Its glTF node; the prop keeps this mesh's changes in its mesh. keys");
        egui::Grid::new("mesh-inspector").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
            ui.label("Origin").on_hover_text("Offset from where the model puts it, in the prop's axes");
            ui.horizontal(|ui| {
                for v in [&mut edit.origin.x, &mut edit.origin.y, &mut edit.origin.z] {
                    crate::inspect::number(ui, egui::DragValue::new(v).speed(1.0).max_decimals(3));
                }
            });
            ui.end_row();
            ui.label("Angles").on_hover_text("Pitch, yaw and roll about its own origin");
            ui.horizontal(|ui| {
                for v in &mut edit.angles {
                    crate::inspect::number(ui, egui::DragValue::new(v).speed(1.0).max_decimals(3).suffix("°"));
                }
            });
            ui.end_row();
            ui.label("Scale");
            crate::inspect::number(ui, egui::DragValue::new(&mut edit.scale).speed(0.01).range(0.001..=1000.0).max_decimals(4));
            ui.end_row();
            ui.label("Visible").on_hover_text("A hidden mesh, and every mesh under it, is neither drawn nor collided with");
            let mut visible = !edit.hidden;
            ui.checkbox(&mut visible, "");
            edit.hidden = !visible;
            ui.end_row();
            ui.label("Collision");
            let inherit = format!("Prop's ({prop_collision})");
            let current = edit.collision.clone().unwrap_or_else(|| inherit.clone());
            egui::ComboBox::from_id_salt("mesh-collision").selected_text(current).show_ui(ui, |ui| {
                ui.selectable_value(&mut edit.collision, None, inherit);
                for (value, label) in [("none", "None"), ("convex", "Convex"), ("trimesh", "Trimesh")] {
                    ui.selectable_value(&mut edit.collision, Some(value.to_string()), label);
                }
            });
            ui.end_row();
        });
        if ui.button("Reset Transform").on_hover_text("Put the mesh back where the model has it").clicked() {
            edit = mapcraft_map::mesh_edit::MeshEdit { hidden: edit.hidden, collision: edit.collision.clone(), ..Default::default() };
        }
        if edit != before {
            let dragging = ui.input(|i| i.pointer.any_down());
            self.set_mesh_edit(id, name, &edit, dragging.then_some("mesh-inspector"));
        }
    }

    /// A row for mesh `node` of editable prop `id`; returns the mesh's name and whether its eye was clicked rather than the row.
    fn mesh_row(&self, ui: &mut egui::Ui, id: NodeId, node: usize, depth: usize) -> Option<(NodeId, String, bool)> {
        let (e, model) = self.prop_model(id)?;
        let mesh = model.nodes.get(node)?;
        let edits = mapcraft_map::mesh_edit::mesh_edits(&e);
        let hidden = std::iter::successors(Some(node), |i| model.nodes.get(*i)?.parent)
            .any(|i| model.nodes.get(i).and_then(|n| edits.get(&n.name)).is_some_and(|ed| ed.hidden));
        let selected = self.picked_mesh.as_ref().is_some_and(|(p, n)| *p == id && *n == mesh.name);
        let (row, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), ROW), egui::Sense::click());
        resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, selected, mesh.name.clone()));
        let painter = ui.painter_at(row);
        if selected {
            painter.rect_filled(row.shrink2(egui::vec2(0.0, 0.5)), 3.0, crate::chrome::TOGGLED);
        } else if resp.hovered() {
            painter.rect_filled(row, 3.0, crate::chrome::WIDGET);
        }
        let icon = Rect::from_min_size(egui::pos2(row.left() + 18.0 + depth as f32 * 14.0, row.top()), egui::vec2(16.0, ROW));
        let weak = if hidden { crate::chrome::TEXT_WEAK.gamma_multiply(0.6) } else { crate::chrome::TEXT_WEAK };
        icons::paint(ui, if mesh.mesh { "cube" } else { "folder" }, icon, icons::SIZE, weak);
        let eye = Rect::from_min_size(egui::pos2(row.right() - 24.0, row.top()), egui::vec2(20.0, ROW));
        let r = ui.interact(eye, ui.id().with(("mesh-eye", id.0, node)), egui::Sense::click());
        icons::paint(ui, if hidden { "eye_closed" } else { "eye" }, eye, 14.0, if r.hovered() { crate::chrome::TEXT } else { weak });
        let text = Rect::from_min_max(egui::pos2(icon.right() + 4.0, row.top()), egui::pos2(eye.left() - 2.0, row.bottom()));
        let color = if hidden { crate::chrome::TEXT_WEAK.gamma_multiply(0.7) } else { crate::chrome::TEXT };
        ui.painter_at(text).text(
            egui::pos2(text.left(), text.center().y),
            egui::Align2::LEFT_CENTER,
            &mesh.name,
            egui::TextStyle::Body.resolve(ui.style()),
            color,
        );
        if r.on_hover_text(if hidden { "Show, with collision" } else { "Hide, with its collision" }).clicked() {
            return Some((id, mesh.name.clone(), true));
        }
        resp.clicked().then(|| (id, mesh.name.clone(), false))
    }

    /// The selected nodes without those inside another selected node, in tree order.
    fn dragged_selection(&self, rows: &[TreeRow]) -> Vec<NodeId> {
        let sel = &self.session.selection;
        let mut ids: Vec<NodeId> = sel.iter().copied().filter(|id| *id != ROOT && !self.session.map.ancestors(*id).iter().any(|a| sel.contains(a))).collect();
        ids.sort_by_key(|id| rows.iter().position(|(r, _, _)| r == id).unwrap_or(usize::MAX));
        ids
    }

    /// Where the dragged rows land when dropped at `f` (0 top, 1 bottom) of `id`'s row: the
    /// parent, the index among its children, and whether they go inside `id`; `unfolded` when its children show below it.
    fn drop_target(&self, id: NodeId, f: f32, unfolded: bool) -> Option<(NodeId, usize, bool)> {
        let map = &self.session.map;
        let n = map.get(id)?;
        if self.tree_drag.contains(&id) || map.ancestors(id).iter().any(|a| self.tree_drag.contains(a)) {
            return None;
        }
        let fits = |parent: &mapcraft_map::Node| {
            !matches!(&parent.kind, NodeKind::Group(g) if g.generator.is_some() || g.curve.is_some())
                && self.tree_drag.iter().all(|d| map.get(*d).is_some_and(|dn| parent.kind.can_contain(&dn.kind)))
        };
        if fits(n) {
            // Below an unfolded row is above its first child.
            if unfolded && f >= 0.75 {
                return Some((id, 0, false));
            }
            if id == ROOT || (0.25..0.75).contains(&f) {
                return Some((id, n.children.len(), true));
            }
        }
        let parent = n.parent?;
        let siblings = map.get(parent)?;
        let at = siblings.children.iter().position(|c| *c == id)?;
        fits(siblings).then_some((parent, if f < 0.5 { at } else { at + 1 }, false))
    }

    /// What the scene tree lists: kinds of nodes, and the entity classes in the map.
    fn tree_filter_menu(&mut self, ui: &mut egui::Ui) {
        let show = &mut self.tree_search.show;
        if ui.add_enabled(!show.is_empty(), icons::button(None, "Show Everything")).clicked() {
            show.clear();
        }
        ui.separator();
        let mut classes: BTreeSet<String> =
            self.session.map.nodes().filter_map(|(_, n)| if let NodeKind::Entity(e) = &n.kind { Some(e.classname.clone()) } else { None }).collect();
        classes.extend(show.iter().filter_map(|s| if let Show::Class(c) = s { Some(c.clone()) } else { None }));
        let mut toggled = None;
        egui::ScrollArea::vertical().max_height(480.0).show(ui, |ui| {
            for (kind, icon, label) in &SHOW_KINDS {
                if ui.add(icons::check_item(show.contains(kind), Some(icon), label)).clicked() {
                    toggled = Some(kind.clone());
                }
            }
            if !classes.is_empty() {
                ui.separator();
            }
            for class in classes {
                let kind = Show::Class(class.clone());
                if ui.add(icons::check_item(show.contains(&kind), Some("diamond"), &class)).clicked() {
                    toggled = Some(kind);
                }
            }
        });
        if let Some(kind) = toggled
            && !show.remove(&kind)
        {
            show.insert(kind);
        }
    }

    /// What the lowercase `query` and the filter leave of the tree.
    fn tree_hits(&mut self, query: &str) -> Rc<TreeHits> {
        let serial = self.session.current_serial();
        if let Some((at, q, show, hits)) = &self.tree_search.hits
            && (*at, q.as_str(), show) == (serial, query, &self.tree_search.show)
        {
            return hits.clone();
        }
        let (map, show) = (&self.session.map, &self.tree_search.show);
        let listed = map.nodes().filter(|(id, n)| show.is_empty() || show.iter().any(|s| s.lists(&self.project, map, *id, n)));
        let found: BTreeMap<NodeId, Option<String>> =
            listed.filter_map(|(id, n)| Some((id, if query.is_empty() { None } else { Some(search_label(&n.kind, query)?) }))).collect();
        let mut shown = BTreeSet::new();
        for id in found.keys() {
            let mut at = Some(*id);
            while let Some(a) = at
                && shown.insert(a)
            {
                at = map.get(a).and_then(|n| n.parent);
            }
        }
        let rows = self.scene_rows(Some(&shown));
        let hits = Rc::new(TreeHits { found, shown, rows });
        self.tree_search.hits = Some((serial, query.into(), show.clone(), hits.clone()));
        hits
    }

    fn scene_tree(&mut self, ui: &mut egui::Ui) {
        let mut enter = false;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            if icon_button(ui, "plus", "New Layer", 22.0, false).on_hover_text(format!("New Layer  ({})", self.chord("layer.new"))).clicked() {
                self.run_action("layer.new");
            }
            let group = ui.add_enabled_ui(!self.session.selection.is_empty(), |ui| icon_button(ui, "Group", "Group", 22.0, false)).inner;
            if group.on_hover_text(format!("Group the selection  ({})", self.chord("tools.group"))).clicked() {
                self.run_command("tools.group");
            }
            let filter = icon_button(ui, "filter", "Filter", 22.0, !self.tree_search.show.is_empty());
            let filter = filter.on_hover_text("List only brushes, props, lights or the entity classes you pick");
            egui::Popup::menu(&filter).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| self.tree_filter_menu(ui));
            ui.spacing_mut().text_edit_width = f32::INFINITY;
            let tip = format!(
                "Name, class, targetname, model or material; Enter steps through the matches, Down leaves the box  ({})",
                self.chord("panel.scene_search")
            );
            let r = search_field(ui, &mut self.tree_search.text, "Search").on_hover_text(tip);
            if std::mem::take(&mut self.tree_search.focus) {
                let mut state = egui::text_edit::TextEditState::load(ui.ctx(), r.id).unwrap_or_default();
                let all = egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(self.tree_search.text.chars().count()));
                state.cursor.set_char_range(Some(all));
                state.store(ui.ctx(), r.id);
                r.request_focus();
            }
            let input = |k| ui.input(|i| i.key_pressed(k));
            if (r.has_focus() || r.lost_focus()) && input(egui::Key::Escape) {
                self.tree_search.text.clear();
                self.tree_revealed.clear();
                r.surrender_focus();
            }
            if r.has_focus() && input(egui::Key::ArrowDown) {
                r.surrender_focus();
            }
            if r.lost_focus() && input(egui::Key::Enter) {
                enter = true;
                r.request_focus();
            }
            // Escape stays with the box instead of reaching the editor's own Escape.
            ui.memory_mut(|m| m.set_focus_lock_filter(r.id, egui::EventFilter { escape: true, horizontal_arrows: true, vertical_arrows: true, tab: false }));
            if r.changed() {
                self.tree_search.next = 0;
                if self.tree_search.text.trim().is_empty() {
                    self.tree_revealed.clear();
                }
            }
        });
        let query = self.tree_search.text.trim().to_lowercase();
        let filtered = !query.is_empty() || !self.tree_search.show.is_empty();
        let hits = if filtered { self.tree_hits(&query) } else { Rc::default() };
        let (found, shown) = (&hits.found, filtered.then_some(&hits.shown));
        let reveal = self.session.selection != self.tree_revealed;
        if reveal {
            for id in &self.session.selection {
                self.expanded.extend(self.session.map.ancestors(*id));
            }
            self.tree_revealed = self.session.selection.clone();
        }
        let all = if filtered { Vec::new() } else { self.scene_rows(None) };
        let rows: &[TreeRow] = if filtered { &hits.rows } else { &all };
        if shown.is_some() && rows.is_empty() {
            ui.label(RichText::new("Nothing matches").color(crate::chrome::TEXT_WEAK));
        }
        let mut action: Option<(NodeId, &'static str)> = None;
        let world_shown = matches!(self.inspector_view(), InspectorView::World);
        let mut mesh_action: Option<(NodeId, String, bool)> = None;
        if enter {
            let matches: Vec<NodeId> = rows.iter().filter(|r| r.2.is_none()).map(|(id, _, _)| *id).filter(|id| found.contains_key(id)).collect();
            if let Some(i) = self.tree_search.next.checked_rem(matches.len())
                && let Some(id) = matches.get(i)
            {
                self.status = format!("Match {} of {}", i + 1, matches.len());
                self.tree_search.next += 1;
                action = Some((*id, "frame"));
            }
        }
        let mut drop: Option<(NodeId, usize)> = None;
        let mut renamed: Option<bool> = None;
        let mut renaming = false;
        let pointer = ui.input(|i| i.pointer.latest_pos());
        let mut scroll = egui::ScrollArea::vertical().auto_shrink(false);
        let (offset, height) = self.tree_view;
        if reveal && let Some(i) = rows.iter().position(|(id, _, _)| self.session.selection.contains(id)) {
            let y = i as f32 * ROW;
            if y < offset || y + ROW > offset + height {
                scroll = scroll.vertical_scroll_offset((y - height / 3.0).max(0.0));
            }
        }
        ui.spacing_mut().item_spacing.y = 0.0;
        let out = scroll.show_rows(ui, ROW, rows.len(), |ui, range| {
            let view = ui.clip_rect();
            let pointer = pointer.filter(|p| view.contains(*p));
            if !self.tree_drag.is_empty()
                && let Some(p) = pointer
            {
                // egui's ScrollArea ignores the wheel while anything is dragged.
                let wheel = ui.input_mut(|i| std::mem::take(&mut i.smooth_scroll_delta.y));
                let edge = ROW * 1.5;
                let near = ((view.top() + edge - p.y).max(0.0) - (p.y - view.bottom() + edge).max(0.0)) / edge;
                let auto = near.clamp(-1.0, 1.0) * 600.0 * ui.input(|i| i.stable_dt);
                if wheel != 0.0 || auto != 0.0 {
                    ui.scroll_with_delta_animation(egui::vec2(0.0, wheel + auto), egui::style::ScrollAnimation::none());
                }
                if auto != 0.0 {
                    ui.ctx().request_repaint();
                }
            }
            for &(id, depth, mesh) in rows.get(range).unwrap_or_default() {
                if let Some(node) = mesh {
                    if let Some(picked) = self.mesh_row(ui, id, node, depth) {
                        mesh_action = Some(picked);
                    }
                    continue;
                }
                let Some(n) = self.session.map.get(id) else { continue };
                let hit = found.get(&id);
                let label = hit.cloned().flatten().unwrap_or_else(|| n.kind.label());
                let terrain = self.session.map.is_terrain(id);
                let selected = self.session.selection.contains(&id)
                    || (id == ROOT && world_shown)
                    || (terrain && n.children.iter().any(|c| self.session.selection.contains(c)));
                let (row, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), ROW), egui::Sense::click_and_drag());
                resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, selected, label.clone()));
                let painter = ui.painter_at(row);
                if selected {
                    painter.rect_filled(row.shrink2(egui::vec2(0.0, 0.5)), 3.0, crate::chrome::TOGGLED);
                } else if resp.hovered() {
                    painter.rect_filled(row, 3.0, crate::chrome::WIDGET);
                }

                let chevron = Rect::from_min_size(egui::pos2(row.left() + 2.0 + depth as f32 * 14.0, row.top()), egui::vec2(16.0, ROW));
                let meshes = shown.is_none() && n.children.is_empty() && self.editable_children(id) && self.prop_model(id).is_some();
                let kids = !n.children.is_empty() && !terrain;
                let unfolded = match shown {
                    Some(s) => kids && n.children.iter().any(|c| s.contains(c)),
                    None => self.expanded.contains(&id) && (kids || meshes),
                };
                if shown.is_some() && unfolded {
                    crate::chrome::chevron(&painter, chevron, crate::chrome::TEXT_WEAK, true);
                } else if shown.is_none() && (kids || meshes) {
                    let r = ui.interact(chevron, ui.id().with(("tree-chevron", id.0)), egui::Sense::click());
                    let c = if r.hovered() { crate::chrome::TEXT } else { crate::chrome::TEXT_WEAK };
                    crate::chrome::chevron(&painter, chevron, c, unfolded);
                    if r.clicked() {
                        action = Some((id, "toggle"));
                    }
                }
                let icon = Rect::from_min_size(egui::pos2(chevron.right(), row.top()), egui::vec2(16.0, ROW));
                let (name, tint) = if terrain { icons::TERRAIN } else { inspect::node_icon_for(&self.project, &n.kind) };
                icons::paint(ui, name, icon, icons::SIZE, if n.hidden { tint.gamma_multiply(0.5) } else { tint });

                let eye = Rect::from_min_size(egui::pos2(row.right() - 24.0, row.top()), egui::vec2(20.0, ROW));
                if id != ROOT {
                    let r = ui.interact(eye, ui.id().with(("tree-eye", id.0)), egui::Sense::click());
                    r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, if n.hidden { "Show node" } else { "Hide node" }));
                    let c = if r.hovered() {
                        crate::chrome::TEXT
                    } else if n.hidden {
                        crate::chrome::TEXT_WEAK.gamma_multiply(0.6)
                    } else {
                        crate::chrome::TEXT_WEAK
                    };
                    icons::paint(ui, if n.hidden { "eye_closed" } else { "eye" }, eye, 14.0, c);
                    if r.on_hover_text(if n.hidden { "Show" } else { "Hide" }).clicked() {
                        action = Some((id, "visibility"));
                    }
                }

                let color = if self.session.active_parent == id {
                    crate::chrome::ACCENT
                } else if n.hidden {
                    crate::chrome::TEXT_WEAK.gamma_multiply(0.7)
                } else if shown.is_some() {
                    if hit.is_some() { crate::chrome::TEXT } else { crate::chrome::TEXT_WEAK }
                } else if matches!(n.kind, NodeKind::Brush(_)) {
                    crate::chrome::TEXT_WEAK
                } else {
                    crate::chrome::TEXT
                };
                let text_area = Rect::from_min_max(egui::pos2(icon.right() + 4.0, row.top()), egui::pos2(eye.left() - 2.0, row.bottom()));
                if let Some((_, name, focus)) = self.tree_rename.as_mut().filter(|r| r.0 == id) {
                    renaming = true;
                    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(text_area).layout(egui::Layout::left_to_right(egui::Align::Center)));
                    let r = child.add(egui::TextEdit::singleline(name).id(ui.id().with(("tree-rename", id.0))).desired_width(f32::INFINITY));
                    if std::mem::take(focus) {
                        let mut state = egui::text_edit::TextEditState::load(ui.ctx(), r.id).unwrap_or_default();
                        let all = egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(name.chars().count()));
                        state.cursor.set_char_range(Some(all));
                        state.store(ui.ctx(), r.id);
                        r.request_focus();
                    }
                    // Escape stays with the field instead of reaching the editor's own Escape.
                    ui.memory_mut(|m| {
                        m.set_focus_lock_filter(r.id, egui::EventFilter { escape: true, horizontal_arrows: true, vertical_arrows: true, tab: false })
                    });
                    if (r.has_focus() || r.lost_focus()) && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                        r.surrender_focus();
                        renamed = Some(false);
                    } else if r.lost_focus() {
                        renamed = Some(true);
                    }
                    continue;
                }
                let font = egui::TextStyle::Body.resolve(ui.style());
                let mut job = highlight(&label, if hit.is_some() { &query } else { "" }, font.clone(), color);
                // A brush has no name, so the material most of its faces show tells it apart.
                if let (NodeKind::Brush(b), None | Some(None)) = (&n.kind, hit) {
                    let most = b.faces.iter().max_by_key(|f| b.faces.iter().filter(|o| o.material == f.material).count());
                    let name = most.and_then(|f| f.material.rsplit('/').next()).unwrap_or_default();
                    job.append(name, 8.0, egui::TextFormat::simple(font, color.gamma_multiply(0.7)));
                }
                let galley = ui.fonts_mut(|f| f.layout_job(job));
                ui.painter_at(text_area).galley(egui::pos2(text_area.left(), text_area.center().y - galley.size().y / 2.0), galley, color);

                if resp.clicked() {
                    let m = ui.input(|i| i.modifiers);
                    action = Some((
                        id,
                        if m.shift {
                            "range-select"
                        } else if m.command {
                            "toggle-select"
                        } else {
                            "select"
                        },
                    ));
                }
                if resp.drag_started() && id != ROOT {
                    self.tree_drag = if selected { self.dragged_selection(rows) } else { vec![id] };
                }
                if !self.tree_drag.is_empty()
                    && let Some(p) = pointer.filter(|p| row.contains(*p))
                    && let Some((target, index, into)) = self.drop_target(id, (p.y - row.top()) / ROW, unfolded)
                {
                    let x = row.left() + 18.0 + depth as f32 * 14.0;
                    let stroke = egui::Stroke::new(2.0, crate::chrome::ACCENT);
                    if into {
                        painter.rect_stroke(row.shrink(1.0), 3.0, stroke, egui::StrokeKind::Inside);
                    } else {
                        let y = if (p.y - row.top()) / ROW < 0.5 { row.top() } else { row.bottom() };
                        painter.line_segment([egui::pos2(x, y), egui::pos2(row.right(), y)], stroke);
                    }
                    drop = Some((target, index));
                }
                if resp.double_clicked() {
                    let on_name = matches!(n.kind, NodeKind::Layer(_)) && resp.interact_pointer_pos().is_some_and(|p| text_area.contains(p));
                    action = Some((id, if on_name { "rename" } else { "frame" }));
                }
                let container = matches!(n.kind, NodeKind::World(_) | NodeKind::Layer(_) | NodeKind::Group(_));
                resp.context_menu(|ui| {
                    if container && ui.add(icons::button(Some("thumbtack"), "New objects go here")).clicked() {
                        action = Some((id, "activate"));
                    }
                    if self.prop_model(id).is_some() {
                        let item = icons::check_item(self.editable_children(id), Some("mesh_polygon"), "Editable Children");
                        if ui.add(item).on_hover_text("List the model's meshes here to move, hide or collide each one").clicked() {
                            action = Some((id, "editable"));
                        }
                    }
                    self.zone_menu(ui, Some(id));
                    ui.separator();
                    let items = [
                        ("cut", "edit.cut", "Cut"),
                        ("copy", "edit.copy", "Copy"),
                        ("paste", "edit.paste", "Paste"),
                        ("duplicate", "edit.duplicate", "Duplicate"),
                    ];
                    for (what, act, label) in items {
                        let item = icons::action_button(act, label).shortcut_text(icons::chord_text(self.chord(act)));
                        if (id != ROOT || what == "paste") && ui.add(item).clicked() {
                            action = Some((id, what));
                        }
                    }
                    if id != ROOT && ui.add(icons::button(Some("trash_can"), "Delete")).clicked() {
                        action = Some((id, "delete"));
                    }
                });
            }
        });
        self.tree_view = (out.state.offset.y, out.inner_rect.height());
        if let Some((id, name, _)) = self.tree_rename.take_if(|_| renamed.is_some() || !renaming)
            && renamed != Some(false)
        {
            self.rename_node(id, name.trim());
        }
        if !self.tree_drag.is_empty() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
            if !ui.input(|i| i.pointer.primary_down()) {
                let ids = std::mem::take(&mut self.tree_drag);
                if let Some((parent, index)) = drop {
                    if let Err(e) = self.session.move_nodes(&ids, parent, index) {
                        self.status = e.to_string();
                    }
                    self.expanded.insert(parent);
                    self.mark_changed();
                }
            }
        }
        if let Some((id, name, eye)) = mesh_action {
            if eye {
                let mut edit = self.mesh_edit(id, &name);
                edit.hidden = !edit.hidden;
                self.set_mesh_edit(id, &name, &edit, None);
            } else {
                self.select_mesh(id, &name);
                self.mark_changed();
            }
            return;
        }
        let Some((id, what)) = action else { return };
        match what {
            "editable" => self.toggle_editable_children(id),
            "toggle" => {
                let open = !self.expanded.contains(&id);
                let ids = if ui.input(|i| i.modifiers.shift) { self.session.map.subtree(id) } else { vec![id] };
                for n in ids.into_iter().filter(|n| *n == id || self.session.map.get(*n).is_some_and(|x| !x.children.is_empty())) {
                    if open {
                        self.expanded.insert(n);
                    } else {
                        self.expanded.remove(&n);
                    }
                }
            }
            "visibility" => {
                let hidden = self.session.map.get(id).is_some_and(|n| n.hidden);
                let selected = &self.session.selection;
                let ids: Vec<NodeId> = if selected.contains(&id) { selected.iter().copied().collect() } else { vec![id] };
                if let Err(e) = self.session.set_hidden(&ids, !hidden) {
                    self.status = e.to_string();
                }
            }
            "select" => {
                // The world is shown with nothing selected: selecting it would take every brush along.
                self.session.selection = BTreeSet::from_iter((id != ROOT).then_some(id));
                self.tree_anchor = Some(id);
            }
            "toggle-select" => {
                if id != ROOT && !self.session.selection.remove(&id) {
                    self.session.selection.insert(id);
                }
                self.tree_anchor = Some(id);
            }
            "range-select" => {
                let at = |n: NodeId| rows.iter().position(|r| r.0 == n && r.2.is_none());
                let to = at(id).unwrap_or(0);
                let from =
                    self.tree_anchor.and_then(at).or_else(|| rows.iter().position(|r| r.2.is_none() && self.session.selection.contains(&r.0))).unwrap_or(to);
                if !ui.input(|i| i.modifiers.command) {
                    self.session.selection.clear();
                }
                let range = rows.get(from.min(to)..=from.max(to)).unwrap_or_default();
                // The groups that only lead to a match would take everything in them along.
                let listed = |id: &NodeId| *id != ROOT && (!filtered || found.contains_key(id));
                self.session.selection.extend(range.iter().filter(|r| r.2.is_none()).map(|r| r.0).filter(listed));
                self.tree_revealed = self.session.selection.clone();
            }
            "frame" if id == ROOT => {
                self.session.selection.clear();
                self.frame_all();
            }
            "frame" => {
                self.session.selection = BTreeSet::from([id]);
                self.frame_selection();
            }
            "activate" => self.session.active_parent = id,
            "rename" => self.rename_in_tree(Some(id)),
            "delete" => {
                self.session.selection = BTreeSet::from([id]);
                self.run_command("edit.delete");
            }
            "paste" => self.ask_paste(Some(id), false),
            "cut" | "copy" | "duplicate" => {
                if !self.session.selection.contains(&id) {
                    self.session.selection = BTreeSet::from([id]);
                }
                self.run_action(&format!("edit.{what}"));
            }
            _ => {}
        }
        self.mark_changed();
    }

    /// Puts a name field on the scene tree row of `id` when it is a layer or group.
    pub(crate) fn rename_in_tree(&mut self, id: Option<NodeId>) {
        let name = match id.and_then(|id| self.session.map.get(id)).map(|n| &n.kind) {
            Some(NodeKind::Layer(l)) => l.name.clone(),
            Some(NodeKind::Group(g)) => g.name.clone(),
            _ => {
                self.status = "Select one layer or group to rename".into();
                return;
            }
        };
        self.left_tab = LeftTab::Scene;
        self.tree_revealed.clear();
        self.tree_rename = id.map(|id| (id, name, true));
    }

    /// Gives a layer or group a new name; an empty or unchanged one keeps the old.
    fn rename_node(&mut self, id: NodeId, name: &str) {
        let (kind, label) = match self.session.map.get(id).map(|n| &n.kind) {
            Some(NodeKind::Layer(l)) if !name.is_empty() && l.name != name => (NodeKind::Layer(Layer { name: name.to_string(), ..l.clone() }), "Rename layer"),
            Some(NodeKind::Group(g)) if !name.is_empty() && g.name != name => (NodeKind::Group(Group { name: name.to_string(), ..g.clone() }), "Rename group"),
            _ => return,
        };
        self.set_kind(id, kind, label);
    }

    /// The FGD's `@AutoVisGroup` sets, which follow entity classes and are not stored in the map.
    fn auto_tags(&mut self, ui: &mut egui::Ui) {
        let mut parents: Vec<(String, Vec<(String, Vec<String>)>)> = Vec::new();
        for g in &self.project.game.auto_visgroups {
            match parents.iter_mut().find(|(p, _)| *p == g.name) {
                Some((_, children)) => children.extend(g.children.iter().cloned()),
                None => parents.push((g.name.clone(), g.children.clone())),
            }
        }
        if parents.is_empty() {
            return;
        }
        ui.separator();
        ui.label(RichText::new("Auto tags").strong());
        let mut action = None;
        for (parent, children) in &parents {
            ui.collapsing(parent, |ui| {
                for (name, classes) in children {
                    let members = mapcraft_engine::entities_of(&self.session.map, classes);
                    if members.is_empty() {
                        continue;
                    }
                    let shown = !members.iter().all(|id| self.session.map.get(*id).is_some_and(|n| n.hidden));
                    ui.horizontal(|ui| {
                        if visibility_toggle(ui, shown).on_hover_text(if shown { "Hide them" } else { "Show them" }).clicked() {
                            action = Some((members.clone(), Some(shown)));
                        }
                        ui.label(name).on_hover_text(classes.join(", "));
                        ui.label(RichText::new(members.len().to_string()).weak());
                        if icon_button(ui, "cursor", "Select", 20.0, false).on_hover_text("Select them").clicked() {
                            action = Some((members.clone(), None));
                        }
                    });
                }
            });
        }
        match action {
            Some((ids, Some(hidden))) => {
                if let Err(e) = self.session.set_hidden(&ids, hidden) {
                    self.status = e.to_string();
                }
                self.mark_changed();
            }
            Some((ids, None)) => {
                self.session.selection = ids.into_iter().filter(|id| self.session.map.get(*id).is_some_and(|n| !n.locked && !n.hidden)).collect()
            }
            None => {}
        }
    }

    fn tags_panel(&mut self, ui: &mut egui::Ui) {
        let any = !self.session.selection.is_empty();
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut self.tag_name).hint_text("New tag").desired_width(120.0));
            if ui.add_enabled(any, icons::button(Some("plus"), "Tag selection")).clicked() {
                let name = if self.tag_name.trim().is_empty() { format!("Tag {}", self.session.map.tags.len() + 1) } else { self.tag_name.trim().to_string() };
                if let Err(e) = self.session.create_tag(&name) {
                    self.status = e.to_string();
                }
                self.tag_name.clear();
                self.mark_changed();
            }
        });
        let mut tags = self.session.map.tags.clone();
        let (mut edit, mut remove, mut select, mut membership) = (None, None, None, None);
        egui::Grid::new("tags").num_columns(2).striped(true).show(ui, |ui| {
            for (i, t) in tags.iter_mut().enumerate() {
                let count = self.session.map.nodes().filter(|(_, n)| n.tags.contains(&t.id)).count();
                if visibility_toggle(ui, !t.hidden).on_hover_text("Show or hide everything with this tag").clicked() {
                    t.hidden = !t.hidden;
                    edit = Some(if t.hidden { "Hide tag" } else { "Show tag" });
                }
                ui.horizontal(|ui| {
                    if ui.add(egui::TextEdit::singleline(&mut t.name).desired_width(110.0)).changed() {
                        edit = Some("Rename tag");
                    }
                    ui.label(RichText::new(count.to_string()).weak());
                    ui.spacing_mut().item_spacing.x = 2.0;
                    if icon_button(ui, "cursor", "Select", 20.0, false).on_hover_text("Select everything with this tag").clicked() {
                        select = Some(t.id);
                    }
                    let add = ui.add_enabled_ui(any, |ui| icon_button(ui, "plus_sign_in_square", "Add the selection", 20.0, false)).inner;
                    if add.on_hover_text("Add the selection").clicked() {
                        membership = Some((t.id, true));
                    }
                    let take = ui.add_enabled_ui(any, |ui| icon_button(ui, "dash_in_square", "Take the selection out", 20.0, false)).inner;
                    if take.on_hover_text("Take the selection out").clicked() {
                        membership = Some((t.id, false));
                    }
                    if icon_button(ui, "trash_can", "Delete the tag", 20.0, false).on_hover_text("Delete the tag").clicked() {
                        remove = Some(i);
                    }
                });
                ui.end_row();
            }
        });
        if let Some(i) = remove {
            tags.remove(i);
            edit = Some("Delete tag");
        }
        let result = match (edit, select, membership) {
            (Some(label), _, _) => self.session.edit_tags(tags, label),
            (_, Some(t), _) => {
                self.session.select_tag(t);
                Ok(())
            }
            (_, _, Some((t, add))) => self.session.tag_selection(t, add),
            _ => Ok(()),
        };
        if edit.is_some() || select.is_some() || membership.is_some() {
            if let Err(e) = result {
                self.status = e.to_string();
            }
            self.mark_changed();
        }
        self.auto_tags(ui);

        ui.separator();
        ui.label(RichText::new("Cordons").strong());
        ui.label(RichText::new("While a cordon is on, only what touches it is shown and compiled.").weak().small());
        let mut cordons = self.session.map.cordons.clone();
        let bounds = self.selection_bounds();
        let mut label = None;
        if ui.add_enabled(bounds.is_some(), icons::button(Some("selection_square"), "New cordon around selection")).clicked()
            && let Some(b) = bounds
        {
            cordons.push(Cordon { name: format!("Cordon {}", cordons.len() + 1), bounds: b, active: true });
            label = Some("Add cordon");
        }
        let mut remove = None;
        for (i, c) in cordons.iter_mut().enumerate() {
            ui.push_id(("cordon", i), |ui| {
                ui.horizontal(|ui| {
                    if ui.checkbox(&mut c.active, "").changed() {
                        label = Some(if c.active { "Turn cordon on" } else { "Turn cordon off" });
                    }
                    if ui.add(egui::TextEdit::singleline(&mut c.name).desired_width(110.0)).changed() {
                        label = Some("Rename cordon");
                    }
                    let fit = ui.add_enabled_ui(bounds.is_some(), |ui| icon_button(ui, "CenterView", "Fit", 20.0, false)).inner;
                    if fit.on_hover_text("Fit to the selection").clicked()
                        && let Some(b) = bounds
                    {
                        c.bounds = b;
                        label = Some("Fit cordon");
                    }
                    if icon_button(ui, "trash_can", "Delete the cordon", 20.0, false).on_hover_text("Delete the cordon").clicked() {
                        remove = Some(i);
                    }
                });
            });
        }
        if let Some(i) = remove {
            cordons.remove(i);
            label = Some("Delete cordon");
        }
        if let Some(l) = label {
            self.session.edit_cordons(cordons, l);
            self.mark_changed();
        }
    }

    fn shader_section(&mut self, ui: &mut egui::Ui, ids: &[NodeId]) {
        if self.section(ui, &Section { key: "shader", title: "Shader", icon: Some(("code", TEXT_WEAK)), ..Default::default() }) {
            self.shader_actions(ui, ids);
        }
    }

    /// Add, edit and remove the embedded Godot shaders of `ids`, as the selection's shader commands reach them.
    fn shader_actions(&mut self, ui: &mut egui::Ui, ids: &[NodeId]) {
        let shaded: Vec<NodeId> = ids.iter().copied().filter(|id| self.session.map.get(*id).is_some_and(|n| n.shader.is_some())).collect();
        let sky = ids == [ROOT];
        let items = [
            Action {
                icon: "plus",
                label: if sky { "Add sky shader" } else { "Add shader" },
                tip: "Embed a Godot shader in the map, drawn live in the 3D views",
                enabled: shaded.len() < ids.len(),
            },
            Action {
                icon: "pencil",
                label: "Edit shader",
                tip: "Open it in the Script tab; edits reach the selected brushes that share it",
                enabled: !shaded.is_empty(),
            },
            Action { icon: "trash_can", label: "Remove shader", tip: "", enabled: !shaded.is_empty() },
            Action { icon: "selection_square", label: "Select same shader", tip: "Select every brush with this shader", enabled: !sky && !shaded.is_empty() },
        ];
        let (ids, items): (Vec<usize>, Vec<Action>) = items.into_iter().enumerate().filter(|(_, a)| a.enabled).unzip();
        match inspect::actions(ui, &items).and_then(|i| ids.get(i)) {
            Some(0) => self.run_action("shader.add"),
            Some(1) => {
                if let Some(id) = shaded.first() {
                    self.shader_editor.edit(*id);
                    self.asset_tab = LeftTab::Shaders;
                }
            }
            Some(2) => self.run_action("shader.remove"),
            Some(3) => self.run_action("shader.select_same"),
            _ => {}
        }
        if !sky && !inspect::filtering(ui) {
            ui.menu_button((icons::slot(Some("layers")), "Shader library"), |ui| self.menu_rows(ui, crate::menus::SHADER_LIBRARY));
        }
    }

    fn shader_material_button(&mut self, ui: &mut egui::Ui) {
        ui.menu_button("Shader Material", |ui| {
            for (label, command) in [("Shader Graph", "tools.shader_graph"), ("Script", "tools.shader_script")] {
                if ui.add(icons::button(icons::action_icon(command), label)).clicked() {
                    self.run_action(command);
                    ui.close();
                }
            }
        });
    }

    /// Opens `name` in the Material inspector when it is a PBR material.
    fn inspect_material_button(&mut self, ui: &mut egui::Ui, name: Option<&str>) {
        let Some(name) = name.filter(|n| self.project.descriptor_file(n).is_some()) else { return };
        let tip = "Edit its tint, roughness, metallic, emission and normal strength, live in the Lit view";
        if inspect::actions(ui, &[Action { icon: "sliders", label: "Inspect material", tip, enabled: true }]).is_some() {
            let name = name.to_string();
            self.inspect_material(&name);
        }
    }

    /// Makes `name` the current material and scrolls the Materials panel to it, past a search or a hidden folder that keeps it out; an empty name only opens the panel.
    pub(crate) fn browse_material(&mut self, name: &str) {
        self.run_action("panel.materials");
        if name.is_empty() {
            return;
        }
        self.session.tex.material = name.to_string();
        self.material_reveal = true;
        let Some(m) = self.project.material(name) else {
            self.status = format!("{name} is not among the SDK's materials");
            return;
        };
        let hidden = self.project.id().and_then(|id| self.prefs.get().hidden_textures.get(id).cloned()).unwrap_or_default();
        if !material_listed(m, &self.material_filter.to_lowercase(), &hidden) {
            self.material_filter = if material_listed(m, "", &hidden) { String::new() } else { name.to_string() };
        }
    }

    /// Shows the material a slot asked for, and draws the one being dragged beside the pointer.
    pub(crate) fn material_gestures(&mut self, ctx: &egui::Context) {
        if let Some(name) = inspect::take_shown_material(ctx) {
            self.browse_material(&name);
        }
        let (Some(drag), Some(at)) = (egui::DragAndDrop::payload::<inspect::MaterialDrag>(ctx), ctx.pointer_interact_pos()) else { return };
        let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::new("material-drag")));
        let short = drag.0.rsplit('/').next().unwrap_or(&drag.0).to_string();
        let text = painter.layout_no_wrap(short, egui::TextStyle::Small.resolve(&ctx.global_style()), crate::chrome::TEXT);
        let size = egui::vec2(text.size().x.max(32.0), 32.0 + 6.0 + text.size().y);
        // Kept on screen, so a drag to a slot at the window's edge still reads.
        let corner = (at + egui::vec2(14.0, 14.0)).min(ctx.content_rect().max - size - egui::Vec2::splat(4.0));
        let picture = Rect::from_min_size(corner, egui::Vec2::splat(32.0));
        match inspect::material_thumb(&self.project, &mut self.thumbs, ctx, &drag.0) {
            Some(t) => {
                painter.image(t, picture, Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)), Color32::WHITE);
            }
            None => {
                painter.rect_filled(picture, 3.0, crate::chrome::WIDGET);
            }
        }
        painter.rect_stroke(picture, 3.0, egui::Stroke::new(1.0, crate::chrome::ACCENT), egui::StrokeKind::Outside);
        let label = Rect::from_min_size(picture.left_bottom() + egui::vec2(0.0, 6.0), text.size());
        painter.rect_filled(label.expand(3.0), 3.0, crate::chrome::BG);
        painter.galley(label.min, text, crate::chrome::TEXT);
    }

    /// How many faces of the map show each material, as a face's own or as its displacement's second layer.
    pub(crate) fn used_materials(&self) -> std::rc::Rc<BTreeMap<String, usize>> {
        self.used_materials.get_or_init(|| std::rc::Rc::new(count_materials(self.session.map.nodes().filter_map(|(_, n)| n.kind.brush())))).clone()
    }

    fn material_browser(&mut self, ui: &mut egui::Ui) {
        self.shader_material_button(ui);
        if self.project.sdk.is_none() {
            ui.label("No SDK: pick one with File > New Map to browse materials.");
            return;
        }
        if self.material_list.is_some() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Loading the SDK's materials…");
            });
        }
        search_field(ui, &mut self.material_filter, "Search materials");
        let hidden = self.project.id().and_then(|id| self.prefs.get().hidden_textures.get(id).cloned()).unwrap_or_default();
        let folders = if hidden.is_empty() { "Folders".to_string() } else { format!("Folders ({} hidden)", hidden.len()) };
        let any = !self.session.selection.is_empty() || !self.session.face_selection.is_empty();
        egui::ScrollArea::vertical().id_salt("material-tools").max_height(ui.available_height() * 0.6).auto_shrink([false, true]).show(ui, |ui| {
            egui::CollapsingHeader::new(folders).id_salt("material-folders").show(ui, |ui| self.texture_folder_toggles(ui));
            ui.horizontal(|ui| {
                if ui.add_enabled(any, icons::button(Some("bucket_fill"), "Apply to selection")).clicked() {
                    self.run_command("tools.apply_material");
                }
                if ui
                    .add_enabled(any, icons::button(Some("eraser"), "Clear material"))
                    .on_hover_text("Take the material off the picked faces or the selected brushes")
                    .clicked()
                {
                    self.run_command("tools.clear_material");
                }
            });
            self.lit_maps_editor(ui);
        });
        let filter = self.material_filter.to_lowercase();
        let names: Vec<crate::project::Material> = self.project.materials.iter().filter(|m| material_listed(m, &filter, &hidden)).cloned().collect();
        let reveal = std::mem::take(&mut self.material_reveal).then(|| names.iter().position(|m| m.name == self.session.tex.material)).flatten();
        if count_and_previews(ui, &format!("{} materials", names.len()), &mut self.show_thumbs, "Add Material") {
            self.run_action("file.add_material");
        }
        let mut chosen = None;
        let mut select = None;
        let menu = |r: &egui::Response, name: &str, select: &mut Option<(String, &'static str)>| {
            r.context_menu(|ui| {
                for (id, label) in [
                    ("material.inspect", "Inspect Material"),
                    ("edit.select_faces_by_material", "Select Faces Using It"),
                    ("edit.select_brushes_by_material", "Select Brushes Using It"),
                ] {
                    if ui.add(icons::button(icons::action_icon(id), label)).clicked() {
                        *select = Some((name.to_string(), id));
                    }
                }
            });
        };
        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
        if self.show_thumbs {
            tile_grid(ui, &names, reveal, |ui, m| {
                let name = &m.name;
                let r = material_tile(ui, &mut self.thumbs, m, self.session.tex.material == *name).on_hover_text(name);
                menu(&r, name, &mut select);
                if r.clicked() {
                    chosen = Some((name.clone(), false));
                }
                if r.double_clicked() {
                    chosen = Some((name.clone(), true));
                }
            });
        } else {
            scrolled_to(ui, reveal, ROW).show_rows(ui, ROW, names.len(), |ui, range| {
                for m in names.get(range).unwrap_or_default() {
                    let name = &m.name;
                    let r = ui.selectable_label(self.session.tex.material == *name, name).interact(egui::Sense::drag());
                    if r.drag_started() {
                        egui::DragAndDrop::set_payload(ui.ctx(), inspect::MaterialDrag(name.clone()));
                    }
                    menu(&r, name, &mut select);
                    if r.clicked() {
                        chosen = Some((name.clone(), false));
                    }
                    if r.double_clicked() {
                        chosen = Some((name.clone(), true));
                    }
                }
            });
        }
        if let Some((name, id)) = select {
            self.session.tex.material = name;
            self.run_action(id);
        }
        if let Some((name, twice)) = chosen {
            let changed = self.session.tex.material != name;
            self.session.tex.material = name;
            // A double click's first click already applied it.
            let apply = if self.prefs.get().view.apply_on_click { any && (changed || !twice) } else { twice };
            if apply {
                self.run_command("tools.apply_material");
            }
        }
    }

    /// The picked material's Lit view maps and values, which the mapper can change for this SDK.
    fn lit_maps_editor(&mut self, ui: &mut egui::Ui) {
        let name = self.session.tex.material.clone();
        if self.pbr_material_editor(ui, &name) {
            return;
        }
        let Some(id) = self.project.id().map(str::to_string) else { return };
        let Some(base) = self.project.material(&name).cloned() else { return };
        let beside_name = || Some(self.project.vfs.roots().first()?.join(name.rsplit_once('/').map_or("", |(f, _)| f)));
        let Some(folder) = base.image.as_ref().and_then(|p| p.parent()).map(std::path::Path::to_path_buf).or_else(beside_name) else { return };
        let mut lit = self.project.lit.get(&name).cloned().unwrap_or_default();
        let before = lit.clone();
        let shown = lit.apply(base.pbr.clone()).unwrap_or_else(crate::project::plain_pbr);
        let roots = self.project.vfs.roots().to_vec();
        let extensions = self.project.sdk.as_ref().map(|s| s.manifest.textures.extensions.clone()).unwrap_or_default();
        let mut pbr = false;
        egui::CollapsingHeader::new("Lit maps").id_salt("lit-maps").show(ui, |ui| {
            ui.label(RichText::new(format!("How the editor's Lit view shades {name}; the game keeps its own")).small().color(TEXT_WEAK));
            let tip = "Every PBR setting in the inspector, saved as a custom material that ships in the map's .mcpck";
            if ui.add(icons::button(Some("sliders"), "Make PBR material...")).on_hover_text(tip).clicked() {
                pbr = true;
            }
            egui::Grid::new("lit-map-grid").num_columns(2).show(ui, |ui| {
                let found = [shown.normal.clone(), shown.roughness.map(|m| m.path), shown.metallic.map(|m| m.path), shown.ao.map(|m| m.path)];
                let slots = [&mut lit.normal, &mut lit.roughness, &mut lit.metallic, &mut lit.ao];
                for ((label, slot), now) in ["Normal", "Roughness", "Metallic", "Occlusion"].into_iter().zip(slots).zip(found) {
                    ui.label(label);
                    let text = now.as_deref().map_or("None", |p| p.rsplit('/').next().unwrap_or(p));
                    search_combo(ui, ("lit-map", label), 180.0, text, |ui, query| {
                        if ui.selectable_label(slot.is_none(), "Found automatically").clicked() {
                            *slot = None;
                            return true;
                        }
                        if ui.selectable_label(slot.as_deref() == Some(""), "None").clicked() {
                            *slot = Some(String::new());
                            return true;
                        }
                        for (rel, file) in folder_images(&folder, &roots, &extensions) {
                            if file.to_lowercase().contains(query) && ui.selectable_label(now.as_deref() == Some(rel.as_str()), file).clicked() {
                                *slot = Some(rel);
                                return true;
                            }
                        }
                        false
                    });
                    ui.end_row();
                }
            });
            let (mut rough, mut metal) = (shown.roughness_value, shown.metallic_value);
            let tip = "Multiplies its map, or stands alone without one";
            if ui.add(egui::Slider::new(&mut rough, 0.0..=1.0).text("Roughness")).on_hover_text(tip).changed() {
                lit.roughness_value = Some(rough);
            }
            if ui.add(egui::Slider::new(&mut metal, 0.0..=1.0).text("Metallic")).on_hover_text(tip).changed() {
                lit.metallic_value = Some(metal);
            }
            if ui.add_enabled(lit != crate::project::LitMaps::default(), egui::Button::new("Reset")).clicked() {
                lit = crate::project::LitMaps::default();
            }
        });
        if pbr {
            self.make_pbr(&name);
        }
        if lit == before {
            return;
        }
        let changed = (lit != crate::project::LitMaps::default()).then_some(lit);
        match &changed {
            Some(l) => self.project.lit.insert(name.clone(), l.clone()),
            None => self.project.lit.remove(&name),
        };
        self.prefs.update(|p| {
            let all = p.material_lit.entry(id).or_default();
            match changed {
                Some(l) => all.insert(name, l),
                None => all.remove(&name),
            };
        });
        if let Some(gpu) = &mut self.gpu {
            gpu.renderer.forget_materials();
        }
        self.scene_dirty = true;
    }

    /// The picked PBR material's settings, as File > Add Material offers them; false when it is not one.
    fn pbr_material_editor(&mut self, ui: &mut egui::Ui, name: &str) -> bool {
        let Some(path) = self.project.descriptor_file(name) else {
            self.browser_material = None;
            return false;
        };
        if self.browser_material.as_ref().is_none_or(|m| m.name != name) {
            let Some(descriptor) = self.project.find_material(name).and_then(|m| m.descriptor) else { return false };
            self.browser_material = Some(crate::material_inspector::MaterialInspector::new(name, path, descriptor));
        }
        let mut shown = None;
        egui::CollapsingHeader::new("Material").id_salt("pbr-material").show(ui, |ui| {
            ui.label(RichText::new(format!("{name}'s settings, saved to its file when you let go")).small().color(TEXT_WEAK));
            if let Some(editor) = &mut self.browser_material {
                let edit = editor.ui(ui, &mut self.new_assets.picks);
                if edit.changed || edit.saved {
                    shown = Some((editor.material.clone(), edit.saved));
                }
            }
        });
        if let Some((material, saved)) = shown {
            self.show_material(name, &material, saved);
        }
        true
    }

    /// The current SDK's material folders as a tree of checkboxes, saved per SDK.
    pub(crate) fn texture_folder_toggles(&mut self, ui: &mut egui::Ui) {
        let Some(id) = self.project.id().map(str::to_string) else { return };
        let mut folders: BTreeMap<String, usize> = BTreeMap::new();
        for f in self.project.materials.iter().filter_map(crate::project::Material::browse_folder) {
            *folders.entry(f).or_default() += 1;
        }
        let mut hidden = self.prefs.get().hidden_textures.get(&id).cloned().unwrap_or_default();
        if folder_tree(ui, "texture-folders", &folders, &mut hidden, &mut self.material_filter) {
            self.prefs.update(|p| {
                p.hidden_textures.insert(id, hidden);
            });
        }
    }

    fn entity_browser(&mut self, ui: &mut egui::Ui) {
        search_field(ui, &mut self.entity_filter, "Search entities");
        let filter = self.entity_filter.to_lowercase();
        let classes: Vec<(String, bool, String, Option<Color32>)> = self
            .project
            .game
            .class_names()
            .filter(|n| filter.is_empty() || n.to_lowercase().contains(&filter))
            .filter_map(|n| self.project.game.class(n))
            .map(|c| {
                let color = c.color().map(|[r, g, b]| Color32::from_rgb(r, g, b));
                (c.name, c.kind.is_solid(), c.description, color)
            })
            .collect();
        if classes.is_empty() {
            ui.label("No entity classes. The SDK's FGD files define them.");
        }
        let mut pick = None;
        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
        egui::ScrollArea::vertical().auto_shrink(false).show_rows(ui, ROW, classes.len(), |ui, range| {
            for (name, solid, desc, color) in classes.get(range).unwrap_or_default() {
                let (icon, tint) = icons::class_icon(*solid, *color);
                let picked = self.block_class.as_ref().unwrap_or(&self.entity_class) == name;
                let mut r = ui.add(egui::Button::selectable(picked, (icons::icon(icon).tint(tint), name.as_str())));
                if !desc.is_empty() {
                    r = r.on_hover_text(desc);
                }
                if r.clicked() {
                    pick = Some((name.clone(), *solid));
                }
            }
        });
        if let Some((name, solid)) = pick {
            if solid {
                let tie = self.chord("tools.tie_to_entity");
                self.status = format!("{name} picked: drag in a view to draw one, or Tie to Entity ({tie}) turns the selected brushes into it");
                self.session.default_solid_entity = name.clone();
                self.set_tool(Tool::Block);
                self.block_class = Some(name);
            } else {
                self.set_tool(Tool::Entity);
                self.entity_class = name;
            }
        }
    }

    pub(crate) fn bottom_panel(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            for (tab, label, icon) in
                [(BottomTab::Output, "Output", "window_terminal"), (BottomTab::Issues, "Issues", "danger"), (BottomTab::Find, "Find", "magnifying_glass")]
            {
                if ui.add(icons::selectable(self.bottom_tab == tab, Some(icon), label)).clicked() {
                    self.bottom_tab = tab;
                }
            }
            if icon_button(ui, "brush", "Clear", 22.0, false).on_hover_text("Clear the output and the problems").clicked() {
                self.output.clear();
                self.issues.clear();
            }
        });
        ui.separator();
        match self.bottom_tab {
            BottomTab::Output => {
                egui::ScrollArea::vertical().auto_shrink(false).stick_to_bottom(true).show_rows(ui, ROW, self.output.len(), |ui, range| {
                    for line in self.output.get(range).unwrap_or_default() {
                        ui.monospace(line);
                    }
                });
            }
            BottomTab::Issues => self.issues_panel(ui),
            BottomTab::Find => self.find_panel(ui),
        }
    }

    fn issues_panel(&mut self, ui: &mut egui::Ui) {
        let fixable = self.issues.iter().filter(|i| i.fix.is_some()).count();
        let mut fix: Option<Vec<mapcraft_engine::Issue>> = None;
        ui.horizontal(|ui| {
            if self.issues.is_empty() {
                ui.label("No problems found.");
            }
            if ui.add_enabled(fixable > 0, icons::button(Some("wrench"), format!("Fix all ({fixable})"))).clicked() {
                fix = Some(self.issues.clone());
            }
            if ui.add(icons::button(Some("arrows_clockwise"), "Check again")).clicked() {
                self.check_problems();
            }
        });
        let mut select = None;
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            for (i, issue) in self.issues.iter().enumerate() {
                let (color, icon) = if issue.severity == Severity::Error { (Color32::LIGHT_RED, "no_entry") } else { (Color32::YELLOW, "danger") };
                ui.horizontal(|ui| {
                    ui.add(icons::icon(icon).tint(color));
                    if issue.fix.is_some() && icon_button(ui, "wrench", "Fix", 20.0, false).on_hover_text("Fix this problem").clicked() {
                        fix = self.issues.get(i).cloned().map(|x| vec![x]);
                    }
                    let label = self.session.map.get(issue.node).map_or_else(|| format!("node {}", issue.node.0), |n| n.kind.label());
                    if ui.selectable_label(false, RichText::new(format!("{label}: {}", issue.message)).color(color)).clicked() {
                        select = Some(issue.node);
                    }
                });
            }
        });
        if let Some(list) = fix {
            match self.session.fix_issues(&list) {
                Ok(n) => self.status = format!("Fixed {n} problem{}", if n == 1 { "" } else { "s" }),
                Err(e) => self.status = e.to_string(),
            }
            self.mark_changed();
            self.check_problems();
        } else if let Some(id) = select.filter(|id| self.session.map.get(*id).is_some()) {
            self.session.selection = BTreeSet::from([id]);
            self.frame_selection();
            self.mark_changed();
        }
    }

    /// Hammer's entity report and find and replace in one: list entities matching the query.
    fn find_panel(&mut self, ui: &mut egui::Ui) {
        let results = mapcraft_engine::find_entities(&self.session.map, &self.find.query);
        let mut action = None;
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut self.find.query).hint_text("classname, value, or key=value").desired_width(220.0));
            ui.label(format!("{} entities", results.len()));
            if ui.add_enabled(!results.is_empty(), icons::button(Some("cursor"), "Select all")).clicked() {
                action = Some("select");
            }
            ui.separator();
            ui.add(egui::TextEdit::singleline(&mut self.find.replace).hint_text("replace with").desired_width(140.0));
            ui.checkbox(&mut self.find.selected_only, "In selection");
            let can = !self.find.query.is_empty() && !self.find.query.contains('=');
            if ui
                .add_enabled(can, icons::button(Some("arrow_right_arrow_left"), "Replace in values"))
                .on_hover_text("Replaces the text in key values and output targets")
                .clicked()
            {
                action = Some("replace");
            }
        });
        let mut select = None;
        egui::ScrollArea::vertical().auto_shrink(false).show_rows(ui, ROW, results.len(), |ui, range| {
            for id in results.get(range).unwrap_or_default() {
                let Some(n) = self.session.map.get(*id) else { continue };
                if ui.selectable_label(self.session.selection.contains(id), n.kind.label()).clicked() {
                    select = Some(*id);
                }
            }
        });
        match action {
            Some("select") => {
                self.session.selection = results.into_iter().collect();
                self.mark_changed();
            }
            Some(_) => {
                let (find, replace, scope) = (self.find.query.clone(), self.find.replace.clone(), self.find.selected_only);
                self.status = match self.session.replace_values(&find, &replace, scope) {
                    Ok(n) => format!("Replaced {n} value{}", if n == 1 { "" } else { "s" }),
                    Err(e) => e.to_string(),
                };
                self.mark_changed();
            }
            None => {}
        }
        if let Some(id) = select {
            self.session.selection = BTreeSet::from([id]);
            self.frame_selection();
            self.mark_changed();
        }
    }

    pub(crate) fn inspector(&mut self, ui: &mut egui::Ui) {
        let focus = ui.memory(|m| m.focused());
        if ui.input(|i| i.pointer.any_pressed()) || focus != self.inspector_focus {
            self.session.end_coalesce();
        }
        self.inspector_focus = focus;
        let view = self.inspector_view();
        self.view_header(ui, &view);
        let mut changed_only = self.inspector_changed;
        inspect::filter_box(ui, &mut self.inspector_filter, &mut changed_only, &mut self.prefs);
        self.inspector_changed = changed_only;
        inspect::begin(ui, view.salt(), changed_only);
        self.uv_panel.rect = Rect::NOTHING;
        egui::ScrollArea::vertical().id_salt(("inspector", view.salt())).auto_shrink(false).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = inspect::ROW_GAP;
            self.view_body(ui, &view);
            inspect::end(ui);
        });
        inspect::end_filter(ui);
    }

    fn inspector_view(&self) -> InspectorView {
        if self.material_inspector.is_some() {
            return InspectorView::Material;
        }
        if self.tool == Tool::Block && self.plugin_shape.is_some() {
            return InspectorView::Shape;
        }
        if self.tool == Tool::Face {
            return InspectorView::Faces;
        }
        let map = &self.session.map;
        let nodes: Vec<(NodeId, &NodeKind)> = self.session.selection.iter().filter_map(|id| Some((*id, &map.get(*id)?.kind))).collect();
        let ids: Vec<NodeId> = nodes.iter().map(|(id, _)| *id).collect();
        if ids.is_empty() || ids == [ROOT] {
            return InspectorView::World;
        }
        let class = |k: &NodeKind| match k {
            NodeKind::Entity(e) => Some(e.classname.to_ascii_lowercase()),
            _ => None,
        };
        let first = nodes.first().and_then(|(_, k)| class(k));
        if first.is_some() && nodes.iter().all(|(_, k)| class(k) == first) {
            return InspectorView::Entities(ids);
        }
        if nodes.iter().all(|(_, k)| matches!(k, NodeKind::Brush(_))) {
            return InspectorView::Brushes(ids);
        }
        if let [(id, kind)] = nodes.as_slice() {
            match kind {
                NodeKind::Layer(l) => return InspectorView::Layer(*id, l.clone()),
                NodeKind::Group(g) => return InspectorView::Group(*id, g.clone()),
                NodeKind::Prefab(p) => return InspectorView::Prefab(*id, p.clone()),
                NodeKind::Path(p) => return InspectorView::Path(*id, p.clone()),
                _ => {}
            }
        }
        InspectorView::Many(ids)
    }

    fn view_header(&mut self, ui: &mut egui::Ui, view: &InspectorView) {
        match view {
            InspectorView::Material => self.material_header(ui),
            InspectorView::Shape => self.shape_header(ui),
            InspectorView::Faces => self.faces_header(ui),
            InspectorView::World => self.entities_header(ui, &[ROOT]),
            InspectorView::Entities(ids) => self.entities_header(ui, ids),
            InspectorView::Brushes(ids) => self.brushes_header(ui, ids),
            InspectorView::Layer(id, l) => self.layer_header(ui, *id, l),
            InspectorView::Group(id, g) => self.group_header(ui, *id, g),
            InspectorView::Prefab(_, p) => self.prefab_header(ui, p),
            InspectorView::Path(_, p) => self.path_header(ui, p),
            InspectorView::Many(ids) => self.many_header(ui, ids),
        }
    }

    fn view_body(&mut self, ui: &mut egui::Ui, view: &InspectorView) {
        match view {
            InspectorView::Material => self.material_body(ui),
            InspectorView::Shape => self.shape_body(ui),
            InspectorView::Faces => self.faces_body(ui),
            InspectorView::World => {
                self.entities_body(ui, &[ROOT]);
                self.shader_section(ui, &[ROOT]);
                self.shader_params_section(ui, &[ROOT]);
            }
            InspectorView::Entities(ids) => self.entities_body(ui, ids),
            InspectorView::Brushes(ids) => {
                self.brushes_section(ui, false);
                let source = |id: &NodeId| self.session.map.get(*id).and_then(|n| n.shader.as_deref());
                if ids.first().is_some_and(|first| source(first).is_some() && ids.iter().all(|id| source(id) == source(first))) {
                    self.shader_params_section(ui, ids);
                }
            }
            InspectorView::Layer(id, _) => self.layer_body(ui, *id),
            InspectorView::Group(id, _) => self.group_body(ui, *id),
            InspectorView::Prefab(id, _) => self.prefab_body(ui, *id),
            InspectorView::Path(id, _) => self.path_body(ui, *id),
            InspectorView::Many(ids) => self.many_body(ui, ids),
        }
    }

    fn entities_header(&mut self, ui: &mut egui::Ui, ids: &[NodeId]) {
        let Some(&first) = ids.first() else { return };
        let Some(node) = self.session.map.get(first) else { return };
        let Some(ent) = node.kind.entity().cloned() else { return };
        let world = matches!(node.kind, NodeKind::World(_));
        let solid = !node.children.is_empty();
        let icon = self.node_icon_of(&node.kind);
        let class = self.project.game.class(&ent.classname);
        let description = class.as_ref().map(|c| c.description.clone()).unwrap_or_default();
        let single = ids.len() == 1;
        let name_key = if single && !world {
            find_key(&ent, "targetname").map(|(k, _)| k.to_string()).or_else(|| class.as_ref().and_then(|c| c.property("targetname")).map(|p| p.name.clone()))
        } else {
            None
        };
        let mut name = find_key(&ent, "targetname").map(|(_, v)| v.to_string()).unwrap_or_default();
        let classes: Vec<String> = if world {
            Vec::new()
        } else {
            let game = &self.project.game;
            game.class_names().filter(|n| game.class(n).is_some_and(|c| c.kind.is_solid() == solid)).map(String::from).collect()
        };
        let mut classname = ent.classname.clone();
        let fixed = if world {
            "World".to_string()
        } else if !single {
            format!("{} entities", ids.len())
        } else if solid {
            "Brush entity".to_string()
        } else {
            "Point entity".to_string()
        };
        let title = if name_key.is_some() { Title::Edit(&mut name, "unnamed") } else { Title::Fixed(&fixed) };
        let smart_tip = format!("Smart edit  ({})  Off shows the raw keys", self.chord("inspector.smart_edit"));
        let mut buttons = Vec::new();
        if !description.is_empty() {
            buttons.push(HeaderButton { icon: "help", label: "Class help", tip: "Class help", on: self.inspector_help });
        }
        if single {
            buttons.push(HeaderButton { icon: "sliders", label: "Smart edit", tip: &smart_tip, on: self.smart_edit });
        }
        let out = inspect::header(ui, icon, title, "", &buttons, |ui| {
            if world {
                inspect::weak(ui, "worldspawn");
            } else if classes.is_empty() {
                ui.add(egui::TextEdit::singleline(&mut classname).desired_width(f32::INFINITY));
            } else {
                let w = ui.available_width();
                egui::ComboBox::from_id_salt("inspector-class").selected_text(classname.clone()).width(w).height(400.0).truncate().show_ui(ui, |ui| {
                    for n in &classes {
                        ui.selectable_value(&mut classname, n.clone(), n);
                    }
                });
            }
        });
        let coalesce = if single { format!("edit:{}", first.0) } else { format!("edit-many:{}", first.0) };
        match out.clicked.and_then(|i| buttons.get(i)).map(|b| b.label) {
            Some("Class help") => self.inspector_help = !self.inspector_help,
            Some(_) => self.run_action("inspector.smart_edit"),
            None => {}
        }
        if out.renamed
            && let Some(key) = name_key
        {
            self.edit_entities(ids, "Edit entity", Some(&coalesce), move |e| e.set(key.clone(), name.clone()));
        }
        if classname != ent.classname {
            self.edit_entities(ids, "Change class", Some(&coalesce), move |e| e.classname = classname.clone());
        }
        if self.inspector_help && !description.is_empty() {
            inspect::note(ui, Note::Info, &description);
        }
    }

    fn entities_body(&mut self, ui: &mut egui::Ui, ids: &[NodeId]) {
        if let Some((prop, name)) = self.picked_mesh.clone()
            && ids == [prop]
        {
            self.mesh_inspector(ui, prop, &name);
            return;
        }
        let ents: Vec<(NodeId, Entity)> = ids.iter().filter_map(|id| Some((*id, self.session.map.get(*id)?.kind.entity()?.clone()))).collect();
        let Some((first, original)) = ents.first().cloned() else { return };
        let Some(node) = self.session.map.get(first) else { return };
        let world = matches!(node.kind, NodeKind::World(_));
        let solid = !node.children.is_empty();
        let single = ents.len() == 1;
        let point = single && !world && !solid;
        let class = self.project.game.class(&original.classname);
        let named = single && !world && (find_key(&original, "targetname").is_some() || class.as_ref().is_some_and(|c| c.property("targetname").is_some()));
        let angles = point && (class.as_ref().is_some_and(|c| c.property("angles").is_some()) || find_key(&original, "angles").is_some());
        let model = (!world && !solid).then(|| self.project.model_path(&original).and_then(|p| self.project.models.get(&p))).flatten();
        let animations = model.map(|m| m.animations.clone()).filter(|a| !a.is_empty() && class.as_ref().is_none_or(|c| c.property(ANIMATION_KEY).is_none()));
        let hidden = |k: &str| {
            (k.eq_ignore_ascii_case("origin") && (solid || point))
                || (angles && k.eq_ignore_ascii_case("angles"))
                || (named && k.eq_ignore_ascii_case("targetname"))
                || (animations.is_some() && (k.eq_ignore_ascii_case(ANIMATION_KEY) || k.eq_ignore_ascii_case(ANIMATION_LOOP_KEY)))
                || k.starts_with(mapcraft_map::mesh_edit::MESH_KEY)
                || k.starts_with(mapcraft_engine::ZONE_KEYS)
        };
        let targets = self.target_names();
        let mut edits = EntityEdits::default();
        let mut e = original.clone();
        let mut dirty = false;

        if point && self.section(ui, &Section { key: "entity.transform", title: "Transform", icon: Some(("arrow_axes", TEXT_WEAK)), ..Default::default() }) {
            let origin = class.as_ref().and_then(|c| c.property("origin")).cloned().unwrap_or_else(|| Property { name: "origin".into(), ..Default::default() });
            self.fgd_row(ui, &ents, &Property { ty: "origin".into(), ..origin }, Some("Origin"), &targets, &mut edits);
            if angles {
                let p = class.as_ref().and_then(|c| c.property("angles")).cloned().unwrap_or_else(|| Property { name: "angles".into(), ..Default::default() });
                self.fgd_row(ui, &ents, &Property { ty: "angle".into(), ..p }, Some("Angles"), &targets, &mut edits);
            }
        }

        self.zone_section(ui, ids);

        if self.section(ui, &Section { key: "entity.properties", title: "Properties", icon: Some(("list_unordered", TEXT_WEAK)), ..Default::default() }) {
            let mut items = Vec::new();
            if single && !self.smart_edit {
                let mut remove = None;
                for (i, (k, v)) in e.properties.iter_mut().enumerate() {
                    let out = ui.push_id(("raw", i), |ui| inspect::raw_row(ui, k, v)).inner;
                    dirty |= out.changed;
                    if out.slot {
                        remove = Some(i);
                    }
                }
                if let Some(i) = remove.filter(|i| *i < e.properties.len()) {
                    e.properties.remove(i);
                    dirty = true;
                }
            } else {
                if let Some(c) = &class {
                    let shown: Vec<&Property> = c.properties.iter().filter(|p| !hidden(&p.name)).collect();
                    let keys: Vec<&str> = shown.iter().map(|p| p.name.as_str()).collect();
                    let mut groups: Vec<(&str, Vec<&Property>)> = Vec::new();
                    for (p, group) in shown.iter().zip(inspect::key_groups(&keys)) {
                        match group {
                            Some(g) => match groups.iter_mut().find(|(n, _)| n.eq_ignore_ascii_case(g)) {
                                Some((_, rows)) => rows.push(p),
                                None => groups.push((g, vec![p])),
                            },
                            None => self.fgd_row(ui, &ents, p, None, &targets, &mut edits),
                        }
                    }
                    for (name, rows) in groups {
                        let mut title = name.to_lowercase();
                        if let Some(first) = title.get_mut(0..1) {
                            first.make_ascii_uppercase();
                        }
                        let key = format!("entity.group.{}", name.to_lowercase());
                        let changed = rows.iter().filter(|p| !at_default(&ents, p)).count();
                        let Some(badge) = inspect::group_badge(ui, &key, changed, rows.len()) else { continue };
                        if self.section(ui, &Section { key: &key, title: &title, badge, closed: true, sub: true, ..Default::default() }) {
                            for p in &rows {
                                self.fgd_row(ui, &ents, p, None, &targets, &mut edits);
                            }
                        }
                    }
                    items = c.properties.iter().filter(|p| find_key(&original, &p.name).is_none()).map(|p| (p.name.clone(), p.display.clone())).collect();
                }
                if let Some(names) = &animations {
                    let choice = |v: &str, l: &str| mapcraft_fgd::Choice { value: v.into(), label: l.into(), default_on: None };
                    let choices = std::iter::once(choice("", "None")).chain(names.iter().map(|n| choice(n, n))).collect();
                    let description = "Plays when the map loads in Godot.".into();
                    let p =
                        Property { name: ANIMATION_KEY.into(), display: "Animation".into(), ty: "choices".into(), description, choices, ..Default::default() };
                    self.fgd_row(ui, &ents, &p, None, &targets, &mut edits);
                    let choices = vec![choice("linear", "Loop"), choice("pingpong", "Ping-pong"), choice("none", "Once")];
                    let p = Property {
                        name: ANIMATION_LOOP_KEY.into(),
                        display: "Animation loop".into(),
                        ty: "choices".into(),
                        description: "Loop starts over, Ping-pong plays back and forth, Once stops on the last frame.".into(),
                        default: Some("linear".into()),
                        choices,
                        ..Default::default()
                    };
                    self.fgd_row(ui, &ents, &p, None, &targets, &mut edits);
                }
                self.custom_rows(ui, &ents, class.as_ref(), &hidden, &targets, &mut edits);
            }
            let key_id = egui::Id::new(("inspector-new-key", first.0));
            let mut key: String = ui.data_mut(|d| d.get_temp(key_id).unwrap_or_default());
            if inspect::add_key_row(ui, &mut key, &items) {
                let k = key.trim().to_string();
                if ents.iter().all(|(_, ent)| find_key(ent, &k).is_some()) {
                    self.status = format!("{k} is already set");
                } else {
                    edits.add = Some(k);
                    key.clear();
                }
            }
            ui.data_mut(|d| d.insert_temp(key_id, key));
        }

        if single && !world {
            dirty |= self.outputs_section(ui, &mut e, class.as_ref(), &targets);
            self.inputs_section(ui, first, class.as_ref());
        }

        if single {
            edits.apply(&mut e, class.as_ref());
            if (dirty || !edits.is_empty()) && e != original {
                let shown = |e: &Entity| e.properties.iter().filter(|(k, _)| mapcraft_render::world_key_shows(k)).cloned().collect::<Vec<_>>();
                // A title or credit shows in no view, so typing one rebuilds nothing.
                let unseen = world && !self.scene_pending() && shown(&e) == shown(&original);
                let kind = if world { NodeKind::World(e) } else { NodeKind::Entity(e) };
                self.set_kind(first, kind, "Edit entity");
                if unseen {
                    self.scene_dirty = false;
                    self.touched.clear();
                }
            }
        } else if !edits.is_empty() {
            let ids: Vec<NodeId> = ents.iter().map(|(id, _)| *id).collect();
            self.edit_entities(&ids, "Edit entities", Some(&format!("edit-many:{}", first.0)), move |ent| edits.apply(ent, class.as_ref()));
        }
        if solid && !world {
            self.brushes_section(ui, false);
        }
    }

    /// Height and side growth of zones, which move the corners of their brushes.
    fn zone_section(&mut self, ui: &mut egui::Ui, ids: &[NodeId]) {
        let measure = || {
            let shapes = ids.iter().map(|id| self.session.zone_shape(*id)).collect::<Option<Vec<_>>>()?;
            let first = *shapes.first()?;
            let mixed = |f: fn(&mapcraft_engine::ZoneShape) -> f64| shapes.iter().any(|s| (f(s) - f(&first)).abs() > 1e-6);
            Some((first, mixed(|s| s.height), mixed(|s| s.grow)))
        };
        let Some((first, mixed_height, mixed_grow)) = self.selected(|s| &mut s.zones, measure) else { return };
        if !self.section(ui, &Section { key: "entity.zone", title: "Zone Shape", icon: Some(("flag_checkered", TEXT_WEAK)), ..Default::default() }) {
            return;
        }
        let (mut height, mut grow) = (first.height, first.grow);
        let least = mapcraft_engine::MIN_ZONE_HEIGHT;
        let tip = "How far the zone rises above the highest point it stands on, 2 m at least";
        let prop = Prop { label: "Height", key: "zone_height", tip, val: mixed_val(mixed_height), ..Default::default() };
        let raised = inspect::row(ui, &prop, |ui| inspect::num(ui, &mut height, least..=inspect::LIMIT, 1.0, "", mixed_height.then_some("mixed"))).changed;
        let tip = "How far every side stands out from the brush the zone was made over; less than 0 pulls them in";
        let prop = Prop { label: "Grow sides", key: "zone_grow", tip, val: mixed_val(mixed_grow), ..Default::default() };
        let range = -inspect::LIMIT..=inspect::LIMIT;
        let grown = inspect::row(ui, &prop, |ui| inspect::num(ui, &mut grow, range, 1.0, "", mixed_grow.then_some("mixed"))).changed;
        if raised || grown {
            let key = format!("zone-shape:{}", ids.first().map_or(0, |id| id.0));
            let result = self.session.set_zone_shape(ids, raised.then_some(height), grown.then_some(grow), Some(&key));
            self.after_edit(result);
        }
    }

    /// One row for FGD property `p` across `ents`; edits are gathered into `edits`.
    fn fgd_row(
        &mut self,
        ui: &mut egui::Ui,
        ents: &[(NodeId, Entity)],
        p: &Property,
        label: Option<&str>,
        targets: &[(String, String)],
        edits: &mut EntityEdits,
    ) {
        let label = label.unwrap_or(if p.display.is_empty() { p.name.as_str() } else { p.display.as_str() });
        let tip = if p.description.is_empty() { format!("{label} ({})", p.name) } else { format!("{label} ({})\n\n{}", p.name, p.description) };
        let values: Vec<String> =
            ents.iter().map(|(_, e)| find_key(e, &p.name).map(|(_, v)| v.to_string()).or_else(|| p.default.clone()).unwrap_or_default()).collect();
        let first = values.first().cloned().unwrap_or_default();
        let mixed = values.iter().any(|v| !inspect::same(v, &first));
        let default = at_default(ents, p);
        let names: BTreeSet<&str> = targets.iter().map(|(n, _)| n.as_str()).collect();
        let warn = !mixed && mapcraft_engine::is_broken_link(Some(&self.project.game), Some(&p.ty), &names, &p.name, &first);
        let wide = inspect::fgd_wide(p, &values);
        let vector = inspect::vec3_of(&first, true).filter(|_| wide && p.ty != "flags").map(|v| inspect::spaced(&v));
        let prop = Prop {
            label,
            key: &p.name,
            tip: &tip,
            val: if mixed {
                Val::Mixed
            } else if default {
                Val::Default
            } else {
                Val::Set
            },
            slot: if default || p.name.eq_ignore_ascii_case("origin") { Slot::None } else { Slot::Revert },
            readonly: p.readonly.then_some("Read only in the FGD."),
            warn,
            wide,
            icon: None,
            vector: vector.as_deref(),
        };
        let id = egui::Id::new(("fgd", ents.first().map_or(0, |(id, _)| id.0), &p.name));
        let mut change = Change::None;
        let out = if matches!(p.ty.as_str(), "material" | "decal") {
            let ctx = ui.ctx().clone();
            let thumb = inspect::material_thumb(&self.project, &mut self.thumbs, &ctx, &first);
            let current = self.session.tex.material.clone();
            let mut v = first.clone();
            inspect::row(ui, &prop, |ui| {
                let slot = inspect::material_field(ui, thumb, &mut v, "material", mixed);
                if let Some(dropped) = slot.dropped {
                    change = Change::Set(dropped);
                } else if slot.bucket {
                    change = Change::Set(current);
                } else if slot.response.changed() {
                    change = Change::Set(v.clone());
                }
                slot.response
            })
        } else {
            inspect::row(ui, &prop, |ui| {
                let (r, c) = inspect::fgd_value(ui, id, p, label, &values, targets);
                change = c;
                r
            })
        };
        if let Some(text) = out.pasted {
            edits.changes.push((p.name.clone(), Change::Set(text)));
        } else if out.slot {
            match &p.default {
                Some(d) => edits.changes.push((p.name.clone(), Change::Set(d.clone()))),
                None => edits.remove.push(p.name.clone()),
            }
        } else if change != Change::None {
            edits.changes.push((p.name.clone(), change));
        }
    }

    /// Rows for keys the FGD does not define, present on any of `ents`.
    fn custom_rows(
        &mut self,
        ui: &mut egui::Ui,
        ents: &[(NodeId, Entity)],
        class: Option<&EntityClass>,
        hidden: &dyn Fn(&str) -> bool,
        targets: &[(String, String)],
        edits: &mut EntityEdits,
    ) {
        let mut keys: Vec<String> = Vec::new();
        for (_, ent) in ents {
            for (k, _) in &ent.properties {
                if class.is_none_or(|c| c.property(k).is_none()) && !hidden(k) && !keys.iter().any(|x| x.eq_ignore_ascii_case(k)) {
                    keys.push(k.clone());
                }
            }
        }
        let names: BTreeSet<&str> = targets.iter().map(|(n, _)| n.as_str()).collect();
        let first = ents.first().map_or(0, |(id, _)| id.0);
        for k in &keys {
            let values: Vec<String> = ents.iter().map(|(_, ent)| find_key(ent, k).map_or_else(String::new, |(_, v)| v.to_string())).collect();
            let mut v = values.first().cloned().unwrap_or_default();
            let mixed = values.iter().any(|x| *x != v);
            let link = mapcraft_engine::LINK_KEYS.iter().any(|l| l.eq_ignore_ascii_case(k));
            let prop = Prop {
                label: k,
                key: k,
                tip: "Not in the SDK's FGDs",
                val: if mixed { Val::Mixed } else { Val::Set },
                slot: Slot::Remove,
                warn: !mixed && mapcraft_engine::is_broken_link(None, None, &names, k, &v),
                ..Default::default()
            };
            let id = egui::Id::new(("inspector-key", first, k));
            let out =
                inspect::row(ui, &prop, |ui| if link { inspect::suggest(ui, id, &mut v, "", targets, mixed) } else { inspect::text(ui, &mut v, "", mixed) });
            if out.slot {
                edits.remove.push(k.clone());
            } else if out.changed {
                edits.changes.push((k.clone(), Change::Set(v)));
            }
        }
    }

    /// The entity's outputs, edited in place on `e`; true when one changed.
    fn outputs_section(&mut self, ui: &mut egui::Ui, e: &mut Entity, class: Option<&EntityClass>, targets: &[(String, String)]) -> bool {
        let count = e.connections.len();
        if count == 0 && class.is_none_or(|c| c.outputs.is_empty()) {
            return false;
        }
        if !self.section(
            ui,
            &Section {
                key: "entity.outputs",
                title: "Outputs",
                icon: Some(("lightning_bolt", TEXT_WEAK)),
                badge: count.to_string(),
                closed: count == 0,
                ..Default::default()
            },
        ) {
            return false;
        }
        let outputs: Vec<(String, String)> = class.map(|c| c.outputs.iter().map(|o| (o.name.clone(), o.description.clone())).collect()).unwrap_or_default();
        let filtering = inspect::filtering(ui);
        let marked = self.logic.marked(&self.session.selection);
        let mut dirty = false;
        let mut remove = None;
        for (i, c) in e.connections.iter_mut().enumerate() {
            let inputs = self.inputs_for(&c.target);
            let number = if filtering { format!(" {}", i + 1) } else { String::new() };
            let (changed, gone) = ui
                .push_id(("output", i), |ui| {
                    if filtering {
                        connection_rows(ui, c, &number, &outputs, targets, &inputs)
                    } else {
                        egui::Frame::new()
                            .fill(ui.visuals().faint_bg_color)
                            .stroke(egui::Stroke::new(1.0, if marked == Some(i) { crate::chrome::ACCENT } else { LINE }))
                            .corner_radius(4)
                            .inner_margin(4)
                            .show(ui, |ui| connection_rows(ui, c, &number, &outputs, targets, &inputs))
                            .inner
                    }
                })
                .inner;
            dirty |= changed;
            if gone {
                remove = Some(i);
            }
        }
        if let Some(i) = remove.filter(|i| *i < e.connections.len()) {
            e.connections.remove(i);
            dirty = true;
        }
        if inspect::actions(ui, &[Action { icon: "plus", label: "Add output", tip: "Wire one of this entity's outputs to another entity", enabled: true }])
            .is_some()
        {
            e.connections.push(crate::logic::new_connection(class, String::new()));
            dirty = true;
        }
        dirty
    }

    fn inputs_section(&mut self, ui: &mut egui::Ui, id: NodeId, class: Option<&EntityClass>) {
        let inputs = self.inputs_to(id);
        if inputs.is_empty() && class.is_none_or(|c| c.inputs.is_empty()) {
            return;
        }
        if !self.section(
            ui,
            &Section {
                key: "entity.inputs",
                title: "Inputs",
                icon: Some(("bullseye", TEXT_WEAK)),
                badge: inputs.len().to_string(),
                closed: true,
                ..Default::default()
            },
        ) {
            return;
        }
        if inputs.is_empty() {
            inspect::note(ui, Note::Info, "No outputs target this entity.");
        }
        let mut go = None;
        for (i, (src, c)) in inputs.iter().enumerate() {
            let Some(n) = self.session.map.get(*src) else { continue };
            let name = n.kind.label();
            let icon = self.node_icon_of(&n.kind);
            let param = if c.param.is_empty() { String::new() } else { format!(" ({})", c.param) };
            let detail = format!("{} to {}{param}", c.output, c.input);
            let select = format!("Select {name}");
            ui.push_id(("input", i), |ui| {
                inspect::row(ui, &Prop { label: &name, key: &detail, icon: Some(icon), ..Default::default() }, |ui| {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if icon_button(ui, "cursor", &select, 22.0, false).on_hover_text(select.as_str()).clicked() {
                            go = Some(*src);
                        }
                        ui.with_layout(Layout::left_to_right(Align::Center), |ui| inspect::weak(ui, &detail)).inner
                    })
                    .inner
                });
            });
        }
        if let Some(src) = go {
            self.session.selection = BTreeSet::from([src]);
            self.mark_changed();
        }
    }

    fn brushes_header(&mut self, ui: &mut egui::Ui, ids: &[NodeId]) {
        let map = &self.session.map;
        let owners: BTreeSet<Option<String>> = ids.iter().map(|id| owner_class(map, *id)).collect();
        let subtitle = match owners.iter().next() {
            Some(owner) if owners.len() == 1 => owner.clone().unwrap_or_else(|| "world".to_string()),
            _ => "mixed owners".to_string(),
        };
        let title = if ids.len() == 1 { "Brush".to_string() } else { format!("{} brushes", ids.len()) };
        let icon = self.node_icon_of(&NodeKind::Brush(Brush::default()));
        inspect::header(ui, icon, Title::Fixed(&title), "", &[], |ui| {
            inspect::weak(ui, &subtitle);
        });
    }

    /// Type, material and texture rows for every selected brush, entity and group brushes included.
    fn brushes_section(&mut self, ui: &mut egui::Ui, closed: bool) {
        let ids = self.selected_brushes();
        if ids.is_empty() {
            return;
        }
        if !self.section(
            ui,
            &Section { key: "brushes", title: "Brushes", icon: Some(("cube", TEXT_WEAK)), badge: ids.len().to_string(), closed, ..Default::default() },
        ) {
            return;
        }
        let sum = self.selected(|s| &mut s.faces, || std::rc::Rc::new(FaceSummary::of(&self.session.map, &ids)));
        let classes: Vec<&'static str> =
            ["func_detail", "func_illusionary", "func_wall"].into_iter().filter(|c| self.project.game.class(c).is_some_and(|d| d.kind.is_solid())).collect();
        let owners = &sum.owners;
        let current: Option<Option<&'static str>> = match owners.iter().next() {
            Some(None) if owners.len() == 1 => Some(None),
            Some(Some(c)) if owners.len() == 1 => classes.iter().find(|x| x.eq_ignore_ascii_case(c)).map(|x| Some(*x)),
            _ => None,
        };
        let tips: Vec<String> = classes.iter().map(|c| self.project.game.class(c).map(|d| d.description).unwrap_or_default()).collect();
        let mut options: Vec<(Option<Option<&'static str>>, &str, &str)> = vec![(Some(None), "World", "Plain world brushes")];
        for (c, tip) in classes.iter().zip(&tips) {
            options.push((Some(Some(*c)), c.strip_prefix("func_").unwrap_or(c), tip.as_str()));
        }
        let materials: BTreeMap<&str, usize> = sum.materials.iter().map(|(m, n)| (m.as_str(), *n)).collect();
        let mixed_material = materials.len() != 1;
        let (first_scale, mixed_scale) = (sum.scale, sum.mixed_scale);

        let mut pick = current;
        let mut retyped = false;
        inspect::row(ui, &Prop { label: "Type", key: "classname", wide: true, ..Default::default() }, |ui| {
            let mut r = ui.scope(|ui| retyped = Self::segmented(ui, &mut pick, &options)).response;
            if retyped {
                r.mark_changed();
            }
            r
        });
        let map = &self.session.map;
        let selected = &self.session.selection;
        let lone_group = selected.len() == 1 && selected.iter().any(|id| map.get(*id).is_some_and(|n| matches!(n.kind, NodeKind::Group(_))));
        let ops: BTreeSet<Option<Operation>> = selected.iter().map(|id| mapcraft_map::boolean::part_op(map, *id)).collect();
        // A lone group has the row in its own Boolean section.
        let op = if lone_group || ops.contains(&None) { None } else { boolean_row(ui, ops.first().copied().flatten().filter(|_| ops.len() == 1)) };
        let picked = material_row(ui, &self.project, &mut self.thumbs, &mut self.prefs, &self.session.tex.material, &materials);
        let mut scale = first_scale;
        let scale_prop = Prop { label: "Texture scale", key: "scale", val: if mixed_scale { Val::Mixed } else { Val::Set }, ..Default::default() };
        let rescaled = inspect::row(ui, &scale_prop, |ui| inspect::num(ui, &mut scale, 0.01..=64.0, 0.01, "", mixed_scale.then_some("mixed"))).changed;
        let tip = "Shift the texture by 16 texels";
        let mut shift = None;
        inspect::row(ui, &Prop { label: "Shift", key: "shift", ..Default::default() }, |ui| {
            let items =
                [("arrow_left", "Shift left", tip), ("arrow_right", "Shift right", tip), ("arrow_up", "Shift up", tip), ("arrow_down", "Shift down", tip)];
            ui.scope(|ui| shift = inspect::icons(ui, &items)).response
        });
        let mut align = None;
        inspect::row(ui, &Prop { label: "Align", key: "align", ..Default::default() }, |ui| {
            ui.scope(|ui| align = inspect::icons(ui, &[("globe", "Align to world", "Align to world"), ("face", "Align to face", "Align to face")])).response
        });
        let pixelated = self.project.pixelated() || sum.shown.keys().any(|m| self.project.material(m).is_some_and(|m| m.pixelated));
        let anti_tile = anti_tile_row(ui, "brushes-anti-tile", &sum.anti_tile, pixelated);
        let one = (!mixed_material).then(|| materials.keys().next().map(|m| m.to_string())).flatten();
        self.inspect_material_button(ui, one.as_deref());
        self.shader_actions(ui, &ids);

        if retyped && let Some(class) = pick {
            self.make_brush_class(class);
        }
        self.switch_boolean(op);
        if picked.bucket {
            self.run_command("tools.apply_material");
        }
        if let Some(m) = picked.dropped {
            self.apply_to_brushes(&m, "Apply material");
        }
        if let Some((old, new)) = picked.swap {
            self.edit_brushes("Replace material", None, move |b| b.faces.iter_mut().filter(|f| f.material == old).for_each(|f| f.material = new.clone()));
        }
        if rescaled {
            self.edit_brushes("Texture scale", Some("brush-scale"), move |b| {
                for f in &mut b.faces {
                    f.u.scale = scale.copysign(f.u.scale);
                    f.v.scale = scale.copysign(f.v.scale);
                }
            });
        }
        if let Some((du, dv)) = shift.and_then(|i| [(-16.0, 0.0), (16.0, 0.0), (0.0, 16.0), (0.0, -16.0)].get(i).copied()) {
            self.edit_brushes("Shift texture", None, move |b| {
                for f in &mut b.faces {
                    f.u.offset += du;
                    f.v.offset += dv;
                }
            });
        }
        match align {
            Some(0) => self.edit_brushes("Align to world", None, |b| b.faces.iter_mut().for_each(|f| f.align_to_world())),
            Some(1) => self.edit_brushes("Align to face", None, |b| b.faces.iter_mut().for_each(|f| f.align_to_face())),
            _ => {}
        }
        if let Some(mode) = anti_tile {
            self.edit_brushes("Anti-tiling", None, move |b| b.faces.iter_mut().for_each(|f| f.set_anti_tile(mode)));
        }
    }

    fn many_header(&mut self, ui: &mut egui::Ui, ids: &[NodeId]) {
        let mut counts = [
            ("entity", "entities", 0),
            ("brush", "brushes", 0),
            ("group", "groups", 0),
            ("layer", "layers", 0),
            ("prefab", "prefabs", 0),
            ("path", "paths", 0),
        ];
        for id in ids {
            let i = match self.session.map.get(*id).map(|n| &n.kind) {
                Some(NodeKind::Entity(_)) => 0,
                Some(NodeKind::Brush(_)) => 1,
                Some(NodeKind::Group(_)) => 2,
                Some(NodeKind::Layer(_)) => 3,
                Some(NodeKind::Prefab(_)) => 4,
                Some(NodeKind::Path(_)) => 5,
                _ => continue,
            };
            if let Some(c) = counts.get_mut(i) {
                c.2 += 1;
            }
        }
        let subtitle = counts
            .iter()
            .filter(|c| c.2 > 0)
            .map(|(one, many, n)| if *n == 1 { format!("1 {one}") } else { format!("{n} {many}") })
            .collect::<Vec<_>>()
            .join(", ");
        inspect::header(ui, ("selection_square", TEXT_WEAK), Title::Fixed(&format!("{} selected", ids.len())), "", &[], |ui| {
            inspect::weak(ui, &subtitle);
        });
    }

    fn many_body(&mut self, ui: &mut egui::Ui, ids: &[NodeId]) {
        if ids.iter().any(|id| self.session.map.get(*id).is_some_and(|n| matches!(n.kind, NodeKind::Entity(_)))) {
            ui.add_space(4.0);
            inspect::note(ui, Note::Info, "Select entities of one class to edit their properties together.");
        }
        self.brushes_section(ui, false);
    }

    /// The thumbtack header button: puts new objects in `id`, or back in the world when it already takes them.
    fn active_toggle(&mut self, id: NodeId) {
        self.session.active_parent = if self.session.active_parent == id { ROOT } else { id };
    }

    fn active_button(&self, id: NodeId) -> HeaderButton<'static> {
        let on = self.session.active_parent == id;
        let tip = if on { "New objects go here; click to put them in the world again" } else { "Put new objects here" };
        HeaderButton { icon: "thumbtack", label: "Put new objects here", tip, on }
    }

    fn layer_header(&mut self, ui: &mut egui::Ui, id: NodeId, l: &Layer) {
        let mut name = l.name.clone();
        let icon = self.node_icon_of(&NodeKind::Layer(Layer::default()));
        let children = self.session.map.get(id).map_or(0, |n| n.children.len());
        let out = inspect::header(ui, icon, Title::Edit(&mut name, "Layer name"), "", &[self.active_button(id)], |ui| {
            inspect::weak(ui, &children_text(children));
        });
        if out.renamed {
            self.set_kind(id, NodeKind::Layer(Layer { name, ..l.clone() }), "Rename layer");
        }
        if out.clicked.is_some() {
            self.active_toggle(id);
        }
    }

    fn layer_body(&mut self, ui: &mut egui::Ui, id: NodeId) {
        let Some(NodeKind::Layer(mut l)) = self.session.map.get(id).map(|n| n.kind.clone()) else { return };
        if !self.section(ui, &Section { key: "layer", title: "Layer", icon: Some(("layers", TEXT_WEAK)), ..Default::default() }) {
            return;
        }
        let tip = "Importers and compiles skip this layer: reference geometry such as an imported map you are zoning";
        let label = "Leave out of exports";
        let out = inspect::row(ui, &Prop { label, key: "omit_from_export", tip, ..Default::default() }, |ui| {
            inspect::toggle(ui, &mut l.omit_from_export, false, label)
        });
        if out.changed {
            self.set_kind(id, NodeKind::Layer(l), "Leave layer out of exports");
        }
    }

    fn group_header(&mut self, ui: &mut egui::Ui, id: NodeId, g: &Group) {
        let map = &self.session.map;
        let copy = g.link.as_ref().and_then(|l| l.source);
        let path_name = |p: &NodeId| map.get(*p).map_or("a deleted path".to_string(), |n| format!("{} {}", n.kind.label(), p.0));
        let terrain = map.is_terrain(id);
        let subtitle = if let Some(made) = &g.generator {
            let spec =
                self.project.plugins.iter().find(|p| p.manifest.id == made.plugin).and_then(|p| p.manifest.commands.iter().find(|c| c.id == made.command));
            format!("{} generator", spec.map_or(made.command.as_str(), |c| c.label.as_str()))
        } else if let Some(src) = copy {
            format!("Linked copy of {}", map.get(src).map_or_else(|| "a missing group".to_string(), |n| n.kind.label()))
        } else if g.link.is_some() {
            let n = map.nodes().filter(|(n, _)| mapcraft_map::link::copy_of(map, *n).is_some_and(|(s, _)| s == id)).count();
            format!("Original of {n} linked copies")
        } else if let Some(op) = g.curve.as_deref() {
            match op {
                CurveOp::Sweep { path, .. } => format!("Sweep along {}", path_name(path)),
                CurveOp::Spin { .. } => "Spin".to_string(),
                CurveOp::Array { path, .. } => format!("Array along {}", path_name(path)),
                CurveOp::Repeat { copies, .. } => format!("Array of {copies}"),
                CurveOp::Tube(t) => format!("Tube along {}", path_name(&t.path)),
            }
        } else if g.mirror.is_some() {
            "Mirror group".to_string()
        } else if g.boolean {
            let ops: Vec<Operation> = map.get(id).map_or(Vec::new(), |n| n.children.iter().filter_map(|c| map.get(*c)?.kind.operation()).collect());
            let cuts = ops.iter().filter(|o| !o.is_add()).count();
            format!("Boolean: {} add, {cuts} subtract", ops.len() - cuts)
        } else if terrain {
            let n = map.get(id).map_or(0, |n| n.children.len());
            format!("Terrain of {n} displacement{}", if n == 1 { "" } else { "s" })
        } else {
            children_text(map.get(id).map_or(0, |n| n.children.len()))
        };
        let icon = if terrain {
            icons::TERRAIN
        } else {
            self.node_icon_of(&NodeKind::Group(Group {
                generator: g.generator.clone(),
                mirror: g.mirror,
                curve: g.curve.clone(),
                boolean: g.boolean,
                operation: g.operation,
                ..Group::default()
            }))
        };
        let buttons = if g.curve.is_none() && copy.is_none() { vec![self.active_button(id)] } else { Vec::new() };
        let mut name = g.name.clone();
        let out = inspect::header(ui, icon, Title::Edit(&mut name, "Group name"), "", &buttons, |ui| {
            inspect::weak(ui, &subtitle);
        });
        if out.renamed {
            self.set_kind(id, NodeKind::Group(Group { name, ..g.clone() }), "Rename group");
        }
        if out.clicked.is_some() {
            self.active_toggle(id);
        }
    }

    fn group_body(&mut self, ui: &mut egui::Ui, id: NodeId) {
        let Some(NodeKind::Group(g)) = self.session.map.get(id).map(|n| n.kind.clone()) else { return };
        if let Some(generator) = g.generator.clone() {
            self.painted_row(ui);
            self.generator_section(ui, id, generator);
        }
        if let Some(m) = g.mirror {
            self.mirror_section(ui, id, &g, m);
        }
        if let Some(op) = g.curve.as_deref().cloned() {
            self.curve_section(ui, id, op);
        }
        self.boolean_section(ui, id, &g);
        let link = g.link.as_deref().copied();
        if let Some(link) = link {
            self.link_section(ui, id, link);
        }
        if link.is_none_or(|l| l.source.is_none()) {
            let others = g.generator.is_some() || g.mirror.is_some() || g.curve.is_some() || g.boolean || link.is_some();
            self.brushes_section(ui, others);
        }
    }

    fn link_section(&mut self, ui: &mut egui::Ui, id: NodeId, link: mapcraft_map::Link) {
        let map = &self.session.map;
        let copies: Vec<NodeId> = map.nodes().filter(|(n, _)| mapcraft_map::link::copy_of(map, *n).is_some_and(|(s, _)| s == id)).map(|(n, _)| n).collect();
        let original = link.source.map(|s| (s, map.get(s).map_or_else(|| "a missing group".to_string(), |n| n.kind.label())));
        let (title, tip) = match &original {
            Some((_, name)) => ("Linked copy", format!("Shows {name}; edit the original and every copy follows.")),
            None => ("Linked original", "Edits here show in every copy; moving this group leaves the copies where they are.".to_string()),
        };
        if !self.section(ui, &Section { key: "link", title, tip: &tip, icon: Some(("link", TEXT_WEAK)), ..Default::default() }) {
            return;
        }
        let mut select = None;
        match original {
            Some((source, name)) => {
                inspect::row(ui, &Prop { label: "Original", key: "original", ..Default::default() }, |ui| {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if icon_button(ui, "cursor", "Select original", 22.0, false).on_hover_text("Select original").clicked() {
                            select = Some(vec![source]);
                        }
                        ui.with_layout(Layout::left_to_right(Align::Center), |ui| inspect::weak(ui, &name)).inner
                    })
                    .inner
                });
                let edit = format!("Edit the original in place  ({})", self.chord("tools.edit_link_here"));
                let real = format!("Turn this copy into ordinary objects  ({})", self.chord("tools.make_link_real"));
                let items = [
                    Action { icon: "pencil", label: "Edit here", tip: &edit, enabled: true },
                    Action { icon: "Unlinked", label: "Make real", tip: &real, enabled: true },
                ];
                match inspect::actions(ui, &items) {
                    Some(0) => self.run_action("tools.edit_link_here"),
                    Some(1) => self.run_action("tools.make_link_real"),
                    _ => {}
                }
            }
            None => {
                let count = copies.len().to_string();
                inspect::row(ui, &Prop { label: "Copies", key: "copies", ..Default::default() }, |ui| {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let b = ui.add_enabled_ui(!copies.is_empty(), |ui| icon_button(ui, "cursor", "Select copies", 22.0, false)).inner;
                        if b.on_hover_text("Select copies").clicked() {
                            select = Some(copies.clone());
                        }
                        ui.with_layout(Layout::left_to_right(Align::Center), |ui| inspect::weak(ui, &count)).inner
                    })
                    .inner
                });
            }
        }
        if let Some(ids) = select {
            self.session.selection = ids.into_iter().collect();
            self.mark_changed();
        }
    }

    fn switch_boolean(&mut self, op: Option<Operation>) {
        if let Some(op) = op {
            self.run_command(if op.is_add() { "tools.boolean_add" } else { "tools.boolean_subtract" });
        }
    }

    /// What a group does in the boolean group around it, and Apply for a boolean group.
    fn boolean_section(&mut self, ui: &mut egui::Ui, id: NodeId, g: &Group) {
        let map = &self.session.map;
        let part = mapcraft_map::boolean::part_op(map, id);
        if part.is_none() && !g.boolean {
            return;
        }
        let cuts = |c: &NodeId| map.get(*c).and_then(|n| n.kind.operation()).is_some_and(|o| !o.is_add());
        let mixed = !g.boolean && part == Some(Operation::Add) && map.get(id).is_some_and(|n| n.children.iter().any(cuts));
        let tip = "Everything that adds less everything that subtracts; games get only the result.";
        if !self.section(ui, &Section { key: "boolean", title: "Boolean", tip, icon: Some(("box_wireframe", icons::BOOLEAN)), ..Default::default() }) {
            return;
        }
        if part.is_some() {
            let op = boolean_row(ui, part.filter(|_| !mixed));
            self.switch_boolean(op);
        }
        if !g.boolean {
            return;
        }
        let tip = format!("Replace the brushes with the result as plain brushes  ({})", self.chord("tools.boolean_apply"));
        if inspect::actions(ui, &[Action { icon: "Unlinked", label: "Apply", tip: &tip, enabled: true }]).is_some() {
            self.run_action("tools.boolean_apply");
        }
    }

    fn mirror_section(&mut self, ui: &mut egui::Ui, id: NodeId, g: &Group, m: Mirror) {
        let icon = if m.axis == Axis::Z { "mirror_vertically" } else { "mirror_horizontally" };
        let section = Section {
            key: "mirror",
            title: "Mirror",
            tip: "The children are copied across the plane and kept in step.",
            icon: Some((icon, MIRROR)),
            ..Default::default()
        };
        if !self.section(ui, &section) {
            return;
        }
        let mut edited = m;
        let mut turned = false;
        inspect::row(ui, &Prop { label: "Axis", key: "axis", ..Default::default() }, |ui| {
            let axes = [(Axis::X, "X", "Mirror left and right"), (Axis::Y, "Y", "Mirror front and back"), (Axis::Z, "Z", "Mirror up and down")];
            let mut r = ui.scope(|ui| turned = Self::segmented(ui, &mut edited.axis, &axes)).response;
            if turned {
                r.mark_changed();
            }
            r
        });
        if turned {
            let children = self.session.map.get(id).map(|n| n.children.clone()).unwrap_or_default();
            edited.offset = self.session.mirror_offset(&children, edited.axis).unwrap_or(edited.offset);
        }
        inspect::row(ui, &Prop { label: "Plane at", key: "offset", ..Default::default() }, |ui| {
            inspect::num(ui, &mut edited.offset, -inspect::LIMIT..=inspect::LIMIT, 1.0, "", None)
        });
        let label = "Carry textures";
        inspect::row(ui, &Prop { label, key: "texture_lock", tip: "Copies carry their textures across the plane", ..Default::default() }, |ui| {
            inspect::toggle(ui, &mut edited.texture_lock, false, label)
        });
        if edited != m {
            self.set_kind(id, NodeKind::Group(Group { mirror: Some(edited), ..g.clone() }), "Edit mirror");
        }
        let tip = format!("Turn the mirrored half into ordinary objects and stop mirroring  ({})", self.chord("tools.mirror_make_real"));
        if inspect::actions(ui, &[Action { icon: "Unlinked", label: "Make real", tip: &tip, enabled: true }]).is_some() {
            self.run_action("tools.mirror_make_real");
        }
    }

    fn prefab_header(&mut self, ui: &mut egui::Ui, p: &Prefab) {
        let stem = std::path::Path::new(&p.path).file_stem().map_or_else(|| p.path.clone(), |s| s.to_string_lossy().into_owned());
        let icon = self.node_icon_of(&NodeKind::Prefab(Prefab::default()));
        let local = format!("Make local: turn this instance into ordinary objects  ({})", self.chord("prefab.make_local"));
        let buttons = [
            HeaderButton { icon: "folder_open", label: "Open prefab", tip: "Open prefab: edit the prefab's own map", on: false },
            HeaderButton { icon: "Unlinked", label: "Make local", tip: &local, on: false },
        ];
        let out = inspect::header(ui, icon, Title::Fixed(&stem), "", &buttons, |ui| {
            inspect::weak(ui, &p.path).on_hover_text(p.path.as_str());
        });
        match out.clicked {
            Some(0) => {
                if let Ok(path) = craft_docpath::resolve_absolute(&p.path, self.session.path.as_deref()) {
                    self.open_dialog_path(path);
                }
            }
            Some(1) => self.run_action("prefab.make_local"),
            _ => {}
        }
    }

    fn prefab_body(&mut self, ui: &mut egui::Ui, id: NodeId) {
        let Some(NodeKind::Prefab(p)) = self.session.map.get(id).map(|n| n.kind.clone()) else { return };
        let mut edited = p.clone();
        if self.section(ui, &Section { key: "prefab.transform", title: "Transform", icon: Some(("arrow_axes", TEXT_WEAK)), ..Default::default() }) {
            let pasted = |out: inspect::RowOut| out.pasted.and_then(|t| inspect::vec3_of(&t, false));
            let text = inspect::spaced(&edited.origin.to_array());
            let out = inspect::row(ui, &Prop { label: "Origin", key: "origin", wide: true, vector: Some(&text), ..Default::default() }, |ui| {
                inspect::vec(ui, edited.origin.as_mut(), inspect::XYZ, -inspect::LIMIT..=inspect::LIMIT, 1.0, "", [false; 3]).0
            });
            if let Some(v) = pasted(out) {
                edited.origin = v.into();
            }
            let text = inspect::spaced(&edited.angles.to_array());
            let out = inspect::row(ui, &Prop { label: "Angles", key: "angles", wide: true, vector: Some(&text), ..Default::default() }, |ui| {
                inspect::vec(ui, edited.angles.as_mut(), inspect::PYR, -inspect::ANGLE_LIMIT..=inspect::ANGLE_LIMIT, 1.0, "°", [false; 3]).0
            });
            if let Some(v) = pasted(out) {
                edited.angles = v.into();
            }
        }
        let doc = self.session.path.clone();
        let Some(src) = crate::app::prefab_loader(&mut self.prefab_cache, doc)(&p.path) else {
            inspect::note(ui, Note::Error, "The prefab file cannot be loaded.");
            self.commit_prefab(id, &p, edited);
            return;
        };
        let section = Section {
            key: "prefab.overrides",
            title: "Overrides",
            badge: p.overrides.len().to_string(),
            tip: "Changes here apply to this instance only.",
            ..Default::default()
        };
        if self.section(ui, &section) {
            let filtering = inspect::filtering(ui);
            for (eid, n) in src.nodes() {
                let Some(e) = n.kind.entity().filter(|_| matches!(n.kind, NodeKind::Entity(_))) else { continue };
                let entity_label = n.kind.label();
                inspect::subheading(ui, Some(self.node_icon_of(&n.kind)), &entity_label);
                let class = self.project.game.class(&e.classname);
                // Overrides apply after the instance is placed, so a moved origin would land in world space.
                for (k, original) in e.properties.iter().filter(|(k, _)| k != "origin") {
                    let pos = edited.overrides.iter().position(|o| o.node == eid && o.key == *k);
                    let current = pos.and_then(|i| edited.overrides.get(i)).and_then(|o| o.value.clone()).unwrap_or_else(|| original.clone());
                    let label = if filtering { format!("{entity_label}: {k}") } else { k.clone() };
                    let prop = Prop {
                        label: &label,
                        key: k,
                        val: if pos.is_some() { Val::Set } else { Val::Default },
                        slot: if pos.is_some() { Slot::Revert } else { Slot::None },
                        ..Default::default()
                    };
                    let fgd = class.as_ref().and_then(|c| c.property(k));
                    let values = [current.clone()];
                    let vid = egui::Id::new(("override", id.0, eid.0, k));
                    let mut change = Change::None;
                    let out = inspect::row(ui, &prop, |ui| match fgd {
                        Some(fp) => {
                            let (r, c) = inspect::fgd_value(ui, vid, fp, &label, &values, &[]);
                            change = c;
                            r
                        }
                        None => {
                            let mut v = current.clone();
                            let r = inspect::text(ui, &mut v, "", false);
                            if r.changed() {
                                change = Change::Set(v);
                            }
                            r
                        }
                    });
                    if out.slot {
                        if let Some(i) = pos.filter(|i| *i < edited.overrides.len()) {
                            edited.overrides.remove(i);
                        }
                    } else if let Some(v) = change.apply(&current) {
                        let o = PropertyOverride { node: eid, key: k.clone(), value: Some(v) };
                        match pos.and_then(|i| edited.overrides.get_mut(i)) {
                            Some(slot) => *slot = o,
                            None => edited.overrides.push(o),
                        }
                    }
                }
            }
        }
        self.commit_prefab(id, &p, edited);
    }

    fn commit_prefab(&mut self, id: NodeId, old: &Prefab, new: Prefab) {
        if *old != new {
            self.set_kind(id, NodeKind::Prefab(new), "Edit prefab");
        }
    }

    fn picked_faces(&self) -> Vec<(NodeId, Face)> {
        let map = &self.session.map;
        self.session.face_selection.iter().filter_map(|(id, f)| Some((*id, map.get(*id)?.kind.brush()?.faces.iter().find(|x| x.id == *f)?.clone()))).collect()
    }

    /// The picked faces of generators, or else the selection's, that were painted by hand.
    pub(crate) fn painted_by_hand(&self) -> std::rc::Rc<BTreeSet<(NodeId, FaceId)>> {
        let (map, picked) = (&self.session.map, &self.session.face_selection);
        let painted = |id: NodeId| mapcraft_engine::painted_faces(map, id);
        if self.tool == Tool::Face {
            let brushes: BTreeSet<NodeId> = picked.iter().map(|(id, _)| *id).collect();
            return std::rc::Rc::new(brushes.into_iter().flat_map(painted).filter(|f| picked.contains(f)).collect());
        }
        self.selected(|s| &mut s.painted, || std::rc::Rc::new(self.session.selection.iter().copied().flat_map(painted).collect()))
    }

    /// How many faces [`Self::painted_by_hand`] finds, with an arrow that gives them back to their generator.
    fn painted_row(&mut self, ui: &mut egui::Ui) {
        let text = match self.painted_by_hand().len() {
            0 => return,
            1 => "1 face".to_string(),
            n => format!("{n} faces"),
        };
        let prop = Prop {
            label: "Painted by hand",
            key: "painted",
            tip: "Faces painted or aligned by hand keep that when the generator's settings change; the arrow gives them back to the settings",
            slot: Slot::Revert,
            ..Default::default()
        };
        if inspect::row(ui, &prop, |ui| inspect::weak(ui, &text)).slot {
            self.reset_painted_faces();
        }
    }

    /// Builds the generators of [`Self::painted_by_hand`] again with those faces as the parameters have them.
    pub(crate) fn reset_painted_faces(&mut self) {
        let mut groups: BTreeMap<NodeId, BTreeSet<(NodeId, FaceId)>> = BTreeMap::new();
        for face in self.painted_by_hand().iter() {
            if let Some(group) = mapcraft_engine::generator_group(&self.session.map, face.0) {
                groups.entry(group).or_default().insert(*face);
            }
        }
        for (id, faces) in groups {
            let Some(NodeKind::Group(Group { generator: Some(g), .. })) = self.session.map.get(id).map(|n| n.kind.clone()) else { continue };
            let made = self.rebuild(id, g).and_then(|(g, frags)| self.session.reset_paint(id, g, frags, &faces).map_err(|e| e.to_string()));
            if let Err(e) = made {
                self.status = e;
            }
        }
        self.session.end_coalesce();
        self.mark_changed();
    }

    fn faces_header(&mut self, ui: &mut egui::Ui) {
        let faces = self.picked_faces();
        let brushes: BTreeSet<NodeId> = faces.iter().map(|(id, _)| *id).collect();
        let title = match faces.len() {
            0 => "No faces".to_string(),
            1 => "1 face".to_string(),
            n => format!("{n} faces"),
        };
        let subtitle = match brushes.len() {
            0 => "Face tool".to_string(),
            1 => "on 1 brush".to_string(),
            n => format!("on {n} brushes"),
        };
        inspect::header(ui, ("face", TEXT_WEAK), Title::Fixed(&title), "", &[], |ui| {
            inspect::weak(ui, &subtitle);
        });
    }

    fn faces_body(&mut self, ui: &mut egui::Ui) {
        let faces = self.picked_faces();
        let Some((_, first)) = faces.first().cloned() else {
            ui.add_space(4.0);
            inspect::note(ui, Note::Info, "Click faces in the 3D view; Ctrl+click adds one more, Shift+click the row up to it.");
            inspect::note(ui, Note::Info, "Alt+click picks a face's material, Alt+right click applies the current one.");
            return;
        };

        self.uv_section(ui);
        if self.section(ui, &Section { key: "face.material", title: "Surface", icon: Some(("swatches", TEXT_WEAK)), ..Default::default() }) {
            let materials = face_materials(faces.iter().map(|(_, f)| f));
            let mixed = materials.len() != 1;
            let picked = material_row(ui, &self.project, &mut self.thumbs, &mut self.prefs, &self.session.tex.material, &materials);
            self.painted_row(ui);
            self.shader_material_button(ui);
            self.inspect_material_button(ui, (!mixed).then_some(first.material.as_str()));
            if let Some(m) = picked.dropped.or_else(|| picked.bucket.then(|| self.session.tex.material.clone())) {
                self.face_edit("Apply material", None, move |f| f.material = m.clone());
            }
            if let Some((old, new)) = picked.swap {
                self.face_edit("Replace material", None, move |f| {
                    if f.material == old {
                        f.material = new.clone();
                    }
                });
            }
            let tip = "Material, alignment and attributes of the face last copied (Ctrl+C) or Alt+clicked, wrapped across shared edges (Ctrl+V)";
            if inspect::actions(ui, &[Action { icon: "clipboard", label: "Paste face", tip, enabled: self.picked_face.is_some() }]).is_some()
                && let Some(src) = self.picked_face.clone()
            {
                let r = self.session.paste_face(&src);
                self.after_edit(r);
            }
        }

        if self.section(ui, &Section { key: "face.align", title: "Alignment", icon: Some(("angle", TEXT_WEAK)), ..Default::default() }) {
            let differs = |f: &dyn Fn(&Face) -> f64| faces.iter().any(|(_, x)| f(x) != f(&first));
            let shown_offset = [first.u.offset, first.v.offset];
            let shown_scale = [first.u.scale, first.v.scale];
            let (mut offset, mut scale) = (shown_offset, shown_scale);
            let offset_mixed = [differs(&|f| f.u.offset), differs(&|f| f.v.offset)];
            let scale_mixed = [differs(&|f| f.u.scale), differs(&|f| f.v.scale)];
            let rot_mixed = differs(&|f| f.rotation);
            let (mut moved, mut moved_drag) = (None, false);
            inspect::row(ui, &Prop { label: "Offset", key: "offset", val: mixed_val(offset_mixed.contains(&true)), ..Default::default() }, |ui| {
                let (r, axis) = inspect::vec(ui, &mut offset, inspect::UV, -inspect::LIMIT..=inspect::LIMIT, 1.0, "", offset_mixed);
                (moved, moved_drag) = (axis, r.dragged());
                r
            });
            let (mut scaled, mut scaled_drag) = (None, false);
            inspect::row(ui, &Prop { label: "Texture scale", key: "scale", val: mixed_val(scale_mixed.contains(&true)), ..Default::default() }, |ui| {
                let (r, axis) = inspect::vec(ui, &mut scale, inspect::UV, -inspect::LIMIT..=inspect::LIMIT, 0.01, "", scale_mixed);
                (scaled, scaled_drag) = (axis, r.dragged());
                r
            });
            let mut rot = first.rotation;
            let rotated = inspect::row(ui, &Prop { label: "Rotation", key: "rotation", val: mixed_val(rot_mixed), ..Default::default() }, |ui| {
                inspect::num(ui, &mut rot, -inspect::ANGLE_LIMIT..=inspect::ANGLE_LIMIT, 1.0, "°", rot_mixed.then_some("mixed"))
            })
            .changed;
            let mut justify = None;
            inspect::row(ui, &Prop { label: "Justify", key: "justify", ..Default::default() }, |ui| {
                let items = [
                    ("expand", "Fit", "Fit the texture to the face"),
                    ("arrow_left_to_line", "Justify left", "Justify left"),
                    ("arrow_right_to_line", "Justify right", "Justify right"),
                    ("arrow_up_to_line", "Justify top", "Justify top"),
                    ("arrow_down_to_line", "Justify bottom", "Justify bottom"),
                    ("reticle", "Center", "Center the texture on the face"),
                ];
                ui.scope(|ui| justify = inspect::icons(ui, &items)).response
            });
            let mut align = None;
            inspect::row(ui, &Prop { label: "Align", key: "align", ..Default::default() }, |ui| {
                ui.scope(|ui| align = inspect::icons(ui, &[("globe", "Align to world", "Align to world"), ("face", "Align to face", "Align to face")])).response
            });
            let lightmaps: Vec<Option<&String>> = faces.iter().map(|(_, f)| f.attrs.get("lightmapscale")).collect();
            let any = lightmaps.iter().any(Option::is_some);
            let lm_mixed = lightmaps.iter().any(|v| *v != lightmaps.first().copied().flatten());
            let mut lightmap = lightmaps.iter().flatten().next().and_then(|s| s.trim().parse::<i64>().ok()).unwrap_or(1);
            let shown = if lm_mixed {
                Some("mixed")
            } else if !any {
                Some("default")
            } else {
                None
            };
            let lm_prop = Prop {
                label: "Lightmap scale",
                key: "lightmapscale",
                tip: "Lightmap texels per world unit on this face; the game's default applies when unset",
                val: if lm_mixed {
                    Val::Mixed
                } else if any {
                    Val::Set
                } else {
                    Val::Default
                },
                slot: if any { Slot::Revert } else { Slot::None },
                ..Default::default()
            };
            let lm = inspect::row(ui, &lm_prop, |ui| inspect::num(ui, &mut lightmap, 1..=65536, 1.0, "", shown));
            let modes = faces.iter().map(|(_, f)| f.anti_tile()).collect();
            let anti_tile = anti_tile_row(ui, "face-anti-tile", &modes, faces.iter().any(|(_, f)| self.project.pixel_face(f)));

            for (axis, dragged, new, old, key, is_scale) in [
                (moved, moved_drag, offset, shown_offset, ["face-offset-u", "face-offset-v"], false),
                (scaled, scaled_drag, scale, shown_scale, ["face-scale-u", "face-scale-v"], true),
            ] {
                let Some((i, (new, old), key)) = axis.and_then(|i| Some((i, (*new.get(i)?, *old.get(i)?), *key.get(i)?))) else { continue };
                let delta = new - old;
                self.face_edit("Edit texture", Some(key), move |f| {
                    let a = if i == 0 { &mut f.u } else { &mut f.v };
                    let (current, slot) = if is_scale { (a.scale, &mut a.scale) } else { (a.offset, &mut a.offset) };
                    let v = if dragged { current + delta } else { new };
                    // A delta on mixed faces can land near zero, which would collapse the texture.
                    if v.is_finite() && (!is_scale || v.abs() >= 1e-3) {
                        *slot = v;
                    }
                });
            }
            if rotated {
                let delta = rot - first.rotation;
                self.face_edit("Rotate texture", Some("face-rot"), move |f| f.rotate_texture(delta));
            }
            let modes = [Justify::Fit, Justify::Left, Justify::Right, Justify::Top, Justify::Bottom, Justify::Center];
            if let Some(mode) = justify.and_then(|i| modes.get(i).copied()) {
                self.justify_faces(mode);
            }
            match align {
                Some(0) => self.face_edit("Align to world", None, |f| f.align_to_world()),
                Some(1) => self.face_edit("Align to face", None, |f| f.align_to_face()),
                _ => {}
            }
            if lm.slot {
                self.face_edit("Lightmap scale", None, |f| {
                    f.attrs.remove("lightmapscale");
                });
            } else if lm.changed {
                let v = lightmap.to_string();
                self.face_edit("Lightmap scale", Some("face-lm"), move |f| {
                    f.attrs.insert("lightmapscale".into(), v.clone());
                });
            }
            if let Some(mode) = anti_tile {
                self.face_edit("Anti-tiling", None, move |f| f.set_anti_tile(mode));
            }
        }

        let any = faces.iter().any(|(_, f)| f.disp.is_some());
        self.displacement_section(ui, any);
        self.noise_section(ui, any);
    }

    /// The picked faces' UV editor, at the top of the face panel.
    fn uv_section(&mut self, ui: &mut egui::Ui) {
        let badge = self.uv_reference().map(|(_, s)| format!("{}x{}", s.x, s.y)).unwrap_or_default();
        let tip = format!("Fit the picked faces in the view ({} over it, or double click)", self.chord("uv.fit"));
        let fit = HeaderButton { icon: crate::icons::action_icon("uv.fit").unwrap_or("help"), label: "Fit UV View", tip: &tip, on: false };
        let section = Section { key: "face.uv", title: "UV", badge, icon: Some(("unwrap", TEXT_WEAK)), action: Some(fit), ..Default::default() };
        let (open, fit) = self.section_with(ui, &section);
        if fit {
            // uv.fit fits only the view under the pointer, and the bar belongs to this one.
            self.uv_hovered = Some(crate::uv::UvView::Inspector);
            self.run_action("uv.fit");
        }
        if open && !inspect::filtering(ui) {
            let w = ui.available_width();
            let (_, rect) = ui.allocate_space(egui::vec2(w, w.clamp(160.0, 360.0)));
            self.uv_view(ui, crate::uv::UvView::Inspector, rect);
        }
    }

    /// Making, removing and heightmapping displacements on the picked faces.
    fn displacement_section(&mut self, ui: &mut egui::Ui, any: bool) {
        if !self.section(ui, &Section { key: "face.disp", title: "Displacement", icon: Some(("mountains", TEXT_WEAK)), closed: !any, ..Default::default() }) {
            return;
        }
        inspect::row(ui, &Prop { label: "Power", key: "power", tip: "Rows and columns of the grid a displacement gets", ..Default::default() }, |ui| {
            let before = self.disp_power;
            let w = ui.available_width();
            let mut r = egui::ComboBox::from_id_salt("disp-power")
                .selected_text(format!("Power {}", self.disp_power))
                .width(w)
                .show_ui(ui, |ui| {
                    for p in 2..=mapcraft_map::disp::MAX_POWER {
                        let n = (1 << p) + 1;
                        ui.selectable_value(&mut self.disp_power, p, format!("Power {p} ({n} by {n})"));
                    }
                })
                .response;
            if self.disp_power != before {
                r.mark_changed();
            }
            r
        });
        let items = [
            Action {
                icon: "grid_fine",
                label: if any { "Set power" } else { "Make" },
                tip: "Turns four-cornered faces into a grid you can sculpt",
                enabled: true,
            },
            Action { icon: "trash_can", label: "Remove displacement", tip: "Turns the picked displacements back into flat faces", enabled: any },
        ];
        match inspect::actions(ui, &items) {
            Some(0) => {
                let r = self.session.displace_faces(self.disp_power).map(|_| ());
                self.after_edit(r);
            }
            Some(1) => {
                let r = self.session.remove_displacements();
                self.after_edit(r);
            }
            _ => {}
        }
        let readonly = (!any).then_some("Make a displacement first.");
        let tip = "The height a heightmap's black maps to";
        let black = inspect::row(ui, &Prop { label: "Black height", key: "black", tip, readonly, ..Default::default() }, |ui| {
            inspect::num(ui, &mut self.heightmap_range.0, -inspect::LIMIT..=inspect::LIMIT, 4.0, "", None)
        });
        let tip = "The height a heightmap's white maps to";
        let white = inspect::row(ui, &Prop { label: "White height", key: "white", tip, readonly, ..Default::default() }, |ui| {
            inspect::num(ui, &mut self.heightmap_range.1, -inspect::LIMIT..=inspect::LIMIT, 4.0, "", None)
        });
        if black.changed || white.changed {
            self.retune_heightmap();
        }
        let load =
            [Action { icon: "folder_open", label: "Load heightmap…", tip: "A grayscale image stretched over all the picked displacements", enabled: any }];
        if inspect::actions(ui, &load).is_some() {
            self.load_heightmap();
        }
        inspect::note(ui, Note::Info, &format!("Sculpt with the Sculpt tool ({}).", self.chord("tool.sculpt")));
        self.blend_rows(ui, any);
    }

    /// The second material of the picked displacements and the ways to fill its shares.
    fn blend_rows(&mut self, ui: &mut egui::Ui, any: bool) {
        let displaced: Vec<(NodeId, Face)> = self.picked_faces().into_iter().filter(|(_, f)| f.disp.is_some()).collect();
        let layers: BTreeSet<Option<&str>> = displaced.iter().map(|(_, f)| f.blend_layer()).collect();
        let (mixed, has) = (layers.len() > 1, layers.iter().any(Option::is_some));
        let name = match layers.first() {
            _ if mixed => "mixed".to_string(),
            Some(Some(m)) => m.to_string(),
            _ => "none".to_string(),
        };
        let ctx = ui.ctx().clone();
        let thumb = if mixed || !has { None } else { inspect::material_thumb(&self.project, &mut self.thumbs, &ctx, &name) };
        let readonly = (!any).then_some("Make a displacement first.");
        let prop = Prop {
            label: "Blend material",
            key: "blend_material",
            tip: "The second material painted into these displacements",
            val: if mixed {
                Val::Mixed
            } else if has {
                Val::Set
            } else {
                Val::Default
            },
            slot: if has { Slot::Remove } else { Slot::None },
            readonly,
            ..Default::default()
        };
        let (mut browse, mut bucket, mut dropped) = (false, false, None);
        let out = inspect::row(ui, &prop, |ui| {
            let slot = inspect::material(ui, thumb, &name, "Blend material", mixed || !has, None);
            (browse, bucket, dropped) = (slot.response.clicked(), slot.bucket, slot.dropped);
            slot.response
        });
        let kinds = [("value", "Amount"), ("slope", "Slope"), ("height", "Height"), ("noise", "Noise")];
        inspect::row(
            ui,
            &Prop { label: "Blend fill", key: "blend_fill", tip: "What Fill blend sets each point's share by", readonly, ..Default::default() },
            |ui| inspect::choice(ui, egui::Id::new("blend-fill"), &mut self.blend_fill.kind, &kinds, false),
        );
        if self.blend_fill.kind == "height" && self.blend_fill.height.is_none() {
            self.blend_fill.height = Some(self.displaced_z_range(&displaced));
        }
        let fill = &mut self.blend_fill;
        let pair = |ui: &mut egui::Ui, v: &mut [f64; 2], keys: [&str; 2], tips: [&str; 2], range: std::ops::RangeInclusive<f64>, speed: f64, suffix: &str| {
            for ((label, key), (tip, x)) in ["From", "To"].into_iter().zip(keys).zip(tips.into_iter().zip(v.iter_mut())) {
                inspect::row(ui, &Prop { label, key, tip, readonly, ..Default::default() }, |ui| inspect::num(ui, x, range.clone(), speed, suffix, None));
            }
        };
        match fill.kind.as_str() {
            "slope" => {
                let tips = ["Steepness where the second material starts to show", "Steepness where only the second material shows"];
                pair(ui, &mut fill.slope, ["blend_slope_from", "blend_slope_to"], tips, 0.0..=90.0, 0.5, "°");
            }
            "height" => {
                let tips = ["Height where the second material starts to show", "Height where only the second material shows"];
                let h = fill.height.get_or_insert([0.0, 0.0]);
                pair(ui, h, ["blend_height_from", "blend_height_to"], tips, -inspect::LIMIT..=inspect::LIMIT, 4.0, "");
            }
            "noise" => {
                inspect::row(
                    ui,
                    &Prop { label: "Size", key: "blend_noise_size", tip: "Width of the noise's patches in units", readonly, ..Default::default() },
                    |ui| inspect::num(ui, &mut fill.noise_size, 1.0..=inspect::LIMIT, 4.0, "", None),
                );
                inspect::row(ui, &Prop { label: "Seed", key: "blend_seed", tip: "Another seed gives other patches", readonly, ..Default::default() }, |ui| {
                    inspect::num(ui, &mut fill.seed, 0..=u32::MAX, 1.0, "", None)
                });
                let tips = ["Noise value where the second material starts to show", "Noise value where only the second material shows"];
                pair(ui, &mut fill.noise, ["blend_noise_from", "blend_noise_to"], tips, 0.0..=1.0, 0.01, "");
            }
            _ => {
                inspect::row(
                    ui,
                    &Prop { label: "Amount", key: "blend_amount", tip: "The share Fill blend gives every point", readonly, ..Default::default() },
                    |ui| inspect::num(ui, &mut fill.amount, 0.0..=100.0, 1.0, "%", None),
                );
            }
        }
        let items = [
            Action { icon: "bucket_fill", label: "Fill blend", tip: "Sets the picked displacements' shares by the Blend fill row", enabled: any },
            Action { icon: "arrow_right_arrow_left", label: "Invert blend", tip: "Swaps the two materials' shares", enabled: any },
            Action { icon: "cross_in_square", label: "Clear blend", tip: "Shows only each face's own material again", enabled: any },
            Action {
                icon: "folder_open",
                label: "Load blend mask…",
                tip: "A grayscale image stretched over all the picked displacements; white is the second material",
                enabled: any,
            },
        ];
        let action = inspect::actions(ui, &items);
        inspect::note(ui, Note::Info, &format!("Paint it with the Sculpt tool's Paint mode ({}).", self.chord("sculpt.paint")));

        if browse {
            self.run_action("panel.materials");
        }
        if bucket {
            self.run_command("disp.blend_use_current");
        }
        if let Some(m) = dropped {
            let r = self.session.set_blend_material(Some(&m)).map(|_| ());
            self.after_edit(r);
        }
        if out.slot {
            self.run_command("disp.blend_remove");
        }
        let fill = match action {
            Some(0) => Some(self.blend_fill.fill()),
            Some(1) => Some(BlendFill::Invert),
            Some(2) => Some(BlendFill::Value(0.0)),
            Some(3) => {
                self.load_blend_mask();
                None
            }
            _ => None,
        };
        if let Some(fill) = fill {
            let r = self.session.fill_blend(fill).map(|_| ());
            self.after_edit(r);
        }
    }

    /// The lowest and highest Z of these displaced faces' points.
    fn displaced_z_range(&self, faces: &[(NodeId, Face)]) -> [f64; 2] {
        let mut range = [f64::INFINITY, f64::NEG_INFINITY];
        for (id, face) in faces {
            let Some(b) = self.session.map.get(*id).and_then(|n| n.kind.brush()) else { continue };
            let (Ok(solid), Some(i)) = (b.solid(), b.faces.iter().position(|f| f.id == face.id)) else { continue };
            for p in b.displaced(&solid).into_iter().filter(|(k, _)| *k == i).flat_map(|(_, pts)| pts) {
                range = [range[0].min(p.z), range[1].max(p.z)];
            }
        }
        if range[0] <= range[1] { range } else { [0.0, 512.0] }
    }

    /// Noise to use as the heightmap; edits reshape the last applied noise live.
    fn noise_section(&mut self, ui: &mut egui::Ui, any: bool) {
        let tip = "Noise made as Godot's FastNoiseLite makes it, stretched between Black height and White height";
        if !self.section(ui, &Section { key: "face.noise", title: "Noise", tip, icon: Some(("wave", TEXT_WEAK)), closed: !any, ..Default::default() }) {
            return;
        }
        let readonly = (!any).then_some("Make a displacement first.");
        let prop = |label, key, tip| Prop { label, key, tip, readonly, ..Default::default() };
        fn num<N: egui::emath::Numeric>(ui: &mut egui::Ui, p: &Prop, v: &mut N, range: std::ops::RangeInclusive<N>, speed: f64) -> bool {
            inspect::row(ui, p, |ui| inspect::num(ui, v, range, speed, "", None)).changed
        }
        let n = &mut self.height_noise;
        let tip = "The noise each point's height comes from";
        let mut changed = inspect::row(ui, &prop("Type", "noise_type", tip), |ui| pick(ui, "noise-type", &mut n.kind, &NOISE_TYPES)).changed;
        changed |= num(ui, &prop("Seed", "noise_seed", "Another seed gives another surface"), &mut n.seed, 0..=1 << 30, 1.0);
        let tip = "Bumps per pixel of a 512 pixel image laid over the picked displacements";
        changed |= num(ui, &prop("Frequency", "noise_frequency", tip), &mut n.frequency, 0.0001..=1.0, 0.0001);
        changed |= inspect::row(ui, &prop("Offset", "noise_offset", "Slides the noise, in pixels"), |ui| {
            inspect::vec(ui, &mut n.offset, inspect::UV, -inspect::LIMIT..=inspect::LIMIT, 1.0, "", [false; 2]).0
        })
        .changed;
        let tip = "How layers of finer noise add up";
        changed |= inspect::row(ui, &prop("Fractal", "noise_fractal", tip), |ui| pick(ui, "noise-fractal", &mut n.fractal, &FRACTALS)).changed;
        if n.fractal != FractalType::None {
            changed |= num(ui, &prop("Octaves", "noise_octaves", "Layers of finer noise"), &mut n.octaves, 1..=10, 0.05);
            changed |= num(ui, &prop("Lacunarity", "noise_lacunarity", "How much finer each layer is"), &mut n.lacunarity, 0.0..=16.0, 0.01);
            changed |= num(ui, &prop("Gain", "noise_gain", "How much each layer adds"), &mut n.gain, 0.0..=4.0, 0.01);
            let tip = "Makes a layer add less where the layers before it are low";
            changed |= num(ui, &prop("Weighted strength", "noise_weighted", tip), &mut n.weighted_strength, 0.0..=1.0, 0.01);
        }
        let tip = "Share of each side that eases down to Black height";
        changed |= num(ui, &prop("Edge falloff", "noise_falloff", tip), &mut n.edge_falloff, 0.0..=0.5, 0.005);
        let tip = "Keeps the noise to a band as wide as Edge falloff around the edges and flattens the middle to Black height, to box a level in";
        changed |= inspect::row(ui, &prop("Flat center", "noise_flat_center", tip), |ui| ui.checkbox(&mut n.flat_center, "")).changed;
        changed |= num(ui, &prop("Terraces", "noise_terraces", "Steps the heights climb in; 0 keeps them smooth"), &mut n.terraces, 0..=64, 0.05);
        let presets = HeightNoise::presets();
        let icons = ["wave", "mountains", "footsteps", "bullseye", "pyramid"];
        let tip = "Sets the rows above to this starting point and applies it";
        let mut items: Vec<Action> = presets.iter().zip(icons).map(|(&(label, _), icon)| Action { icon, label, tip, enabled: any }).collect();
        items.push(Action { icon: "magic_wand", label: "Apply noise", tip: "Stretches this noise over all the picked displacements", enabled: any });
        match inspect::actions(ui, &items) {
            Some(i) => {
                if let Some((_, p)) = presets.get(i) {
                    self.height_noise = *p;
                }
                let (low, high) = self.heightmap_range;
                let r = self.session.apply_noise(&self.height_noise, low, high);
                self.after_edit(r);
            }
            None if changed => self.retune_heightmap(),
            None => {}
        }
    }

    /// Applies the last heightmap or noise again after its heights or noise changed, one undo step per drag.
    fn retune_heightmap(&mut self) {
        let (low, high) = self.heightmap_range;
        match self.session.retune_heightmap(&self.height_noise, low, high, Some("heightmap")) {
            Ok(false) => {}
            r => self.after_edit(r.map(|_| ())),
        }
    }

    fn after_edit(&mut self, result: Result<(), mapcraft_engine::EngineError>) {
        if let Err(e) = result {
            self.status = e.to_string();
        }
        self.mark_changed();
    }

    /// Asks for a grayscale image; `None` when cancelled or unreadable.
    fn pick_gray_image(&mut self) -> Option<image::ImageBuffer<image::Luma<f32>, Vec<f32>>> {
        let path = rfd::FileDialog::new().add_filter("Image", &["png", "jpg", "jpeg", "tga", "bmp", "tif", "tiff", "exr"]).pick_file()?;
        match image::open(&path) {
            Ok(i) => Some(i.to_luma32f()),
            Err(e) => {
                self.status = format!("cannot read {}: {e}", path.display());
                None
            }
        }
    }

    fn load_heightmap(&mut self) {
        let Some(img) = self.pick_gray_image() else { return };
        let (w, h) = (img.width() as usize, img.height() as usize);
        let (low, high) = self.heightmap_range;
        let r = self.session.apply_heightmap(img.as_raw(), w, h, low, high);
        self.after_edit(r);
    }

    fn load_blend_mask(&mut self) {
        let Some(img) = self.pick_gray_image() else { return };
        let r = self.session.apply_blend_mask(img.as_raw(), img.width() as usize, img.height() as usize);
        self.after_edit(r);
    }

    fn face_edit(&mut self, label: &str, coalesce: Option<&str>, f: impl Fn(&mut Face)) {
        if let Err(e) = self.session.edit_faces(label, coalesce, f) {
            self.status = e.to_string();
        }
        self.mark_changed();
    }

    fn justify_faces(&mut self, mode: Justify) {
        let mut polys = BTreeMap::new();
        for (id, face) in &self.session.face_selection {
            let Some(b) = self.session.map.get(*id).and_then(|n| n.kind.brush()) else { continue };
            let (Ok(solid), Some(i)) = (b.solid(), b.faces.iter().position(|f| f.id == *face)) else { continue };
            let Some(Some(w)) = solid.faces.get(i) else { continue };
            let size = b.faces.get(i).map_or(DVec2::splat(64.0), |f| crate::uv::texture_size(self.gpu.as_ref().map(|g| &g.renderer), &f.material));
            polys.insert(*face, (w.0.clone(), size));
        }
        self.face_edit("Justify texture", None, move |f| {
            if let Some((poly, size)) = polys.get(&f.id) {
                f.justify(poly, *size, mode);
            }
        });
    }

    fn set_kind(&mut self, id: NodeId, kind: NodeKind, label: &str) {
        if let Err(e) = self.session.set_kind(id, kind, label, Some(&format!("edit:{}", id.0))) {
            self.status = e.to_string();
        }
        self.mark_changed();
    }

    /// Outputs of other entities that target this one by name.
    fn inputs_to(&self, id: NodeId) -> Vec<(NodeId, Connection)> {
        let Some(name) = self.session.map.get(id).and_then(|n| n.kind.entity()).and_then(|e| e.get("targetname")).filter(|n| !n.is_empty()) else {
            return Vec::new();
        };
        self.session
            .map
            .nodes()
            .filter_map(|(src, n)| Some((src, n.kind.entity()?)))
            .flat_map(|(src, e)| e.connections.iter().filter(|c| c.target == name).map(move |c| (src, c.clone())))
            .collect()
    }

    fn edit_brushes(&mut self, label: &str, coalesce: Option<&str>, f: impl Fn(&mut Brush)) {
        let ids = self.session.selected_brushes();
        let mut e = self.session.map.edit();
        for id in ids {
            let Some(mut b) = e.node(id).and_then(|n| n.kind.brush()).cloned() else { continue };
            f(&mut b);
            if let Err(err) = e.set_kind(id, NodeKind::Brush(b)) {
                self.status = err.to_string();
                return;
            }
        }
        let c = e.finish();
        self.session.apply_coalesced(label, c, coalesce);
        self.mark_changed();
    }
}

fn mixed_val(mixed: bool) -> Val {
    if mixed { Val::Mixed } else { Val::Set }
}

/// How many of `faces` show each material.
/// What the Brushes section shows of the selected brushes, which walking every face each frame made slow on a big selection.
pub(crate) struct FaceSummary {
    owners: BTreeSet<Option<String>>,
    materials: BTreeMap<String, usize>,
    shown: BTreeMap<String, usize>,
    scale: f64,
    mixed_scale: bool,
    anti_tile: BTreeSet<AntiTile>,
}

impl FaceSummary {
    fn of(map: &mapcraft_map::Map, ids: &[NodeId]) -> Self {
        let brushes = || ids.iter().filter_map(|id| map.get(*id)?.kind.brush());
        let faces = || brushes().flat_map(|b| &b.faces);
        let scale = faces().next().map_or(1.0, |f| f.u.scale.abs());
        Self {
            owners: ids.iter().map(|id| owner_class(map, *id)).collect(),
            materials: face_materials(faces()).into_iter().map(|(m, n)| (m.to_string(), n)).collect(),
            shown: count_materials(brushes()),
            scale,
            mixed_scale: faces().any(|f| f.u.scale.abs() != scale || f.v.scale.abs() != scale),
            anti_tile: faces().map(Face::anti_tile).collect(),
        }
    }
}

fn face_materials<'a>(faces: impl Iterator<Item = &'a Face>) -> BTreeMap<&'a str, usize> {
    let mut out = BTreeMap::new();
    for f in faces {
        *out.entry(f.material.as_str()).or_default() += 1;
    }
    out
}

/// How many faces of `brushes` show each material, as a face's own or as its displacement's second layer.
pub(crate) fn count_materials<'a>(brushes: impl Iterator<Item = &'a Brush>) -> BTreeMap<String, usize> {
    let mut out: BTreeMap<&str, usize> = BTreeMap::new();
    for f in brushes.flat_map(|b| &b.faces) {
        for name in [Some(f.material.as_str()), f.blend_layer()].into_iter().flatten().filter(|n| !n.is_empty()) {
            *out.entry(name).or_default() += 1;
        }
    }
    out.into_iter().map(|(name, n)| (name.to_string(), n)).collect()
}

/// The inspector fold that lists a Material row's materials under it.
const MATERIALS_FOLD: &str = "materials";

/// What a Material row over several faces asks for.
#[derive(Default)]
struct MaterialRow {
    /// The bucket was clicked: every face takes the current material.
    bucket: bool,
    /// A material dropped on the row, for every face.
    dropped: Option<String>,
    /// A material listed under the row, and the one to put in its place.
    swap: Option<(String, String)>,
}

/// The Material row of faces showing `materials`; when they show several, a click on it lists each in a slot of its own.
fn material_row(
    ui: &mut egui::Ui,
    project: &crate::project::Project,
    thumbs: &mut crate::thumbs::Thumbs,
    prefs: &mut craft_settings::SettingsStore<crate::prefs::Prefs>,
    current: &str,
    materials: &BTreeMap<&str, usize>,
) -> MaterialRow {
    let mixed = materials.len() != 1;
    let name = match materials.keys().next() {
        Some(m) if !mixed => m.to_string(),
        _ => format!("{} materials", materials.len()),
    };
    let thumb = if mixed { None } else { inspect::material_thumb(project, thumbs, ui.ctx(), &name) };
    let open = prefs.get().inspector_folds.get(MATERIALS_FOLD).copied().unwrap_or(false);
    let mut out = MaterialRow::default();
    let mut fold = false;
    inspect::row(ui, &Prop { label: "Material", key: "material", val: mixed_val(mixed), ..Default::default() }, |ui| {
        let slot = inspect::material(ui, thumb, &name, "Material", mixed, mixed.then_some(open));
        (fold, out.bucket, out.dropped) = (mixed && slot.response.clicked(), slot.bucket, slot.dropped);
        slot.response
    });
    if fold {
        prefs.update(|p| {
            p.inspector_folds.insert(MATERIALS_FOLD.into(), !open);
        });
    }
    if mixed && open {
        out.swap = inspect::material_list(ui, project, thumbs, current, materials);
    }
    out
}

fn children_text(n: usize) -> String {
    if n == 1 { "1 child".to_string() } else { format!("{n} children") }
}

/// The classname of the entity that owns brush `id`, or `None` for a world brush.
fn owner_class(map: &mapcraft_map::Map, id: NodeId) -> Option<String> {
    let parent = map.get(map.get(id)?.parent?)?;
    match &parent.kind {
        NodeKind::Entity(e) => Some(e.classname.clone()),
        _ => None,
    }
}

/// The six rows of one output; returns whether it changed and whether its remove slot was clicked.
fn connection_rows(
    ui: &mut egui::Ui,
    c: &mut Connection,
    number: &str,
    outputs: &[(String, String)],
    targets: &[(String, String)],
    inputs: &[(String, String)],
) -> (bool, bool) {
    let names: BTreeSet<&str> = targets.iter().map(|(n, _)| n.as_str()).collect();
    let label = |s: &str| format!("{s}{number}");
    let mut changed = false;
    let l = label("Output name");
    let id = ui.id();
    let mut gone = false;
    changed |= inspect::row(ui, &Prop { label: &l, key: "output", tip: "The event of this entity that fires", ..Default::default() }, |ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let remove = format!("Remove {l}");
            gone = icon_button(ui, "trash_can", &remove, 18.0, false).on_hover_text(remove.as_str()).clicked();
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| inspect::suggest(ui, id.with("output"), &mut c.output, "output", outputs, false)).inner
        })
        .inner
    })
    .changed;
    let l = label("Target");
    let warn = mapcraft_engine::is_unresolved(&names, &c.target);
    changed |= inspect::row(ui, &Prop { label: &l, key: "target", tip: "The name of the entity it reaches", warn, ..Default::default() }, |ui| {
        inspect::suggest(ui, id.with("target"), &mut c.target, "target", targets, false)
    })
    .changed;
    let l = label("Input");
    changed |= inspect::row(ui, &Prop { label: &l, key: "input", tip: "What the target does", ..Default::default() }, |ui| {
        inspect::suggest(ui, id.with("input"), &mut c.input, "input", inputs, false)
    })
    .changed;
    let l = label("Parameter");
    changed |= inspect::row(ui, &Prop { label: &l, key: "parameter", ..Default::default() }, |ui| inspect::text(ui, &mut c.param, "", false)).changed;
    let l = label("Delay");
    changed |= inspect::row(ui, &Prop { label: &l, key: "delay", tip: "Seconds before the input fires", ..Default::default() }, |ui| {
        inspect::num(ui, &mut c.delay, 0.0..=3600.0, 0.05, " s", None)
    })
    .changed;
    let l = label("Once");
    let mut once = c.times_to_fire == 1;
    let fired = inspect::row(ui, &Prop { label: &l, key: "once", tip: "Fire only the first time", ..Default::default() }, |ui| {
        inspect::toggle(ui, &mut once, false, &l)
    })
    .changed;
    if fired {
        c.times_to_fire = if once { 1 } else { -1 };
        changed = true;
    }
    (changed, gone)
}

/// An eye that shows whether something is visible; clicking it flips that.
fn visibility_toggle(ui: &mut egui::Ui, shown: bool) -> egui::Response {
    icon_button(ui, if shown { "eye" } else { "eye_closed" }, if shown { "Hide" } else { "Show" }, 20.0, false)
}

/// A search box with Godot's magnifying glass inside its right end.
/// A browser's count, with the Previews button on the right switching between pictures and a list of names,
/// and an add button labelled `add`; true when that was clicked.
pub(crate) fn count_and_previews(ui: &mut egui::Ui, count: &str, previews: &mut bool, add: &str) -> bool {
    let mut added = false;
    ui.horizontal(|ui| {
        ui.label(count);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let (name, tip) =
                if *previews { ("tileset", "Showing previews; click for a list") } else { ("list_unordered", "Showing a list; click for previews") };
            if icon_button(ui, name, "Previews", 22.0, false).on_hover_text(tip).clicked() {
                *previews = !*previews;
            }
            added = icon_button(ui, "plus", add, 22.0, false).on_hover_text(format!("{add}: copy files into the folder beside the map")).clicked();
        });
    });
    added
}

/// A scroll area that fills its panel, scrolled so row `reveal` of rows `height` tall sits in its middle.
fn scrolled_to(ui: &egui::Ui, reveal: Option<usize>, height: f32) -> egui::ScrollArea {
    let area = egui::ScrollArea::vertical().auto_shrink(false);
    let Some(row) = reveal else { return area };
    let top = row as f32 * (height + ui.spacing().item_spacing.y);
    area.vertical_scroll_offset((top - (ui.available_height() - height) / 2.0).max(0.0))
}

/// Whether a material browser lists `m` under the lowercase search `filter`; a search looks in hidden folders too.
pub(crate) fn material_listed(m: &crate::project::Material, filter: &str, hidden: &BTreeSet<String>) -> bool {
    if filter.is_empty() {
        return !m.browse_folder().is_some_and(|f| in_hidden_folder(&f, hidden));
    }
    m.name.to_lowercase().contains(filter) || m.browse_folder().is_some_and(|f| format!("{}/", f.to_lowercase()).contains(filter))
}

/// A material's picture as a button, lit when `selected`, over its short name; dragging it carries the material to a slot.
pub(crate) fn material_tile(ui: &mut egui::Ui, thumbs: &mut crate::thumbs::Thumbs, m: &crate::project::Material, selected: bool) -> egui::Response {
    let size = egui::Vec2::splat(crate::thumbs::SIZE as f32);
    let sense = egui::Sense::click_and_drag();
    let r = match thumbs.get(ui.ctx(), m) {
        Some(t) => ui.add(egui::Button::image(egui::Image::new((t.id(), size))).selected(selected).sense(sense)),
        None => {
            // A name the SDK does not list has no picture to wait for.
            let text = if m.image.is_none() && m.pixels.is_none() { "?" } else { "…" };
            // Added as the picture is and as big: a press on a tile that becomes another widget when its preview arrives is lost.
            ui.add(egui::Button::new(text).min_size(size + 2.0 * ui.spacing().button_padding).selected(selected).sense(sense))
        }
    };
    r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &m.name));
    if r.drag_started() {
        egui::DragAndDrop::set_payload(ui.ctx(), inspect::MaterialDrag(m.name.clone()));
    }
    ui.add(egui::Label::new(RichText::new(m.name.rsplit('/').next().unwrap_or(&m.name)).small()).truncate());
    r
}

/// Picture tiles in rows as wide as the panel, scrolled to item `reveal`; only the rows on screen are drawn.
pub(crate) fn tile_grid<T>(ui: &mut egui::Ui, items: &[T], reveal: Option<usize>, mut tile: impl FnMut(&mut egui::Ui, &T)) {
    let cell = crate::thumbs::SIZE as f32 + 8.0;
    let per_row = ((ui.available_width() / cell).floor() as usize).max(1);
    let rows = items.len().div_ceil(per_row);
    scrolled_to(ui, reveal.map(|i| i / per_row), cell + ROW).show_rows(ui, cell + ROW, rows, |ui, range| {
        for row in range {
            ui.horizontal(|ui| {
                for item in items.iter().skip(row * per_row).take(per_row) {
                    ui.vertical(|ui| {
                        ui.set_width(cell - 4.0);
                        tile(ui, item);
                    });
                }
            });
        }
    });
}

/// The pictures in `folder` as paths in the asset folders `roots`, with their file names, for picking a material's maps.
fn folder_images(folder: &std::path::Path, roots: &[std::path::PathBuf], extensions: &[String]) -> Vec<(String, String)> {
    let Some(root) = roots.iter().find(|r| folder.starts_with(r)) else { return Vec::new() };
    let mut out: Vec<(String, String)> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let path = e.path();
            let ext = path.extension()?.to_str()?;
            if !extensions.iter().any(|x| x.eq_ignore_ascii_case(ext)) {
                return None;
            }
            let rel = path.strip_prefix(root).ok()?.components().map(|c| c.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/");
            Some((rel, e.file_name().to_string_lossy().into_owned()))
        })
        .collect();
    out.sort();
    out
}

/// Whether `folder` is one of the `hidden` folders or inside one.
pub(crate) fn in_hidden_folder(folder: &str, hidden: &BTreeSet<String>) -> bool {
    hidden.iter().any(|h| folder.strip_prefix(h.as_str()).is_some_and(|rest| rest.is_empty() || rest.starts_with('/')))
}

/// The folders of a browser's items, by how many items each holds directly, as a tree whose
/// checkboxes hide a folder and all under it; clicking a name searches for that folder. True when
/// `hidden` changed.
pub(crate) fn folder_tree(ui: &mut egui::Ui, salt: &str, folders: &BTreeMap<String, usize>, hidden: &mut BTreeSet<String>, search: &mut String) -> bool {
    let mut totals: BTreeMap<&str, usize> = BTreeMap::new();
    for (folder, &n) in folders.iter().filter(|(f, _)| !f.is_empty()) {
        let mut path = folder.as_str();
        loop {
            *totals.entry(path).or_default() += n;
            let Some((parent, _)) = path.rsplit_once('/') else { break };
            path = parent;
        }
    }
    if totals.is_empty() {
        ui.label(RichText::new("Nothing here is in folders.").color(TEXT_WEAK));
        return false;
    }
    let before = hidden.clone();
    ui.horizontal(|ui| {
        if ui.add(icons::button(Some("eye"), "Show all").small()).clicked() {
            hidden.clear();
        }
        if ui.add(icons::button(Some("eye_closed"), "Hide all").small()).clicked() {
            *hidden = totals.keys().filter(|f| !f.contains('/')).map(|f| f.to_string()).collect();
        }
    });
    let parent = |f: &str| f.rsplit_once('/').map_or("", |(p, _)| p).to_string();
    let mut children: BTreeMap<String, Vec<&str>> = BTreeMap::new();
    for f in totals.keys() {
        children.entry(parent(f)).or_default().push(f);
    }
    let one_root = children.get("").is_some_and(|r| r.len() == 1);
    egui::ScrollArea::vertical().id_salt(salt).max_height(280.0).show(ui, |ui| {
        let mut stack: Vec<(&str, usize)> = children.get("").into_iter().flatten().rev().map(|f| (*f, 0)).collect();
        while let Some((folder, depth)) = stack.pop() {
            let id = ui.make_persistent_id((salt, folder));
            let kids = children.get(folder);
            let mut state = egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, one_root && depth == 0);
            ui.horizontal(|ui| {
                ui.add_space(depth as f32 * 14.0);
                if kids.is_some() {
                    state.show_toggle_button(ui, egui::collapsing_header::paint_default_icon);
                } else {
                    ui.add_space(ui.spacing().icon_width + ui.spacing().item_spacing.x);
                }
                let inherited = folder.rsplit_once('/').is_some_and(|(p, _)| in_hidden_folder(p, hidden));
                let mut shown = !inherited && !hidden.contains(folder);
                let tip = if inherited { "Hidden with the folder it is in" } else { "Show or hide this folder and all in it" };
                if ui.add_enabled(!inherited, egui::Checkbox::without_text(&mut shown)).on_hover_text(tip).on_disabled_hover_text(tip).changed() {
                    if shown {
                        hidden.remove(folder);
                    } else {
                        hidden.insert(folder.to_string());
                    }
                }
                let name = folder.rsplit('/').next().unwrap_or(folder);
                let total = totals.get(folder).copied().unwrap_or(0);
                if ui.selectable_label(false, format!("{name} ({total})")).on_hover_text(format!("Show only {folder}")).clicked() {
                    *search = format!("{folder}/");
                }
            });
            if state.is_open() {
                stack.extend(kids.into_iter().flatten().rev().map(|f| (*f, depth + 1)));
            }
            state.store(ui.ctx());
        }
    });
    *hidden != before
}

pub(crate) fn search_field(ui: &mut egui::Ui, text: &mut String, hint: &str) -> egui::Response {
    let edit = egui::TextEdit::singleline(text).hint_text(hint).margin(egui::Margin { left: 4, right: 22, top: 2, bottom: 2 });
    let r = ui.add(edit);
    let glass = Rect::from_center_size(r.rect.right_center() - egui::vec2(11.0, 0.0), egui::Vec2::splat(14.0));
    icons::paint(ui, "magnifying_glass", glass, 14.0, crate::chrome::TEXT_WEAK);
    r
}

/// A combo box whose popup opens with a focused search field; `contents` gets the lowercase query and returns true once it picks something.
pub(crate) fn search_combo(
    ui: &mut egui::Ui,
    id_salt: impl egui::AsIdSalt,
    width: f32,
    selected: impl Into<egui::WidgetText>,
    contents: impl FnOnce(&mut egui::Ui, &str) -> bool,
) {
    let id = ui.make_persistent_id(&id_salt).with("search");
    let combo = egui::ComboBox::from_id_salt(&id_salt).width(width).height(f32::INFINITY).selected_text(selected);
    let shown = combo.close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show_ui(ui, |ui| {
        let stored = ui.data(|d| d.get_temp::<String>(id));
        let opened = stored.is_none();
        let mut text = stored.unwrap_or_default();
        ui.spacing_mut().text_edit_width = ui.available_width();
        let r = search_field(ui, &mut text, "Search");
        if opened {
            r.request_focus();
        }
        let query = text.to_lowercase();
        ui.data_mut(|d| d.insert_temp(id, text));
        if egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| contents(ui, &query)).inner {
            ui.close();
        }
    });
    if shown.inner.is_none() {
        ui.data_mut(|d| d.remove::<String>(id));
    }
}

/// The scene tree label of a node matching the lowercase `query`, naming the material a brush was found by.
fn search_label(kind: &NodeKind, query: &str) -> Option<String> {
    let label = kind.label();
    if find_ci(&label, query).is_some() {
        return Some(label);
    }
    if let Some(model) = kind.entity().and_then(|e| e.get("model")).filter(|m| find_ci(m, query).is_some()) {
        return Some(format!("{label} ({model})"));
    }
    let face = kind.brush()?.faces.iter().find(|f| find_ci(&f.material, query).is_some())?;
    Some(format!("{label} ({})", face.material))
}

/// Where the lowercase `query` starts in `text`, ignoring case; a byte offset into `text` when it is ASCII.
fn find_ci(text: &str, query: &str) -> Option<usize> {
    if query.is_empty() {
        return None;
    }
    if text.is_ascii() {
        return text.as_bytes().windows(query.len()).position(|w| w.eq_ignore_ascii_case(query.as_bytes()));
    }
    text.to_lowercase().find(query)
}

/// `text` in `color` with the first match of the lowercase `query` in the accent color.
fn highlight(text: &str, query: &str, font: egui::FontId, color: Color32) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    let format = |c| egui::TextFormat::simple(font.clone(), c);
    // Lowercasing can change byte lengths, so the offset only counts where the span really matches.
    let at = find_ci(text, query).filter(|&s| text.get(s..s + query.len()).is_some_and(|h| h.to_lowercase() == query));
    match at.and_then(|s| Some((text.get(..s)?, text.get(s..s + query.len())?, text.get(s + query.len()..)?))) {
        Some((before, hit, after)) => {
            job.append(before, 0.0, format(color));
            job.append(hit, 0.0, format(crate::chrome::ACCENT));
            job.append(after, 0.0, format(color));
        }
        None => job.append(text, 0.0, format(color)),
    }
    job
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn props_are_found_by_model() {
        let mut e = mapcraft_map::Entity::new("prop_static");
        e.set("model", "models/Egypt/fire_pit_model.glb");
        let kind = NodeKind::Entity(e);
        assert_eq!(search_label(&kind, "fire_pit").as_deref(), Some("prop_static (models/Egypt/fire_pit_model.glb)"));
        assert_eq!(search_label(&kind, "prop").as_deref(), Some("prop_static"));
        assert_eq!(search_label(&kind, "torch"), None);
    }

    #[test]
    fn a_tile_stays_the_same_widget_when_its_preview_arrives() {
        let ctx = egui::Context::default();
        let mut thumbs = crate::thumbs::Thumbs::new();
        let mut tile = |m: &crate::project::Material| {
            let mut shown = None;
            ctx.run_ui(Default::default(), |ui| shown = Some(material_tile(ui, &mut thumbs, m, false))).textures_delta.clear();
            shown.map(|r| (r.id, r.rect))
        };
        let waiting = crate::project::Material { name: "waiting".into(), ..Default::default() };
        let loaded = crate::project::Material { name: "loaded".into(), color: Some([200, 60, 60]), ..Default::default() };
        assert_eq!(tile(&waiting), tile(&loaded));
    }
}
