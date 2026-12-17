//! Where each entity goes in the imported tree, and the one spawn point, as in SourceGD's `entity` and SurfsUp's BSP importer.

use crate::key_values::{key, number};
use crate::light::Lighting;
use crate::mapcraft::plugin::types::Entity;

/// Counter-Strike's spawns, all of which give way to one spawn point.
const SPAWN_CLASSNAMES: [&str; 4] = ["info_player_terrorist", "info_player_counterterrorist", "info_player_start", "info_player_deathmatch"];

/// Teleport destination names that mark the map's start, most specific first.
const MAP_START_NAMES: [&str; 17] = [
    "td_mapstart",
    "td_start",
    "map_spawn",
    "mapspawn",
    "mapstart",
    "map_start",
    "mainstart",
    "main_start",
    "s1_start",
    "main dest",
    "main",
    "start",
    "spawn",
    "spawn_guy",
    "spawn_hub",
    "s1",
    "stage1",
];

/// Destination names holding these are bonus or stage starts, not the map's.
const NON_START_TOKENS: [&str; 16] = ["bonus", "stage", "end", "hub", "secret", "filter", "cp", "b1", "b2", "b3", "b4", "b5", "b6", "b7", "b8", "fade"];

/// Entities that set up the sky, sun, fog and lighting, which SourceGD builds into `SourceEnvironment`.
const ENVIRONMENT: [&str; 5] = ["env_sun", "env_fog_controller", "env_tonemap_controller", "shadow_control", "env_skypaint"];

/// Brush entities Source spawns solid, as SourceGD's static and body classes; the SurfsUp entity map builds the same list as static bodies.
const SOLID: [&str; 27] = [
    "func_wall",
    "func_reflective_glass",
    "func_lod",
    "func_plat",
    "func_platrot",
    "func_trackchange",
    "func_trackautochange",
    "func_guntarget",
    "func_water",
    "func_door",
    "func_door_rotating",
    "func_movelinear",
    "func_button",
    "func_rot_button",
    "momentary_rot_button",
    "func_rotating",
    "func_tracktrain",
    "func_train",
    "func_tanktrain",
    "func_brush",
    "func_wall_toggle",
    "func_breakable",
    "func_breakable_surf",
    "func_physbox",
    "func_physbox_multiplayer",
    "func_conveyor",
    "momentary_door",
];

/// Whether a solid brush entity lets players through, and whether it is hidden, when the map starts, as SourceGD's movers spawn it; `window` is a `func_areaportalwindow`'s fade brush.
pub(crate) fn spawned(classname: &str, keys: &[(String, String)], window: bool) -> (bool, bool) {
    let class = classname.to_ascii_lowercase();
    let number = |name: &str| key(keys, name).and_then(|v| v.trim().parse::<i64>().ok()).unwrap_or(0);
    let flag = |bit: i64| number("spawnflags") & bit != 0;
    let (never, always) = (number("Solidity") == 1, number("Solidity") == 2);
    let off = window
        || match class.as_str() {
            "func_brush" => number("StartDisabled") != 0,
            "func_wall_toggle" => flag(1),
            _ => false,
        };
    let passable = match class.as_str() {
        "func_brush" => never || (off && !always),
        "func_lod" => number("Solid") != 0,
        "func_door" | "func_door_rotating" | "func_movelinear" | "momentary_door" | "func_tracktrain" | "func_tanktrain" | "func_train" => flag(8),
        "func_rot_button" => flag(1),
        "func_rotating" => flag(64),
        "func_conveyor" => flag(2),
        _ => off,
    };
    (SOLID.contains(&class.as_str()) && passable, off || number("rendermode") == 10)
}

