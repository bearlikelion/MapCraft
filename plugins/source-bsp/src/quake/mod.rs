//! Quake BSP maps read into the same layout as Source's: brushes rebuilt from the node tree, the map's own textures, lightmaps and sky, and its entities.

pub(crate) mod bsp;
pub(crate) mod carve;
mod entity;
pub(crate) mod light;
mod material;
#[cfg(test)]
mod tests;
#[allow(dead_code)]
#[path = "../../../quake/src/wad.rs"]
mod wad;

use std::collections::{BTreeMap, HashMap};

use glam::{DMat3, DVec3};

use crate::bsp::NODRAW;
use crate::import::world_entity;
use crate::key_values::{key, parse_entities};
use crate::mapcraft::plugin::types::{Brush, Entity, Face, Group, Output};
use crate::world::{Bounds, area, pass_through, plane_points, tex_axis, v3, windings};
use bsp::{Bsp, EMPTY, LAVA, SKY, SOLID};
use carve::{Drawn, Rebuilt, Tree, clips, rebuild};
use entity::{Shape, entities, environment};
use light::{Glow, lighting};
use material::{CLIP, TRIGGER, Textures, gray, materials, tool};

/// Room around a model for the cells its tree leaves open.
const MARGIN: f64 = 128.0;
/// Luxels a map may hold and still bake as finely as Quake lit it, within what the game takes.
const FINE_LUXELS: usize = 8 << 20;

/// What came of an import: the map, and lines for the log.
pub(crate) struct Import {
    pub(crate) output: Output,
    pub(crate) log: Vec<String>,
}

fn solid(contents: i32) -> bool {
    // Players walk on the sky, which only the drawn tree tells from other solids.
    contents == SOLID || contents == SKY
}

/// The brush its planes bound, each side with what `look` gives for its texture; `None` when they bound nothing.
fn brush(planes: &[(DVec3, f64)], look: impl Fn(usize) -> (String, Option<[(DVec3, f64); 2]>), offset: DVec3) -> Option<Brush> {
    let faces: Vec<Face> = windings(planes)
        .iter()
        .zip(planes)
        .enumerate()
        .filter(|(_, (w, _))| !w.is_empty())
        .map(|(i, (w, &(normal, dist)))| {
            let middle = w.iter().sum::<DVec3>() / w.len() as f64;
            let middle = middle - normal * (normal.dot(middle) - dist) + offset;
            let [a, b, c] = plane_points(normal, middle).map(v3);
            let (material, axes) = look(i);
            let uv = axes.and_then(|[u, v]| tex_axis(DMat3::IDENTITY, offset, u).zip(tex_axis(DMat3::IDENTITY, offset, v)));
            Face { points: (a, b, c), material, uv, attrs: Vec::new(), disp: None }
        })
        .collect();
    (faces.len() >= 4).then_some(Brush::Faces(faces))
}

fn box_brush((lo, hi): Bounds, material: &str) -> Option<Brush> {
    let planes = [(DVec3::X, hi.x), (DVec3::NEG_X, -lo.x), (DVec3::Y, hi.y), (DVec3::NEG_Y, -lo.y), (DVec3::Z, hi.z), (DVec3::NEG_Z, -lo.z)];
    brush(&planes, |_| (material.into(), None), DVec3::ZERO)
}

/// For each texinfo the first that looks the same, since compilers write one per brush side.
fn looks(bsp: &Bsp, textures: &Textures) -> Vec<usize> {
    let mut seen: HashMap<(usize, [i64; 8]), usize> = HashMap::new();
    bsp.texinfos
        .iter()
        .enumerate()
        .map(|(i, t)| {
            let (w, h) = textures.size(t.texture).unwrap_or((16, 16));
            let [(u, a), (v, b)] = t.axes;
            // Offsets a whole texture apart show the same.
            let turn = |offset: f64, size: u32| (offset.rem_euclid(f64::from(size.max(1))) * 16.0).round() as i64 % (i64::from(size.max(1)) * 16);
            let fine = |x: f64| (x * 4e6).round() as i64;
            let id = [fine(u.x), fine(u.y), fine(u.z), turn(a, w), fine(v.x), fine(v.y), fine(v.z), turn(b, h)];
            *seen.entry((t.texture, id)).or_insert(i)
        })
        .collect()
}

