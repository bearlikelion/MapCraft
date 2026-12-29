use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::Instant;

use craft_settings::{Location, SettingsStore};
use eframe::egui_wgpu;
use egui::{Pos2, Rect, Vec2};
use mapcraft_engine::{Issue, Session};
use mapcraft_geom::{Aabb, DVec3};
use mapcraft_map::{Map, NodeId, NodeKind};
use mapcraft_render::{Camera, RenderMode, Renderer, Target, View, build_scene_part, frame_camera};
use mapcraft_sdk::Sdk;

use crate::dialogs::Dialogs;
use crate::prefs::Prefs;
use crate::project::Project;
use crate::tabs::{Pending, ProjectKey, Tabs, project_key};
use crate::vertex::HandleKind;
use crate::viewport::{Drag, Tool};

#[derive(Clone, Debug, Default)]
pub struct Options {
    pub open: Option<PathBuf>,
    /// Save a screenshot of the window after a few frames and quit (used to check the UI).
    pub screenshot: Option<PathBuf>,
    /// Keep settings here instead of the user's config folder (tests and snapshots).
    pub settings_dir: Option<PathBuf>,
    /// SDK path settings that override the saved ones, as `name=value`.
    pub sdk_vars: Vec<(String, String)>,
    /// Find SDKs only in the data folder, as a fresh install would (tests and snapshots).
    pub fresh_install: bool,
}

pub(crate) struct Pane {
    pub camera: Camera,
    pub target: Option<Target>,
    pub texture: Option<egui::TextureId>,
    pub rect: Rect,
    /// Set while the pane shows the UV editor instead of its camera.
    pub uv: Option<crate::uv::UvCamera>,
}