/// Adds the look SourceGD's `SourceEnvironment` gives a map to its `light_environment`, as keys MapCraft's Godot addon reads; `fog` is the map's `env_fog_controller`.
pub(crate) fn environment(keys: &mut Vec<(String, String)>, fog: Option<&[(String, String)]>, lighting: &Lighting) {
    let numbers = |list: &[(String, String)], name: &str| -> Vec<f64> {
        key(list, name).unwrap_or_default().split_whitespace().filter_map(|v| v.parse().ok()).filter(|v: &f64| v.is_finite()).collect()
    };
    let sun = numbers(keys, "_light");
    let ambient = numbers(keys, "_ambient");
    let peak = lighting.average.max_element();
    // The lightmaps' own hue, since a map's `_ambient` often contradicts what VRAD made of it.
    let hue = if lighting.average.is_finite() && peak >= 0.005 {
        (lighting.average / peak * 255.0).to_array()
    } else {
        [0, 1, 2].map(|k| ambient.get(k).copied().unwrap_or(128.0).clamp(0.0, 255.0))
    };
    let mut set = |name: &str, value: String| keys.push((name.into(), value));
    set("tonemap_mode", "reinhardt".into());
    set("tonemap_exposure", "1.35".into());
    set("tonemap_white", "4".into());
    set("adjustment_enabled", "1".into());
    set("adjustment_saturation", "1.1".into());
    set("ambient_color", hue.map(|c| number(c.round())).join(" "));
    set("ambient_energy", "0.3".into());
    // The sun only fills what the lightmaps do not light, so a bright one must not take over.
    set("sun_energy", number((sun.get(3).copied().unwrap_or(200.0) / 100.0).clamp(0.1, 0.6)));
    set("shadows", "0".into());
    set("shadow_distance", "400".into());
    set("auto_exposure", "1".into());
    if lighting.hdr {
        set("glow_enabled", "1".into());
        set("glow_hdr_threshold", "20".into());
        set("glow_hdr_luminance_cap", "100".into());
        set("glow_intensity", "0.8".into());
    }
    let Some(fog) = fog.filter(|f| key(f, "fogenable").is_some_and(|v| !v.trim().is_empty() && v.trim() != "0")) else { return };
    let meters = |name: &str, default: f64| numbers(fog, name).first().copied().unwrap_or(default) / 39.37;
    let (start, end) = (meters("fogstart", 2000.0).max(0.0), meters("fogend", 8000.0));
    set("fog_enabled", "1".into());
    set("fog_mode", "depth".into());
    set("fog_color", key(fog, "fogcolor").unwrap_or("128 128 128").into());
    set("fog_depth_begin", number(start));
    set("fog_depth_end", number(end.max(start + 1.0)));
    set("fog_density", number(numbers(fog, "fogmaxdensity").first().copied().unwrap_or(1.0).clamp(0.0, 1.0)));
    set("fog_sky_affect", "0".into());
}

