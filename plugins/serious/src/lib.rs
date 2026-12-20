//! Imports Serious Sam HD worlds and shows the game's models and textures, read from its `.gro` archives.

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

mod gro;
mod merge;
mod mesh;
mod meta;
mod names;
mod read;
#[cfg(test)]
mod tests;
mod tex;
mod world;

use mapcraft::plugin::host;
use mapcraft::plugin::types::{CommandSpec, ImporterSpec, ModelPart, ParamKind, ParamSpec, Shading, Value, Vec3};

wit_bindgen::generate!({ path: "../../wit", world: "plugin" });

/// Pixels across the pictures models and full-size materials are shown with.
const MODEL_SIDE: u32 = 512;
const FULL_SIDE: u32 = 2048;
const LIST_SIDE: u32 = 64;

/// The worlds Serious Sam HD: The First Encounter ships, under `Content/SeriousSamHD/Levels/`.
const LEVELS: &[&str] = &[
    "00_Egypt/0_01_Hatshepsut.wld",
    "00_Egypt/0_02_SandCanyon.wld",
    "00_Egypt/0_03_TombOfRamses.wld",
    "00_Egypt/0_04_ValleyOfTheKings.wld",
    "00_Egypt/0_05_MoonMountains.wld",
    "00_Egypt/0_06_Oasis.wld",
    "00_Egypt/0_07_Dunes.wld",
    "00_Egypt/0_08_Suburbs.wld",
    "00_Egypt/0_09_Sewers.wld",
    "00_Egypt/0_10_Metropolis.wld",
    "00_Egypt/0_11_AlleyOfSphinxes.wld",
    "00_Egypt/0_12_Karnak.wld",
    "00_Egypt/0_13_Luxor.wld",
    "00_Egypt/0_14_SacredYards.wld",
    "00_Egypt/0_15_TheGreatPyramid.wld",
    "Z0_DemoKarnak/KarnakDemo.wld",
    "Z5_Other/DesertTemple.wld",
    "Z5_Other/Flood.wld",
    "Z5_Other/Gvide.wld",
    "Z5_Other/HoodlumsBackyard.wld",
    "Z5_Other/Horus_Web.wld",
    "Z5_Other/LittleTrouble.wld",
    "Z5_Other/SimplyOne.wld",
    "Menu/MenuLevel.wld",
];

struct Serious;

struct HostFiles;

impl gro::Files for HostFiles {
    fn read_range(&self, path: &str, offset: u64, length: u64) -> Option<Vec<u8>> {
        host::read_range(path, offset, length).ok()
    }

    fn list(&self, extensions: &[&str]) -> Vec<String> {
        host::list_files(&extensions.iter().map(|e| e.to_string()).collect::<Vec<_>>())
    }
}

fn finish(imported: world::Imported) -> Output {
    for line in &imported.log {
        host::log(line);
    }
    imported.output
}

impl Guest for Serious {
    fn manifest() -> Manifest {
        Manifest {
            id: "serious".into(),
            name: "Serious Sam HD".into(),
            version: env!("CARGO_PKG_VERSION").into(),
            commands: vec![CommandSpec {
                id: "serious.import_level".into(),
                label: "Import Level".into(),
                menu: "Serious Sam HD/Import Level".into(),
                params: vec![ParamSpec {
                    id: "level".into(),
                    label: "Level".into(),
                    help: "A level of the game, read from its .gro archives.".into(),
                    kind: ParamKind::Choice(LEVELS.iter().map(|l| l.to_string()).collect()),
                    initial: Value::Text(LEVELS.first().map_or_else(String::new, |l| l.to_string())),
                }],
                generator: false,
            }],
            materials: true,
            importers: vec![ImporterSpec {
                id: "wld".into(),
                label: "Serious Sam HD world".into(),
                extensions: vec!["wld".into()],
                sdk: Some("serioussam".into()),
            }],
            exporters: Vec::new(),
            validates: false,
            models: vec!["mdl".into()],
        }
    }

