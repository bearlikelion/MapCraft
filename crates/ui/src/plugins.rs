use std::collections::{BTreeMap, BTreeSet};

use egui::{Align, Layout};
use mapcraft_engine::PATH_PARAM;
use mapcraft_geom::{DMat3, DVec3};
use mapcraft_map::{Generator, Group, NodeId, NodeKind};
use mapcraft_plugin_host::{CommandSpec, Context, ParamKind, ParamSpec};
use serde_json::Value;

use crate::app::MapCraftApp;
use crate::chrome::icon_button;
use crate::inspect::{self, Action, Note, Prop, Section, Title};

/// Stands for the material being applied while a generator's output tells which faces it goes on.
const STAND_IN: &str = "mapcraft/applied";

const NO_PATH: &str = "Draw a path with the Path tool, or select one, first";

/// A plugin command waiting for its parameters before it runs.
pub(crate) struct PluginDialog {
    plugin: String,
    command: CommandSpec,
    params: Value,
}

/// A plugin generator picked as the block tool's shape: previewed under the pointer, placed with a click.
pub(crate) struct PluginShape {
    pub plugin: String,
    pub command: CommandSpec,
    pub params: Value,
    pub yaw: f64,
    /// Edges of the output for the parameters it was made from, around the generator's origin.
    ghost: Option<(Value, Vec<[DVec3; 2]>)>,
}

/// The setting a material goes to when it is applied to all of a generator: the first under Materials, else the first there is.
fn main_material(c: &CommandSpec) -> Option<&ParamSpec> {
    let materials = || c.params.iter().filter(|p| p.kind == ParamKind::Material);
    materials().find(|p| p.group.is_empty() || p.group == "Materials").or_else(|| materials().next())
}

/// Whether `c` builds along a path instead of where it is placed.
fn needs_path(c: &CommandSpec) -> bool {
    c.generator && c.params.iter().any(|p| p.id == PATH_PARAM)
}

impl MapCraftApp {
    fn plugin_context(&self) -> Context {
        Context {
            grid: self.session.grid,
            material: self.session.tex.material.clone(),
            scale: self.session.tex.scale,
            game: self.project.sdk.as_ref().map(|s| s.manifest.name.clone()).unwrap_or_default(),
        }
    }

    /// Runs a command of a loaded plugin, passing its log lines on to the Output panel.
    pub(crate) fn run_plugin(&mut self, plugin: &str, command: &str, params: &Value) -> Result<Vec<mapcraft_format::Fragment>, String> {
        let ctx = self.plugin_context();
        self.run_plugin_with(plugin, command, params, &ctx)
    }

    fn run_plugin_with(&mut self, plugin: &str, command: &str, params: &Value, ctx: &Context) -> Result<Vec<mapcraft_format::Fragment>, String> {
        let p = self.project.plugin(plugin).ok_or_else(|| format!("plugin `{plugin}` is not loaded; is it in this SDK's plugins folder?"))?;
        let result = p.run(command, params, ctx).map_err(|e| e.to_string());
        let log = p.take_log();
        self.output.extend(log);
        result
    }

    /// New output for generator group `id` with the parameters of `g`, in the texture it was placed with instead of the one picked now.
    pub(crate) fn rebuild(&mut self, id: NodeId, g: Generator) -> Result<(Generator, Vec<mapcraft_format::Fragment>), String> {
        let tex = self.session.placed_texture(id);
        let ctx = Context { material: tex.material.clone(), scale: tex.scale, ..self.plugin_context() };
        if g.texture.is_none()
            && let Some(NodeKind::Group(Group { generator: Some(old), .. })) = self.session.map.get(id).map(|n| n.kind.clone())
            && let Ok(frags) = self.run_plugin_with(&old.plugin, &old.command, &old.params, &ctx)
        {
            self.session.adopt_paint(id, frags);
        }
        let frags = self.run_plugin_with(&g.plugin, &g.command, &g.params, &ctx)?;
        Ok((Generator { texture: Some(tex), ..g }, frags))
    }

    /// Where new plugin output goes: the selection's center, else the last point under the cursor.
    fn placement_point(&self) -> DVec3 {
        let p = self.session.selection_center().or(self.cursor_world).unwrap_or_default();
        mapcraft_geom::snap(p, self.session.grid)
    }

    pub(crate) fn plugins_menu(&mut self, ui: &mut egui::Ui) {
        let commands = self.commands();
        ui.menu_button("Plugins", |ui| {
            if commands.is_empty() {
                ui.weak("This SDK's plugins have no commands");
            }
            let path = self.free_path();
            for (plugin, c) in commands {
                let label = c.menu.rsplit('/').next().filter(|s| !s.is_empty()).unwrap_or(&c.label).to_string();
                if needs_path(&c) {
                    let button = ui.add_enabled(path.is_some(), crate::icons::button(Some("road"), label));
                    if button.on_disabled_hover_text(NO_PATH).clicked() {
                        self.convert_path(&plugin, &c);
                    }
                    continue;
                }
                if ui.add(crate::icons::button(Some("jigsaw_piece"), format!("{label}…"))).clicked() {
                    let params = self.start_params(&plugin, &c);
                    self.plugin_dialog = Some(PluginDialog { plugin, command: c, params });
                }
            }
            ui.separator();
            for p in &self.project.plugins {
                ui.label(egui::RichText::new(format!("{} {}", p.manifest.name, p.manifest.version)).weak());
            }
        });
    }

