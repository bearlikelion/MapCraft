//! A Serious Sam HD world (`.wld`) read into groups: level architecture as brushes, moving parts as brush
//! entities, other models as props, lights, and every other entity as a point entity with its settings.

use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;

use glam::{DMat3, DQuat, DVec2, DVec3, EulerRot};

use crate::gro::{Files, Game};
use crate::mapcraft::plugin::types::{BlendRole, Brush, Entity, Face, Group, Image, MaterialInfo, Output, TexAxis, Vec3};
use crate::merge::{Tri, merge};
use crate::mesh::{Surface, file_surfaces, model_surfaces};
use crate::meta::{Meta, Value};
use crate::names;
use crate::tex;

/// Map units per engine meter: MapCraft's inch.
pub const UNITS: f64 = 39.37;
/// How far each surface's brush reaches behind it.
const DEPTH: f64 = 4.0;
/// Triangles thinner than this are slivers that make no brush.
const MIN_HEIGHT: f64 = 0.1;
/// Each brush takes a few KB of plugin memory on its way to the editor; past this, level models come in as props.
const MAX_BRUSHES: usize = 80_000;
/// Pixels across the previews an import carries; the editor asks for the full pictures when it draws them.
const PREVIEW: u32 = 64;
/// Square inches a level model's polygons must average to come in as brushes; finer models are decoration and come in as props.
const COARSE: f64 = 0.25 * UNITS * UNITS;
/// Parents a placement may be relative to.
const MAX_PARENTS: usize = 64;
const MAX_KEYS: usize = 64;
/// Units per texel of an axis the texture does not change along.
const FLAT_SCALE: f64 = 2.0e6;
pub const UNTEXTURED: &str = "serious/untextured";
pub const TRIGGER: &str = "serious/trigger";
/// The game's own files start here; material names leave it out.
pub const CONTENT: &str = "content/serioussamhd/";

pub struct Imported {
    pub output: Output,
    pub log: Vec<String>,
}

/// Engine space (meters, Y up, right-handed) to map space (inches, Z up).
pub fn to_map(p: DVec3) -> DVec3 {
    DVec3::new(p.x, -p.z, p.y) * UNITS
}

fn basis() -> DMat3 {
    DMat3::from_cols(DVec3::X, DVec3::Z, -DVec3::Y)
}

#[derive(Clone, Copy)]
struct Place {
    rot: DQuat,
    pos: DVec3,
}

impl Place {
    fn then(self, local: Place) -> Place {
        Place { rot: self.rot * local.rot, pos: self.pos + self.rot * local.pos }
    }

    /// The rotation in map space.
    fn map_rotation(self) -> DMat3 {
        basis() * DMat3::from_quat(self.rot) * basis().transpose()
    }
}

fn place(v: &Value) -> Option<Place> {
    let m = v.members();
    let q = m.first()?.1.floats();
    let t = m.get(1)?.1.floats();
    let (&[x, y, z, w], &[tx, ty, tz]) = (q.as_slice(), t.as_slice()) else { return None };
    let rot = DQuat::from_xyzw(x, y, z, w);
    let rot = if rot.length() > 1e-6 && rot.is_finite() { rot.normalize() } else { DQuat::IDENTITY };
    let pos = DVec3::new(tx, ty, tz);
    pos.is_finite().then_some(Place { rot, pos })
}

fn v3(p: DVec3) -> Vec3 {
    Vec3 { x: p.x, y: p.y, z: p.z }
}

fn fmt(v: f64) -> String {
    let r = (v * 1000.0).round() / 1000.0;
    if r == 0.0 { "0".into() } else { r.to_string() }
}

fn fmt3(p: DVec3) -> String {
    format!("{} {} {}", fmt(p.x), fmt(p.y), fmt(p.z))
}

/// `pitch yaw roll` in MapCraft's order, from a map space rotation.
fn angles(m: DMat3) -> String {
    let (yaw, pitch, roll) = DQuat::from_mat3(&m).normalize().to_euler(EulerRot::ZYX);
    format!("{} {} {}", fmt(pitch.to_degrees()), fmt(yaw.to_degrees()), fmt(roll.to_degrees()))
}

