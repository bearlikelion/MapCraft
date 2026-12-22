use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use mapcraft_geom::{DMat3, DMat4, DVec2, DVec3};
pub use mapcraft_map::is_tool_material;
use mapcraft_map::{AntiTile, Decal, Entity, Face, FaceId, Map, NodeId, NodeKind, Operation, TexAxis, decal};

use crate::animation::{Playing, Pose, Repeat, playing_clip};
use crate::model::{Model, ModelPart, Shading, entity_transform, placed_bounds};

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct MeshVertex {
    pub pos: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
    pub tint: [f32; 4],
    /// Where the texture's u grows, with w the sign that makes `cross(normal, tangent) * w` point up the picture.
    pub tangent: [f32; 4],
    /// Texture coordinates of a blended displacement's second layer.
    pub blend_uv: [f32; 2],
    /// Second layer share at a displaced vertex, 0 elsewhere; on a model, -1 glows by its texture and `-2 - blue` draws it by one light alone, whose red and green ride in `blend_uv`.
    pub blend: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct LineVertex {
    pub pos: [f32; 3],
    pub color: [f32; 4],
}

/// A triangle corner of the surfaces a 2D view fills by height.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct PlanVertex {
    pub pos: [f32; 3],
    pub normal: [f32; 3],
}

/// A light for the Lit render mode, laid out as the shader reads it.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Light {
    /// Position with w 1, or for a sun the direction toward it with w 0.
    pub pos: [f32; 4],
    /// Linear color times brightness, or for a Quake light its lightmap brightness; w is the falloff, numbered like Quake's `delay` key.
    pub color: [f32; 4],
    /// Spot direction, zero for an omni light; w is the falloff distance.
    pub spot: [f32; 4],
    /// Cosines of the spot's outer and inner half angles; w is 1 for a Quake light, with z its angle scale.
    pub cone: [f32; 4],
}

impl LineVertex {
    pub fn new(p: DVec3, color: [f32; 4]) -> Self {
        Self { pos: p.as_vec3().to_array(), color }
    }
}

/// Appends the 12 edges of a box.
pub fn box_lines(out: &mut Vec<LineVertex>, min: DVec3, max: DVec3, color: [f32; 4]) {
    let c = |x: bool, y: bool, z: bool| DVec3::new(if x { max.x } else { min.x }, if y { max.y } else { min.y }, if z { max.z } else { min.z });
    for (a, b) in [
        ((0, 0, 0), (1, 0, 0)),
        ((0, 1, 0), (1, 1, 0)),
        ((0, 0, 1), (1, 0, 1)),
        ((0, 1, 1), (1, 1, 1)),
        ((0, 0, 0), (0, 1, 0)),
        ((1, 0, 0), (1, 1, 0)),
        ((0, 0, 1), (0, 1, 1)),
        ((1, 0, 1), (1, 1, 1)),
        ((0, 0, 0), (0, 0, 1)),
        ((1, 0, 0), (1, 0, 1)),
        ((0, 1, 0), (0, 1, 1)),
        ((1, 1, 0), (1, 1, 1)),
    ] {
        let p = |t: (i32, i32, i32)| c(t.0 == 1, t.1 == 1, t.2 == 1);
        out.push(LineVertex::new(p(a), color));
        out.push(LineVertex::new(p(b), color));
    }
}

/// How entities look; the editor fills it from the SDK's FGDs.
pub trait EntityStyle {
    fn color(&self, classname: &str) -> Option<[u8; 3]>;
    /// Whether brushes of this class are areas that act, such as triggers and zones, rather than solids.
    fn trigger(&self, _classname: &str) -> bool {
        false
    }
    /// Editor box of a point entity relative to its origin.
    fn size(&self, classname: &str) -> Option<(DVec3, DVec3)>;
    /// The loaded model a point entity shows in place of its box.
    fn model(&self, _: &Entity) -> Option<Arc<Model>> {
        None
    }
    /// The linear light a bake holds for each vertex of a point entity's model, which the model's second UV set counts into.
    fn vertex_light(&self, _: &Entity) -> Option<Arc<Vec<[f32; 3]>>> {
        None
    }
}

/// A point entity's world box: its placed model's bounds, else its editor box.
pub fn entity_bounds(style: &dyn EntityStyle, e: &Entity) -> (DVec3, DVec3) {
    if let Some(d) = Decal::of(e) {
        let b = d.bounds();
        return (b.min, b.max);
    }
    if let Some(m) = style.model(e) {
        return placed_bounds(&m, &entity_transform(e));
    }
    let origin = e.origin().unwrap_or_default();
    let (min, max) = style.size(&e.classname).unwrap_or((DVec3::splat(-8.0), DVec3::splat(8.0)));
    (origin + min, origin + max)
}

pub struct NoStyle;

impl EntityStyle for NoStyle {
    fn color(&self, _: &str) -> Option<[u8; 3]> {
        None
    }

    fn size(&self, _: &str) -> Option<(DVec3, DVec3)> {
        None
    }
}

/// What a batch of triangles is drawn with.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct BatchKey {
    /// `""` is untextured.
    pub material: String,
    /// The second layer of blended displacements; empty for one layer.
    pub blend: String,
    pub anti_tile: AntiTile,
    /// The brush whose embedded Godot shader draws these faces.
    pub shader: Option<NodeId>,
}

impl From<&str> for BatchKey {
    fn from(material: &str) -> Self {
        Self { material: material.to_string(), ..Self::default() }
    }
}

/// Model wireframes: each corner once, and the pairs of corners the lines join.
#[derive(Clone, Debug, Default)]
pub struct Wire {
    pub points: Vec<LineVertex>,
    pub lines: Vec<u32>,
}

/// CPU-side geometry for the whole map, grouped by what it is drawn with.
#[derive(Clone, Debug, Default)]
pub struct SceneData {
    pub batches: BTreeMap<BatchKey, Vec<MeshVertex>>,
    /// Point entity boxes, models and blended displacements by material, which a baked map leaves in place.
    pub points: BTreeMap<BatchKey, Vec<MeshVertex>>,
    pub edges: Vec<LineVertex>,
    pub wire: Wire,
    /// Drawn over everything.
    pub selected_edges: Vec<LineVertex>,
    /// Decals by material, cut to the faces under them and drawn over those.
    pub decals: BTreeMap<BatchKey, Vec<MeshVertex>>,
    /// Faces with tool materials (triggers, clips) and untextured brush entity faces, drawn see-through after everything else.
    pub translucent: Vec<MeshVertex>,
    /// The brushes of trigger classes again, see-through in their entity color, to show over a bake that leaves them out.
    pub zones: Vec<MeshVertex>,
    /// The surfaces of brushes that show in the game or hold its sky, which 2D views fill by height.
    pub plan: Vec<PlanVertex>,
    /// Point entities, which 2D views filled by height draw as dots.
    pub dots: Vec<LineVertex>,
    /// Outlines of the brush entities `plan` leaves out, such as triggers.
    pub marks: Vec<LineVertex>,
    pub lights: Vec<Light>,
    /// Linear ambient color a light entity's `_ambient` asks for.
    pub ambient: [f32; 3],
    /// Quake's minimum lightmap brightness from worldspawn.
    pub minlight: [f32; 3],
    pub sky: Option<Sky>,
    pub environment_warnings: Vec<String>,
    /// Embedded Godot shader source of the world and of brushes, hidden or not.
    pub shaders: BTreeMap<NodeId, (String, mapcraft_map::ShaderParams)>,
    /// Selected models playing an animation, whose triangles the renderer poses instead of `points` holding them.
    pub playing: Vec<Playing>,
}

/// Godot's procedural sky for the Lit mode, in linear color, as the MapCraft addon builds it from a `light_environment`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sky {
    pub top: [f32; 3],
    pub horizon: [f32; 3],
    pub ground: [f32; 3],
    /// Scales the light the sky casts on surfaces.
    pub ambient: f32,
    pub effects: crate::EnvironmentEffects,
}

const TOOL_ALPHA: f32 = 0.3;
/// Tool faces with a picture stay readable while still showing what lies behind them.
const PICTURED_TOOL_ALPHA: f32 = 0.75;

pub const WORLD_EDGE: [f32; 4] = [0.85, 0.85, 0.85, 1.0];
pub const SELECTED_EDGE: [f32; 4] = [1.0, 0.1, 0.1, 1.0];
pub const SUBTRACT_EDGE: [f32; 4] = [1.0, 0.6, 0.15, 1.0];
const SELECTED_TINT: [f32; 4] = [1.0, 0.62, 0.55, 1.0];
const PICKED_FACE_EDGE: [f32; 4] = [0.0, 0.8, 1.0, 1.0];
const WHITE: [f32; 4] = [1.0, 1.0, 1.0, 1.0];
/// A decal lying on no face shows faintly where it is.
const LOOSE_DECAL_ALPHA: f32 = 0.45;
const SOLID_ENTITY: [u8; 3] = [220, 30, 220];
const POINT_ENTITY: [u8; 3] = [80, 220, 80];
/// Half the size of the cross marking a brush entity's origin.
const ORIGIN_MARK: f64 = 8.0;

fn linear(c: [u8; 3]) -> [f32; 4] {
    let f = |v: u8| (f32::from(v) / 255.0).powf(2.2);
    [f(c[0]), f(c[1]), f(c[2]), 1.0]
}

/// Whether a 2D view filled by height shows a brush: it draws in the game, is a block nobody painted yet,
/// or holds the sky up like a roof.
fn in_plan(map: &Map, node: &mapcraft_map::Node, b: &mapcraft_map::Brush, of_entity: bool) -> bool {
    let shows = |f: &Face| b.draws(f) && !(of_entity && f.material.is_empty());
    let sky = |f: &Face| is_tool_material(&f.material) && f.material.to_ascii_lowercase().contains("sky");
    let trigger = || {
        let owner = node.parent.and_then(|p| map.get(p)).and_then(|n| n.kind.entity());
        owner.is_some_and(|e| e.classname.get(..7).is_some_and(|c| c.eq_ignore_ascii_case("trigger")))
    };
    let unpainted = |f: &Face| !of_entity && f.material.eq_ignore_ascii_case("tools/skip");
    b.faces.iter().any(|f| shows(f) || sky(f) || unpainted(f)) && !trigger()
}

