//! Imports of real maps, when they are on this machine, and the brush and entity readers.

use std::collections::{BTreeSet, HashMap};
use std::io::{Read, Seek, SeekFrom};
use std::path::PathBuf;
use std::time::Instant;

use glam::{DMat3, DVec3};
use valve::Files;

use crate::bsp::{
    Bsp, DISP_VERTS, DISPINFO, EDGES, FACES, GAME_LUMP, HEADER, NODRAW, PLANES, STATIC_PROPS, SURFEDGES, TEXINFO, Texinfo, VERTEXES, material_name,
};
use crate::import::{Import, import};
use crate::key_values::{key, parse_entities, rotation, vector};
use crate::mapcraft::plugin::types::{Brush, Entity, Face, Group, Vec3};
use crate::water;
use crate::world::{Map, OPEN, label_playerclip, width, windings};

const SURF: &str = "/mnt/Storage/Gamedev/SurfsUp/SurfMaps/BSPs/surf_utopia_njv.bsp";
const LZMA: &str = "/mnt/Storage/Gamedev/SurfsUp/SurfMaps/BSPs/surf_fiellu_ksf.bsp";
const EMERALD: &str = "/mnt/Storage/Gamedev/SurfsUp/SurfMaps/BSPs/surf_emerald.bsp";
const LARGEST: &str = "/mnt/Storage/Gamedev/SurfsUp/BhopMaps/BSPs/kz_bhop_badg3s.bsp";
const SQUIRRELS: &str = "/mnt/Storage/Gamedev/SurfsUp/SurfMaps/BSPs/surf_squirrelsonvacation.bsp";
const DECALS: &str = "/mnt/Storage/Gamedev/SurfsUp/SurfMaps/BSPs/surf_eternal_beta.bsp";
const CSS: &str = "/mnt/Storage/Gamedev/SurfsUp/CSS-Windows";

/// Game files under the given folders, like the SDK's `cstrike` and `hl2` roots.
struct Disk(Vec<PathBuf>);

impl Files for Disk {
    fn read(&self, path: &str) -> Option<Vec<u8>> {
        self.0.iter().find_map(|root| std::fs::read(root.join(path)).ok())
    }

    fn read_range(&self, path: &str, offset: u64, length: u64) -> Option<Vec<u8>> {
        self.0.iter().find_map(|root| {
            let mut file = std::fs::File::open(root.join(path)).ok()?;
            file.seek(SeekFrom::Start(offset)).ok()?;
            let mut out = vec![0; length as usize];
            file.read_exact(&mut out).ok()?;
            Some(out)
        })
    }
}

const NO_FILES: Disk = Disk(Vec::new());

fn read(path: &str) -> Option<Vec<u8>> {
    std::fs::read(path).map_err(|_| eprintln!("skipped: {path} is missing")).ok()
}

fn dv(v: &Vec3) -> DVec3 {
    DVec3::new(v.x, v.y, v.z)
}

fn group<'a>(import: &'a Import, name: &str) -> Option<&'a Group> {
    import.output.groups.iter().find(|g| g.name == name)
}

fn world<'a>(import: &'a Import) -> Vec<&'a Brush> {
    ["World", "Skybox3D", "BrushCollision", "LadderCollision"].iter().filter_map(|n| group(import, n)).flat_map(|g| &g.brushes).collect()
}

fn entities<'a>(import: &'a Import) -> Vec<&'a Entity> {
    import.output.groups.iter().flat_map(|g| &g.entities).collect()
}

fn planes_of(brush: &Brush) -> Vec<(DVec3, f64)> {
    let Brush::Faces(faces) = brush else { panic!("hull brush") };
    faces
        .iter()
        .map(|f| {
            let (p0, p1, p2) = (dv(&f.points.0), dv(&f.points.1), dv(&f.points.2));
            let n = (p0 - p1).cross(p2 - p1).normalize();
            (n, n.dot(p1))
        })
        .collect()
}

/// At least four faces survive clipping by the others, they close up, and every normal points away from the middle.
fn assert_closed(brush: &Brush) {
    let planes = planes_of(brush);
    let ws: Vec<Vec<DVec3>> = windings(&planes).into_iter().filter(|w| !w.is_empty()).collect();
    assert!(ws.len() >= 4 && ws.iter().flatten().all(|p| p.abs().max_element() < OPEN), "open brush");
    let area: DVec3 = ws.iter().flat_map(|w| w.iter().zip(w.iter().cycle().skip(1)).map(|(a, b)| a.cross(*b))).sum();
    let total: f64 = ws.iter().map(|w| width(w) * w.iter().zip(w.iter().cycle().skip(1)).map(|(a, b)| a.distance(*b)).sum::<f64>()).sum();
    assert!(area.length() <= total * 1e-6, "open brush: {area} over {total}");
    let points: Vec<DVec3> = ws.into_iter().flatten().collect();
    let middle = points.iter().sum::<DVec3>() / points.len() as f64;
    assert!(planes.iter().all(|(n, d)| n.dot(middle) < *d), "a face points inward");
}

fn texinfo(material: &str) -> Texinfo {
    Texinfo { material: material.into(), raw: material.into(), s: (DVec3::X * 0.25, 8.0), t: (DVec3::NEG_Z * 0.5, -3.0), attrs: Vec::new() }
}

