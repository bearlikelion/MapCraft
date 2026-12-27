//! Quake entities as the Source entities a SurfsUp port converts, plus the timer zones Quake race and slide maps carry themselves.

use std::collections::{BTreeMap, HashMap};

use glam::DVec3;

use super::bsp::Model;
use crate::key_values::{key, number, vector};
use crate::mapcraft::plugin::types::Entity;
use crate::world::Bounds;

/// A Quake player's box around its origin.
pub(super) const PLAYER: Bounds = (DVec3::new(-16.0, -16.0, -24.0), DVec3::new(16.0, 16.0, 32.0));
/// Teleports put a player's origin this far above their destination.
const TELEPORT_RISE: f64 = 27.0;
/// Fast players cross thinner zones between two ticks.
const ZONE_WIDTH: f64 = 64.0;
/// Player starts in the order a port prefers them.
const STARTS: [&str; 4] = ["info_player_start", "info_player_start2", "info_player_deathmatch", "info_player_coop"];

type Keys = Vec<(String, String)>;

/// An entity to place, and what its brushes come from.
pub(crate) enum Shape {
    Point,
    /// A drawn brush model by its number, where it stands and how opaque it is.
    Drawn {
        model: usize,
        offset: DVec3,
        alpha: f64,
    },
    /// Quake triggers touch by their bounds, whatever their shape.
    Zone(DVec3, DVec3),
}

#[derive(Default)]
pub(crate) struct Entities {
    pub(crate) world: Keys,
    pub(crate) spawn: Option<Entity>,
    pub(crate) list: Vec<(Entity, Shape)>,
    pub(crate) lights: Vec<Entity>,
    /// How many of each class had nothing to become.
    pub(crate) dropped: BTreeMap<String, usize>,
    pub(crate) notes: Vec<String>,
}

fn point(classname: &str, keys: Vec<(&str, String)>) -> Entity {
    let properties = keys.into_iter().map(|(k, v)| (k.to_string(), v)).collect();
    Entity { classname: classname.into(), properties, connections: Vec::new(), brushes: Vec::new() }
}

fn text(v: DVec3) -> String {
    v.to_array().map(number).join(" ")
}

fn value(keys: &Keys, name: &str) -> Option<f64> {
    key(keys, name).and_then(|v| v.split_whitespace().next()).and_then(|v| v.parse::<f64>().ok()).filter(|v| v.is_finite())
}

/// Pitch, yaw and roll, from `angles` or the single `angle`, whose -1 is up and -2 down.
fn angles(keys: &Keys) -> DVec3 {
    match (key(keys, "angles"), value(keys, "angle")) {
        (_, Some(-1.0)) => DVec3::new(-90.0, 0.0, 0.0),
        (_, Some(-2.0)) => DVec3::new(90.0, 0.0, 0.0),
        (Some(all), _) => vector(Some(all)),
        (None, yaw) => DVec3::new(0.0, yaw.unwrap_or(0.0), 0.0),
    }
}

fn forward(angles: DVec3) -> DVec3 {
    let (pitch, yaw) = (angles.x.to_radians(), angles.y.to_radians());
    let v = DVec3::new(pitch.cos() * yaw.cos(), pitch.cos() * yaw.sin(), -pitch.sin());
    // Straight angles leave crumbs of sine behind.
    DVec3::from_array(v.to_array().map(|c| (c * 1e6).round() / 1e6))
}

/// A push that adds its speed when it points up and replaces the player's own when it does not, as SurfsUp's zones do either.
fn push(speed: f64, dir: DVec3, set: bool) -> Entity {
    let mode = if set && dir.z.abs() < 0.5 { "1" } else { "0" };
    point("trigger_push", vec![("speed", number(speed)), ("boost_mode", mode.into()), ("boost_direction", text(dir))])
}

/// Quake's light value as SurfsUp's brightness, 128 for a surface shown as its texture is.
pub(crate) fn brightness(light: f64) -> f64 {
    ((light / 255.0).max(0.0).powf(2.2) * 127.5).min(4096.0).round()
}

/// 0 to 1 or 0 to 255 color keys as 0 to 255.
fn color(keys: &Keys, name: &str) -> String {
    let c = key(keys, name).map_or(DVec3::splat(255.0), |v| vector(Some(v))).max(DVec3::ZERO);
    let c = if c.max_element() <= 1.0 { c * 255.0 } else { c };
    text(c.min(DVec3::splat(255.0)).round())
}

/// The look Quake gives a map: colors shown as they are, and a sun that only lights what the lightmaps do not.
pub(crate) fn environment(world: &Keys) -> Entity {
    let mangle = key(world, "_sun_mangle").map_or(DVec3::new(0.0, -90.0, 0.0), |v| vector(Some(v)));
    let sun = (brightness(value(world, "_sunlight").unwrap_or(0.0)) / 255.0).min(0.6);
    let keys = vec![
        ("angles", text(DVec3::new(-mangle.y, mangle.x, 0.0))),
        ("sun_color", color(world, "_sunlight_color")),
        ("sun_energy", number(sun)),
        ("shadows", "0".into()),
        ("ambient_color", "255 255 255".into()),
        ("ambient_energy", "0.3".into()),
        ("tonemap_mode", "linear".into()),
    ];
    point("light_environment", keys)
}

