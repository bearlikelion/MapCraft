use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use image::{Rgba, RgbaImage};
use mapcraft_fgd::GameData;
use mapcraft_geom::DVec3;
use mapcraft_plugin_host::{Channel, ChannelMap, Host, Pbr, Plugin};
use mapcraft_render::{EntityStyle, Renderer};
use mapcraft_sdk::{Sdk, Vfs};

/// A material in the browser: an image to show and texture with, or else a flat sRGB color.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Material {
    pub name: String,
    /// The Materials panel folder a plugin gives a name that carries none, such as a WAD's texture.
    pub folder: Option<String>,
    /// From the player's own asset folders rather than the SDK's, so the browser lists it under Custom.
    pub custom: bool,
    pub image: Option<PathBuf>,
    pub color: Option<[u8; 3]>,
    /// A picture a plugin decoded itself, such as a texture from a WAD.
    pub pixels: Option<std::sync::Arc<mapcraft_plugin_host::Picture>>,
    /// The texture's own size when the picture is a smaller preview.
    pub size: Option<[u32; 2]>,
    pub pbr: Option<Pbr>,
    pub descriptor: Option<mapcraft_format::pack_material::Material>,
    pub emission: Option<PathBuf>,
    /// How many times the game repeats the texture across its own size, as Godot's `uv1_scale`.
    pub uv_scale: Option<[f32; 2]>,
    pub pixelated: bool,
    pub blend: mapcraft_map::BlendRole,
}

/// How the Lit view shades a material with no maps: fully rough and not metallic.
pub fn plain_pbr() -> Pbr {
    Pbr { normal: None, normal_dx: false, roughness: None, roughness_value: 1.0, metallic: None, metallic_value: 0.0, ao: None }
}

/// Lit view maps and values the mapper picked for a material over the ones its SDK gives it.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct LitMaps {
    /// Asset folder paths of the maps; an empty one turns that map off, and none keeps the one found.
    pub normal: Option<String>,
    pub roughness: Option<String>,
    pub metallic: Option<String>,
    pub ao: Option<String>,
    pub roughness_value: Option<f32>,
    pub metallic_value: Option<f32>,
}

impl LitMaps {
    /// `pbr` with these choices made; a picked map is read as gray.
    pub fn apply(&self, pbr: Option<Pbr>) -> Option<Pbr> {
        if *self == Self::default() {
            return pbr;
        }
        let mut p = pbr.unwrap_or_else(plain_pbr);
        let pick = |path: &Option<String>| path.as_ref().map(|p| (!p.is_empty()).then(|| ChannelMap { path: p.clone(), channel: Channel::Gray }));
        if let Some(n) = &self.normal {
            p.normal_dx &= p.normal.as_ref() == Some(n);
            p.normal = (!n.is_empty()).then(|| n.clone());
        }
        if let Some(m) = pick(&self.roughness) {
            p.roughness = m;
        }
        if let Some(m) = pick(&self.metallic) {
            p.metallic_value = if m.is_some() && p.metallic.is_none() { 1.0 } else { p.metallic_value };
            p.metallic = m;
        }
        if let Some(m) = pick(&self.ao) {
            p.ao = m;
        }
        if let Some(v) = self.roughness_value {
            p.roughness_value = v.clamp(0.0, 1.0);
        }
        if let Some(v) = self.metallic_value {
            p.metallic_value = v.clamp(0.0, 1.0);
        }
        Some(p)
    }
}

impl Material {
    /// The folder the Materials panel shows it in: the plugin's, else the name up to its last `/`.
    pub fn folder(&self) -> Option<&str> {
        self.folder.as_deref().or_else(|| self.name.rsplit_once('/').map(|(f, _)| f))
    }

    /// Its folder in the Materials browser, under `Custom` when it is the player's own.
    pub fn browse_folder(&self) -> Option<String> {
        custom_folder(self.custom, self.folder().unwrap_or_default())
    }
}

/// `folder` as the browsers list it: custom assets go under a `Custom` folder of their own.
pub fn custom_folder(custom: bool, folder: &str) -> Option<String> {
    match (custom, folder.is_empty()) {
        (true, true) => Some(CUSTOM.into()),
        (true, false) => Some(format!("{CUSTOM}/{folder}")),
        (false, true) => None,
        (false, false) => Some(folder.into()),
    }
}

pub const CUSTOM: &str = "Custom";

/// Real texture sizes of cached imported pictures that were shrunk, by material name.
const SIZES: &str = "sizes.json";