pub(crate) struct Gpu {
    pub renderer: Renderer,
    pub state: egui_wgpu::RenderState,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum LeftTab {
    Scene,
    Tags,
    Maps,
    Materials,
    Entities,
    Models,
    Shaders,
    History,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum BottomTab {
    Output,
    Issues,
    Find,
}

/// The Sculpt tool's Paint and Blur settings; flow, opacity and spacing run 0 to 1.
#[derive(Clone, Copy, Debug)]
pub(crate) struct PaintBrush {
    pub(crate) flow: f64,
    pub(crate) opacity: f64,
    /// Distance between dabs as a share of the radius.
    pub(crate) spacing: f64,
    pub(crate) show_weights: bool,
}

impl Default for PaintBrush {
    fn default() -> Self {
        Self { flow: 0.5, opacity: 1.0, spacing: 0.25, show_weights: true }
    }
}

/// Compile output lines kept to read problems from: the last ones, where compilers report failures.
const MAX_COMPILE_LOG: usize = 50_000;
/// Seconds a text field stays quiet before the views catch up with what was typed.
const TYPING_PAUSE: f64 = 0.4;
const CHANGELOG_URL: &str = "https://mapcraft.site/changelog/";

pub(crate) struct CompileJob {
    /// The tab the map it compiles was in.
    map: u64,
    rx: mpsc::Receiver<String>,
    cancel: Arc<AtomicBool>,
    done: Arc<AtomicBool>,
    started: std::time::SystemTime,
    /// The exporter the profile ran, the map it wrote and that map's name, for reading the output for problems.
    export: Option<(String, Map, String)>,
    log: Vec<String>,
}

/// A paste a menu asked for, waiting for the clipboard's text.
struct PasteTo {
    /// The scene tree row the menu was opened on.
    into: Option<NodeId>,
    in_place: bool,
    asked: std::time::Instant,
}

/// A leak trail from a compiler's point file, and the point the camera last flew to.
pub(crate) struct Pointfile {
    pub points: Vec<DVec3>,
    pub at: Option<usize>,
}

pub struct MapCraftApp {
    pub(crate) shader_editor: crate::shader_editor::ShaderEditor,
    pub(crate) logic: crate::logic::LogicView,
    pub(crate) material_inspector: Option<crate::material_inspector::MaterialInspector>,
    /// The Materials panel's editor for the picked material when it is a PBR material.
    pub(crate) browser_material: Option<crate::material_inspector::MaterialInspector>,
    environment_warnings: Vec<String>,
    shader_quit_dialog: bool,
    pub(crate) shader_quit_approved: bool,
    pub(crate) session: Session,
    pub(crate) tabs: Tabs,
    pub(crate) maps: crate::maps::MapsPanel,
    /// The SDK and asset folders `project` was loaded for.
    pub(crate) loaded_for: Option<ProjectKey>,
    pub(crate) prefs: SettingsStore<Prefs>,
    pub(crate) sdks: Vec<mapcraft_sdk_manager::Installed>,
    pub(crate) project: Project,
    pub(crate) gpu: Option<Gpu>,
    pub(crate) panes: [Pane; 4],
    pub(crate) split: Vec2,
    pub(crate) maximized: Option<usize>,
    /// The 2D pane the two view layout shows beside the 3D one.
    pub(crate) side_pane: usize,
    /// Where the pointer last was, for placing a file dropped on a view.
    pub(crate) pointer: Option<egui::Pos2>,
    pub(crate) tool: Tool,
    pub(crate) shape: mapcraft_engine::Shape,
    pub(crate) drag: Drag,
    pub(crate) render_mode: RenderMode,
    pub(crate) scene_dirty: bool,
    /// Selected nodes, or those a face drag reshapes, that edits wrote since the scene was built, whose share of it is all that needs rebuilding.
    pub(crate) touched: BTreeSet<NodeId>,
    /// Those of `touched` that changed shape, whose phong neighbors redraw too.
    reshaped: BTreeSet<NodeId>,
    /// The selection, with the brushes a face drag reshapes, the scene was built whole with; `None` when the map draws through prefabs, mirrors, links or booleans.
    scene_selection: Option<BTreeSet<NodeId>>,
    /// When a key last went to the editor, in egui's time.
    typed_at: f64,
    /// The next status message; the status bar takes it when it draws.
    pub(crate) status: String,
    pub(crate) output: Vec<String>,
    /// What plugins logged for the last step of a drag, printed once it ends.
    pub(crate) drag_log: Vec<String>,
    pub(crate) issues: Vec<Issue>,
    /// What the upper and lower halves of the left panel show.
    pub(crate) left_tab: LeftTab,
    pub(crate) asset_tab: LeftTab,
    pub(crate) bottom_tab: BottomTab,
    pub(crate) show_bottom: bool,
    pub(crate) material_filter: String,
    /// The Materials panel scrolls to the current material when next drawn.
    pub(crate) material_reveal: bool,
    pub(crate) entity_filter: String,
    pub(crate) entity_class: String,
    /// The brush entity class the Block tool draws, picked in the Entities tab; none draws world brushes.
    pub(crate) block_class: Option<String>,
    pub(crate) expanded: BTreeSet<mapcraft_map::NodeId>,
    /// The mesh of an editable prop picked in place of the whole prop.
    pub(crate) picked_mesh: Option<(mapcraft_map::NodeId, String)>,
    /// Scene tree rows being dragged, empty when none are.
    pub(crate) tree_drag: Vec<mapcraft_map::NodeId>,
    /// The row a Shift+click in the scene tree selects from.
    pub(crate) tree_anchor: Option<mapcraft_map::NodeId>,
    /// The scene tree row being renamed: its node, the name typed so far and whether the field still wants the focus.
    pub(crate) tree_rename: Option<(mapcraft_map::NodeId, String, bool)>,
    /// The selection the scene tree last unfolded and scrolled to.
    pub(crate) tree_revealed: BTreeSet<mapcraft_map::NodeId>,
    /// The scene tree's scroll offset and visible height last frame.
    pub(crate) tree_view: (f32, f32),
    pub(crate) tree_search: crate::panels::TreeSearch,
    /// The bounds of the last selected brushes, which give blocks drawn in 2D their depth.
    pub(crate) last_box: Aabb,
    /// The selection and undo step `last_box` was last taken from.
    last_box_from: (BTreeSet<mapcraft_map::NodeId>, u64),
    pub(crate) clip_points: Vec<DVec3>,
    pub(crate) clip_keep: mapcraft_engine::ClipKeep,
    /// The user picked a side to keep, so later cuts keep it instead of the bigger part.
    pub(crate) clip_keep_chosen: bool,
    pub(crate) clip_view_axis: Option<DVec3>,
    /// The view the first clip point was placed in.
    pub(crate) clip_view: Option<usize>,
    pub(crate) cursor_world: Option<DVec3>,
    /// Which view the pointer was last over and what world point that is, so a paste can land there.
    pub(crate) paste_spot: Option<(usize, Rect, Pos2)>,
    /// How to do the paste a menu asked for.
    paste_to: Option<PasteTo>,
    /// Asks the system for the clipboard event a menu item stands for.
    clip_ask: Option<egui::ViewportCommand>,
    /// Move to Pointer is carrying a preview of the selection: the shift that sets it down under the pointer.
    pub(crate) reposition: Option<DVec3>,
    /// A move, turn or stretch of the selection that follows the pointer.
    pub(crate) grab: Option<crate::grab::Grab>,
    /// Where Place Pivot put the pivot.
    pub(crate) pivot_point: Option<DVec3>,
    /// The map with prefab instances and mirror halves expanded, and the real node each added node belongs to.
    pub(crate) display: Option<(Map, BTreeMap<NodeId, NodeId>)>,
    pub(crate) prefab_cache: HashMap<String, Option<Map>>,
    pub(crate) dialogs: Dialogs,
    /// Where autosaves, the crash marker and user-installed SDKs live.
    pub(crate) data_dir: Option<PathBuf>,
    pub(crate) workshop: crate::workshop::Workshop,
    /// The view and spot of the last click, so clicking it again drills to the next object.
    pub(crate) last_click: Option<(usize, Pos2)>,
    /// Face whose material and alignment Alt+Shift+right click applies.
    pub(crate) picked_face: Option<mapcraft_map::Face>,
    /// The undo step the last face transfer click made, which a double click replaces.
    pub(crate) transfer_step: Option<u64>,
    pub(crate) thumbs: crate::thumbs::Thumbs,
    /// Larger pictures of materials for UV views.
    pub(crate) uv_images: crate::thumbs::Thumbs,
    pub(crate) uv_modal: Option<crate::uv::UvModal>,
    /// A UV transform, a bevel or a grab ran as this frame began, so views ignore the clicks that end it.
    pub(crate) uv_busy: bool,
    /// The UV view atop the Face tool's inspector.
    pub(crate) uv_panel: crate::uv::UvCamera,
    /// The UV view under the pointer last frame.
    pub(crate) uv_hovered: Option<crate::uv::UvView>,
    pub(crate) find: crate::panels::FindState,
    pub(crate) tag_name: String,
    pub(crate) show_thumbs: bool,
    pub(crate) show_model_thumbs: bool,
    /// Compiles plugins; `None` when the WebAssembly engine could not start.
    plugin_host: Option<mapcraft_plugin_host::Host>,
    pub(crate) plugin_dialog: Option<crate::plugins::PluginDialog>,
    /// A plugin generator picked as the block tool's shape.
    pub(crate) plugin_shape: Option<crate::plugins::PluginShape>,
    /// Where a click would place the plugin shape, and in which view.
    pub(crate) ghost_at: Option<(usize, DVec3)>,
    /// The sculpt brush: mode, radius, and height per second at full strength.
    pub(crate) sculpt: (mapcraft_engine::SculptMode, f64, f64),
    /// The displaced surface under the sculpt brush: view, point and normal.
    pub(crate) sculpt_at: Option<(usize, DVec3, DVec3)>,
    pub(crate) sculpt_falloff: mapcraft_engine::Falloff,
    /// The Scale tool's fields: a factor per axis, applied to the selection about its center.
    pub(crate) scale_factors: DVec3,
    pub(crate) paint: PaintBrush,
    /// The blend under the pointer while painting, such as `rock031 + grass: 62%`.
    pub(crate) blend_readout: Option<String>,
    /// Power of new displacements, and the heights a heightmap's black and white map to.
    pub(crate) disp_power: u32,
    pub(crate) heightmap_range: (f64, f64),
    pub(crate) height_noise: mapcraft_engine::HeightNoise,
    pub(crate) blend_fill: crate::panels::BlendFillRows,
    /// The status message showing, since when, so it can give way to tool hints, and whether it also shows over the views.
    pub(crate) status_shown: (String, Instant, bool),
    pub(crate) keys: crate::keys::Presses,
    pub(crate) inspector_filter: String,
    /// The inspector hides settings at their default.
    pub(crate) inspector_changed: bool,
    /// The class description shows under the inspector header.
    pub(crate) inspector_help: bool,
    /// The widget focused last frame; a change ends the inspector's undo coalescing.
    pub(crate) inspector_focus: Option<egui::Id>,
    /// Corners and entity origins drags snap to, rebuilt after the map changes.
    pub(crate) snap_points: Option<Vec<(NodeId, DVec3)>>,
    /// Nodes edited since `snap_points` was built, whose points there are out of date.
    pub(crate) snap_stale: BTreeSet<NodeId>,
    /// [`Self::target_names`] of the map as it is, until it changes.
    pub(crate) targets: std::cell::OnceCell<std::rc::Rc<Vec<(String, String)>>>,
    /// Bounds of every brush and point entity the views show, until the map changes, so a pick passes by what its ray misses.
    pub(crate) boxes: std::cell::OnceCell<BTreeMap<NodeId, mapcraft_geom::Aabb>>,
    pub(crate) selected: std::cell::Cell<Selected>,
    /// How many faces of the map show each material, kept until the map changes.
    pub(crate) used_materials: std::cell::OnceCell<std::rc::Rc<BTreeMap<String, usize>>>,
    /// The view and point a drag or a placing tool would snap to, and whether a corner caught it.
    pub(crate) snap_mark: Option<(usize, DVec3, bool)>,
    pub(crate) ruler: crate::ruler::Ruler,
    /// The brush a view's right click menu was opened on.
    pub(crate) menu_brush: Option<NodeId>,
    /// The viewport under the pointer, which Space maximizes.
    pub(crate) hovered_pane: Option<usize>,
    /// The face an extrude drag would take, shown highlighted.
    pub(crate) extrude_hover: Option<crate::transform::ExtrudeHover>,
    pub(crate) vertex: crate::vertex::VertexState,
    /// The compile profile Run Last Profile repeats.
    last_compile: Option<usize>,
    /// Quit was asked for from a menu or shortcut.
    pub(crate) quit_requested: bool,
    /// A link to open in the browser on the next frame.
    open_url: Option<&'static str>,
    /// SDK paths were edited since the SDK last loaded.
    sdk_paths_changed: bool,
    /// FGD-driven property widgets; off shows raw key values (Hammer's SmartEdit).
    pub(crate) smart_edit: bool,
    pub(crate) show_new_dialog: bool,
    pub(crate) new_sdk: Option<String>,
    pub(crate) show_sdk_dialog: bool,
    /// The SDK the SDK Settings window edits, when not the map's own.
    pub(crate) sdk_settings_for: Option<Sdk>,
    pub(crate) sdk_manager: crate::sdk_manager::SdkManager,
    pub(crate) updates: crate::updates::Updates,
    pub(crate) pending: Option<Pending>,
    pub(crate) confirm_tools: Option<usize>,
    pub(crate) compile: Option<CompileJob>,
    pub(crate) bake: crate::bake::BakeState,
    /// When each of the last frames started, for the FPS readout.
    pub(crate) frames: std::collections::VecDeque<Instant>,
    /// How long each 3D view's last render call took, by pane.
    pub(crate) render_ms: Vec<f32>,
    /// Waits for the GPU after each view's draw, so `render_ms` holds the whole cost of the view.
    pub(crate) wait_gpu: bool,
    /// Plugin materials still being listed on a worker thread.
    pub(crate) material_list: Option<mpsc::Receiver<crate::project::Listed>>,
    /// Whether the last import was checked for textures and models no folder holds.
    pub(crate) assets_checked: bool,
    pub(crate) missing_assets: Option<crate::assets::MissingAssets>,
    pub(crate) new_assets: crate::new_asset::NewAssets,
    pub(crate) last_autosave: Instant,
    screenshot: Option<PathBuf>,
    sdk_var_overrides: Vec<(String, String)>,
    fresh_install: bool,
    pub(crate) frame_pending: bool,
    frame: u64,
    pub(crate) quit_confirmed: bool,
    /// Calls from agents through `mapcraft-cli mcp`.
    pub(crate) control: Option<crate::control::Channel>,
    pub(crate) presence: Option<crate::presence::Presence>,
    pub(crate) pointfile: Option<Pointfile>,
    /// The view being orbited with Alt+right drag, and the point it turns about.
    pub(crate) orbit: Option<(usize, DVec3)>,
    /// Whether a 3D view turned with the right mouse button held this frame.
    pub(crate) looking: bool,
    /// Where the mouse is held while a 3D view turns with it.
    pub(crate) mouse_lock: Option<egui::Pos2>,
    /// How far the desktop moves the pointer for each unit of raw mouse motion, which a view turning with a locked mouse goes by.
    pub(crate) mouse_ratio: f32,
    /// The view whose fly speed the wheel last changed, and when.
    pub(crate) fly_speed_changed: Option<(usize, Instant)>,
    /// An autosave opened from the recovery dialog, deleted once the map is saved.
    pub(crate) recovered: Option<PathBuf>,
}

/// What a frame asks about the selection over and over, measured once for `of` and kept until the map changes.
#[derive(Default)]
pub(crate) struct Selected {
    pub(crate) of: BTreeSet<NodeId>,
    pub(crate) bounds: Option<Option<Aabb>>,
    /// Its own axes and its box along them.
    pub(crate) axes: Option<mapcraft_geom::DMat3>,
    pub(crate) own_box: Option<Option<Aabb>>,
    pub(crate) brushes: Option<std::rc::Rc<Vec<NodeId>>>,
    pub(crate) brush_entities: Option<std::rc::Rc<Vec<NodeId>>>,
    /// The faces a face drag moves, where they are now, and the box around the brushes it made.
    pub(crate) extruded: Option<std::rc::Rc<Vec<Vec<DVec3>>>>,
    pub(crate) extruded_box: Option<Option<Aabb>>,
    pub(crate) faces: Option<std::rc::Rc<crate::panels::FaceSummary>>,
    pub(crate) painted: Option<std::rc::Rc<BTreeSet<(NodeId, mapcraft_map::FaceId)>>>,
    /// The first zone's shape, and whether the others differ in height or growth; `None` unless all are zones.
    pub(crate) zones: Option<Option<(mapcraft_engine::ZoneShape, bool, bool)>>,
}

impl MapCraftApp {
    pub fn new(cc: &eframe::CreationContext<'_>, options: Options) -> Self {
        let (prefs, report) = match &options.settings_dir {
            Some(dir) => SettingsStore::<Prefs>::open_at(dir),
            None => SettingsStore::<Prefs>::open(Location::Auto),
        };
        if report.has_problems() {
            log::warn!("settings: {report:?}");
        }
        crate::chrome::apply_theme(&cc.egui_ctx);
        let grid = prefs.get().view.grid;
        let data_dir = match &options.settings_dir {
            Some(dir) => Some(dir.join("data")),
            None => mapcraft_sdk_manager::data_dir(),
        };
        let (recovery, running) = data_dir.as_deref().map(crate::dialogs::start_session).unwrap_or_default();
        let cached = data_dir.as_deref().map(|d| mapcraft_plugin_host::Host::with_cache(&d.join("plugin-cache")));
        let plugin_host = match cached {
            Some(Ok(host)) => Ok(host),
            _ => mapcraft_plugin_host::Host::new(),
        }
        .map_err(|e| log::error!("plugins disabled: {e}"))
        .ok();
        let gpu_error = cc.wgpu_render_state.as_ref().and_then(|state| viewport_capabilities(state.adapter.get_downlevel_capabilities().flags).err());
        let gpu = cc
            .wgpu_render_state
            .as_ref()
            .filter(|_| gpu_error.is_none())
            .map(|state| Gpu { renderer: Renderer::new(&state.device, &state.queue), state: state.clone() });
        let pane = |view| Pane { camera: Camera::new(view), target: None, texture: None, rect: Rect::NOTHING, uv: None };
        let mut app = Self {
            shader_editor: Default::default(),
            tabs: Tabs::default(),
            maps: Default::default(),
            loaded_for: None,
            logic: Default::default(),
            material_inspector: None,
            browser_material: None,
            environment_warnings: Vec::new(),
            shader_quit_dialog: false,
            shader_quit_approved: false,
            session: Session::default(),
            prefs,
            sdks: Vec::new(),
            project: Project::default(),
            gpu,
            panes: [pane(View::Perspective), pane(View::Top), pane(View::Front), pane(View::Side)],
            split: Vec2::splat(0.5),
            maximized: None,
            side_pane: 1,
            pointer: None,
            tool: Tool::Select,
            shape: mapcraft_engine::Shape::Block,
            drag: Drag::None,
            render_mode: RenderMode::Textured,
            scene_dirty: true,
            touched: BTreeSet::new(),
            reshaped: BTreeSet::new(),
            scene_selection: None,
            typed_at: f64::NEG_INFINITY,
            status: gpu_error.unwrap_or_default(),
            output: Vec::new(),
            drag_log: Vec::new(),
            issues: Vec::new(),
            left_tab: LeftTab::Scene,
            asset_tab: LeftTab::Materials,
            bottom_tab: BottomTab::Output,
            show_bottom: false,
            material_filter: String::new(),
            material_reveal: false,
            entity_filter: String::new(),
            entity_class: "info_player_start".into(),
            block_class: None,
            expanded: BTreeSet::from([mapcraft_map::ROOT]),
            picked_mesh: None,
            tree_drag: Vec::new(),
            tree_anchor: None,
            tree_rename: None,
            tree_revealed: BTreeSet::new(),
            tree_view: (0.0, 0.0),
            tree_search: crate::panels::TreeSearch::default(),
            last_box: Aabb::new(DVec3::ZERO, DVec3::splat(64.0)),
            last_box_from: (BTreeSet::new(), 0),
            clip_points: Vec::new(),
            clip_keep: mapcraft_engine::ClipKeep::Both,
            clip_keep_chosen: false,
            clip_view_axis: None,
            clip_view: None,
            cursor_world: None,
            paste_spot: None,
            paste_to: None,
            clip_ask: None,
            reposition: None,
            grab: None,
            pivot_point: None,
            display: None,
            prefab_cache: HashMap::new(),
            dialogs: Dialogs { recovery, running, ..Dialogs::default() },
            data_dir,
            workshop: crate::workshop::Workshop::new(),
            last_click: None,
            picked_face: None,
            transfer_step: None,
            thumbs: crate::thumbs::Thumbs::new(),
            uv_images: crate::thumbs::Thumbs::sized(1024),
            uv_modal: None,
            uv_busy: false,
            uv_panel: crate::uv::UvCamera::default(),
            uv_hovered: None,
            find: crate::panels::FindState::default(),
            tag_name: String::new(),
            show_thumbs: true,
            show_model_thumbs: true,
            plugin_host,
            plugin_dialog: None,
            plugin_shape: None,
            ghost_at: None,
            sculpt: (mapcraft_engine::SculptMode::Raise, 128.0, 256.0),
            sculpt_at: None,
            sculpt_falloff: mapcraft_engine::Falloff::Smooth,
            scale_factors: DVec3::ONE,
            paint: PaintBrush::default(),
            blend_readout: None,
            disp_power: 3,
            heightmap_range: (0.0, 512.0),
            height_noise: Default::default(),
            blend_fill: Default::default(),
            status_shown: (String::new(), Instant::now(), false),
            keys: Default::default(),
            inspector_filter: String::new(),
            inspector_changed: false,
            inspector_help: false,
            inspector_focus: None,
            snap_points: None,
            snap_stale: BTreeSet::new(),
            targets: Default::default(),
            boxes: Default::default(),
            selected: Default::default(),
            used_materials: Default::default(),
            snap_mark: None,
            ruler: Default::default(),
            menu_brush: None,
            hovered_pane: None,
            extrude_hover: None,
            vertex: crate::vertex::VertexState { merge_distance: 1.0, ..Default::default() },
            last_compile: None,
            quit_requested: false,
            open_url: None,
            sdk_paths_changed: false,
            smart_edit: true,
            show_new_dialog: false,
            new_sdk: None,
            show_sdk_dialog: false,
            sdk_settings_for: None,
            sdk_manager: crate::sdk_manager::SdkManager::default(),
            updates: crate::updates::Updates::default(),
            pending: None,
            confirm_tools: None,
            compile: None,
            bake: Default::default(),
            frames: std::collections::VecDeque::new(),
            render_ms: Vec::new(),
            wait_gpu: false,
            material_list: None,
            assets_checked: true,
            missing_assets: None,
            new_assets: Default::default(),
            last_autosave: Instant::now(),
            screenshot: options.screenshot,
            sdk_var_overrides: options.sdk_vars,
            fresh_install: options.fresh_install,
            frame_pending: false,
            frame: 0,
            quit_confirmed: false,
            control: None,
            presence: None,
            pointfile: None,
            orbit: None,
            looking: false,
            mouse_lock: None,
            mouse_ratio: 1.0,
            fly_speed_changed: None,
            recovered: None,
        };
        app.session.grid = grid;
        app.rescan_sdks();
        app.sdk_manager.first_run = !app.sdks.iter().any(|i| i.sdk.is_ok());
        if options.settings_dir.is_none() && app.screenshot.is_none() {
            crate::updates::clean();
            app.presence = Some(crate::presence::Presence::start());
            if app.prefs.get().check_updates {
                app.check_updates(false);
            }
        }
        if app.screenshot.is_none() {
            app.control = app.data_dir.as_deref().and_then(|d| crate::control::start(d, &cc.egui_ctx));
        }
        match options.open {
            Some(path) => app.open_now(&path),
            None => {
                let bundled = app.sdks.iter().find(|i| i.origin == mapcraft_sdk_manager::Origin::Bundled).and_then(|i| i.sdk.as_ref().ok());
                let last = app.prefs.get().last_sdk.clone().or_else(|| bundled.map(|s| s.manifest.id.clone()));
                app.new_now(last);
            }
        }
        app
    }

    pub(crate) fn rescan_sdks(&mut self) {
        self.sdks = mapcraft_sdk_manager::installed(&self.sdk_search_dirs());
    }

    fn sdk_search_dirs(&self) -> Vec<(PathBuf, mapcraft_sdk_manager::Origin)> {
        let mut dirs = mapcraft_sdk_manager::search_dirs(self.data_dir.as_deref(), &self.prefs.get().sdk_dirs);
        dirs.retain(|(_, origin)| !self.fresh_install || *origin == mapcraft_sdk_manager::Origin::User);
        dirs
    }

    fn sdk_by_id(&self, id: &str) -> Option<Sdk> {
        self.sdks.iter().find_map(|i| i.sdk.as_ref().ok().filter(|s| s.manifest.id == id).cloned())
    }

    /// Path settings for SDK `id`: the saved ones, then command line overrides, then the manifest's defaults.
    pub(crate) fn sdk_vars(&self, id: &str, sdk: Option<&Sdk>) -> BTreeMap<String, String> {
        let mut vars = self.prefs.get().sdk_paths.get(id).cloned().unwrap_or_default();
        vars.extend(self.sdk_var_overrides.iter().cloned());
        if let Some(s) = sdk {
            s.apply_steam_paths(&mut vars, |app| self.workshop.app_dir(app));
            s.apply_path_defaults(&mut vars);
        }
        if let Some(d) = &self.data_dir {
            vars.entry("bake_dir".into()).or_insert_with(|| d.join("bake").to_string_lossy().into_owned());
        }
        vars
    }

    pub(crate) fn load_project(&mut self, sdk_id: Option<String>) {
        self.loaded_for = Some(project_key(&self.session));
        let mut sdk = sdk_id.as_deref().and_then(|id| self.sdk_by_id(id));
        if let Some(s) = &mut sdk {
            s.user_textures = self.prefs.get().sdk_textures.get(&s.manifest.id).into_iter().flatten().map(PathBuf::from).collect();
            s.user_textures.extend(crate::assets::folders(&self.session.view));
            s.user_textures.extend(self.custom_folder(&s.manifest.id));
        }
        self.missing_assets = None;
        if let (Some(id), None) = (&sdk_id, &sdk) {
            self.status = format!("SDK `{id}` is not installed; entities and materials are unavailable");
        }
        let vars = sdk_id.as_deref().map(|id| self.sdk_vars(id, sdk.as_ref())).unwrap_or_default();
        // Plugins only get folders that exist, and the bake folder must be one before the first bake.
        if let Some(d) = vars.get("bake_dir") {
            let _ = std::fs::create_dir_all(d);
        }
        let user_plugins = self.data_dir.as_ref().map(|d| d.join("plugins"));
        // The shown bake outlives the project, so its props stay lit until the next bake shows.
        let vertex_light = std::mem::take(&mut self.project.vertex_light);
        self.project = Project::load(sdk, vars, self.plugin_host.as_ref(), user_plugins.as_deref());
        self.project.vertex_light = vertex_light;
        self.bake.material_changed(None);
        self.project.lit = sdk_id.as_ref().and_then(|id| self.prefs.get().material_lit.get(id).cloned()).unwrap_or_default();
        self.adopt_sdk();
        self.material_list = self.plugin_host.as_ref().and_then(|h| self.project.list_materials_later(h));
        if let Some(dir) = self.material_cache() {
            self.project.add_cached_materials(&dir);
        }
        let pixelated = self.project.pixelated();
        self.thumbs.set_pixelated(pixelated);
        self.uv_images.set_pixelated(pixelated);
        if let Some(gpu) = &mut self.gpu {
            gpu.renderer.forget_materials();
            gpu.renderer.set_pixelated(pixelated);
        }
        for p in &self.project.problems {
            self.output.push(p.clone());
        }
        let missing = self.project.missing_for_editing();
        if !missing.is_empty() {
            // Materials cannot load until these are set, so ask right away.
            self.show_sdk_dialog = true;
            self.status = format!("Set {} in SDK Settings to load this SDK's materials", missing.join(", "));
        }
        self.scene_dirty = true;
    }

    /// Gives the shown map what the loaded SDK says about materials and triggers.
    pub(crate) fn adopt_sdk(&mut self) {
        if let Some(s) = &self.project.sdk {
            self.session.tex.scale = s.manifest.textures.scale;
            self.session.triggers.clone_from(&s.manifest.triggers);
            if let Some(d) = &s.manifest.textures.default {
                self.session.tex.material = d.clone();
            }
            self.session.new_brush_material.clone_from(&s.manifest.textures.new_brush);
            self.session.nodraw = s.manifest.textures.nodraw.clone().unwrap_or_else(|| mapcraft_engine::NODRAW.into());
        }
        let skies = self.project.sdk.iter().flat_map(|s| &s.manifest.textures.sky).filter(|p| !p.is_empty());
        self.session.blend_roles = skies.map(|p| (format!("{p}*"), mapcraft_map::BlendRole::Unblendable)).collect();
    }

    /// Gives the open map another SDK and reloads the project for it; not an undo step.
    pub(crate) fn switch_sdk(&mut self, sdk: Option<String>) {
        if sdk == self.session.sdk {
            return;
        }
        self.session.sdk = sdk.clone();
        self.session.mark_unsaved();
        self.prefs.update(|p| p.last_sdk = sdk.clone());
        self.status.clear();
        self.load_project(sdk);
        let name = self.project.sdk.as_ref().map_or("no SDK".to_string(), |s| s.manifest.name.clone());
        let entities = self.session.map.nodes().filter_map(|(_, n)| n.kind.entity()).map(|e| e.classname.as_str());
        let unknown: BTreeSet<&str> = entities.filter(|c| self.project.sdk.is_some() && !c.is_empty() && self.project.game.class(c).is_none()).collect();
        let switched = if unknown.is_empty() {
            format!("Switched the map to {name}")
        } else {
            format!("Switched the map to {name}, which does not define {}; Check for Problems lists them", Vec::from_iter(unknown).join(", "))
        };
        // load_project's own warning, such as folders left to set, matters more.
        if self.status.is_empty() {
            self.status = switched;
        } else {
            self.output.push(switched);
        }
    }

    /// The pictures the views draw for the materials the map's faces use, to keep when the map moves to another SDK.
    fn carried_pictures(&self) -> Vec<mapcraft_plugin_host::ImportedMaterial> {
        let decals = self.session.map.nodes().filter_map(|(_, n)| mapcraft_map::decal::material(n));
        let faces = self.session.map.nodes().filter_map(|(_, n)| n.kind.brush()).flat_map(|b| b.faces.iter().map(|f| f.material.as_str()));
        let used: BTreeSet<&str> = faces.chain(decals).collect();
        used.into_iter()
            .filter(|n| !n.is_empty() && !mapcraft_map::is_tool_material(n))
            .filter_map(|name| {
                let p = self.project.material_picture(name)?;
                let size = self.project.find_material(name).and_then(|m| m.size);
                Some(mapcraft_plugin_host::ImportedMaterial { name: name.to_string(), width: p.width, height: p.height, rgba: p.rgba, size })
            })
            .collect()
    }

    /// None and every installed SDK, as selectable rows; clicking one switches the map to it, and
    /// Convert beside an SDK with rules for the map's current SDK also converts its content.
    pub(crate) fn sdk_choices(&mut self, ui: &mut egui::Ui) -> bool {
        let current = self.session.sdk.clone();
        let mut pick = ui.selectable_label(current.is_none(), "None").clicked().then_some((None, None));
        for s in self.sdks.iter().filter_map(|i| i.sdk.as_ref().ok()) {
            let on = current.as_deref() == Some(s.manifest.id.as_str());
            let rules = current.as_deref().and_then(|from| s.conversion_from(from).map(|r| (from.to_string(), r)));
            ui.horizontal(|ui| {
                if ui.selectable_label(on, &s.manifest.name).on_hover_text(&s.manifest.description).clicked() {
                    pick = Some((Some(s.manifest.id.clone()), None));
                }
                match rules {
                    Some((from, Ok(r))) => {
                        let tip = format!("Switch to {} and convert the map's entities and materials from {from}, as one undo step", s.manifest.name);
                        if ui.small_button("Convert").on_hover_text(tip).clicked() {
                            pick = Some((Some(s.manifest.id.clone()), Some(r)));
                        }
                    }
                    Some((_, Err(e))) => {
                        ui.label(egui::RichText::new("rules unreadable").color(crate::chrome::TEXT_WEAK)).on_hover_text(e.to_string());
                    }
                    None => {}
                }
            });
        }
        let Some((sdk, rules)) = pick else { return false };
        let carried = if rules.is_some() { self.carried_pictures() } else { Vec::new() };
        let converted = rules.map(|r| {
            let name = self
                .sdks
                .iter()
                .filter_map(|i| i.sdk.as_ref().ok())
                .find(|s| Some(&s.manifest.id) == sdk.as_ref())
                .map_or(String::new(), |s| s.manifest.name.clone());
            self.session.convert(&r, &format!("Convert to {name}"), mapcraft_map::ROOT)
        });
        self.switch_sdk(sdk);
        let missing: Vec<_> = carried.into_iter().filter(|m| self.project.material(&m.name).is_none()).collect();
        if let (Some(dir), false) = (self.material_cache(), missing.is_empty()) {
            let kept = self.project.cache_materials(&dir, &missing);
            self.output.push(format!("Kept {kept} material pictures the new SDK does not have in {}, so compiles can pack them", dir.display()));
            self.scene_dirty = true;
        }
        match converted {
            Some(Ok(done)) => {
                self.mark_changed();
                self.status = format!(
                    "Converted the map: {} entities changed, {} merged into the world, {} removed, {} faces given new materials; Check for Problems lists what is left",
                    done.entities, done.to_world, done.dropped, done.faces
                );
            }
            Some(Err(e)) => self.status = format!("Switched the SDK but could not convert the map: {e}"),
            None => {}
        }
        true
    }

    pub(crate) fn save(&mut self, save_as: bool) -> bool {
        let path = match (&self.session.path, save_as) {
            (Some(p), false) => p.clone(),
            _ => {
                let picked = if self.new_assets.picks.is_empty() {
                    rfd::FileDialog::new().add_filter("MapCraft map", &["mcmap"]).set_file_name("untitled.mcmap").save_file()
                } else {
                    Some(self.new_assets.picks.remove(0))
                };
                match picked {
                    Some(p) => p.with_extension(mapcraft_format::EXTENSION),
                    None => return false,
                }
            }
        };
        match self.save_to(&path) {
            Ok(()) => true,
            Err(e) => {
                self.status = format!("Save failed: {e}");
                false
            }
        }
    }

    /// Saves to `path`, which becomes the map's path, backing up the file it replaces and dropping this map's autosave.
    pub(crate) fn save_to(&mut self, path: &Path) -> Result<(), mapcraft_engine::EngineError> {
        if self.open_elsewhere(path) {
            return Err(mapcraft_engine::EngineError::Refused("that map is open in another tab; close it first"));
        }
        let old_autosave = self.autosave_path();
        if let Err(e) = rotate_backups(path, self.prefs.get().view.backups) {
            self.output.push(format!("Could not keep a backup of {}: {e}", path.display()));
        }
        self.session.save_as(path)?;
        for a in old_autosave.into_iter().chain(self.recovered.take()) {
            let _ = std::fs::remove_file(a);
        }
        self.prefs.update(|p| p.push_recent(&path.to_string_lossy()));
        self.status = format!("Saved {}", path.display());
        self.maps.stale = true;
        Ok(())
    }

    /// Centers every view on the map's bounds.
    pub(crate) fn frame_all(&mut self) {
        self.frame_bounds(self.map_bounds().unwrap_or(Aabb::new(DVec3::splat(-256.0), DVec3::splat(256.0))));
    }

    /// Frames the selection, or the whole map when nothing is selected, in the view under the pointer, else in every view.
    fn focus_selection(&mut self) {
        let Some(index) = self.hovered_pane else {
            return if self.session.selection.is_empty() { self.frame_all() } else { self.frame_selection() };
        };
        let b = if self.session.selection.is_empty() { self.map_bounds() } else { self.selection_bounds() };
        if let (Some(b), Some(pane)) = (b, self.panes.get_mut(index)) {
            let size = pane.rect.size();
            frame_camera(&mut pane.camera, &b, f64::from(size.x.min(size.y)));
        }
    }

    pub(crate) fn map_bounds(&self) -> Option<Aabb> {
        self.view_map().nodes().filter_map(|(id, _)| self.leaf_bounds(id)).reduce(|a, b| a.union(&b))
    }

    pub(crate) fn frame_bounds(&mut self, b: Aabb) {
        for pane in &mut self.panes {
            let size = pane.rect.size();
            frame_camera(&mut pane.camera, &b, f64::from(size.x.min(size.y)));
        }
    }

    /// Keeps `last_box` on the selected brushes, holding it when nothing with brushes is selected.
    fn track_last_box(&mut self) {
        let key = (self.session.selection.clone(), self.session.current_serial());
        if key == self.last_box_from {
            return;
        }
        self.last_box_from = key;
        let map = &self.session.map;
        let picked = self.session.selected_brushes().into_iter().filter_map(|id| map.get(id)?.kind.brush()?.bounds().ok());
        if let Some(b) = picked.reduce(|a, b| a.union(&b)) {
            self.last_box = b;
        }
    }

    pub(crate) fn mark_changed(&mut self) {
        self.tree_search.map_changed();
        self.follow_paths();
        self.ruler.clear();
        let touched = self.session.take_touched();
        let reshaped = self.session.take_reshaped();
        let (map, selection) = (&self.session.map, &self.session.selection);
        let live = self.extruding();
        let selected = |id: &NodeId| selection.contains(id) || live.contains(id) || map.ancestors(*id).iter().any(|a| selection.contains(a));
        // An edit that wrote selected nodes alone, as a drag does each step, leaves the rest of the scene as built.
        match touched.filter(|t| !t.is_empty() && t.iter().all(selected)) {
            Some(t) => {
                // A pick tests what has no box, so a drag need not measure the whole map each step.
                if let Some(boxes) = self.boxes.get_mut().filter(|_| self.display.is_none()) {
                    boxes.retain(|id, _| !t.contains(id));
                } else {
                    self.boxes.take();
                }
                self.snap_stale.extend(&t);
                self.touched.extend(t);
                self.reshaped.extend(reshaped);
            }
            None => {
                self.scene_dirty = true;
                self.snap_points = None;
                self.boxes.take();
            }
        }
        self.bake.changed();
        self.targets.take();
        self.logic.changed();
        self.selected.take();
        self.used_materials.take();
        if let Some(notice) = self.session.notice.take() {
            self.status = notice;
        }
    }

    /// Makes the next rebuild a whole one.
    pub(crate) fn forget_scene(&mut self) {
        self.touched.clear();
        self.reshaped.clear();
        self.scene_selection = None;
        self.last_box_from = (BTreeSet::new(), 0);
    }

    pub(crate) fn revert_to(&mut self, path: &Path) {
        if let Err(e) = self.open_here(path) {
            self.status = format!("Cannot open {}: {e}", path.display());
        }
    }

    pub(crate) fn reload_prefabs(&mut self) {
        self.prefab_cache.clear();
        self.mark_changed();
    }

    /// Rereads the SDK's entity definitions, materials, models and prefabs, keeping the map, undo and current material.
    pub(crate) fn reload_assets(&mut self) {
        let tex = self.session.tex.clone();
        self.status = "Reloaded entity definitions, materials, models and prefabs".into();
        self.load_project(self.session.sdk.clone());
        self.session.tex = tex;
        self.reload_prefabs();
    }

    /// Shows the leak trail in `path`, a qbsp .pts or vbsp .lin file.
    pub(crate) fn load_pointfile(&mut self, path: &Path) {
        use std::io::Read;
        // A trail is a few thousand lines, so a cap keeps a wrong file from filling memory.
        let read = std::fs::File::open(path).and_then(|f| {
            let mut text = String::new();
            f.take(16 << 20).read_to_string(&mut text).map(|_| text)
        });
        let points = match read {
            Ok(text) => parse_pointfile(&text),
            Err(e) => {
                self.status = format!("Cannot read {}: {e}", path.display());
                return;
            }
        };
        if points.len() < 2 {
            self.status = format!("{} holds no leak trail", path.display());
            return;
        }
        self.status = format!(
            "Loaded a leak trail of {} points from {}; {} and {} fly along it",
            points.len(),
            path.display(),
            self.chord("run.point_next"),
            self.chord("run.point_prev")
        );
        self.output.push(self.status.clone());
        self.pointfile = Some(Pointfile { points, at: None });
    }

    /// Puts the 3D camera on the next or previous leak point, looking along the trail, and centers the 2D views on it.
    fn step_pointfile(&mut self, forward: bool) {
        let Some(trail) = &mut self.pointfile else {
            self.status = "Load a leak trail first, from the Run menu".into();
            return;
        };
        let last = trail.points.len().saturating_sub(1);
        let i = match (trail.at, forward) {
            (None, true) => 0,
            (None, false) => last,
            (Some(i), true) => (i + 1).min(last),
            (Some(i), false) => i.saturating_sub(1),
        };
        trail.at = Some(i);
        let Some(&p) = trail.points.get(i) else { return };
        let ahead = trail.points.get(i + 1).map(|q| *q - p).or_else(|| i.checked_sub(1).and_then(|k| trail.points.get(k)).map(|q| p - *q));
        let count = trail.points.len();
        for pane in &mut self.panes {
            let cam = &mut pane.camera;
            if cam.is_2d() {
                let (r, u, _) = cam.view.axes();
                cam.center = mapcraft_geom::DVec2::new(p.dot(r), p.dot(u));
                continue;
            }
            cam.position = p;
            if let Some(d) = ahead.and_then(|d| d.try_normalize()) {
                cam.yaw = d.y.atan2(d.x).to_degrees();
                cam.pitch = d.z.asin().to_degrees().clamp(-89.0, 89.0);
            }
        }
        self.status = format!("Leak point {} of {count}", i + 1);
    }

    fn update_display(&mut self) {
        let derived = |n: &mapcraft_map::Node| {
            matches!(
                &n.kind,
                NodeKind::Prefab(_)
                    | NodeKind::Group(mapcraft_map::Group { mirror: Some(_), .. })
                    | NodeKind::Group(mapcraft_map::Group { link: Some(_), .. })
                    | NodeKind::Group(mapcraft_map::Group { boolean: true, .. })
            )
        };
        if !self.session.map.nodes().any(|(_, n)| derived(n)) {
            self.display = None;
            return;
        }
        let doc = self.session.path.clone();
        let (flat, owner, problems) = mapcraft_engine::flatten(&self.session.map, &mut prefab_loader(&mut self.prefab_cache, doc));
        if let Some(p) = problems.first() {
            self.status = p.clone();
        }
        self.display = Some((flat, owner));
    }

    /// The map as exports, compiles and plugin checks get it: like [`Self::view_map`], with boolean groups holding only their result
    /// and the FGD defaults entities lack written in, as the inspector shows them, and the SDK's trigger material on untextured trigger faces.
    pub(crate) fn game_map(&mut self) -> Map {
        let doc = self.session.path.clone();
        let mut map = mapcraft_engine::flatten_for_game(&self.session.map, &mut prefab_loader(&mut self.prefab_cache, doc)).0;
        mapcraft_engine::fill_class_defaults(&mut map, &self.project.game);
        if let Some(m) = self.project.sdk.as_ref().and_then(|s| s.manifest.textures.trigger.as_deref()) {
            mapcraft_engine::fill_trigger_materials(&mut map, &self.session.triggers, m);
        }
        map
    }

    /// The map as drawn and picked: prefab instances, mirror halves and boolean results expanded.
    pub(crate) fn view_map(&self) -> &Map {
        self.display.as_ref().map_or(&self.session.map, |(m, _)| m)
    }

    /// The node in the real map a drawn node belongs to.
    pub(crate) fn owner(&self, id: NodeId) -> NodeId {
        self.display.as_ref().and_then(|(_, o)| o.get(&id).copied()).unwrap_or(id)
    }

    /// Why each node's embedded shader does not draw, as the renderer last compiled them.
    pub(crate) fn shader_errors(&self) -> BTreeMap<NodeId, String> {
        let Some(gpu) = &self.gpu else { return BTreeMap::new() };
        self.session.map.nodes().filter(|(_, n)| n.shader.is_some()).filter_map(|(id, _)| Some((id, gpu.renderer.shader_error(id)?))).collect()
    }

    pub(crate) fn shader_outcome(&mut self, out: crate::shader_editor::Outcome) {
        if out.changed {
            self.mark_changed();
        }
        if let Some(id) = out.run {
            self.run_action(id);
        }
    }

    /// Whether a text field took a key moments ago, so the views wait for a pause instead of rebuilding per character.
    fn typing(&mut self, ctx: &egui::Context) -> bool {
        let key = |e: &egui::Event| matches!(e, egui::Event::Text(_) | egui::Event::Key { pressed: true, .. });
        let (now, typed) = ctx.input(|i| (i.time, i.events.iter().any(key)));
        if typed {
            self.typed_at = now;
        }
        ctx.text_edit_focused() && now - self.typed_at < TYPING_PAUSE
    }

    /// Whether the views show an older map than the session holds.
    pub(crate) fn scene_pending(&self) -> bool {
        self.scene_dirty || !self.touched.is_empty()
    }

    pub(crate) fn rebuild_scene(&mut self) {
        self.targets.take();
        self.logic.changed();
        self.boxes.take();
        self.selected.take();
        self.used_materials.take();
        self.update_display();
        let picked = self.shown_faces();
        let live = self.extruding();
        let touched = std::mem::take(&mut self.touched);
        let reshaped = std::mem::take(&mut self.reshaped);
        let Some(gpu) = &mut self.gpu else { return };
        let map = self.display.as_ref().map_or(&self.session.map, |(m, _)| m);
        let selection = &self.session.selection;
        let moving = selection | &live;
        // Smoothed normals reach across brushes, so moving a phong brush redraws its neighbors too.
        let smooth = reshaped.iter().any(|id| map.get(*id).is_some_and(|n| n.kind.brush().is_some())) && {
            let phong = mapcraft_map::Phong::of(map);
            reshaped.iter().any(|id| phong.covers(*id))
        };
        // With the selection and every node outside it as the scene was built with, only the selection's share is rebuilt.
        let own = !self.scene_dirty && !smooth && self.display.is_none() && self.scene_selection.as_ref() == Some(&moving);
        let nodes: Vec<&mapcraft_map::Node> = if own { touched.iter().filter_map(|id| map.get(*id)).collect() } else { map.nodes().map(|(_, n)| n).collect() };
        let faces = nodes.iter().filter_map(|n| n.kind.brush()).flat_map(|b| &b.faces);
        let mut names: BTreeSet<String> = faces.flat_map(|f| [Some(f.material.as_str()), f.blend_layer()].into_iter().flatten().map(String::from)).collect();
        names.extend(nodes.iter().flat_map(|n| n.shader_materials().chain(mapcraft_map::decal::material(n))).map(String::from));
        self.project.upload_materials(&mut gpu.renderer, names.iter().map(String::as_str));
        self.project.prepare_models(&nodes, &mut gpu.renderer, &mut self.output);
        let renderer = &gpu.renderer;
        let view = &self.prefs.get().view;
        let slope = view.slope_colors.then_some(mapcraft_render::Slope { walkable: view.slope_walkable, surfable: view.slope_surfable });
        let build = |selected| build_scene_part(map, selection, &live, &picked, &|m| renderer.material_size(m), &self.project, view.colorize, slope, selected);
        let rest = (!own).then(|| build(false));
        let scene = build(true);
        if self.environment_warnings != scene.environment_warnings {
            self.output.extend(scene.environment_warnings.iter().map(|warning| format!("Environment: {warning}")));
            self.environment_warnings.clone_from(&scene.environment_warnings);
        }
        if let Some(rest) = &rest {
            gpu.renderer.set_rest(rest);
            self.scene_selection = self.display.is_none().then_some(moving);
        }
        gpu.renderer.set_selected(&scene);
        gpu.renderer.set_bake_stale(self.bake.stale(map, own.then_some(&touched)));
        let see_through: BTreeSet<String> = gpu.renderer.see_through_materials().map(String::from).collect();
        self.session.see_through = see_through;
        self.scene_dirty = false;
        if !own {
            // A whole rebuild shows every edit so far, so none of them counts against the next one.
            self.session.take_touched();
            self.session.take_reshaped();
        }
    }

    /// The picked faces, and the faces of boolean results lying on them, as the views mark them.
    fn shown_faces(&self) -> BTreeSet<(NodeId, mapcraft_map::FaceId)> {
        let picked = &self.session.face_selection;
        let mut out = picked.clone();
        let Some((map, owner)) = self.display.as_ref().filter(|_| !picked.is_empty()) else { return out };
        for (id, n) in map.nodes() {
            let (Some(o), Some(b)) = (owner.get(&id), n.kind.brush()) else { continue };
            for f in &b.faces {
                if mapcraft_map::boolean::source_face(&self.session.map, *o, f).is_some_and(|p| picked.contains(&p)) {
                    out.insert((id, f.id));
                }
            }
        }
        out
    }

    /// What the exporter `id` writes for the map, for tests.
    pub fn export_for_test(&mut self, id: &str) -> Result<Vec<u8>, String> {
        self.export_bytes(id, &mut Vec::new())
    }

    /// The pack entries the map's own assets would produce, for tests.
    pub fn asset_entries_for_test(&self) -> Result<Vec<(String, Vec<u8>)>, String> {
        self.custom_asset_entries()
    }

    /// Number of nodes in the map, for tests.
    pub fn node_count_for_test(&self) -> usize {
        self.session.map.len()
    }

    /// The editing session, for tests.
    pub fn session_for_test(&mut self) -> &mut Session {
        self.mark_changed();
        &mut self.session
    }

    /// Whether the whole scene waits to be rebuilt, and whether the selection's share of it does, for tests.
    pub fn scene_pending_for_test(&self) -> (bool, bool) {
        (self.scene_dirty, !self.touched.is_empty())
    }

    /// The Rotate tool's turn step, for tests.
    pub fn use_preset_for_test(&mut self, label: &str) {
        if let Some(preset) = crate::shortcuts::Preset::ALL.into_iter().find(|p| p.label() == label) {
            self.prefs.update(|p| p.keymap = preset);
        }
    }

    #[doc(hidden)]
    pub fn tool_for_test(&self) -> String {
        format!("{:?}", self.tool)
    }

    /// What the Measure tool says about the two things it measures, for the GUI tests.
    #[doc(hidden)]
    pub fn measured_for_test(&self) -> Option<String> {
        self.ruler.reading()
    }

    #[doc(hidden)]
    pub fn rotate_step_for_test(&self) -> f64 {
        self.prefs.get().view.rotate_step
    }

    /// The factors the Scale tool's fields hold, for tests.
    pub fn scale_factors_for_test(&self) -> DVec3 {
        self.scale_factors
    }

    /// The factors the Scale tool's fields hold, set without typing them for tests.
    pub fn set_scale_factors_for_test(&mut self, f: DVec3) {
        self.scale_factors = f;
    }

    /// Each view's 2D zoom, for tests.
    pub fn zooms_for_test(&self) -> Vec<f64> {
        self.panes.iter().map(|p| p.camera.zoom).collect()
    }

    /// The view the pointer was last over and the world point under it, for tests.
    pub fn paste_spot_for_test(&self) -> Option<(usize, DVec3)> {
        self.paste_spot.and_then(|(i, rect, pos)| Some((i, self.paste_point(i, rect, pos, &BTreeSet::new())?)))
    }

    /// Where the inspector's UV view was drawn, its zoom and its center, for tests.
    pub fn uv_panel_for_test(&self) -> (Rect, f64, mapcraft_geom::DVec2) {
        (self.uv_panel.rect, self.uv_panel.zoom, self.uv_panel.center)
    }

    /// The sky setting, and whether the renderer last drew with the sky, for tests.
    pub fn sky_for_test(&self) -> (bool, Option<bool>) {
        (self.prefs.get().view.sky, self.gpu.as_ref().map(|g| g.renderer.show_sky))
    }

    /// Whether the SDK Settings window is open, for tests.
    pub fn sdk_settings_open_for_test(&self) -> bool {
        self.show_sdk_dialog
    }

    /// Results of the SDK Manager's last check of SDK `id`, for tests.
    pub fn sdk_check_for_test(&self, id: &str) -> Option<Vec<mapcraft_sdk_manager::Item>> {
        let dir = &self.sdks.iter().find(|i| i.sdk.as_ref().is_ok_and(|s| s.manifest.id == id))?.dir;
        self.sdk_manager.check_results(dir).cloned()
    }

    /// Names in the material list, and whether plugins are still listing theirs, for tests.
    pub fn materials_for_test(&self) -> (Vec<String>, bool) {
        (self.project.materials.iter().map(|m| m.name.clone()).collect(), self.material_list.is_some())
    }

    /// The status bar message, for tests.
    pub fn status_for_test(&self) -> &str {
        if self.status.is_empty() { &self.status_shown.0 } else { &self.status }
    }

    /// When the status bar message began showing, for tests.
    pub fn status_since_for_test(&self) -> Instant {
        self.status_shown.1
    }

    /// The output panel's lines, for tests.
    pub fn output_for_test(&self) -> &[String] {
        &self.output
    }

    /// The status bar's hint when no message is showing, for tests.
    pub fn hint_for_test(&self) -> String {
        self.tool_hint()
    }

    /// The id of the SDK the editor loaded for the map, for tests.
    pub fn project_sdk_for_test(&self) -> Option<&str> {
        self.project.id()
    }

    /// Ids of the SDKs found, in search order, for tests.
    pub fn sdk_ids_for_test(&self) -> Vec<String> {
        self.sdks.iter().filter_map(|i| Some(i.sdk.as_ref().ok()?.manifest.id.clone())).collect()
    }

    /// Replaces the registries the SDK Manager lists, for tests and snapshots.
    pub fn set_registries_for_test(&mut self, registries: Vec<String>) {
        self.prefs.update(|p| p.registries = registries);
        self.sdk_manager.registries_changed();
    }

    /// Where a world point shows in view `index`, for tests that drag things.
    pub fn screen_for_test(&self, index: usize, p: DVec3) -> Pos2 {
        let Some(pane) = self.panes.get(index) else { return Pos2::ZERO };
        let q = pane.camera.project(p, mapcraft_geom::DVec2::new(f64::from(pane.rect.width()), f64::from(pane.rect.height()))).unwrap_or_default();
        pane.rect.min + Vec2::new(q.x as f32, q.y as f32)
    }

    /// The maximized view, for tests.
    pub fn maximized_for_test(&self) -> Option<usize> {
        self.maximized
    }

    /// Where a point dragged in view `index` would snap, and whether a corner caught it.
    pub fn snap_for_test(&mut self, index: usize, p: DVec3) -> (DVec3, bool) {
        let rect = self.panes.get(index).map_or(Rect::NOTHING, |pane| pane.rect);
        self.snap_point(index, rect, p, &BTreeSet::new(), &[])
    }

    /// Whether a 3D view shows the fly speed the wheel last set, for tests.
    pub fn fly_speed_shown_for_test(&self) -> bool {
        self.fly_speed_changed.is_some()
    }

    /// The fly speed, for tests.
    pub fn fly_speed_for_test(&self) -> f64 {
        self.prefs.get().view.fly_speed
    }

    /// View `index`'s camera position, yaw and pitch, for tests.
    pub fn camera_for_test(&self, index: usize) -> (DVec3, f64, f64) {
        self.panes.get(index).map_or((DVec3::ZERO, 0.0, 0.0), |p| (p.camera.position, p.camera.yaw, p.camera.pitch))
    }

    /// Points view `index`'s camera from `eye` at `target`, for snapshots.
    pub fn look_for_test(&mut self, index: usize, eye: DVec3, target: DVec3) {
        if let Some(p) = self.panes.get_mut(index) {
            let d = target - eye;
            p.camera.position = eye;
            p.camera.yaw = d.y.atan2(d.x).to_degrees();
            p.camera.pitch = d.z.atan2(d.truncate().length()).to_degrees();
        }
    }

    /// Waits for the GPU to finish what it was given, and returns the last CPU render time of view `index`, for frame timing.
    pub fn finish_gpu_for_test(&self) {
        if let Some(gpu) = &self.gpu {
            let _ = gpu.state.device.poll(egui_wgpu::wgpu::PollType::wait_indefinitely());
        }
    }

    /// The milliseconds each view's last draw took; with `wait` set first, including the GPU's share.
    pub fn time_views_for_test(&mut self, wait: bool) -> &[f32] {
        self.wait_gpu = wait;
        &self.render_ms
    }

    pub fn load_pointfile_for_test(&mut self, path: &Path) {
        self.load_pointfile(path);
    }

    pub fn clip_points_for_test(&self) -> usize {
        self.clip_points.len()
    }

    /// Which side the Clip tool keeps, for tests.
    pub fn clip_keep_for_test(&self) -> mapcraft_engine::ClipKeep {
        self.clip_keep
    }

    /// Sets parameters of a generator group, as its inspector does.
    pub fn set_params_for_test(&mut self, id: NodeId, params: &serde_json::Value) {
        let Some(NodeKind::Group(mapcraft_map::Group { generator: Some(mut g), .. })) = self.session.map.get(id).map(|n| n.kind.clone()) else { return };
        if let (Some(own), Some(new)) = (g.params.as_object_mut(), params.as_object()) {
            own.extend(new.clone());
        }
        self.edit_generator(id, g);
    }

    pub fn run_command_for_test(&mut self, id: &str) {
        self.run_action(id);
    }

    pub(crate) fn run_command(&mut self, id: &str) {
        let material = match id {
            "tools.apply_material" => Some((self.session.tex.material.clone(), "Apply material")),
            "tools.clear_material" => Some((String::new(), "Clear material")),
            _ => None,
        };
        if let Some((material, label)) = material
            && self.session.face_selection.is_empty()
            && !self.session.selected_brushes().is_empty()
        {
            return self.apply_to_brushes(&material, label);
        }
        if let Err(e) = mapcraft_engine::execute(&mut self.session, id) {
            self.status = e.to_string();
        }
        self.mark_changed();
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        if self.uv_modal.is_some() {
            self.uv_modal_input(ctx);
            return;
        }
        if self.vertex.bevel.is_some() {
            self.bevel_modal_input(ctx);
            return;
        }
        if self.grab.is_some() {
            self.grab_input(ctx);
            return;
        }
        let logic = self.logic_active();
        if self.shader_editor.is_active() || logic {
            let prefs = self.prefs.get();
            for (shortcut, id) in crate::shortcuts::bindings(prefs.keymap, &prefs.shortcuts) {
                let save = matches!(id, "file.save" | "file.save_as" | "file.close" | "file.next_map" | "file.prev_map");
                let undo = !ctx.egui_wants_keyboard_input() && matches!(id, "edit.undo" | "edit.redo");
                let panel = logic && !ctx.egui_wants_keyboard_input() && id.starts_with("panel.");
                if (save || undo || panel) && ctx.input_mut(|input| input.consume_shortcut(&shortcut)) {
                    self.run_action(id);
                }
            }
            return;
        }
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        // WASD and friends fly the 3D camera while the right button is down.
        let flying = ctx.input(|i| i.pointer.secondary_down());
        let over_uv = self.uv_hovered.is_some();
        let prefs = self.prefs.get();
        for (sc, id) in crate::shortcuts::bindings(prefs.keymap, &prefs.shortcuts) {
            if (flying && !sc.modifiers.command)
                || (!over_uv && crate::shortcuts::uv_only(id))
                || (self.tool != Tool::Vertex && crate::shortcuts::vertex_only(id))
                || (self.tool != Tool::Clip && crate::shortcuts::clip_only(id))
            {
                continue;
            }
            if ctx.input_mut(|i| i.consume_shortcut(&sc)) {
                let tab = sc.logical_key == egui::Key::Tab;
                if tab {
                    ctx.memory_mut(|m| m.move_focus(egui::FocusDirection::None));
                }
                let id = if tab && id == "tool.vertex" && self.tool == Tool::Vertex { "tool.select" } else { id };
                let label = crate::shortcuts::actions().find(|a| a.0 == id).map_or("", |a| a.1);
                let pressed = self.chord(id).split(',').map(str::trim).find(|c| crate::shortcuts::parse(c) == Some(sc)).unwrap_or_default().to_string();
                self.note_key(pressed, label);
                if tab && id == "tool.vertex" {
                    // Tab comes back to the mode it left, as in Blender.
                    self.set_tool(Tool::Vertex);
                } else {
                    self.run_action(id);
                }
            }
        }
        for (key, id) in [(egui::Key::Minus, "view.grid_smaller"), (egui::Key::Equals, "view.grid_larger"), (egui::Key::Plus, "view.grid_larger")] {
            if !flying && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, key)) {
                self.run_action(id);
            }
        }
        self.clipboard(ctx);
        let escape = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        let unfocused = ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::WindowFocused(false))));
        if matches!(self.drag, Drag::Extrude { .. }) && (escape || unfocused) {
            self.cancel_extrude();
        } else if escape && self.reposition.is_some() {
            self.reposition = None;
        } else if escape && !self.tree_drag.is_empty() {
            self.tree_drag.clear();
        } else if escape && !ctx.egui_wants_keyboard_input() {
            if self.tool == Tool::Clip && !self.clip_points.is_empty() {
                self.pop_clip_point();
            } else if self.tool == Tool::Measure && self.ruler.clear() {
                // The next Escape leaves the tool.
            } else if self.tool != Tool::Select {
                self.set_tool(Tool::Select);
            } else {
                self.run_action("edit.select_none");
            }
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Enter) && i.modifiers.is_none()) && self.tool == Tool::Clip && self.clip_points.len() >= 2 {
            self.apply_clip();
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Enter)) && self.tool == Tool::Path {
            self.session.select_none();
            self.mark_changed();
        }
    }

    /// Switches tools; the Face tool takes over the selected brushes as picked faces, as in Hammer.
    pub(crate) fn set_tool(&mut self, t: Tool) {
        self.clip_points.clear();
        self.ruler = Default::default();
        self.block_class = None;
        self.drag = Drag::None;
        if t == Tool::Face && self.tool != Tool::Face {
            let map = &self.session.map;
            let brushes: BTreeSet<NodeId> = self.session.selected_brushes().into_iter().collect();
            let covered = mapcraft_map::covered_faces(map, Some(&brushes), &|m| self.session.see_through.contains(m));
            let faces: BTreeSet<_> = brushes
                .iter()
                .filter_map(|id| Some(map.get(*id)?.kind.brush()?.faces.iter().map(move |f| (*id, f.id)).collect::<Vec<_>>()))
                .flatten()
                .filter(|f| !covered.contains(f))
                .collect();
            if !covered.is_empty() {
                self.status = format!("Picked {} faces; left out {} hidden between touching brushes", faces.len(), covered.len());
            }
            self.session.face_selection = faces;
            self.session.selection.clear();
        } else if !matches!(t, Tool::Face | Tool::Sculpt | Tool::Extrude) {
            self.session.face_selection.clear();
        }
        self.tool = t;
        self.mark_changed();
    }

    /// Runs a bindable action: the shell's own, or an engine command.
    pub(crate) fn run_action(&mut self, id: &str) {
        if self.shader_editor.action(id) {
            return;
        }
        if crate::shortcuts::vertex_only(id) {
            self.vertex_action(id);
            return;
        }
        let tool = match id {
            "tool.select" => Some(Tool::Select),
            "tool.move" => Some(Tool::Move),
            "tool.extrude" => Some(Tool::Extrude),
            "tool.rotate" => Some(Tool::Rotate),
            "tool.scale" => Some(Tool::Scale),
            "tool.block" => Some(Tool::Block),
            "tool.entity" => Some(Tool::Entity),
            "tool.clip" => Some(Tool::Clip),
            "tool.vertex" | "tool.edge" => Some(Tool::Vertex),
            "tool.face" => Some(Tool::Face),
            "tool.sculpt" => Some(Tool::Sculpt),
            "tool.path" => Some(Tool::Path),
            "tool.measure" => Some(Tool::Measure),
            _ => None,
        };
        if let Some(t) = tool {
            self.set_tool(t);
            if t == Tool::Vertex {
                self.set_component_mode(if id == "tool.edge" { HandleKind::Edge } else { HandleKind::Vertex });
            }
            return;
        }
        use mapcraft_engine::SculptMode as M;
        let mode = match id {
            "sculpt.raise" => Some(M::Raise),
            "sculpt.lower" => Some(M::Lower),
            "sculpt.smooth" => Some(M::Smooth),
            "sculpt.flatten" => Some(M::Flatten),
            "sculpt.noise" => Some(M::Noise),
            "sculpt.paint" => Some(M::Paint),
            "sculpt.blur" => Some(M::Blur),
            _ => None,
        };
        if let Some(m) = mode {
            self.sculpt.0 = m;
            if self.tool != Tool::Sculpt {
                self.set_tool(Tool::Sculpt);
            }
            return;
        }
        match id {
            "file.new" => {
                self.new_sdk = self.project.id().map(String::from);
                self.show_new_dialog = true;
            }
            "file.open" => self.open_dialog(),
            "file.save" => {
                self.save(false);
            }
            "file.save_as" => {
                self.save(true);
            }
            "edit.preferences" => self.dialogs.preferences = true,
            "edit.open_data_folder" => match self.data_dir.as_deref().map(crate::sdk_manager::open_folder) {
                Some(Err(e)) => self.status = e,
                Some(Ok(())) => {}
                None => self.status = "This system has no data folder.".into(),
            },
            "file.close" => self.close_shown_tab(),
            "file.next_map" => self.step_tab(1),
            "file.prev_map" => self.step_tab(-1),
            "file.revert" => match self.session.path.clone() {
                Some(_) if self.session.is_dirty() => self.dialogs.revert = true,
                Some(p) => self.revert_to(&p),
                None => self.status = "This map has never been saved, so there is nothing to revert to".into(),
            },
            "file.reload_assets" => self.reload_assets(),
            "file.refresh_port" => self.refresh_port_dialog(),
            "file.export_gltf" => self.export_gltf_dialog(),
            "file.export_asset_pack" => self.export_asset_pack(),
            "file.add_material" => self.add_assets(crate::new_asset::AssetKind::Material),
            "file.add_model" => self.add_assets(crate::new_asset::AssetKind::Model),
            "material.inspect" => self.inspect_material(&self.session.tex.material.clone()),
            "material.revert" => self.revert_material(),
            "tools.shader_editor" | "tools.shader_graph" => self.shader_editor.open_graph(),
            "tools.shader_script" => {
                self.shader_editor.open_script();
                self.asset_tab = LeftTab::Shaders;
            }
            "edit.search" => self.dialogs.search = Some(crate::dialogs::CommandSearch::default()),
            "tools.transform" => self.dialogs.transform.open = true,
            "tools.move_to_pointer" => self.toggle_reposition(),
            "edit.cut" => self.clip_ask = Some(egui::ViewportCommand::RequestCut),
            "edit.copy" => self.clip_ask = Some(egui::ViewportCommand::RequestCopy),
            "edit.paste" => self.ask_paste(None, false),
            "edit.paste_in_place" => self.ask_paste(None, true),
            "transform.grab" => self.begin_grab(crate::grab::GrabMode::Move, false),
            "transform.rotate" => self.begin_grab(crate::grab::GrabMode::Rotate, false),
            "transform.scale" => self.begin_grab(crate::grab::GrabMode::Scale, false),
            "transform.duplicate" => self.begin_grab(crate::grab::GrabMode::Move, true),
            "tools.place_pivot" => self.place_pivot(),
            "view.pivot_center" => self.set_pivot(crate::grab::Pivot::Center),
            "view.pivot_origin" => self.set_pivot(crate::grab::Pivot::Origin),
            "view.pivot_placed" => self.set_pivot(crate::grab::Pivot::Placed),
            "view.local_axes" => {
                self.prefs.update(|p| p.view.local_axes = !p.view.local_axes);
            }
            "view.snap_surfaces" => {
                self.prefs.update(|p| p.view.snap_surfaces = !p.view.snap_surfaces);
            }
            "view.align_to_surface" => {
                self.prefs.update(|p| p.view.align_to_surface = !p.view.align_to_surface);
            }
            "tools.roll_cw" | "tools.roll_ccw" | "tools.pitch_cw" | "tools.pitch_ccw" | "tools.yaw_cw" | "tools.yaw_ccw" => {
                let cam = self.hovered_pane.and_then(|i| self.panes.get(i)).or(self.panes.first()).map(|p| p.camera);
                if let Some(axis) = cam.and_then(|c| turn_axis(&c, id)) {
                    if let Err(e) = self.session.rotate_selection(axis, 90.0) {
                        self.status = e.to_string();
                    }
                    self.mark_changed();
                }
            }
            "tools.array" => self.open_array(),
            "tools.randomize" => self.dialogs.randomize.open = true,
            "tools.place_decal" => self.place_decal(),
            "tools.drop_to_floor" => {
                let project = &self.project;
                let size = |e: &mapcraft_map::Entity| {
                    let (min, max) = mapcraft_render::entity_bounds(project, e);
                    Some(Aabb::new(min, max))
                };
                match self.session.drop_to_floor(&size) {
                    Ok(0) => {}
                    Ok(n) => self.status = format!("{n} of the selected objects have nothing solid below them and stayed put"),
                    Err(e) => self.status = e.to_string(),
                }
                self.mark_changed();
            }
            "edit.select_faces_by_material" => {
                match mapcraft_engine::execute(&mut self.session, id) {
                    Ok(()) => {
                        let picked = (self.session.face_selection.clone(), self.session.active_face);
                        self.set_tool(Tool::Face);
                        (self.session.face_selection, self.session.active_face) = picked;
                    }
                    Err(e) => self.status = e.to_string(),
                }
                self.mark_changed();
            }
            "edit.select_brushes_by_material" => {
                match mapcraft_engine::execute(&mut self.session, id) {
                    Ok(()) if self.tool == Tool::Face => self.set_tool(Tool::Select),
                    Ok(()) => {}
                    Err(e) => self.status = e.to_string(),
                }
                self.mark_changed();
            }
            "view.slope" => {
                self.prefs.update(|p| p.view.slope_colors = !p.view.slope_colors);
                self.mark_changed();
            }
            "run.load_pointfile" => {
                let mut dialog = rfd::FileDialog::new().add_filter("Leak trail", &["lin", "pts"]);
                if let Some(dir) = self.session.path.as_ref().and_then(|p| p.parent()) {
                    dialog = dialog.set_directory(dir);
                }
                if let Some(p) = dialog.pick_file() {
                    self.load_pointfile(&p);
                }
            }
            "run.unload_pointfile" => self.pointfile = None,
            "run.point_next" => self.step_pointfile(true),
            "run.point_prev" => self.step_pointfile(false),
            "tools.sweep" | "tools.spin" | "tools.tube" => self.run_curve(id),
            "tools.replace_materials" => self.open_replace_materials(),
            "tools.reset_painted_faces" => self.reset_painted_faces(),
            "tools.collision_to_brushes" => self.collision_to_brushes(),
            "view.snap_grid" => {
                self.prefs.update(|p| p.view.snap_grid = !p.view.snap_grid);
            }
            "view.snap_vertices" => {
                self.prefs.update(|p| p.view.snap_vertices = !p.view.snap_vertices);
            }
            "view.paste_at_pointer" => {
                self.prefs.update(|p| p.view.paste_at_pointer = !p.view.paste_at_pointer);
            }
            "view.heights_2d" => {
                self.prefs.update(|p| p.view.heights_2d = !p.view.heights_2d);
            }
            "view.link_zoom" => {
                self.prefs.update(|p| p.view.link_zoom = !p.view.link_zoom);
            }
            "view.sky" => {
                self.prefs.update(|p| p.view.sky = !p.view.sky);
            }
            "view.grid_3d" => {
                self.prefs.update(|p| p.view.grid_3d = !p.view.grid_3d);
            }
            "view.nodraw" => {
                self.prefs.update(|p| p.view.nodraw = !p.view.nodraw);
            }
            "view.triggers_in_lit" => {
                self.prefs.update(|p| p.view.triggers_in_lit = !p.view.triggers_in_lit);
            }
            "view.maximize" if self.prefs.get().view.single_view => {
                let next = self.maximized.map_or(0, |m| (m + 1) % self.panes.len().max(1));
                self.maximized = Some(next);
                self.status = format!("Showing {}; Space shows the next view", self.panes.get(next).map_or("", |p| p.camera.view.label()));
            }
            "view.maximize" if self.prefs.get().view.two_view && self.maximized.is_none() => {
                self.side_pane = self.side_pane % 3 + 1;
                self.status = format!("Showing {}; Space shows the next view", self.panes.get(self.side_pane).map_or("", |p| p.camera.view.label()));
            }
            "view.maximize" => {
                self.maximized = if self.maximized.is_some() { None } else { self.hovered_pane };
            }
            "view.single" => {
                let on = !self.prefs.get().view.single_view;
                self.prefs.update(|p| p.view.single_view = on);
                self.maximized = on.then(|| self.hovered_pane.unwrap_or(0));
            }
            "view.two" => {
                let on = !self.prefs.get().view.two_view || self.prefs.get().view.single_view;
                self.prefs.update(|p| {
                    p.view.two_view = on;
                    p.view.single_view &= !on;
                });
                self.maximized = None;
            }
            "view.origin" => self.frame_bounds(Aabb::new(DVec3::splat(-256.0), DVec3::splat(256.0))),
            "prefab.make_local" => self.make_local(),
            "prefab.save" => self.save_prefab(),
            "prefab.insert" => self.insert_prefab(),
            "prefab.reload" => self.reload_prefabs(),
            "file.sdk_settings" => {
                self.sdk_settings_for = None;
                self.show_sdk_dialog = true;
            }
            "file.sdk_manager" => self.sdk_manager.open = true,
            "file.switch_sdk" => self.dialogs.switch_sdk = true,
            "file.quit" => self.quit_requested = true,
            "help.shortcuts" => self.dialogs.shortcuts = !self.dialogs.shortcuts,
            "help.about" => self.dialogs.about = true,
            "help.check_updates" => self.check_updates(true),
            "help.changelog" => self.open_url = Some(CHANGELOG_URL),
            "file.publish_workshop" => self.open_workshop(),
            "tools.check_problems" => self.check_problems(),
            "layer.rename" => {
                let one = self.session.selection.first().copied().filter(|_| self.session.selection.len() == 1);
                self.rename_in_tree(one);
            }
            "layer.new" => {
                let n = self.session.map.nodes().filter(|(_, n)| matches!(n.kind, NodeKind::Layer(_))).count() + 1;
                if let Err(e) = self.session.create_layer(&format!("Layer {n}")) {
                    self.status = e.to_string();
                }
                self.mark_changed();
            }
            // Over a 2D view the key changes that view's look.
            "view.render_cycle" if self.hovered_pane.and_then(|i| self.panes.get(i)).is_some_and(|p| p.camera.is_2d() && p.uv.is_none()) => {
                self.run_action("view.heights_2d");
            }
            "view.render_cycle" => {
                self.render_mode = match self.render_mode {
                    RenderMode::Textured => RenderMode::Flat,
                    RenderMode::Flat => RenderMode::Wireframe,
                    RenderMode::Wireframe => RenderMode::Lit,
                    RenderMode::Lit => RenderMode::Textured,
                };
            }
            "view.render_textured" => self.render_mode = RenderMode::Textured,
            "view.render_flat" => self.render_mode = RenderMode::Flat,
            "view.render_wireframe" => self.render_mode = RenderMode::Wireframe,
            "view.render_lit" => self.render_mode = RenderMode::Lit,
            "run.bake_lighting" => self.start_native_bake(true),
            "run.auto_bake" => {
                self.prefs.update(|p| p.view.auto_bake = !p.view.auto_bake);
                self.bake.changed();
            }
            "view.show_fps" => {
                self.prefs.update(|p| p.view.show_fps = !p.view.show_fps);
            }
            "view.colorize" => {
                self.prefs.update(|p| p.view.colorize = !p.view.colorize);
                self.mark_changed();
            }
            "view.frame_all" => self.frame_all(),
            "view.frame_selection" => self.focus_selection(),
            "view.find_entities" => {
                self.bottom_tab = BottomTab::Find;
                self.show_bottom = true;
            }
            "panel.scene" => self.left_tab = LeftTab::Scene,
            "panel.scene_search" => {
                self.left_tab = LeftTab::Scene;
                self.tree_search.focus = true;
            }
            "panel.tags" => self.left_tab = LeftTab::Tags,
            "panel.materials" => self.asset_tab = LeftTab::Materials,
            "panel.entities" => self.asset_tab = LeftTab::Entities,
            "panel.maps" => self.asset_tab = LeftTab::Maps,
            "panel.models" => self.asset_tab = LeftTab::Models,
            "panel.shaders" => self.asset_tab = LeftTab::Shaders,
            "panel.history" => self.left_tab = LeftTab::History,
            "panel.logic" => self.toggle_logic(),
            "panel.output" => self.show_bottom = !self.show_bottom,
            "inspector.smart_edit" => self.smart_edit = !self.smart_edit,
            "inspector.changed_only" => self.inspector_changed = !self.inspector_changed,
            "shape.next" => {
                self.shape = crate::chrome::next_shape(self.shape);
                self.pick_plugin_shape(None);
            }
            "clip.next_side" => {
                use mapcraft_engine::ClipKeep as K;
                self.clip_keep = match self.clip_keep {
                    K::Both => K::Front,
                    K::Front => K::Back,
                    K::Back => K::Both,
                };
                self.clip_keep_chosen = true;
            }
            "clip.remove_point" => self.pop_clip_point(),
            "run.again" => {
                let count = self.project.sdk.as_ref().map_or(0, |s| s.manifest.compile.len());
                match self.last_compile.filter(|i| *i < count).or((count > 0).then_some(0)) {
                    Some(i) if self.compile.is_none() => self.start_compile(i),
                    Some(_) => self.status = "A compile is already running".into(),
                    None => self.status = "This SDK has no compile profiles".into(),
                }
            }
            "run.cancel" => {
                self.cancel_compile();
                self.cancel_native_bake();
            }
            "uv.grab" => self.begin_uv_modal(crate::uv::UvMode::Grab),
            "uv.rotate" => self.begin_uv_modal(crate::uv::UvMode::Rotate),
            "uv.scale" => self.begin_uv_modal(crate::uv::UvMode::Scale),
            "uv.fit" => self.fit_uv(),
            _ => self.run_command(id),
        }
    }

    fn save_prefab(&mut self) {
        if self.session.selection.is_empty() {
            self.status = "Select what the prefab should hold first".into();
            return;
        }
        let mut dialog = rfd::FileDialog::new().add_filter("MapCraft map", &["mcmap"]).set_file_name("prefab.mcmap");
        if let Some(dir) = self.session.path.as_ref().and_then(|p| p.parent()) {
            dialog = dialog.set_directory(dir);
        }
        if let Some(path) = dialog.save_file() {
            match self.session.save_selection_as_prefab(&path.with_extension(mapcraft_format::EXTENSION)) {
                Ok(_) => self.reload_prefabs(),
                Err(e) => self.status = e.to_string(),
            }
        }
    }

    fn insert_prefab(&mut self) {
        let Some(path) = rfd::FileDialog::new().add_filter("MapCraft map", &["mcmap"]).pick_file() else { return };
        self.place_prefab(&path);
    }

    pub(crate) fn place_prefab(&mut self, path: &Path) {
        let stored = self.session.relative_path(path);
        let at = self.cursor_world.map_or(DVec3::ZERO, |p| mapcraft_geom::snap(p, self.session.grid));
        if let Err(e) = self.session.insert_prefab(&stored, at) {
            self.status = e.to_string();
        }
        self.mark_changed();
    }

    /// Where Add Material and Add Model put the SDK's custom assets, shared by every map made with it.
    pub(crate) fn custom_folder(&self, sdk_id: &str) -> Option<PathBuf> {
        Some(self.data_dir.as_ref()?.join("custom").join(sdk_id))
    }

    /// Where pictures of materials brought in by imports are kept between sessions, one folder per SDK.
    pub(crate) fn material_cache(&self) -> Option<PathBuf> {
        Some(self.data_dir.as_ref()?.join("materials").join(self.project.id()?))
    }

    /// The chord shown next to an action in menus.
    pub(crate) fn chord(&self, id: &str) -> String {
        let p = self.prefs.get();
        // These arrive from the system as clipboard events, not as keys.
        let fixed = match id {
            "edit.cut" => "Ctrl+X",
            "edit.copy" => "Ctrl+C",
            "edit.paste" => "Ctrl+V",
            "edit.paste_in_place" => "Ctrl+Shift+V",
            _ => "",
        };
        crate::shortcuts::chord(id, p.keymap, &p.shortcuts).unwrap_or(fixed.into())
    }

    /// Remembers the active picked face's material and alignment for pasting.
    pub(crate) fn copy_face(&mut self) {
        let face = self.session.active_pick().and_then(|(id, f)| self.session.map.get(id)?.kind.brush()?.faces.iter().find(|x| x.id == f).cloned());
        match face {
            Some(f) => {
                self.status = format!("Copied the face's material and alignment ({}); Ctrl+V pastes them on picked faces", f.material);
                self.session.tex.material = f.material.clone();
                self.picked_face = Some(f);
            }
            None => self.status = "Pick a face to copy first".into(),
        }
    }

    pub(crate) fn paste_face(&mut self) {
        let result = match self.picked_face.clone() {
            Some(src) => self.session.paste_face(&src).map_err(|e| e.to_string()),
            None => Err("Copy a face first: Ctrl+C on a picked face, or Alt+click a face".into()),
        };
        if let Err(e) = result {
            self.status = e;
        }
        self.mark_changed();
    }

    fn clipboard(&mut self, ctx: &egui::Context) {
        let events: Vec<egui::Event> = ctx.input(|i| i.events.clone());
        for ev in events {
            match ev {
                egui::Event::Copy => self.note_key("Ctrl+C".into(), "Copy"),
                egui::Event::Cut => self.note_key("Ctrl+X".into(), "Cut"),
                egui::Event::Paste(_) => self.note_key("Ctrl+V".into(), "Paste"),
                _ => {}
            }
            match ev {
                egui::Event::Copy if self.tool == Tool::Face => self.copy_face(),
                egui::Event::Paste(_) if self.tool == Tool::Face => self.paste_face(),
                egui::Event::Copy | egui::Event::Cut => match self.session.copy_selection() {
                    Ok(text) => {
                        ctx.copy_text(text);
                        if matches!(ev, egui::Event::Cut) {
                            self.run_command("edit.delete");
                        }
                    }
                    Err(e) => self.status = e.to_string(),
                },
                egui::Event::Paste(text) => self.paste_text(ctx, &text),
                _ => {}
            }
        }
    }

    fn paste_text(&mut self, ctx: &egui::Context, text: &str) {
        let in_place = ctx.input(|i| i.modifiers.shift);
        // A paste asked for from a menu comes back as an event a frame later, or never when the clipboard is empty.
        let asked = self.paste_to.take().filter(|p| p.asked.elapsed().as_secs_f32() < 1.0);
        let clip = match mapcraft_format::clip_from_str(text) {
            Ok(clip) => clip,
            Err(e) => {
                self.status = format!("Cannot paste: {e}");
                return;
            }
        };
        let here = self.session.copied_here(&clip);
        let shift = if in_place || asked.as_ref().is_some_and(|p| p.in_place) {
            DVec3::ZERO
        } else {
            // What comes from another map keeps its place there unless the pointer says where it goes.
            let step = if here { self.session.grid } else { 0.0 };
            self.paste_shift(&clip).unwrap_or(DVec3::new(step, step, 0.0))
        };
        match self.session.paste_clip(clip, shift, asked.and_then(|p| p.into)) {
            Ok(()) if !here => self.note_pasted_materials(),
            Ok(()) => {}
            Err(e) => self.status = format!("Cannot paste: {e}"),
        }
        self.mark_changed();
    }

    /// Asks where to find the materials that came along from another map and that this one's project lacks.
    fn note_pasted_materials(&mut self) {
        let map = &self.session.map;
        let faces = self.session.selection.iter().flat_map(|id| map.subtree(*id)).filter_map(|id| map.get(id)?.kind.brush()).flat_map(|b| &b.faces);
        let names: BTreeSet<&str> = faces.map(|f| f.material.as_str()).filter(|n| !n.is_empty()).collect();
        let missing = names.iter().filter(|n| self.project.find_material(n).is_none()).count();
        if missing > 0 {
            self.status = format!("Pasted; this map's folders lack {missing} of its materials");
            self.assets_checked = false;
        }
    }

    /// The shift that puts the clipboard's middle under the pointer in 2D, or its bottom on the face under it in 3D.
    fn paste_shift(&self, clip: &mapcraft_format::Clip) -> Option<DVec3> {
        let boxed = mapcraft_engine::Session::clip_bounds(clip).filter(|_| self.prefs.get().view.paste_at_pointer)?;
        self.pointer_shift(boxed, &BTreeSet::new())
    }

    /// Pastes into `into` once the clipboard's text has come from the system.
    pub(crate) fn ask_paste(&mut self, into: Option<NodeId>, in_place: bool) {
        self.paste_to = Some(PasteTo { into, in_place, asked: std::time::Instant::now() });
        self.clip_ask = Some(egui::ViewportCommand::RequestPaste);
    }

    /// The shift that puts `boxed`'s middle under the pointer in 2D, or its bottom on the face under it in 3D, where `skip` nodes are no face.
    pub(crate) fn pointer_shift(&self, boxed: mapcraft_geom::Aabb, skip: &BTreeSet<NodeId>) -> Option<DVec3> {
        let (index, rect, pos) = self.paste_spot?;
        let at = self.paste_point(index, rect, pos, skip)?;
        let cam = self.panes.get(index)?.camera;
        let mut d = at - boxed.center();
        if cam.is_2d() {
            let depth = cam.view.axes().2.abs();
            d -= depth * d.dot(depth);
        } else {
            d.z += boxed.center().z - boxed.min.z;
        }
        if self.prefs.get().view.snap_grid {
            let z = d.z;
            d = mapcraft_geom::snap(d, self.session.grid);
            // In 3D the height comes from the face, so snapping it would float or sink the copy.
            if !cam.is_2d() {
                d.z = z;
            }
        }
        Some(d)
    }

    pub(crate) fn open_dialog_path(&mut self, path: PathBuf) {
        self.open_now(&path);
    }

    fn make_local(&mut self) {
        let doc = self.session.path.clone();
        if let Err(e) = self.session.make_local(&mut prefab_loader(&mut self.prefab_cache, doc)) {
            self.status = e.to_string();
        }
        self.mark_changed();
    }

    pub(crate) fn open_dialog(&mut self) {
        if let Some(p) = rfd::FileDialog::new().add_filter("MapCraft map", &["mcmap"]).pick_file() {
            self.open_now(&p);
        }
    }

    fn menu_bar(&mut self, ui: &mut egui::Ui) {
        egui::MenuBar::new().ui(ui, |ui| {
            ui.menu_button("File", |ui| {
                self.action_item(ui, "file.new", "New Map…");
                self.action_item(ui, "file.open", "Open…");
                ui.menu_button((crate::icons::slot(Some("clock")), "Open Recent"), |ui| {
                    let recent = self.prefs.get().recent.clone();
                    if recent.is_empty() {
                        ui.weak("No maps opened yet");
                    }
                    for p in recent {
                        let path = PathBuf::from(&p);
                        let name = path.file_name().map_or(p.clone(), |n| n.to_string_lossy().into_owned());
                        let folder = path.parent().map_or(String::new(), |d| d.display().to_string());
                        if ui.add(crate::icons::button(Some("map"), name).shortcut_text(folder)).clicked() {
                            self.open_now(&path);
                        }
                    }
                });
                ui.separator();
                self.action_item(ui, "file.save", "Save");
                self.action_item(ui, "file.save_as", "Save As…");
                self.action_item(ui, "file.revert", "Revert");
                self.action_item(ui, "file.close", "Close");
                ui.separator();
                self.import_menu(ui);
                self.export_menu(ui);
                self.action_item(ui, "file.add_material", "Add Material…");
                self.action_item(ui, "file.add_model", "Add Model…");
                self.workshop_menu(ui);
                ui.separator();
                self.action_item(ui, "file.switch_sdk", "Switch SDK…");
                self.action_item(ui, "file.sdk_settings", "SDK Settings…");
                self.action_item(ui, "file.sdk_manager", "SDK Manager…");
                self.action_item(ui, "file.reload_assets", "Reload Assets");
                ui.separator();
                self.action_item(ui, "file.quit", "Quit");
            });
            for (top, rows) in crate::menus::MENUS {
                ui.menu_button(*top, |ui| self.menu_rows(ui, rows));
            }
            self.plugins_menu(ui);
            ui.menu_button("Run", |ui| {
                let profiles: Vec<String> = self.project.sdk.iter().flat_map(|s| s.manifest.compile.iter().map(|p| p.name.clone())).collect();
                if profiles.is_empty() {
                    ui.weak("This SDK has no compile profiles");
                }
                for (i, name) in profiles.iter().enumerate() {
                    if ui.add_enabled(self.compile.is_none(), crate::icons::button(Some("play"), name)).clicked() {
                        self.start_compile(i);
                    }
                }
                if self.native_lightmaps() {
                    self.action_item(ui, "run.bake_lighting", "Bake Lighting");
                    self.action_item(ui, "run.auto_bake", "Automatic Light Bake");
                }
                ui.separator();
                self.action_item(ui, "run.again", "Run Last Profile");
                self.action_item(ui, "run.cancel", "Cancel");
                ui.separator();
                self.action_item(ui, "run.load_pointfile", "Load Leak Trail…");
                self.action_item(ui, "run.point_next", "Next Leak Point");
                self.action_item(ui, "run.point_prev", "Previous Leak Point");
                self.action_item(ui, "run.unload_pointfile", "Unload Leak Trail");
            });
            ui.menu_button("Help", |ui| {
                self.action_item(ui, "help.shortcuts", "Keyboard Shortcuts");
                self.action_item(ui, "help.check_updates", "Check for Updates");
                self.action_item(ui, "help.changelog", "Changelog");
                ui.separator();
                self.action_item(ui, "help.about", &format!("About {}", crate::BRAND));
            });
        });
    }

    pub(crate) fn check_problems(&mut self) {
        self.issues = mapcraft_engine::validate(&self.session.map, self.project.sdk.as_ref().map(|_| &self.project.game));
        let map = self.game_map();
        let name = self.session.path.as_ref().and_then(|p| p.file_stem()).map_or("untitled".into(), |s| s.to_string_lossy().into_owned());
        let mut found = Vec::new();
        for plugin in self.project.plugins.iter_mut().filter(|p| p.manifest.validates) {
            match plugin.validate(&map, &name) {
                Ok(list) => found.extend(list),
                Err(e) => self.output.push(e.to_string()),
            }
            self.output.extend(plugin.take_log());
        }
        for i in found {
            let node = i.node.map_or(mapcraft_map::ROOT, |n| self.owner(n));
            let severity = if i.error { mapcraft_engine::Severity::Error } else { mapcraft_engine::Severity::Warning };
            self.issues.push(mapcraft_engine::Issue { node, face: None, severity, message: i.message, fix: None });
        }
        self.bottom_tab = BottomTab::Issues;
        self.show_bottom = true;
    }

    fn dialogs(&mut self, ctx: &egui::Context) {
        if self.show_new_dialog {
            let mut open = true;
            egui::Window::new("New Map").collapsible(false).resizable(false).open(&mut open).show(ctx, |ui| {
                ui.label("SDK");
                let ids: Vec<(String, String)> =
                    self.sdks.iter().filter_map(|i| i.sdk.as_ref().ok()).map(|s| (s.manifest.id.clone(), s.manifest.name.clone())).collect();
                let current = self.new_sdk.clone();
                egui::ComboBox::from_id_salt("new-sdk")
                    .selected_text(ids.iter().find(|(i, _)| Some(i) == current.as_ref()).map_or("None", |(_, n)| n))
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.new_sdk, None, "None");
                        for (id, name) in &ids {
                            ui.selectable_value(&mut self.new_sdk, Some(id.clone()), name);
                        }
                    });
                if ui.button("Create").clicked() {
                    let sdk = self.new_sdk.clone();
                    self.show_new_dialog = false;
                    self.new_now(sdk);
                }
            });
            self.show_new_dialog &= open;
        }
        if self.show_sdk_dialog {
            self.sdk_dialog(ctx);
        }
        if self.shader_quit_dialog {
            let mut choice = None;
            egui::Modal::new(egui::Id::new("save-shaders-on-quit")).show(ctx, |ui| {
                ui.heading("Save shader changes before quitting?");
                ui.label("Script, graph or material documents have unsaved changes.");
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Save documents").clicked() {
                        choice = Some(1);
                    }
                    if ui.button("Discard shader changes").clicked() {
                        choice = Some(2);
                    }
                    if ui.button("Cancel").clicked() {
                        choice = Some(3);
                    }
                });
            });
            match choice {
                Some(1) => {
                    if self.shader_editor.save_all() {
                        self.shader_quit_dialog = false;
                        self.shader_quit_approved = true;
                        self.quit_next();
                    } else {
                        self.shader_quit_dialog = false;
                        self.status = "Shader changes were not saved; quitting canceled".into();
                    }
                }
                Some(2) => {
                    self.shader_quit_dialog = false;
                    self.shader_quit_approved = true;
                    self.quit_next();
                }
                Some(_) => {
                    self.shader_quit_dialog = false;
                    self.shader_quit_approved = false;
                    self.updates.relaunch = false;
                }
                None => {}
            }
        }
        self.save_changes_dialog(ctx);
        if let Some(i) = self.confirm_tools {
            let mut choice = None;
            egui::Modal::new(egui::Id::new("confirm-tools")).show(ctx, |ui| {
                ui.heading("Run this SDK's programs?");
                ui.label("Compile profiles run programs named by the SDK. Only allow this for SDKs you trust.");
                ui.horizontal(|ui| {
                    if ui.button("Allow").clicked() {
                        choice = Some(true);
                    }
                    if ui.button("Cancel").clicked() {
                        choice = Some(false);
                    }
                });
            });
            match choice {
                Some(true) => {
                    if let Some(id) = self.project.id().map(String::from) {
                        self.prefs.update(|p| {
                            p.approved_tools.insert(id);
                        });
                    }
                    self.confirm_tools = None;
                    self.start_compile(i);
                }
                Some(false) => self.confirm_tools = None,
                None => {}
            }
        }
    }

    fn sdk_dialog(&mut self, ctx: &egui::Context) {
        let mut open = true;
        let Some(sdk) = self.sdk_settings_for.clone().or_else(|| self.project.sdk.clone()) else {
            egui::Window::new("SDK Settings").open(&mut open).show(ctx, |ui| {
                ui.label("This map has no SDK. Pick one with File > New Map.");
                ui.label("SDK folders searched:");
                for (d, _) in self.sdk_search_dirs() {
                    ui.monospace(d.display().to_string());
                }
            });
            self.show_sdk_dialog &= open;
            return;
        };
        // Settings for an SDK the map does not use are saved as typed and apply when it loads.
        let current = self.project.id() == Some(sdk.manifest.id.as_str());
        let mut vars = if current { self.project.vars.clone() } else { self.sdk_vars(&sdk.manifest.id, Some(&sdk)) };
        let mut changed = false;
        let mut apply = false;
        let mut dirs = self.prefs.get().sdk_textures.get(&sdk.manifest.id).cloned().unwrap_or_default();
        let mut dirs_changed = false;
        let editing = if current { self.project.missing_for_editing() } else { Vec::new() };
        // Paths that materials and entities need come first; the rest only matter for Run.
        let mut paths: Vec<_> = sdk.manifest.paths.iter().collect();
        let needed = |k: &String| sdk.manifest.textures.roots.iter().chain(&sdk.manifest.fgd).any(|s| s.contains(&format!("${{{k}}}")));
        paths.sort_by_key(|(k, _)| !needed(k));
        egui::Window::new(format!("{} SDK Settings", sdk.manifest.name)).open(&mut open).min_width(680.0).show(ctx, |ui| {
            if paths.is_empty() {
                ui.label("This SDK has no folders or programs to set.");
            }
            egui::Grid::new("sdk-paths").num_columns(3).min_col_width(80.0).show(ui, |ui| {
                for (key, setting) in paths {
                    let label = ui.label(&setting.prompt);
                    let mut value = vars.get(key).cloned().unwrap_or_default();
                    let bad = !value.is_empty() && !std::path::Path::new(&value).exists();
                    let edit = egui::TextEdit::singleline(&mut value).min_size(egui::vec2(300.0, 0.0)).desired_width(300.0);
                    let edit = if bad { edit.text_color(egui::Color32::LIGHT_RED) } else { edit };
                    if ui.add(edit).on_hover_text(if bad { "This path does not exist" } else { "" }).changed() {
                        vars.insert(key.clone(), value.clone());
                        changed = true;
                    }
                    if ui.button("Browse…").clicked() {
                        let picked = if setting.kind == "file" { rfd::FileDialog::new().pick_file() } else { rfd::FileDialog::new().pick_folder() };
                        if let Some(p) = picked {
                            vars.insert(key.clone(), p.to_string_lossy().into_owned());
                            changed = true;
                        }
                    }
                    ui.end_row();
                    if editing.contains(key) {
                        label.on_hover_text("Needed to load materials and entities");
                    }
                }
            });
            if !editing.is_empty() {
                ui.colored_label(crate::chrome::ACCENT, format!("Materials load once {} is set.", editing.join(", ")));
            }
            ui.separator();
            let heading = ui
                .label("Texture folders")
                .on_hover_text("More folders of materials, or single files such as a WAD, searched after the SDK's own, which win when both hold a name");
            let mut remove = None;
            for (i, d) in dirs.iter().enumerate() {
                ui.horizontal(|ui| {
                    let missing = !std::path::Path::new(d).exists();
                    let text = egui::RichText::new(d).monospace();
                    let label = ui.label(if missing { text.color(egui::Color32::LIGHT_RED) } else { text });
                    if missing {
                        label.on_hover_text("This folder or file does not exist");
                    }
                    if crate::chrome::icon_button(ui, "trash_can", "Remove", 20.0, false).on_hover_text("Take it off the list").clicked() {
                        remove = Some(i);
                    }
                });
            }
            if let Some(i) = remove {
                dirs.remove(i);
                dirs_changed = true;
            }
            ui.horizontal(|ui| {
                let typed = &mut self.dialogs.new_texture_dir;
                ui.add(egui::TextEdit::singleline(typed).hint_text("A folder, or one file such as a WAD").desired_width(300.0)).labelled_by(heading.id);
                let mut added = None;
                if ui.add_enabled(!typed.trim().is_empty(), egui::Button::new("Add")).clicked() {
                    added = Some(typed.trim().to_string());
                    typed.clear();
                }
                if ui.button("Browse…").on_hover_text("Pick a folder").clicked()
                    && let Some(p) = rfd::FileDialog::new().pick_folder()
                {
                    added = Some(p.to_string_lossy().into_owned());
                }
                if ui.button("File…").on_hover_text("Pick one file, such as a texture WAD").clicked()
                    && let Some(p) = rfd::FileDialog::new().pick_file()
                {
                    added = Some(p.to_string_lossy().into_owned());
                }
                if let Some(d) = added.filter(|d| !dirs.contains(d)) {
                    dirs.push(d);
                    dirs_changed = true;
                }
            });
            if current {
                ui.separator();
                ui.label("Folders shown in the Materials panel")
                    .on_hover_text("Hidden folders stay hidden for every map on this SDK; faces using them still draw");
                self.texture_folder_toggles(ui);
                ui.horizontal(|ui| {
                    apply = ui.add_enabled(self.sdk_paths_changed || changed || dirs_changed, egui::Button::new("Apply")).clicked();
                    ui.label(egui::RichText::new("Closing the window applies changes too.").color(crate::chrome::TEXT_WEAK));
                });
            } else {
                ui.label(egui::RichText::new("Saved as you type; used whenever a map with this SDK opens.").color(crate::chrome::TEXT_WEAK));
            }
        });
        if changed {
            let id = sdk.manifest.id.clone();
            if current {
                self.sdk_paths_changed = true;
                self.project.vars = vars.clone();
            }
            self.prefs.update(|p| {
                p.sdk_paths.insert(id, vars);
            });
        }
        if dirs_changed {
            self.sdk_paths_changed |= current;
            let id = sdk.manifest.id.clone();
            self.prefs.update(|p| {
                p.sdk_textures.insert(id, dirs);
            });
        }
        self.show_sdk_dialog &= open;
        if !self.show_sdk_dialog {
            self.sdk_settings_for = None;
        }
        if current && (apply || !self.show_sdk_dialog) && self.sdk_paths_changed {
            self.sdk_paths_changed = false;
            self.load_project(Some(sdk.manifest.id.clone()));
            self.show_sdk_dialog = !open || apply;
            self.show_sdk_dialog &= open;
        }
    }

    pub(crate) fn start_compile(&mut self, index: usize) {
        self.last_compile = Some(index);
        let Some(sdk) = self.project.sdk.clone() else { return };
        let Some(profile) = sdk.manifest.compile.get(index).cloned() else { return };
        if !self.prefs.get().approved_tools.contains(&sdk.manifest.id) {
            self.confirm_tools = Some(index);
            return;
        }
        if profile.bake.is_some() {
            self.start_bake(index, true);
            return;
        }
        if !self.save(false) {
            return;
        }
        let Some(path) = self.session.path.clone() else { return };
        // The game gets the map's full bake, so a missing or outdated one is baked before packing.
        if self.native_lightmaps() && profile.steps.iter().any(|s| matches!(s, mapcraft_sdk::Step::Pack { .. })) && !self.saved_bake_current(&path) {
            self.output.push(format!("== {}: baking lighting first ==", profile.name));
            self.bake.then_compile = Some(index);
            self.start_native_bake(true);
            return;
        }
        let mut vars = self.project.vars.clone();
        vars.extend(mapcraft_sdk::builtin_vars(&path, &sdk.dir));
        // Games load one file, so prefabs are baked in first; the copy keeps the map's name.
        let has_prefabs = self.session.map.nodes().any(|(_, n)| matches!(n.kind, NodeKind::Prefab(_)));
        if has_prefabs
            && let (Some((flat, _)), Some(dir)) = (&self.display, self.data_dir.as_ref().map(|d| d.join("compile")))
            && let Some(file) = path.file_name()
        {
            let copy = dir.join(file);
            let written = std::fs::create_dir_all(&dir).map_err(|e| e.to_string()).and_then(|()| {
                mapcraft_format::save_with(&copy, flat, self.session.sdk.as_deref(), &serde_json::Value::Null, &self.session.see_through)
                    .map_err(|e| e.to_string())
            });
            match written {
                Ok(()) => {
                    vars.insert("map".into(), copy.to_string_lossy().into_owned());
                }
                Err(e) => {
                    self.status = format!("cannot bake prefabs for the compile: {e}");
                    return;
                }
            }
        }
        self.output.push(format!("== {} ==", profile.name));
        // Exporters are plugins, which live on this thread, so export steps run before the tools do.
        for step in &profile.steps {
            let mapcraft_sdk::Step::Export { export, to } = step else { continue };
            let written = mapcraft_sdk::expand(to, &vars).map_err(|e| e.to_string()).and_then(|to| self.export_to(export, Path::new(&to)));
            if let Err(e) = written {
                self.output.push(format!("== failed: {e} =="));
                self.status = e;
                self.show_bottom = true;
                self.bottom_tab = BottomTab::Output;
                return;
            }
        }
        for step in &profile.steps {
            let mapcraft_sdk::Step::Pack { pack, to } = step else { continue };
            let expanded = mapcraft_sdk::expand(pack, &vars).and_then(|p| Ok((p, mapcraft_sdk::expand(to, &vars)?))).map_err(|e| e.to_string());
            match expanded.and_then(|(map, to)| self.pack_map(Path::new(&map), Path::new(&to))) {
                Ok(written) => self.output.push(format!("Wrote {}", written.display())),
                Err(e) => {
                    self.output.push(format!("== failed: {e} =="));
                    self.status = e;
                    self.show_bottom = true;
                    self.bottom_tab = BottomTab::Output;
                    return;
                }
            }
        }
        let export = profile.steps.iter().find_map(|s| if let mapcraft_sdk::Step::Export { export, .. } = s { Some(export.clone()) } else { None });
        let name = path.file_stem().map_or("untitled".into(), |s| s.to_string_lossy().into_owned());
        let export = export.map(|id| (id, self.game_map(), name));
        let (tx, rx) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let done = Arc::new(AtomicBool::new(false));
        let (c, d) = (cancel.clone(), done.clone());
        let ids: Vec<String> =
            profile.steps.iter().filter_map(|s| if let mapcraft_sdk::Step::Embed { embed, .. } = s { Some(embed.clone()) } else { None }).collect();
        let embedders: Vec<(String, Option<(PathBuf, mapcraft_sdk::Vfs)>)> = ids.into_iter().map(|id| (id.clone(), self.project.embedder(&id))).collect();
        let pictures = if embedders.is_empty() { Vec::new() } else { self.project.embed_pictures(&self.session.map) };
        let host = self.plugin_host.clone();
        std::thread::spawn(move || {
            let log = tx.clone();
            let mut embed = |id: &str, into: &Path| -> Result<(), String> {
                let Some((_, Some((plugin, vfs)))) = embedders.iter().find(|(e, _)| e == id) else {
                    return Err(format!("no plugin of this SDK embeds `{id}`"));
                };
                let host = host.as_ref().ok_or("plugins could not start")?;
                let mut plugin = host.load_file(plugin, vfs.clone()).map_err(|e| e.to_string())?;
                let mut loaded = Vec::new();
                for (name, file) in &pictures {
                    match crate::project::open_picture(file) {
                        Ok(img) => {
                            let img = img.to_rgba8();
                            loaded.push((name.clone(), mapcraft_plugin_host::Picture { width: img.width(), height: img.height(), rgba: img.into_raw() }));
                        }
                        Err(e) => {
                            let _ = log.send(format!("cannot read {} for {name}: {e}", file.display()));
                        }
                    }
                }
                let count = loaded.len();
                let data = std::fs::read(into).map_err(|e| e.to_string())?;
                let out = plugin.embed(id, data, loaded).map_err(|e| e.to_string())?;
                std::fs::write(into, out).map_err(|e| e.to_string())?;
                let _ = log.send(format!("Embedded {count} materials"));
                Ok(())
            };
            let result = mapcraft_sdk::run_profile_with(
                &profile,
                &vars,
                &mut |line| {
                    let _ = tx.send(line.to_string());
                },
                &c,
                &mut embed,
            );
            let _ = tx.send(match result {
                Ok(()) => "== finished ==".to_string(),
                Err(e) => format!("== failed: {e} =="),
            });
            d.store(true, Ordering::Relaxed);
        });
        self.compile = Some(CompileJob { map: self.tabs.shown(), rx, cancel, done, started: std::time::SystemTime::now(), export, log: Vec::new() });
        self.pointfile = None;
        self.show_bottom = true;
        self.bottom_tab = BottomTab::Output;
    }

    fn poll_materials(&mut self, ctx: &egui::Context) {
        let Some(rx) = &self.material_list else { return };
        match rx.try_recv() {
            Ok(listed) => {
                self.material_list = None;
                let problems = self.project.take_listed(listed);
                self.output.extend(problems);
                let roles = self.project.materials.iter().filter(|m| m.blend != mapcraft_map::BlendRole::Layer);
                self.session.blend_roles.extend(roles.map(|m| (m.name.clone(), m.blend)));
                if let Some(dir) = self.material_cache() {
                    self.project.add_cached_materials(&dir);
                }
                self.thumbs.clear();
                if let Some(gpu) = &mut self.gpu {
                    gpu.renderer.forget_materials();
                }
                self.scene_dirty = true;
            }
            Err(mpsc::TryRecvError::Empty) => ctx.request_repaint_after(std::time::Duration::from_millis(100)),
            Err(mpsc::TryRecvError::Disconnected) => self.material_list = None,
        }
    }

    fn poll_compile(&mut self, ctx: &egui::Context) {
        let Some(job) = &mut self.compile else { return };
        let done = job.done.load(Ordering::Relaxed);
        let lines: Vec<String> = job.rx.try_iter().collect();
        job.log.extend(lines.iter().cloned());
        if job.log.len() > MAX_COMPILE_LOG {
            job.log.drain(..job.log.len() - MAX_COMPILE_LOG);
        }
        self.output.extend(lines);
        if !done {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
            return;
        }
        let Some(job) = self.compile.take() else { return };
        // Its leak trail and problems name nodes of a map that no longer shows.
        if job.map != self.tabs.shown() {
            self.output.push("== the map that ran has another tab; run it again there to see its problems and leak trail ==".into());
            return;
        }
        if let Some(trail) = self.session.path.as_deref().and_then(|p| find_pointfile(p, job.started)) {
            self.load_pointfile(&trail);
        }
        self.compile_issues(job.export, &job.log);
    }

    /// Lists the problems the profile's exporter finds in the compile's output, on the nodes they name.
    fn compile_issues(&mut self, export: Option<(String, Map, String)>, log: &[String]) {
        let Some((id, map, name)) = export else { return };
        let Some(plugin) = self.project.plugins.iter_mut().find(|p| p.manifest.exporters.iter().any(|e| e.id == id)) else { return };
        let found = plugin.compile_issues(&map, &name, log);
        self.output.extend(plugin.take_log());
        let found = match found {
            Ok(found) if !found.is_empty() => found,
            Ok(_) => return,
            Err(e) => return self.output.push(e.to_string()),
        };
        self.issues = found
            .into_iter()
            .map(|i| {
                let node = i.node.map_or(mapcraft_map::ROOT, |n| self.owner(n));
                let severity = if i.error { mapcraft_engine::Severity::Error } else { mapcraft_engine::Severity::Warning };
                mapcraft_engine::Issue { node, face: None, severity, message: i.message, fix: None }
            })
            .collect();
        self.bottom_tab = BottomTab::Issues;
        self.show_bottom = true;
    }

    /// The open maps on the left and what fills the center on the right; true when a shader editor does.
    fn workspace_row(&mut self, ui: &mut egui::Ui) -> bool {
        let width_id = egui::Id::new("workspace-tabs-width");
        let width = ui.data(|d| d.get_temp::<f32>(width_id)).unwrap_or(160.0);
        ui.horizontal(|ui| {
            let room = (ui.available_width() - width).max(80.0);
            let strip =
                egui::ScrollArea::horizontal().id_salt("map-tabs").max_width(room).scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden);
            strip.auto_shrink(false).min_scrolled_height(0.0).max_height(24.0).show(ui, |ui| ui.horizontal(|ui| self.map_tabs(ui)));
            let r = ui.scope(|ui| self.shader_editor.workspace_tabs(ui, &mut self.logic.active));
            let used = r.response.rect.width() + ui.spacing().item_spacing.x;
            if (used - width).abs() > 0.5 {
                ui.data_mut(|d| d.insert_temp(width_id, used));
                ui.ctx().request_repaint();
            }
            r.inner
        })
        .inner
    }

    fn central(&mut self, ui: &mut egui::Ui) {
        self.hovered_pane = None;
        ui.painter().rect_filled(ui.max_rect(), 0.0, crate::chrome::PANEL);
        let active = egui::Frame::new().inner_margin(egui::Margin::symmetric(8, 4)).show(ui, |ui| self.workspace_row(ui)).inner;
        if active || self.logic.active {
            for pane in &mut self.panes {
                pane.rect = Rect::NOTHING;
            }
            if !active {
                self.logic_view(ui);
                return;
            }
            let errors = self.shader_errors();
            let out =
                egui::Frame::new().inner_margin(egui::Margin::symmetric(8, 0)).show(ui, |ui| self.shader_editor.content(ui, &mut self.session, &errors)).inner;
            self.shader_outcome(out);
            return;
        }
        let full = ui.available_rect_before_wrap();
        self.hovered_pane = None;
        ui.painter().rect_filled(full, 0.0, crate::chrome::BG);
        if self.prefs.get().view.single_view && self.maximized.is_none() {
            self.maximized = Some(0);
        }
        if let Some(m) = self.maximized {
            self.pane_ui(ui, m, full);
            return;
        }
        let gap = 4.0;
        let split = Pos2::new(full.left() + full.width() * self.split.x, full.top() + full.height() * self.split.y);
        if self.prefs.get().view.two_view {
            self.pane_ui(ui, 0, Rect::from_min_max(full.min, Pos2::new(split.x - gap / 2.0, full.bottom())));
            self.pane_ui(ui, self.side_pane, Rect::from_min_max(Pos2::new(split.x + gap / 2.0, full.top()), full.max));
            let v = ui.interact(Rect::from_x_y_ranges(split.x - gap..=split.x + gap, full.y_range()), ui.id().with("split-x"), egui::Sense::drag());
            if v.dragged()
                && let Some(p) = ui.ctx().pointer_interact_pos()
            {
                self.split.x = ((p.x - full.left()) / full.width()).clamp(0.1, 0.9);
            }
            if v.hovered() || v.dragged() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
            }
            return;
        }
        let rects = [
            Rect::from_min_max(full.min, split - Vec2::splat(gap / 2.0)),
            Rect::from_min_max(Pos2::new(split.x + gap / 2.0, full.top()), Pos2::new(full.right(), split.y - gap / 2.0)),
            Rect::from_min_max(Pos2::new(full.left(), split.y + gap / 2.0), Pos2::new(split.x - gap / 2.0, full.bottom())),
            Rect::from_min_max(split + Vec2::splat(gap / 2.0), full.max),
        ];
        for (i, r) in rects.into_iter().enumerate() {
            self.pane_ui(ui, i, r);
        }
        let handle = Rect::from_center_size(split, Vec2::splat(gap * 3.0));
        let v = ui.interact(Rect::from_x_y_ranges(split.x - gap..=split.x + gap, full.y_range()), ui.id().with("split-x"), egui::Sense::drag());
        let h = ui.interact(Rect::from_x_y_ranges(full.x_range(), split.y - gap..=split.y + gap), ui.id().with("split-y"), egui::Sense::drag());
        let c = ui.interact(handle, ui.id().with("split-xy"), egui::Sense::drag());
        if let Some(p) = ui.ctx().pointer_interact_pos() {
            if v.dragged() || c.dragged() {
                self.split.x = ((p.x - full.left()) / full.width()).clamp(0.1, 0.9);
            }
            if h.dragged() || c.dragged() {
                self.split.y = ((p.y - full.top()) / full.height()).clamp(0.1, 0.9);
            }
        }
        if v.hovered() || v.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
        } else if h.hovered() || h.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
        }
    }

    fn pane_ui(&mut self, ui: &mut egui::Ui, index: usize, rect: Rect) {
        let header = Rect::from_min_size(rect.min, Vec2::new(rect.width(), 22.0));
        let body = Rect::from_min_max(Pos2::new(rect.left(), header.bottom()), rect.max);
        let active = ui.rect_contains_pointer(rect);
        if active {
            self.hovered_pane = Some(index);
        }
        self.pane_header(ui, index, header, active);
        if self.panes.get(index).is_some_and(|p| p.uv.is_some()) {
            if active {
                self.uv_hovered = Some(crate::uv::UvView::Pane(index));
            }
            self.uv_view(ui, crate::uv::UvView::Pane(index), body);
        } else {
            self.viewport(ui, index, body);
            if self.panes.get(index).is_some_and(|p| !p.camera.is_2d()) {
                self.axis_widget(ui, index, body);
            }
        }
        if active {
            ui.painter().rect_stroke(rect, 0.0, egui::Stroke::new(1.0, crate::chrome::ACCENT.gamma_multiply(0.7)), egui::StrokeKind::Inside);
        }
    }

    pub(crate) fn cancel_compile(&self) {
        if let Some(job) = &self.compile {
            job.cancel.store(true, Ordering::Relaxed);
        }
    }

    fn take_screenshot(&mut self, ctx: &egui::Context) {
        let Some(path) = self.screenshot.clone() else { return };
        self.frame += 1;
        if self.frame == 10 {
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
        }
        let shot = ctx.input(|i| {
            i.events.iter().find_map(|e| match e {
                egui::Event::Screenshot { image, .. } => Some(image.clone()),
                _ => None,
            })
        });
        if let Some(img) = shot {
            let [w, h] = img.size;
            let bytes: Vec<u8> = img.pixels.iter().flat_map(|c| c.to_array()).collect();
            if let Some(buf) = image::RgbaImage::from_raw(w as u32, h as u32, bytes)
                && let Err(e) = buf.save(&path)
            {
                log::error!("screenshot: {e}");
            }
            self.screenshot = None;
            self.quit_confirmed = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        ctx.request_repaint();
    }

    pub(crate) fn map_name(&self) -> String {
        self.session.path.as_ref().and_then(|p| p.file_name()).map_or("Untitled".to_string(), |n| n.to_string_lossy().into_owned())
    }

    fn title(&self) -> String {
        format!("{}{} - {}", if self.session.is_dirty() { "*" } else { "" }, self.map_name(), crate::BRAND)
    }
}