#[test]
fn cube_drops_a_plane_touching_an_edge() {
    let mut planes: Vec<(DVec3, f64)> = [DVec3::X, DVec3::NEG_X, DVec3::Y, DVec3::NEG_Y, DVec3::Z, DVec3::NEG_Z].map(|n| (n, 64.0)).to_vec();
    planes.push((DVec3::new(1.0, 1.0, 0.0).normalize(), 128.0 / 2f64.sqrt()));
    let ws = windings(&planes);
    assert_eq!(ws.iter().filter(|w| !w.is_empty()).count(), 6);
    assert!(ws[6].is_empty());
    let map = Map { planes, texinfos: vec![texinfo("dev/a")], brushes: vec![(0, 7)], sides: (0..7).map(|p| (p, 0, false)).collect() };
    let (rot, origin) = (rotation(DVec3::new(0.0, 90.0, 0.0)), DVec3::new(100.0, 0.0, 0.0));
    let (brush, surf, _) = map.brush(0, rot, origin).unwrap();
    assert!(!surf);
    assert_closed(&brush);
    let Brush::Faces(faces) = &brush else { panic!() };
    assert_eq!(faces.len(), 6);
    assert!(faces.iter().all(|f| f.material == "dev/a" && (dv(&f.points.1) - origin).abs().max_element() <= 64.0 + 1e-9));
    // A point keeps its texel coordinates once the brush is rotated and moved.
    let local = DVec3::new(64.0, 10.0, 20.0);
    let (u, v) = faces[0].uv.as_ref().unwrap();
    let placed = rot * local + origin;
    assert!((placed.dot(dv(&u.axis)) / u.scale + u.offset - (local.dot(DVec3::X * 0.25) + 8.0)).abs() < 1e-9);
    assert!((placed.dot(dv(&v.axis)) / v.scale + v.offset - (local.dot(DVec3::NEG_Z * 0.5) - 3.0)).abs() < 1e-9);
}

#[test]
fn steep_slopes_are_ramps() {
    let ramp = |degrees: f64, size: f64| {
        let slope = DVec3::new(degrees.to_radians().sin(), 0.0, degrees.to_radians().cos());
        let planes = vec![(DVec3::NEG_X, size), (DVec3::Y, size), (DVec3::NEG_Y, size), (DVec3::NEG_Z, size), (slope, 0.0)];
        let map = Map { planes, texinfos: vec![texinfo("dev/a")], brushes: vec![(0, 5)], sides: (0..5).map(|p| (p, 0, false)).collect() };
        map.brush(0, DMat3::IDENTITY, DVec3::ZERO).unwrap().1
    };
    assert!(ramp(60.0, 512.0));
    assert!(!ramp(40.0, 512.0), "walkable");
    assert!(!ramp(88.0, 512.0), "a wall");
    assert!(!ramp(60.0, 16.0), "trim");
}

#[test]
fn bevel_closes_an_open_brush() {
    let planes = [DVec3::X, DVec3::NEG_X, DVec3::NEG_Y, DVec3::Z, DVec3::NEG_Z, DVec3::Y].map(|n| (n, 64.0)).to_vec();
    let map = Map { planes, texinfos: Vec::new(), brushes: vec![(0, 6)], sides: (0..6).map(|p| (p, -1, p == 5)).collect() };
    let (brush, ..) = map.brush(0, DMat3::IDENTITY, DVec3::ZERO).unwrap();
    assert_closed(&brush);
    let Brush::Faces(faces) = &brush else { panic!() };
    assert!(faces.len() == 6 && faces.iter().all(|f| f.material == NODRAW && f.uv.is_none()));
}

#[test]
fn rotation_matches_source_angles() {
    let forward = |p, y| rotation(DVec3::new(p, y, 0.0)) * DVec3::X;
    assert!(forward(0.0, 90.0).abs_diff_eq(DVec3::Y, 1e-12));
    assert!(forward(90.0, 0.0).abs_diff_eq(DVec3::NEG_Z, 1e-12));
    assert!((rotation(DVec3::new(0.0, 0.0, 90.0)) * DVec3::Y).abs_diff_eq(DVec3::Z, 1e-12));
}

#[test]
fn parses_entity_text() {
    let text = "{\n\"classname\" \"worldspawn\"\n}\n{\n\"classname\" \"logic_relay\"\n\"OnTrigger\" \"a,Kill,,0,-1\"\n\"OnTrigger\" \"b,Use,}{,0,-1\"\n}\n{ \"classname\" \"x\" \"dangling\" }\n{ \"classname\" \"cut";
    let ents = parse_entities(text);
    assert_eq!(ents.len(), 4);
    assert_eq!(ents[1].len(), 3);
    assert_eq!(ents[1][2], ("OnTrigger".to_string(), "b,Use,}{,0,-1".to_string()));
    assert_eq!(key(&ents[2], "CLASSNAME"), Some("x"));
    assert_eq!(key(&ents[3], "classname"), Some("cut"));
}

#[test]
fn unpatches_material_names() {
    assert_eq!(material_name("MATERIALS\\Maps\\surf_x\\Glass\\GlassWindow001a_-14096_0_-6152"), "glass/glasswindow001a");
    assert_eq!(material_name("maps/surf_x/nature/blendrockdirt001a_wvt_patch"), "nature/blendrockdirt001a");
    assert_eq!(material_name("maps/surf_x/custom/ramp_1_2"), "maps/surf_x/custom/ramp_1_2");
    assert_eq!(material_name("TOOLS/TOOLSPLAYERCLIP"), "tools/toolsplayerclip");
    assert_eq!(material_name("customs/fr\u{FFFD}chte/jackfrucht+1"), "customs/fr_chte/jackfrucht_1");
}