fn read_sizes(dir: &Path) -> std::collections::BTreeMap<String, [u32; 2]> {
    std::fs::read(dir.join(SIZES)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

/// Characters some file systems refuse in names, written as `%XX` in the material cache.
const UNSAFE: &[char] = &['%', '*', '?', ':', '"', '<', '>', '|', '\\'];

fn escape_name(part: &str) -> String {
    part.chars().map(|c| if UNSAFE.contains(&c) || c.is_control() { format!("%{:02X}", c as u32) } else { c.to_string() }).collect()
}

fn unescape_name(part: &str) -> String {
    let mut out = String::new();
    let mut rest = part;
    while let Some(i) = rest.find('%') {
        out.push_str(&rest[..i]);
        let code = rest.get(i + 1..i + 3).and_then(|h| u32::from_str_radix(h, 16).ok()).and_then(char::from_u32);
        match code {
            Some(c) => {
                out.push(c);
                rest = &rest[i + 3..];
            }
            None => {
                out.push('%');
                rest = &rest[i + 1..];
            }
        }
    }
    out + rest
}

/// Size of the texture made for a color-only material.
const SWATCH: u32 = 64;

/// A flat color texture with darker edges, so faces show their texture grid.
fn swatch(c: [u8; 3]) -> Vec<u8> {
    let mut out = Vec::with_capacity((SWATCH * SWATCH * 4) as usize);
    for y in 0..SWATCH {
        for x in 0..SWATCH {
            let edge = x == 0 || y == 0;
            out.extend(c.map(|v| if edge { (u16::from(v) * 3 / 4) as u8 } else { v }));
            out.push(255);
        }
    }
    out
}

/// The SDK a map is edited with, and everything loaded from it.
#[derive(Default)]
pub struct Project {
    pub sdk: Option<Sdk>,
    pub vars: BTreeMap<String, String>,
    pub game: GameData,
    pub vfs: Vfs,
    /// Materials available in the SDK's texture folders, sorted by name.
    pub materials: Vec<Material>,
    pub plugins: Vec<Plugin>,
    pub problems: Vec<String>,
    /// Plugins that list materials, which `list_materials_later` reads.
    material_plugins: Vec<PathBuf>,
    /// Embedder ids and the plugin files that export them, for compile steps that run off this thread.
    embedders: Vec<(String, PathBuf)>,
    pub models: crate::models::Models,
    /// The mapper's Lit maps and values, by material name.
    pub lit: BTreeMap<String, LitMaps>,
    descriptors: BTreeMap<String, Material>,
    /// The shown bake's light for each vertex of the props whose `vertex_light` key names the entry.
    pub(crate) vertex_light: Vec<std::sync::Arc<Vec<[f32; 3]>>>,
}

/// Materials plugins listed on a worker thread, and what they logged.
#[derive(Default)]
pub struct Listed {
    pub materials: Vec<Material>,
    pub problems: Vec<String>,
}

impl Project {
    /// Loads the SDK and its plugins, plus every plugin in `user_plugins`.
    pub fn load(sdk: Option<Sdk>, vars: BTreeMap<String, String>, host: Option<&Host>, user_plugins: Option<&Path>) -> Self {
        let mut p = Self { sdk, vars, ..Self::default() };
        let Some(sdk) = &p.sdk else {
            if let Some(host) = host {
                p.load_plugins(host, user_plugins);
            }
            return p;
        };
        match sdk.game_data(&p.vars) {
            Ok(gd) => {
                p.problems.extend(gd.diagnostics.iter().map(|(f, d)| format!("{}:{d}", f.display())));
                p.game = gd;
            }
            Err(e) => p.problems.push(e.to_string()),
        }
        p.vfs = sdk.vfs(&p.vars);
        let own = |path: &Path| sdk.user_textures.iter().any(|u| path.starts_with(u));
        p.materials = p
            .vfs
            .list(&sdk.manifest.textures.extensions)
            .into_iter()
            .map(|(name, path)| Material { name, custom: own(&path), image: Some(path), ..Material::default() })
            .collect();
        p.models = crate::models::Models::new(sdk.model_vfs(&p.vars), &sdk.manifest, &p.game);
        p.models.custom_roots = sdk.user_textures.clone();
        p.load_descriptors();
        if let Some(host) = host {
            p.load_plugins(host, user_plugins);
        }
        p
    }

    fn merge_descriptors(&mut self) {
        let textures: std::collections::BTreeSet<&PathBuf> =
            self.descriptors.values().flat_map(|m| [m.image.as_ref(), m.emission.as_ref()]).flatten().collect();
        self.materials.retain(|m| !self.descriptors.contains_key(&m.name) && !m.image.as_ref().is_some_and(|i| textures.contains(i)));
        self.materials.extend(self.descriptors.values().cloned());
        self.materials.sort_by(|a, b| a.name.cmp(&b.name));
        self.discover_maps();
    }

    /// Gives listed pictures with no maps of their own the ones beside them, reading each folder once.
    fn discover_maps(&mut self) {
        let mut folders: BTreeMap<PathBuf, BTreeMap<String, PathBuf>> = BTreeMap::new();
        for m in self.materials.iter_mut().filter(|m| m.pbr.is_none() && m.descriptor.is_none()) {
            let Some(image) = m.image.as_deref() else { continue };
            let Some(folder) = image.parent() else { continue };
            let siblings = folders.entry(folder.to_path_buf()).or_insert_with(|| {
                let files = std::fs::read_dir(folder).into_iter().flatten().flatten().map(|e| e.path());
                files.filter_map(|p| Some((p.file_name()?.to_str()?.to_ascii_lowercase(), p.clone()))).collect()
            });
            m.pbr = Self::discovered_pbr(image, siblings);
        }
    }

    fn load_descriptors(&mut self) {
        use mapcraft_format::pack_material::{Material as Descriptor, TextureSlot};
        let roots = self.sdk.as_ref().map(|s| s.user_textures.clone()).unwrap_or_default();
        let custom = Vfs::new(roots);
        for (entry, path) in custom.list(&["json".into()]) {
            let Some(name) = entry.strip_prefix("materials/") else { continue };
            let loaded: Result<Material, String> = (|| {
                let bytes = bounded_bytes(&path, mapcraft_format::pack_material::MAX_DESCRIPTOR_SIZE as u64)?;
                let descriptor = Descriptor::read(&bytes)?;
                let mut images = BTreeMap::new();
                let mut pixels = 0_u64;
                let mut seen = std::collections::BTreeSet::new();
                for (slot, texture) in &descriptor.textures {
                    let file = custom.find(texture).ok_or_else(|| format!("missing texture {texture}"))?;
                    let image = bounded_picture(&file)?;
                    if seen.insert(texture.to_ascii_lowercase()) {
                        pixels = pixels.saturating_add(u64::from(image.width()) * u64::from(image.height()));
                    }
                    if pixels > mapcraft_format::pack::MAX_TOTAL_PIXELS {
                        return Err("material exceeds decoded pixel budget".into());
                    }
                    images.insert(*slot, file);
                }
                let channel = |slot| images.get(&slot).map(|p| ChannelMap { path: p.to_string_lossy().into_owned(), channel: Channel::Red });
                let pbr = Pbr {
                    normal: images.get(&TextureSlot::Normal).map(|p| p.to_string_lossy().into_owned()),
                    normal_dx: false,
                    roughness: channel(TextureSlot::Roughness),
                    roughness_value: descriptor.roughness,
                    metallic: channel(TextureSlot::Metallic),
                    metallic_value: descriptor.metallic,
                    ao: None,
                };
                Ok(Material {
                    name: name.into(),
                    image: images.get(&TextureSlot::Albedo).cloned(),
                    color: Some(descriptor_color(&descriptor)),
                    size: (!images.contains_key(&TextureSlot::Albedo)).then_some([SWATCH; 2]),
                    emission: images.get(&TextureSlot::Emission).cloned(),
                    descriptor: Some(descriptor),
                    custom: true,
                    pbr: Some(pbr),
                    ..Material::default()
                })
            })();
            match loaded {
                Ok(material) => {
                    self.descriptors.insert(name.into(), material);
                }
                Err(e) => {
                    self.problems.push(format!("{}: {e}", path.display()));
                    self.descriptors.insert(name.into(), Material { name: name.into(), color: Some([255, 0, 255]), ..Material::default() });
                }
            }
        }
        self.merge_descriptors();
    }

    /// The `materials/<name>.json` file behind a descriptor material, in the custom asset folders.
    pub fn descriptor_file(&self, name: &str) -> Option<PathBuf> {
        self.descriptors.get(name)?.descriptor.as_ref()?;
        Vfs::new(self.sdk.as_ref()?.user_textures.clone()).find(&format!("materials/{name}.json"))
    }

    /// Shows `values` on the loaded descriptor material `name`; its textures stay the ones it loaded with.
    pub fn set_descriptor_values(&mut self, name: &str, values: &mapcraft_format::pack_material::Material) {
        let apply = |m: &mut Material| {
            let Some(d) = &mut m.descriptor else { return };
            *d = mapcraft_format::pack_material::Material { textures: std::mem::take(&mut d.textures), ..values.clone() };
            m.color = Some(descriptor_color(values));
            if let Some(pbr) = &mut m.pbr {
                (pbr.roughness_value, pbr.metallic_value) = (values.roughness, values.metallic);
            }
        };
        self.descriptors.get_mut(name).into_iter().chain(self.materials.iter_mut().filter(|m| m.name == name)).for_each(apply);
    }

    /// Loads the SDK's plugins from its `plugins` folder, then the user's.
    fn load_plugins(&mut self, host: &Host, user_plugins: Option<&Path>) {
        let mut paths: Vec<PathBuf> =
            self.sdk.iter().flat_map(|sdk| sdk.manifest.plugins.iter().map(|id| sdk.dir.join("plugins").join(format!("{id}.wasm")))).collect();
        if let Some(dir) = user_plugins {
            let mut user: Vec<PathBuf> =
                std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "wasm")).collect();
            user.sort();
            paths.extend(user);
        }
        let readable = self.readable();
        for path in paths {
            match host.load_file(&path, readable.clone()) {
                Ok(plugin) if self.plugins.iter().any(|p| p.manifest.id == plugin.manifest.id) => {
                    self.problems.push(format!("{}: plugin `{}` is already loaded", path.display(), plugin.manifest.id));
                }
                Ok(plugin) => {
                    self.embedders.extend(plugin.manifest.embedders.iter().map(|e| (e.id.clone(), path.clone())));
                    if plugin.manifest.materials {
                        self.material_plugins.push(path);
                    }
                    self.plugins.push(plugin);
                }
                Err(e) => self.problems.push(format!("{}: {e}", path.display())),
            }
        }
    }

    /// The plugin file that embeds `id`, and what it may read.
    pub fn embedder(&self, id: &str) -> Option<(PathBuf, Vfs)> {
        self.embedders.iter().find(|(e, _)| e == id).map(|(_, path)| (path.clone(), self.readable()))
    }

    /// The picture files of the materials `map` uses that come from files rather than the game, which an embed step puts into the compiled map.
    pub fn embed_pictures(&self, map: &mapcraft_map::Map) -> Vec<(String, PathBuf)> {
        let used: std::collections::BTreeSet<&str> =
            map.nodes().filter_map(|(_, n)| n.kind.brush()).flat_map(|b| b.faces.iter().map(|f| f.material.as_str())).collect();
        used.into_iter()
            .filter(|n| !n.is_empty() && !mapcraft_map::is_tool_material(n))
            .filter_map(|n| Some((n.to_string(), self.find_material(n)?.image?)))
            .collect()
    }

    /// What plugins may read: the SDK's file roots, else its texture folders.
    fn readable(&self) -> Vfs {
        self.sdk.as_ref().map_or_else(|| self.vfs.clone(), |sdk| sdk.plugin_vfs(&self.vars))
    }

    /// Lists plugin materials on a worker thread with fresh plugin instances, since reading a game's
    /// packages can take seconds; `None` when no plugin lists materials.
    pub fn list_materials_later(&self, host: &Host) -> Option<std::sync::mpsc::Receiver<Listed>> {
        if self.material_plugins.is_empty() {
            return None;
        }
        let (host, paths, readable, vfs) = (host.clone(), self.material_plugins.clone(), self.readable(), self.vfs.clone());
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut out = Listed::default();
            for path in paths {
                let listed = host.load_file(&path, readable.clone()).and_then(|mut plugin| {
                    let list = plugin.materials();
                    out.problems.extend(plugin.take_log());
                    list
                });
                match listed {
                    Ok(list) => out.materials.extend(
                        list.into_iter()
                            .map(|m| Material {
                                image: m.image.and_then(|i| vfs.find(&i)),
                                name: m.name,
                                folder: m.folder,
                                custom: false,
                                color: m.color,
                                pixels: m.pixels,
                                size: m.size,
                                pbr: m.pbr,
                                uv_scale: m.uv_scale,
                                pixelated: m.pixelated,
                                blend: m.blend,
                                descriptor: None,
                                emission: None,
                            })
                            .filter(|m| m.image.is_some() || m.color.is_some() || m.pixels.is_some()),
                    ),
                    Err(e) => out.problems.push(format!("{}: {e}", path.display())),
                }
            }
            out.materials.sort_by(|a, b| a.name.cmp(&b.name));
            out.materials.dedup_by(|b, a| a.name == b.name);
            let _ = tx.send(out);
        });
        Some(rx)
    }

    /// Replaces the plain image listing with what plugins listed, when they listed anything.
    pub fn take_listed(&mut self, listed: Listed) -> Vec<String> {
        if !listed.materials.is_empty() {
            self.materials = listed.materials;
        }
        self.merge_descriptors();
        listed.problems
    }

    /// Adds the pictures imports saved in `dir` as materials, for names the SDK does not have.
    pub fn add_cached_materials(&mut self, dir: &Path) {
        let have: std::collections::BTreeSet<String> = self.materials.iter().map(|m| m.name.clone()).collect();
        let cached = Vfs::new(vec![dir.to_path_buf()]).list(&["png".to_string()]);
        let named = cached.into_iter().map(|(file, path)| (file.split('/').map(unescape_name).collect::<Vec<_>>().join("/"), path));
        let sizes = read_sizes(dir);
        self.materials.extend(named.filter(|(n, _)| !have.contains(n)).map(|(name, path)| {
            let size = sizes.get(&name).copied();
            Material { name, image: Some(path), size, ..Material::default() }
        }));
        self.materials.sort_by(|a, b| a.name.cmp(&b.name));
        self.discover_maps();
    }

    /// Saves imported pictures into `dir` as PNGs named after their materials, then lists them.
    pub fn cache_materials(&mut self, dir: &Path, materials: &[mapcraft_plugin_host::ImportedMaterial]) -> usize {
        let mut saved = 0;
        for m in materials {
            let parts: Vec<String> = m.name.split('/').filter(|c| !c.is_empty() && *c != "." && *c != "..").map(escape_name).collect();
            let Some((last, folders)) = parts.split_last() else { continue };
            let folder = folders.iter().fold(dir.to_path_buf(), |p, c| p.join(c));
            let path = folder.join(format!("{last}.png"));
            let ok = std::fs::create_dir_all(&folder).is_ok() && image::save_buffer(&path, &m.rgba, m.width, m.height, image::ColorType::Rgba8).is_ok();
            saved += usize::from(ok);
        }
        let mut sizes = read_sizes(dir);
        sizes.extend(materials.iter().filter_map(|m| Some((m.name.clone(), m.size.filter(|s| *s != [m.width, m.height])?))));
        if let Ok(json) = serde_json::to_vec(&sizes) {
            let _ = std::fs::write(dir.join(SIZES), json);
        }
        self.add_cached_materials(dir);
        saved
    }

    /// The loaded plugin with this id.
    pub fn plugin(&mut self, id: &str) -> Option<&mut Plugin> {
        self.plugins.iter_mut().find(|p| p.manifest.id == id)
    }

    pub fn id(&self) -> Option<&str> {
        self.sdk.as_ref().map(|s| s.manifest.id.as_str())
    }

    /// The SDK's textures draw without smoothing, as retro games draw them.
    pub fn pixelated(&self) -> bool {
        self.sdk.as_ref().is_some_and(|s| s.manifest.textures.pixelated)
    }

    /// Either of the face's materials draws without smoothing, so hex tiling falls back to Variation.
    pub fn pixel_face(&self, face: &mapcraft_map::Face) -> bool {
        self.pixelated() || [Some(face.material.as_str()), face.blend_layer()].into_iter().flatten().any(|n| self.material(n).is_some_and(|m| m.pixelated))
    }

    /// Paths the SDK asks for that the user has not set yet.
    pub fn missing_paths(&self) -> Vec<String> {
        let Some(sdk) = &self.sdk else { return Vec::new() };
        sdk.manifest.paths.keys().filter(|k| self.vars.get(*k).is_none_or(|v| v.is_empty())).cloned().collect()
    }

    /// Unset paths that materials or entity definitions come from, so editing needs them; the
    /// rest only matter when compiling.
    pub fn missing_for_editing(&self) -> Vec<String> {
        let Some(sdk) = &self.sdk else { return Vec::new() };
        let m = &sdk.manifest;
        let used: Vec<&String> = m.textures.roots.iter().chain(&m.models.roots).chain(&m.fgd).collect();
        self.missing_paths().into_iter().filter(|k| used.iter().any(|s| s.contains(&format!("${{{k}}}")))).collect()
    }

    pub fn material(&self, name: &str) -> Option<&Material> {
        self.materials.binary_search_by(|m| m.name.as_str().cmp(name)).ok().and_then(|i| self.materials.get(i))
    }

    /// The picture files behind `name`: its image, then its normal, roughness, metallic and emission maps.
    pub fn material_files(&self, name: &str) -> Vec<PathBuf> {
        let Some(m) = self.find_material(name) else { return Vec::new() };
        let pbr = m.pbr.unwrap_or_else(plain_pbr);
        let maps = [pbr.normal, pbr.roughness.map(|c| c.path), pbr.metallic.map(|c| c.path)];
        let found = maps.into_iter().flatten().filter_map(|p| if Path::new(&p).is_absolute() { Some(PathBuf::from(p)) } else { self.vfs.find(&p) });
        let mut files: Vec<PathBuf> = m.image.into_iter().chain(found).chain(m.emission).collect();
        files.dedup();
        files
    }

    /// The material named `name`, or else an image of that name, since faces may name the images
    /// materials use, which are not listed.
    pub fn find_material(&self, name: &str) -> Option<Material> {
        let mut m = match self.descriptors.get(name).or_else(|| self.material(name)) {
            Some(m) => m.clone(),
            None => {
                let path = self.vfs.find_material(name, &self.sdk.as_ref()?.manifest.textures.extensions)?;
                Material { name: name.to_string(), image: Some(path), ..Material::default() }
            }
        };
        if let Some(lit) = self.lit.get(name) {
            m.pbr = lit.apply(m.pbr.take());
        }
        Some(m)
    }

    /// The maps that sit in a picture's own folder under the names games give them, so a folder holding
    /// `wall_albedo.png`, `wall_normal.png` and `wall_orm.png` shades the way the game shades it:
    /// occlusion in the `orm` picture's red, roughness in its green and metallic in its blue.
    fn discovered_pbr(image: &Path, siblings: &BTreeMap<String, PathBuf>) -> Option<Pbr> {
        let stem = image.file_stem()?.to_str()?;
        let extension = image.extension()?.to_str()?;
        // `wall_albedo.png` is the map for a material named `wall`, so drop the word that says which map it is.
        let base = crate::new_asset::SLOT_WORDS
            .iter()
            .flat_map(|(_, words)| words.iter())
            .find_map(|w| {
                let n = stem.len().checked_sub(w.len() + 1).filter(|&n| n > 0)?;
                stem.get(n..).filter(|end| end.eq_ignore_ascii_case(&format!("_{w}"))).and_then(|_| stem.get(..n))
            })
            .unwrap_or(stem);
        let look = |words: &[&str]| -> Option<String> {
            words.iter().find_map(|w| {
                [extension, "png", "jpg", "jpeg"]
                    .into_iter()
                    .find_map(|ext| siblings.get(&format!("{base}_{w}.{ext}").to_ascii_lowercase()).map(|p| p.display().to_string()))
            })
        };
        let packed = look(&crate::new_asset::PACKED_WORDS);
        let mut pbr = plain_pbr();
        let mut found = false;
        for (slot, words) in crate::new_asset::SLOT_WORDS {
            let Some(path) = look(words) else { continue };
            match slot {
                mapcraft_format::pack_material::TextureSlot::Normal => (pbr.normal, found) = (Some(path), true),
                mapcraft_format::pack_material::TextureSlot::Roughness => (pbr.roughness, found) = (Some(ChannelMap { path, channel: Channel::Red }), true),
                mapcraft_format::pack_material::TextureSlot::Metallic => {
                    (pbr.metallic, pbr.metallic_value, found) = (Some(ChannelMap { path, channel: Channel::Red }), 1.0, true)
                }
                _ => {}
            }
        }
        if let Some(path) = packed {
            let map = |channel| Some(ChannelMap { path: path.clone(), channel });
            (pbr.ao, pbr.roughness, pbr.metallic) = (map(Channel::Red), map(Channel::Green), map(Channel::Blue));
            pbr.metallic_value = 1.0;
            found = true;
        }
        found.then_some(pbr)
    }

    /// The picture a material is drawn with, decoded.
    pub fn material_picture(&self, name: &str) -> Option<mapcraft_render::Picture> {
        let m = self.find_material(name)?;
        if let Some(p) = &m.pixels {
            return Some(mapcraft_render::Picture { width: p.width, height: p.height, rgba: p.rgba.clone() });
        }
        let mut image = match (&m.image, m.color) {
            (Some(path), _) if m.descriptor.is_some() => bounded_picture(path).ok()?,
            (Some(path), _) => open_picture(path).ok()?.to_rgba8(),
            (None, Some(c)) => RgbaImage::from_raw(SWATCH, SWATCH, swatch(c))?,
            (None, None) => return None,
        };
        if let Some(descriptor) = &m.descriptor {
            if m.image.is_none() {
                image = RgbaImage::from_pixel(1, 1, Rgba([255; 4]));
            }
            tint_picture(&mut image, descriptor.albedo);
        }
        Some(mapcraft_render::Picture { width: image.width(), height: image.height(), rgba: image.into_raw() })
    }

    /// Decodes and uploads every material in `names` the renderer does not have yet; returns how many failed.
    pub fn upload_materials<'a>(&mut self, renderer: &mut Renderer, names: impl Iterator<Item = &'a str>) -> usize {
        let wanted: Vec<&str> = names.filter(|n| !n.is_empty() && !renderer.has_material(n)).collect();
        self.fetch_full_size(&wanted);
        let skies = self.sdk.as_ref().map(|s| s.manifest.textures.sky.clone()).unwrap_or_default();
        let mut failed = 0;
        for name in wanted {
            let Some(m) = self.find_material(name) else { continue };
            let sky = skies.iter().any(|p| !p.is_empty() && name.len() >= p.len() && name.get(..p.len()).is_some_and(|h| h.eq_ignore_ascii_case(p)));
            if upload(renderer, name, &m, sky) {
                if let Some([w, h]) = m.size.or_else(|| renderer.material_size(name)) {
                    let [sx, sy] = m.uv_scale.unwrap_or([1.0, 1.0]);
                    let tiled = |side: u32, scale: f32| (f64::from(side) / f64::from(scale)).round().max(1.0) as u32;
                    renderer.set_material_size(name, [tiled(w, sx), tiled(h, sy)]);
                }
                if let Some(pbr) = &m.pbr {
                    let unit = Pbr { roughness_value: 1.0, metallic_value: 1.0, ..pbr.clone() };
                    let (normal, orm) = pack(if m.descriptor.is_some() { &unit } else { pbr }, &|path| self.picture(path));
                    if let Some(descriptor) = &m.descriptor {
                        let emission = match &m.emission {
                            Some(path) => match bounded_picture(path) {
                                Ok(image) => image,
                                Err(e) => {
                                    self.problems.push(e);
                                    failed += 1;
                                    continue;
                                }
                            },
                            None => RgbaImage::from_pixel(1, 1, Rgba([0, 0, 0, 255])),
                        };
                        renderer.set_material_surface(
                            name,
                            (normal.width(), normal.height(), normal.as_raw()),
                            (orm.width(), orm.height(), orm.as_raw()),
                            (emission.width(), emission.height(), emission.as_raw()),
                            surface_values(descriptor),
                        );
                    } else {
                        renderer.set_material_maps(name, (normal.width(), normal.height(), normal.as_raw()), (orm.width(), orm.height(), orm.as_raw()));
                    }
                }
            } else {
                failed += 1;
            }
        }
        failed
    }

    /// Swaps the shrunken previews plugins listed for `names` for their full-size pictures, once.
    fn fetch_full_size(&mut self, names: &[&str]) {
        let shrunk: Vec<String> = names
            .iter()
            .filter(|n| self.material(n).is_some_and(|m| matches!((&m.pixels, m.size), (Some(p), Some([w, h])) if [p.width, p.height] != [w, h])))
            .map(|n| n.to_string())
            .collect();
        if shrunk.is_empty() {
            return;
        }
        for plugin in self.plugins.iter_mut().filter(|p| p.manifest.materials) {
            let pictures = plugin.load_materials(&shrunk);
            self.problems.extend(plugin.take_log());
            let Ok(pictures) = pictures else { continue };
            for (name, picture) in shrunk.iter().zip(pictures) {
                if let (Some(p), Some(m)) = (picture, self.materials.iter_mut().find(|m| &m.name == name)) {
                    m.pixels = Some(std::sync::Arc::new(p));
                }
            }
        }
    }

    fn picture(&self, path: &str) -> Option<RgbaImage> {
        let file = if Path::new(path).is_absolute() { PathBuf::from(path) } else { self.vfs.find(path)? };
        bounded_picture(&file).map_err(|e| log::warn!("{e}")).ok()
    }
}