/// The map's autosave name: its name, a hash of its full path and the editor's process, so no two maps or editors share one.
pub(crate) fn autosave_name(path: Option<&Path>, tab: u64, process: u32) -> String {
    let Some(p) = path else { return format!("untitled-{tab}-{process}.autosave.mcmap") };
    let full = p.canonicalize().unwrap_or_else(|_| p.to_path_buf());
    // FNV-1a rather than std's hasher, whose output may change between Rust releases.
    let hash = full.to_string_lossy().bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3));
    let stem = p.file_stem().map_or("untitled".into(), |s| s.to_string_lossy().into_owned());
    format!("{stem}-{hash:016x}-{process}.autosave.mcmap")
}

/// Copies `path` to `backups/<name>.1.mcmap` beside it, first moving older copies up a number and dropping the one past `keep`.
fn rotate_backups(path: &Path, keep: u32) -> std::io::Result<()> {
    let (Some(dir), Some(stem)) = (path.parent(), path.file_stem()) else { return Ok(()) };
    let keep = keep.min(99);
    if keep == 0 || !path.is_file() {
        return Ok(());
    }
    let dir = dir.join("backups");
    let name = |n: u32| dir.join(format!("{}.{n}.{}", stem.to_string_lossy(), mapcraft_format::EXTENSION));
    // Saving an unchanged map must not push real earlier versions out.
    if name(1).is_file() && std::fs::read(path)? == std::fs::read(name(1))? {
        return Ok(());
    }
    if !dir.is_dir() {
        std::fs::create_dir_all(&dir)?;
        // Keeps Godot from importing every backup as a scene.
        std::fs::write(dir.join(".gdignore"), "")?;
    }
    let _ = std::fs::remove_file(name(keep));
    for n in (1..keep).rev() {
        if name(n).is_file() {
            std::fs::rename(name(n), name(n + 1))?;
        }
    }
    std::fs::copy(path, name(1)).map(|_| ())
}