/// Whether an entity prop lets players through, as SourceGD's prop builder spawns it.
pub(crate) fn prop_passable(classname: &str, keys: &[(String, String)]) -> bool {
    let number = |name: &str| key(keys, name).and_then(|v| v.trim().parse::<i64>().ok()).unwrap_or(0);
    let flag = |bit: i64| number("spawnflags") & bit != 0;
    match classname.to_ascii_lowercase().as_str() {
        "prop_physics_multiplayer" => true,
        "prop_physics" | "prop_physics_override" => flag(4),
        "prop_door_rotating" => false,
        _ => flag(256) || !matches!(number("solid"), 2 | 6),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Section {
    Entities,
    Props,
    Environment,
}

pub(crate) fn section(classname: &str) -> Section {
    let c = classname.to_ascii_lowercase();
    if c.starts_with("prop_") {
        Section::Props
    } else if c.starts_with("light") || ENVIRONMENT.contains(&c.as_str()) {
        Section::Environment
    } else {
        Section::Entities
    }
}

pub(crate) fn is_spawn(classname: &str) -> bool {
    SPAWN_CLASSNAMES.iter().any(|s| s.eq_ignore_ascii_case(classname))
}

fn name(e: &Entity) -> String {
    key(&e.properties, "targetname").unwrap_or_default().to_ascii_lowercase()
}

/// The map's start: a teleport destination named like one, else the first Counter-Strike spawn.
pub(crate) fn spawn_of(entities: &[Entity]) -> Option<&Entity> {
    let destinations: Vec<&Entity> = entities.iter().filter(|e| e.classname.eq_ignore_ascii_case("info_teleport_destination")).collect();
    let named = MAP_START_NAMES.iter().find_map(|wanted| destinations.iter().find(|e| name(e) == *wanted));
    let fuzzy = || {
        ["start", "spawn"].iter().find_map(|token| {
            destinations.iter().find(|e| {
                let n = name(e);
                n.contains(token) && !NON_START_TOKENS.iter().any(|t| n.contains(t))
            })
        })
    };
    named.or_else(fuzzy).copied().or_else(|| entities.iter().find(|e| is_spawn(&e.classname)))
}

/// One `info_player_start` where `at` stands, facing its yaw.
pub(crate) fn spawn_point(at: &Entity) -> Entity {
    let yaw = key(&at.properties, "angles").and_then(|a| a.split_whitespace().nth(1)).unwrap_or("0");
    Entity {
        classname: "info_player_start".into(),
        properties: vec![("origin".into(), key(&at.properties, "origin").unwrap_or("0 0 0").into()), ("angles".into(), format!("0 {yaw} 0"))],
        connections: Vec::new(),
        brushes: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entity(classname: &str, keys: &[(&str, &str)]) -> Entity {
        Entity {
            classname: classname.into(),
            properties: keys.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(),
            connections: Vec::new(),
            brushes: Vec::new(),
        }
    }

    #[test]
    fn brush_entities_spawn_as_source_starts_them() {
        let keys = |list: &[(&str, &str)]| list.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect::<Vec<_>>();
        assert_eq!(spawned("func_brush", &[], false), (false, false));
        assert_eq!(spawned("func_brush", &keys(&[("Solidity", "1")]), false), (true, false));
        assert_eq!(spawned("func_brush", &keys(&[("StartDisabled", "1")]), false), (true, true));
        assert_eq!(spawned("func_brush", &keys(&[("StartDisabled", "1"), ("Solidity", "2")]), false), (false, true));
        assert_eq!(spawned("func_door", &keys(&[("spawnflags", "8")]), false), (true, false));
        assert_eq!(spawned("func_rotating", &keys(&[("spawnflags", "65")]), false), (true, false));
        assert_eq!(spawned("func_wall", &keys(&[("rendermode", "10")]), false), (false, true));
        assert_eq!(spawned("func_wall", &[], true), (true, true), "an areaportal window's fade brush");
        assert_eq!(spawned("func_illusionary", &[], false), (false, false));
        assert_eq!(spawned("trigger_teleport", &[], false), (false, false), "only solid classes are marked");
        assert!(prop_passable("prop_dynamic", &[]), "no solid key is not solid");
        assert!(!prop_passable("prop_dynamic", &keys(&[("solid", "6")])));
        assert!(prop_passable("prop_dynamic", &keys(&[("solid", "6"), ("spawnflags", "256")])));
        assert!(prop_passable("prop_physics_multiplayer", &keys(&[("solid", "6")])));
        assert!(!prop_passable("prop_physics", &[]) && prop_passable("prop_physics", &keys(&[("spawnflags", "4")])));
    }

    #[test]
    fn the_sun_carries_sourcegds_look() {
        let mut sun = vec![("_light".to_string(), "255 255 140 250".to_string()), ("_ambient".to_string(), "255 174 94 60".to_string())];
        let fog = [("fogenable".to_string(), "1".to_string()), ("fogstart".to_string(), "393.7".to_string()), ("fogend".to_string(), "3937".to_string())];
        environment(&mut sun, Some(&fog), &Lighting { faces: Vec::new(), hdr: false, average: glam::DVec3::new(0.5, 0.25, 0.125) });
        let got = |name: &str| key(&sun, name).map(str::to_string);
        assert_eq!(got("ambient_color").as_deref(), Some("255 128 64"), "the lightmaps' hue, not _ambient's");
        assert_eq!((got("sun_energy").as_deref(), got("tonemap_mode").as_deref(), got("glow_enabled")), (Some("0.6"), Some("reinhardt"), None));
        assert_eq!(got("shadows").as_deref(), Some("0"), "the sun's shadows start off");
        assert_eq!((got("fog_depth_begin").as_deref(), got("fog_depth_end").as_deref()), (Some("10"), Some("100")));
        let mut dark = vec![("_ambient".to_string(), "10 20 30 5".to_string())];
        environment(&mut dark, None, &Lighting::default());
        assert_eq!((key(&dark, "ambient_color"), key(&dark, "fog_enabled")), (Some("10 20 30"), None));
    }

    #[test]
    fn picks_one_spawn() {
        let ct = entity("info_player_counterterrorist", &[("origin", "1 2 3"), ("angles", "0 90 0")]);
        let bonus = entity("info_teleport_destination", &[("targetname", "bonus_start"), ("origin", "9 9 9")]);
        let start = entity("info_teleport_destination", &[("targetname", "s1_start"), ("origin", "4 5 6")]);
        let mapstart = entity("info_teleport_destination", &[("targetname", "TD_MapStart"), ("origin", "7 8 9")]);
        let origin = |list: &[Entity]| spawn_of(list).and_then(|e| key(&e.properties, "origin")).map(str::to_string);
        assert_eq!(origin(&[ct.clone(), bonus.clone()]).as_deref(), Some("1 2 3"), "bonus starts are not the map's");
        assert_eq!(origin(&[ct.clone(), bonus, start.clone(), mapstart]).as_deref(), Some("7 8 9"));
        assert_eq!(origin(&[ct.clone(), start]).as_deref(), Some("4 5 6"));
        let point = spawn_point(&ct);
        assert_eq!(
            (point.classname.as_str(), key(&point.properties, "origin"), key(&point.properties, "angles")),
            ("info_player_start", Some("1 2 3"), Some("0 90 0"))
        );
    }
}