/// Normal and roughness maps are uploaded no bigger than this on a side, so memory stays bounded.
const MAP_SIDE: u32 = 1024;

fn fitted((w, h): (u32, u32)) -> (u32, u32) {
    let scale = f64::from(MAP_SIDE) / f64::from(w.max(h).max(1));
    if scale >= 1.0 { (w, h) } else { (((f64::from(w) * scale) as u32).max(1), ((f64::from(h) * scale) as u32).max(1)) }
}

fn resized(p: RgbaImage, (w, h): (u32, u32)) -> RgbaImage {
    if p.dimensions() == (w, h) { p } else { image::imageops::resize(&p, w, h, image::imageops::FilterType::Triangle) }
}

/// Scales a green-up normal map's tilt by `strength`, as Godot's normal scale does.
/// What the views draw a descriptor's numbers with; its normal strength, roughness and metallic are applied in the shader.
pub fn surface_values(d: &mapcraft_format::pack_material::Material) -> mapcraft_render::MaterialValues {
    let [r, g, b] = d.emission;
    mapcraft_render::MaterialValues {
        tint: d.albedo,
        emission: [r, g, b, d.emission_energy],
        normal_strength: d.normal_strength,
        roughness: d.roughness,
        metallic: d.metallic,
    }
}

/// A material's Lit maps: a normal map with green up, and occlusion, roughness and metallic in RGB with the values applied.
fn pack(pbr: &Pbr, load: &dyn Fn(&str) -> Option<RgbaImage>) -> (RgbaImage, RgbaImage) {
    let mut normal = pbr.normal.as_deref().and_then(load).map_or_else(
        || RgbaImage::from_pixel(1, 1, Rgba([128, 128, 255, 255])),
        |n| {
            let size = fitted(n.dimensions());
            resized(n, size)
        },
    );
    if pbr.normal_dx {
        normal.pixels_mut().for_each(|p| p[1] = 255 - p[1]);
    }
    let mut pictures: BTreeMap<&str, RgbaImage> = BTreeMap::new();
    for m in [&pbr.ao, &pbr.roughness, &pbr.metallic].into_iter().flatten() {
        if !pictures.contains_key(m.path.as_str())
            && let Some(p) = load(&m.path)
        {
            pictures.insert(&m.path, p);
        }
    }
    let size = pictures.values().map(|p| fitted(p.dimensions())).max_by_key(|(w, h)| u64::from(*w) * u64::from(*h)).unwrap_or((1, 1));
    let pictures: BTreeMap<&str, RgbaImage> = pictures.into_iter().map(|(k, p)| (k, resized(p, size))).collect();
    let pick = |m: &Option<ChannelMap>| m.as_ref().and_then(|m| Some((pictures.get(m.path.as_str())?, m.channel)));
    let (ao, rough, metal) = (pick(&pbr.ao), pick(&pbr.roughness), pick(&pbr.metallic));
    let value = |m: Option<(&RgbaImage, Channel)>, x, y| {
        m.and_then(|(p, c)| {
            let [r, g, b, a] = p.get_pixel_checked(x, y)?.0.map(f32::from);
            Some(
                match c {
                    Channel::Red => r,
                    Channel::Green => g,
                    Channel::Blue => b,
                    Channel::Alpha => a,
                    Channel::Gray => (r + g + b) / 3.0,
                } / 255.0,
            )
        })
        .unwrap_or(1.0)
    };
    let byte = |v: f32| (v * 255.0).round().clamp(0.0, 255.0) as u8;
    let orm = RgbaImage::from_fn(size.0, size.1, |x, y| {
        Rgba([byte(value(ao, x, y)), byte(value(rough, x, y) * pbr.roughness_value), byte(value(metal, x, y) * pbr.metallic_value), 255])
    });
    (normal, orm)
}