/// Points of a leak trail, one `x y z` per line as qbsp's .pts and vbsp's .lin write them.
fn parse_pointfile(text: &str) -> Vec<DVec3> {
    const MAX_POINTS: usize = 1 << 20;
    text.lines()
        .filter_map(|l| {
            let v: Vec<f64> = l.split_whitespace().take(3).map(|t| t.parse::<f64>().ok().filter(|x| x.is_finite())).collect::<Option<_>>()?;
            match v[..] {
                [x, y, z] => Some(DVec3::new(x, y, z)),
                _ => None,
            }
        })
        .take(MAX_POINTS)
        .collect()
}

/// The leak trail a compile of `map` wrote after `since`, in the map's build folder or beside it.
fn find_pointfile(map: &Path, since: std::time::SystemTime) -> Option<PathBuf> {
    let (dir, stem) = (map.parent()?, map.file_stem()?.to_string_lossy());
    [dir.join("build"), dir.to_path_buf()]
        .iter()
        .flat_map(|d| ["lin", "pts"].map(|x| d.join(format!("{stem}.{x}"))))
        .filter_map(|p| Some((p.metadata().ok()?.modified().ok()?, p)))
        .filter(|(t, _)| *t >= since)
        .max_by_key(|(t, _)| *t)
        .map(|(_, p)| p)
}

