use mapcraft_format::Fragment;
use mapcraft_geom::DVec3;
use mapcraft_map::disp::MAX_POWER;
use mapcraft_map::{BlendRole, Brush, Connection, Displacement, Entity, Face, Group, NodeKind, TexAxis, TexDefaults};
use serde_json::{Value as Json, json};

use crate::bindings::mapcraft::plugin::types as t;

/// Most nodes one call may return; more are dropped.
const MAX_NODES: usize = 100_000;
/// cos(8 degrees): how close a hull face's normal must be to a surface hint.
const SURFACE_COS: f64 = 0.990_268;
/// Most attributes a plugin face keeps, and the longest key, value or material name it may give.
const MAX_ATTRS: usize = 64;
const MAX_TEXT: usize = 1024;

#[derive(Clone, Debug, PartialEq)]
pub struct Manifest {
    pub id: String,
    pub name: String,
    pub version: String,
    pub commands: Vec<CommandSpec>,
    pub materials: bool,
    pub importers: Vec<ImporterSpec>,
    pub exporters: Vec<ImporterSpec>,
    pub validates: bool,
    /// Lowercase model file extensions the plugin reads.
    pub models: Vec<String>,
    /// File types the plugin's `embed` puts pictures into, from plugins built against the `embedding-plugin` world.
    pub embedders: Vec<ImporterSpec>,
}