fn descriptor_color(d: &mapcraft_format::pack_material::Material) -> [u8; 3] {
    d.albedo[..3].try_into().map_or([255; 3], |rgb: [f32; 3]| rgb.map(linear_byte))
}

fn linear_byte(value: f32) -> u8 {
    let srgb = if value <= 0.0031308 { value * 12.92 } else { 1.055 * value.powf(1.0 / 2.4) - 0.055 };
    (srgb * 255.0).round().clamp(0.0, 255.0) as u8
}

pub(super) fn tint_picture(image: &mut RgbaImage, tint: [f32; 4]) {
    for pixel in image.pixels_mut() {
        for (id, (channel, factor)) in pixel.0.iter_mut().zip(tint).enumerate() {
            let value = f32::from(*channel) / 255.0;
            if id == 3 {
                *channel = (f32::from(*channel) * factor).round().clamp(0.0, 255.0) as u8;
            } else {
                let linear = if value <= 0.04045 { value / 12.92 } else { ((value + 0.055) / 1.055).powf(2.4) };
                *channel = linear_byte(linear * factor);
            }
        }
    }
}

const MAX_KTX2: u64 = 256 << 20;

fn bounded_bytes(path: &Path, limit: u64) -> Result<Vec<u8>, String> {
    use std::io::Read;
    let mut bytes = Vec::new();
    std::fs::File::open(path).and_then(|file| file.take(limit.saturating_add(1)).read_to_end(&mut bytes)).map_err(|e| format!("{}: {e}", path.display()))?;
    if bytes.len() as u64 > limit {
        return Err(format!("{} exceeds {limit} bytes", path.display()));
    }
    Ok(bytes)
}