    pub(crate) fn plugin_window(&mut self, ctx: &egui::Context) {
        let Some(mut d) = self.plugin_dialog.take() else { return };
        let mut open = true;
        let mut create = false;
        let material = self.session.tex.material.clone();
        let (project, thumbs) = (&self.project, &mut self.thumbs);
        let mut thumb = |name: &str| inspect::material_thumb(project, thumbs, ctx, name);
        egui::Window::new(&d.command.label).open(&mut open).resizable(false).collapsible(false).show(ctx, |ui| {
            ui.set_width(320.0);
            egui::ScrollArea::vertical().max_height(480.0).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = inspect::ROW_GAP;
                inspect::param_rows(ui, &mut self.prefs, ("dialog", &d.command.id), &d.command.params, &mut d.params, &material, false, &mut thumb);
            });
            if d.command.generator {
                ui.label(egui::RichText::new("Makes a group you can change later from the inspector.").weak().small());
            }
            create = ui.button("Create").clicked();
        });
        if create {
            let origin = self.placement_point();
            match self.run_plugin(&d.plugin, &d.command.id, &d.params) {
                Ok(frags) if d.command.generator => {
                    self.remember_params(&d.plugin, &d.command.id, &d.params);
                    let g = Generator {
                        plugin: d.plugin.clone(),
                        command: d.command.id.clone(),
                        params: d.params.clone(),
                        origin,
                        angles: DVec3::ZERO,
                        stretch: None,
                        texture: None,
                    };
                    if let Err(e) = self.session.create_generator(&d.command.label, g, frags) {
                        self.status = e.to_string();
                    }
                    open = false;
                }
                Ok(frags) => {
                    if let Err(e) = self.session.insert_output(&d.command.label, frags, origin) {
                        self.status = e.to_string();
                    }
                    open = false;
                }
                Err(e) => self.status = e,
            }
            self.mark_changed();
        }
        if open {
            self.plugin_dialog = Some(d);
        }
    }

    /// File > Import: one entry per importer of the loaded plugins, hidden when there are none.
    pub(crate) fn import_menu(&mut self, ui: &mut egui::Ui) {
        let importers: Vec<(String, mapcraft_plugin_host::ImporterSpec)> =
            self.project.plugins.iter().flat_map(|p| p.manifest.importers.iter().map(|i| (p.manifest.id.clone(), i.clone()))).collect();
        if importers.is_empty() {
            return;
        }
        ui.menu_button((crate::icons::slot(Some("file_arrow_down")), "Import"), |ui| {
            for (plugin, importer) in importers {
                if ui.add(crate::icons::button(Some("file_arrow_down"), format!("{}…", importer.label))).clicked() {
                    self.import_file(&plugin, &importer);
                }
            }
            if self.action_enabled("file.refresh_port") {
                ui.separator();
                self.action_item(ui, "file.refresh_port", "Refresh Port…");
            }
        });
    }

    /// File > Export: glTF, then one entry per exporter of the loaded plugins.
    pub(crate) fn export_menu(&mut self, ui: &mut egui::Ui) {
        let exporters: Vec<mapcraft_plugin_host::ImporterSpec> = self.project.plugins.iter().flat_map(|p| p.manifest.exporters.clone()).collect();
        ui.menu_button((crate::icons::slot(Some("file_arrow_up")), "Export"), |ui| {
            self.action_item(ui, "file.export_gltf", "glTF (.glb)…");
            self.action_item(ui, "tools.shader_editor", "Shader Editor…");
            self.action_item(ui, "file.export_asset_pack", "Custom assets (.mcpck)…");
            for exporter in exporters {
                if ui.add(crate::icons::button(Some("file_arrow_up"), format!("{}…", exporter.label))).clicked() {
                    self.export_dialog(&exporter);
                }
            }
        });
    }

    /// Asks where to export, starting beside the map with its name.
    fn export_path(&self, label: &str, extensions: &[String]) -> Option<std::path::PathBuf> {
        let stem = self.session.path.as_ref().and_then(|p| p.file_stem()).map_or("untitled".into(), |s| s.to_string_lossy().into_owned());
        let ext = extensions.first().cloned().unwrap_or_default();
        let mut dialog = rfd::FileDialog::new().add_filter(label, extensions).set_file_name(format!("{stem}.{ext}"));
        if let Some(dir) = self.session.path.as_ref().and_then(|p| p.parent()) {
            dialog = dialog.set_directory(dir);
        }
        dialog.save_file()
    }

    fn export_dialog(&mut self, exporter: &mapcraft_plugin_host::ImporterSpec) {
        let Some(path) = self.export_path(&exporter.label, &exporter.extensions) else { return };
        match self.export_to(&exporter.id, &path) {
            Ok(()) => self.status = format!("Exported {}", path.display()),
            Err(e) => self.status = e,
        }
    }

    /// File > Export > glTF: the visible brushes, with prefabs, mirrors and booleans resolved, as a `.glb`.
    pub(crate) fn export_gltf_dialog(&mut self) {
        let Some(path) = self.export_path("glTF binary", &["glb".to_string()]) else { return };
        let map = self.game_map();
        let renderer = self.gpu.as_ref().map(|g| &g.renderer);
        let project = &self.project;
        let size = |m: &str| renderer.and_then(|r| r.material_size(m));
        let bytes = mapcraft_render::export_glb(&map, &size, &|m| project.material_picture(m), project.models.units_per_meter);
        match bytes.and_then(|b| self.write_export(&path, &b)) {
            Ok(()) => self.status = format!("Exported {}", path.display()),
            Err(e) => self.status = e,
        }
    }

    /// Adds the meshes of the glTF file at `path` as brushes, in a group named after it, in one undo step.
    pub(crate) fn import_gltf(&mut self, path: &std::path::Path) {
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let folder = mapcraft_sdk::Vfs::new(path.parent().map(std::path::Path::to_path_buf).into_iter().collect());
        let Some(bytes) = crate::models::read_capped(&folder, &name) else {
            self.status = format!("cannot read {}, or it is bigger than {} MB", path.display(), mapcraft_render::MAX_MODEL_BYTES >> 20);
            return;
        };
        let read = |uri: &str| crate::models::read_capped(&folder, &crate::models::beside(&name, uri)?);
        let units = self.project.models.units_per_meter;
        let (project, gpu) = (&mut self.project, &mut self.gpu);
        let mut size = |m: &str| {
            let gpu = gpu.as_mut()?;
            project.upload_materials(&mut gpu.renderer, std::iter::once(m));
            gpu.renderer.material_size(m)
        };
        let imported = match mapcraft_render::import_gltf(&name, &bytes, &read, units, &mut size, &self.session.tex.material) {
            Ok(i) => i,
            Err(e) => {
                self.output.push(format!("Cannot import {name}: {e}"));
                self.show_bottom = true;
                self.status = e;
                return;
            }
        };
        if let Some(dir) = self.material_cache().filter(|_| !imported.pictures.is_empty()) {
            let pictures: Vec<mapcraft_plugin_host::ImportedMaterial> = imported
                .pictures
                .into_iter()
                .map(|(name, p)| mapcraft_plugin_host::ImportedMaterial { name, width: p.width, height: p.height, rgba: p.rgba, size: None })
                .collect();
            let saved = self.project.cache_materials(&dir, &pictures);
            if saved > 0 {
                self.output.push(format!("Kept {saved} material pictures from {name} in {}", dir.display()));
            }
        }
        if imported.split > 0 {
            self.output.push(format!("{} mesh objects in {name} are not convex and came in as one thin brush per face", imported.split));
        }
        match self.session.insert_output(&format!("Import {name}"), vec![imported.group], DVec3::ZERO) {
            Ok(_) => {
                self.status = format!("Imported {name}");
                self.mark_changed();
                self.frame_selection();
            }
            Err(e) => self.status = e.to_string(),
        }
    }

    /// The map, with prefabs, mirrors and booleans resolved, as the exporter `id` writes it; what the plugin says goes in `log`.
    pub(crate) fn export_bytes(&mut self, id: &str, log: &mut Vec<String>) -> Result<Vec<u8>, String> {
        let ctx = self.plugin_context();
        let name = self.session.path.as_ref().and_then(|p| p.file_stem()).map_or("untitled".into(), |s| s.to_string_lossy().into_owned());
        let map = self.game_map();
        let plugin = self
            .project
            .plugins
            .iter_mut()
            .find(|p| p.manifest.exporters.iter().any(|e| e.id == id))
            .ok_or_else(|| format!("no loaded plugin exports `{id}`"))?;
        let result = plugin.export(id, &map, &name, &ctx).map_err(|e| e.to_string());
        log.extend(plugin.take_log());
        result
    }

    /// Writes the map, with prefabs and mirrors resolved, through the exporter `id` into `path`.
    pub(crate) fn export_to(&mut self, id: &str, path: &std::path::Path) -> Result<(), String> {
        let mut log = Vec::new();
        let result = self.export_bytes(id, &mut log);
        self.output.extend(log);
        self.write_export(path, &result?)
    }

    /// Writes exported `bytes` into `path`, keeping the file it replaces as a `.bak` when it differs.
    pub(crate) fn write_export(&mut self, path: &std::path::Path, bytes: &[u8]) -> Result<(), String> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
        }
        // Exports can land on files made by other tools, such as a game's curated zone files.
        if let Ok(old) = std::fs::read(path)
            && old != bytes
        {
            let mut backup = path.as_os_str().to_owned();
            backup.push(".bak");
            std::fs::write(&backup, old).map_err(|e| format!("cannot keep a backup of {}: {e}", path.display()))?;
            self.output.push(format!("Kept the previous {} as {}", path.display(), std::path::Path::new(&backup).display()));
        }
        std::fs::write(path, bytes).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
        self.output.push(format!("Exported {}", path.display()));
        Ok(())
    }

    /// Picks a file for `importer` and puts what it reads in a new layer.
    fn import_file(&mut self, plugin: &str, importer: &mapcraft_plugin_host::ImporterSpec) {
        if let Some(path) = rfd::FileDialog::new().add_filter(&importer.label, &importer.extensions).pick_file() {
            self.import_path(plugin, importer, &path);
        }
    }

    /// The loaded plugin and importer that read files with `path`'s extension.
    pub(crate) fn importer_for(&self, path: &std::path::Path) -> Option<(String, mapcraft_plugin_host::ImporterSpec)> {
        let ext = path.extension()?.to_str()?;
        self.project.plugins.iter().find_map(|p| {
            let reads = |i: &&mapcraft_plugin_host::ImporterSpec| i.extensions.iter().any(|e| e.trim_start_matches('.').eq_ignore_ascii_case(ext));
            Some((p.manifest.id.clone(), p.manifest.importers.iter().find(reads)?.clone()))
        })
    }

    /// What `importer` reads from the file at `path`, with the file's name; `None` once the status says why not.
    fn read_import(
        &mut self,
        plugin: &str,
        importer: &mapcraft_plugin_host::ImporterSpec,
        path: &std::path::Path,
    ) -> Option<(String, mapcraft_plugin_host::Imported)> {
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let data = match std::fs::read(path) {
            Ok(d) => d,
            Err(e) => {
                self.status = format!("cannot read {}: {e}", path.display());
                return None;
            }
        };
        let ctx = self.plugin_context();
        let p = self.project.plugin(plugin)?;
        let result = p.import(&importer.id, &name, &data, &ctx).map_err(|e| e.to_string());
        self.output.extend(p.take_log());
        match result {
            Ok(imported) => Some((name, imported)),
            Err(e) => {
                self.output.push(format!("Cannot import {name}: {e}"));
                self.show_bottom = true;
                self.status = e;
                None
            }
        }
    }

    /// Whether the map's SDK converts what `importer` reads, which makes an import a port with an asset folder.
    pub(crate) fn ports(&self, importer: &mapcraft_plugin_host::ImporterSpec) -> bool {
        importer.sdk.as_deref().zip(self.project.sdk.as_ref()).is_some_and(|(from, sdk)| sdk.conversion_from(from).is_some())
    }

    /// Keeps a port's pictures, models, lightmaps and sky in its asset folder.
    fn keep_port(&mut self, plugin: &str, name: &str, assets: &std::path::Path, imported: &mut mapcraft_plugin_host::Imported) {
        let (pictures, models) = self.save_port_assets(plugin, assets, imported);
        self.output.push(format!("Kept {pictures} pictures and {models} models from {name} in {}", assets.display()));
        let (light, sky) = mapcraft_light::vrad::split_sky(&imported.lighting);
        for (file, bytes, what) in [(crate::bake::LIGHT_FILE, light, "lightmaps"), (mapcraft_format::pack::SKY_ENTRY, sky, "sky")] {
            let file = assets.join(file);
            if bytes.is_empty() {
                continue;
            }
            if let Err(e) = std::fs::create_dir_all(assets).and_then(|()| std::fs::write(&file, bytes)) {
                self.output.push(format!("Cannot keep {name}'s {what} in {}: {e}", file.display()));
            }
        }
    }

    /// File > Import > Refresh Port: asks for the file the map was ported from.
    pub(crate) fn refresh_port_dialog(&mut self) {
        let extensions: Vec<String> =
            self.project.plugins.iter().flat_map(|p| &p.manifest.importers).filter(|i| self.ports(i)).flat_map(|i| i.extensions.clone()).collect();
        let path = match self.new_assets.picks.pop() {
            Some(path) => Some(path),
            None => rfd::FileDialog::new().set_title("The file this map was ported from").add_filter("Ported maps", &extensions).pick_file(),
        };
        let Some(path) = path else { return };
        match self.importer_for(&path) {
            Some((plugin, importer)) => self.refresh_port(&plugin, &importer, &path),
            None => self.status = format!("No plugin reads {}", path.display()),
        }
    }

    /// Reads the file a port came from again: its pictures, models and lighting replace the asset folder's, and each prop takes the vertex light of the prop in its place.
    pub(crate) fn refresh_port(&mut self, plugin: &str, importer: &mapcraft_plugin_host::ImporterSpec, path: &std::path::Path) {
        use mapcraft_light::vrad::{Vrad, split_sky};
        let assets = path.with_extension("");
        if !self.ports(importer) || !crate::assets::folders(&self.session.view).contains(&assets) {
            self.status = format!("This map keeps no assets of {}, so there is nothing to refresh", path.display());
            return;
        }
        let vertex_light = |bytes: &[u8]| Vrad::read(bytes).map(|v| v.vertex_light).unwrap_or_default();
        let old = crate::bake::light_file(&assets).and_then(|f| std::fs::read(f).ok()).map(|b| vertex_light(&b)).unwrap_or_default();
        let Some((name, mut imported)) = self.read_import(plugin, importer, path) else { return };
        self.keep_port(plugin, &name, &assets, &mut imported);
        let new = vertex_light(split_sky(&imported.lighting).0);
        let key = self.project.models.key.clone();
        let mut fresh = FreshLight::new();
        for e in imported.nodes.iter_mut().flat_map(fragment_entities) {
            if let Some(place) = prop_place(e, &key) {
                fresh.entry(place).or_default().push_back(e.get(VERTEX_LIGHT).map(String::from));
            }
        }
        let mut relit = Vec::new();
        for (id, node) in self.session.map.nodes() {
            let NodeKind::Entity(e) = &node.kind else { continue };
            let Some(place) = prop_place(e, &key) else { continue };
            let had = e.get(VERTEX_LIGHT);
            let light = fresh_light(&place, had, &mut fresh, &old, &new);
            if light.as_deref() != had {
                let mut e = e.clone();
                match light {
                    Some(light) => e.set(VERTEX_LIGHT, light),
                    None => drop(e.remove(VERTEX_LIGHT)),
                }
                relit.push((id, e));
            }
        }
        let count = relit.len();
        let mut edit = self.session.map.edit();
        let set = relit.into_iter().try_for_each(|(id, e)| edit.set_kind(id, NodeKind::Entity(e)));
        let changes = edit.finish();
        if let Err(e) = set {
            self.status = e.to_string();
            return;
        }
        if count > 0 {
            self.session.apply(&format!("Refresh from {name}"), changes);
            self.mark_changed();
        }
        self.reload_assets();
        self.status = format!("Read {name}'s pictures, models and lighting again; {count} props took other vertex light");
    }

    /// Reads `path` with `importer` into a new layer.
    pub(crate) fn import_path(&mut self, plugin: &str, importer: &mapcraft_plugin_host::ImporterSpec, path: &std::path::Path) {
        let Some((name, mut imported)) = self.read_import(plugin, importer, path) else { return };
        let port = self.ports(importer);
        let assets = path.with_extension("");
        if port {
            self.keep_port(plugin, &name, &assets, &mut imported);
        } else if let Some(dir) = self.material_cache() {
            let saved = self.project.cache_materials(&dir, &imported.materials);
            if saved > 0 {
                self.output.push(format!("Kept {saved} material pictures from {name} in {}", dir.display()));
            }
        }
        let shaded = embed_shaders(&mut imported.nodes, port);
        if shaded > 0 {
            self.output.push(format!("{name}: {shaded} water brushes draw with SurfsUp's Source water shader"));
        }
        match self.session.import_layer(&name, imported.nodes) {
            Ok(layer) => {
                self.status = format!("Imported {name}");
                self.convert_import(importer, &name, layer);
                self.mark_changed();
                self.frame_all();
                if port && !crate::assets::folders(&self.session.view).contains(&assets) {
                    self.add_asset_folder(assets);
                }
                if port {
                    self.port_sky();
                }
                self.add_companion_folder(path);
                self.assets_checked = false;
            }
            Err(e) => self.status = e.to_string(),
        }
    }

    /// Saves a ported map's full-size pictures and `.glb` models into its asset folder `dir` and points props at them.
    fn save_port_assets(&mut self, plugin: &str, dir: &std::path::Path, imported: &mut mapcraft_plugin_host::Imported) -> (usize, usize) {
        let key = self.project.models.key.clone();
        let units = self.project.models.units_per_meter;
        let Some(p) = self.project.plugin(plugin) else { return (0, 0) };
        let mut pictures = 0;
        for chunk in imported.materials.chunks(PICTURES_AT_ONCE) {
            let names: Vec<String> = chunk.iter().map(|m| m.name.clone()).collect();
            let full = p.load_materials(&names).unwrap_or_default();
            for (i, m) in chunk.iter().enumerate() {
                let (width, height, rgba) = match full.get(i).cloned().flatten() {
                    Some(f) => (f.width, f.height, f.rgba),
                    None => (m.width, m.height, m.rgba.clone()),
                };
                let Some(file) = asset_file(dir, &m.name, "png") else { continue };
                let saved = file.parent().is_some_and(|d| std::fs::create_dir_all(d).is_ok())
                    && image::save_buffer(&file, &rgba, width, height, image::ColorType::Rgba8).is_ok();
                pictures += usize::from(saved);
            }
        }
        let mut glbs: std::collections::BTreeMap<String, Option<String>> = std::collections::BTreeMap::new();
        let mut models = 0;
        for e in imported.nodes.iter_mut().flat_map(fragment_entities) {
            let Some(mdl) = e.get(&key).map(|m| m.trim().replace('\\', "/").to_ascii_lowercase()).filter(|m| m.ends_with(".mdl")) else { continue };
            let glb = glbs.entry(mdl.clone()).or_insert_with(|| {
                let glb = format!("{}.glb", mdl.trim_end_matches(".mdl"));
                let bytes = p
                    .load_model(&mdl)
                    .map_err(|e| e.to_string())
                    .and_then(|m| crate::models::render_model(&mdl, m))
                    .and_then(|m| mapcraft_render::model_glb(&m, units));
                let file = asset_file(dir, glb.trim_end_matches(".glb"), "glb")?;
                let saved = bytes.ok().is_some_and(|b| file.parent().is_some_and(|d| std::fs::create_dir_all(d).is_ok()) && std::fs::write(&file, b).is_ok());
                models += usize::from(saved);
                saved.then_some(glb)
            });
            if let Some(glb) = glb {
                e.set(key.clone(), glb.clone());
            }
        }
        self.output.extend(p.take_log());
        (pictures, models)
    }

    /// Shows a ported map's Source sky, the six pictures `skyname` names, as the world's sky shader.
    fn port_sky(&mut self) {
        let Some(world) = self.session.map.get(mapcraft_map::ROOT) else { return };
        let (mapcraft_map::NodeKind::World(w), None) = (&world.kind, &world.shader) else { return };
        let Some(sky) = w.get("skyname").map(|n| n.trim().to_ascii_lowercase()).filter(|n| !n.is_empty()) else { return };
        let faces = SKY_FACES.map(|f| (f, format!("skybox/{sky}{f}")));
        if !faces.iter().all(|(_, m)| self.project.find_material(m).is_some()) {
            return;
        }
        let mut e = self.session.map.edit();
        let set = e
            .set_shader(mapcraft_map::ROOT, Some(SOURCE_SKY.into()))
            .and_then(|()| faces.iter().try_for_each(|(f, m)| e.set_shader_param(mapcraft_map::ROOT, f, Some(serde_json::Value::String(m.clone())))));
        let changes = e.finish();
        if set.is_ok() {
            self.session.apply(&format!("Sky {sky}"), changes);
        }
    }

    /// Converts a just imported layer when the map's SDK has rules for the SDK the importer's files use.
    fn convert_import(&mut self, importer: &mapcraft_plugin_host::ImporterSpec, name: &str, layer: mapcraft_map::NodeId) {
        let (Some(from), Some(sdk)) = (importer.sdk.as_deref(), self.project.sdk.as_ref()) else { return };
        let label = format!("Convert {name} to {}", sdk.manifest.name);
        match sdk.conversion_from(from) {
            Some(Ok(rules)) => match self.session.convert(&rules, &label, layer) {
                Ok(done) => {
                    self.status = format!(
                        "Imported {name} and converted it to {}: {} entities changed, {} merged into the world, {} removed; undo once to keep it as it came",
                        sdk.manifest.name, done.entities, done.to_world, done.dropped
                    );
                }
                Err(e) => self.output.push(format!("Imported {name} but could not convert it: {e}")),
            },
            Some(Err(e)) => self.output.push(format!("Imported {name} as it came: {}'s rules for {from} do not load: {e}", sdk.manifest.name)),
            None => {}
        }
    }

    /// Generator commands of the loaded plugins, offered as block tool shapes.
    pub(crate) fn generator_shapes(&self) -> Vec<(String, CommandSpec)> {
        self.commands().into_iter().filter(|(_, c)| c.generator && !needs_path(c)).collect()
    }

    /// Generators that build along the selected path, such as a surf ramp.
    pub(crate) fn path_generators(&self) -> Vec<(String, CommandSpec)> {
        self.commands().into_iter().filter(|(_, c)| needs_path(c)).collect()
    }

    /// The one selected path, unless a generator is already built along it.
    pub(crate) fn free_path(&self) -> Option<NodeId> {
        let map = &self.session.map;
        let [id] = self.session.selection.iter().copied().collect::<Vec<_>>()[..] else { return None };
        let n = map.get(id).filter(|n| matches!(n.kind, NodeKind::Path(_)))?;
        n.parent.is_none_or(|p| mapcraft_engine::generator_path(map, p) != Some(id)).then_some(id)
    }

    /// Builds `command` along the selected path with the settings last used for it, and shows them.
    pub(crate) fn convert_path(&mut self, plugin: &str, command: &CommandSpec) {
        let made = match self.free_path() {
            Some(path) => self.build_along_path(plugin, command, self.start_params(plugin, command), path),
            None => Err(NO_PATH.into()),
        };
        match made {
            Ok(()) => {
                self.run_action("tool.select");
                self.status = "Drag the path's points and it follows; its settings are in the inspector".into();
            }
            Err(e) => self.status = e,
        }
    }

    /// Builds `command` along path `id`, as a group the path keeps shaping.
    pub(crate) fn build_along_path(&mut self, plugin: &str, command: &CommandSpec, params: Value, id: NodeId) -> Result<(), String> {
        let Some(NodeKind::Path(path)) = self.session.map.get(id).map(|n| &n.kind) else { return Err(NO_PATH.into()) };
        let g = Generator {
            plugin: plugin.into(),
            command: command.id.clone(),
            params,
            origin: path.points.first().map(|p| p.pos).unwrap_or_default(),
            angles: DVec3::ZERO,
            stretch: None,
            texture: None,
        };
        let g = mapcraft_engine::along_path(g, path);
        let frags = self.run_plugin(&g.plugin, &g.command, &g.params)?;
        self.session.create_along_path(id, &command.label, g, frags).map_err(|e| e.to_string())?;
        self.mark_changed();
        Ok(())
    }

    /// Rebuilds the generator groups whose path the last edits changed, as part of those edits.
    pub(crate) fn follow_paths(&mut self) {
        if self.session.repathed.is_empty() {
            return;
        }
        let logged = self.output.len();
        for id in std::mem::take(&mut self.session.repathed) {
            let Some(g) = self.session.repath(id) else { continue };
            let made = self.rebuild(id, g).and_then(|(g, frags)| self.session.refit(id, g, frags).map_err(|e| e.to_string()));
            if let Err(e) = made {
                self.status = e;
            }
        }
        // Each step of a drag would repeat the plugin's warnings, so only the last step's are kept, for when it ends.
        if !matches!(self.drag, crate::viewport::Drag::None) {
            self.drag_log = self.output.split_off(logged.min(self.output.len()));
        }
    }

    /// Commands of the loaded plugins, starting from the user's own defaults where they set some.
    fn commands(&self) -> Vec<(String, CommandSpec)> {
        let own = &self.prefs.get().generator_defaults;
        let all = self.project.plugins.iter().flat_map(|p| p.manifest.commands.iter().map(|c| (p.manifest.id.clone(), c.clone())));
        all.map(|(plugin, c)| {
            let key = format!("{plugin}/{}", c.id);
            (plugin, with_defaults(c, own.get(&key)))
        })
        .collect()
    }

    /// Buttons that keep `params` as the user's own defaults for `command`, put those back, or forget them; true when `params` changed.
    fn default_actions(&mut self, ui: &mut egui::Ui, plugin: &str, command: &mut CommandSpec, params: &mut serde_json::Value) -> bool {
        let key = format!("{plugin}/{}", command.id);
        let differs = command.params.iter().any(|p| inspect::param_differs(p, params));
        let own = self.prefs.get().generator_defaults.contains_key(&key);
        let items = [
            Action {
                icon: "floppy_disk",
                label: "Set as default",
                tip: "Keep these settings as the defaults; placing and changing never overwrites them",
                enabled: differs,
            },
            Action { icon: "arrow_counterclockwise", label: "Use default", tip: "Put every setting back to its default", enabled: differs },
            Action { icon: "trash_can", label: "Forget default", tip: "Go back to the plugin's own defaults", enabled: own },
        ];
        let (ids, items): (Vec<usize>, Vec<Action>) = items.into_iter().enumerate().filter(|(_, a)| a.enabled).unzip();
        match inspect::actions(ui, &items).and_then(|i| ids.get(i)) {
            Some(0) => self.prefs.update(|p| {
                p.generator_defaults.insert(key, params.clone());
            }),
            Some(1) => {
                *params = command.defaults();
                return true;
            }
            Some(2) => self.prefs.update(|p| {
                p.generator_defaults.remove(&key);
            }),
            _ => return false,
        };
        let commands = self.commands();
        let fresh = |plugin: &str, id: &str| commands.iter().find(|(p, c)| p == plugin && c.id == id).map(|(_, c)| c.clone());
        if let Some(c) = fresh(plugin, &command.id) {
            *command = c;
        }
        if let Some(shape) = &mut self.plugin_shape
            && let Some(c) = fresh(&shape.plugin, &shape.command.id)
        {
            shape.command = c;
        }
        false
    }

    /// Picks a generator as the block shape, or a built-in shape with `None`, keeping each generator's parameters.
    pub(crate) fn pick_plugin_shape(&mut self, pick: Option<(String, CommandSpec)>) {
        if let Some(old) = self.plugin_shape.take() {
            self.remember_params(&old.plugin, &old.command.id, &old.params);
        }
        self.plugin_shape = pick.map(|(plugin, command)| {
            let params = self.start_params(&plugin, &command);
            PluginShape { plugin, command, params, yaw: 0.0, ghost: None }
        });
    }

    /// The parameters a new generator starts with: the ones last used, else the plugin's own.
    fn start_params(&self, plugin: &str, command: &CommandSpec) -> serde_json::Value {
        self.prefs.get().generator_params.get(&format!("{plugin}/{}", command.id)).cloned().unwrap_or_else(|| command.defaults())
    }

    /// The parameters a new `command` of `plugin` starts with, for tests.
    pub fn start_params_for_test(&self, plugin: &str, command: &str) -> Option<serde_json::Value> {
        let (_, spec) = self.generator_shapes().into_iter().find(|(p, c)| p == plugin && c.id == command)?;
        Some(self.start_params(plugin, &spec))
    }

    /// Makes `params` the ones the next new `command` starts with, here and after a restart.
    pub(crate) fn remember_params(&mut self, plugin: &str, command: &str, params: &serde_json::Value) {
        if let Some(shape) = self.plugin_shape.as_mut().filter(|s| s.plugin == plugin && s.command.id == command) {
            shape.params = params.clone();
        }
        let mut params = params.clone();
        if let Some(p) = params.as_object_mut() {
            p.remove(PATH_PARAM);
        }
        self.prefs.update(|p| {
            p.generator_params.insert(format!("{plugin}/{command}"), params);
        });
    }

    pub(crate) fn shape_header(&mut self, ui: &mut egui::Ui) {
        let Some(shape) = &self.plugin_shape else { return };
        let label = shape.command.label.clone();
        inspect::header(ui, ("magic_wand", crate::icons::GENERATOR), Title::Fixed(&label), "", &[], |ui| {
            inspect::weak(ui, "Click in a view to place it");
        });
    }

    /// The picked generator's placement and parameters while the block tool is placing it.
    pub(crate) fn shape_body(&mut self, ui: &mut egui::Ui) {
        let Some(mut shape) = self.plugin_shape.take() else { return };
        if self.section(ui, &Section { key: "shape.placement", title: "Placement", icon: Some(("location", crate::chrome::TEXT_WEAK)), ..Default::default() }) {
            inspect::row(ui, &Prop { label: "Facing", key: "yaw", tip: "Degrees the shape turns about Z", ..Default::default() }, |ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if icon_button(ui, "arrow_counterclockwise", "Turn 90°", 22.0, false).on_hover_text("Turn a quarter turn counter-clockwise").clicked() {
                        shape.yaw = (shape.yaw + 90.0) % 360.0;
                    }
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| inspect::num(ui, &mut shape.yaw, -360.0..=360.0, 15.0, "°", None)).inner
                })
                .inner
            });
        }
        if self.section(ui, &Section { key: "shape.params", title: "Parameters", icon: Some(("sliders", crate::chrome::TEXT_WEAK)), ..Default::default() }) {
            let material = self.session.tex.material.clone();
            let ctx = ui.ctx().clone();
            let (project, thumbs) = (&self.project, &mut self.thumbs);
            let mut thumb = |name: &str| inspect::material_thumb(project, thumbs, &ctx, name);
            inspect::param_rows(ui, &mut self.prefs, ("shape", &shape.command.id), &shape.command.params, &mut shape.params, &material, false, &mut thumb);
            self.default_actions(ui, &shape.plugin, &mut shape.command, &mut shape.params);
        }
        self.plugin_shape = Some(shape);
        self.refresh_ghost();
        if self.ghost_at.is_none() {
            self.ghost_at = Some((0, self.placement_point()));
        }
    }

    /// Runs the picked generator again when its parameters changed since the ghost was made.
    pub(crate) fn refresh_ghost(&mut self) {
        let Some(shape) = &self.plugin_shape else { return };
        if shape.ghost.as_ref().is_some_and(|(p, _)| *p == shape.params) {
            return;
        }
        let (plugin, command, params) = (shape.plugin.clone(), shape.command.id.clone(), shape.params.clone());
        let edges = match self.run_plugin(&plugin, &command, &params) {
            Ok(frags) => fragment_edges(&frags),
            Err(e) => {
                self.status = e;
                Vec::new()
            }
        };
        if let Some(shape) = &mut self.plugin_shape {
            shape.ghost = Some((params, edges));
        }
    }

    /// The ghost's edges placed at `at`, for the overlay.
    pub(crate) fn ghost_lines(&self, at: DVec3) -> Vec<[DVec3; 2]> {
        let Some(shape) = &self.plugin_shape else { return Vec::new() };
        let m = mapcraft_engine::generator_transform(&Self::shape_generator(shape, at));
        shape.ghost.iter().flat_map(|(_, e)| e).map(|[a, b]| [m.transform_point3(*a), m.transform_point3(*b)]).collect()
    }

    fn shape_generator(shape: &PluginShape, origin: DVec3) -> Generator {
        Generator {
            plugin: shape.plugin.clone(),
            command: shape.command.id.clone(),
            params: shape.params.clone(),
            origin,
            angles: DVec3::new(0.0, shape.yaw, 0.0),
            stretch: None,
            texture: None,
        }
    }

    /// Places the picked generator at `at` as a group that stays editable.
    pub(crate) fn place_plugin_shape(&mut self, at: DVec3) {
        let Some(shape) = &self.plugin_shape else { return };
        let (g, label) = (Self::shape_generator(shape, at), shape.command.label.clone());
        match self.run_plugin(&g.plugin, &g.command, &g.params) {
            Ok(frags) => {
                self.remember_params(&g.plugin, &g.command, &g.params);
                if let Err(e) = self.session.create_generator(&label, g, frags) {
                    self.status = e.to_string();
                }
            }
            Err(e) => self.status = e,
        }
        self.mark_changed();
    }

    /// Parameters of a generator group; editing one runs the plugin again.
    pub(crate) fn generator_section(&mut self, ui: &mut egui::Ui, id: NodeId, generator: Generator) {
        let spec = self.commands().into_iter().find(|(p, c)| *p == generator.plugin && c.id == generator.command).map(|(_, c)| c);
        let Some(mut spec) = spec else {
            let text = format!("Made by {} / {}, which this SDK does not load. Its brushes stay editable by hand.", generator.plugin, generator.command);
            inspect::note(ui, Note::Warn, &text);
            return;
        };
        let tip = format!("Made by {}; changing a value runs it again", generator.plugin);
        let section = Section { key: "generator", title: &spec.label, tip: &tip, icon: Some(("magic_wand", crate::icons::GENERATOR)), ..Default::default() };
        if !self.section(ui, &section) {
            return;
        }
        if generator.stretch.is_some() {
            inspect::note(ui, Note::Info, "Resized or tilted past what these settings describe; changing them keeps that.");
        }
        if mapcraft_engine::generator_path(&self.session.map, id).is_some() {
            inspect::note(ui, Note::Info, "Drag the path's points in any view to change its shape, or add points with the Path tool.");
        }
        spec.params.retain(|p| p.id != PATH_PARAM);
        let mut params = generator.params.clone();
        let material = self.session.tex.material.clone();
        let ctx = ui.ctx().clone();
        let (project, thumbs) = (&self.project, &mut self.thumbs);
        let mut thumb = |name: &str| inspect::material_thumb(project, thumbs, &ctx, name);
        let mut changed = inspect::param_rows(ui, &mut self.prefs, ("gen", id.0), &spec.params, &mut params, &material, true, &mut thumb);
        changed |= self.default_actions(ui, &generator.plugin, &mut spec, &mut params);
        if !changed {
            return;
        }
        self.edit_generator(id, Generator { params, ..generator });
    }

    /// Gives `material` to every selected brush, but in generators only to the part their main material setting is for:
    /// as that setting where the whole generator is selected, else on the selected brushes' faces.
    pub(crate) fn apply_to_brushes(&mut self, material: &str, label: &str) {
        const KEY: &str = "apply-material";
        let map = &self.session.map;
        let mut picks = BTreeSet::new();
        let mut generators: BTreeMap<NodeId, BTreeSet<NodeId>> = BTreeMap::new();
        for id in self.session.selected_brushes() {
            match mapcraft_engine::generator_group(map, id) {
                Some(group) => drop(generators.entry(group).or_default().insert(id)),
                None => picks.extend(map.get(id).and_then(|n| n.kind.brush()).into_iter().flat_map(|b| &b.faces).map(|f| (id, f.id))),
            }
        }
        let specs = self.commands();
        let mut told = None;
        for (group, brushes) in generators {
            let Some(NodeKind::Group(Group { generator: Some(g), .. })) = self.session.map.get(group).map(|n| n.kind.clone()) else { continue };
            let spec = specs.iter().find(|(p, c)| *p == g.plugin && c.id == g.command).map(|(_, c)| c);
            let Some((spec, main)) = spec.and_then(|c| Some((c, main_material(c)?))) else {
                picks.extend(self.session.faces_of_parts(&brushes, Vec::new(), ""));
                continue;
            };
            let with = |g: Generator, material: &str| {
                let mut params = g.params;
                if let Some(p) = params.as_object_mut() {
                    p.insert(main.id.clone(), material.into());
                }
                Generator { params, ..g }
            };
            let made = self.rebuild(group, with(g, STAND_IN)).and_then(|(g, frags)| {
                let whole = std::iter::once(group).chain(self.session.map.ancestors(group)).any(|id| self.session.selection.contains(&id));
                if !whole {
                    picks.extend(self.session.faces_of_parts(&brushes, frags, STAND_IN));
                    return Ok(());
                }
                let others = spec.params.iter().filter(|p| p.kind == ParamKind::Material).count() > 1;
                told = others.then(|| format!("{} of {} changed; its other parts keep theirs, see Materials in the inspector", main.label, spec.label));
                // An empty setting shows the material it was placed with.
                let shown = if material.is_empty() { g.texture.as_ref().map(|t| t.material.clone()).unwrap_or_default() } else { material.to_string() };
                self.session.fill_part(group, with(g, material), frags, (STAND_IN, &shown), label, KEY).map_err(|e| e.to_string())
            });
            if let Err(e) = made {
                self.status = e;
            }
        }
        if !picks.is_empty()
            && let Err(e) = self.session.edit_face_set(&picks, label, Some(KEY), |f| f.material = material.to_string())
        {
            self.status = e.to_string();
        }
        self.session.end_coalesce();
        if let Some(told) = told {
            self.status = told;
        }
        self.mark_changed();
    }

    /// `params` for the next one of `g`, without a main material that was there before this edit: a click on a material is for that one only.
    fn without_applied(&self, id: NodeId, g: &Generator) -> Value {
        let mut params = g.params.clone();
        let specs = self.commands();
        let Some(spec) = specs.iter().find(|(p, c)| *p == g.plugin && c.id == g.command).map(|(_, c)| c) else { return params };
        let (Some(main), Some(NodeKind::Group(Group { generator: Some(was), .. }))) = (main_material(spec), self.session.map.get(id).map(|n| &n.kind)) else {
            return params;
        };
        if params.get(&main.id) == was.params.get(&main.id)
            && let Some(p) = params.as_object_mut()
        {
            let last = self.start_params(&g.plugin, spec).get(&main.id).cloned();
            p.insert(main.id.clone(), last.unwrap_or_else(|| "".into()));
        }
        params
    }

    /// Builds generator group `id` again for the parameters of `g`; a run of these is one undo step.
    pub(crate) fn edit_generator(&mut self, id: NodeId, g: Generator) {
        let g = self.session.follow_path(id, g);
        let next = self.without_applied(id, &g);
        match self.rebuild(id, g) {
            Ok((g, frags)) => {
                self.remember_params(&g.plugin, &g.command, &next);
                if let Err(e) = self.session.regenerate(id, g, frags, Some(&format!("gen:{}", id.0))) {
                    self.status = e.to_string();
                }
            }
            Err(e) => self.status = e,
        }
        self.mark_changed();
    }

    /// Once a resize is let go, rebuilds the generator groups it stretched from settings their plugins fit to the new size.
    pub(crate) fn fit_stretched(&mut self) {
        if matches!(self.drag, crate::viewport::Drag::None) {
            self.output.append(&mut self.drag_log);
        }
        if self.session.stretched.is_empty() || !matches!(self.drag, crate::viewport::Drag::None) || self.grab.is_some() {
            return;
        }
        for id in std::mem::take(&mut self.session.stretched) {
            let Some(NodeKind::Group(Group { generator: Some(g), .. })) = self.session.map.get(id).map(|n| &n.kind) else { continue };
            let (Some(scale), Some(plugin)) = (g.stretch.as_deref().copied().and_then(axis_scale), self.project.plugin(&g.plugin)) else { continue };
            let g = g.clone();
            let fitted = plugin.scale_params(&g.command, &g.params, scale);
            self.output.extend(plugin.take_log());
            let params = match fitted {
                Ok(Some(params)) => params,
                Ok(None) => continue,
                Err(e) => {
                    self.status = e.to_string();
                    continue;
                }
            };
            let g = self.session.follow_path(id, Generator { params, stretch: None, ..g });
            let (plugin, command, fitted) = (g.plugin.clone(), g.command.clone(), self.without_applied(id, &g));
            let made = self.rebuild(id, g).and_then(|(g, frags)| self.session.refit(id, g, frags).map_err(|e| e.to_string()));
            match made {
                Ok(_) => self.remember_params(&plugin, &command, &fitted),
                Err(e) => self.status = e,
            }
        }
        self.mark_changed();
    }
}