/// A face on the plane through `at` facing `normal`, its points clockwise seen from outside.
fn face(normal: DVec3, at: DVec3, material: &str, uv: Option<(TexAxis, TexAxis)>) -> Face {
    let a = normal.abs();
    let up = if a.z > a.x && a.z > a.y { DVec3::X } else { DVec3::Z };
    let up = (up - normal * up.dot(normal)).normalize_or_zero();
    let right = up.cross(normal);
    Face { points: (v3(at + right * 64.0), v3(at), v3(at + up * 64.0)), material: material.to_string(), uv, attrs: Vec::new(), disp: None }
}

/// A convex polygon pushed `DEPTH` back into a slab: the surface itself, its back and a side per edge.
fn slab(points: &[DVec3], normal: DVec3, material: &str, uv: Option<(TexAxis, TexAxis)>) -> Option<Brush> {
    let first = *points.first()?;
    let mut faces = vec![face(normal, first, material, uv), face(-normal, first - normal * DEPTH, material, None)];
    for (&p, &q) in points.iter().zip(points.iter().cycle().skip(1)) {
        faces.push(face((q - p).cross(normal).try_normalize()?, p, material, None));
    }
    Some(Brush::Faces(faces))
}

/// Valve220 axes that put texel `uv[i]` at `p[i]`; `None` for a degenerate triangle.
fn tex_axes(p: [DVec3; 3], uv: [DVec2; 3]) -> Option<(TexAxis, TexAxis)> {
    let (e1, e2) = (p[1] - p[0], p[2] - p[0]);
    let (a, b, c) = (e1.dot(e1), e1.dot(e2), e2.dot(e2));
    let det = a * c - b * b;
    if det.abs() < 1e-12 {
        return None;
    }
    let (d1, d2) = (uv[1] - uv[0], uv[2] - uv[0]);
    let gradient = |d1: f64, d2: f64| e1 * ((c * d1 - b * d2) / det) + e2 * ((a * d2 - b * d1) / det);
    let (gu, gv) = (gradient(d1.x, d2.x), gradient(d1.y, d2.y));
    let normal = e1.cross(e2).normalize();
    let axis = |g: DVec3, other: DVec3, at: f64| {
        let len = g.length();
        if len > 1e-9 && len.is_finite() {
            return TexAxis { axis: v3(g / len), offset: at - g.dot(p[0]), scale: 1.0 / len };
        }
        let along = normal.cross(other).try_normalize().unwrap_or_else(|| e1.normalize());
        TexAxis { axis: v3(along), offset: at - along.dot(p[0]) / FLAT_SCALE, scale: FLAT_SCALE }
    };
    Some((axis(gu, gv, uv[0].x), axis(gv, gu, uv[0].y)))
}

fn height(p: [DVec3; 3]) -> f64 {
    let longest = (p[1] - p[0]).length().max((p[2] - p[1]).length()).max((p[0] - p[2]).length());
    if longest > 0.0 { (p[1] - p[0]).cross(p[2] - p[0]).length() / longest } else { 0.0 }
}

/// Newell's normal of a polygon.
fn area(points: &[DVec3]) -> f64 {
    let Some(&first) = points.first() else { return 0.0 };
    points.windows(2).skip(1).map(|w| (w[0] - first).cross(w[1] - first).length() / 2.0).sum()
}

/// Whether a model's polygons are big enough on average to be architecture.
fn coarse(polys: &[Poly]) -> bool {
    !polys.is_empty() && polys.iter().map(|p| area(&p.points)).sum::<f64>() / polys.len() as f64 >= COARSE
}

fn newell(points: &[DVec3]) -> DVec3 {
    let mut n = DVec3::ZERO;
    for (p, q) in points.iter().zip(points.iter().cycle().skip(1)) {
        n += DVec3::new((p.y - q.y) * (p.z + q.z), (p.z - q.z) * (p.x + q.x), (p.x - q.x) * (p.y + q.y));
    }
    n.normalize_or_zero()
}

/// The part of a texture's path a material is named by: `Textures/Levels/Karnak/Wall_04g_CM`.
pub fn material_name(path: &str) -> String {
    let p = path.replace('\\', "/");
    let p = if p.to_ascii_lowercase().starts_with(CONTENT) { p.get(CONTENT.len()..).unwrap_or(&p).to_string() } else { p };
    p.strip_suffix(".tex").or_else(|| p.strip_suffix(".TEX")).unwrap_or(&p).to_string()
}