pub(super) fn bounded_picture(path: &Path) -> Result<RgbaImage, String> {
    let bytes = bounded_bytes(path, mapcraft_format::pack::MAX_ENTRY_SIZE)?;
    mapcraft_format::pack::validate_picture(&bytes)?;
    image::load_from_memory(&bytes).map(|image| image.to_rgba8()).map_err(|e| format!("{}: {e}", path.display()))
}

/// Opens a picture file of any type materials come in.
pub(super) fn open_picture(path: &Path) -> Result<image::DynamicImage, String> {
    if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("ktx2")) {
        return bounded_bytes(path, MAX_KTX2).and_then(|bytes| crate::ktx2::decode(&bytes)).map(image::DynamicImage::ImageRgba8);
    }
    image::open(path).map_err(|e| e.to_string())
}

/// Uploads one material's picture, file or color swatch; a material with none of them counts as done.
fn upload(renderer: &mut Renderer, name: &str, m: &Material, sky: bool) -> bool {
    let mut put = |w: u32, h: u32, rgba: &[u8]| {
        if sky { renderer.upload_sky(name, w, h, rgba, m.pixelated) } else { renderer.upload_material_with(name, w, h, rgba, m.pixelated) }
    };
    if let Some(p) = &m.pixels {
        return put(p.width, p.height, &p.rgba);
    }
    let Some(path) = &m.image else {
        if m.descriptor.is_some() {
            return renderer.upload_material(name, 1, 1, &[255; 4]);
        }
        return m.color.is_none_or(|c| renderer.upload_material(name, SWATCH, SWATCH, &swatch(c)));
    };
    let decoded = if m.descriptor.is_some() { bounded_picture(path).map(image::DynamicImage::ImageRgba8) } else { open_picture(path) };
    match decoded {
        Ok(img) => {
            let rgba = img.to_rgba8();
            put(rgba.width(), rgba.height(), rgba.as_raw())
        }
        Err(e) => {
            log::warn!("{}: {e}", path.display());
            false
        }
    }
}