/// `command` with each parameter starting from its value in `own`, where it has one.
fn with_defaults(mut command: CommandSpec, own: Option<&serde_json::Value>) -> CommandSpec {
    for p in &mut command.params {
        if let Some(v) = own.and_then(|o| o.get(&p.id)) {
            p.initial = v.clone();
        }
    }
    command
}

/// How far a stretch scales each of the output's own axes, when it does nothing else.
fn axis_scale(m: DMat3) -> Option<DVec3> {
    let d = DVec3::new(m.x_axis.x, m.y_axis.y, m.z_axis.z);
    DMat3::from_diagonal(d).abs_diff_eq(m, 1e-9 * d.abs().max_element().max(1.0)).then_some(d)
}

/// Every edge of the brushes in `frags`, for drawing them as wireframe.
fn fragment_edges(frags: &[mapcraft_format::Fragment]) -> Vec<[DVec3; 2]> {
    let mut out = Vec::new();
    let mut stack: Vec<&mapcraft_format::Fragment> = frags.iter().collect();
    while let Some(f) = stack.pop() {
        stack.extend(&f.children);
        let Some(solid) = f.kind.brush().and_then(|b| b.solid().ok()) else { continue };
        for w in solid.faces.iter().flatten() {
            out.extend(w.0.iter().zip(w.0.iter().cycle().skip(1)).map(|(a, b)| [*a, *b]));
        }
    }
    out
}

