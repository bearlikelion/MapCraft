use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    pub recent: Vec<String>,
    /// Folders the Maps panel lists besides the projects of maps opened lately.
    pub map_folders: Vec<String>,
    pub last_sdk: Option<String>,
    /// Extra folders searched for SDKs.
    pub sdk_dirs: Vec<String>,
    /// SDK registry URLs or paths the SDK Manager lists SDKs from.
    pub registries: Vec<String>,
    /// Look for MapCraft and SDK updates at launch.
    pub check_updates: bool,
    /// Show MapCraft as the game being played on Discord.
    pub discord: bool,
    /// Discord also shows the open map's file name.
    pub discord_map_name: bool,
    /// Per SDK id, the folders and programs the user picked for its `paths`.
    pub sdk_paths: BTreeMap<String, BTreeMap<String, String>>,
    /// Per SDK id, the user's own texture folders, searched after the SDK's.
    pub sdk_textures: BTreeMap<String, Vec<String>>,
    /// Per SDK id, the material folders the Materials panel leaves out, with all in them.
    pub hidden_textures: BTreeMap<String, BTreeSet<String>>,
    /// Per SDK id, the model folders the Models tab leaves out, with all in them.
    pub hidden_models: BTreeMap<String, BTreeSet<String>>,
    /// Per SDK id and material, the Lit maps and values picked over the ones found.
    pub material_lit: BTreeMap<String, BTreeMap<String, crate::project::LitMaps>>,
    /// SDKs whose compile tools the user allowed to run.
    pub approved_tools: BTreeSet<String>,
    pub view: ViewPrefs,
    pub keymap: crate::shortcuts::Preset,
    /// The user's own chords by action id, over the preset; empty unbinds.
    pub shortcuts: BTreeMap<String, String>,
    /// Inspector sections folded open or closed, by `{key}:{closed by default}`.
    pub inspector_folds: BTreeMap<String, bool>,
    /// Per `plugin/command`, the parameters a generator was last made or changed with; new ones start from them.
    pub generator_params: BTreeMap<String, serde_json::Value>,
    /// Per `plugin/command`, the user's own starting parameters, over the plugin's.
    pub generator_defaults: BTreeMap<String, serde_json::Value>,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            recent: Vec::new(),
            map_folders: Vec::new(),
            last_sdk: None,
            sdk_dirs: Vec::new(),
            registries: vec![mapcraft_sdk_manager::DEFAULT_REGISTRY.to_string()],
            check_updates: true,
            discord: true,
            discord_map_name: true,
            sdk_paths: BTreeMap::new(),
            sdk_textures: BTreeMap::new(),
            hidden_textures: BTreeMap::new(),
            hidden_models: BTreeMap::new(),
            material_lit: BTreeMap::new(),
            approved_tools: BTreeSet::new(),
            view: ViewPrefs::default(),
            keymap: crate::shortcuts::Preset::default(),
            shortcuts: BTreeMap::new(),
            inspector_folds: BTreeMap::new(),
            generator_params: BTreeMap::new(),
            generator_defaults: BTreeMap::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ViewPrefs {
    pub grid: f64,
    pub autosave_minutes: u32,
    /// Earlier versions of a map kept in a `backups` folder beside it each time it is saved.
    pub backups: u32,
    /// How many of the latest edits the History panel lists.
    pub history_steps: u32,
    pub fly_speed: f64,
    /// Draw each brush in its own color in the 2D views, as Hammer does.
    pub colorize: bool,
    /// The 2D views fill floors with a color by height; off, they draw a wireframe.
    pub heights_2d: bool,
    pub snap_grid: bool,
    /// How many degrees the Rotate tool turns in one step; 0 turns freely with the pointer.
    pub rotate_step: f64,
    /// Dragged points snap to nearby brush corners and entity origins.
    pub snap_vertices: bool,
    /// Dragging in the 3D view slides the selection over the faces under the pointer.
    pub snap_surfaces: bool,
    /// Snap to Surfaces also turns props, prefabs and brushes to stand square on the face.
    pub align_to_surface: bool,
    pub pivot: crate::grab::Pivot,
    /// Gizmos and axis locks run along the selected object's own axes.
    pub local_axes: bool,
    /// Pasting drops the clipboard's objects under the pointer instead of a grid step from the copy.
    pub paste_at_pointer: bool,
    /// Zooming one 2D view zooms them all.
    pub link_zoom: bool,
    /// Clicking a material in the browser applies it to the selected brushes or picked faces.
    pub apply_on_click: bool,
    /// In Groups mode a click selects the whole group or entity and a double click the part under the pointer.
    pub click_selects_group: bool,
    /// One view fills the window and Space shows the next one, as in TrenchBroom.
    pub single_view: bool,
    /// The 3D view beside one 2D view, and Space turns the 2D view to the next of Top, Front and Side, as in TrenchBroom.
    pub two_view: bool,
    /// A face drag sweeps the face out square to it instead of moving its plane.
    pub extrude_along_normal: bool,
    /// Tint faces by steepness: walkable, surfable, wall or ceiling.
    pub slope_colors: bool,
    /// Steepest a floor can be and still be stood on, in degrees; Source's is 45.573 (normal Z 0.7).
    pub slope_walkable: f64,
    /// Steepest a surfable ramp can be, in degrees; surf maps' main ramps stay under about 72.
    pub slope_surfable: f64,
    /// 3D views draw the sky; off, sky faces draw like other faces.
    pub sky: bool,
    /// 3D views draw nodraw faces; off, the hidden sides of imported maps stop walling off their insides.
    pub nodraw: bool,
    /// The Lit view keeps triggers and zones in view once its light is baked.
    pub triggers_in_lit: bool,
    /// 3D views draw the grid on the Z = 0 plane.
    pub grid_3d: bool,
    /// The corner of the views that shows each shortcut pressed; `None` hides them.
    pub show_keys: Option<crate::keys::Corner>,
    /// The 3D views show frames per second and how long their last frame took to draw.
    pub show_fps: bool,
    /// The Lit view re-bakes a draft of the lighting after each edit; off, a warning offers a bake instead.
    pub auto_bake: bool,
}

impl Default for ViewPrefs {
    fn default() -> Self {
        Self {
            grid: 16.0,
            autosave_minutes: 5,
            backups: 3,
            history_steps: 50,
            fly_speed: 512.0,
            colorize: true,
            heights_2d: true,
            snap_grid: true,
            rotate_step: 15.0,
            snap_vertices: true,
            snap_surfaces: false,
            align_to_surface: true,
            pivot: crate::grab::Pivot::Center,
            local_axes: false,
            paste_at_pointer: true,
            link_zoom: true,
            apply_on_click: true,
            click_selects_group: false,
            single_view: false,
            two_view: false,
            extrude_along_normal: false,
            slope_colors: false,
            slope_walkable: 45.573,
            slope_surfable: 72.0,
            sky: true,
            nodraw: true,
            triggers_in_lit: false,
            grid_3d: false,
            show_keys: None,
            show_fps: false,
            auto_bake: true,
        }
    }
}

impl craft_settings::Settings for Prefs {
    const APP_ID: &'static str = crate::APP_ID;
    const SCHEMA_VERSION: u32 = 1;
}

impl Prefs {
    pub fn push_recent(&mut self, path: &str) {
        self.recent.retain(|p| p != path);
        self.recent.insert(0, path.to_string());
        self.recent.truncate(10);
    }
}