#[test]
fn rejects_bad_files_without_panicking() {
    assert!(import(b"", &NO_FILES).is_err());
    assert!(import(b"IBSP\x26\0\0\0", &NO_FILES).is_err());
    let mut file = vec![0u8; HEADER];
    file[..4].copy_from_slice(b"VBSP");
    file[4] = 25;
    assert!(import(&file, &NO_FILES).err().unwrap_or_default().contains("version 25"));
    file[4] = 20;
    file[8..12].copy_from_slice(&5000i32.to_le_bytes());
    file[12..16].copy_from_slice(&10i32.to_le_bytes());
    assert!(import(&file, &NO_FILES).err().unwrap_or_default().contains("outside"));
    let mut seed = 0x2545_f491_4f6c_dd1du64;
    for round in 0..300 {
        let mut file: Vec<u8> = (0..HEADER + 4096)
            .map(|_| {
                seed ^= seed << 13;
                seed ^= seed >> 7;
                seed ^= seed << 17;
                seed as u8
            })
            .collect();
        file[..8].copy_from_slice(b"VBSP\x14\0\0\0");
        for lump in 0..64 {
            let at = 8 + lump * 16;
            let offset = (HEADER + (lump * 61 + round) % 4096) as i32;
            file[at..at + 4].copy_from_slice(&offset.to_le_bytes());
            file[at + 4..at + 8].copy_from_slice(&((lump as i32 * 37 + round as i32) % 600).to_le_bytes());
            if round % 3 == 0 && lump % 5 == 0 {
                let o = offset as usize;
                file[o..o + 4].copy_from_slice(b"LZMA");
                file[at + 12..at + 16].copy_from_slice(&1000i32.to_le_bytes());
            }
        }
        let _ = import(&file, &NO_FILES);
    }
}

#[test]
fn imports_a_surf_map() {
    let Some(data) = read(SURF) else { return };
    let map = import(&data, &NO_FILES).unwrap();
    let names: Vec<(&str, bool)> = map.output.groups.iter().map(|g| (g.name.as_str(), g.hidden)).collect();
    assert_eq!(names, [("World", false), ("BrushCollision", true), ("SourceEntities", false), ("SourceEnvironment", false)]);
    assert_eq!(map.output.entities.len(), 1, "one spawn point");
    assert_eq!(map.output.entities[0].classname, "info_player_start");
    let (brushes, ents) = (world(&map), entities(&map));
    assert!(brushes.len() == map.world_brushes && brushes.len() > 3000, "{} world brushes", brushes.len());
    assert!(map.ramps > 100 && map.ramps < brushes.len() / 2, "{} ramps", map.ramps);
    assert_eq!((map.entities, ents.len(), map.brush_entities, map.dropped_brushes), (153, 105, 99, 0));
    assert!(ents.iter().all(|e| !e.classname.starts_with("info_player_")));
    brushes.iter().copied().for_each(assert_closed);
    let teleports: Vec<&Entity> = group(&map, "SourceEntities").unwrap().entities.iter().filter(|e| e.classname == "trigger_teleport").collect();
    assert_eq!(teleports.len(), 76);
    assert!(teleports.iter().all(|e| !e.brushes.is_empty() && key(&e.properties, "model").is_none()));
    teleports.iter().flat_map(|e| &e.brushes).for_each(assert_closed);
    let faces: Vec<&Face> = brushes
        .iter()
        .flat_map(|b| match b {
            Brush::Faces(f) => f.as_slice(),
            Brush::Hull(_) => &[],
        })
        .collect();
    assert!(faces.iter().any(|f| f.material == "tools/toolsplayerclip"));
    assert!(faces.iter().all(|f| !f.material.starts_with("maps/") && f.uv.is_some()));
    let colored = |f: &&Face| f.material == NODRAW || map.output.materials.iter().any(|m| m.name == f.material && m.color.is_some());
    assert!(faces.iter().all(colored), "every drawn material has its color");
    let illusionary = ents.iter().find(|e| e.classname == "func_illusionary").unwrap();
    let origin = vector(key(&illusionary.properties, "origin"));
    let points: Vec<DVec3> = illusionary.brushes.iter().flat_map(|b| windings(&planes_of(b))).flatten().collect();
    let middle = points.iter().fold(DVec3::MAX, |a, p| a.min(*p)).midpoint(points.iter().fold(DVec3::MIN, |a, p| a.max(*p)));
    assert!(middle.distance(origin) < 1.0, "brush entity at {middle}, origin {origin}");
}

#[test]
fn imports_lzma_lumps_and_static_props() {
    let Some(data) = read(LZMA) else { return };
    let map = import(&data, &NO_FILES).unwrap();
    assert!(map.warnings.is_empty(), "{:?}", map.warnings);
    assert!(map.world_brushes > 0 && map.static_props > 0);
    world(&map).into_iter().for_each(assert_closed);
    let prop = group(&map, "Props").unwrap().entities.iter().find(|e| e.classname == "prop_static").unwrap();
    assert!(key(&prop.properties, "model").is_some_and(|m| m.starts_with("models/") && m.ends_with(".mdl")));
}

#[test]
fn finds_textures_in_the_map_and_the_game() {
    let game = Disk(vec![PathBuf::from(CSS).join("cstrike"), PathBuf::from(CSS).join("hl2")]);
    if let Some(data) = read(EMERALD) {
        let map = import(&data, &NO_FILES).unwrap();
        assert_eq!(map.textures, (25, 0, 0), "surf_emerald embeds all its textures and its sky");
        for m in &map.output.materials {
            let p = m.pixels.as_ref().unwrap();
            assert!(p.width <= 1024 && p.height <= 1024 && p.width > 1 && p.rgba.len() == (p.width * p.height * 4) as usize, "{}", m.name);
        }
    }
    let Some(data) = read(SURF) else { return };
    let alone = import(&data, &NO_FILES).unwrap();
    let start = Instant::now();
    let full = import(&data, &game).unwrap();
    eprintln!("{SURF}: alone {:?}, with the game {:?} in {:?}", alone.textures, full.textures, start.elapsed());
    assert_eq!(alone.textures.1, 0);
    if full.game_files {
        assert!(full.textures.1 > 0 && full.textures.2 < alone.textures.2);
    }
}