/// A file format the plugin imports or exports.
#[derive(Clone, Debug, PartialEq)]
pub struct ImporterSpec {
    pub id: String,
    pub label: String,
    pub extensions: Vec<String>,
    /// For an importer, the SDK whose classes the files use.
    pub sdk: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CommandSpec {
    pub id: String,
    pub label: String,
    pub menu: String,
    pub params: Vec<ParamSpec>,
    pub generator: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ParamSpec {
    pub id: String,
    /// The heading it goes under, from a label such as `Trim/Depth`; empty for none.
    pub group: String,
    pub label: String,
    pub help: String,
    pub kind: ParamKind,
    pub initial: Json,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ParamKind {
    Number { min: f64, max: f64, step: f64 },
    Integer { min: i64, max: i64 },
    Toggle,
    Choice(Vec<String>),
    Text,
    Material,
}

/// Editor state passed to commands; `scale` is the texture scale given to new faces, and `game` the SDK's name.
#[derive(Clone, Debug, PartialEq)]
pub struct Context {
    pub grid: f64,
    pub material: String,
    pub scale: f64,
    pub game: String,
}

impl CommandSpec {
    /// The parameters' starting values as a JSON object, the form generator groups store.
    pub fn defaults(&self) -> Json {
        Json::Object(self.params.iter().map(|p| (p.id.clone(), p.initial.clone())).collect())
    }
}

fn value_json(v: t::Value) -> Json {
    match v {
        t::Value::Number(n) if n.is_finite() => json!(n),
        t::Value::Number(_) => json!(0.0),
        t::Value::Integer(i) => json!(i),
        t::Value::Toggle(b) => json!(b),
        t::Value::Text(s) => json!(s),
    }
}

/// Ranges from an untrusted plugin, made safe to clamp with.
fn range(a: f64, b: f64) -> (f64, f64) {
    let a = if a.is_finite() { a } else { f64::MIN };
    let b = if b.is_finite() { b } else { f64::MAX };
    (a.min(b), a.max(b))
}

/// The heading before a label's last slash, and the rest of the label.
fn split_label(label: &str) -> (String, String) {
    let (group, name) = label.rsplit_once('/').map(|(g, n)| (g.trim(), n.trim())).filter(|(g, n)| !g.is_empty() && !n.is_empty()).unwrap_or(("", label));
    (group.to_string(), name.to_string())
}

#[cfg(test)]
#[test]
fn a_slash_in_a_label_names_its_heading() {
    let split = |l| split_label(l);
    assert_eq!(split("Trim/Depth"), ("Trim".into(), "Depth".into()));
    for plain in ["Depth", "/Depth", "Depth/", "/", ""] {
        assert_eq!(split(plain), (String::new(), plain.into()));
    }
}

pub(crate) fn manifest(m: t::Manifest) -> Manifest {
    let commands = m
        .commands
        .into_iter()
        .map(|c| CommandSpec {
            id: c.id,
            label: c.label,
            menu: c.menu,
            generator: c.generator,
            params: c
                .params
                .into_iter()
                .map(|p| (split_label(&p.label), p))
                .map(|((group, label), p)| ParamSpec {
                    id: p.id,
                    group,
                    label,
                    help: p.help,
                    initial: value_json(p.initial),
                    kind: match p.kind {
                        t::ParamKind::Number(r) => {
                            let (min, max) = range(r.min, r.max);
                            ParamKind::Number { min, max, step: if r.step.is_finite() && r.step > 0.0 { r.step } else { 1.0 } }
                        }
                        t::ParamKind::Integer(r) => ParamKind::Integer { min: r.min.min(r.max), max: r.min.max(r.max) },
                        t::ParamKind::Toggle => ParamKind::Toggle,
                        t::ParamKind::Choice(c) => ParamKind::Choice(c),
                        t::ParamKind::Text => ParamKind::Text,
                        t::ParamKind::Material => ParamKind::Material,
                    },
                })
                .collect(),
        })
        .collect();
    let importers =
        m.importers.into_iter().map(|i| ImporterSpec { id: i.id, label: i.label, extensions: i.extensions, sdk: i.sdk.filter(|s| !s.is_empty()) }).collect();
    let exporters = m.exporters.into_iter().map(|i| ImporterSpec { id: i.id, label: i.label, extensions: i.extensions, sdk: None }).collect();
    let models = m.models.into_iter().map(|e| e.trim_start_matches('.').to_ascii_lowercase()).filter(|e| !e.is_empty()).collect();
    Manifest {
        id: m.id,
        name: m.name,
        version: m.version,
        commands,
        materials: m.materials,
        importers,
        exporters,
        validates: m.validates,
        models,
        embedders: Vec::new(),
    }
}

/// Stored parameter values as the plugin expects them; missing or wrong values fall back to the
/// spec's starting value and numbers are clamped to their range.
pub(crate) fn params(spec: &CommandSpec, values: &Json) -> Vec<t::Param> {
    spec.params
        .iter()
        .map(|p| {
            let v = values.get(&p.id).unwrap_or(&p.initial);
            let value = match &p.kind {
                ParamKind::Number { min, max, .. } => {
                    t::Value::Number(v.as_f64().or(p.initial.as_f64()).filter(|n| n.is_finite()).unwrap_or(*min).clamp(*min, *max))
                }
                ParamKind::Integer { min, max } => {
                    let n = v.as_i64().or_else(|| v.as_f64().filter(|f| f.is_finite()).map(|f| f.round() as i64)).or(p.initial.as_i64());
                    t::Value::Integer(n.unwrap_or(*min).clamp(*min, *max))
                }
                ParamKind::Toggle => t::Value::Toggle(v.as_bool().or(p.initial.as_bool()).unwrap_or(false)),
                ParamKind::Choice(choices) => {
                    let s = v.as_str().filter(|s| choices.iter().any(|c| c == s)).or(p.initial.as_str()).or(choices.first().map(String::as_str));
                    t::Value::Text(s.unwrap_or_default().to_string())
                }
                ParamKind::Text | ParamKind::Material => t::Value::Text(v.as_str().or(p.initial.as_str()).unwrap_or_default().to_string()),
            };
            t::Param { id: p.id.clone(), value }
        })
        .collect()
}

/// `values` with the plugin's `changed` ones in their place, clamped as a run would see them; values that come out the same keep their form.
pub(crate) fn scaled_params(spec: &CommandSpec, values: &Json, changed: Vec<t::Param>) -> Json {
    let mut merged = values.as_object().cloned().unwrap_or_default();
    for p in changed.into_iter().filter(|p| spec.params.iter().any(|s| s.id == p.id)) {
        merged.insert(p.id, value_json(p.value));
    }
    let mut out = values.as_object().cloned().unwrap_or_default();
    for (old, new) in params(spec, values).into_iter().zip(params(spec, &Json::Object(merged))) {
        let value = value_json(new.value);
        if value_json(old.value) != value {
            out.insert(new.id, value);
        }
    }
    Json::Object(out)
}

fn vec3(p: &t::Vec3) -> DVec3 {
    DVec3::new(p.x, p.y, p.z)
}

/// A plugin's grid, or `None` unless every part of it is usable.
fn displacement(d: &t::Displacement) -> Option<Displacement> {
    let n = (1usize << d.power.min(MAX_POWER)) + 1;
    let start = vec3(&d.corners.0);
    let ok = (1..=MAX_POWER).contains(&d.power)
        && d.heights.len() == n * n
        && d.heights.iter().all(|h| h.is_finite() && h.abs() <= 1e6)
        && start.is_finite()
        && (d.blend.is_empty() || d.blend.len() == n * n)
        && (d.offsets.is_empty() || d.offsets.len() == n * n)
        && d.offsets.iter().all(|o| vec3(o).is_finite() && vec3(o).abs().max_element() <= 1e6)
        && d.blend_material.as_ref().is_none_or(|m| m.len() <= MAX_TEXT);
    if !ok {
        return None;
    }
    let mut out = Displacement::new(d.power, start);
    out.heights.clone_from(&d.heights);
    out.set_blend(d.blend.clone());
    out.blend_material.clone_from(&d.blend_material);
    Some(out)
}

fn brush(b: t::Brush, ctx: &Context, flat: &mut usize) -> Option<Brush> {
    let tex = |m: &str| TexDefaults { material: if m.is_empty() { ctx.material.clone() } else { m.to_string() }, scale: ctx.scale };
    match b {
        t::Brush::Faces(faces) => {
            let mut moves: Vec<Vec<DVec3>> = Vec::new();
            let mut faces: Vec<Face> = faces
                .iter()
                .map(|f| {
                    moves.push(f.disp.as_ref().map(|d| d.offsets.iter().map(vec3).collect()).unwrap_or_default());
                    let mut face = Face::new([vec3(&f.points.0), vec3(&f.points.1), vec3(&f.points.2)], &tex(&f.material));
                    if let Some((u, v)) = &f.uv
                        && let (Some(u), Some(v)) = (tex_axis(u), tex_axis(v))
                    {
                        (face.u, face.v) = (u, v);
                    }
                    let short = f.attrs.iter().filter(|(k, v)| k.len() <= MAX_TEXT && v.len() <= MAX_TEXT);
                    for (key, value) in short.take(MAX_ATTRS) {
                        // The part of the output it is tells the editor where paint goes, not the game.
                        if key == "part" {
                            face.extra.insert(key.clone(), value.clone().into());
                        } else {
                            face.attrs.insert(key.clone(), value.clone());
                        }
                    }
                    if let Some(d) = &f.disp {
                        face.disp = displacement(d);
                        *flat += usize::from(face.disp.is_none());
                    }
                    face
                })
                .collect();
            // Moves along a face need its corners, so the brush is solved once before pruning.
            if moves.iter().any(|m| !m.is_empty()) {
                let solid = Brush { faces: faces.clone(), ..Brush::default() }.solid().ok()?;
                for ((face, w), m) in faces.iter_mut().zip(&solid.faces).zip(&moves) {
                    if let (Some(d), Some(w), false) = (&mut face.disp, w, m.is_empty()) {
                        d.set_moves(&w.0, m);
                    }
                }
            }
            Brush::pruned(faces).ok()
        }
        t::Brush::Hull(h) => {
            let pts: Vec<DVec3> = h.points.iter().map(vec3).collect();
            let mut b = Brush::from_vertices(&pts, &[], &tex(&h.material)).ok()?;
            let hints: Vec<(DVec3, &str)> = h.surfaces.iter().map(|s| (vec3(&s.normal).normalize_or_zero(), s.material.as_str())).collect();
            for f in &mut b.faces {
                let Some(n) = f.plane().map(|p| p.normal) else { continue };
                let best = hints.iter().map(|(h, m)| (h.dot(n), *m)).filter(|(d, _)| *d > SURFACE_COS).max_by(|a, b| a.0.total_cmp(&b.0));
                if let Some((_, m)) = best {
                    f.material = tex(m).material;
                }
                f.align_to_face();
            }
            Some(b)
        }
    }
}

fn wit_vec3(p: DVec3) -> t::Vec3 {
    t::Vec3 { x: p.x, y: p.y, z: p.z }
}

fn wit_displacement(f: &Face, d: &Displacement, polygon: &[DVec3]) -> Option<t::Displacement> {
    let [a, b, c, e] = d.corners(polygon)?;
    Some(t::Displacement {
        power: d.power.clamp(1, MAX_POWER),
        corners: (wit_vec3(a), wit_vec3(b), wit_vec3(c), wit_vec3(e)),
        heights: d.heights.clone(),
        blend: if d.blend.is_empty() { Vec::new() } else { d.blend_values() },
        offsets: d.moves(polygon).into_iter().map(wit_vec3).collect(),
        blend_material: f.blend_layer().map(str::to_string),
    })
}

/// The brush as an exporter sees it; displacements that do not fit their face go out flat and count in `flat`.
fn solid(b: &Brush, flat: &mut usize) -> t::Solid {
    let axis = |a: &TexAxis| t::TexAxis { axis: wit_vec3(a.axis), offset: a.offset, scale: a.scale };
    let windings = b.solid().map(|s| s.faces).unwrap_or_default();
    let faces = b
        .faces
        .iter()
        .enumerate()
        .map(|(i, f)| {
            let disp = f.disp.as_ref().map(|d| windings.get(i).and_then(Option::as_ref).and_then(|w| wit_displacement(f, d, &w.0)));
            *flat += usize::from(matches!(disp, Some(None)));
            t::Face {
                points: (wit_vec3(f.points[0]), wit_vec3(f.points[1]), wit_vec3(f.points[2])),
                material: f.material.clone(),
                uv: Some((axis(&f.u), axis(&f.v))),
                attrs: f.attrs.iter().map(|(k, v)| (k.clone(), v.clone())).collect(),
                disp: disp.flatten(),
            }
        })
        .collect();
    t::Solid { faces, vertices: b.vertices().unwrap_or_default().into_iter().map(wit_vec3).collect() }
}

/// The map as an exporter sees it, parents first and without layers left out of exports or anything outside every active cordon, and how many displacements went out flat; `map` should already have prefabs and mirrors resolved.
pub(crate) fn map_data(map: &mapcraft_map::Map, name: &str) -> (t::MapData, usize) {
    let (data, _, flat) = map_data_with_ids(map, name);
    (data, flat)
}

/// [`map_data`] and the node id behind each entry of its `nodes`.
pub(crate) fn map_data_with_ids(map: &mapcraft_map::Map, name: &str) -> (t::MapData, Vec<mapcraft_map::NodeId>, usize) {
    use mapcraft_geom::Aabb;
    let world = map.get(mapcraft_map::ROOT).and_then(|n| n.kind.entity()).map(|e| e.properties.clone()).unwrap_or_default();
    let cordons: Vec<Aabb> = map.cordons.iter().filter(|c| c.active).map(|c| c.bounds).collect();
    let inside = |b: &Aabb| cordons.is_empty() || cordons.iter().any(|c| c.intersects(b));
    let brush_inside = |id: &mapcraft_map::NodeId| map.get(*id).and_then(|n| n.kind.brush()).and_then(|b| b.bounds().ok()).is_some_and(|b| inside(&b));
    let roots = map.get(mapcraft_map::ROOT).map(|n| n.children.clone()).unwrap_or_default();
    let mut stack: Vec<(mapcraft_map::NodeId, Option<u32>)> = roots.into_iter().rev().map(|c| (c, None)).collect();
    let mut nodes = Vec::new();
    let mut ids = Vec::new();
    let mut flat = 0;
    while let Some((id, parent)) = stack.pop() {
        let Some(n) = map.get(id) else { continue };
        let kind = match &n.kind {
            NodeKind::Layer(l) if l.omit_from_export => continue,
            NodeKind::Layer(l) => t::MapNodeKind::Layer(l.name.clone()),
            NodeKind::Group(g) => t::MapNodeKind::Group(g.name.clone()),
            NodeKind::Entity(e) => {
                let kept = if n.children.is_empty() { e.origin().is_none_or(|o| inside(&Aabb::new(o, o))) } else { n.children.iter().any(brush_inside) };
                if !kept {
                    continue;
                }
                let connections = e.connections.iter().map(wit_connection).collect();
                t::MapNodeKind::Entity(t::MapEntity { classname: e.classname.clone(), properties: e.properties.clone(), connections })
            }
            NodeKind::Brush(b) if brush_inside(&id) => t::MapNodeKind::Brush(solid(b, &mut flat)),
            _ => continue,
        };
        let index = u32::try_from(nodes.len()).unwrap_or(u32::MAX);
        nodes.push(t::MapNode { parent, kind });
        ids.push(id);
        stack.extend(n.children.iter().rev().map(|c| (*c, Some(index))));
    }
    (t::MapData { name: name.to_string(), world, nodes }, ids, flat)
}

fn wit_connection(c: &Connection) -> t::Connection {
    t::Connection { output: c.output.clone(), target: c.target.clone(), input: c.input.clone(), param: c.param.clone(), delay: c.delay, times: c.times_to_fire }
}

fn connection(c: t::Connection) -> Connection {
    Connection {
        output: c.output,
        target: c.target,
        input: c.input,
        param: c.param,
        delay: if c.delay.is_finite() { c.delay } else { 0.0 },
        times_to_fire: c.times,
    }
}

/// A texture axis, or `None` when it would divide by zero or is not a number.
fn tex_axis(a: &t::TexAxis) -> Option<TexAxis> {
    let axis = vec3(&a.axis);
    (axis.is_finite() && axis.length_squared() > 1e-12 && a.scale.is_finite() && a.scale.abs() > 1e-9 && a.offset.is_finite()).then_some(TexAxis {
        axis,
        offset: a.offset,
        scale: a.scale,
    })
}

fn contents(brushes: Vec<t::Brush>, entities: Vec<t::Entity>, ctx: &Context, budget: &mut usize, flat: &mut usize) -> Vec<Fragment> {
    let leaf = |kind| Fragment::new(kind, Vec::new());
    let take = |n: &mut usize| {
        *n > 0 && {
            *n -= 1;
            true
        }
    };
    let mut frags: Vec<Fragment> = Vec::new();
    let (mut hulls, mut faced) = (Vec::new(), Vec::new());
    for b in brushes {
        if !take(budget) {
            break;
        }
        let hull = matches!(b, t::Brush::Hull(_));
        if let Some(b) = brush(b, ctx, flat) {
            if hull { hulls.push(b) } else { faced.push(b) }
        }
    }
    // Hulls carry no UVs, so a plugin's pieces get one texture running across them.
    mapcraft_map::wrap_runs(&mut hulls);
    frags.extend(faced.into_iter().chain(hulls).map(|b| leaf(NodeKind::Brush(b))));
    for e in entities {
        if !take(budget) {
            break;
        }
        let mut ent = Entity::new(e.classname);
        ent.properties = e.properties;
        ent.connections = e.connections.into_iter().take(MAX_NODES).map(connection).collect();
        let children = e.brushes.into_iter().take(MAX_NODES).filter_map(|b| brush(b, ctx, flat)).map(|b| leaf(NodeKind::Brush(b))).collect();
        frags.push(Fragment::new(NodeKind::Entity(ent), children));
    }
    frags
}

/// The nodes a plugin made, and how many of its displacements were invalid and came in flat.
pub(crate) fn output(out: t::Output, ctx: &Context) -> (Vec<Fragment>, usize) {
    let (mut budget, mut flat) = (MAX_NODES, 0);
    let mut frags = contents(out.brushes, out.entities, ctx, &mut budget, &mut flat);
    for g in out.groups {
        let children = contents(g.brushes, g.entities, ctx, &mut budget, &mut flat);
        if !children.is_empty() {
            frags.push(Fragment { hidden: g.hidden, ..Fragment::new(NodeKind::Group(Group { name: g.name, ..Group::default() }), children) });
        }
    }
    (frags, flat)
}

pub(crate) fn blend_role(b: t::BlendRole) -> BlendRole {
    match b {
        t::BlendRole::Layer => BlendRole::Layer,
        t::BlendRole::Own => BlendRole::Own,
        t::BlendRole::Unblendable => BlendRole::Unblendable,
    }
}

/// A plugin's model with parts that do not add up dropped: indices past their positions, a UV
/// count that differs, or a texture that is not there; a lightmap that does not add up is left off.
pub(crate) fn model(m: t::Model) -> crate::PluginModel {
    const MAX_TRIANGLES: usize = 1 << 20;
    const MAX_HULLS: usize = 4096;
    let usable = |h: &&Vec<t::Vec3>| (4..=MAX_HULLS).contains(&h.len()) && h.iter().all(|v| v.x.is_finite() && v.y.is_finite() && v.z.is_finite());
    let hulls = m.hulls.as_ref().map(|hulls| hulls.iter().filter(usable).take(MAX_HULLS).map(|h| h.iter().map(vec3).collect()).collect());
    let textures: Vec<Option<crate::Picture>> = m.textures.into_iter().take(256).map(picture).collect();
    let finite = |(u, v): (f32, f32)| [if u.is_finite() { u } else { 0.0 }, if v.is_finite() { v } else { 0.0 }];
    let mut triangles = 0usize;
    let parts = m
        .parts
        .into_iter()
        .filter(|p| p.uvs.len() == p.positions.len() && p.indices.len() % 3 == 0 && p.indices.iter().all(|i| (*i as usize) < p.positions.len()))
        .filter(|p| p.positions.iter().all(|v| v.x.is_finite() && v.y.is_finite() && v.z.is_finite()))
        .filter(|p| p.texture.is_none_or(|t| textures.get(t as usize).is_some_and(Option::is_some)))
        .take_while(|p| {
            triangles = triangles.saturating_add(p.indices.len() / 3);
            triangles <= MAX_TRIANGLES
        })
        .map(|p| {
            let lightmap = p.lightmap.filter(|l| p.lightmap_uvs.len() == p.positions.len() && textures.get(*l as usize).is_some_and(Option::is_some));
            crate::PluginModelPart {
                texture: p.texture.map(|t| t as usize),
                positions: p.positions.iter().map(vec3).collect(),
                uvs: p.uvs.into_iter().map(finite).collect(),
                indices: p.indices,
                material: p.material.filter(|m| !m.is_empty() && m.len() <= 256),
                lightmap: lightmap.map(|l| l as usize),
                lightmap_uvs: if p.lightmap_uvs.len() == p.positions.len() { p.lightmap_uvs.into_iter().map(finite).collect() } else { Vec::new() },
                shading: match p.shading {
                    t::Shading::Lit => crate::Shading::Lit,
                    t::Shading::Unlit => crate::Shading::Unlit,
                    t::Shading::Glow => crate::Shading::Glow,
                },
            }
        })
        .collect();
    let textures = textures.into_iter().map(|t| t.unwrap_or(crate::Picture { width: 1, height: 1, rgba: vec![255; 4] })).collect();
    crate::PluginModel { parts, textures, hulls }
}

/// A picture whose size and pixel count agree, up to 8192 on a side.
pub(crate) fn picture(p: t::Image) -> Option<crate::Picture> {
    let ok = (1..=8192).contains(&p.width) && (1..=8192).contains(&p.height) && p.rgba.len() == p.width as usize * p.height as usize * 4;
    ok.then_some(crate::Picture { width: p.width, height: p.height, rgba: p.rgba })
}

/// A plugin's maps with values outside 0 to 1 clamped and non-numbers replaced by Godot's defaults.
pub(crate) fn pbr(p: t::Pbr) -> crate::Pbr {
    let unit = |v: f32, default: f32| if v.is_finite() { v.clamp(0.0, 1.0) } else { default };
    let map = |m: Option<t::ChannelMap>| {
        m.map(|m| crate::ChannelMap {
            path: m.path,
            channel: match m.channel {
                t::Channel::Red => crate::Channel::Red,
                t::Channel::Green => crate::Channel::Green,
                t::Channel::Blue => crate::Channel::Blue,
                t::Channel::Alpha => crate::Channel::Alpha,
                t::Channel::Gray => crate::Channel::Gray,
            },
        })
    };
    crate::Pbr {
        normal: p.normal,
        normal_dx: p.normal_dx,
        roughness: map(p.roughness),
        roughness_value: unit(p.roughness_value, 1.0),
        metallic: map(p.metallic),
        metallic_value: unit(p.metallic_value, 0.0),
        ao: map(p.ao),
    }
}

/// The pictures among `materials` whose size and pixel count agree, up to 8192 on a side, and
/// flat swatches for those that only give a color.
pub(crate) fn images(materials: Vec<t::MaterialInfo>) -> Vec<crate::ImportedMaterial> {
    materials
        .into_iter()
        .filter_map(|m| {
            let size = m.size.map(|(w, h)| [w, h]);
            let Some(p) = m.pixels else {
                let (r, g, b) = m.color?;
                return Some(crate::ImportedMaterial { name: m.name, width: 16, height: 16, rgba: [r, g, b, 255].repeat(16 * 16), size });
            };
            let p = picture(p)?;
            Some(crate::ImportedMaterial { name: m.name, width: p.width, height: p.height, rgba: p.rgba, size })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use mapcraft_geom::{Aabb, DVec3};
    use mapcraft_map::{Cordon, Entity, Layer, Map, ROOT};

    use super::*;

    #[test]
    fn exported_maps_drop_omitted_layers_and_what_cordons_leave_out() {
        let mut map = Map::new();
        let mut e = map.edit();
        let tex = TexDefaults { material: "wall".into(), scale: 1.0 };
        let kept = e.insert(ROOT, NodeKind::Layer(Layer { name: "Course".into(), ..Default::default() })).unwrap();
        let skipped = e.insert(ROOT, NodeKind::Layer(Layer { name: "Reference".into(), omit_from_export: true, ..Default::default() })).unwrap();
        e.insert(kept, NodeKind::Brush(Brush::cuboid(Aabb::new(DVec3::ZERO, DVec3::splat(64.0)), &tex))).unwrap();
        e.insert(kept, NodeKind::Brush(Brush::cuboid(Aabb::new(DVec3::splat(4096.0), DVec3::splat(4160.0)), &tex))).unwrap();
        e.insert(skipped, NodeKind::Brush(Brush::cuboid(Aabb::new(DVec3::ZERO, DVec3::splat(64.0)), &tex))).unwrap();
        let zone = e.insert(kept, NodeKind::Entity(Entity::new("zone_start"))).unwrap();
        e.insert(zone, NodeKind::Brush(Brush::cuboid(Aabb::new(DVec3::ZERO, DVec3::splat(32.0)), &tex))).unwrap();
        map.apply(e.finish());
        map.cordons = vec![Cordon { name: "start".into(), bounds: Aabb::new(DVec3::splat(-128.0), DVec3::splat(128.0)), active: true }];

        let (data, _) = map_data(&map, "surf_test");
        let kinds: Vec<&str> = data
            .nodes
            .iter()
            .map(|n| match &n.kind {
                t::MapNodeKind::Layer(_) => "layer",
                t::MapNodeKind::Group(_) => "group",
                t::MapNodeKind::Entity(_) => "entity",
                t::MapNodeKind::Brush(_) => "brush",
            })
            .collect();
        assert_eq!(kinds, ["layer", "brush", "entity", "brush"], "the far brush and the omitted layer are gone");
        assert!(data.nodes.iter().enumerate().all(|(i, n)| n.parent.is_none_or(|p| (p as usize) < i)), "parents come first");
        assert_eq!(data.nodes[3].parent, Some(2), "the zone's brush belongs to the zone");
        let t::MapNodeKind::Brush(b) = &data.nodes[1].kind else { panic!("a brush") };
        assert_eq!((b.faces.len(), b.vertices.len()), (6, 8));
        assert!(b.faces.iter().all(|f| f.uv.is_some()));
    }

    #[test]
    fn entity_outputs_cross_both_ways() {
        let mut map = Map::new();
        let mut e = map.edit();
        let mut relay = Entity::new("logic_relay");
        let wire = Connection { output: "OnTrigger".into(), target: "door".into(), input: "Open".into(), param: String::new(), delay: 0.5, times_to_fire: 1 };
        relay.connections.push(wire.clone());
        e.insert(ROOT, NodeKind::Entity(relay)).unwrap();
        map.apply(e.finish());
        let (data, _) = map_data(&map, "io");
        let t::MapNodeKind::Entity(ent) = &data.nodes[0].kind else { panic!("an entity") };
        assert_eq!(ent.connections.iter().cloned().map(connection).collect::<Vec<_>>(), [wire]);
        let bad = connection(t::Connection { delay: f64::NAN, ..ent.connections[0].clone() });
        assert_eq!(bad.delay, 0.0, "a delay that is not a number fires at once");
    }

    #[test]
    fn displacements_and_attributes_cross_both_ways() {
        let tex = TexDefaults { material: "rock".into(), scale: 1.0 };
        let mut b = Brush::cuboid(Aabb::new(DVec3::ZERO, DVec3::new(64.0, 64.0, 32.0)), &tex);
        let facing = |b: &Brush, n: DVec3| b.faces.iter().position(|f| f.plane().is_some_and(|p| p.normal.dot(n) > 0.9)).unwrap();
        let (top, bottom, side) = (facing(&b, DVec3::Z), facing(&b, -DVec3::Z), facing(&b, DVec3::X));
        let mut d = Displacement::new(2, DVec3::new(64.0, 0.0, 32.0));
        d.heights[1] = 5.0;
        d.set_blend((0..25).map(|k| f64::from(u8::from(k == 3))).collect());
        d.blend_material = Some("grass".into());
        b.faces[top].disp = Some(d.clone());
        b.faces[top].attrs.insert("anti_tile".into(), "macro".into());
        b.faces[bottom].disp = Some(Displacement { heights: vec![0.0; 3], ..Displacement::new(2, DVec3::ZERO) });
        b.faces[side].disp = Some(Displacement { power: 0, heights: vec![0.0; 9], ..Displacement::new(1, DVec3::new(64.0, 0.0, 0.0)) });

        let mut flat = 0;
        let s = solid(&b, &mut flat);
        assert_eq!(flat, 1, "the short grid goes out flat");
        assert!(s.faces[bottom].disp.is_none());
        let w = b.solid().unwrap().faces[top].clone().unwrap();
        let wd = s.faces[top].disp.as_ref().unwrap();
        assert_eq!([wd.corners.0, wd.corners.1, wd.corners.2, wd.corners.3].map(|c| vec3(&c)), d.corners(&w.0).unwrap());
        assert_eq!(vec3(&wd.corners.0), d.start, "the start corner comes first");
        assert_eq!((wd.power, wd.heights[1], wd.blend[3], wd.blend_material.as_deref()), (2, 5.0, 1.0, Some("grass")));
        assert_eq!(s.faces[top].attrs, [("anti_tile".to_string(), "macro".to_string())]);
        assert_eq!(s.faces[side].disp.as_ref().map(|d| d.power), Some(1), "plugins see the power the grid has");

        let mut prism = Brush::cylinder(Aabb::new(DVec3::ZERO, DVec3::new(64.0, 64.0, 32.0)), 5, &tex).unwrap();
        let cap = facing(&prism, DVec3::Z);
        prism.faces[cap].disp = Some(Displacement::new(2, DVec3::new(32.0, 0.0, 32.0)));
        let mut flat = 0;
        assert!(solid(&prism, &mut flat).faces[cap].disp.is_none());
        assert_eq!(flat, 1, "a pentagon goes out flat");

        let ctx = Context { grid: 16.0, material: "dev".into(), scale: 1.0, game: String::new() };
        let mut invalid = 0;
        let back = brush(t::Brush::Faces(s.faces.clone()), &ctx, &mut invalid).unwrap();
        assert_eq!((invalid, back.faces[top].disp.as_ref(), back.faces[top].anti_tile()), (0, Some(&d), mapcraft_map::AntiTile::Macro));

        let hostile = |edit: &dyn Fn(&mut t::Face)| {
            let mut faces = s.faces.clone();
            edit(&mut faces[top]);
            let mut invalid = 0;
            let b = brush(t::Brush::Faces(faces), &ctx, &mut invalid).unwrap();
            (b.faces[top].clone(), invalid)
        };
        let good = wd.clone();
        for bad in [
            t::Displacement { power: 9, ..good.clone() },
            t::Displacement { heights: vec![0.0; 24], ..good.clone() },
            t::Displacement { heights: [f64::NAN].repeat(25), ..good.clone() },
            t::Displacement { blend: vec![0.0; 3], ..good.clone() },
        ] {
            let (face, invalid) = hostile(&|f| f.disp = Some(bad.clone()));
            assert_eq!((face.disp, invalid), (None, 1));
        }
        let (face, invalid) = hostile(&|f| f.disp.as_mut().unwrap().blend = vec![1.5; 25]);
        assert_eq!((face.disp.unwrap().blend_at(7), invalid), (1.0, 0), "weights past 1 are capped");
        let (face, _) = hostile(&|f| {
            f.attrs = (0..100).map(|i| (format!("k{i:03}"), "v".into())).collect();
            f.attrs.insert(0, ("x".repeat(2000), "v".into()));
        });
        assert_eq!((face.attrs.len(), face.attrs.keys().next().map(String::as_str)), (64, Some("k000")), "long and extra attributes are dropped");
    }
}