/// The texture path a material name came from.
pub fn texture_path(name: &str) -> String {
    format!("{CONTENT}{name}.tex")
}

pub fn material_info(name: String, p: tex::Picture) -> MaterialInfo {
    let folder = name.rsplit_once('/').map(|(f, _)| f.to_string());
    MaterialInfo {
        color: Some(p.average()),
        size: Some(p.full),
        pixels: Some(Image { width: p.width, height: p.height, rgba: p.rgba }),
        name,
        folder,
        image: None,
        pbr: None,
        uv_scale: None,
        pixelated: false,
        blend: BlendRole::Layer,
    }
}

fn plain(name: &str, color: (u8, u8, u8)) -> MaterialInfo {
    MaterialInfo {
        name: name.into(),
        folder: Some("serious".into()),
        image: None,
        color: Some(color),
        pixels: None,
        size: None,
        pbr: None,
        uv_scale: None,
        pixelated: false,
        blend: BlendRole::Unblendable,
    }
}

/// A merged polygon of a model in map axes and units but the model's own place, with the triangle its mapping came from.
struct Poly {
    points: Vec<DVec3>,
    seed: [DVec3; 3],
    texels: [DVec2; 3],
    mapped: bool,
    material: String,
}

struct Importer<'f> {
    files: &'f dyn Files,
    game: &'f Game,
    materials: BTreeMap<String, Option<(String, DVec2)>>,
    infos: Vec<MaterialInfo>,
    models: HashMap<String, Rc<Vec<Poly>>>,
    log: Vec<String>,
    brushes: usize,
    over: usize,
    triangles: usize,
}

impl Importer<'_> {
    fn read(&self, path: &str) -> Option<Vec<u8>> {
        self.game.read(self.files, path)
    }

    /// The material for a texture and its size in texels, reading the texture the first time.
    fn material(&mut self, path: &str) -> Option<(String, DVec2)> {
        let key = path.to_ascii_lowercase();
        if let Some(m) = self.materials.get(&key) {
            return m.clone();
        }
        let found = self.read(path).ok_or_else(|| format!("{path} is not in the game's archives")).and_then(|d| tex::decode(&d, PREVIEW));
        let out = match found {
            Ok(p) => {
                let name = material_name(path);
                let size = DVec2::new(p.full.0.into(), p.full.1.into());
                self.infos.push(material_info(name.clone(), p));
                Some((name, size))
            }
            Err(e) => {
                self.log.push(format!("{path}: {e}"));
                None
            }
        };
        self.materials.insert(key, out.clone());
        out
    }

    fn polys(&mut self, surfaces: Vec<Surface>, material: Option<&str>) -> Vec<Poly> {
        let mut tris: Vec<Tri<()>> = Vec::new();
        for s in surfaces {
            let found = match material {
                Some(_) => None,
                None => s.texture.as_deref().and_then(|t| self.material(t)),
            };
            let (name, size) = match (material, found) {
                (Some(m), _) => (m.to_string(), DVec2::ZERO),
                (None, Some(f)) => f,
                (None, None) => (UNTEXTURED.to_string(), DVec2::ZERO),
            };
            for t in &s.triangles {
                let Some(p) = t
                    .iter()
                    .map(|&i| s.positions.get(i as usize).map(|v| to_map(DVec3::new(v[0].into(), v[1].into(), v[2].into()))))
                    .collect::<Option<Vec<_>>>()
                else {
                    continue;
                };
                let p = [p[0], p[1], p[2]];
                if !p.iter().all(|v| v.is_finite()) || height(p) < MIN_HEIGHT {
                    continue;
                }
                let normal = (p[1] - p[0]).cross(p[2] - p[0]).normalize();
                let texels = t.map(|i| s.uvs.get(i as usize).map_or(DVec2::ZERO, |&[u, v]| DVec2::new(u.into(), v.into()) * size));
                let uv = (size != DVec2::ZERO).then(|| tex_axes(p, texels)).flatten();
                tris.push(Tri { points: p, normal, material: name.clone(), kind: (), uv, texels, size });
            }
        }
        self.triangles += tris.len();
        merge(&tris)
            .into_iter()
            .filter_map(|p| {
                let seed = tris.get(p.seed)?;
                Some(Poly { points: p.points, seed: seed.points, texels: seed.texels, mapped: seed.uv.is_some(), material: seed.material.clone() })
            })
            .collect()
    }

    /// A model's polygons, from its `.mdl` or from a configuration inside the world.
    fn model(&mut self, world: &Meta, id: u32, material: Option<&str>) -> Rc<Vec<Poly>> {
        let file = world.file_of(id).map(str::to_string);
        let key = format!("{}|{}", file.as_deref().map_or_else(|| format!("#{id}"), str::to_ascii_lowercase), material.unwrap_or(""));
        if let Some(p) = self.models.get(&key) {
            return p.clone();
        }
        let surfaces = {
            let game = self.game;
            let files = self.files;
            let read = |p: &str| game.read(files, p);
            match &file {
                Some(f) => match self.read(f).ok_or_else(|| format!("{f} is not in the game's archives")).and_then(|d| file_surfaces(&d, &read)) {
                    Ok(s) => s,
                    Err(e) => {
                        self.log.push(format!("{f}: {e}"));
                        Vec::new()
                    }
                },
                None => model_surfaces(world, id, &read),
            }
        };
        let polys = Rc::new(self.polys(surfaces, material));
        self.models.insert(key, polys.clone());
        polys
    }

    /// The model's polygons placed in the world as slabs.
    fn brushes(&mut self, polys: &[Poly], at: Place, scale: DVec3) -> Vec<Brush> {
        let m = at.map_rotation() * DMat3::from_diagonal(DVec3::new(scale.x, scale.z, scale.y));
        let t = to_map(at.pos);
        let flip = m.determinant() < 0.0;
        let mut out = Vec::with_capacity(polys.len());
        for p in polys {
            let mut points: Vec<DVec3> = p.points.iter().map(|x| m * *x + t).collect();
            if flip {
                points.reverse();
            }
            let normal = newell(&points);
            if normal == DVec3::ZERO {
                continue;
            }
            let uv = if p.mapped { tex_axes(p.seed.map(|x| m * x + t), p.texels) } else { None };
            out.extend(slab(&points, normal, &p.material, uv));
        }
        self.brushes += out.len();
        out
    }
}