    fn run_command(id: String, params: Vec<Param>, _context: Context) -> Result<Output, String> {
        if id != "serious.import_level" {
            return Err(format!("unknown command {id}"));
        }
        let level = params
            .iter()
            .find(|p| p.id == "level")
            .and_then(|p| match &p.value {
                Value::Text(t) => Some(t.clone()),
                _ => None,
            })
            .ok_or("pick a level")?;
        let path = format!("{}levels/{level}", world::CONTENT);
        let game = gro::Game::open(&HostFiles);
        let data = game.read(&HostFiles, &path).ok_or_else(|| format!("{level} is not in the game's archives; set the SDK's Serious Sam HD folder"))?;
        let name = level.rsplit('/').next().unwrap_or(&level).to_string();
        world::import(&name, &data, &HostFiles).map(finish).map_err(|e| format!("{name}: {e}"))
    }

    fn import_file(importer: String, name: String, data: Vec<u8>, _context: Context) -> Result<Output, String> {
        if importer != "wld" {
            return Err(format!("unknown importer {importer}"));
        }
        world::import(&name, &data, &HostFiles).map(finish).map_err(|e| format!("{name}: {e}"))
    }

    fn list_materials() -> Result<Vec<MaterialInfo>, String> {
        let game = gro::Game::open(&HostFiles);
        for line in &game.problems {
            host::log(&format!("Serious Sam HD textures: {line}"));
        }
        let prefix = format!("{}textures/", world::CONTENT);
        let mut out = Vec::new();
        for path in game.list(".tex").into_iter().filter(|p| p.starts_with(&prefix) && !p.contains("/interface/") && !p.contains("/menu/")) {
            if let Some(p) = game.read(&HostFiles, &path).and_then(|d| tex::decode(&d, LIST_SIDE).ok()) {
                out.push(world::material_info(world::material_name(&path), p));
            }
        }
        Ok(out)
    }

    fn export_file(exporter: String, _map: MapData, _context: Context) -> Result<Vec<u8>, String> {
        Err(format!("unknown exporter {exporter}"))
    }

    fn load_materials(names: Vec<String>) -> Vec<Option<Image>> {
        let game = gro::Game::open(&HostFiles);
        names
            .iter()
            .map(|n| {
                let p = game.read(&HostFiles, &world::texture_path(n)).and_then(|d| tex::decode(&d, FULL_SIDE).ok())?;
                Some(Image { width: p.width, height: p.height, rgba: p.rgba })
            })
            .collect()
    }

    fn load_model(path: String) -> Result<Model, String> {
        let game = gro::Game::open(&HostFiles);
        let read = |p: &str| game.read(&HostFiles, p);
        let data = read(&path).ok_or_else(|| format!("{path} is not in the game's archives; set the SDK's Serious Sam HD folder"))?;
        let surfaces = mesh::file_surfaces(&data, &read)?;
        let mut textures = Vec::new();
        let mut known: std::collections::HashMap<String, Option<u32>> = std::collections::HashMap::new();
        let mut parts = Vec::new();
        for s in surfaces {
            let texture = s.texture.as_ref().and_then(|t| {
                *known.entry(t.to_ascii_lowercase()).or_insert_with(|| {
                    let p = read(t).and_then(|d| tex::decode(&d, MODEL_SIDE).ok())?;
                    textures.push(Image { width: p.width, height: p.height, rgba: p.rgba });
                    u32::try_from(textures.len() - 1).ok()
                })
            });
            let positions = s
                .positions
                .iter()
                .map(|p| {
                    let m = world::to_map(glam::DVec3::new(p[0].into(), p[1].into(), p[2].into()));
                    Vec3 { x: m.x, y: m.y, z: m.z }
                })
                .collect();
            let uvs = s.uvs.iter().map(|&[u, v]| (u, v)).collect();
            let indices = s.triangles.iter().flatten().copied().collect();
            parts.push(ModelPart { texture, positions, uvs, indices, material: None, lightmap: None, lightmap_uvs: Vec::new(), shading: Shading::Lit });
        }
        Ok(Model { parts, textures, hulls: None })
    }

    fn validate(_map: MapData) -> Vec<Issue> {
        Vec::new()
    }

    fn list_models() -> Vec<String> {
        let game = gro::Game::open(&HostFiles);
        let prefix = format!("{}models/", world::CONTENT);
        game.list(".mdl").into_iter().filter(|p| p.starts_with(&prefix) && !p.contains("/levels/")).collect()
    }

    fn compile_issues(_map: MapData, _log: Vec<String>) -> Vec<Issue> {
        Vec::new()
    }
}

export!(Serious);