/// A bright color of its own for each brush, so neighbors stand apart in 2D views (Hammer's
/// random solid colors), stable across rebuilds.
fn object_color(id: NodeId) -> [f32; 4] {
    let hue = (id.0 as f64 * 0.618_033_988_75).fract() * 6.0;
    let x = (1.0 - (hue % 2.0 - 1.0).abs()) as f32;
    let (r, g, b) = match hue as u32 {
        0 => (1.0, x, 0.0),
        1 => (x, 1.0, 0.0),
        2 => (0.0, 1.0, x),
        3 => (0.0, x, 1.0),
        4 => (x, 0.0, 1.0),
        _ => (1.0, 0.0, x),
    };
    let mix = |c: f32| ((0.35 + 0.65 * c) * 255.0) as u8;
    linear([mix(r), mix(g), mix(b)])
}

/// The face's tangent for normal mapping, from its texture axes.
fn tangent(face: &Face, normal: DVec3) -> [f32; 4] {
    let flat = |a: &TexAxis| {
        let g = if a.scale != 0.0 { a.axis / a.scale } else { DVec3::ZERO };
        g - normal * g.dot(normal)
    };
    let (gu, gv) = (flat(&face.u), flat(&face.v));
    // Along the face, u grows where v stays put.
    let t = gv.cross(normal);
    let t = if t.dot(gu) < 0.0 { -t } else { t };
    let t = t.try_normalize().or(gu.try_normalize()).unwrap_or_else(|| normal.any_orthonormal_vector());
    let w = if normal.cross(t).dot(gv) > 0.0 { -1.0 } else { 1.0 };
    t.as_vec3().extend(w).to_array()
}

/// Limits in degrees from flat for coloring faces by slope: walkable up to `walkable`, surfable up to `surfable`, then wall, then ceiling.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slope {
    pub walkable: f64,
    pub surfable: f64,
}

impl Slope {
    pub const WALKABLE: [f32; 4] = [0.2, 0.75, 0.25, 1.0];
    pub const SURFABLE: [f32; 4] = [0.15, 0.45, 1.0, 1.0];
    pub const WALL: [f32; 4] = [0.9, 0.5, 0.15, 1.0];
    pub const CEILING: [f32; 4] = [0.55, 0.25, 0.65, 1.0];

    /// The band color of a surface facing `normal`.
    pub fn tint(&self, normal: DVec3) -> [f32; 4] {
        let angle = normal.normalize_or(DVec3::Z).z.clamp(-1.0, 1.0).acos().to_degrees();
        if angle > 90.0 + 1e-6 {
            Self::CEILING
        } else if angle <= self.walkable {
            Self::WALKABLE
        } else if angle <= self.surfable {
            Self::SURFABLE
        } else {
            Self::WALL
        }
    }
}

/// Builds the scene. `texture_size` gives the texel size used to normalize UVs; with `colorize`
/// each world brush's edges get their own color, and with `slope` faces are tinted by steepness.
pub fn build_scene(
    map: &Map,
    selection: &BTreeSet<NodeId>,
    faces: &BTreeSet<(NodeId, FaceId)>,
    texture_size: &dyn Fn(&str) -> Option<[u32; 2]>,
    style: &dyn EntityStyle,
    colorize: bool,
    slope: Option<Slope>,
) -> SceneData {
    build(map, selection, faces, texture_size, style, colorize, slope, None)
}

/// Like [`build_scene`], with the geometry of only the selected nodes or only the rest, so an edit
/// to the selection rebuilds its share alone. Either share carries the whole map's lights, sky and shaders.
pub fn build_scene_part(
    map: &Map,
    selection: &BTreeSet<NodeId>,
    faces: &BTreeSet<(NodeId, FaceId)>,
    texture_size: &dyn Fn(&str) -> Option<[u32; 2]>,
    style: &dyn EntityStyle,
    colorize: bool,
    slope: Option<Slope>,
    selected: bool,
) -> SceneData {
    build(map, selection, faces, texture_size, style, colorize, slope, Some(selected))
}