#[test]
fn times_the_largest_map() {
    let Some(data) = read(LARGEST) else { return };
    let start = Instant::now();
    let map = import(&data, &NO_FILES).unwrap();
    eprintln!("{LARGEST}: {} MB in {:?}, {} world brushes, {} entities", data.len() / 1_000_000, start.elapsed(), map.world_brushes, map.entities);
    world(&map).into_iter().for_each(assert_closed);
}

#[test]
fn a_port_keeps_its_credits_sky_and_source() {
    let world = vec![("skyname".to_string(), "sky_day01".to_string()), ("Author".to_string(), " Arblarg ".to_string()), ("message".to_string(), String::new())];
    let e = crate::import::world_entity(&world, "surf_utopia.v3.bsp");
    assert_eq!(e.classname, "worldspawn");
    let keys = [
        ("author", "Arblarg"),
        ("skyname", "sky_day01"),
        ("ported_from", "surf_utopia.v3"),
        ("game_mode", "surf"),
        ("collision", "convex"),
        ("lightmap_mode", "unshaded"),
        ("lightmap_gain", "2"),
        ("texture_blend", "linear"),
    ];
    assert_eq!(e.properties, keys.map(|(k, v)| (k.to_string(), v.to_string())).to_vec());
    let modes = ["BHOP_Nature", "summit_bhop", "kz_cellblock", "climb_tower", "jump_beef", "strafe_course", "de_dust2"].map(crate::import::game_mode);
    assert_eq!(modes, [Some("bhop"), Some("bhop"), Some("climb"), Some("climb"), Some("jump"), Some("strafe"), None], "a name with no mode leaves the key off");
}

#[test]
fn only_what_source_makes_solid_collides() {
    let Some(file) = read(SQUIRRELS) else { return };
    let map = import(&file, &NO_FILES).unwrap();
    let passes = |b: &Brush| matches!(b, Brush::Faces(f) if f.iter().all(|f| f.attrs.contains(&("collision".to_string(), "none".to_string()))));
    assert_eq!(world(&map).into_iter().filter(|b| passes(b)).count(), 17, "10 water and 7 hint brushes");
    let ladders: Vec<_> =
        group(&map, "LadderCollision").map(|g| g.entities.iter().map(|e| (e.classname.as_str(), e.brushes.len())).collect()).unwrap_or_default();
    assert_eq!(ladders, vec![("func_ladder", 1); 8]);
}

#[test]
fn displacements_come_in_as_closed_brushes() {
    let Some(file) = read(SQUIRRELS) else { return };
    let map = import(&file, &NO_FILES).unwrap();
    assert_eq!((map.displacements, map.skipped_displacements), (1706, 0));
    let disps: Vec<&Brush> = world(&map).into_iter().filter(|b| matches!(b, Brush::Faces(f) if f.iter().any(|f| f.disp.is_some()))).collect();
    assert_eq!(disps.len(), 1706);
    for brush in disps {
        assert_closed(brush);
    }
}

#[test]
fn the_maps_own_models_and_pictures_load_at_full_size() {
    let Some(file) = read(SQUIRRELS) else { return };
    let map = import(&file, &NO_FILES).unwrap();
    let files = NO_FILES;
    let library = valve::Library::new(&map.pak, &files);
    let squirrel = valve::mdl::load(&library, "models/eich/squirrel.mdl", 4096).unwrap();
    assert!(!squirrel.parts.is_empty() && !squirrel.pictures.is_empty());
    let custom = map.output.materials.iter().find(|m| m.size.is_some_and(|s| s.0 >= 512)).unwrap();
    let ((w, h, _), ..) = library.picture(&custom.name, 4096).unwrap();
    assert_eq!(Some((w, h)), custom.size, "{}", custom.name);
}

#[test]
fn blended_terrain_brings_its_second_texture() {
    let Some(file) = read(SQUIRRELS) else { return };
    let map = import(&file, &NO_FILES).unwrap();
    let layer = world(&map)
        .into_iter()
        .filter_map(|b| match b {
            Brush::Faces(f) => f.iter().find_map(|f| f.disp.as_ref()?.blend_material.clone()),
            Brush::Hull(_) => None,
        })
        .next()
        .unwrap();
    let picture = map.output.materials.iter().find(|m| m.name == layer).and_then(|m| m.pixels.as_ref());
    assert!(picture.is_some(), "{layer} comes with its picture");
}

#[test]
fn ramps_keep_their_faces_beside_playerclip_sides() {
    let Some(file) = read(SQUIRRELS) else { return };
    let map = import(&file, &NO_FILES).unwrap();
    let clip = |m: &str| m.eq_ignore_ascii_case("tools/toolsplayerclip") || m.eq_ignore_ascii_case("tools/toolsclip");
    let mixed = world(&map).into_iter().filter(|b| match b {
        Brush::Faces(f) => f.iter().any(|f| clip(&f.material)) && f.iter().any(|f| !f.material.to_ascii_lowercase().starts_with("tools/")),
        Brush::Hull(_) => false,
    });
    assert_eq!(mixed.count(), 0, "a drawn brush keeps no clip side, which would hide it whole");
}