/// SurfsUp's Source water shader, with stand-ins under `MAPCRAFT_PREVIEW` for what the 3D views lack.
const SOURCE_WATER: &str = include_str!("source_water.gdshader");
/// The face attribute an importer names a brush's shader with; `shader.<uniform>` attributes hold its parameters as JSON.
const SHADER_ATTR: &str = "shader";
/// What the Source BSP importer names [`SOURCE_WATER`].
const SOURCE_WATER_NAME: &str = "source_water";

/// Takes the shader attributes an importer left on brush faces, and with `embed` gives each such brush the shader they name; returns how many it shaded.
fn embed_shaders(nodes: &mut [mapcraft_format::Fragment], embed: bool) -> usize {
    let mut shaded = 0;
    let mut stack: Vec<&mut mapcraft_format::Fragment> = nodes.iter_mut().collect();
    while let Some(mapcraft_format::Fragment { kind, children, shader, .. }) = stack.pop() {
        stack.extend(children.iter_mut());
        let NodeKind::Brush(brush) = kind else { continue };
        let mut water = None;
        for face in &mut brush.faces {
            let named = face.attrs.remove(SHADER_ATTR);
            let mut params = mapcraft_map::ShaderParams::new();
            face.attrs.retain(|key, value| {
                let Some(uniform) = key.strip_prefix(SHADER_ATTR).and_then(|k| k.strip_prefix('.')) else { return true };
                if let Some(v) = serde_json::from_str(value).ok().filter(|v| mapcraft_map::valid_shader_param(uniform, v)) {
                    params.insert(uniform.to_string(), v);
                }
                false
            });
            if named.as_deref() == Some(SOURCE_WATER_NAME) {
                water.get_or_insert(params);
            }
        }
        if let (true, Some(params)) = (embed && shader.is_none(), water) {
            *shader = Some((SOURCE_WATER.to_string(), params));
            shaded += 1;
        }
    }
    shaded
}

