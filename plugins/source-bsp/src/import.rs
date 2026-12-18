//! A BSP read into SourceGD's layout: World, Skybox3D, BrushCollision and LadderCollision, SourceEntities, Props, Decals and SourceEnvironment, with one spawn point.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

use glam::{DMat3, DVec3};
use valve::{Files, Library, u16_at};

use crate::bsp::{BRUSHES, BRUSHSIDES, Bsp, DISPINFO, ENTITIES, PAKFILE, PLANES, Tree, texinfos};
use crate::byte_reader::{c_str, f32_at, i16_at, i32_at, index, vec_at};
use crate::disp::{Disps, displacements};
use crate::entity::{Section, environment, is_spawn, prop_passable, section, spawn_of, spawn_point, spawned};
use crate::key_values::{key, parse_entities, rotation, vector};
use crate::light;
use crate::mapcraft::plugin::types::{Brush, Entity, Group, Output};
use crate::material::materials;
use crate::model::static_props;
use crate::overlay;
use crate::sky;
use crate::water;
use crate::world::{
    Bounds, CONTENTS_LADDER, CONTENTS_PLAYERCLIP, MASK_PLAYERSOLID, Map, label_playerclip, owners, pass_through, skybox_bounds, skybox_leaves, unclip, within,
};

/// Groups in SourceGD's order, and whether each starts hidden like its collision bodies.
const GROUPS: [(&str, bool); 8] = [
    ("World", false),
    ("Skybox3D", false),
    ("BrushCollision", true),
    ("LadderCollision", true),
    ("SourceEntities", false),
    ("Props", false),
    ("Decals", false),
    ("SourceEnvironment", false),
];

/// What an import produced, with counts for the log.
pub struct Import<'a> {
    pub output: Output,
    pub world_brushes: usize,
    pub ramps: usize,
    pub entities: usize,
    pub brush_entities: usize,
    pub static_props: usize,
    /// Overlays and static infodecals, each a `decal` entity.
    pub decals: usize,
    pub displacements: usize,
    pub skipped_displacements: usize,
    pub sideways_displacements: usize,
    pub dropped_brushes: usize,
    /// Materials whose texture came from the map's pakfile, from the game's files, or from neither.
    pub textures: (usize, usize, usize),
    pub game_files: bool,
    /// The map's embedded files, a zip, for the full-size pictures and models asked for after the import; part of the file unless it packs them.
    pub pak: Cow<'a, [u8]>,
    pub warnings: Vec<String>,
    /// Worldspawn's key values, as the map's compiler left them.
    pub world: Vec<(String, String)>,
}

/// World keys a port keeps: who made the map and what it was called.
/// The six faces of a Source sky, as suffixes of its name.
pub(crate) const SKY_FACES: [&str; 6] = ["rt", "bk", "lf", "ft", "up", "dn"];
const CREDIT_KEYS: [&str; 2] = ["author", "message"];

/// A `worldspawn` point entity the editor merges into the open map's world: the credits `world` carries and the file the map was ported from.
pub(crate) fn world_entity(world: &[(String, String)], file: &str) -> Entity {
    let mut properties: Vec<(String, String)> = CREDIT_KEYS
        .iter()
        .chain(&["skyname"])
        .filter_map(|&k| key(world, k).map(str::trim).filter(|v| !v.is_empty()).map(|v| (k.to_string(), v.to_string())))
        .collect();
    let stem = file.rsplit_once('.').map_or(file, |s| s.0);
    properties.push(("ported_from".into(), stem.into()));
    properties.extend(game_mode(stem).map(|mode| ("game_mode".into(), mode.into())));
    // Source traces players against whole brushes, so the port collides brush by brush too.
    properties.push(("collision".into(), "convex".into()));
    // SourceGD draws lightmapped faces unlit, at twice their baked light.
    properties.push(("lightmap_mode".into(), "unshaded".into()));
    properties.push(("lightmap_gain".into(), "2".into()));
    properties.push(("texture_blend".into(), "linear".into()));
    Entity { classname: "worldspawn".into(), properties, connections: Vec::new(), brushes: Vec::new() }
}