#[test]
fn a_port_brings_vrads_lightmaps() {
    let Some(file) = read(SQUIRRELS) else { return };
    let map = import(&file, &NO_FILES).unwrap();
    let lighting = &map.output.lighting;
    assert!(lighting.starts_with(b"MCVR"));
    let faces = lighting.get(8..12).map_or(0, |b| u32::from_le_bytes(b.try_into().unwrap()));
    assert!(faces > 1000, "every lit face comes along, displacements included: {faces}");
    // An HDR-only map's plain faces all point at offset 0; read through them, most faces would share the lump's first luxels.
    let mut at = 12;
    let mut starts = std::collections::BTreeSet::new();
    for _ in 0..faces {
        let word = |k: usize| u32::from_le_bytes(lighting[at + k..at + k + 4].try_into().unwrap()) as usize;
        let (w, h, n) = (word(48), word(52), word(56));
        at += 60 + 12 * n;
        starts.insert(lighting[at..at + 16].to_vec());
        at += 4 * w * h;
    }
    assert!(starts.len() * 2 > faces as usize, "faces read their own luxels: {} distinct of {faces}", starts.len());
}

/// A version 20 BSP holding only the given lumps.
fn bsp_of(lumps: &[(usize, Vec<u8>)]) -> Vec<u8> {
    let mut file = vec![0u8; HEADER];
    file[..8].copy_from_slice(b"VBSP\x14\0\0\0");
    for (id, data) in lumps {
        let at = 8 + id * 16;
        let offset = file.len() as i32;
        file[at..at + 4].copy_from_slice(&offset.to_le_bytes());
        file[at + 4..at + 8].copy_from_slice(&(data.len() as i32).to_le_bytes());
        file.extend_from_slice(data);
    }
    file
}

#[test]
fn a_face_on_the_back_of_its_node_keeps_its_planes_normal() {
    let floats = |v: &[f32]| v.iter().flat_map(|f| f.to_le_bytes()).collect::<Vec<u8>>();
    let mut face = vec![0u8; 56];
    // Side 1: the face lies behind its node, and its plane still points out of it.
    face[2] = 1;
    face[8] = 4;
    face[36] = 4;
    face[40] = 4;
    let mut info = vec![0u8; 176];
    info[20] = 2;
    let file = bsp_of(&[
        (PLANES, floats(&[0.0, 0.0, 1.0, 0.0, 0.0])),
        (VERTEXES, floats(&[0.0, 0.0, 0.0, 0.0, 64.0, 0.0, 64.0, 64.0, 0.0, 64.0, 0.0, 0.0])),
        (EDGES, [0u16, 1, 1, 2, 2, 3, 3, 0].iter().flat_map(|v| v.to_le_bytes()).collect()),
        (SURFEDGES, [0i32, 1, 2, 3].iter().flat_map(|v| v.to_le_bytes()).collect()),
        (TEXINFO, vec![0; 72]),
        (FACES, face),
        (8, vec![128; 100]),
        (DISPINFO, info),
        (DISP_VERTS, vec![0; 25 * 20]),
    ]);
    let bsp = Bsp::open(&file).unwrap();
    let planes = [(DVec3::Z, 0.0)];
    let disps = crate::disp::displacements(&bsp, &planes, &[]).unwrap();
    let (brush, _) = &disps.brushes[0];
    assert!(planes_of(brush)[0].0.distance(DVec3::Z) < 1e-9, "the displaced face looks along its plane");
    assert_closed(brush);
    let lighting = crate::light::lighting(&bsp, &planes).unwrap().faces;
    assert_eq!(lighting[8..12], 1u32.to_le_bytes());
    assert_eq!(lighting[12..24], floats(&[0.0, 0.0, 1.0])[..]);
}

#[test]
fn only_solid_static_props_collide() {
    let mut body = 1i32.to_le_bytes().to_vec();
    body.extend(b"models/a.mdl");
    body.resize(4 + 128, 0);
    body.extend([0i32, 2].iter().flat_map(|v| v.to_le_bytes()));
    for solid in [0u8, 6] {
        let mut prop = [0u8; 56];
        prop[30] = solid;
        body.extend(prop);
    }
    let mut lump = 1i32.to_le_bytes().to_vec();
    lump.extend(STATIC_PROPS.to_le_bytes());
    lump.extend([0u16, 4].iter().flat_map(|v| v.to_le_bytes()));
    lump.extend([(HEADER + 20) as i32, body.len() as i32].iter().flat_map(|v| v.to_le_bytes()));
    lump.extend(body);
    let file = bsp_of(&[(GAME_LUMP, lump)]);
    let props = crate::model::static_props(&Bsp::open(&file).unwrap(), false, &|_| None).unwrap().0;
    let keys: Vec<_> = props.iter().map(|p| (key(&p.properties, "solid"), key(&p.properties, "collision"))).collect();
    assert_eq!(keys, [(Some("0"), Some("none")), (Some("6"), None)]);
}

/// The sky a blob ends with: its face count, vis width and rows, and node count.
fn sky_of(lighting: &[u8]) -> Option<(usize, usize, usize, usize)> {
    let at = lighting.windows(8).position(|w| w == b"MCSK\x02\0\0\0")?;
    let sky = &lighting[at..];
    let word = |at: usize| u32::from_le_bytes(sky[at..at + 4].try_into().unwrap()) as usize;
    let faces = word(8);
    let mut at = 12;
    for _ in 0..faces {
        at += 20 + 24 * word(at + 16);
    }
    let (width, rows) = (word(at), word(at + 4));
    at += 8 + width * rows * 2;
    let nodes = word(at + 4);
    at += 8 + nodes * 24;
    let leafs = word(at);
    at += 4 + leafs * 4;
    let seers = word(at);
    assert_eq!(seers.div_ceil(8), width, "a PVS row per cluster the vis picture counts");
    assert_eq!(at + 4 + seers * seers.div_ceil(8), sky.len(), "the clusters' PVS ends the blob");
    Some((faces, width, rows, nodes))
}