fn build(
    map: &Map,
    selection: &BTreeSet<NodeId>,
    faces: &BTreeSet<(NodeId, FaceId)>,
    texture_size: &dyn Fn(&str) -> Option<[u32; 2]>,
    style: &dyn EntityStyle,
    colorize: bool,
    slope: Option<Slope>,
    part: Option<bool>,
) -> SceneData {
    let shaders = map
        .nodes()
        .filter(|(_, n)| matches!(n.kind, NodeKind::World(_) | NodeKind::Brush(_)))
        .filter_map(|(id, n)| Some((id, (n.shader.clone()?, n.shader_params.clone()))))
        .collect();
    let mut scene = SceneData { shaders, ..SceneData::default() };
    let visible = map.visible_nodes();
    // Smoothing reads every phong brush, so a share without one skips it.
    let phong = std::cell::LazyCell::new(|| mapcraft_map::Phong::of(map));
    let any_decal = map.nodes().any(|(id, _)| decal::is_decal(map, id));
    let mut decals: Vec<(Decal, bool)> = Vec::new();
    let mut receivers: Vec<decal::Receiver> = Vec::new();
    // Brushes of the other share, which a decal of this one may still lie on.
    let mut others: Vec<NodeId> = Vec::new();
    let mut stack = vec![(mapcraft_map::ROOT, false, None::<[f32; 4]>)];
    while let Some((id, parent_selected, entity_color)) = stack.pop() {
        let Some(node) = map.get(id).filter(|_| visible.contains(&id)) else { continue };
        let selected = parent_selected || selection.contains(&id);
        let drawn = part.is_none_or(|p| p == selected);
        let mut child_color = entity_color;
        match &node.kind {
            NodeKind::Brush(b) if drawn => {
                let Ok(solid) = b.solid() else { continue };
                // A boolean group's own brushes are outlines only; its result shows their faces.
                if let Some(op) = mapcraft_map::boolean::source_op(map, id) {
                    let color = match (selected, op) {
                        (true, _) => SELECTED_EDGE,
                        (false, Operation::Subtract) => SUBTRACT_EDGE,
                        (false, Operation::Add) => continue,
                    };
                    for w in solid.faces.iter().flatten() {
                        for (a, b) in w.0.iter().zip(w.0.iter().cycle().skip(1)) {
                            scene.selected_edges.extend([LineVertex::new(*a, color), LineVertex::new(*b, color)]);
                        }
                    }
                    continue;
                }
                if any_decal {
                    receivers.extend(decal::Receiver::of(id, b, &solid, entity_color.is_some()));
                }
                let world = if colorize { object_color(id) } else { WORLD_EDGE };
                let edge = if selected { SELECTED_EDGE } else { entity_color.unwrap_or(world) };
                let displaced: BTreeMap<usize, Vec<DVec3>> = b.displaced(&solid).into_iter().collect();
                let draws = b.faces.iter().any(|f| b.draws(f));
                let planned = in_plan(map, node, b, entity_color.is_some());
                let zone = node.parent.and_then(|p| map.get(p)?.kind.entity()).is_some_and(|e| style.trigger(&e.classname));
                let zone_color = if selected { SELECTED_EDGE } else { entity_color.unwrap_or(WORLD_EDGE) };
                let zone_tint = zone.then_some([zone_color[0], zone_color[1], zone_color[2], TOOL_ALPHA]);
                for (index, (face, winding)) in b.faces.iter().zip(&solid.faces).enumerate() {
                    let Some(w) = winding else { continue };
                    // A displaced brush shows only its displaced faces, as Source compiles it.
                    if b.has_displacement() && !displaced.contains_key(&index) {
                        continue;
                    }
                    let plane_normal = face.plane().map_or(DVec3::Z, |p| p.normal);
                    let normal = plane_normal.as_vec3().to_array();
                    let tangent = tangent(face, plane_normal);
                    let size_of = |m: &str| texture_size(m).map_or(DVec2::splat(64.0), |s| DVec2::new(f64::from(s[0]), f64::from(s[1])));
                    let size = size_of(&face.material);
                    let face_selected = faces.contains(&(id, face.id));
                    // An untextured brush entity face, such as a trigger's, shows the entity color.
                    // The game leaves tool faces out, so they keep a shader only on a brush with no other face to show it.
                    let shader = node.shader.as_ref().map(|_| id).filter(|_| b.draws(face) || !draws);
                    let hidden = shader.is_none() && (!b.draws(face) || (face.material.is_empty() && entity_color.is_some()));
                    // A tool material with a picture, such as tools/skip, shows its lettering as TrenchBroom does.
                    let pictured = hidden && !face.material.is_empty() && texture_size(&face.material).is_some();
                    let tool = hidden && !pictured;
                    // Picked faces keep their true color so materials can be judged; the outline marks them.
                    let band = |s: Slope, n: DVec3| {
                        let t = s.tint(n);
                        if selected && !face_selected { std::array::from_fn(|i| t[i] * SELECTED_TINT[i]) } else { t }
                    };
                    let tint = match (selected || face_selected, tool, slope) {
                        _ if pictured => {
                            let c = if selected && !face_selected { SELECTED_TINT } else { WHITE };
                            [c[0], c[1], c[2], PICTURED_TOOL_ALPHA]
                        }
                        (_, false, Some(s)) => band(s, plane_normal),
                        (true, false, None) if selected && !face_selected => SELECTED_TINT,
                        (_, false, None) => WHITE,
                        (true, true, _) => [SELECTED_EDGE[0], SELECTED_EDGE[1], SELECTED_EDGE[2], TOOL_ALPHA + 0.15],
                        (false, true, _) => {
                            let c = entity_color.unwrap_or([0.8, 0.5, 0.1, 1.0]);
                            [c[0], c[1], c[2], TOOL_ALPHA]
                        }
                    };
                    let layer = face.blend_layer().filter(|_| displaced.contains_key(&index) && !hidden);
                    let key = BatchKey {
                        blend: layer.unwrap_or_default().to_string(),
                        anti_tile: face.anti_tile(),
                        shader,
                        ..BatchKey::from(face.material.as_str())
                    };
                    // The bake holds one material per face, so blended displacements stay live in front of it.
                    let verts = match (tool, layer.is_some()) {
                        (true, _) => &mut scene.translucent,
                        (false, true) => scene.points.entry(key).or_default(),
                        (false, false) => scene.batches.entry(key).or_default(),
                    };
                    let edges = if selected || face_selected { &mut scene.selected_edges } else { &mut scene.edges };
                    let edge = if face_selected { PICKED_FACE_EDGE } else { edge };
                    if let (Some(grid), Some(d)) = (displaced.get(&index), &face.disp) {
                        let normals = d.normals(grid, plane_normal);
                        let flat = d.unshifted(&w.0, plane_normal).unwrap_or_else(|| grid.clone());
                        let size_b = layer.map(size_of);
                        let v = |k: usize| MeshVertex {
                            pos: grid[k].as_vec3().to_array(),
                            normal: normals[k].as_vec3().to_array(),
                            uv: face.uv(flat[k], size).as_vec2().to_array(),
                            tint,
                            tangent,
                            blend_uv: size_b.map_or([0.0; 2], |s| face.uv(flat[k], s).as_vec2().to_array()),
                            blend: if hidden { 0.0 } else { d.blend_at(k) as f32 },
                        };
                        let slope_tint = |[a, b, c]: [usize; 3]| {
                            let n = (grid[b] - grid[a]).cross(grid[c] - grid[a]);
                            slope.filter(|_| !tool).map(|s| band(s, if n.dot(plane_normal) < 0.0 { -n } else { n }))
                        };
                        verts.extend(d.triangles().into_iter().flat_map(|t| {
                            let tinted = |k| MeshVertex { tint: slope_tint(t).unwrap_or(tint), ..v(k) };
                            [tinted(t[0]), tinted(t[1]), tinted(t[2])]
                        }));
                        if planned {
                            for [a, b, c] in d.triangles() {
                                let up = (grid[b] - grid[a]).cross(grid[c] - grid[a]);
                                let normal = if up.dot(plane_normal) < 0.0 { -up } else { up }.normalize_or(plane_normal).as_vec3().to_array();
                                scene.plan.extend([a, b, c].map(|k| PlanVertex { pos: grid[k].as_vec3().to_array(), normal }));
                            }
                        }
                        let n = d.size();
                        for k in 0..n * n {
                            for next in [(k % n + 1 < n).then_some(k + 1), (k + n < n * n).then_some(k + n)].into_iter().flatten() {
                                edges.push(LineVertex::new(grid[k], edge));
                                edges.push(LineVertex::new(grid[next], edge));
                            }
                        }
                        continue;
                    }
                    let v = |p: DVec3| MeshVertex {
                        pos: p.as_vec3().to_array(),
                        normal: if phong.covers(id) { phong.normal(id, p, plane_normal).as_vec3().to_array() } else { normal },
                        uv: face.uv(p, size).as_vec2().to_array(),
                        tint,
                        tangent,
                        blend_uv: [0.0; 2],
                        blend: 0.0,
                    };
                    for i in 1..w.0.len().saturating_sub(1) {
                        let triangle = [v(w.0[0]), v(w.0[i]), v(w.0[i + 1])];
                        verts.extend(triangle);
                        scene.zones.extend(zone_tint.into_iter().flat_map(|tint| triangle.map(|v| MeshVertex { tint, ..v })));
                    }
                    let first = edges.len();
                    for i in 0..w.0.len() {
                        edges.push(LineVertex::new(w.0[i], edge));
                        edges.push(LineVertex::new(w.0[(i + 1) % w.0.len()], edge));
                    }
                    if planned {
                        let p = |p: DVec3| PlanVertex { pos: p.as_vec3().to_array(), normal };
                        for i in 1..w.0.len().saturating_sub(1) {
                            scene.plan.extend([p(w.0[0]), p(w.0[i]), p(w.0[i + 1])]);
                        }
                    } else if entity_color.is_some() && !(selected || face_selected) {
                        // Faint, since a ported map holds triggers by the thousand.
                        scene.marks.extend(edges.iter().skip(first).map(|l| LineVertex { color: [l.color[0], l.color[1], l.color[2], 0.4], ..*l }));
                    }
                }
            }
            NodeKind::Brush(_) if any_decal => others.push(id),
            NodeKind::Entity(e) if node.children.is_empty() && e.classname == decal::CLASS => {
                if let Some(d) = Decal::of(e).filter(|_| drawn) {
                    let edge = if selected { SELECTED_EDGE } else { linear(style.color(&e.classname).unwrap_or(POINT_ENTITY)) };
                    decal_lines(if selected { &mut scene.selected_edges } else { &mut scene.edges }, &d, edge);
                    decals.push((d, selected));
                }
            }
            NodeKind::Entity(e) if node.children.is_empty() => {
                let origin = e.origin().unwrap_or_default();
                if drawn {
                    let color = linear(style.color(&e.classname).unwrap_or(POINT_ENTITY));
                    let (min, max) = entity_bounds(style, e);
                    let edge = if selected { SELECTED_EDGE } else { color };
                    scene.dots.push(LineVertex::new(origin, edge));
                    if let Some(model) = style.model(e) {
                        let at = entity_transform(e);
                        let clip = selected.then(|| playing_clip(&model, e)).flatten();
                        let mut posed = BTreeMap::new();
                        let points = if clip.is_some() { &mut posed } else { &mut scene.points };
                        let light = style.vertex_light(e);
                        push_model(points, &mut scene.wire, &model, &at, None, selected, edge, light.as_ref().map(|l| l.as_slice()));
                        if let Some(clip) = clip {
                            scene.playing.push(Playing { id, model: model.clone(), at, clip, repeat: Repeat::of(e) });
                        }
                        if selected {
                            box_lines(&mut scene.selected_edges, min, max, SELECTED_EDGE);
                        }
                    } else {
                        push_box(scene.points.entry(BatchKey::default()).or_default(), min, max, if selected { SELECTED_TINT } else { color });
                        let out = if selected { &mut scene.selected_edges } else { &mut scene.edges };
                        box_lines(out, min, max, edge);
                        if ["angles", "angle"].iter().any(|k| !numbers(e.get(k).unwrap_or_default()).is_empty()) {
                            facing_arrow(out, &entity_transform(e), min, max, edge);
                        }
                    }
                    if selected && let Some(l) = mapcraft_light::lights::entity(e, &mut Vec::new()) {
                        light_gizmo(&mut scene.selected_edges, &l, color);
                    }
                }
                if let Some((sun, sky, warnings)) = read_environment(e) {
                    scene.lights.push(sun);
                    scene.sky = Some(sky);
                    scene.environment_warnings.extend(warnings);
                } else {
                    scene.lights.extend(read_light(e, origin));
                }
                if let &[r, g, b, v, ..] = numbers(e.get("_ambient").unwrap_or_default()).as_slice() {
                    scene.ambient = (light_color(&[r, g, b]).powf(2.2) * v / 255.0).as_vec3().to_array();
                }
            }
            NodeKind::Entity(e) => {
                let color = linear(style.color(&e.classname).unwrap_or(SOLID_ENTITY));
                child_color = Some(color);
                if let Some(o) = e.origin().filter(|_| drawn) {
                    let (out, edge) = if selected { (&mut scene.selected_edges, SELECTED_EDGE) } else { (&mut scene.edges, color) };
                    for axis in [DVec3::X, DVec3::Y, DVec3::Z] {
                        out.push(LineVertex::new(o - axis * ORIGIN_MARK, edge));
                        out.push(LineVertex::new(o + axis * ORIGIN_MARK, edge));
                    }
                }
            }
            _ => {}
        }
        stack.extend(node.children.iter().map(|c| (*c, selected, child_color)));
    }
    if let Some(reach) = decals.iter().map(|d| d.0.bounds()).reduce(|a, b| a.union(&b)) {
        let near = |id: &NodeId| map.get(*id).and_then(|n| n.kind.brush()).is_some_and(|b| decal::may_reach(b, &reach));
        receivers.extend(others.into_iter().filter(near).filter_map(|id| decal::receiver(map, id)));
    }
    for (d, selected) in &decals {
        push_decal(scene.decals.entry(BatchKey::from(d.material.as_str())).or_default(), d, &receivers, *selected);
    }
    read_quake_world(map.world(), &mut scene);
    scene
}

/// A decal's outline on its own plane, and how far it reaches to either side.
fn decal_lines(out: &mut Vec<LineVertex>, d: &Decal, color: [f32; 4]) {
    let corners = d.corners().map(|c| c.0);
    for (a, b) in corners.iter().zip(corners.iter().cycle().skip(1)) {
        out.extend([LineVertex::new(*a, color), LineVertex::new(*b, color)]);
    }
    out.extend([LineVertex::new(d.origin - d.normal * d.depth, color), LineVertex::new(d.origin + d.normal * d.depth, color)]);
}