/// Loads prefabs by the path stored in an instance, relative to the map at `doc`, once each.
pub(crate) fn prefab_loader(cache: &mut HashMap<String, Option<Map>>, doc: Option<PathBuf>) -> impl FnMut(&str) -> Option<Map> + '_ {
    move |stored| {
        cache
            .entry(stored.to_string())
            .or_insert_with(|| craft_docpath::resolve_absolute(stored, doc.as_deref()).ok().and_then(|p| mapcraft_format::load(&p).ok()).map(|f| f.map))
            .clone()
    }
}

impl eframe::App for MapCraftApp {
    /// Releases held mouse buttons when the window loses focus, since Alt+Tab can swallow the release and leave a drag or fly stuck.
    fn raw_input_hook(&mut self, ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        if !raw_input.events.iter().any(|e| matches!(e, egui::Event::WindowFocused(false))) {
            return;
        }
        let (pos, down) = ctx.input(|i| {
            let down: Vec<egui::PointerButton> = [egui::PointerButton::Primary, egui::PointerButton::Secondary, egui::PointerButton::Middle]
                .into_iter()
                .filter(|b| i.pointer.button_down(*b))
                .collect();
            (i.pointer.latest_pos().unwrap_or_default(), down)
        });
        for button in down {
            raw_input.events.push(egui::Event::PointerButton { pos, button, pressed: false, modifiers: egui::Modifiers::NONE });
        }
    }

    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.session.click_groups = self.prefs.get().view.click_selects_group;
        if ctx.input(|i| i.viewport().close_requested()) && !self.quit_confirmed && (self.any_unsaved() || self.shader_editor.has_unsaved()) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            if self.shader_editor.has_unsaved() && !self.shader_quit_approved {
                self.shader_quit_dialog = true;
            } else {
                self.quit_next();
            }
        }
        if let Some(url) = self.open_url.take() {
            ctx.open_url(egui::OpenUrl::new_tab(url));
        }
        if self.quit_confirmed || std::mem::take(&mut self.quit_requested) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        self.prefs.tick(Instant::now());
        self.frames.push_back(Instant::now());
        while self.frames.len() > 60 {
            self.frames.pop_front();
        }
        self.autosave();
        self.poll_compile(ctx);
        self.poll_bake(ctx);
        self.poll_materials(ctx);
        self.poll_models(ctx);
        self.check_missing_assets();
        self.poll_control();
        self.update_presence();
        if let Some(ask) = self.clip_ask.take() {
            ctx.send_viewport_cmd(ask);
        }
        self.sync_mesh_frame();
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.take_screenshot(&ctx);
        ctx.send_viewport_cmd(egui::ViewportCommand::Title(self.title()));
        self.uv_busy = self.uv_modal.is_some() || self.vertex.bevel.is_some() || self.grab.is_some();
        let views = || self.panes.iter().filter(|p| p.uv.is_none());
        if let Some(p) = views().find(|p| !p.camera.is_2d()).or_else(|| views().next()) {
            self.session.view_dir = if p.camera.is_2d() { -p.camera.view.axes().2 } else { p.camera.forward() };
        }
        self.handle_shortcuts(&ctx);
        self.track_last_box();
        self.fit_stretched();
        self.uv_hovered = None;
        let typing = self.typing(&ctx);
        if self.scene_pending() && !typing {
            self.rebuild_scene();
        }
        egui::Panel::top("menu").show(ui, |ui| {
            self.menu_bar(ui);
            ui.add_space(2.0);
            self.top_bar(ui);
            ui.add_space(2.0);
            self.update_bar(ui);
        });
        egui::Panel::bottom("status").show(ui, |ui| self.status_bar(ui));
        if self.show_bottom {
            egui::Panel::bottom("output").resizable(true).default_size(160.0).show(ui, |ui| self.bottom_panel(ui));
        }
        egui::Panel::left("left").resizable(true).default_size(260.0).show(ui, |ui| self.left_panel(ui));
        if !self.shader_editor.is_active() && !self.logic.active {
            egui::Panel::left("tools").resizable(false).exact_size(42.0).show(ui, |ui| egui::ScrollArea::vertical().show(ui, |ui| self.tool_palette(ui)));
        }
        egui::Panel::right("inspector").resizable(true).default_size(300.0).min_size(240.0).show(ui, |ui| self.inspector(ui));
        egui::CentralPanel::no_frame().show(ui, |ui| {
            self.central(ui);
            self.draw_keys(ui);
            self.status_toast(ui);
        });
        self.dialogs(&ctx);
        self.missing_assets_dialog(&ctx);
        self.new_asset_dialog(&ctx);
        self.extra_dialogs(&ctx);
        self.workshop_window(&ctx);
        if let Some(gpu) = &mut self.gpu
            && gpu.renderer.animating()
        {
            gpu.renderer.time = ctx.input(|i| i.time) as f32;
            ctx.request_repaint();
        }
        if let Some(gpu) = &mut self.gpu
            && gpu.renderer.animate_models(ctx.input(|i| i.time))
        {
            ctx.request_repaint();
        }
        if std::mem::take(&mut self.shader_editor.reload_assets) {
            self.run_action("file.reload_assets");
        }
        self.sdk_manager_window(&ctx);
        self.plugin_window(&ctx);
        self.bevel_window(&ctx);
        self.handle_drops(&ctx);
        self.material_gestures(&ctx);
        self.lock_mouse(&ctx);
        self.thumbs.poll(&ctx);
        self.uv_images.poll(&ctx);
        if self.frame_pending && self.panes.iter().all(|p| p.rect.is_positive()) {
            self.frame_pending = false;
            self.frame_all();
        }
        if self.scene_pending() {
            ctx.request_repaint();
        }
    }

    fn on_exit(&mut self) {
        if self.updates.relaunch {
            crate::updates::relaunch();
        }
        self.remove_autosaves();
        drop(self.dialogs.running.take());
        if let Some(d) = &self.data_dir {
            crate::dialogs::end_session(d);
        }
        if let Some(c) = &self.control {
            c.stop();
        }
        let grid = self.session.grid;
        self.prefs.update(|p| p.view.grid = grid);
        if let Err(e) = self.prefs.flush() {
            log::error!("saving settings: {e}");
        }
    }
}