/// Where a record's members point: other records by their target names, other files by path.
fn value_text(v: &Value, meta: &Meta, names: &HashMap<u32, String>) -> Option<String> {
    match v {
        Value::Int(i) => Some(i.to_string()),
        Value::Float(f) => f.is_finite().then(|| fmt(*f)),
        Value::Text(s) => (!s.is_empty()).then(|| s.clone()),
        Value::Ref(_) => {
            let id = v.id()?;
            names.get(&id).cloned().or_else(|| meta.file_of(id).map(|f| f.to_string()))
        }
        Value::Struct(_) => {
            let f = v.floats();
            (!f.is_empty() && f.len() <= 4 && f.len() == v.members().len()).then(|| f.iter().map(|x| fmt(*x)).collect::<Vec<_>>().join(" "))
        }
        _ => None,
    }
}

/// Members every record shares, written as the entity's origin, angles and name instead.
fn shared(member: &str) -> bool {
    ["CEntityProperties.", "CBaseProperties.", "SBaseProperties."].iter().any(|p| member.starts_with(p))
}

fn family(class: &str) -> &'static str {
    let class = class.to_ascii_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| class.contains(&w.to_ascii_lowercase()));
    match () {
        _ if has(&["Light"]) => "Lights",
        _ if has(&["Item"]) => "Items",
        _ if has(&["Character", "Puppet", "Spawner", "Enemy"]) => "Enemies",
        _ if has(&["Marker"]) => "Markers",
        _ if has(&[
            "Trigger",
            "TouchField",
            "Door",
            "Switch",
            "Teleport",
            "Counter",
            "Copier",
            "Damager",
            "Watch",
            "Message",
            "Music",
            "Voice",
            "Camera",
            "Script",
            "WorldLink",
            "Event",
        ]) =>
        {
            "Logic"
        }
        _ => "Other",
    }
}