/// A decal's triangles on the faces it covers; one that covers none shows its own rectangle, faintly and from both sides.
fn push_decal(out: &mut Vec<MeshVertex>, d: &Decal, receivers: &[decal::Receiver], selected: bool) {
    let mut pieces = Vec::new();
    d.project(receivers, &mut pieces);
    let mut tint = if selected { SELECTED_TINT } else { WHITE };
    if pieces.is_empty() {
        tint[3] = LOOSE_DECAL_ALPHA;
        let front = d.corners().to_vec();
        let back = front.iter().rev().copied().collect();
        pieces.extend([(d.normal, front), (-d.normal, back)].map(|(normal, points)| decal::Piece { brush: mapcraft_map::ROOT, face: 0, normal, points }));
    }
    for piece in &pieces {
        let v = |(p, uv): &(DVec3, DVec2)| MeshVertex {
            pos: p.as_vec3().to_array(),
            normal: piece.normal.as_vec3().to_array(),
            uv: uv.as_vec2().to_array(),
            tint,
            tangent: d.right.as_vec3().extend(1.0).to_array(),
            blend_uv: [0.0; 2],
            blend: 0.0,
        };
        let Some(first) = piece.points.first() else { continue };
        out.extend(piece.points.windows(2).skip(1).flat_map(|w| [v(first), v(&w[0]), v(&w[1])]));
    }
}

fn numbers(s: &str) -> Vec<f64> {
    s.split_whitespace().take(4).map(|t| t.parse::<f64>().ok().filter(|v| v.is_finite())).collect::<Option<Vec<_>>>().unwrap_or_default()
}

/// Gamma encoded color from "r g b" in 0 to 255, or in 0 to 1 as some Quake tools write it.
fn light_color(v: &[f64]) -> DVec3 {
    let &[r, g, b, ..] = v else { return DVec3::ONE };
    let scale = if r.max(g).max(b) > 1.0 { 255.0 } else { 1.0 };
    (DVec3::new(r, g, b) / scale).clamp(DVec3::ZERO, DVec3::ONE)
}

/// Unit vector for a yaw and pitch in degrees; lights point straight down at pitch -90.
fn aim(yaw: f64, pitch: f64) -> DVec3 {
    let (y, p) = (yaw.to_radians(), pitch.to_radians());
    DVec3::new(p.cos() * y.cos(), p.cos() * y.sin(), p.sin())
}

/// A `light_environment` without Source's `_light`, read with the Godot addon's keys and defaults.
fn read_environment(e: &Entity) -> Option<(Light, Sky, Vec<String>)> {
    if e.classname != "light_environment" || e.get("_light").is_some() {
        return None;
    }
    let mut warnings = Vec::new();
    let color = |key: &str, default: [f64; 3], warnings: &mut Vec<String>| {
        let Some(raw) = e.get(key) else { return default.map(|v| v.powf(2.2) as f32) };
        let parts: Vec<_> = raw.split_whitespace().take(4).map(str::parse::<f64>).collect();
        if let [Ok(r), Ok(g), Ok(b)] = parts.as_slice()
            && [r, g, b].into_iter().all(|v| v.is_finite() && (0.0..=255.0).contains(v))
        {
            return [*r, *g, *b].map(|v| (v / 255.0).powf(2.2) as f32);
        }
        warnings.push(format!("light_environment: {key} must have three finite color components from 0 to 255; using defaults"));
        default.map(|v| v.powf(2.2) as f32)
    };
    let angles: Vec<_> = e.get("angles").unwrap_or("50 135 0").split_whitespace().take(4).map(str::parse::<f64>).collect();
    let (pitch, yaw) = match angles.as_slice() {
        [Ok(p), Ok(y), ..] if p.is_finite() && y.is_finite() && p.abs() <= 360_000.0 && y.abs() <= 360_000.0 => (*p, *y),
        _ => {
            warnings.push("light_environment: invalid sun angles; using 50 135 0".into());
            (50.0, 135.0)
        }
    };
    let sun_color = color("sun_color", [1.0, 0.96, 0.9], &mut warnings);
    let sun_energy = crate::environment::bounded(e, "sun_energy", 1.0, 0.0, 64.0, &mut warnings);
    let sun = DVec3::from_array(sun_color.map(f64::from)) * f64::from(sun_energy);
    let light = Light { pos: (-aim(yaw, -pitch)).extend(0.0).as_vec4().to_array(), color: sun.extend(3.0).as_vec4().to_array(), ..Light::default() };
    let top = color("sky_top_color", [0.3, 0.48, 0.75], &mut warnings);
    let horizon = color("sky_horizon_color", [0.72, 0.8, 0.88], &mut warnings);
    let ground = color("ground_color", [0.2, 0.21, 0.23], &mut warnings);
    let ambient = crate::environment::bounded(e, "ambient_energy", 1.0, 0.0, 64.0, &mut warnings);
    let (effects, effect_warnings) = crate::EnvironmentEffects::read(e, horizon);
    warnings.extend(effect_warnings);
    let sky = Sky { top, horizon, ground, ambient, effects };
    Some((light, sky, warnings))
}

/// Reads a light from Source or Quake style key values.
fn read_light(e: &Entity, origin: DVec3) -> Option<Light> {
    let name = e.classname.as_str();
    if name != "light" && !name.starts_with("light_") && e.get("_light").is_none() {
        return None;
    }
    let num = |k: &str| e.get(k).map(numbers).unwrap_or_default();
    let first = |k: &str| num(k).first().copied();
    let source = num("_light");
    // Source writes "r g b brightness" there; Quake tools take a lone brightness.
    let quake = source.len() < 3;
    let brightness = if quake { source.first().copied().or_else(|| first("light")).unwrap_or(300.0) } else { source.get(3).copied().unwrap_or(200.0) };
    // The light compiler stores half a Quake light's value, and engines show a lightmap of 128 as the texture itself.
    let color = if quake { light_color(&num("_color")) } else { light_color(&source).powf(2.2) } * brightness / 255.0;
    let wait = first("wait").filter(|w| *w > 0.0).unwrap_or(1.0);
    let everquest = !quake && e.get("_falloff") == Some("everquest") && first("range").is_some_and(|r| r > 0.0);
    let falloff = if quake {
        first("delay").map(f64::floor).filter(|d| [1.0, 2.0, 3.0, 5.0].contains(d)).unwrap_or(0.0)
    } else if everquest {
        6.0
    } else {
        2.0
    };
    let angle_scale = if quake { first("_anglescale").or_else(|| first("_anglesense")).unwrap_or(0.5).clamp(0.0, 1.0) } else { 0.0 };
    // Quake's linear falloff ends at `light / wait`; its inverse falloffs reach 1 at 128 units, Source's at 100.
    let distance = if everquest {
        first("range").unwrap_or(1.0)
    } else if !quake {
        100.0
    } else if falloff == 0.0 {
        brightness.abs() / wait
    } else {
        128.0 / wait
    };
    let angles = num("angles");
    let pitch = first("pitch").or(angles.first().copied()).unwrap_or(-90.0);
    let (dir, outer, inner) = match (name, num("mangle").as_slice()) {
        ("light_spot" | "light_environment", _) => {
            (aim(angles.get(1).copied().unwrap_or(0.0), pitch), first("_cone").unwrap_or(45.0), first("_inner_cone").unwrap_or(30.0))
        }
        (_, &[yaw, pitch, ..]) => (aim(yaw, pitch), first("angle").unwrap_or(40.0) / 2.0, first("_softangle").unwrap_or(0.0) / 2.0),
        _ => (DVec3::ZERO, 0.0, 0.0),
    };
    if name == "light_environment" {
        return Some(Light { pos: (-dir).extend(0.0).as_vec4().to_array(), color: color.extend(3.0).as_vec4().to_array(), ..Light::default() });
    }
    let cos = |deg: f64| deg.to_radians().cos();
    Some(Light {
        pos: origin.extend(1.0).as_vec4().to_array(),
        color: color.extend(falloff).as_vec4().to_array(),
        spot: dir.extend(distance.max(1.0)).as_vec4().to_array(),
        // Kept apart so the shader's smoothstep never divides by zero.
        cone: [cos(outer) as f32, cos(inner).max(cos(outer) + 1e-3) as f32, angle_scale as f32, if quake { 1.0 } else { 0.0 }],
    })
}

/// Whether the views read worldspawn's `key`: its lighting keys start with `_`, and Quake has `light`.
pub fn world_key_shows(key: &str) -> bool {
    key.starts_with('_') || key.eq_ignore_ascii_case("light")
}

/// Quake's worldspawn lighting, as ericw-tools reads it: the minimum light level and the sun.
fn read_quake_world(world: &Entity, scene: &mut SceneData) {
    let num = |k: &str| world.get(k).map(numbers).unwrap_or_default();
    let either = |a: &str, b: &str| Some(num(a)).filter(|v| !v.is_empty()).unwrap_or_else(|| num(b));
    if let Some(&min) = either("_minlight", "light").first() {
        scene.minlight = (light_color(&either("_minlight_color", "_mincolor")) * min / 255.0).as_vec3().to_array();
    }
    let sun = num("_sunlight").first().copied().unwrap_or(0.0);
    if sun != 0.0 {
        let (yaw, pitch) = match either("_sunlight_mangle", "_sun_mangle").as_slice() {
            &[yaw, pitch, ..] => (yaw, pitch),
            _ => (0.0, -90.0),
        };
        let angle_scale = either("_anglescale", "_anglesense").first().copied().unwrap_or(0.5).clamp(0.0, 1.0);
        scene.lights.push(Light {
            pos: (-aim(yaw, pitch)).extend(0.0).as_vec4().to_array(),
            color: (light_color(&num("_sunlight_color")) * sun / 255.0).extend(3.0).as_vec4().to_array(),
            cone: [0.0, 0.0, angle_scale as f32, 1.0],
            ..Light::default()
        });
    }
}