/// The axis a TrenchBroom turn action (`tools.roll_cw` and friends) turns 90 degrees about.
/// A 2D view turns about its own axes; the 3D view keeps roll and pitch level, snapped to the
/// world axis nearest the camera's heading, and yaws about Z.
fn turn_axis(cam: &Camera, id: &str) -> Option<DVec3> {
    let (forward, right, up) = if cam.is_2d() {
        let (r, u, toward) = cam.view.axes();
        (-toward, r, u)
    } else {
        let (c, s) = (cam.yaw.to_radians().cos(), cam.yaw.to_radians().sin());
        let f = if c.abs() >= s.abs() { DVec3::X * c.signum() } else { DVec3::Y * s.signum() };
        (f, f.cross(DVec3::Z), DVec3::Z)
    };
    let (kind, dir) = id.strip_prefix("tools.")?.split_once('_')?;
    let axis = match kind {
        "roll" => -forward,
        "pitch" => right,
        "yaw" => up,
        _ => return None,
    };
    Some(if dir == "cw" { -axis } else { axis })
}

fn viewport_capabilities(flags: eframe::wgpu::DownlevelFlags) -> Result<(), String> {
    if !flags.contains(eframe::wgpu::DownlevelFlags::VIEW_FORMATS) {
        return Err("3D view disabled: this graphics backend lacks texture view formats. Select a Vulkan-capable graphics driver.".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_view_formats_disables_viewports_before_texture_creation() {
        assert!(viewport_capabilities(eframe::wgpu::DownlevelFlags::empty()).is_err());
        assert!(viewport_capabilities(eframe::wgpu::DownlevelFlags::VIEW_FORMATS).is_ok());
    }

    #[test]
    fn turns_follow_the_view() {
        let mut cam = Camera { yaw: 80.0, ..Camera::new(View::Perspective) };
        assert_eq!(turn_axis(&cam, "tools.yaw_cw"), Some(-DVec3::Z), "clockwise seen from above, as Rotate 90° Clockwise");
        assert_eq!(turn_axis(&cam, "tools.roll_cw"), Some(DVec3::Y), "a camera looking mostly along +Y rolls about it");
        assert_eq!(turn_axis(&cam, "tools.pitch_ccw"), Some(DVec3::X), "and pitches about its right, +X");
        cam.view = View::Top;
        assert_eq!(turn_axis(&cam, "tools.roll_ccw"), Some(DVec3::Z), "counter-clockwise on screen in the Top view");
        cam.view = View::Front;
        assert_eq!(turn_axis(&cam, "tools.yaw_ccw"), Some(DVec3::Z), "a 2D view yaws about its up axis");
        assert_eq!(turn_axis(&cam, "tools.flip_x"), None);
    }

    #[test]
    fn maps_sharing_a_name_get_their_own_autosaves() {
        let (a, b) = (Path::new("/maps/one/level.mcmap"), Path::new("/maps/two/level.mcmap"));
        assert_ne!(autosave_name(Some(a), 0, 1), autosave_name(Some(b), 0, 1), "saving one cannot delete the other's autosave");
        assert_ne!(autosave_name(Some(a), 0, 1), autosave_name(Some(a), 0, 2), "nor can another editor with the same map open");
        assert!(autosave_name(Some(a), 0, 1).starts_with("level-"));
        assert_ne!(autosave_name(None, 0, 1), autosave_name(None, 0, 2), "two editors with unsaved maps keep apart");
        assert_ne!(autosave_name(None, 0, 1), autosave_name(None, 1, 1), "and so do two unsaved maps in one editor");
        let name = autosave_name(Some(a), 0, 77);
        assert_eq!(crate::dialogs::autosave_owner(&name), Some("77"));
    }

    #[test]
    fn saves_keep_a_rolling_set_of_backups() {
        let dir = tempfile::tempdir().unwrap();
        let map = dir.path().join("level.mcmap");
        rotate_backups(&map, 2).unwrap();
        assert!(!dir.path().join("backups").exists(), "nothing to keep before the first save");
        for v in ["1", "2", "3"] {
            std::fs::write(&map, v).unwrap();
            rotate_backups(&map, 2).unwrap();
        }
        let read = |n: u32| std::fs::read_to_string(dir.path().join(format!("backups/level.{n}.mcmap"))).ok();
        assert_eq!((read(1).as_deref(), read(2).as_deref(), read(3)), (Some("3"), Some("2"), None));
        rotate_backups(&map, 2).unwrap();
        assert_eq!((read(1).as_deref(), read(2).as_deref()), (Some("3"), Some("2")), "saving it unchanged keeps the older backup");
        assert!(dir.path().join("backups/.gdignore").is_file());
        std::fs::write(&map, "4").unwrap();
        rotate_backups(&map, u32::MAX).unwrap();
        assert_eq!(read(3).as_deref(), Some("2"));
    }

    #[test]
    fn leak_trails_parse_and_are_found_after_a_compile() {
        let points = parse_pointfile("0 0 0\n16 -8.5 32\nnot a point\n1 2\n1e400 0 0\n");
        assert_eq!(points, vec![DVec3::ZERO, DVec3::new(16.0, -8.5, 32.0)]);
        let dir = tempfile::tempdir().unwrap();
        let map = dir.path().join("surf.v2.mcmap");
        let start = std::time::SystemTime::now() - std::time::Duration::from_secs(5);
        assert_eq!(find_pointfile(&map, start), None);
        std::fs::create_dir_all(dir.path().join("build")).unwrap();
        std::fs::write(dir.path().join("build/surf.v2.lin"), "0 0 0\n1 1 1\n").unwrap();
        assert_eq!(find_pointfile(&map, start), Some(dir.path().join("build/surf.v2.lin")));
        let later = std::time::SystemTime::now() + std::time::Duration::from_secs(60);
        assert_eq!(find_pointfile(&map, later), None, "a trail older than the compile is left alone");
    }
}