pub(crate) fn import(file: &[u8], name: &str, files: &dyn valve::Files) -> Result<Import, String> {
    let bsp = Bsp::open(file)?;
    let textures = Textures::read(&bsp);
    let looks = looks(&bsp, &textures);
    let texture_of = |texinfo: usize| bsp.texinfos.get(texinfo).map_or(usize::MAX, |t| t.texture);
    let mut log = Vec::new();
    let found = entities(parse_entities(&bsp.entities), &bsp.models);

    let mut used: BTreeMap<String, (usize, f64)> = BTreeMap::new();
    let mut sky: BTreeMap<usize, f64> = BTreeMap::new();
    // The brushes of a model by what fills them.
    let mut build = |index: usize, alpha: f64, offset: DVec3| -> Result<Vec<(i32, Brush)>, String> {
        let Some(model) = bsp.models.get(index) else { return Ok(Vec::new()) };
        let tree = Tree::drawn(&bsp, model.heads[0]);
        tree.check()?;
        let faces = bsp.faces.get(model.faces.clone()).unwrap_or_default();
        let drawn: Vec<Drawn> = faces
            .iter()
            .filter(|f| !tool(textures.name(texture_of(f.texinfo))))
            .map(|f| Drawn { key: f.key, normal: f.normal, texture: looks.get(f.texinfo).copied().unwrap_or(f.texinfo), points: &f.points })
            .collect();
        for f in faces.iter().filter(|f| textures.sky(texture_of(f.texinfo))) {
            *sky.entry(texture_of(f.texinfo)).or_default() += area(&f.points);
        }
        let room = (model.mins - MARGIN, model.maxs + MARGIN);
        let listed: Vec<&bsp::ListedBrush> = bsp.brushes.iter().filter(|b| b.model == index).collect();
        let mut rebuilt: Vec<Rebuilt> = Vec::new();
        // The list can leave out liquids.
        let mut liquids: Vec<i32> = tree.contents_used().into_iter().filter(|c| *c != EMPTY && !solid(*c)).collect();
        liquids.retain(|c| !listed.iter().any(|b| b.contents == *c));
        liquids.sort_unstable();
        if listed.is_empty() {
            rebuilt.extend(rebuild(tree, room, &drawn, solid, solid));
        } else {
            rebuilt.extend(listed.into_iter().map(|b| carve::listed(b, &drawn)));
        }
        for contents in liquids {
            rebuilt.extend(rebuild(tree, room, &drawn, |c| c == contents, |c| c == contents || solid(c)));
        }
        rebuilt.extend(carve::sheets(tree, &drawn));
        Ok(rebuilt
            .into_iter()
            .filter_map(|b| {
                let look = |side: usize| match b.textures.get(side).copied().flatten() {
                    Some(t) => (textures.material(texture_of(t), alpha), bsp.texinfos.get(t).map(|t| t.axes)),
                    None => (if b.contents == bsp::CLIP { CLIP } else { NODRAW }.to_string(), None),
                };
                for t in b.textures.iter().flatten().map(|t| texture_of(*t)).filter(|t| !textures.sky(*t)) {
                    used.entry(textures.material(t, alpha)).or_insert((t, alpha));
                }
                let mut brush = brush(&b.planes, look, offset)?;
                if b.contents == EMPTY {
                    pass_through(&mut brush);
                }
                Some((b.contents, brush))
            })
            .collect())
    };

    let mut groups: Vec<Group> = [("World", false), ("Liquids", false), ("Collision", true), ("Entities", false), ("Lights", true)]
        .iter()
        .map(|&(name, hidden)| Group { name: name.into(), hidden, brushes: Vec::new(), entities: Vec::new() })
        .collect();
    let [world, liquids, collision, placed, lights] = groups.as_mut_slice() else { return Err("no groups".into()) };
    // Lava kills in Quake too.
    let mut burning = Vec::new();
    for (contents, mut brush) in build(0, 1.0, DVec3::ZERO)? {
        match contents {
            c if solid(c) || c == EMPTY => world.brushes.push(brush),
            bsp::CLIP => collision.brushes.push(brush),
            _ => {
                if contents == LAVA {
                    burning.extend(shape(&brush));
                }
                pass_through(&mut brush);
                liquids.brushes.push(brush);
            }
        }
    }
    if !burning.is_empty() {
        let properties = vec![("damage".into(), "1000".into()), ("kill_kind".into(), "lava".into())];
        placed.entities.push(Entity { classname: "trigger_hurt".into(), properties, connections: Vec::new(), brushes: burning });
    }
    if let Some(m) = bsp.models.first().filter(|_| bsp.brushes.is_empty()) {
        let hull = Tree::collision(&bsp, m.heads[1]);
        hull.check()?;
        let found = clips(Tree::drawn(&bsp, m.heads[0]), hull, (m.mins - MARGIN, m.maxs + MARGIN), entity::PLAYER, solid);
        collision.brushes.extend(found.iter().filter_map(|planes| brush(planes, |_| (CLIP.into(), None), DVec3::ZERO)));
    }
    let mut offsets = vec![None; bsp.models.len()];
    if let Some(world) = offsets.first_mut() {
        *world = Some(DVec3::ZERO);
    }
    for (mut entity, shape) in found.list {
        match shape {
            Shape::Point => {}
            Shape::Zone(lo, hi) => entity.brushes.extend(box_brush((lo, hi), TRIGGER)),
            Shape::Drawn { model, offset, alpha } => {
                if let Some(slot) = offsets.get_mut(model) {
                    *slot = Some(offset);
                }
                entity.brushes.extend(build(model, alpha, offset)?.into_iter().map(|b| b.1));
                if entity.brushes.is_empty() {
                    continue;
                }
            }
        }
        placed.entities.push(entity);
    }
    lights.entities = found.lights;
    lights.entities.push(environment(&found.world));

    let bright = bsp.lighting.is_empty();
    let (mut lighting, luxels) = lighting(&bsp, &offsets, |texinfo| match texture_of(texinfo) {
        t if textures.sky(t) || tool(textures.name(t)) => Glow::None,
        t if bright || textures.liquid(t) => Glow::Full,
        _ => Glow::Lightmap,
    });
    crate::light::add_vertex_light(&mut lighting, &[]);
    lighting.extend(light::sky(&bsp, |texinfo| textures.sky(texture_of(texinfo))));
    let palette = palette(files);
    if palette.is_none() {
        log.push("textures are gray: set the SDK's Quake folder, the one holding id1, for their colors, then use Refresh Port".into());
    }
    let sky = sky.into_iter().max_by(|a, b| a.1.total_cmp(&b.1)).map(|(t, _)| (t, format!("quake_{}", textures.safe(t))));
    let materials = materials(&textures, &used, sky.as_ref().map(|(t, n)| (*t, n.as_str())), &palette.unwrap_or_else(gray));

    let mut keys = found.world.clone();
    keys.retain(|(k, _)| !k.eq_ignore_ascii_case("skyname"));
    keys.extend(sky.map(|(_, name)| ("skyname".to_string(), name)));
    let mut worldspawn = world_entity(&keys, name);
    worldspawn.properties.extend(world_keys(&found.world, luxels, bright));
    if key(&worldspawn.properties, "game_mode").is_none() {
        // Race and slide maps are run on foot, and SurfsUp's surf mode ends a run at the first floor.
        worldspawn.properties.push(("game_mode".into(), "bhop".into()));
    }
    let count = |g: &Group| g.brushes.len() + g.entities.len();
    log.push(format!(
        "{}: {} world brushes, {} liquid brushes, {} clip brushes, {} entities, {} lights, {} materials",
        bsp.format,
        count(world),
        count(liquids),
        count(collision),
        count(placed),
        count(lights),
        materials.len(),
    ));
    log.extend(found.notes);
    if !found.dropped.is_empty() {
        let list: Vec<String> = found.dropped.iter().map(|(class, n)| format!("{n} {class}")).collect();
        log.push(format!("left out what SurfsUp has nothing for: {}", list.join(", ")));
    }
    groups.retain(|g| !g.brushes.is_empty() || !g.entities.is_empty());
    let entities: Vec<Entity> = found.spawn.into_iter().chain([worldspawn]).collect();
    Ok(Import { output: Output { brushes: Vec::new(), entities, groups, materials, lighting }, log })
}