/// Adds a placed model's triangles to the batches of its textures, and its wireframe.
pub(crate) fn push_model(
    batches: &mut BTreeMap<BatchKey, Vec<MeshVertex>>,
    wire: &mut Wire,
    model: &Model,
    at: &DMat4,
    pose: Option<&[Pose]>,
    selected: bool,
    edge: [f32; 4],
    light: Option<&[[f32; 3]]>,
) {
    let turn = DMat3::from_mat4(*at);
    // As the Godot addon does, a model that counts past its light draws by the scene's lights, and so does a part with no second UV set.
    let in_reach = |p: &ModelPart| p.uv2.iter().all(|id| light.is_some_and(|l| ((id[0] + 0.5) as usize) < l.len()));
    let light = light.filter(|_| model.parts.iter().all(in_reach));
    for (k, part) in model.parts.iter().enumerate() {
        let tint = if selected { std::array::from_fn(|i| part.color[i] * SELECTED_TINT[i]) } else { part.color };
        let (positions, normals) = pose.and_then(|p| p.get(k)).map_or((&part.positions, &part.normals), |(p, n)| (p, n));
        let world: Vec<DVec3> = positions.iter().map(|p| at.transform_point3(DVec3::from_array(p.map(f64::from)))).collect();
        let verts = batches.entry(BatchKey::from(model.texture_name(part.texture).as_str())).or_default();
        verts.extend(part.indices.iter().filter_map(|i| {
            let i = *i as usize;
            let n = (turn * DVec3::from_array(normals.get(i)?.map(f64::from))).normalize_or(DVec3::Z);
            let own = light.filter(|_| part.uv2.len() == part.positions.len());
            let baked = own.and_then(|l| l.get((part.uv2.get(i)?[0] + 0.5) as usize)).copied();
            let ([r, g], blend) = match (part.shading, baked) {
                (Shading::Unlit, _) => ([1.0; 2], -3.0),
                (Shading::Glow, _) => ([0.0; 2], -1.0),
                (Shading::Lit, Some([r, g, b])) => ([r, g], -2.0 - b),
                (Shading::Lit, None) => ([0.0; 2], 0.0),
            };
            Some(MeshVertex {
                pos: world.get(i)?.as_vec3().to_array(),
                normal: n.as_vec3().to_array(),
                uv: *part.uvs.get(i)?,
                tint,
                // Any tangent across the normal does, since model textures carry no normal maps.
                tangent: n.any_orthonormal_vector().as_vec3().extend(1.0).to_array(),
                blend_uv: [r, g],
                blend,
            })
        }));
        let Ok(first) = u32::try_from(wire.points.len()) else { continue };
        let inside = |i: &u32| (*i as usize) < world.len();
        wire.lines.extend(part.edges.iter().filter(|e| e.iter().all(inside)).flatten().map(|i| first.saturating_add(*i)));
        wire.points.extend(world.iter().map(|p| LineVertex::new(*p, edge)));
    }
}

/// A circle of `radius` around `center` in the plane square to `normal`.
fn circle(out: &mut Vec<LineVertex>, center: DVec3, normal: DVec3, radius: f64, color: [f32; 4]) {
    let u = normal.any_orthonormal_vector();
    let v = normal.cross(u);
    let at = |k: u32| {
        let a = f64::from(k) / 48.0 * std::f64::consts::TAU;
        center + (u * a.cos() + v * a.sin()) * radius
    };
    for k in 0..48 {
        out.push(LineVertex::new(at(k), color));
        out.push(LineVertex::new(at(k + 1), color));
    }
}

/// What a selected light reaches, as Godot draws it: a spot's cone out to its range with the inner cone
/// inside it, a point light's range as a sphere, and the light's size around its origin.
fn light_gizmo(out: &mut Vec<LineVertex>, l: &mapcraft_light::lights::Light, color: [f32; 4]) {
    let range = l.range.min(65_536.0);
    match l.kind {
        mapcraft_light::lights::Kind::Spot { dir, cos_outer, cos_inner, .. } => {
            let end = l.pos + dir * range;
            let radius = |cos: f64| range * cos.clamp(0.017, 1.0).acos().min(89f64.to_radians()).tan();
            circle(out, end, dir, radius(cos_outer), color);
            circle(out, end, dir, radius(cos_inner), [color[0], color[1], color[2], color[3] * 0.5]);
            let u = dir.any_orthonormal_vector();
            let v = dir.cross(u);
            for side in [u, -u, v, -v] {
                out.push(LineVertex::new(l.pos, color));
                out.push(LineVertex::new(end + side * radius(cos_outer), color));
            }
        }
        mapcraft_light::lights::Kind::Point => {
            for axis in [DVec3::X, DVec3::Y, DVec3::Z] {
                circle(out, l.pos, axis, range, color);
            }
        }
        mapcraft_light::lights::Kind::Sun { .. } => {}
    }
    if l.size > 0.0 {
        for axis in [DVec3::X, DVec3::Y, DVec3::Z] {
            circle(out, l.pos, axis, l.size / 2.0, color);
        }
    }
}

/// A point entity's facing, as an arrow from the middle of its box's top out past its side.
fn facing_arrow(out: &mut Vec<LineVertex>, at: &DMat4, min: DVec3, max: DVec3, color: [f32; 4]) {
    let turn = DMat3::from_mat4(*at);
    let (dir, side) = ((turn * DVec3::X).normalize_or(DVec3::X), (turn * DVec3::Y).normalize_or(DVec3::Y));
    let reach = (max - min).truncate().max_element().max(16.0);
    let from = ((min + max) / 2.0).with_z(max.z);
    let tip = from + dir * reach;
    let head = reach * 0.3;
    for (a, b) in [(from, tip), (tip, tip - (dir + side * 0.5) * head), (tip, tip - (dir - side * 0.5) * head)] {
        out.push(LineVertex::new(a, color));
        out.push(LineVertex::new(b, color));
    }
}

fn push_box(out: &mut Vec<MeshVertex>, min: DVec3, max: DVec3, tint: [f32; 4]) {
    let faces: [(DVec3, [DVec3; 4]); 6] = [
        (DVec3::X, [DVec3::new(max.x, min.y, min.z), DVec3::new(max.x, max.y, min.z), DVec3::new(max.x, max.y, max.z), DVec3::new(max.x, min.y, max.z)]),
        (-DVec3::X, [DVec3::new(min.x, max.y, min.z), DVec3::new(min.x, min.y, min.z), DVec3::new(min.x, min.y, max.z), DVec3::new(min.x, max.y, max.z)]),
        (DVec3::Y, [DVec3::new(max.x, max.y, min.z), DVec3::new(min.x, max.y, min.z), DVec3::new(min.x, max.y, max.z), DVec3::new(max.x, max.y, max.z)]),
        (-DVec3::Y, [DVec3::new(min.x, min.y, min.z), DVec3::new(max.x, min.y, min.z), DVec3::new(max.x, min.y, max.z), DVec3::new(min.x, min.y, max.z)]),
        (DVec3::Z, [DVec3::new(min.x, min.y, max.z), DVec3::new(max.x, min.y, max.z), DVec3::new(max.x, max.y, max.z), DVec3::new(min.x, max.y, max.z)]),
        (-DVec3::Z, [DVec3::new(min.x, max.y, min.z), DVec3::new(max.x, max.y, min.z), DVec3::new(max.x, min.y, min.z), DVec3::new(min.x, min.y, min.z)]),
    ];
    for (n, q) in faces {
        let v = |p: DVec3| MeshVertex {
            pos: p.as_vec3().to_array(),
            normal: n.as_vec3().to_array(),
            uv: [0.0, 0.0],
            tint,
            tangent: [1.0, 0.0, 0.0, 1.0],
            blend_uv: [0.0; 2],
            blend: 0.0,
        };
        out.extend([v(q[0]), v(q[1]), v(q[2]), v(q[0]), v(q[2]), v(q[3])]);
    }
}

#[cfg(test)]
mod tests {
    use mapcraft_geom::Aabb;
    use mapcraft_map::{Brush, Entity, ROOT, TexDefaults};

    use super::*;

    #[test]
    fn unpainted_blocks_show_in_the_height_views() {
        let planned = |material: &str| {
            let mut map = Map::new();
            let mut e = map.edit();
            let tex = TexDefaults { material: material.into(), scale: 1.0 };
            e.insert(ROOT, NodeKind::Brush(Brush::cuboid(Aabb::new(DVec3::ZERO, DVec3::splat(64.0)), &tex))).unwrap();
            map.apply(e.finish());
            build_scene(&map, &BTreeSet::new(), &BTreeSet::new(), &|_| None, &NoStyle, false, None).plan.len()
        };
        assert_eq!(["brick", "tools/skip", "tools/clip"].map(planned), [36, 36, 0]);
    }

    #[test]
    fn shaded_brushes_get_their_own_batches() {
        let mut map = Map::new();
        let mut e = map.edit();
        let tex = TexDefaults { material: "tools/trigger".into(), scale: 1.0 };
        let cube = |x: f64| NodeKind::Brush(Brush::cuboid(Aabb::new(DVec3::splat(x), DVec3::splat(x + 64.0)), &tex));
        let pond = e.insert(ROOT, cube(0.0)).unwrap();
        e.insert(ROOT, cube(128.0)).unwrap();
        e.set_shader(pond, Some("shader_type spatial;".into())).unwrap();
        e.set_shader(ROOT, Some("shader_type sky;".into())).unwrap();
        e.update(pond, |hidden, _, _, _| *hidden = true).unwrap();
        map.apply(e.finish());
        let scene = build_scene(&map, &BTreeSet::new(), &BTreeSet::new(), &|_| None, &NoStyle, false, None);
        assert_eq!(scene.shaders.keys().copied().collect::<Vec<_>>(), vec![ROOT, pond], "hidden nodes still report their shaders");
        assert!(scene.batches.is_empty() && !scene.translucent.is_empty(), "a hidden shaded brush draws nothing");
        let mut e = map.edit();
        e.update(pond, |hidden, _, _, _| *hidden = false).unwrap();
        map.apply(e.finish());
        let scene = build_scene(&map, &BTreeSet::new(), &BTreeSet::new(), &|_| None, &NoStyle, false, None);
        let key = BatchKey { shader: Some(pond), ..BatchKey::from("tools/trigger") };
        assert_eq!(scene.batches[&key].len(), 36, "a shaded tool brush draws solid with its shader");
        assert_eq!(scene.batches.len(), 1);
        let Some(NodeKind::Brush(mut water)) = map.get(pond).map(|n| n.kind.clone()) else { panic!() };
        water.faces[0].material = "liquids/water".into();
        let mut e = map.edit();
        e.set_kind(pond, NodeKind::Brush(water)).unwrap();
        map.apply(e.finish());
        let scene = build_scene(&map, &BTreeSet::new(), &BTreeSet::new(), &|_| None, &NoStyle, false, None);
        let key = BatchKey { shader: Some(pond), ..BatchKey::from("liquids/water") };
        assert_eq!(scene.batches[&key].len(), 6, "beside a drawn face, tool faces stay tool faces as the game leaves them out");
        assert_eq!(scene.batches.len(), 1);
    }