/// Source's sky face suffixes, each the uniform holding that face.
const SKY_FACES: [&str; 6] = ["rt", "bk", "lf", "ft", "up", "dn"];

/// A Source sky box as Source draws it, after `st_to_vec` and the sky texture order: map +X shows `rt`, -X `lf`, +Y `bk`, -Y `ft`.
const SOURCE_SKY: &str = "shader_type sky;

uniform sampler2D rt : source_color, repeat_disable, filter_linear;
uniform sampler2D bk : source_color, repeat_disable, filter_linear;
uniform sampler2D lf : source_color, repeat_disable, filter_linear;
uniform sampler2D ft : source_color, repeat_disable, filter_linear;
uniform sampler2D up : source_color, repeat_disable, filter_linear;
uniform sampler2D dn : source_color, repeat_disable, filter_linear;

vec2 face_uv(float s, float t) {
	return vec2(s + 1.0, 1.0 - t) * 0.5;
}

void sky() {
	vec3 d = vec3(EYEDIR.x, -EYEDIR.z, EYEDIR.y);
	vec3 a = abs(d);
	if (a.x >= a.y && a.x >= a.z) {
		COLOR = d.x > 0.0 ? textureLod(rt, face_uv(-d.y / a.x, d.z / a.x), 0.0).rgb : textureLod(lf, face_uv(d.y / a.x, d.z / a.x), 0.0).rgb;
	} else if (a.y >= a.z) {
		COLOR = d.y > 0.0 ? textureLod(bk, face_uv(d.x / a.y, d.z / a.y), 0.0).rgb : textureLod(ft, face_uv(-d.x / a.y, d.z / a.y), 0.0).rgb;
	} else {
		COLOR = d.z > 0.0 ? textureLod(up, face_uv(-d.y / a.z, -d.x / a.z), 0.0).rgb : textureLod(dn, face_uv(-d.y / a.z, d.x / a.z), 0.0).rgb;
	}
}
";

