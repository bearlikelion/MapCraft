//! Quake support for MapCraft: imports and exports `.map` files, decodes the textures in WAD files and
//! Quake 3's pk3 files, and reads both games' models and compiled maps.

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

mod export;
mod image;
mod import;
mod map;
mod model;
mod pk3;
mod shader;
mod wad;

/// The longest side of a Quake 3 texture's preview in the material browser.
const PREVIEW: u32 = 64;

use mapcraft::plugin::host;
use mapcraft::plugin::types::{ExporterSpec, ImporterSpec};

wit_bindgen::generate!({ path: "../../wit", world: "plugin" });

struct Quake;

struct HostFiles;

impl wad::Files for HostFiles {
    fn read_range(&self, path: &str, offset: u64, length: u64) -> Option<Vec<u8>> {
        host::read_range(path, offset, length).ok()
    }

    fn list(&self, extensions: &[&str]) -> Vec<String> {
        host::list_files(&extensions.iter().map(|e| e.to_string()).collect::<Vec<_>>())
    }

    fn full_path(&self, path: &str) -> Option<String> {
        host::file_path(path)
    }
}

impl Guest for Quake {
    fn manifest() -> Manifest {
        Manifest {
            id: "quake".into(),
            name: "Quake".into(),
            version: env!("CARGO_PKG_VERSION").into(),
            commands: Vec::new(),
            materials: true,
            importers: vec![ImporterSpec { id: "map".into(), label: "Quake map".into(), extensions: vec!["map".into()], sdk: Some("quake".into()) }],
            exporters: vec![
                ExporterSpec { id: "map".into(), label: "Quake map (Valve220)".into(), extensions: vec!["map".into()] },
                ExporterSpec { id: "q3map".into(), label: "Quake 3 map (brush primitives)".into(), extensions: vec!["map".into()] },
            ],
            validates: false,
            models: vec!["mdl".into(), "bsp".into(), "md3".into()],
        }
    }

    fn run_command(id: String, _params: Vec<Param>, _context: Context) -> Result<Output, String> {
        Err(format!("unknown command {id}"))
    }

    fn import_file(importer: String, name: String, data: Vec<u8>, _context: Context) -> Result<Output, String> {
        if importer != "map" {
            return Err(format!("unknown importer {importer}"));
        }
        let import = import::import(&String::from_utf8_lossy(&data), &HostFiles).map_err(|e| format!("{name}: {e}"))?;
        for line in &import.log {
            host::log(&format!("{name}: {line}"));
        }
        Ok(import.output)
    }

    fn export_file(exporter: String, mut map: MapData, context: Context) -> Result<Vec<u8>, String> {
        let export = match exporter.as_str() {
            "map" => {
                if let Some(wad) = export::default_wad(&map, &HostFiles) {
                    host::log(&format!("{}.map: the world has no wad key, so it names the WADs holding the map's textures: {wad}", map.name));
                    map.world.push(("wad".into(), wad));
                }
                export::export(&map, &context.game, None)
            }
            "q3map" => {
                // q3map2 counts brush primitives in each texture's texels, so the export sizes them as it will.
                let textures = shader::Textures::open(&HostFiles);
                let mut known: std::collections::HashMap<String, (f64, f64)> = std::collections::HashMap::new();
                let mut sizes = |name: &str| {
                    *known.entry(name.to_string()).or_insert_with(|| {
                        textures.material(&HostFiles, name, Some(1)).map_or(map::DEFAULT_SIZE, |p| (f64::from(p.full.0), f64::from(p.full.1)))
                    })
                };
                export::export(&map, &context.game, Some(&mut sizes))
            }
            _ => return Err(format!("unknown exporter {exporter}")),
        }
        .map_err(|e| format!("{}.map: {e}", map.name))?;
        for line in &export.warnings {
            host::log(&format!("{}.map: {line}", map.name));
        }
        Ok(export.text.into_bytes())
    }

    fn list_materials() -> Result<Vec<MaterialInfo>, String> {
        let library = wad::Library::open(&HostFiles, "");
        let (pictures, failed) = library.pictures(&HostFiles, None);
        for line in library.problems.iter().chain(failed.iter().take(10)) {
            host::log(&format!("Quake textures: {line}"));
        }
        if library.palette.is_none() && !failed.is_empty() {
            host::log("Quake textures: the palette was not found; set the SDK's Quake folder (the one holding id1)");
        }
        let folders = library.folders();
        let mut materials: Vec<MaterialInfo> = pictures
            .into_iter()
            .map(|(name, p)| {
                let folder = folders.get(name.as_str()).map(|f| f.to_string());
                import::material(name, p, folder)
            })
            .collect();
        let textures = shader::Textures::open(&HostFiles);
        let known: std::collections::HashSet<String> = materials.iter().map(|m| m.name.clone()).collect();
        let mut failed = Vec::new();
        for name in textures.names().into_iter().filter(|n| !known.contains(n)) {
            match textures.material(&HostFiles, &name, Some(PREVIEW)) {
                Ok(p) => materials.push(import::material(name, p, None)),
                Err(e) => failed.push(e),
            }
        }
        for line in textures.game.problems.iter().chain(failed.iter().take(10)) {
            host::log(&format!("Quake 3 textures: {line}"));
        }
        Ok(materials)
    }
    fn load_materials(names: Vec<String>) -> Vec<Option<Image>> {
        let library = wad::Library::open(&HostFiles, "");
        let wanted = names.iter().map(|n| n.to_ascii_lowercase()).collect();
        let (mut pictures, failed) = library.pictures(&HostFiles, Some(&wanted));
        for line in failed.iter().take(10) {
            host::log(&format!("Quake textures: {line}"));
        }
        let mut textures = None;
        names
            .iter()
            .map(|n| {
                let n = n.to_ascii_lowercase();
                let p = match pictures.remove(&n) {
                    Some(p) => Some(p),
                    None => textures.get_or_insert_with(|| shader::Textures::open(&HostFiles)).material(&HostFiles, &n, None).ok(),
                };
                p.map(|p| Image { width: p.width, height: p.height, rgba: p.rgba })
            })
            .collect()
    }

    fn load_model(path: String) -> Result<Model, String> {
        use mapcraft::plugin::types::{ModelPart, Shading, Vec3};
        let m = model::load(&HostFiles, &path)?;
        let textures = m.textures.into_iter().map(|p| Image { width: p.width, height: p.height, rgba: p.rgba }).collect();
        let parts = m
            .parts
            .into_iter()
            .map(|p| ModelPart {
                texture: p.texture.map(|t| t as u32),
                positions: p.positions.into_iter().map(|[x, y, z]| Vec3 { x, y, z }).collect(),
                uvs: p.uvs.into_iter().map(|[u, v]| (u, v)).collect(),
                indices: p.indices,
                material: p.material,
                lightmap: p.lightmap.map(|l| l as u32),
                lightmap_uvs: p.lightmap_uvs.into_iter().map(|[u, v]| (u, v)).collect(),
                shading: Shading::Lit,
            })
            .collect();
        Ok(Model { parts, textures, hulls: None })
    }

    fn validate(_map: MapData) -> Vec<Issue> {
        Vec::new()
    }

    fn list_models() -> Vec<String> {
        pk3::Game::open(&HostFiles, &["md3"]).list("models/mapobjects/", &["md3"])
    }

    fn compile_issues(_map: MapData, _log: Vec<String>) -> Vec<Issue> {
        Vec::new()
    }
}

export!(Quake);