    #[test]
    fn a_decal_draws_on_the_faces_under_it_in_either_share() {
        let mut map = Map::new();
        let mut e = map.edit();
        let tex = TexDefaults { material: "floor".into(), scale: 1.0 };
        let floor = e.insert(ROOT, NodeKind::Brush(Brush::cuboid(Aabb::new(DVec3::new(0.0, 0.0, -16.0), DVec3::new(64.0, 64.0, 0.0)), &tex))).unwrap();
        let mut sign = Entity::new("decal");
        for (k, v) in [("origin", "32 32 0"), ("angles", "-90 270 0"), ("material", "signs/arrow"), ("width", "32"), ("height", "16")] {
            sign.set(k, v);
        }
        let sign = e.insert(ROOT, NodeKind::Entity(sign)).unwrap();
        map.apply(e.finish());
        let key = BatchKey::from("signs/arrow");
        let scene = build_scene(&map, &BTreeSet::new(), &BTreeSet::new(), &|_| None, &NoStyle, false, None);
        let quad = &scene.decals[&key];
        assert_eq!(quad.len(), 6, "one rectangle on the floor's top");
        assert!(quad.iter().all(|v| v.pos[2] == 0.0 && v.normal == [0.0, 0.0, 1.0] && v.tint == WHITE));
        assert!(scene.points.is_empty(), "a decal has no entity box");
        let (min, max) = entity_bounds(&NoStyle, map.get(sign).unwrap().kind.entity().unwrap());
        assert!(min.abs_diff_eq(DVec3::new(16.0, 24.0, -8.0), 1e-9) && max.abs_diff_eq(DVec3::new(48.0, 40.0, 8.0), 1e-9), "{min} {max}");
        for selection in [BTreeSet::from([sign]), BTreeSet::from([floor])] {
            let [rest, own] = [false, true].map(|part| build_scene_part(&map, &selection, &BTreeSet::new(), &|_| None, &NoStyle, false, None, part));
            let (with, without) = if selection.contains(&sign) { (own, rest) } else { (rest, own) };
            assert_eq!(with.decals[&key].len(), 6, "the decal reaches a brush of the other share");
            assert!(without.decals.is_empty());
        }
        let mut e = map.edit();
        e.update(floor, |hidden, _, _, _| *hidden = true).unwrap();
        map.apply(e.finish());
        let scene = build_scene(&map, &BTreeSet::new(), &BTreeSet::new(), &|_| None, &NoStyle, false, None);
        assert_eq!(scene.decals[&key].len(), 12, "on no face it shows its rectangle from both sides");
        assert!(scene.decals[&key].iter().all(|v| v.tint[3] == LOOSE_DECAL_ALPHA));
    }

    #[test]
    fn the_selected_share_and_the_rest_add_up_to_the_scene() {
        let mut map = Map::new();
        let mut e = map.edit();
        let tex = TexDefaults { material: "a".into(), scale: 1.0 };
        let cube = |x: f64| NodeKind::Brush(Brush::cuboid(Aabb::new(DVec3::splat(x), DVec3::splat(x + 64.0)), &tex));
        let moved = e.insert(ROOT, cube(0.0)).unwrap();
        e.insert(ROOT, cube(128.0)).unwrap();
        let mut door = Entity::new("func_door");
        door.set("origin", "8 8 8");
        let door = e.insert(ROOT, NodeKind::Entity(door)).unwrap();
        e.insert(door, cube(256.0)).unwrap();
        for (class, origin) in [("info_player_start", "0 0 100"), ("light", "0 0 200")] {
            let mut ent = Entity::new(class);
            ent.set("origin", origin);
            e.insert(ROOT, NodeKind::Entity(ent)).unwrap();
        }
        map.apply(e.finish());
        let spawn = map.nodes().find(|(_, n)| n.kind.entity().is_some_and(|e| e.classname == "info_player_start")).unwrap().0;

        let selection = BTreeSet::from([moved, door, spawn]);
        let whole = build_scene(&map, &selection, &BTreeSet::new(), &|_| None, &NoStyle, false, None);
        let [rest, own] = [false, true].map(|part| build_scene_part(&map, &selection, &BTreeSet::new(), &|_| None, &NoStyle, false, None, part));
        let count = |s: &SceneData| {
            let tris = |m: &BTreeMap<BatchKey, Vec<MeshVertex>>| m.values().map(Vec::len).sum::<usize>();
            [tris(&s.batches), tris(&s.points), s.edges.len(), s.selected_edges.len(), s.translucent.len()]
        };
        assert_eq!(count(&rest), [36, 36, 48 + 24, 0, 0], "the unselected brush and the light's box");
        assert_eq!(count(&own), [72, 36, 0, 96 + 6 + 24, 0], "two brushes, the door's origin mark and the spawn's box");
        assert_eq!(std::array::from_fn(|i| count(&rest)[i] + count(&own)[i]), count(&whole));
        assert_eq!((rest.lights.len(), &own.lights), (1, &whole.lights), "either share lights the map as the whole scene does");
    }

    #[test]
    fn builds_batches_and_edges() {
        let mut map = Map::new();
        let mut e = map.edit();
        let tex = TexDefaults { material: "a".into(), scale: 1.0 };
        let b = e.insert(ROOT, NodeKind::Brush(Brush::cuboid(Aabb::new(DVec3::ZERO, DVec3::splat(64.0)), &tex))).unwrap();
        let mut ent = Entity::new("info_player_start");
        ent.set("origin", "0 0 100");
        e.insert(ROOT, NodeKind::Entity(ent)).unwrap();
        map.apply(e.finish());

        let scene = build_scene(&map, &BTreeSet::new(), &BTreeSet::new(), &|_| Some([64, 64]), &NoStyle, false, None);
        assert_eq!(scene.batches[&BatchKey::from("a")].len(), 6 * 2 * 3);
        assert_eq!(scene.points[&BatchKey::default()].len(), 36);
        assert_eq!(scene.edges.len(), 6 * 4 * 2 + 24);
        assert!(scene.selected_edges.is_empty());
        assert!(scene.lights.is_empty());
        let uv_max = scene.batches[&BatchKey::from("a")].iter().map(|v| v.uv[0].abs().max(v.uv[1].abs())).fold(0.0f32, f32::max);
        assert!((uv_max - 1.0).abs() < 1e-6);
        let frame = |n: [f32; 3]| scene.batches[&BatchKey::from("a")].iter().find(|v| v.normal == n).unwrap().tangent;
        assert_eq!(frame([0.0, 0.0, 1.0]), [1.0, 0.0, 0.0, 1.0], "on a floor u runs along +X and the picture's top faces +Y");
        assert_eq!(frame([0.0, 1.0, 0.0]), [1.0, 0.0, 0.0, -1.0], "world aligned textures mirror on the far wall");
        assert_eq!(frame([0.0, -1.0, 0.0]), [1.0, 0.0, 0.0, 1.0]);

        let scene = build_scene(&map, &BTreeSet::from([b]), &BTreeSet::new(), &|_| None, &NoStyle, true, None);
        assert_eq!(scene.selected_edges.len(), 48);

        let face = map.get(b).unwrap().kind.brush().unwrap().faces[0].id;
        let scene = build_scene(&map, &BTreeSet::new(), &BTreeSet::from([(b, face)]), &|_| None, &NoStyle, true, None);
        assert_eq!(scene.selected_edges.len(), 8, "a picked face is outlined");
        assert!(scene.batches[&BatchKey::from("a")].iter().all(|v| v.tint == WHITE), "and keeps its true color");

        let slope = Slope { walkable: 45.573, surfable: 72.0 };
        let scene = build_scene(&map, &BTreeSet::new(), &BTreeSet::new(), &|_| None, &NoStyle, false, Some(slope));
        let tint = |n: [f32; 3]| scene.batches[&BatchKey::from("a")].iter().find(|v| v.normal == n).unwrap().tint;
        assert_eq!(tint([0.0, 0.0, 1.0]), Slope::WALKABLE);
        assert_eq!(tint([1.0, 0.0, 0.0]), Slope::WALL);
        assert_eq!(tint([0.0, 0.0, -1.0]), Slope::CEILING);
        assert_eq!(slope.tint(DVec3::new(0.0, 0.8, 0.6)), Slope::SURFABLE, "53 degrees surfs");
        assert_eq!(slope.tint(DVec3::new(0.0, 0.7, 0.71)), Slope::WALKABLE, "normal z 0.7 and up stands");
        assert_eq!(slope.tint(DVec3::new(0.0, 0.97, 0.24)), Slope::WALL, "76 degrees is too steep");
    }