impl EntityStyle for Project {
    fn color(&self, classname: &str) -> Option<[u8; 3]> {
        self.game.class(classname)?.color()
    }

    fn trigger(&self, classname: &str) -> bool {
        self.sdk.as_ref().is_some_and(|s| mapcraft_engine::is_trigger(&s.manifest.triggers, classname))
    }

    fn size(&self, classname: &str) -> Option<(DVec3, DVec3)> {
        let (a, b) = self.game.class(classname)?.size()?;
        Some((DVec3::from_array(a), DVec3::from_array(b)))
    }

    fn model(&self, e: &mapcraft_map::Entity) -> Option<std::sync::Arc<mapcraft_render::Model>> {
        // ponytail: edits are applied on every call; cache by the prop's mesh keys if large edited props get slow.
        self.models.get(&self.model_path(e)?).map(|m| mapcraft_render::edited_model(&m, e))
    }

    fn vertex_light(&self, e: &mapcraft_map::Entity) -> Option<std::sync::Arc<Vec<[f32; 3]>>> {
        self.vertex_light.get(e.get("vertex_light")?.trim().parse::<usize>().ok()?).cloned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn custom_assets_list_under_custom() {
        let sdk = Material { name: "dev/grid".into(), ..Material::default() };
        let mine = Material { name: "rock".into(), custom: true, ..Material::default() };
        let nested = Material { name: "walls/brick".into(), custom: true, ..Material::default() };
        assert_eq!(
            (sdk.browse_folder(), mine.browse_folder(), nested.browse_folder()),
            (Some("dev".into()), Some("Custom".into()), Some("Custom/walls".into()))
        );
        assert_eq!(custom_folder(false, ""), None);
    }

    #[test]
    fn custom_descriptors_load_maps_and_survive_plugin_listing() {
        use mapcraft_format::pack_material::{Material as Descriptor, TextureSlot};
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("sdk.toml"), "id = \"test\"\nname = \"Test\"\nversion = \"1\"\n").unwrap();
        std::fs::create_dir_all(dir.path().join("materials")).unwrap();
        std::fs::create_dir_all(dir.path().join("textures")).unwrap();
        RgbaImage::from_pixel(4, 4, Rgba([128, 128, 255, 255])).save(dir.path().join("textures/normal.png")).unwrap();
        let mut descriptor = Descriptor { albedo: [0.2, 0.4, 0.6, 1.0], metallic: 0.8, ..Descriptor::default() };
        descriptor.textures.insert(TextureSlot::Normal, "textures/normal.png".into());
        std::fs::write(dir.path().join("materials/stone.json"), serde_json::to_vec(&descriptor).unwrap()).unwrap();
        let mut sdk = Sdk::load(dir.path()).unwrap();
        sdk.user_textures.push(dir.path().into());
        let mut project = Project::load(Some(sdk), BTreeMap::new(), None, None);
        let material = project.find_material("stone").unwrap();
        assert_eq!(material.descriptor.as_ref(), Some(&descriptor));
        assert_eq!(material.size, Some([64, 64]));
        assert_eq!(project.material_picture("stone").unwrap().rgba, vec![124, 170, 203, 255]);
        let pbr = material.pbr.unwrap();
        assert_eq!(pbr.metallic_value, 0.8);
        assert_eq!(project.picture(pbr.normal.as_deref().unwrap()).unwrap().dimensions(), (4, 4));
        project.take_listed(Listed { materials: vec![Material { name: "stone".into(), color: Some([0; 3]), ..Material::default() }], ..Listed::default() });
        assert_eq!(project.material("stone").unwrap().descriptor.as_ref(), Some(&descriptor));
        let picture = dir.path().join("textures/normal.png");
        project.descriptors.get_mut("stone").unwrap().image = Some(picture.clone());
        project.take_listed(Listed {
            materials: vec![Material { name: "textures/normal".into(), image: Some(picture), ..Material::default() }],
            ..Listed::default()
        });
        assert!(project.material("textures/normal").is_none(), "a descriptor's picture is not a material of its own");
        std::fs::remove_file(dir.path().join("textures/normal.png")).unwrap();
        project.descriptors.clear();
        project.load_descriptors();
        assert!(project.problems.iter().any(|p| p.contains("missing texture")));
        assert_eq!(project.find_material("stone").unwrap().color, Some([255, 0, 255]));
    }