/// The game mode a movement map's name says it is for, the way SurfsUp reads a name.
pub(crate) fn game_mode(stem: &str) -> Option<&'static str> {
    let name = stem.to_ascii_lowercase();
    let starts = |prefixes: &[&str]| prefixes.iter().any(|p| name.starts_with(p));
    if starts(&["bhop_"]) || name.ends_with("_bhop") {
        Some("bhop")
    } else if starts(&["kz_", "climb_"]) {
        Some("climb")
    } else if starts(&["jump_"]) {
        Some("jump")
    } else if starts(&["strafe_"]) {
        Some("strafe")
    } else {
        starts(&["surf_"]).then_some("surf")
    }
}

fn is_tool(brush: &Brush) -> bool {
    let Brush::Faces(faces) = brush else { return false };
    faces.iter().all(|f| f.material.get(..6).is_some_and(|p| p.eq_ignore_ascii_case("tools/")))
}

pub(crate) fn import<'a>(file: &'a [u8], files: &dyn Files) -> Result<Import<'a>, String> {
    let bsp = Bsp::open(file)?;
    let (mut texinfos, texdata) = texinfos(&bsp)?;
    let mut warnings = Vec::new();
    let pak = bsp.lump(PAKFILE).unwrap_or_else(|e| {
        warnings.push(format!("embedded files: {e}"));
        Cow::Borrowed(&[])
    });
    let library = Library::new(&pak, files);
    let water_pictures = water::shade(&mut texinfos, &library);
    let raw_brushes = bsp.lump(BRUSHES)?;
    let raw_brushes = raw_brushes.as_chunks::<12>().0;
    let map = Map {
        planes: bsp.lump(PLANES)?.as_chunks::<20>().0.iter().map(|r| (vec_at(r, 0), f32_at(r, 12))).collect(),
        texinfos,
        brushes: raw_brushes.iter().map(|r| (index(i32_at(r, 0)), index(i32_at(r, 4)))).collect(),
        sides: bsp.lump(BRUSHSIDES)?.as_chunks::<8>().0.iter().map(|r| (usize::from(u16_at(r, 0)), i16_at(r, 2), r.get(6).is_some_and(|&b| b != 0))).collect(),
    };
    let contents: Vec<i32> = raw_brushes.iter().map(|r| i32_at(r, 8)).collect();
    let tree = Tree::read(&bsp)?;
    let owner = owners(&tree, map.brushes.len());
    let models = tree.heads.len();
    let mut model_brushes = vec![Vec::new(); models];
    for (brush, model) in owner.iter().enumerate() {
        if let Some(list) = model.and_then(|m| model_brushes.get_mut(m)) {
            list.push(brush);
        }
    }

    let text = bsp.lump(ENTITIES)?;
    let parsed = parse_entities(&c_str(&text));
    let camera = parsed.iter().find(|k| key(k, "classname").is_some_and(|c| c.eq_ignore_ascii_case("sky_camera"))).map(|k| vector(key(k, "origin")));
    let sky_leaves = camera.map(|c| skybox_leaves(&bsp, &tree, &map.planes, c)).unwrap_or_default();
    let skybox = skybox_bounds(&tree, &sky_leaves);
    let in_skybox = |b: Bounds| skybox.is_some_and(|s| within(s, b));

    let mut dropped = 0;
    let mut build = |model: usize, rotation: DMat3, origin: DVec3| -> Vec<(usize, Brush, bool, Bounds)> {
        let list = model_brushes.get(model).map_or(&[][..], Vec::as_slice);
        let built: Vec<_> = list
            .iter()
            .filter_map(|&b| map.brush(b, rotation, origin).map(|(brush, surf, bounds)| (b, brush, surf, bounds)))
            .map(|(b, mut brush, surf, bounds)| {
                unclip(&mut brush);
                let contents = contents.get(b).copied().unwrap_or(0);
                if contents & CONTENTS_PLAYERCLIP != 0 {
                    label_playerclip(&mut brush);
                }
                if contents & MASK_PLAYERSOLID == 0 {
                    pass_through(&mut brush);
                }
                (b, brush, surf, bounds)
            })
            .collect();
        dropped += list.len() - built.len();
        built
    };
    let world = build(0, DMat3::IDENTITY, DVec3::ZERO);

    let mut entities: Vec<(Entity, Option<Bounds>)> = Vec::new();
    let mut brush_entities = 0;
    let mut world_keys = Vec::new();
    let named = |k: &[(String, String)], name: &str| key(k, name).map(str::to_ascii_lowercase).filter(|v| !v.is_empty());
    let windows: BTreeSet<String> = parsed
        .iter()
        .filter(|k| key(k, "classname").is_some_and(|c| c.eq_ignore_ascii_case("func_areaportalwindow")))
        .filter_map(|k| named(k, "target"))
        .collect();
    for mut keys in parsed {
        let Some(classname) = key(&keys, "classname").map(str::to_string) else { continue };
        if classname.eq_ignore_ascii_case("worldspawn") {
            world_keys = keys;
            continue;
        }
        let origin = vector(key(&keys, "origin"));
        let model = key(&keys, "model").and_then(|m| m.strip_prefix('*')).and_then(|m| m.parse::<usize>().ok()).filter(|&m| m > 0 && m < models);
        let mut entity_brushes = Vec::new();
        let mut bounds = Some((origin, origin));
        if let Some(model) = model {
            let built = build(model, rotation(vector(key(&keys, "angles"))), origin);
            bounds = built.iter().map(|b| b.3).reduce(|(lo, hi), (a, b)| (lo.min(a), hi.max(b)));
            entity_brushes = built.into_iter().map(|b| b.1).collect();
            keys.retain(|(k, _)| !k.eq_ignore_ascii_case("model"));
            brush_entities += 1;
            let (passable, hidden) = spawned(&classname, &keys, named(&keys, "targetname").is_some_and(|n| windows.contains(&n)));
            keys.extend(passable.then(|| ("collision".into(), "none".into())));
            keys.extend(hidden.then(|| ("visible".into(), "0".into())));
        } else if section(&classname) == Section::Props && prop_passable(&classname, &keys) {
            keys.push(("collision".into(), "none".into()));
        }
        keys.retain(|(k, _)| !k.eq_ignore_ascii_case("classname"));
        entities.push((Entity { classname, properties: keys, connections: Vec::new(), brushes: entity_brushes }, bounds));
    }
    let disps = displacements(&bsp, &map.planes, &map.texinfos).unwrap_or_else(|e| {
        warnings.push(format!("displacements: {e}"));
        Disps::default()
    });
    let mut lighting = light::lighting(&bsp, &map.planes).unwrap_or_else(|e| {
        warnings.push(format!("lighting: {e}"));
        light::Lighting::default()
    });
    let fog = entities.iter().find(|e| e.0.classname.eq_ignore_ascii_case("env_fog_controller")).map(|e| e.0.properties.clone());
    if let Some(sun) = entities.iter_mut().find(|e| e.0.classname.eq_ignore_ascii_case("light_environment")) {
        environment(&mut sun.0.properties, fog.as_deref(), &lighting);
    }
    // Vertex light rides in the lighting blob, so a map without one keeps none.
    let lit = !lighting.faces.is_empty();
    let (props, vertex_light, places) = static_props(&bsp, lighting.hdr, &|file| library.read(file).filter(|_| lit)).unwrap_or_else(|e| {
        warnings.push(e);
        Default::default()
    });
    let sky = sky::sky(&bsp, &tree, &map, &sky_leaves, &places).unwrap_or_else(|e| {
        warnings.push(format!("sky: {e}"));
        None
    });
    // The sky comes after the vertex light, so a blob with a sky always has both.
    if !vertex_light.is_empty() || sky.is_some() {
        light::add_vertex_light(&mut lighting.faces, &vertex_light);
    }
    lighting.faces.extend(sky.into_iter().flatten());
    let static_props = props.len();
    entities.extend(props.into_iter().map(|p| {
        let at = vector(key(&p.properties, "origin"));
        (p, Some((at, at)))
    }));
    let entity_count = entities.len();
    let spawn = spawn_of(&entities.iter().map(|e| e.0.clone()).collect::<Vec<_>>()).map(spawn_point);
    entities.retain(|e| !is_spawn(&e.0.classname));
    let mut decals = Vec::new();
    match overlay::Faces::read(&bsp, &map.planes).and_then(|faces| Ok((overlay::overlays(&bsp, &map.texinfos, &faces)?, faces))) {
        Ok(((found, skewed), faces)) => {
            decals = found;
            if skewed > 0 {
                warnings.push(format!("{skewed} overlays are not rectangles; each came in as the rectangle nearest its shape"));
            }
            let mut sizes: BTreeMap<String, Option<(f64, f64)>> = BTreeMap::new();
            let mut size_of = |material: &str| *sizes.entry(material.to_string()).or_insert_with(|| overlay::decal_size(material, &library));
            entities.retain(|(e, _)| {
                let stamped = if e.classname.eq_ignore_ascii_case("infodecal") { overlay::infodecal(&e.properties, &faces, &mut size_of) } else { Vec::new() };
                let keep = stamped.is_empty();
                decals.extend(stamped);
                keep
            });
        }
        Err(e) => warnings.push(format!("overlays: {e}")),
    }
    let decal_count = decals.len();
    entities.extend(decals.into_iter().map(|(e, bounds)| (e, Some(bounds))));

    let used: BTreeSet<&str> = world
        .iter()
        .map(|b| &b.1)
        .chain(disps.brushes.iter().map(|b| &b.0))
        .chain(entities.iter().flat_map(|e| &e.0.brushes))
        .flat_map(|b| match b {
            Brush::Faces(faces) => faces.as_slice(),
            Brush::Hull(_) => &[],
        })
        .map(|f| f.material.as_str())
        .chain(entities.iter().filter(|e| e.0.classname == overlay::CLASS).filter_map(|e| key(&e.0.properties, "material")))
        .collect();
    let layers: BTreeMap<String, String> = used.iter().filter_map(|m| Some((m.to_string(), library.second_texture(m)?))).collect();
    let sky: Vec<String> =
        key(&world_keys, "skyname").map(|n| SKY_FACES.map(|f| format!("skybox/{}{f}", n.trim().to_ascii_lowercase())).to_vec()).unwrap_or_default();
    let mut used = used;
    used.extend(layers.values().map(String::as_str));
    used.extend(sky.iter().map(String::as_str));
    used.extend(water_pictures.iter().map(String::as_str));
    let (materials, textures) = materials(used, &texdata, &library);

    let (world_brushes, ramps) = (world.len(), world.iter().filter(|b| b.2).count());
    let mut groups: Vec<Group> = GROUPS.iter().map(|&(name, hidden)| Group { name: name.into(), hidden, brushes: Vec::new(), entities: Vec::new() }).collect();
    let at = |name: &str| GROUPS.iter().position(|g| g.0 == name).unwrap_or(0);
    for (index, brush, _, bounds) in world {
        let ladder = contents.get(index).is_some_and(|c| c & CONTENTS_LADDER != 0);
        let name = match () {
            _ if in_skybox(bounds) => "Skybox3D",
            _ if ladder => "LadderCollision",
            _ if is_tool(&brush) => "BrushCollision",
            _ => "World",
        };
        let Some(g) = groups.get_mut(at(name)) else { continue };
        if ladder {
            // VBSP folds each func_ladder into the world; the game climbs only what is one again.
            g.entities.push(Entity { classname: "func_ladder".into(), properties: Vec::new(), connections: Vec::new(), brushes: vec![brush] });
        } else {
            g.brushes.push(brush);
        }
    }
    for (mut brush, bounds) in disps.brushes {
        if let Brush::Faces(faces) = &mut brush {
            for face in faces {
                if let Some(d) = &mut face.disp {
                    d.blend_material = layers.get(&face.material).cloned();
                }
            }
        }
        if let Some(g) = groups.get_mut(at(if in_skybox(bounds) { "Skybox3D" } else { "World" })) {
            g.brushes.push(brush);
        }
    }
    for (entity, bounds) in entities {
        let name = match section(&entity.classname) {
            _ if bounds.is_some_and(in_skybox) => "Skybox3D",
            _ if entity.classname == overlay::CLASS => "Decals",
            Section::Props => "Props",
            Section::Environment => "SourceEnvironment",
            Section::Entities => "SourceEntities",
        };
        if let Some(g) = groups.get_mut(at(name)) {
            g.entities.push(entity);
        }
    }
    groups.retain(|g| !g.brushes.is_empty() || !g.entities.is_empty());
    Ok(Import {
        output: Output { brushes: Vec::new(), entities: spawn.into_iter().collect(), groups, materials, lighting: lighting.faces },
        world_brushes,
        ramps,
        entities: entity_count,
        brush_entities,
        static_props,
        decals: decal_count,
        displacements: bsp.lump_size(DISPINFO) / 176,
        skipped_displacements: disps.skipped,
        sideways_displacements: disps.sideways,
        dropped_brushes: dropped,
        textures,
        game_files: library.has_game_files(),
        pak,
        warnings,
        world: world_keys,
    })
}