#[test]
fn a_port_brings_its_sky_faces_and_what_sees_past_them() {
    let Some(file) = read(SQUIRRELS) else { return };
    let map = import(&file, &NO_FILES).unwrap();
    assert!(map.warnings.is_empty(), "{:?}", map.warnings);
    let (faces, width, rows, nodes) = sky_of(&map.output.lighting).unwrap();
    assert!(faces > 500 && width > 0 && rows > 0 && nodes > 0, "{faces} faces, vis {width}x{rows}, {nodes} nodes");
}

/// Writes the sky of the map `SKY_BSP` names to the file `SKY_OUT` names, to measure against SourceGD's.
#[test]
fn writes_a_maps_sky_when_asked() {
    let (Ok(bsp), Ok(out)) = (std::env::var("SKY_BSP"), std::env::var("SKY_OUT")) else { return };
    let lighting = import(&std::fs::read(bsp).unwrap(), &NO_FILES).unwrap().output.lighting;
    let at = lighting.windows(8).position(|w| w == b"MCSK\x02\0\0\0").unwrap_or(lighting.len());
    std::fs::write(out, &lighting[at..]).unwrap();
}

/// A floor facing up and a wall facing -X at x = 64, for decals to land on.
fn decal_faces() -> Vec<u8> {
    let floats = |v: &[f32]| v.iter().flat_map(|f| f.to_le_bytes()).collect::<Vec<u8>>();
    let mut faces = vec![0u8; 112];
    for (i, face) in faces.chunks_mut(56).enumerate() {
        face[0] = i as u8;
        face[4] = (i * 4) as u8;
        face[8] = 4;
        face[12..14].copy_from_slice(&(-1i16).to_le_bytes());
    }
    let mut models = vec![0u8; 48];
    models[44] = 2;
    bsp_of(&[
        (
            VERTEXES,
            floats(&[0.0, 0.0, 0.0, 64.0, 0.0, 0.0, 64.0, 64.0, 0.0, 0.0, 64.0, 0.0, 64.0, 0.0, 0.0, 64.0, 64.0, 0.0, 64.0, 64.0, 64.0, 64.0, 0.0, 64.0]),
        ),
        (EDGES, [0u16, 1, 1, 2, 2, 3, 3, 0, 4, 5, 5, 6, 6, 7, 7, 4].iter().flat_map(|v| v.to_le_bytes()).collect()),
        (SURFEDGES, (0i32..8).flat_map(|v| v.to_le_bytes()).collect()),
        (TEXINFO, vec![0; 72]),
        (FACES, faces),
        (crate::bsp::MODELS, models),
        (45, [overlay_record(16.0, 3), overlay_record(40.0, 0)].concat()),
    ])
}

/// An overlay on the floor around (32, 32) reaching `far` along +Y at one corner, 8 where it is a rectangle.
fn overlay_record(far: f32, order: u16) -> Vec<u8> {
    let mut r = vec![0u8; 352];
    r[6..8].copy_from_slice(&(1 | order << 14).to_le_bytes());
    let floats = [0.25f32, 0.75, 1.0, 0.0, -16.0, -8.0, 1.0, -16.0, 8.0, 0.0, 16.0, far - 8.0, 0.0, 16.0, -8.0, 0.0, 32.0, 32.0, 0.0, 0.0, 0.0, 1.0];
    for (k, f) in floats.iter().enumerate() {
        r[264 + k * 4..268 + k * 4].copy_from_slice(&f.to_le_bytes());
    }
    r
}

#[test]
fn overlays_and_static_infodecals_become_decals() {
    let file = decal_faces();
    let bsp = Bsp::open(&file).unwrap();
    let planes = [(DVec3::Z, 0.0), (DVec3::NEG_X, -64.0)];
    let faces = crate::overlay::Faces::read(&bsp, &planes).unwrap();
    let (decals, skewed) = crate::overlay::overlays(&bsp, &[texinfo("decals/arrow")], &faces).unwrap();
    assert_eq!((decals.len(), skewed), (2, 1), "the second overlay is no rectangle");
    let (decal, bounds) = &decals[0];
    let k = |name: &str| key(&decal.properties, name).unwrap();
    assert_eq!((decal.classname.as_str(), k("material"), k("origin"), k("width"), k("height")), ("decal", "decals/arrow", "32 32 0", "32", "16"));
    assert_eq!((k("depth"), k("order")), ("1", "3"), "the floor lies on its plane");
    assert_eq!(*bounds, (DVec3::new(16.0, 24.0, 0.0), DVec3::new(48.0, 40.0, 0.0)));
    let turn = rotation(vector(Some(k("angles"))));
    assert!(turn.x_axis.distance(DVec3::Z) < 1e-6 && turn.y_axis.distance(DVec3::X) < 1e-6 && turn.z_axis.distance(DVec3::Y) < 1e-6, "{turn:?}");
    assert_eq!(k("uv"), "0.25 0 0.75 1", "Hammer's v from 1 to 0 reads top to bottom");

    let keys = |name: &str| {
        vec![("texture".to_string(), "Decals/Stain".to_string()), ("origin".to_string(), "62 32 2".to_string()), ("targetname".to_string(), name.to_string())]
    };
    let mut size = |material: &str| (material == "decals/stain").then_some((16.0, 16.0));
    let stamped = crate::overlay::infodecal(&keys(""), &faces, &mut size);
    let normals: Vec<DVec3> = stamped.iter().map(|d| rotation(vector(key(&d.0.properties, "angles"))).x_axis).collect();
    assert!(
        normals.len() == 2 && normals[0].distance(DVec3::Z) < 1e-6 && normals[1].distance(DVec3::NEG_X) < 1e-6,
        "one for the floor, one for the wall: {normals:?}"
    );
    let wall = rotation(vector(key(&stamped[1].0.properties, "angles")));
    assert!(wall.z_axis.distance(DVec3::Z) < 1e-6, "a wall decal stands upright");
    assert_eq!(key(&stamped[0].0.properties, "depth"), Some("4"));
    assert!(crate::overlay::infodecal(&keys("later"), &faces, &mut size).is_empty(), "a named decal is stamped by an input");
    let mut far = keys("");
    far[1].1 = "32 32 9".into();
    assert!(crate::overlay::infodecal(&far, &faces, &mut size).is_empty(), "nothing within reach");
}