    #[test]
    fn material_files_bring_the_maps_the_lit_view_found() {
        let dir = tempfile::tempdir().unwrap();
        let (image, normal) = (dir.path().join("brick.jpg"), dir.path().join("brick_normal.jpg"));
        let pbr = Pbr { normal: Some(normal.display().to_string()), ..plain_pbr() };
        let mut p = Project::default();
        p.materials.push(Material { name: "brick".into(), image: Some(image.clone()), pbr: Some(pbr), ..Material::default() });
        assert_eq!(p.material_files("brick"), vec![image, normal]);
    }

    #[test]
    fn shrunk_imports_keep_their_real_size() {
        let dir = tempfile::tempdir().unwrap();
        let picture = |name: &str, size| mapcraft_plugin_host::ImportedMaterial { name: name.into(), width: 2, height: 2, rgba: vec![255; 16], size };
        let mut p = Project::default();
        assert_eq!(p.cache_materials(dir.path(), &[picture("brick/wall", Some([512, 256])), picture("small", Some([2, 2]))]), 2);
        let mut again = Project::default();
        again.add_cached_materials(dir.path());
        let size = |name: &str| again.materials.iter().find(|m| m.name == name).map(|m| m.size);
        assert_eq!((size("brick/wall"), size("small")), (Some(Some([512, 256])), Some(None)));
    }