/// Pictures asked of a plugin in one call, so full-size ones do not pile up in its memory.
const PICTURES_AT_ONCE: usize = 8;

/// Where `name` goes under `dir` with `extension`; `None` for a name that would leave `dir`.
/// The key naming an entity's entry in the map's vertex light.
const VERTEX_LIGHT: &str = "vertex_light";

/// The `vertex_light` keys of a fresh read's props by where they stand, in the file's order.
type FreshLight = std::collections::HashMap<[String; 3], std::collections::VecDeque<Option<String>>>;

/// The `vertex_light` key a prop at `place` takes from a fresh read: the next fresh prop's there, or for a prop that moved, the entry of `new` holding the light its key `had` named in `old`.
fn fresh_light(place: &[String; 3], had: Option<&str>, fresh: &mut FreshLight, old: &[Vec<DVec3>], new: &[Vec<DVec3>]) -> Option<String> {
    match fresh.get_mut(place).and_then(|props| props.pop_front()) {
        Some(light) => light,
        None => had.and_then(|k| old.get(k.trim().parse::<usize>().ok()?)).and_then(|o| new.iter().position(|n| n == o)).map(|n| n.to_string()),
    }
}

/// Where a model stands, as its entity's keys spell it: what a refreshed port matches its props by.
fn prop_place(e: &mapcraft_map::Entity, model_key: &str) -> Option<[String; 3]> {
    let model = e.get(model_key)?.trim().replace('\\', "/").to_ascii_lowercase();
    Some([model, e.get("origin")?.trim().to_string(), e.get("angles").unwrap_or_default().trim().to_string()])
}