    #[test]
    fn brush_entities_mark_their_origin() {
        let mut map = Map::new();
        let mut e = map.edit();
        let tex = TexDefaults { material: "a".into(), scale: 1.0 };
        let mut door = Entity::new("func_door_rotating");
        door.set("origin", "0 0 0");
        let door = e.insert(ROOT, NodeKind::Entity(door)).unwrap();
        e.insert(door, NodeKind::Brush(Brush::cuboid(Aabb::new(DVec3::ZERO, DVec3::splat(64.0)), &tex))).unwrap();
        map.apply(e.finish());
        let scene = build_scene(&map, &BTreeSet::new(), &BTreeSet::new(), &|_| None, &NoStyle, false, None);
        assert_eq!(scene.edges.len(), 6 * 4 * 2 + 6, "the brush's edges and a cross at the origin");
        let scene = build_scene(&map, &BTreeSet::from([door]), &BTreeSet::new(), &|_| None, &NoStyle, false, None);
        assert_eq!(scene.selected_edges.len(), 6 * 4 * 2 + 6);
    }

    #[test]
    fn blended_displacements_get_a_two_layer_batch() {
        let mut map = Map::new();
        let mut e = map.edit();
        for (x, material, layer) in [(0.0, "a", "b"), (128.0, "a", "A"), (256.0, "tools/trigger", "b")] {
            let tex = TexDefaults { material: material.into(), scale: 1.0 };
            let mut b = Brush::cuboid(Aabb::new(DVec3::new(x, 0.0, -16.0), DVec3::new(x + 64.0, 64.0, 0.0)), &tex);
            let solid = b.solid().unwrap();
            let (top, w) = b.faces.iter_mut().zip(&solid.faces).find(|(f, _)| f.plane().unwrap().normal.z > 0.9).unwrap();
            let mut d = mapcraft_map::Displacement::new(1, w.as_ref().unwrap().0[0]);
            d.set_blend((0..9).map(|k| k as f64 / 8.0).collect());
            d.blend_material = Some(layer.into());
            top.disp = Some(d);
            e.insert(ROOT, NodeKind::Brush(b)).unwrap();
        }
        map.apply(e.finish());
        let size = |m: &str| (m != "tools/trigger").then_some(if m == "b" { [32, 16] } else { [64, 64] });
        let scene = build_scene(&map, &BTreeSet::new(), &BTreeSet::new(), &size, &NoStyle, false, None);
        let pictured = build_scene(&map, &BTreeSet::new(), &BTreeSet::new(), &|_| Some([64, 64]), &NoStyle, false, None);
        let trigger = &pictured.batches[&BatchKey::from("tools/trigger")];
        assert!(trigger.iter().all(|v| v.blend == 0.0 && v.tint[3] == PICTURED_TOOL_ALPHA), "a tool with a picture shows it, still ignoring blends");

        let blended = &scene.points[&BatchKey { blend: "b".into(), ..BatchKey::from("a") }];
        assert_eq!(blended.len(), 8 * 3);
        let b = map.nodes().find_map(|(_, n)| n.kind.brush()).unwrap();
        let face = b.faces.iter().find(|f| f.disp.is_some()).unwrap();
        for v in blended {
            let texel = face.texel(DVec3::from_array(v.pos.map(f64::from)));
            assert!((DVec2::from_array(v.blend_uv.map(f64::from)) - texel / DVec2::new(32.0, 16.0)).length() < 1e-4, "layer b tiles by its own size");
        }
        assert!(blended.iter().any(|v| v.blend == 1.0) && blended.iter().any(|v| v.blend == 0.0));
        let own = &scene.batches[&BatchKey::from("a")];
        assert!(own.iter().any(|v| v.blend > 0.0) && own.iter().all(|v| v.blend_uv == [0.0; 2]), "its own material in other case stays one layer");
        assert_eq!(scene.points.len(), 1, "blends stay live in front of a bake");
        assert_eq!(scene.batches.len(), 1, "tool faces ignore both");
        assert!(scene.translucent.iter().all(|v| v.blend == 0.0));
    }

    #[test]
    fn anti_tiled_faces_get_their_own_batch() {
        let mut map = Map::new();
        let mut e = map.edit();
        for material in ["a", "tools/trigger"] {
            let mut b = Brush::cuboid(Aabb::new(DVec3::ZERO, DVec3::splat(64.0)), &TexDefaults { material: material.into(), scale: 1.0 });
            b.faces[0].set_anti_tile(AntiTile::Hex);
            e.insert(ROOT, NodeKind::Brush(b)).unwrap();
        }
        map.apply(e.finish());
        let scene = build_scene(&map, &BTreeSet::new(), &BTreeSet::new(), &|_| None, &NoStyle, false, None);
        let hex = BatchKey { anti_tile: AntiTile::Hex, ..BatchKey::from("a") };
        assert_eq!(scene.batches[&hex].len(), 6);
        assert_eq!(scene.batches[&BatchKey::from("a")].len(), 30);
        assert_eq!(scene.batches.len(), 2, "tool faces stay see-through whatever they ask for");
        assert_eq!(scene.translucent.len(), 36);
    }

    #[test]
    fn untextured_brush_entity_faces_show_the_entity_color() {
        struct Green;
        impl EntityStyle for Green {
            fn color(&self, _: &str) -> Option<[u8; 3]> {
                Some([0, 255, 0])
            }

            fn trigger(&self, classname: &str) -> bool {
                classname == "trigger_multiple"
            }

            fn size(&self, _: &str) -> Option<(DVec3, DVec3)> {
                None
            }
        }
        let mut map = Map::new();
        let mut e = map.edit();
        let tex = TexDefaults { material: String::new(), scale: 1.0 };
        let clip = e.insert(ROOT, NodeKind::Entity(Entity::new("func_clip"))).unwrap();
        let clip_tex = TexDefaults { material: "tools/clip".into(), scale: 1.0 };
        let clip = e.insert(clip, NodeKind::Brush(Brush::cuboid(Aabb::new(DVec3::splat(-64.0), DVec3::ZERO), &clip_tex))).unwrap();
        let trigger = e.insert(ROOT, NodeKind::Entity(Entity::new("trigger_multiple"))).unwrap();
        e.insert(trigger, NodeKind::Brush(Brush::cuboid(Aabb::new(DVec3::ZERO, DVec3::splat(64.0)), &tex))).unwrap();
        e.insert(ROOT, NodeKind::Brush(Brush::cuboid(Aabb::new(DVec3::splat(128.0), DVec3::splat(192.0)), &tex))).unwrap();
        map.apply(e.finish());
        let scene = build_scene(&map, &BTreeSet::new(), &BTreeSet::new(), &|_| None, &Green, false, None);
        assert_eq!(scene.translucent.len(), 72);
        assert!(scene.translucent.iter().all(|v| v.tint == [0.0, 1.0, 0.0, TOOL_ALPHA]));
        assert_eq!(scene.zones.len(), 36, "a clip is no trigger");
        let picked = build_scene(&map, &BTreeSet::from([clip, trigger]), &BTreeSet::new(), &|_| Some([64, 64]), &Green, false, None);
        assert!(picked.zones.len() == 36 && picked.zones.iter().all(|v| v.tint == [1.0, 0.1, 0.1, TOOL_ALPHA]), "a selected trigger is red");
        assert_eq!(scene.batches[&BatchKey::default()].len(), 36, "an untextured world brush stays solid");
    }

    #[test]
    fn point_entities_show_their_facing() {
        let mut map = Map::new();
        let mut e = map.edit();
        let mut ent = Entity::new("info_player_start");
        ent.set("angles", "0 90 0");
        e.insert(ROOT, NodeKind::Entity(ent)).unwrap();
        e.insert(ROOT, NodeKind::Entity(Entity::new("info_target"))).unwrap();
        map.apply(e.finish());
        let scene = build_scene(&map, &BTreeSet::new(), &BTreeSet::new(), &|_| None, &NoStyle, false, None);
        assert_eq!(scene.edges.len(), 24 * 2 + 6, "only the entity with a facing gets an arrow");
        assert!(
            scene.edges.iter().any(|v| DVec3::from(v.pos.map(f64::from)).abs_diff_eq(DVec3::new(0.0, 16.0, 8.0), 1e-4)),
            "the arrow runs along +Y from the top of the box"
        );
    }

    #[test]
    fn reads_source_and_quake_lights() {
        let mut map = Map::new();
        let mut e = map.edit();
        for kv in [
            &[("classname", "light"), ("light", "200"), ("_color", "255 0 0"), ("wait", "2")][..],
            &[("classname", "light_spot"), ("_light", "0 255 0 400"), ("pitch", "-90"), ("_cone", "60")],
            &[("classname", "light_environment"), ("_light", "255 255 255 100"), ("angles", "0 0 0"), ("pitch", "-90"), ("_ambient", "255 255 255 51")],
            &[("classname", "light"), ("mangle", "90 0 0"), ("delay", "2"), ("light", "junk")],
        ] {
            let mut ent = Entity::default();
            for (k, v) in kv {
                ent.set(*k, *v);
            }
            e.insert(ROOT, NodeKind::Entity(ent)).unwrap();
        }
        map.apply(e.finish());
        let scene = build_scene(&map, &BTreeSet::new(), &BTreeSet::new(), &|_| None, &NoStyle, false, None);
        let find = |w: f32, falloff: f32| *scene.lights.iter().find(|l| l.pos[3] == w && l.color[3] == falloff).unwrap();
        let close = |a: f32, b: f32| (a - b).abs() < 1e-4;

        let quake = find(1.0, 0.0);
        assert!(close(quake.color[0], 200.0 / 255.0) && quake.color[1] == 0.0);
        assert!(close(quake.spot[3], 100.0), "linear falloff ends at light / wait");
        assert_eq!(&quake.spot[..3], &[0.0; 3], "an omni light");
        assert_eq!(quake.cone[2..], [0.5, 1.0], "shades like a lightmap, with ericw-tools' default angle scale");

        let spot = *scene.lights.iter().find(|l| l.pos[3] == 1.0 && l.spot[2] < -0.99).unwrap();
        assert!(close(spot.color[1], 400.0 / 255.0) && spot.color[3] == 2.0);
        assert!(close(spot.cone[0], 0.5));
        assert_eq!(spot.cone[3], 0.0, "a Source light shades physically");

        let sun = find(0.0, 3.0);
        assert!(close(sun.pos[2], 1.0), "points toward the sun");
        assert!(close(scene.ambient[0], 0.2));

        let aimed = *scene.lights.iter().find(|l| l.spot[1] > 0.99).unwrap();
        assert!(close(aimed.color[0], 300.0 / 255.0) && aimed.color[3] == 2.0, "bad brightness falls back to 300");
        assert_eq!(scene.lights.len(), 4);
        assert!(scene.sky.is_none(), "a Source sun brings no sky");
    }