    #[test]
    fn lit_choices_replace_what_was_found() {
        let found = Pbr { normal: Some("a_n.png".into()), normal_dx: true, ..plain_pbr() };
        assert_eq!(LitMaps::default().apply(None), None, "no choices leave a plain material plain");
        let off = LitMaps { normal: Some(String::new()), roughness: Some("a_r.png".into()), metallic_value: Some(2.0), ..LitMaps::default() };
        let p = off.apply(Some(found.clone())).unwrap();
        assert_eq!((p.normal, p.normal_dx), (None, false));
        assert_eq!(p.roughness, Some(ChannelMap { path: "a_r.png".into(), channel: Channel::Gray }));
        assert_eq!(p.metallic_value, 1.0, "values are clamped");
        let same = LitMaps { normal: Some("a_n.png".into()), ..LitMaps::default() };
        assert!(same.apply(Some(found)).unwrap().normal_dx, "picking the found map keeps its DirectX green");
    }

    #[test]
    fn packs_maps_and_flips_directx_green() {
        let pictures: BTreeMap<&str, RgbaImage> = BTreeMap::from([
            ("n", RgbaImage::from_pixel(4, 4, Rgba([10, 20, 250, 255]))),
            ("r", RgbaImage::from_pixel(4096, 2048, Rgba([200, 100, 0, 255]))),
            ("ao", RgbaImage::from_pixel(2, 2, Rgba([0, 0, 0, 128]))),
        ]);
        let load = |p: &str| pictures.get(p).cloned();
        let map = |path: &str, channel| Some(ChannelMap { path: path.into(), channel });
        let pbr = Pbr {
            normal: Some("n".into()),
            normal_dx: true,
            roughness: map("r", Channel::Green),
            roughness_value: 0.5,
            metallic: map("gone", Channel::Red),
            metallic_value: 0.2,
            ao: map("ao", Channel::Alpha),
        };
        let (normal, orm) = pack(&pbr, &load);
        assert_eq!(normal.get_pixel(0, 0).0, [10, 235, 250, 255], "DirectX green is flipped");
        assert_eq!(orm.dimensions(), (MAP_SIDE, MAP_SIDE / 2), "maps share the largest one's size, capped");
        assert_eq!(orm.get_pixel(7, 7).0, [128, 50, 51, 255], "an unreadable map leaves its value alone");

        let plain = plain_pbr();
        let (normal, orm) = pack(&plain, &load);
        assert_eq!((normal.get_pixel(0, 0).0, orm.get_pixel(0, 0).0, orm.dimensions()), ([128, 128, 255, 255], [255, 255, 0, 255], (1, 1)));
    }

    #[test]
    fn discovered_maps_come_from_the_pictures_own_folder() {
        let siblings = |names: &[&str]| names.iter().map(|n| (n.to_ascii_lowercase(), PathBuf::from(format!("/mine/{n}")))).collect();
        let pbr = Project::discovered_pbr(Path::new("/mine/wall_albedo.png"), &siblings(&["wall_albedo.png", "WALL_Normal.PNG"])).unwrap();
        assert_eq!((pbr.normal.as_deref(), pbr.roughness), (Some("/mine/WALL_Normal.PNG"), None));
        assert!(Project::discovered_pbr(Path::new("/mine/wall_albedo.png"), &siblings(&["wall_albedo.png"])).is_none());
        assert!(Project::discovered_pbr(Path::new("/mine/été_normal.png"), &BTreeMap::new()).is_none());
    }
}
