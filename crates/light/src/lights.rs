//! Lights read from a map's entities: Source-style `light` and `light_spot`, the Godot-style
//! `light_environment` sun and sky the MapCraft Godot addon builds, and Quake lights and suns as ericw-tools reads them.

use mapcraft_geom::DVec3;
use mapcraft_map::{Entity, Map, NodeKind};

/// Light dimmer than this, in linear units, counts as none when finding a light's reach.
const CUTOFF: f64 = 1.0 / 512.0;

/// The farthest any point light reaches, so a light with no falloff still has a bound.
const MAX_RANGE: f64 = 65_536.0;

/// Suns standing in for each half of Quake's sky dome.
const DOME: u32 = 64;

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Point,
    /// Cosines of the outer and inner half angles, and the falloff exponent between them.
    Spot {
        dir: DVec3,
        cos_outer: f64,
        cos_inner: f64,
        exponent: f64,
    },
    /// `toward` points at the sun; `spread` is the sun's angular radius in radians.
    Sun {
        toward: DVec3,
        spread: f64,
        shadows: bool,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub enum Falloff {
    /// `1 / (c + l d + q d^2)`, Source's attenuation keys.
    Quadratic { c: f64, l: f64, q: f64 },
    /// `1 / (c + l d + q d^2)` fit through the 50% distance, ending at `end` with a fade from `fade` when hard.
    Distances { c: f64, l: f64, q: f64, fade: f64, end: f64, hard: bool },
    /// Full brightness at the light, easing to nothing at `end`, as a light with only a range reads.
    Range { end: f64 },
    /// Quake's straight line from full brightness at the light to nothing at `end`.
    Linear { end: f64 },
    /// EverQuest's `1 / (p + 20 p^2)` with `p = d / end`, capped at 1 and raised to 2.2 since the game adds light in gamma space, ending at `end`.
    EverQuest { end: f64 },
}

impl Falloff {
    /// The light's fraction left at distance `d`.
    pub fn at(&self, d: f64) -> f64 {
        let d = d.max(1.0);
        match *self {
            Falloff::Quadratic { c, l, q } => 1.0 / (c + l * d + q * d * d).max(1e-9),
            Falloff::Range { end } => {
                let t = (d / end.max(1.0)).min(1.0);
                (1.0 - t * t).powi(2)
            }
            Falloff::Linear { end } => (1.0 - d / end.max(1.0)).max(0.0),
            Falloff::EverQuest { end } => {
                let p = d / end.max(1.0);
                if p >= 1.0 { 0.0 } else { (1.0 / (p + 20.0 * p * p)).min(1.0).powf(2.2) }
            }
            Falloff::Distances { c, l, q, fade, end, hard } => {
                if d >= end {
                    return 0.0;
                }
                let f = (1.0 / (c + l * d + q * d * d).max(1e-9)).min(1.0);
                if hard && d > fade {
                    let t = ((d - fade) / (end - fade).max(1e-9)).clamp(0.0, 1.0);
                    f * (1.0 - t * t * t * (t * (t * 6.0 - 15.0) + 10.0))
                } else {
                    f
                }
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Light {
    pub kind: Kind,
    pub pos: DVec3,
    /// Linear color times brightness, already scaled so `falloff` alone dims it.
    pub color: DVec3,
    pub falloff: Falloff,
    /// Beyond this distance the light adds nothing visible.
    pub range: f64,
    /// A `range` the mapper set: the light fades out to nothing there, as Godot's lights do.
    pub cutoff: Option<f64>,
    /// The light's diameter, which softens its shadows; 0 casts hard ones.
    pub size: f64,
    /// A Quake light's `_anglescale`, how much it dims on faces it strikes at an angle. Its color is a lightmap level, which adds up in screen space.
    pub quake: Option<f64>,
}

impl Light {
    /// The light's fraction left at distance `d`, after its range.
    pub fn attenuation(&self, d: f64) -> f64 {
        let window = self.cutoff.map_or(1.0, |r| {
            let t = (d / r.max(1e-9)).powi(4);
            ((1.0 - t).max(0.0)).powi(2)
        });
        self.falloff.at(d) * window
    }

    /// The light's fraction left on a face it strikes at `ndl`, the cosine of its angle.
    pub fn facing(&self, ndl: f64) -> f64 {
        self.quake.map_or(ndl, |scale| 1.0 - scale + scale * ndl)
    }
}

/// Godot's procedural sky as `light_environment` describes it, in linear color.
#[derive(Clone, Debug, PartialEq)]
pub struct Sky {
    pub top: DVec3,
    pub horizon: DVec3,
    pub ground: DVec3,
    pub energy: f64,
}

impl Sky {
    /// The light the sky sends along `-dir`, seen looking along `dir`.
    pub fn radiance(&self, dir: DVec3) -> DVec3 {
        let z = dir.z.clamp(-1.0, 1.0);
        let c = if z >= 0.0 { self.horizon.lerp(self.top, z.sqrt()) } else { self.horizon.lerp(self.ground, (-z).sqrt()) };
        c * self.energy
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lights {
    pub lights: Vec<Light>,
    pub sky: Option<Sky>,
    /// Worldspawn `_minlight`: light no luxel falls below, linear.
    pub minlight: DVec3,
    /// Worldspawn `_minlight_exclude`: materials whose faces take no minlight.
    pub minlight_exclude: Vec<String>,
    /// The game draws the map's faces at twice their lightmap, as ports do.
    pub doubled: bool,
}

impl Lights {
    /// Whether Quake lights light the map, which its `light_environment` then leaves to players and models.
    pub fn quake(&self) -> bool {
        self.lights.iter().any(|l| l.quake.is_some())
    }

    /// The linear light that shows a face as Quake does at lightmap `level`: 1 is its texture as it is, and 2 the brightest a lightmap holds.
    pub fn shown(&self, level: DVec3) -> DVec3 {
        let level = level.max(DVec3::ZERO);
        (level * (2.0 / level.max_element().max(2.0))).powf(2.2) / if self.doubled { 2.0 } else { 1.0 }
    }
}

fn numbers(s: &str) -> Vec<f64> {
    s.split_whitespace().take(8).map_while(|t| t.parse::<f64>().ok().filter(|v| v.is_finite())).collect()
}

fn number(e: &Entity, key: &str) -> Option<f64> {
    numbers(e.get(key)?).first().copied()
}

/// "r g b" in 0 to 255 as linear color.
fn srgb(v: &[f64]) -> Option<DVec3> {
    let &[r, g, b, ..] = v else { return None };
    Some(DVec3::new(r, g, b).clamp(DVec3::ZERO, DVec3::splat(255.0)) / 255.0).map(|c| c.powf(2.2))
}

/// A Quake color key, 0 to 1 or 0 to 255, as fractions of full; white without one.
fn level(e: &Entity, key: &str) -> DVec3 {
    let Some(&[r, g, b, ..]) = e.get(key).map(numbers).as_deref() else { return DVec3::ONE };
    let c = DVec3::new(r, g, b).max(DVec3::ZERO);
    (if c.max_element() > 1.0 { c / 255.0 } else { c }).min(DVec3::ONE)
}

/// Unit vector for a yaw and pitch in degrees; pitch -90 points straight down.
fn aim(yaw: f64, pitch: f64) -> DVec3 {
    let (y, p) = (yaw.to_radians(), pitch.to_radians());
    DVec3::new(p.cos() * y.cos(), p.cos() * y.sin(), p.sin())
}

/// Reads every light in `map`, with warnings for keys that were ignored.
pub fn read(map: &Map) -> (Lights, Vec<String>) {
    let mut out = Lights::default();
    let mut warnings = Vec::new();
    for (_, node) in map.nodes() {
        let NodeKind::Entity(e) = &node.kind else { continue };
        if e.classname == "light_environment" {
            let (sun, sky) = environment(e, &mut warnings);
            out.lights.extend(sun);
            out.sky = Some(sky);
        } else if let Some(l) = entity(e, &mut warnings) {
            out.lights.push(l);
        }
    }
    let world = map.world();
    out.lights.extend(quake_suns(world));
    out.doubled = world.get("lightmap_mode").is_some_and(|m| m.trim().eq_ignore_ascii_case("unshaded"));
    if out.quake() {
        out.sky = None;
        out.lights.retain(|l| l.quake.is_some() || !matches!(l.kind, Kind::Sun { .. }));
        // A light compiler halves its levels unless `_range` says otherwise.
        let range = number(world, "_range").filter(|r| *r > 0.0).unwrap_or(0.5) * 2.0;
        out.lights.iter_mut().filter(|l| l.quake.is_some()).for_each(|l| l.color *= range);
    }
    if let Some(min) = world.get("_minlight").map(numbers) {
        out.minlight = match min.as_slice() {
            [v] => DVec3::splat(v / 255.0),
            v => srgb(v).unwrap_or_default() * v.get(3).map_or(1.0, |b| b / 255.0),
        };
    }
    if let Some(names) = world.get("_minlight_exclude") {
        out.minlight_exclude = names.split([',', ';']).map(str::trim).filter(|n| !n.is_empty()).map(str::to_string).collect();
    }
    (out, warnings)
}

/// The sun and sky of a `light_environment`, read with the Godot addon's keys and defaults.
fn environment(e: &Entity, warnings: &mut Vec<String>) -> (Option<Light>, Sky) {
    let color = |key: &str, default: [f64; 3]| e.get(key).and_then(|s| srgb(&numbers(s))).unwrap_or(DVec3::from_array(default).powf(2.2));
    let bounded = |key: &str, default: f64, max: f64, warnings: &mut Vec<String>| match e.get(key).map(|s| numbers(s).first().copied()) {
        None => default,
        Some(Some(v)) if (0.0..=max).contains(&v) => v,
        Some(_) => {
            warnings.push(format!("light_environment: {key} must be a number from 0 to {max}; using {default}"));
            default
        }
    };
    let angles = numbers(e.get("angles").unwrap_or("50 135 0"));
    let (pitch, yaw) = match angles.as_slice() {
        [p, y, ..] => (*p, *y),
        _ => (50.0, 135.0),
    };
    // Source's `pitch` key counts downward as negative, the opposite of `angles`.
    let pitch = number(e, "pitch").map_or(pitch, |p| -p);
    let energy = bounded("sun_energy", 1.0, 64.0, warnings);
    let spread = (bounded("sun_spread", 0.5, 90.0, warnings) / 2.0).to_radians();
    // Source writes its sun and sky light as "r g b brightness", 255 being full.
    let source = |key: &str| e.get(key).map(numbers).and_then(|v| Some(srgb(&v)? * v.get(3)?.max(0.0) / 255.0));
    let sun = Light {
        kind: Kind::Sun { toward: -aim(yaw, -pitch), spread, shadows: number(e, "shadows").is_none_or(|s| s != 0.0) },
        pos: DVec3::ZERO,
        color: source("_light").unwrap_or(color("sun_color", [1.0, 0.96, 0.9]) * energy),
        falloff: Falloff::Quadratic { c: 1.0, l: 0.0, q: 0.0 },
        range: f64::INFINITY,
        cutoff: None,
        size: 0.0,
        quake: None,
    };
    let sky = match source("_ambient") {
        Some(ambient) => Sky { top: ambient, horizon: ambient, ground: ambient, energy: 1.0 },
        None => Sky {
            top: color("sky_top_color", [0.3, 0.48, 0.75]),
            horizon: color("sky_horizon_color", [0.72, 0.8, 0.88]),
            ground: color("ground_color", [0.2, 0.21, 0.23]),
            energy: bounded("ambient_energy", 1.0, 64.0, warnings),
        },
    };
    (Some(sun).filter(|s| s.color.max_element() > 0.0), sky)
}

/// A sun of Quake lightmap levels.
fn quake_sun(toward: DVec3, color: DVec3, penumbra: f64, anglescale: f64) -> Light {
    Light {
        kind: Kind::Sun { toward, spread: (penumbra.clamp(0.0, 180.0) / 2.0).to_radians(), shadows: true },
        pos: DVec3::ZERO,
        color,
        falloff: Falloff::Quadratic { c: 1.0, l: 0.0, q: 0.0 },
        range: f64::INFINITY,
        cutoff: None,
        size: 0.0,
        quake: Some(anglescale),
    }
}

fn anglescale(e: &Entity) -> f64 {
    number(e, "_anglescale").or_else(|| number(e, "_anglesense")).unwrap_or(0.5).clamp(0.0, 1.0)
}

/// Worldspawn's `_sunlight`, and the domes of light `_sunlight2` shines from above and `_sunlight3` from below.
fn quake_suns(world: &Entity) -> Vec<Light> {
    let scale = anglescale(world);
    let mut out = Vec::new();
    if let Some(sun) = number(world, "_sunlight").filter(|v| *v > 0.0) {
        let mangle = world.get("_sunlight_mangle").or_else(|| world.get("_sun_mangle")).map(numbers).unwrap_or_default();
        let toward = if let [yaw, pitch, ..] = mangle.as_slice() { -aim(*yaw, *pitch) } else { DVec3::Z };
        out.push(quake_sun(toward, level(world, "_sunlight_color") * sun / 255.0, number(world, "_sunlight_penumbra").unwrap_or(0.0), scale));
    }
    for (key, colors, up) in [("_sunlight2", ["_sunlight2_color", "_sunlight_color2"], 1.0), ("_sunlight3", ["_sunlight3_color", "_sunlight_color3"], -1.0)] {
        let Some(dome) = number(world, key).filter(|v| *v > 0.0) else { continue };
        let color = level(world, if world.get(colors[0]).is_some() { colors[0] } else { colors[1] }) * dome / 255.0 / f64::from(DOME);
        out.extend((0..DOME).map(|i| {
            let z = (f64::from(i) + 0.5) / f64::from(DOME);
            // The golden angle spreads the suns evenly.
            let (sin, cos) = (f64::from(i) * 2.399_963).sin_cos();
            let r = (1.0 - z * z).sqrt();
            quake_sun(DVec3::new(r * cos, r * sin, z * up), color, 0.0, scale)
        }));
    }
    out
}

/// A Quake light: `light` is its brightness and, with no `delay`, `light / wait` how far it reaches.
fn quake_light(e: &Entity, pos: DVec3) -> Light {
    let value = number(e, "light").unwrap_or(300.0);
    let wait = number(e, "wait").filter(|w| *w > 0.0).unwrap_or(1.0);
    let color = level(e, "_color") * value / 255.0;
    let mangle = numbers(e.get("mangle").unwrap_or_default());
    let dir = if let [yaw, pitch, ..] = mangle.as_slice() { Some(aim(*yaw, *pitch)) } else { None };
    let deviance = number(e, "_deviance").unwrap_or(0.0).max(0.0);
    if number(e, "_sun").is_some_and(|v| v > 0.0) {
        return quake_sun(-dir.unwrap_or(-DVec3::Z), color, deviance, anglescale(e));
    }
    let unit = wait / 128.0;
    let falloff = match number(e, "delay").unwrap_or(0.0) as i64 {
        1 => Falloff::Quadratic { c: 0.0, l: unit, q: 0.0 },
        2 => Falloff::Quadratic { c: 0.0, l: 0.0, q: unit * unit },
        3 => Falloff::Quadratic { c: 1.0, l: 0.0, q: 0.0 },
        5 => Falloff::Quadratic { c: 1.0, l: 2.0 * unit, q: unit * unit },
        _ => Falloff::Linear { end: value.abs() / wait },
    };
    let kind = dir.map_or(Kind::Point, |dir| {
        let outer = number(e, "angle").filter(|a| *a > 0.0).unwrap_or(40.0).min(180.0) / 2.0;
        let inner = number(e, "_softangle").filter(|a| *a > 0.0).map_or(outer, |a| (a / 2.0).min(outer));
        Kind::Spot { dir, cos_outer: outer.to_radians().cos(), cos_inner: inner.to_radians().cos(), exponent: 1.0 }
    });
    let range = reach(&falloff, color.abs().max_element());
    Light { kind, pos, color, falloff, range, cutoff: None, size: (deviance * 2.0).min(4096.0), quake: Some(anglescale(e)) }
}

/// A Source-style point or spot light: `_light "r g b brightness"`, brightness meaning the light at 100 units,
/// with Godot's `range` and `size`; or a Quake light, whose brightness is in `light`.
pub fn entity(e: &Entity, warnings: &mut Vec<String>) -> Option<Light> {
    let name = e.classname.as_str();
    if name != "light" && name != "light_spot" {
        return None;
    }
    let Some(pos) = e.origin() else {
        warnings.push(format!("{name} has no origin and was skipped"));
        return None;
    };
    if name == "light" && e.get("light").is_some() && e.get("_light").is_none() {
        return Some(quake_light(e, pos));
    }
    let raw = numbers(e.get("_light").unwrap_or("255 255 255 200"));
    let (color, brightness) = match raw.as_slice() {
        [v] => (DVec3::ONE, *v),
        [r, g, b] => (srgb(&[*r, *g, *b])?, 200.0),
        [r, g, b, v, ..] => (srgb(&[*r, *g, *b])?, *v),
        _ => {
            warnings.push(format!("{name} at {pos}: _light must be \"r g b brightness\"; skipped"));
            return None;
        }
    };
    let color = color * brightness.max(0.0) / 255.0;
    let fifty = number(e, "_fifty_percent_distance").filter(|d| *d > 0.0);
    let range = number(e, "range").filter(|r| *r > 0.0).unwrap_or(0.0);
    let everquest = e.get("_falloff") == Some("everquest");
    let (falloff, color) = match fifty {
        _ if everquest && range > 0.0 => (Falloff::EverQuest { end: range }, color),
        Some(d50) => {
            let end = number(e, "_zero_percent_distance").filter(|d| *d > d50).unwrap_or(d50 * 4.0);
            // 1 / falloff runs through 1 at 0, 2 at d50 and 256 at the end, so half the light is left at d50.
            let q = (255.0 * d50 - end) / (end * d50 * (end - d50));
            let l = (1.0 - q * d50 * d50) / d50;
            let hard = number(e, "_hardfalloff").is_some_and(|v| v != 0.0);
            (Falloff::Distances { c: 1.0, l, q, fade: end * 0.75 + d50 * 0.25, end, hard }, color)
        }
        None if range > 0.0 && !["_constant_attn", "_linear_attn"].iter().any(|k| number(e, k).is_some_and(|v| v > 0.0)) => {
            (Falloff::Range { end: range }, color)
        }
        None => {
            let (c, l, q) = (number(e, "_constant_attn").unwrap_or(0.0), number(e, "_linear_attn").unwrap_or(0.0), number(e, "_quadratic_attn").unwrap_or(0.0));
            let (c, l, q) = if c + l + q <= 0.0 { (0.0, 0.0, 1.0) } else { (c.max(0.0), l.max(0.0), q.max(0.0)) };
            // The brightness is what the light gives at 100 units.
            (Falloff::Quadratic { c, l, q }, color * (c + 100.0 * l + 10_000.0 * q))
        }
    };
    let kind = if name == "light_spot" {
        let angles = numbers(e.get("angles").unwrap_or_default());
        let pitch = number(e, "pitch").or(angles.first().copied()).unwrap_or(-90.0);
        let yaw = angles.get(1).copied().unwrap_or(0.0);
        let outer = number(e, "_cone").unwrap_or(45.0).clamp(0.0, 90.0);
        let inner = number(e, "_inner_cone").unwrap_or(30.0).clamp(0.0, outer);
        Kind::Spot {
            dir: aim(yaw, pitch),
            cos_outer: outer.to_radians().cos(),
            cos_inner: inner.to_radians().cos(),
            exponent: number(e, "_exponent").unwrap_or(1.0).max(0.0),
        }
    } else {
        Kind::Point
    };
    // A range-only light already fades out at its range, so it needs no second fade.
    let cutoff = Some(range).filter(|r| *r > 0.0 && !matches!(falloff, Falloff::Range { .. } | Falloff::EverQuest { .. }));
    let range = if range > 0.0 { range } else { reach(&falloff, color.max_element()) };
    let size = number(e, "size").unwrap_or(0.0).clamp(0.0, 4096.0);
    Some(Light { kind, pos, color, falloff, range, cutoff, size, quake: None })
}

/// The distance past which a light of peak `brightness` gives less than [`CUTOFF`].
fn reach(falloff: &Falloff, brightness: f64) -> f64 {
    if let Falloff::Distances { end, .. } | Falloff::Range { end } | Falloff::Linear { end } | Falloff::EverQuest { end } = falloff {
        return *end;
    }
    let (mut lo, mut hi) = (1.0, MAX_RANGE);
    if brightness * falloff.at(hi) >= CUTOFF {
        return hi;
    }
    for _ in 0..48 {
        let mid = (lo + hi) / 2.0;
        if brightness * falloff.at(mid) >= CUTOFF { lo = mid } else { hi = mid }
    }
    hi
}

#[cfg(test)]
mod tests {
    use super::*;

    fn light(keys: &[(&str, &str)]) -> Light {
        let mut e = Entity::new("light");
        e.set("origin", "0 0 0");
        for (k, v) in keys {
            e.set(*k, *v);
        }
        entity(&e, &mut Vec::new()).unwrap()
    }

    #[test]
    fn brightness_is_the_light_at_100_units() {
        let l = light(&[("_light", "255 255 255 255")]);
        assert!((l.color.x * l.falloff.at(100.0) - 1.0).abs() < 1e-9);
        assert!((l.color.x * l.falloff.at(200.0) - 0.25).abs() < 1e-9);
    }

    #[test]
    fn everquest_falloff_matches_the_zones_baked_light() {
        let l = light(&[("_light", "255 255 255 255"), ("range", "40"), ("_falloff", "everquest")]);
        assert!(l.cutoff.is_none());
        assert!((l.attenuation(1.0) - 1.0).abs() < 1e-9);
        // Half the range leaves 1 / 5.5 of the light in gamma space.
        assert!((l.attenuation(20.0).powf(1.0 / 2.2) - 1.0 / 5.5).abs() < 1e-9);
        assert_eq!(l.attenuation(40.0), 0.0);
    }

    #[test]
    fn fifty_percent_distance_halves_the_light() {
        let l = light(&[("_light", "255 255 255 255"), ("_fifty_percent_distance", "300"), ("_zero_percent_distance", "1200")]);
        assert!((l.falloff.at(1.0) - 1.0).abs() < 0.01);
        assert!((l.falloff.at(300.0) - 0.5).abs() < 1e-6);
        assert_eq!(l.falloff.at(1200.0), 0.0);
        assert_eq!(l.range, 1200.0);
    }

    #[test]
    fn reach_ends_where_the_light_fades() {
        let l = light(&[("_light", "255 255 255 255")]);
        assert!(l.range > 1000.0 && l.range < 3000.0, "{}", l.range);
        assert!(l.color.x * l.falloff.at(l.range) < CUTOFF * 1.01);
    }

    #[test]
    fn range_ends_the_light_smoothly() {
        let l = light(&[("_light", "255 255 255 255"), ("range", "2000")]);
        assert_eq!(l.range, 2000.0);
        assert!((l.attenuation(1.0) - 1.0).abs() < 1e-3, "full brightness at the light");
        assert!((l.attenuation(1000.0) - 0.5625).abs() < 1e-9, "halfway keeps over half");
        assert_eq!(l.attenuation(2000.0), 0.0);
    }

    #[test]
    fn a_fifty_percent_distance_with_a_range_keeps_its_curve_and_ends_at_the_range() {
        let l = light(&[("_light", "255 255 255 255"), ("_fifty_percent_distance", "300"), ("range", "500")]);
        assert!((l.falloff.at(300.0) - 0.5).abs() < 1e-6);
        assert_eq!(l.attenuation(500.0), 0.0);
    }

    #[test]
    fn a_source_pitch_points_the_sun_down() {
        let mut e = Entity::new("light_environment");
        e.set("angles", "-44 207 0");
        e.set("pitch", "-44");
        let (sun, _) = environment(&e, &mut Vec::new());
        let Kind::Sun { toward, .. } = sun.unwrap().kind else { panic!() };
        assert!((toward.z - 44f64.to_radians().sin()).abs() < 1e-9, "{toward}");
    }

    #[test]
    fn a_source_sun_keeps_its_color_and_sky_light() {
        let mut e = Entity::new("light_environment");
        e.set("_light", "255 255 0 510");
        e.set("_ambient", "255 0 0 51");
        let (sun, sky) = environment(&e, &mut Vec::new());
        assert_eq!(sun.unwrap().color, DVec3::new(2.0, 2.0, 0.0));
        assert_eq!((sky.top, sky.ground, sky.energy), (DVec3::new(0.2, 0.0, 0.0), DVec3::new(0.2, 0.0, 0.0), 1.0));
    }

    #[test]
    fn sun_points_up_toward_the_sky() {
        let mut e = Entity::new("light_environment");
        e.set("angles", "90 0 0");
        let (sun, _) = environment(&e, &mut Vec::new());
        let Kind::Sun { toward, .. } = sun.unwrap().kind else { panic!() };
        assert!(toward.z > 0.99, "{toward}");
    }

    #[test]
    fn sun_shadows_turn_off_only_at_zero() {
        let shadows = |value: Option<&str>| {
            let mut e = Entity::new("light_environment");
            if let Some(v) = value {
                e.set("shadows", v);
            }
            let (sun, _) = environment(&e, &mut Vec::new());
            matches!(sun.unwrap().kind, Kind::Sun { shadows: true, .. })
        };
        assert_eq!((shadows(None), shadows(Some("1")), shadows(Some("0"))), (true, true, false));
    }
}