/// The characters a spawner makes: `template` names their template entities and `enemy` their puppet files, such as `Kleer`.
fn spawns(rec: &Value, meta: &Meta, decoded: &HashMap<u32, Value>, names: &HashMap<u32, String>) -> Vec<(String, String)> {
    let provider = rec.get("SMultiSpawnerProperties.2").and_then(Value::id).and_then(|p| meta.object(p));
    let weighted = provider.as_ref().and_then(|p| p.get("CSpawnTemplateProvider.1")).map(Value::list).unwrap_or_default();
    let (mut templates, mut enemies) = (Vec::new(), Vec::new());
    for w in weighted.iter().filter_map(Value::id).filter_map(|w| meta.object(w)).take(MAX_KEYS) {
        let Some(t) = w.get("CWeightedSpawnTemplate.2").and_then(Value::id) else { continue };
        let own = if decoded.contains_key(&t) { None } else { meta.object(t) };
        let Some(template) = decoded.get(&t).or(own.as_ref()) else { continue };
        templates.extend(names.get(&t).cloned().or_else(|| template.get("CEntityProperties.4").and_then(Value::text).map(str::to_string)));
        let puppet = template.members().iter().find(|(k, _)| k.ends_with("pppPuppetParams")).and_then(|(_, p)| p.id());
        if let Some(file) = puppet.and_then(|p| meta.file_of(p)) {
            let stem = file.rsplit('/').next().unwrap_or(file);
            enemies.push(stem.rsplit_once('.').map_or(stem, |(s, _)| s).to_string());
        }
    }
    [("template", templates), ("enemy", enemies)].into_iter().filter(|(_, v)| !v.is_empty()).map(|(k, v)| (k.to_string(), v.join(", "))).collect()
}

fn color255(c: &[f64]) -> (String, f64) {
    let max = c.iter().copied().fold(0.0f64, f64::max);
    if max <= 0.0 || c.len() < 3 {
        return ("0 0 0".into(), 0.0);
    }
    let rgb: Vec<String> = c.iter().take(3).map(|v| ((v / max) * 255.0).round().clamp(0.0, 255.0).to_string()).collect();
    (rgb.join(" "), max)
}

/// Degrees `(pitch up, yaw)` of a direction in map space.
fn aim(d: DVec3) -> (f64, f64) {
    let d = d.normalize_or_zero();
    (d.z.clamp(-1.0, 1.0).asin().to_degrees(), d.y.atan2(d.x).to_degrees())
}