fn asset_file(dir: &std::path::Path, name: &str, extension: &str) -> Option<std::path::PathBuf> {
    let parts: Vec<&str> = name.split('/').filter(|c| !c.is_empty() && *c != ".").collect();
    if parts.is_empty() || parts.iter().any(|c| *c == ".." || c.contains(['\\', ':'])) {
        return None;
    }
    let mut file = parts.iter().fold(dir.to_path_buf(), |p, c| p.join(c));
    file.as_mut_os_string().push(format!(".{extension}"));
    Some(file)
}

/// The entities of a fragment in the order they come in, which a refreshed port matches props standing in one place by.
fn fragment_entities(f: &mut mapcraft_format::Fragment) -> Vec<&mut mapcraft_map::Entity> {
    let mut out = Vec::new();
    let mut stack = vec![f];
    while let Some(f) = stack.pop() {
        let mapcraft_format::Fragment { kind, children, .. } = f;
        if let mapcraft_map::NodeKind::Entity(e) = kind {
            out.push(e);
        }
        stack.extend(children.iter_mut().rev());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_source_sky_takes_one_picture_per_face() {
        let names: Vec<String> = mapcraft_render::uniforms(SOURCE_SKY).into_iter().filter(|u| u.ty == "sampler2D").map(|u| u.name).collect();
        assert_eq!(names, SKY_FACES.map(String::from));
    }

    #[test]
    fn a_ported_water_brush_embeds_the_source_water_shader() {
        use mapcraft_format::Fragment;
        let mut brush = mapcraft_map::Brush::cuboid(mapcraft_geom::Aabb::new(DVec3::ZERO, DVec3::splat(64.0)), &Default::default());
        let attrs = [
            ("shader", "source_water"),
            ("shader.normal_map", "\"dev/water_normal_frames\""),
            ("shader.frame_count", "29"),
            ("shader.scroll_rate", "[0.007, 0.007]"),
            ("shader.use_scroll", "true"),
            ("shader.fog_inv_range", "inf"),
            ("collision", "none"),
        ];
        brush.faces[0].attrs = attrs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        let fragment = |kind| Fragment::new(kind, Vec::new());
        let group = Fragment { children: vec![fragment(NodeKind::Brush(brush))], ..fragment(NodeKind::Group(Group::default())) };
        let left = |nodes: &[Fragment]| match &nodes[0].children[0].kind {
            NodeKind::Brush(b) => b.faces[0].attrs.keys().cloned().collect::<Vec<_>>(),
            _ => Vec::new(),
        };
        let mut plain = vec![group.clone()];
        assert_eq!((embed_shaders(&mut plain, false), &plain[0].children[0].shader, left(&plain)), (0, &None, vec!["collision".to_string()]));
        let mut port = vec![group];
        assert_eq!((embed_shaders(&mut port, true), left(&port)), (1, vec!["collision".to_string()]));
        let (source, params) = port[0].children[0].shader.clone().unwrap();
        assert_eq!(source, SOURCE_WATER);
        let wanted = json!({"normal_map": "dev/water_normal_frames", "frame_count": 29, "scroll_rate": [0.007, 0.007], "use_scroll": true});
        assert_eq!(json!(params), wanted, "a value that is not JSON is left at the shader's default");
        let uniforms: Vec<String> = mapcraft_render::uniforms(SOURCE_WATER).into_iter().map(|u| u.name).collect();
        for name in [
            "normal_map",
            "base_transform_u",
            "base_transform_v",
            "use_scroll",
            "scroll_rate",
            "scroll_scale",
            "frame_count",
            "frame_columns",
            "frame_rate",
            "use_multitexture",
            "scroll1",
            "scroll2",
            "refract_tint",
            "refract_amount",
            "reflect_tint",
            "reflect_amount",
            "reflect_scene",
            "envmap_panorama",
            "use_envmap",
            "envmap_srgb",
            "water_fog_color",
            "fog_inv_range",
            "above_water",
        ] {
            assert!(uniforms.iter().any(|u| u == name), "the importer sets {name}");
        }
        assert_eq!(mapcraft_render::shader_preview_error(SOURCE_WATER, &params), None, "the 3D views draw it");
    }

    #[test]
    fn a_refreshed_ports_props_take_the_fresh_reads_light() {
        let mut prop = mapcraft_map::Entity::new("prop_static");
        prop.set("model", " Models\\Ramp.glb");
        assert_eq!(prop_place(&prop, "model"), None, "a prop with no origin stands nowhere");
        prop.set("origin", "0 0 64");
        let ramp = prop_place(&prop, "model").unwrap();
        assert_eq!(ramp, ["models/ramp.glb".to_string(), "0 0 64".into(), String::new()]);
        let moved = ["models/ramp.glb".to_string(), "512 0 64".into(), String::new()];
        let sky = ["models/sky.glb".to_string(), "0 0 0".into(), String::new()];
        let mut fresh = FreshLight::from([(ramp.clone(), [Some("1".to_string()), Some("2".into())].into()), (sky.clone(), [None].into())]);
        let (dim, bright, lost) = (vec![DVec3::splat(0.25)], vec![DVec3::ONE], vec![DVec3::X]);
        let (old, new) = ([dim.clone(), lost], [bright, dim.clone(), dim]);
        let mut light = |place: &[String; 3], had: Option<&str>| fresh_light(place, had, &mut fresh, &old, &new);
        assert_eq!(light(&ramp, Some("0")), Some("1".into()), "the first prop in a place takes the first fresh prop's light");
        assert_eq!(light(&ramp, None), Some("2".into()), "and one that had none gains it");
        assert_eq!(light(&ramp, Some("0")), Some("1".into()), "a copy left in place keeps the light it had, where the fresh read has the same");
        assert_eq!(light(&sky, Some("0")), None, "a prop the fresh read leaves unlit loses its light");
        assert_eq!(light(&moved, Some("0")), Some("1".into()), "a moved prop keeps its light");
        assert_eq!(light(&moved, Some("1")), None, "unless the fresh read no longer has it");
        assert_eq!(light(&moved, Some("x")), None);

        let leaf = |kind| mapcraft_format::Fragment::new(kind, Vec::new());
        let named = |name: &str| leaf(NodeKind::Entity(mapcraft_map::Entity::new(name)));
        let mut tree = mapcraft_format::Fragment { children: vec![named("a"), named("b"), named("c")], ..leaf(NodeKind::Group(Group::default())) };
        let order: Vec<String> = fragment_entities(&mut tree).iter().map(|e| e.classname.clone()).collect();
        assert_eq!(order, ["a", "b", "c"], "props in one place are matched in the file's order");
    }

    #[test]
    fn port_assets_stay_inside_their_folder() {
        let dir = std::path::Path::new("/maps/surf_x");
        assert_eq!(asset_file(dir, "models/eich/squirrel", "glb"), Some(dir.join("models/eich/squirrel.glb")));
        assert_eq!(asset_file(dir, "sandcastle/wood.1", "png"), Some(dir.join("sandcastle/wood.1.png")));
        assert_eq!(asset_file(dir, "../etc/passwd", "png"), None);
        assert_eq!(asset_file(dir, "", "png"), None);
    }
    use mapcraft_plugin_host::{ParamKind, ParamSpec};
    use serde_json::json;

    #[test]
    fn own_defaults_replace_the_plugins() {
        let param = |id: &str, initial: f64| ParamSpec {
            id: id.into(),
            group: String::new(),
            label: String::new(),
            help: String::new(),
            kind: ParamKind::Number { min: 0.0, max: 4096.0, step: 1.0 },
            initial: json!(initial),
        };
        let spec = CommandSpec {
            id: "surf_ramp".into(),
            label: String::new(),
            menu: String::new(),
            params: vec![param("size", 1024.0), param("width", 384.0)],
            generator: true,
        };
        assert_eq!(with_defaults(spec.clone(), None), spec);
        let own = with_defaults(spec, Some(&json!({"size": 2048.0, "gone": 1})));
        assert_eq!(own.defaults(), json!({"size": 2048.0, "width": 384.0}), "a default the plugin dropped is ignored");
        assert!(inspect::param_differs(&own.params[0], &json!({"size": 1024})) && !inspect::param_differs(&own.params[0], &json!({"size": 2048})));
    }
}