#[test]
fn a_port_brings_its_overlays_and_static_decals() {
    let Some(data) = read(DECALS) else { return };
    let map = import(&data, &Disk(vec![PathBuf::from(CSS).join("cstrike"), PathBuf::from(CSS).join("hl2")])).unwrap();
    let decals = &group(&map, "Decals").unwrap().entities;
    let left = entities(&map).iter().filter(|e| e.classname == "infodecal").count();
    assert_eq!((map.decals, decals.len(), left), (52, 52, 2), "45 overlays, and 7 of the 9 infodecals lie on a world face");
    for decal in decals {
        let k = |name: &str| key(&decal.properties, name).unwrap_or_default();
        assert!(decal.classname == "decal" && k("uv") == "0 0 1 1" && k("width").parse::<f64>().unwrap() >= 192.0, "{:?}", decal.properties);
        assert!(map.output.materials.iter().any(|m| m.name == k("material")), "{} comes with the map's materials", k("material"));
    }
}

#[test]
fn a_player_clip_compiled_to_nodraw_gets_its_name_back() {
    let cube = |top: &str| {
        let planes = [DVec3::X, DVec3::NEG_X, DVec3::Y, DVec3::NEG_Y, DVec3::NEG_Z, DVec3::Z].map(|n| (n, 64.0)).to_vec();
        let sides = (0..6).map(|p| (p, i16::from(p == 5), false)).collect();
        let map = Map { planes, texinfos: vec![texinfo(NODRAW), texinfo(top)], brushes: vec![(0, 6)], sides };
        let mut brush = map.brush(0, DMat3::IDENTITY, DVec3::ZERO).unwrap().0;
        label_playerclip(&mut brush);
        let Brush::Faces(faces) = brush else { panic!() };
        faces.into_iter().map(|f| f.material).collect::<BTreeSet<_>>()
    };
    assert_eq!(cube(NODRAW), BTreeSet::from(["tools/toolsplayerclip".to_string()]));
    assert_eq!(cube("brick/wall"), BTreeSet::from(["brick/wall".to_string(), NODRAW.to_string()]), "a brush with a drawn face stays as it is");
    assert_eq!(cube("tools/toolstrigger").len(), 2, "and so does any other tool brush");
}

/// Game files held in memory, by lowercase path.
struct Memory(HashMap<String, Vec<u8>>);

impl Files for Memory {
    fn read(&self, path: &str) -> Option<Vec<u8>> {
        self.0.get(path).cloned()
    }

    fn read_range(&self, _path: &str, _offset: u64, _length: u64) -> Option<Vec<u8>> {
        None
    }
}

/// A version 7.2 RGBA8888 texture, `side` square, with `data` for its texels.
fn vtf(side: u16, frames: u16, flags: u32, data: &[u8]) -> Vec<u8> {
    let mut v = vec![0u8; 80];
    v[..12].copy_from_slice(b"VTF\0\x07\0\0\0\x02\0\0\0");
    v[12] = 80;
    v[16..18].copy_from_slice(&side.to_le_bytes());
    v[18..20].copy_from_slice(&side.to_le_bytes());
    v[20..24].copy_from_slice(&flags.to_le_bytes());
    v[24..26].copy_from_slice(&frames.to_le_bytes());
    v[26..28].copy_from_slice(&[0xff, 0xff]);
    v[56] = 1;
    v[57..61].copy_from_slice(&u32::MAX.to_le_bytes());
    v[63] = 1;
    v.extend_from_slice(data);
    v
}