/// The brush as a trigger's.
fn shape(brush: &Brush) -> Option<Brush> {
    let Brush::Faces(faces) = brush else { return None };
    Some(Brush::Faces(faces.iter().map(|f| Face { material: TRIGGER.into(), uv: None, ..f.clone() }).collect()))
}

/// The world's keys a bake reads, and who made the map when its title says so.
fn world_keys(world: &[(String, String)], luxels: usize, bright: bool) -> Vec<(String, String)> {
    const SAME: [&str; 19] = [
        "_bouncescale",
        "_dirt",
        "_dirtdepth",
        "_dirtscale",
        "_dirtgain",
        "_dirtangle",
        "_range",
        "_anglescale",
        "_sunlight",
        "_sunlight_color",
        "_sunlight_mangle",
        "_sun_mangle",
        "_sunlight_penumbra",
        "_sunlight2",
        "_sunlight2_color",
        "_sunlight_color2",
        "_sunlight3",
        "_sunlight3_color",
        "_sunlight_color3",
    ];
    let text = |k: &str| key(world, k).map(str::trim).filter(|v| !v.is_empty());
    let mut out: Vec<(String, String)> = SAME.iter().filter_map(|k| Some((k.to_string(), text(k)?.to_string()))).collect();
    out.push(("_lightmap_scale".into(), if luxels <= FINE_LUXELS { "16" } else { "32" }.into()));
    // Quake's light tools bounce no light, and no color, unless a map asks.
    out.extend(["_bounce", "_bouncecolorscale"].map(|k| (k.to_string(), text(k).unwrap_or("0").to_string())));
    let value = |k: &str| text(k).and_then(|v| v.parse::<f64>().ok()).filter(|v| *v > 0.0 && v.is_finite());
    // A map without lightmaps shows its textures as they are.
    let least = if bright { Some(255.0) } else { value("light").or_else(|| value("_minlight")).map(|v| v * value("_range").unwrap_or(0.5) * 2.0) };
    if let Some(light) = least {
        out.push(("_minlight".into(), format!("255 255 255 {}", entity::brightness(light))));
    }
    if let (None, Some((_, by))) = (text("author"), text("message").and_then(|m| m.split_once(" by "))) {
        out.push(("author".into(), by.split('(').next().unwrap_or(by).trim().to_string()));
    }
    out
}

struct Palettes<'a>(&'a dyn valve::Files);

impl wad::Files for Palettes<'_> {
    fn read_range(&self, path: &str, offset: u64, length: u64) -> Option<Vec<u8>> {
        self.0.read_range(path, offset, length)
    }

    fn list(&self, _extensions: &[&str]) -> Vec<String> {
        Vec::new()
    }
}

/// Quake's palette from the player's own copy, which no map holds.
fn palette(files: &dyn valve::Files) -> Option<Vec<u8>> {
    wad::palette(&Palettes(files), &["id1/pak0.pak".into()])
}
