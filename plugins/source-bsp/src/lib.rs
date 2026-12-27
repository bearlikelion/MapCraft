//! Imports BSP maps, Source's (versions 19 to 21) and Quake's (29, BSP2 and 2PSB), as brushes, entities and their materials.

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

mod bsp;
mod byte_reader;
mod disp;
mod entity;
mod import;
mod key_values;
mod light;
mod material;
mod model;
mod overlay;
mod quake;
mod sky;
#[cfg(test)]
mod tests;
mod water;
mod world;

use std::borrow::Cow;
use std::cell::RefCell;

use mapcraft::plugin::host;
use mapcraft::plugin::types::{ImporterSpec, ModelPart, Shading, Vec3};

wit_bindgen::generate!({ path: "../../wit", world: "plugin" });

struct SourceBsp;

/// Largest picture side handed out, the most a SurfsUp map pack carries.
const FULL_PICTURE: usize = 4096;

thread_local! {
    /// The last imported map's embedded files, where its own pictures and models come from.
    static PAK: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

/// The last imported map's files, then the game's.
fn with_library<T>(f: impl FnOnce(&valve::Library) -> T) -> T {
    PAK.with_borrow(|pak| f(&valve::Library::new(pak, &HostFiles)))
}

struct HostFiles;

impl valve::Files for HostFiles {
    fn read(&self, path: &str) -> Option<Vec<u8>> {
        host::read_file(path).ok()
    }

    fn read_range(&self, path: &str, offset: u64, length: u64) -> Option<Vec<u8>> {
        host::read_range(path, offset, length).ok()
    }
}

impl Guest for SourceBsp {
    fn manifest() -> Manifest {
        Manifest {
            id: "source-bsp".into(),
            name: "Source BSP".into(),
            version: env!("CARGO_PKG_VERSION").into(),
            commands: Vec::new(),
            materials: true,
            importers: vec![ImporterSpec {
                id: "bsp".into(),
                label: "Source or Quake BSP".into(),
                extensions: vec!["bsp".into()],
                sdk: Some("cstrike".into()),
            }],
            exporters: Vec::new(),
            validates: false,
            models: vec!["mdl".into()],
        }
    }

    fn run_command(id: String, _params: Vec<Param>, _context: Context) -> Result<Output, String> {
        Err(format!("unknown command {id}"))
    }

    fn import_file(importer: String, name: String, mut data: Vec<u8>, _context: Context) -> Result<Output, String> {
        if importer != "bsp" {
            return Err(format!("unknown importer {importer}"));
        }
        if quake::bsp::is_quake(&data) {
            PAK.take();
            let map = quake::import(&data, &name, &HostFiles).map_err(|e| format!("{name}: {e}"))?;
            for line in &map.log {
                host::log(&format!("{name}: {line}"));
            }
            return Ok(map.output);
        }
        let mut map = import::import(&data, &HostFiles).map_err(|e| format!("{name}: {e}"))?;
        map.output.entities.push(import::world_entity(&map.world, &name));
        for warning in &map.warnings {
            host::log(&format!("{name}: {warning}"));
        }
        host::log(&format!(
            "{name}: {} world brushes ({} ramps), {} entities ({} brush entities, {} static props), {} decals; dropped {} brushes with no volume; {} displacements ({} skipped, {} moved along their faces)",
            map.world_brushes,
            map.ramps,
            map.entities,
            map.brush_entities,
            map.static_props,
            map.decals,
            map.dropped_brushes,
            map.displacements,
            map.skipped_displacements,
            map.sideways_displacements,
        ));
        let (embedded, game, missing) = map.textures;
        host::log(&format!("{name}: textures: {embedded} from the map, {game} from the game's files, {missing} missing"));
        if !map.game_files && missing > 0 {
            host::log(&format!("{name}: set the SDK's Counter-Strike: Source folder to load the game's own textures"));
        }
        let output = map.output;
        let pak = match map.pak {
            Cow::Owned(unpacked) => unpacked,
            Cow::Borrowed(pak) => {
                let at = data.subslice_range(pak).unwrap_or_default();
                // Cut in place: a copy of a big map's files does not fit in the plugin's memory beside the file.
                data.truncate(at.end);
                data.drain(..at.start);
                data.shrink_to_fit();
                data
            }
        };
        PAK.set(pak);
        Ok(output)
    }

    fn list_materials() -> Result<Vec<MaterialInfo>, String> {
        Ok(Vec::new())
    }

    fn export_file(exporter: String, _map: MapData, _context: Context) -> Result<Vec<u8>, String> {
        Err(format!("unknown exporter {exporter}"))
    }
    fn load_materials(names: Vec<String>) -> Vec<Option<Image>> {
        with_library(|library| {
            names
                .iter()
                .map(|name| {
                    let picture = library.picture(name, FULL_PICTURE).or_else(|| water::picture(library, name, FULL_PICTURE));
                    let picture = picture.map(|((width, height, rgba), ..)| Image { width, height, rgba });
                    library.forget_pictures();
                    picture
                })
                .collect()
        })
    }

    fn load_model(path: String) -> Result<Model, String> {
        let model = with_library(|library| valve::mdl::load(library, &path, FULL_PICTURE))?;
        let textures = model.pictures.into_iter().map(|(width, height, rgba)| Image { width, height, rgba }).collect();
        let parts = model
            .parts
            .into_iter()
            .map(|p| ModelPart {
                texture: p.picture.and_then(|i| u32::try_from(i).ok()),
                positions: p.mesh.positions.into_iter().map(|[x, y, z]| Vec3 { x, y, z }).collect(),
                uvs: p.mesh.uvs.into_iter().map(|[u, v]| (u, v)).collect(),
                indices: p.mesh.indices,
                material: Some(p.material),
                lightmap: None,
                lightmap_uvs: p.mesh.light.iter().map(|i| (*i as f32, 0.0)).collect(),
                shading: match p.shading {
                    valve::mdl::Shading::Lit => Shading::Lit,
                    valve::mdl::Shading::Unlit => Shading::Unlit,
                    valve::mdl::Shading::Glow => Shading::Glow,
                },
            })
            .collect();
        let hulls = model.hulls.into_iter().map(|h| h.into_iter().map(|[x, y, z]| Vec3 { x, y, z }).collect()).collect();
        Ok(Model { parts, textures, hulls: Some(hulls) })
    }

    fn validate(_map: MapData) -> Vec<Issue> {
        Vec::new()
    }

    fn list_models() -> Vec<String> {
        Vec::new()
    }

    fn compile_issues(_map: MapData, _log: Vec<String>) -> Vec<Issue> {
        Vec::new()
    }
}

export!(SourceBsp);