    #[test]
    fn a_map_title_shows_in_no_view() {
        let scene = |key: &str| {
            let mut map = Map::new();
            let mut e = map.edit();
            let mut world = Entity::new("worldspawn");
            world.set(key, "200");
            e.set_kind(ROOT, NodeKind::World(world)).unwrap();
            map.apply(e.finish());
            format!("{:?}", build_scene(&map, &BTreeSet::new(), &BTreeSet::new(), &|_| None, &NoStyle, false, None))
        };
        for key in ["message", "author", "light", "_minlight", "_sunlight"] {
            assert_eq!(scene(key) != scene("message"), world_key_shows(key), "{key}");
        }
    }

    #[test]
    fn reads_quake_lightmap_keys() {
        let mut map = Map::new();
        let mut e = map.edit();
        let mut world = Entity::new("worldspawn");
        for (k, v) in [("light", "64"), ("_minlight_color", "255 128 0"), ("_sunlight", "150"), ("_sun_mangle", "90 -45 0"), ("_sunlight_color", "0.5 0.5 1")] {
            world.set(k, v);
        }
        e.set_kind(ROOT, NodeKind::World(world)).unwrap();
        let mut torch = Entity::new("light_torch_small_walltorch");
        for (k, v) in [("_color", "128 128 128"), ("delay", "5"), ("wait", "2"), ("_anglescale", "3")] {
            torch.set(k, v);
        }
        e.insert(ROOT, NodeKind::Entity(torch)).unwrap();
        map.apply(e.finish());
        let scene = build_scene(&map, &BTreeSet::new(), &BTreeSet::new(), &|_| None, &NoStyle, false, None);
        let close = |a: f32, b: f32| (a - b).abs() < 1e-4;

        let torch = scene.lights.iter().find(|l| l.pos[3] == 1.0).unwrap();
        assert!(close(torch.color[0], 128.0 / 255.0 * 300.0 / 255.0), "Quake colors stay gamma encoded, as the lightmap is");
        assert!(torch.color[3] == 5.0 && close(torch.spot[3], 64.0), "delay 5 falls off over 128 units / wait");
        assert_eq!(torch.cone[2], 1.0, "the angle scale is at most 1");

        assert!(close(scene.minlight[0], 64.0 / 255.0) && close(scene.minlight[1], 128.0 / 255.0 * 64.0 / 255.0) && scene.minlight[2] == 0.0);
        let sun = scene.lights.iter().find(|l| l.pos[3] == 0.0).unwrap();
        assert!(close(sun.pos[1], -0.70710677) && close(sun.pos[2], 0.70710677), "points back up along the sunlight");
        assert!(close(sun.color[0], 0.5 * 150.0 / 255.0) && close(sun.color[2], 150.0 / 255.0) && sun.color[3] == 3.0);
        assert_eq!(sun.cone[2..], [0.5, 1.0]);
    }

    #[test]
    fn invalid_environment_never_sends_nonfinite_values_to_gpu() {
        let mut e = Entity { classname: "light_environment".into(), ..Entity::default() };
        e.set("sun_energy", "1e300");
        e.set("angles", "NaN inf 0");
        e.set("sky_top_color", "NaN 0 0");
        e.set("ambient_energy", "inf");
        let (sun, sky, warnings) = read_environment(&e).unwrap();
        assert!(sun.pos.iter().chain(sun.color.iter()).all(|v| v.is_finite()));
        assert!(sky.top.iter().all(|v| v.is_finite()));
        assert!(sky.ambient.is_finite());
        assert_eq!(warnings.len(), 4);
    }

    #[test]
    fn reads_the_godot_environment() {
        let mut map = Map::new();
        let mut e = map.edit();
        let mut ent = Entity::default();
        ent.set("classname", "light_environment");
        ent.set("angles", "90 0 0");
        ent.set("sun_energy", "2");
        ent.set("sky_top_color", "255 0 0");
        e.insert(ROOT, NodeKind::Entity(ent)).unwrap();
        map.apply(e.finish());
        let scene = build_scene(&map, &BTreeSet::new(), &BTreeSet::new(), &|_| None, &NoStyle, false, None);
        let sun = scene.lights[0];
        assert!(sun.pos[3] == 0.0 && (sun.pos[2] - 1.0).abs() < 1e-4, "pitch 90 shines straight down");
        assert!((sun.color[0] - 2.0).abs() < 1e-4, "the default white sun at energy 2");
        let sky = scene.sky.unwrap();
        assert_eq!(sky.top, [1.0, 0.0, 0.0]);
        assert!((sky.horizon[0] - 0.72f32.powf(2.2)).abs() < 1e-4 && sky.ambient == 1.0, "unset keys take the addon's defaults");
    }

    struct Props(Arc<Model>);

    impl EntityStyle for Props {
        fn color(&self, _: &str) -> Option<[u8; 3]> {
            None
        }

        fn size(&self, _: &str) -> Option<(DVec3, DVec3)> {
            None
        }

        fn model(&self, e: &Entity) -> Option<Arc<Model>> {
            (e.get("model") == Some("quad.glb")).then(|| self.0.clone())
        }
    }

    #[test]
    fn draws_models_in_place_of_boxes() {
        let quad = crate::model::load_gltf("quad.glb", &crate::model::tests::quad_glb(), &|_| None, 10.0).unwrap();
        let mut map = Map::new();
        let mut e = map.edit();
        let mut prop = Entity::new("prop_static");
        prop.set("model", "quad.glb");
        prop.set("origin", "100 0 0");
        let id = e.insert(ROOT, NodeKind::Entity(prop.clone())).unwrap();
        map.apply(e.finish());
        let style = Props(Arc::new(quad));
        let (min, max) = entity_bounds(&style, &prop);
        assert!(min.abs_diff_eq(DVec3::new(100.0, 20.0, 0.0), 1e-4) && max.abs_diff_eq(DVec3::new(110.0, 20.0, 10.0), 1e-4), "{min} {max}");

        let scene = build_scene(&map, &BTreeSet::new(), &BTreeSet::new(), &|_| None, &style, false, None);
        assert_eq!(scene.points[&BatchKey::from("quad.glb#0")].len(), 6, "two triangles under the model's texture");
        assert!(!scene.points.contains_key(&BatchKey::default()), "no box");
        assert_eq!((scene.wire.points.len(), scene.wire.lines.len()), (4, 10), "five wireframe edges between four corners");
        assert!(scene.wire.lines.iter().all(|i| *i < 4) && scene.edges.is_empty());

        let scene = build_scene(&map, &BTreeSet::from([id]), &BTreeSet::new(), &|_| None, &style, false, None);
        assert_eq!(scene.selected_edges.len(), 24, "a selected model is boxed");
    }

    #[test]
    fn a_props_baked_light_rides_in_its_vertices() {
        struct Lit(Arc<Model>, Arc<Vec<[f32; 3]>>);
        impl EntityStyle for Lit {
            fn color(&self, _: &str) -> Option<[u8; 3]> {
                None
            }

            fn size(&self, _: &str) -> Option<(DVec3, DVec3)> {
                None
            }

            fn model(&self, _: &Entity) -> Option<Arc<Model>> {
                Some(self.0.clone())
            }

            fn vertex_light(&self, _: &Entity) -> Option<Arc<Vec<[f32; 3]>>> {
                Some(self.1.clone())
            }
        }
        let mut quad = crate::model::load_gltf("quad.glb", &crate::model::tests::quad_glb(), &|_| None, 10.0).unwrap();
        quad.parts[0].uv2 = (0..quad.parts[0].positions.len()).map(|i| [i as f32, 0.0]).collect();
        let mut map = Map::new();
        let mut e = map.edit();
        e.insert(ROOT, NodeKind::Entity(Entity::new("prop_static"))).unwrap();
        map.apply(e.finish());
        let build = |light: Vec<[f32; 3]>| {
            let style = Lit(Arc::new(quad.clone()), Arc::new(light));
            build_scene(&map, &BTreeSet::new(), &BTreeSet::new(), &|_| None, &style, false, None).points[&BatchKey::from("quad.glb#0")].clone()
        };
        let lit = build(vec![[0.5, 0.25, 2.0]; 4]);
        assert!(lit.iter().all(|v| v.blend_uv == [0.5, 0.25] && v.blend == -4.0), "red and green beside the blend weight, blue below zero in it");
        assert!(build(vec![[1.0; 3]; 3]).iter().all(|v| v.blend == 0.0), "a model with a vertex past the light draws by the scene's lights");
        quad.parts[0].uv2.clear();
        for (shading, blend, blend_uv) in [(Shading::Lit, 0.0, [0.0; 2]), (Shading::Glow, -1.0, [0.0; 2]), (Shading::Unlit, -3.0, [1.0; 2])] {
            quad.parts[0].shading = shading;
            let style = Lit(Arc::new(quad.clone()), Arc::new(vec![[1.0; 3]; 4]));
            let plain = build_scene(&map, &BTreeSet::new(), &BTreeSet::new(), &|_| None, &style, false, None);
            let drawn = &plain.points[&BatchKey::from("quad.glb#0")];
            assert!(drawn.iter().all(|v| v.blend == blend && v.blend_uv == blend_uv), "a part with no second UV set draws as its material is lit: {shading:?}");
        }
    }
}