pub fn import(name: &str, data: &[u8], files: &dyn Files) -> Result<Imported, String> {
    let meta = Meta::parse(data)?;
    let game = Game::open(files);
    let mut imp = Importer {
        files,
        game: &game,
        materials: BTreeMap::new(),
        infos: Vec::new(),
        models: HashMap::new(),
        log: game.problems.clone(),
        brushes: 0,
        over: 0,
        triangles: 0,
    };
    if game.is_empty() {
        imp.log.push(format!("{name}: the game's archives were not found, so models and textures are left out; set the SDK's Serious Sam HD folder"));
    }
    let world_id = *meta.of_class("CWorld").first().ok_or("holds no world")?;
    let world = meta.object(world_id).ok_or("has a damaged world")?;
    let records: Vec<u32> = world.get("CWorld.5").map(Value::list).unwrap_or_default().iter().filter_map(Value::id).collect();
    let decoded: HashMap<u32, Value> = records.iter().filter_map(|&r| Some((r, meta.object(r)?))).collect();

    let mut places: HashMap<u32, Place> = HashMap::new();
    for &r in &records {
        let mut chain = vec![r];
        while let Some(parent) = chain.last().and_then(|c| decoded.get(c)).and_then(|v| v.get("CEntityProperties.5")).and_then(Value::id) {
            if chain.len() > MAX_PARENTS || chain.contains(&parent) || places.contains_key(&parent) || !decoded.contains_key(&parent) {
                chain.push(parent);
                break;
            }
            chain.push(parent);
        }
        let mut at = None;
        for c in chain.iter().rev() {
            let local = decoded.get(c).and_then(|v| v.get("CEntityProperties.3")).and_then(place);
            let p = match (places.get(c), at, local) {
                (Some(p), _, _) => *p,
                (None, Some(parent), Some(l)) => Place::then(parent, l),
                (None, None, Some(l)) => l,
                (None, _, None) => continue,
            };
            places.insert(*c, p);
            at = Some(p);
        }
    }

    let mut counts: HashMap<&str, usize> = HashMap::new();
    for v in decoded.values() {
        if let Some(n) = v.get("CEntityProperties.4").and_then(Value::text) {
            *counts.entry(n).or_default() += 1;
        }
    }
    let names: HashMap<u32, String> = decoded
        .iter()
        .map(|(id, v)| {
            let n = v.get("CEntityProperties.4").and_then(Value::text).unwrap_or("");
            let serial = v.get("CEntityProperties.8").and_then(Value::int).unwrap_or(i64::from(*id));
            let unique = !n.is_empty() && counts.get(n) == Some(&1);
            (*id, if unique { n.to_string() } else { format!("{} #{serial}", if n.is_empty() { "entity" } else { n }) })
        })
        .collect();
    let class_of = |r: u32| -> String { meta.class_of(r).to_string() };
    let is_moving = |r: u32| class_of(r) == "CSS1MovingBrushProperties";

    let mut architecture = Vec::new();
    let mut moving: BTreeMap<u32, Vec<Brush>> = BTreeMap::new();
    let mut groups: BTreeMap<&'static str, Vec<Entity>> = BTreeMap::new();
    let (mut flattened, mut skipped) = (0usize, 0usize);

    let mut order = records.clone();
    order.sort_by_key(|&r| class_of(r) != "CStaticModelProperties");
    for &r in &order {
        let (Some(rec), Some(at)) = (decoded.get(&r), places.get(&r).copied()) else {
            skipped += 1;
            continue;
        };
        let class = class_of(r);
        if class == "CStaticModelProperties" {
            let Some(model) = rec.get("CStaticModelProperties.1").and_then(Value::id) else { continue };
            let scale = rec.get("CStaticModelProperties.2").map(Value::floats).filter(|s| s.len() == 3).map_or(DVec3::ONE, |s| DVec3::new(s[0], s[1], s[2]));
            let file = meta.file_of(model).map(str::to_string);
            let level = file.as_deref().is_none_or(|f| f.to_ascii_lowercase().contains("/models/levels/"));
            let mut owner = None;
            let mut up = rec.get("CEntityProperties.5").and_then(Value::id);
            for _ in 0..MAX_PARENTS {
                let Some(u) = up else { break };
                if is_moving(u) {
                    owner = Some(u);
                    break;
                }
                up = decoded.get(&u).and_then(|v| v.get("CEntityProperties.5")).and_then(Value::id);
            }
            let polys = (level || owner.is_some()).then(|| imp.model(&meta, model, None));
            let solid = polys.as_ref().is_some_and(|p| owner.is_some() || file.is_none() || coarse(p));
            if let Some(polys) = polys.filter(|_| solid && imp.brushes < MAX_BRUSHES) {
                let b = imp.brushes(&polys, at, scale);
                match owner {
                    Some(o) => moving.entry(o).or_default().extend(b),
                    None => architecture.extend(b),
                }
                continue;
            }
            let Some(f) = file else {
                imp.over += 1;
                continue;
            };
            if solid {
                imp.over += 1;
            }
            let mut uniform = (scale.x * scale.y * scale.z).abs().cbrt();
            if !uniform.is_finite() || uniform <= 0.0 {
                uniform = 1.0;
            }
            if (scale - DVec3::splat(scale.x)).abs().max_element() > 1e-3 || scale.min_element() < 0.0 {
                flattened += 1;
            }
            let properties = vec![
                ("targetname".into(), names.get(&r).cloned().unwrap_or_default()),
                ("origin".into(), fmt3(to_map(at.pos))),
                ("angles".into(), angles(at.map_rotation())),
                ("scale".into(), fmt(uniform)),
                ("model".into(), f),
            ];
            groups.entry("Props").or_default().push(Entity { classname: "prop_static".into(), properties, connections: Vec::new(), brushes: Vec::new() });
            continue;
        }
        let entity_class = rec.get("CEntityProperties.2").and_then(Value::id).map(class_of).unwrap_or_else(|| class.replace("Properties", "Entity"));
        let mut properties = vec![("targetname".to_string(), names.get(&r).cloned().unwrap_or_default()), ("origin".into(), fmt3(to_map(at.pos)))];
        let rot = at.map_rotation();
        let forward = rot * DVec3::Y;
        let floats = |m: &str| rec.get(m).map(Value::floats).unwrap_or_default();
        let number = |m: &str| rec.get(m).and_then(Value::float);
        let classname = match class.as_str() {
            "COmniLightProperties" | "CSpotLightProperties" => {
                let spot = class == "CSpotLightProperties";
                let (rgb, bright) = color255(&floats(if spot { "CSpotLightProperties.6" } else { "COmniLightProperties.21" }));
                properties.push(("_light".into(), format!("{rgb} {}", (bright * 255.0).round().clamp(1.0, 100_000.0))));
                let range = number(if spot { "CSpotLightProperties.8" } else { "COmniLightProperties.1" }).unwrap_or(10.0);
                properties.push(("range".into(), fmt(range.max(0.1) * UNITS)));
                if spot {
                    let (pitch, yaw) = aim(forward);
                    properties.push(("angles".into(), format!("{} {} 0", fmt(pitch), fmt(yaw))));
                    if let Some(cone) = number("CSpotLightProperties.2") {
                        properties.push(("_cone".into(), fmt(cone / 2.0)));
                        properties.push(("_inner_cone".into(), fmt(cone / 4.0)));
                    }
                }
                if spot { "light_spot" } else { "light" }.to_string()
            }
            "CDistantLightProperties" => {
                let (rgb, bright) = color255(&floats("CDistantLightProperties.9"));
                let (pitch, yaw) = aim(forward);
                properties.push(("angles".into(), format!("{} {} 0", fmt(-pitch), fmt(yaw))));
                properties.push(("sun_color".into(), rgb));
                properties.push(("sun_energy".into(), fmt(bright)));
                "light_environment".into()
            }
            _ => {
                properties.push(("angles".into(), angles(rot)));
                for (member, v) in rec.members() {
                    if shared(member) || properties.len() >= MAX_KEYS {
                        continue;
                    }
                    let (owner, m) = member.split_once('.').unwrap_or(("", member));
                    if let Some(text) = value_text(v, &meta, &names) {
                        properties.push((names::key(owner, m), text));
                    }
                }
                if class == "SMultiSpawnerProperties" {
                    properties.extend(spawns(rec, &meta, &decoded, &names));
                }
                names::class(&entity_class)
            }
        };
        let mut brushes = Vec::new();
        for (member, material) in [("CSS1MovingBrushProperties.101", None), ("CSS1TouchFieldProperties.100", Some(TRIGGER))] {
            if let Some(model) = rec.get(member).and_then(Value::id)
                && imp.brushes < MAX_BRUSHES
            {
                let polys = imp.model(&meta, model, material);
                brushes.extend(imp.brushes(&polys, at, DVec3::ONE));
            }
        }
        if is_moving(r) {
            brushes.extend(moving.remove(&r).unwrap_or_default());
        }
        let group = if brushes.is_empty() { family(&classname) } else { "Moving brushes" };
        groups.entry(group).or_default().push(Entity { classname, properties, connections: Vec::new(), brushes });
    }
    for (o, b) in moving {
        imp.log.push(format!("{name}: {} brushes of moving brush {} had no entity to go in", b.len(), names.get(&o).map_or("?", String::as_str)));
        architecture.extend(b);
    }

    let mut out = vec![Group { name: "Architecture".into(), hidden: false, brushes: architecture, entities: Vec::new() }];
    for (g, entities) in groups {
        out.push(Group { name: g.into(), hidden: false, brushes: Vec::new(), entities });
    }
    out.retain(|g| !g.brushes.is_empty() || !g.entities.is_empty());
    let entities: usize = out.iter().map(|g| g.entities.len()).sum();
    imp.log.push(format!(
        "{name}: {} triangles of {} models in {} brushes, {entities} entities, {} textures",
        imp.triangles,
        imp.models.len(),
        imp.brushes,
        imp.infos.len()
    ));
    if imp.over > 0 {
        imp.log.push(format!("{name}: {} level models came in as props past the {MAX_BRUSHES} brushes an import holds", imp.over));
    }
    if flattened > 0 {
        imp.log.push(format!("{name}: {flattened} props are stretched or mirrored in the game; they show at an even scale"));
    }
    if skipped > 0 {
        imp.log.push(format!("{name}: {skipped} entities without a place were left out"));
    }
    let mut materials = vec![plain(UNTEXTURED, (128, 128, 128)), plain(TRIGGER, (200, 120, 40))];
    materials.extend(imp.infos);
    Ok(Imported { output: Output { brushes: Vec::new(), entities: Vec::new(), groups: out, materials, lighting: Vec::new() }, log: imp.log })
}