#[test]
fn water_faces_carry_the_shader_parameters_sourcegd_sets() {
    // surf_ivory's water, its normal map measured in a smaller texture than pictures it.
    let ivory = "\"Water\"\n{\n\t\"%tooltexture\" \"dev/water_normal\"\n\t\"$abovewater\" 1\n\t\"$reflectamount\" \".3\"\n\t\"Water_DX90\"\n\t{\n\t\t\"$reflecttexture\" \"_rt_WaterReflection\"\n\t\t\"$refractamount\" \"1\"\n\t}\n\t\"$bumpmap\" \"dev/water_dudv\"\n\t\"$normalmap\" \"dev/water_normal\"\n\t\"$envmap\" \"env_cubemap\"\n\t\"$fogcolor\" \"[.05 .05 0]\"\n\t\"$fogstart\" 0\n\t\"$fogend\" 400\n\t\"Proxies\"\n\t{\n\t\t\"AnimatedTexture\"\n\t\t{\n\t\t\t\"animatedtexturevar\" \"$normalmap\"\n\t\t\t\"animatedtextureframerate\" 16.00\n\t\t}\n\t\t\"TextureScroll\"\n\t\t{\n\t\t\t\"texturescrollvar\" \"$bumptransform\"\n\t\t\t\"texturescrollrate\" .01\n\t\t\t\"texturescrollangle\" 45\n\t\t}\n\t}\n}\n";
    let patch = "patch { include \"materials/SURFIVORY/WATER_IVORY.vmt\" replace { \"$envmap\" \"maps/m/c1_2_3\" \"Proxies\" { } } }";
    let still = "Water { $normalmap dev/water_normal $abovewater 0 $forcecheap 1 $reflecttexture _rt_WaterReflection $scroll1 \"[.01 .02 .03]\" $fogcolor \"{255 0 0}\" $bumptransform \"center .5 .5 scale 2 2 rotate 90 translate 0 0\" }";
    let files = Memory(HashMap::from([
        ("materials/surfivory/water_ivory.vmt".to_string(), ivory.as_bytes().to_vec()),
        ("materials/maps/m/surfivory/water_ivory_1_2_3.vmt".to_string(), patch.as_bytes().to_vec()),
        ("materials/nature/still.vmt".to_string(), still.as_bytes().to_vec()),
        ("materials/brick/wall.vmt".to_string(), b"LightmappedGeneric { $basetexture brick/wall }".to_vec()),
        ("materials/dev/water_normal.vtf".to_string(), vtf(256, 29, 0, &[])),
        ("materials/dev/water_dudv.vtf".to_string(), vtf(128, 29, 0, &[])),
        ("materials/maps/m/c1_2_3.vtf".to_string(), vtf(1, 1, 0x4000, &[200; 24])),
    ]));
    let library = valve::Library::new(&[], &files);
    let patched = Texinfo { raw: "maps/m/surfivory/water_ivory_1_2_3".into(), ..texinfo("surfivory/water_ivory") };
    let mut infos = vec![texinfo("brick/wall"), patched, texinfo("nature/still"), texinfo("nature/missing")];
    let pictures = water::shade(&mut infos, &library);
    assert_eq!(pictures.into_iter().collect::<Vec<_>>(), ["dev/water_normal_frames", "maps/m/c1_2_3_panorama"]);
    assert!(infos[0].attrs.is_empty() && infos[3].attrs.is_empty(), "only water is shaded");
    let text = |info: &Texinfo, key: &str| info.attrs.iter().find(|a| a.0 == key).map(|a| a.1.clone());
    let numbers = |info: &Texinfo, key: &str| -> Vec<f64> {
        text(info, key).unwrap_or_else(|| panic!("no {key}")).split(['[', ']', ',', ' ']).filter(|p| !p.is_empty()).map(|p| p.parse().unwrap()).collect()
    };
    let near = |info: &Texinfo, key: &str, want: &[f64]| {
        let got = numbers(info, key);
        assert!(got.len() == want.len() && got.iter().zip(want).all(|(a, b)| (a - b).abs() < 1e-6), "{key}: {got:?}, not {want:?}");
    };
    let ivory = &infos[1];
    assert_eq!(ivory.attrs.first(), Some(&("shader".to_string(), water::SHADER.to_string())));
    assert_eq!(text(ivory, "shader.normal_map").as_deref(), Some("\"dev/water_normal_frames\""));
    assert_eq!(text(ivory, "shader.envmap_panorama").as_deref(), Some("\"maps/m/c1_2_3_panorama\""), "the patch's cubemap, not the material's");
    for key in ["use_scroll", "reflect_scene", "above_water", "use_envmap", "envmap_srgb"] {
        assert_eq!(text(ivory, &format!("shader.{key}")).as_deref(), Some("true"), "{key}");
    }
    assert_eq!(text(ivory, "shader.use_multitexture").as_deref(), Some("false"));
    for (key, want) in [
        ("frame_count", &[29.0][..]),
        ("frame_columns", &[6.0]),
        ("frame_rate", &[16.0]),
        ("scroll_rate", &[0.01 * 0.5f64.sqrt(), 0.01 * 0.5f64.sqrt()]),
        ("scroll_scale", &[1.0]),
        ("base_transform_u", &[1.0, 0.0, 0.0]),
        ("base_transform_v", &[0.0, 1.0, 0.0]),
        ("refract_tint", &[1.0, 1.0, 1.0]),
        ("refract_amount", &[1.0]),
        ("reflect_amount", &[0.3]),
        ("water_fog_color", &[0.003_935_9, 0.003_935_9, 0.0]),
        ("fog_inv_range", &[39.37 / 400.0]),
    ] {
        near(ivory, &format!("shader.{key}"), want);
    }
    assert_eq!((ivory.s, ivory.t), ((DVec3::X * 0.5, 16.0), (DVec3::NEG_Z, -6.0)), "256 texels of picture cover what 128 of $bumpmap did");
    let still = &infos[2];
    for (key, want) in [("above_water", "false"), ("reflect_scene", "false"), ("use_multitexture", "true")] {
        assert_eq!(text(still, &format!("shader.{key}")).as_deref(), Some(want), "{key}");
    }
    for (key, want) in [
        ("frame_count", &[29.0][..]),
        ("frame_rate", &[0.0]),
        ("scroll1", &[0.01, 0.02]),
        ("reflect_amount", &[0.8]),
        ("refract_amount", &[0.0]),
        ("water_fog_color", &[1.0, 0.0, 0.0]),
        ("fog_inv_range", &[0.0]),
        ("base_transform_u", &[0.0, -2.0, 1.5]),
        ("base_transform_v", &[2.0, 0.0, -0.5]),
    ] {
        near(still, &format!("shader.{key}"), want);
    }
    assert!(
        text(still, "shader.use_envmap").is_none() && text(still, "shader.use_scroll").is_none(),
        "what the material leaves out stays at the shader's default"
    );
    assert_eq!(still.s, texinfo("nature/still").s, "a material with no picture keeps its axes");
    assert_eq!(water::picture(&library, "maps/m/c1_2_3_panorama", 64).map(|p| (p.0.0, p.0.1, p.0.2[0])), Some((4, 2, 200)));
    assert!(water::picture(&library, "brick/wall", 64).is_none() && water::picture(&library, "dev/missing_frames", 64).is_none());
}