/// The number a checkpoint's name ends with, which orders it.
fn order(keys: &Keys) -> u32 {
    let name = key(keys, "target").or_else(|| key(keys, "targetname")).unwrap_or_default();
    let digits = name.len() - name.trim_end_matches(|c: char| c.is_ascii_digit()).len();
    name.get(name.len() - digits..).and_then(|d| d.parse().ok()).unwrap_or(u32::MAX)
}

fn zone(classname: &str, keys: Vec<(&str, String)>, (lo, hi): Bounds) -> (Entity, Shape) {
    let grow = ((DVec3::splat(ZONE_WIDTH) - (hi - lo)) / 2.0).max(DVec3::ZERO) * DVec3::new(1.0, 1.0, 0.0);
    (point(classname, keys), Shape::Zone(lo - grow, hi + grow))
}

pub(crate) fn entities(parsed: Vec<Keys>, models: &[Model]) -> Entities {
    let mut out = Entities::default();
    let mut starts: Vec<(usize, DVec3, f64)> = Vec::new();
    // Where a run starts, with the yaw a racer is set down at.
    let mut lines: Vec<(DVec3, Option<f64>)> = Vec::new();
    let mut splits: Vec<(u32, Bounds)> = Vec::new();
    let mut routes: Vec<Keys> = Vec::new();
    let mut markers: Vec<Keys> = Vec::new();
    let (mut still, mut opened, mut lost) = (0, 0, 0);
    let destinations: Vec<String> =
        parsed.iter().filter(|k| key(k, "classname") == Some("info_teleport_destination")).filter_map(|k| Some(key(k, "targetname")?.to_string())).collect();
    let places: HashMap<String, DVec3> = parsed.iter().filter_map(|k| Some((key(k, "targetname")?.to_string(), vector(Some(key(k, "origin")?))))).collect();
    for keys in parsed {
        let class = key(&keys, "classname").unwrap_or_default().to_ascii_lowercase();
        let origin = vector(key(&keys, "origin"));
        let number_of = key(&keys, "model").and_then(|m| m.strip_prefix('*')).and_then(|m| m.parse::<usize>().ok()).filter(|m| *m > 0);
        let model = number_of.and_then(|n| Some((n, models.get(n)?)));
        // Compilers store a model's bounds a unit short on every side.
        let field = model.map(|(_, m)| (m.mins - 1.0 + origin, m.maxs + 1.0 + origin));
        let around = |(lo, hi): Bounds| (origin + lo, origin + hi);
        let name = |k: &'static str| key(&keys, k).map(|v| (k, v.to_string()));
        match (class.as_str(), field) {
            ("worldspawn", _) => out.world = keys,
            (c, _) if STARTS.contains(&c) => starts.push((STARTS.iter().position(|s| *s == c).unwrap_or(0), origin, angles(&keys).y)),
            ("info_teleport_destination", _) => {
                let feet = origin + DVec3::Z * (TELEPORT_RISE + PLAYER.0.z);
                let mut list = vec![("origin", text(feet)), ("angles", text(angles(&keys)))];
                list.extend(name("targetname"));
                out.list.push((point("info_teleport_destination", list), Shape::Point));
            }
            ("trigger_teleport", Some((lo, hi))) => match key(&keys, "target").filter(|t| destinations.iter().any(|d| d == t)) {
                Some(target) => {
                    let list = vec![("target", target.to_string()), ("kill_velocity", "1".into())];
                    out.list.push((point("trigger_teleport", list), Shape::Zone(lo, hi)));
                }
                None => lost += 1,
            },
            ("trigger_hurt", Some((lo, hi))) => {
                out.list.push((point("trigger_hurt", vec![("damage", number(value(&keys, "dmg").unwrap_or(5.0)))]), Shape::Zone(lo, hi)));
            }
            // A push sets a tenth of the speed it gives.
            ("trigger_push", Some((lo, hi))) => {
                let speed = value(&keys, "speed").filter(|s| *s != 0.0).unwrap_or(1000.0) * 10.0;
                out.list.push((push(speed, forward(angles(&keys)), true), Shape::Zone(lo, hi)));
            }
            // Slide's boosts, whose pitch counts up; ones with a top speed only free players who got stuck.
            ("trigger_zip" | "point_zip", _) if value(&keys, "max_health").unwrap_or(0.0) <= 0.0 && (field.is_some() || class == "point_zip") => {
                let dir = forward(angles(&keys)) * DVec3::new(1.0, 1.0, -1.0);
                let (lo, hi) = field.unwrap_or_else(|| around((DVec3::new(-32.0, -32.0, -24.0), DVec3::new(32.0, 32.0, 64.0))));
                out.list.push((push(value(&keys, "health").unwrap_or(0.0), dir, false), Shape::Zone(lo, hi)));
            }
            ("trigger_start", Some(b)) => {
                lines.push(((b.0 + b.1) / 2.0, None));
                out.list.push(zone("zone_start", Vec::new(), b));
            }
            ("point_start", _) => {
                lines.push((origin, None));
                out.list.push(zone("zone_start", Vec::new(), around((DVec3::new(-16.0, -16.0, 0.0), DVec3::new(16.0, 16.0, 56.0)))));
            }
            ("trigger_end", Some(b)) => out.list.push(zone("zone_finish", Vec::new(), b)),
            ("point_end", _) => out.list.push(zone("zone_finish", Vec::new(), around(PLAYER))),
            ("trigger_check", Some(b)) => splits.push((order(&keys), b)),
            ("point_check", _) => splits.push((order(&keys), around(PLAYER))),
            ("race_route_start", _) => routes.push(keys),
            ("race_route_marker", _) => markers.push(keys),
            // One that names a texture lights the faces with it, not the place it stands in.
            (c, None) if (c == "light" || c.starts_with("light_")) && key(&keys, "_surface").is_none_or(str::is_empty) => {
                let light = value(&keys, "light").or_else(|| value(&keys, "_light")).unwrap_or(300.0);
                let mut list = vec![("origin", text(origin)), ("light", number(light))];
                list.extend(["wait", "delay", "_color", "_anglescale", "_deviance", "_sun"].into_iter().filter_map(name));
                let aimed = key(&keys, "target").and_then(|t| places.get(t)).map(|to| (*to - origin).normalize_or_zero()).filter(|d| *d != DVec3::ZERO);
                let toward = aimed.map(|d| ("mangle", text(DVec3::new(d.y.atan2(d.x).to_degrees(), d.z.asin().to_degrees(), 0.0))));
                if let Some(mangle) = toward.or_else(|| name("mangle")) {
                    list.push(mangle);
                    list.extend(["angle", "_softangle"].into_iter().filter_map(name));
                }
                out.lights.push(point("light", list));
            }
            (c, Some(_)) if c.starts_with("func_") => {
                let Some((model, _)) = model else { continue };
                let door = matches!(c, "func_door" | "func_door_secret");
                opened += usize::from(door);
                still += usize::from(matches!(c, "func_plat" | "func_train"));
                let class = if door || c == "func_illusionary" { "func_illusionary" } else { "func_detail" };
                // Zero is what an entity without the key has, and draws opaque.
                let alpha = value(&keys, "alpha").filter(|a| *a > 0.0).unwrap_or(1.0).min(1.0);
                out.list.push((point(class, Vec::new()), Shape::Drawn { model, offset: origin, alpha }));
            }
            _ => *out.dropped.entry(class).or_default() += 1,
        }
    }

    let mut courses: Vec<DVec3> = Vec::new();
    for route in &routes {
        let start = vector(key(route, "origin"));
        if courses.contains(&start) {
            out.notes.push(format!("left out the race route {}, which starts where another does", key(route, "race_route_name").unwrap_or("without a name")));
            continue;
        }
        lines.push((start, value(route, "race_route_start_yaw").or(Some(angles(route).y))));
        let course = vec![("course_id", courses.len().to_string())];
        courses.push(start);
        out.list.push(zone("zone_start", course.clone(), (start + PLAYER.0, start + PLAYER.1)));
        let mut next = key(route, "target");
        let mut passed: Vec<Bounds> = Vec::new();
        while let Some(marker) = next.and_then(|n| markers.iter().find(|m| key(m, "targetname") == Some(n))).filter(|_| passed.len() < markers.len()) {
            let at = vector(key(marker, "origin"));
            let size = vector(key(marker, "size")) / 2.0;
            passed.push(if size == DVec3::ZERO { (at + PLAYER.0, at + PLAYER.1) } else { (at - size, at + size) });
            next = key(marker, "target");
        }
        let Some(finish) = passed.pop() else { continue };
        for (i, b) in passed.into_iter().enumerate() {
            out.list.push(zone("zone_split", [course.clone(), vec![("split_index", i.to_string())]].concat(), b));
        }
        out.list.push(zone("zone_finish", course, finish));
    }
    splits.sort_by_key(|s| s.0);
    out.list.extend(splits.into_iter().enumerate().map(|(i, (_, b))| zone("zone_split", vec![("split_index", i.to_string())], b)));

    // Racers are set down on the route's own start; elsewhere the player start nearest the line is the one the run leaves from.
    let near = |p: DVec3| lines.first().map_or(0.0, |l| l.0.distance_squared(p));
    starts.sort_by(|a, b| if lines.is_empty() { a.0.cmp(&b.0) } else { near(a.1).total_cmp(&near(b.1)) });
    let spawn = lines.first().and_then(|l| Some((l.0, l.1?))).or_else(|| starts.first().map(|s| (s.1, s.2)));
    out.spawn = spawn.map(|(at, yaw)| point("info_player_start", vec![("origin", text(at + DVec3::Z * PLAYER.0.z)), ("angles", text(DVec3::Y * yaw))]));
    for (count, what) in [
        (opened, "doors stay shut and let players through, since nothing moves in the port"),
        (still, "platforms and trains stand where they were built"),
        (lost, "teleports lead nowhere in the original and are left out"),
    ] {
        if count > 0 {
            out.notes.push(format!("{count} {what}"));
        }
    }
    out
}
