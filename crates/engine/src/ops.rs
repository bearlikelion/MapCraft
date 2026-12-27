use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use mapcraft_format::Clip;
use mapcraft_geom::{Aabb, DMat3, DMat4, DQuat, DVec2, DVec3, Plane, Solid, Winding, convex_hull, convex_hull_within};
use mapcraft_map::{Brush, BrushError, Decal, Edit, Entity, Face, FaceId, Group, NodeId, NodeKind, ROOT, Tag, TagId, TexDefaults, decal};

use crate::{EngineError, Session, is_trigger};

/// How far a corner of a collision piece may sit off a face of its brush: Source's own collision tolerance.
const PIECE_FLAT: f64 = 1.0 / 32.0;

/// The brush of a convex collision piece, unless the two differ by more than twice [`PIECE_FLAT`] anywhere.
fn piece_brush(points: &[DVec3], tex: &TexDefaults) -> Option<Brush> {
    let brush = Brush::pruned(convex_hull_within(points, PIECE_FLAT)?.into_iter().map(|p| Face::new(p, tex)).collect()).ok()?;
    let exact: Vec<Plane> = convex_hull(points)?.iter().filter_map(|p| Plane::from_points(p[0], p[1], p[2])).collect();
    let made: Vec<Plane> = brush.faces.iter().filter_map(Face::plane).collect();
    let within = |planes: &[Plane], p: &DVec3| planes.iter().all(|pl| pl.distance(*p) <= 2.0 * PIECE_FLAT);
    (points.iter().all(|p| within(&made, p)) && brush.vertices().ok()?.iter().all(|v| within(&exact, v))).then_some(brush)
}

/// Brush shapes the block tool can draw.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Shape {
    #[default]
    Block,
    Wedge,
    Cylinder(usize),
    Spike(usize),
    Sphere(usize),
    /// Degrees of `arc` starting `start` degrees off +X, with walls `thickness` deep.
    Arch {
        sides: usize,
        arc: f64,
        start: f64,
        thickness: f64,
    },
}

impl Shape {
    /// The brushes this shape makes filling `bounds`, without adding them to a map.
    pub fn brushes(self, bounds: Aabb, tex: &TexDefaults) -> Result<Vec<Brush>, BrushError> {
        Ok(match self {
            Shape::Block => vec![Brush::cuboid(bounds, tex)],
            Shape::Wedge => vec![Brush::wedge(bounds, tex)?],
            Shape::Cylinder(n) => vec![Brush::cylinder(bounds, n, tex)?],
            Shape::Spike(n) => vec![Brush::spike(bounds, n, tex)?],
            Shape::Sphere(n) => vec![Brush::sphere(bounds, n, tex)?],
            Shape::Arch { sides, arc, start, thickness } => Brush::arch(bounds, sides, arc, start, thickness, tex)?,
        })
    }
}

/// Whether the brushes fill `hull`; overlaps count once per pair, so triple overlaps can only refuse a fine merge.
fn fills(brushes: &[Brush], hull: &Brush) -> Result<bool, BrushError> {
    let volume = |b: &Brush| b.solid().map(|s| s.volume());
    let mut covered = 0.0;
    for (i, a) in brushes.iter().enumerate() {
        covered += volume(a)?;
        for b in &brushes[i + 1..] {
            covered -= a.intersect(b).map_or(Ok(0.0), |both| volume(&both))?;
        }
    }
    let total = volume(hull)?;
    Ok(total - covered <= total * 1e-6 + 1.0)
}

fn displaced_faces(brushes: &[Brush]) -> usize {
    brushes.iter().flat_map(|b| &b.faces).filter(|f| f.disp.is_some()).count()
}

fn flattened_notice(n: usize) -> Option<String> {
    match n {
        0 => None,
        1 => Some("1 displacement changed shape and came out flat".into()),
        n => Some(format!("{n} displacements changed shape and came out flat")),
    }
}

/// What dragging a face does (TrenchBroom's extrude tool).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExtrudeMode {
    /// Move the face's plane, stretching the faces around it.
    Resize,
    /// Push the face along its normal keeping its shape, adding sides square to it.
    AlongNormal,
    /// Leave the brush and add a new one in the dragged volume, or split it when dragged inward.
    Split,
    /// Add a new brush between the face and a moved copy of it.
    Stamp,
    /// Move the face's corners so it keeps its shape; the faces around it tilt to follow.
    Slide,
}

/// How far a face drag moves its faces.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Push {
    /// Each face this far along its own normal.
    Distance(f64),
    /// Every face by one world offset, so faces across a seam move together; all but a slide use only its part along each face's normal.
    Offset(DVec3),
}

const NO_VOLUME: EngineError = EngineError::Refused("that would leave no volume");

/// Whether a node makes its contents anew when it is edited or its source changes.
fn rebuilds(kind: &NodeKind) -> bool {
    matches!(kind, NodeKind::Group(g) if g.generator.is_some() || g.curve.is_some() || g.link.as_ref().is_some_and(|l| l.source.is_some()))
}

/// How many texels each face's texture shifts as its corners move to `tops`, so it still runs on across the bends to its neighbors `beside` it.
fn texture_slip(faces: &[&Face], from: &[mapcraft_map::MovingFace], tops: &[Vec<DVec3>], beside: &[Vec<usize>]) -> Vec<Option<DVec2>> {
    let mut slip = vec![None; faces.len()];
    for seed in 0..faces.len() {
        let mut next = if slip[seed].is_none() { vec![seed] } else { Vec::new() };
        while let Some(i) = next.pop() {
            let at = *slip[i].get_or_insert(DVec2::ZERO);
            for &j in &beside[i] {
                let moved = from[i].0.iter().zip(&tops[i]).find(|(p, _)| slip[j].is_none() && from[j].0.iter().any(|q| q.distance(**p) < mapcraft_geom::JOIN));
                if let Some((p, to)) = moved {
                    slip[j] = Some(at + (faces[i].texel(*to) - faces[i].texel(*p)) - (faces[j].texel(*to) - faces[j].texel(*p)));
                    next.push(j);
                }
            }
        }
    }
    slip
}

/// Which side of a clip plane to keep.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClipKeep {
    Front,
    Back,
    Both,
}

fn fmt_num(v: f64) -> String {
    let r = (v * 1e4).round() / 1e4;
    if r == r.trunc() { format!("{r:.0}") } else { format!("{r}") }
}

fn fmt_vec(v: DVec3) -> String {
    format!("{} {} {}", fmt_num(v.x), fmt_num(v.y), fmt_num(v.z))
}

/// An entity's uniform model scale, read as the renderer and the Godot importer read it.
pub fn model_scale(e: &Entity) -> f64 {
    ["scale", "modelscale"].iter().find_map(|k| e.get(k)?.split_whitespace().next()?.parse::<f64>().ok()).filter(|s| s.is_finite() && *s > 0.0).unwrap_or(1.0)
}

/// A model scale of `base` stretched by `factor`: whole numbers from 1 up when snapping, hundredths otherwise.
pub fn dragged_model_scale(base: f64, factor: f64, snap: bool) -> f64 {
    let v = base * factor;
    if !v.is_finite() {
        return base;
    }
    if snap { v.round().max(1.0) } else { ((v * 100.0).round() / 100.0).max(0.01) }
}

fn is_point_entity(edit: &Edit, id: NodeId) -> bool {
    edit.node(id).is_some_and(|n| matches!(n.kind, NodeKind::Entity(_)) && n.children.is_empty())
}

fn clear_materials(edit: &mut Edit, id: NodeId) -> Result<(), EngineError> {
    let Some(mut b) = edit.node(id).and_then(|n| n.kind.brush()).cloned() else { return Ok(()) };
    b.faces.iter_mut().for_each(|f| f.material.clear());
    edit.set_kind(id, NodeKind::Brush(b))?;
    Ok(())
}

/// An origin and angles after `m`; turns about Z (the usual case) carry over to the yaw.
pub(crate) fn moved_placement(m: &DMat4, origin: DVec3, mut angles: DVec3) -> (DVec3, DVec3) {
    let x = m.x_axis.truncate();
    if m.z_axis.truncate().normalize_or_zero().abs_diff_eq(DVec3::Z, 1e-9) {
        angles.y = (angles.y + x.y.atan2(x.x).to_degrees()).rem_euclid(360.0);
    }
    (m.transform_point3(origin), angles)
}

/// A decal's width, height and depth after `m` stretches it along its own axes.
fn stretch_decal(ent: &mut Entity, m: &DMat4) {
    let Some(d) = Decal::of(ent) else { return };
    let axes = DMat3::from_mat4(*m);
    for (key, axis, size) in [("width", d.right, d.half.x * 2.0), ("height", d.up, d.half.y * 2.0), ("depth", d.normal, d.depth)] {
        let factor = (axes * axis).length();
        if factor.is_finite() && factor > 1e-9 && (factor - 1.0).abs() > 1e-9 {
            ent.set(key, fmt_num(size * factor));
        }
    }
}

/// A group's generator placement and mirror plane moved by `m`, so they stay with its children.
fn moved_group(mut g: Group, m: &DMat4) -> Group {
    if let Some(generator) = &mut g.generator {
        let before = crate::generator_transform(generator);
        (generator.origin, generator.angles) = moved_placement(m, generator.origin, generator.angles);
        let rest = crate::prefab::placement(generator.origin, generator.angles).inverse() * *m * before;
        generator.stretch = Some(DMat3::from_mat4(rest)).filter(|s| !s.abs_diff_eq(DMat3::IDENTITY, 1e-9)).map(Box::new);
    }
    g.mirror = g.mirror.map(|mirror| mirror.transformed(m));
    g.link = g.link.map(|l| Box::new(l.transformed(m)));
    g
}

/// A brush, entity, prefab or group placement moved by `m`; `None` for kinds placed by their children.
/// Pitch, yaw and roll after turning `angles` by the rotation in `m`, in the order models are drawn: yaw about Z, pitch about Y, roll about X.
/// `None` when `m` does not turn, or mirrors.
pub(crate) fn turned_angles(m: &DMat4, angles: DVec3) -> Option<DVec3> {
    let axes = DMat3::from_mat4(*m);
    let turn = DMat3::from_cols(axes.x_axis.normalize_or_zero(), axes.y_axis.normalize_or_zero(), axes.z_axis.normalize_or_zero());
    if turn.determinant() <= 0.0 || turn.abs_diff_eq(DMat3::IDENTITY, 1e-9) {
        return None;
    }
    let (p, y, r) = (angles.x.to_radians(), angles.y.to_radians(), angles.z.to_radians());
    let before = DQuat::from_rotation_z(y) * DQuat::from_rotation_y(p) * DQuat::from_rotation_x(r);
    let (yaw, pitch, roll) = (DQuat::from_mat3(&turn) * before).normalize().to_euler(mapcraft_geom::EulerRot::ZYX);
    let tidy = |d: f64| if d.abs() < 1e-9 { 0.0 } else { d };
    Some(DVec3::new(tidy(pitch.to_degrees()), tidy(yaw.to_degrees().rem_euclid(360.0)), tidy(roll.to_degrees())))
}

pub(crate) fn transform_kind(kind: NodeKind, m: &DMat4, lock: bool, point: bool) -> Result<Option<NodeKind>, EngineError> {
    Ok(Some(match kind {
        NodeKind::Brush(b) => NodeKind::Brush(b.transformed(m, lock)?),
        // Copies of a curve group keep its brushes but stop following its sources.
        NodeKind::Group(g) => NodeKind::Group(Group { curve: None, ..moved_group(g, m) }),
        NodeKind::Entity(mut ent) if point => {
            let origin = ent.origin().unwrap_or_default();
            stretch_decal(&mut ent, m);
            ent.set("origin", fmt_vec(m.transform_point3(origin)));
            let angles = ent.get("angles").and_then(mapcraft_map::parse_vec3);
            let yaw = ent.get("angle").and_then(|s| s.trim().parse::<f64>().ok()).filter(|y| y.is_finite());
            match (angles, yaw) {
                // A tilt needs pitch and roll, which a lone `angle` key cannot hold.
                (Some(_), _) | (None, None) => {
                    if let Some(turned) = turned_angles(m, angles.unwrap_or_default()) {
                        ent.set("angles", fmt_vec(turned));
                    }
                }
                // -1 and -2 mean straight up and straight down, which a turn about Z leaves alone.
                (None, Some(yaw)) if yaw >= 0.0 && m.determinant() > 0.0 => {
                    let turn = m.x_axis.y.atan2(m.x_axis.x).to_degrees();
                    if turn.abs() > 1e-9 {
                        ent.set("angle", fmt_num(moved_placement(m, origin, DVec3::new(0.0, yaw, 0.0)).1.y));
                    }
                }
                (None, Some(_)) => {}
            }
            NodeKind::Entity(ent)
        }
        // A brush entity's origin is the hinge its brushes turn about, so it goes where they go.
        NodeKind::Entity(mut ent) => {
            let Some(origin) = ent.origin() else { return Ok(None) };
            ent.set("origin", fmt_vec(m.transform_point3(origin)));
            NodeKind::Entity(ent)
        }
        NodeKind::Prefab(mut p) => {
            (p.origin, p.angles) = moved_placement(m, p.origin, p.angles);
            NodeKind::Prefab(p)
        }
        NodeKind::Path(p) => NodeKind::Path(p.transformed(m)),
        _ => return Ok(None),
    }))
}

/// The box the copied fragments fill. Containers count through their children, and a point entity or
/// prefab counts as its own origin, which is where its geometry hangs from.
fn fragments_box(frags: &[mapcraft_format::Fragment]) -> Option<Aabb> {
    let mut out: Option<Aabb> = None;
    for f in frags {
        let own = match &f.kind {
            NodeKind::Brush(b) => b.bounds().ok(),
            NodeKind::Entity(e) => e.origin().map(|p| Aabb::new(p, p)),
            NodeKind::Prefab(p) => Some(Aabb::new(p.origin, p.origin)),
            NodeKind::Path(p) => p.bounds(),
            _ => None,
        };
        for b in [own, fragments_box(&f.children)].into_iter().flatten() {
            out = Some(out.map_or(b, |o| o.union(&b)));
        }
    }
    out
}

/// What a copied or generated node holds once moved by `m`, its faces without ids.
pub(crate) fn placed_kind(frag: &mapcraft_format::Fragment, m: &DMat4, lock: bool) -> Result<NodeKind, EngineError> {
    let point = matches!(frag.kind, NodeKind::Entity(_)) && frag.children.is_empty();
    Ok(match transform_kind(frag.kind.clone(), m, lock, point)? {
        Some(NodeKind::Brush(mut b)) => {
            b.faces.iter_mut().for_each(|f| f.id = FaceId(0));
            NodeKind::Brush(b)
        }
        Some(k) => k,
        None => frag.kind.clone(),
    })
}

/// Inserts copied or generated nodes under `parent`, moved by `m`, with fresh face ids; returns
/// the new top-level nodes.
pub(crate) fn insert_fragments(e: &mut Edit, parent: NodeId, frags: Vec<mapcraft_format::Fragment>, m: &DMat4, lock: bool) -> Result<Vec<NodeId>, EngineError> {
    let mut roots = Vec::new();
    let mut ids: BTreeMap<NodeId, NodeId> = BTreeMap::new();
    let mut tubes = Vec::new();
    let mut stack: Vec<(mapcraft_format::Fragment, NodeId, bool)> = frags.into_iter().rev().map(|f| (f, parent, true)).collect();
    while let Some((frag, parent, root)) = stack.pop() {
        if matches!(frag.kind, NodeKind::World(_)) {
            continue;
        }
        let tube = crate::curves::tube_of(&frag.kind).cloned();
        let kind = placed_kind(&frag, m, lock)?;
        let id = e.insert(parent, kind)?;
        crate::shader::put_shader(e, id, frag.shader)?;
        if frag.hidden || !frag.tags.is_empty() {
            e.update(id, |h, _, t, _| (*h, *t) = (frag.hidden, frag.tags))?;
        }
        ids.extend(frag.id.map(|old| (old, id)));
        tubes.extend(tube.map(|t| (id, t)));
        if root {
            roots.push(id);
        }
        stack.extend(frag.children.into_iter().rev().map(|c| (c, id, false)));
    }
    // A linked copy inserted with its original follows the new one.
    for id in ids.values() {
        let Some(NodeKind::Group(g)) = e.node(*id).map(|n| &n.kind) else { continue };
        let Some((link, source)) = g.link.as_deref().and_then(|l| Some((*l, *ids.get(&l.source?)?))) else { continue };
        let link = Some(Box::new(mapcraft_map::Link { source: Some(source), ..link }));
        e.set_kind(*id, NodeKind::Group(Group { link, ..g.clone() }))?;
    }
    crate::curves::follow_copies(e, tubes, &ids, m)?;
    Ok(roots)
}

/// Adds the copied tags that `have` lacks, matched by name, and returns the id each one has there.
fn merge_tags(have: &mut Vec<Tag>, copied: &[Tag]) -> BTreeMap<TagId, TagId> {
    let mut ids = BTreeMap::new();
    let old = have.len();
    for t in copied {
        let found = have.iter().find(|h| h.id == t.id && h.name == t.name).or_else(|| have.iter().find(|h| h.name == t.name)).map(|h| h.id);
        let id = found.unwrap_or_else(|| {
            let id = TagId(have.iter().map(|h| h.id.0).max().unwrap_or(0).saturating_add(1));
            have.push(Tag { id, ..t.clone() });
            id
        });
        ids.insert(t.id, id);
    }
    for t in have.iter_mut().skip(old) {
        t.parent = t.parent.and_then(|p| ids.get(&p).copied());
    }
    ids
}

impl Session {
    pub(crate) fn require_selection(&self) -> Result<Vec<NodeId>, EngineError> {
        if self.selection.is_empty() { Err(EngineError::NothingSelected) } else { Ok(self.selection.iter().copied().collect()) }
    }

    /// Brushes, point entities and prefabs inside the selection.
    fn selected_leaves(&self) -> Vec<NodeId> {
        self.leaves_of(self.selection.iter().copied())
    }

    /// Brushes, point entities and prefabs inside `roots`.
    fn leaves_of(&self, roots: impl IntoIterator<Item = NodeId>) -> Vec<NodeId> {
        let mut out = BTreeSet::new();
        for id in roots {
            for n in self.map.subtree(id) {
                if let Some(node) = self.map.get(n) {
                    match &node.kind {
                        NodeKind::Brush(_) | NodeKind::Prefab(_) | NodeKind::Path(_) => {
                            out.insert(n);
                        }
                        NodeKind::Entity(_) if node.children.is_empty() => {
                            out.insert(n);
                        }
                        _ => {}
                    }
                }
            }
        }
        out.into_iter().collect()
    }

    pub fn selected_brushes(&self) -> Vec<NodeId> {
        self.selected_leaves().into_iter().filter(|id| self.map.get(*id).is_some_and(|n| n.kind.brush().is_some())).collect()
    }

    /// What the shape tools make brushes of.
    pub fn brush_tex(&self) -> TexDefaults {
        TexDefaults { material: self.new_brush_material.clone().unwrap_or_else(|| self.tex.material.clone()), scale: self.tex.scale }
    }

    /// Makes a brush spanning the two picked faces, the convex hull of their corners.
    pub fn merge_faces(&mut self) -> Result<NodeId, EngineError> {
        if self.face_selection.len() != 2 {
            return Err(EngineError::Refused("pick two faces to merge"));
        }
        let mut points = Vec::new();
        for (id, face) in &self.face_selection {
            let Some(b) = self.map.get(*id).and_then(|n| n.kind.brush()) else { continue };
            let solid = b.solid()?;
            let winding = b.faces.iter().position(|f| f.id == *face).and_then(|i| solid.faces.get(i)?.as_ref());
            points.extend(winding.into_iter().flat_map(|w| w.0.iter().copied()));
        }
        let brush = Brush::from_vertices(&points, &[], &self.tex)?;
        brush.solid()?;
        let mut e = self.map.edit();
        let id = e.insert(self.active_parent, NodeKind::Brush(brush))?;
        let c = e.finish();
        self.apply("Merge faces", c);
        self.face_selection.clear();
        self.selection = BTreeSet::from([id]);
        Ok(id)
    }

    /// Gives each prop a group of clip brushes, one for each of its convex collision `pieces` (in map space), and turns the prop's own collision off, so the pieces can be edited as brushes.
    /// A prop with a piece no brush matches keeps its own collision; returns how many brushes were made and how many props were left that way.
    pub fn collision_to_brushes(&mut self, props: &[(NodeId, String, Vec<Vec<DVec3>>)]) -> Result<(usize, usize), EngineError> {
        let tex = TexDefaults { material: mapcraft_map::CLIP_MATERIAL.into(), scale: self.tex.scale };
        let mut e = self.map.edit();
        let (mut made, mut left) = (0, 0);
        let mut groups = BTreeSet::new();
        for (id, name, pieces) in props {
            let Some((parent, NodeKind::Entity(ent))) = self.map.get(*id).and_then(|n| Some((n.parent?, &n.kind))) else { continue };
            let Some(brushes) = pieces.iter().map(|p| piece_brush(p, &tex)).collect::<Option<Vec<Brush>>>().filter(|b| !b.is_empty()) else {
                left += 1;
                continue;
            };
            let group = e.insert(parent, NodeKind::Group(Group { name: format!("{name} collision"), ..Group::default() }))?;
            made += brushes.len();
            for b in brushes {
                e.insert(group, NodeKind::Brush(b))?;
            }
            let mut ent = ent.clone();
            ent.set("collision", "none");
            e.set_kind(*id, NodeKind::Entity(ent))?;
            groups.insert(group);
        }
        if groups.is_empty() {
            return Err(EngineError::Refused("select props whose models list collision pieces that brushes can match"));
        }
        let c = e.finish();
        self.apply("Collision to brushes", c);
        self.selection = groups;
        Ok((made, left))
    }

    /// Stops faces that lie wholly inside another brush's face on the same plane from drawing, and picks the ones that only partly overlap.
    pub fn fix_z_fighting(&mut self) -> Result<(), EngineError> {
        let found = mapcraft_map::z_fighting(&self.map);
        let nodraw = self.nodraw.clone();
        if !found.hidden.is_empty() {
            self.edit_face_set(&found.hidden, "Fix z-fighting", None, |f| f.material.clone_from(&nodraw))?;
        }
        let plural = |n: usize| if n == 1 { "face" } else { "faces" };
        let (hidden, partial) = (found.hidden.len(), found.partial.len());
        self.notice = Some(match (hidden, partial) {
            (0, 0) => "No z-fighting faces found".into(),
            (h, 0) => format!("{h} z-fighting {} set to {nodraw}", plural(h)),
            (0, p) => format!("{p} {} only partly overlap and are picked: resize or carve their brushes", plural(p)),
            (h, p) => format!("{h} z-fighting {} set to {nodraw}; {p} more only partly overlap and are picked: resize or carve their brushes", plural(h)),
        });
        if partial > 0 {
            self.selection.clear();
            self.face_selection = found.partial;
        }
        Ok(())
    }

    pub fn create_brush(&mut self, bounds: Aabb) -> Result<NodeId, EngineError> {
        let brush = Brush::cuboid(bounds, &self.brush_tex());
        brush.solid()?;
        let mut e = self.map.edit();
        let id = e.insert(self.active_parent, NodeKind::Brush(brush))?;
        let c = e.finish();
        self.apply("Create brush", c);
        self.selection = BTreeSet::from([id]);
        Ok(id)
    }

    /// Creates the brushes of `shape` filling `bounds` and selects them; several brushes come in a group.
    pub fn create_shape(&mut self, shape: Shape, bounds: Aabb) -> Result<Vec<NodeId>, EngineError> {
        let brushes = shape.brushes(bounds, &self.brush_tex())?;
        let mut e = self.map.edit();
        let group =
            if brushes.len() > 1 { Some(e.insert(self.active_parent, NodeKind::Group(Group { name: "Arch".into(), ..Group::default() }))?) } else { None };
        let mut ids = Vec::new();
        for b in brushes {
            b.solid()?;
            ids.push(e.insert(group.unwrap_or(self.active_parent), NodeKind::Brush(b))?);
        }
        let c = e.finish();
        self.apply("Create brush", c);
        self.selection = group.map_or_else(|| ids.iter().copied().collect(), |g| BTreeSet::from([g]));
        Ok(ids)
    }

    /// Draws `shape` as a new brush entity of `classname` with `properties`, in one undo step; a trigger's brushes are untextured.
    pub fn create_brush_entity(&mut self, shape: Shape, bounds: Aabb, classname: &str, properties: Vec<(String, String)>) -> Result<NodeId, EngineError> {
        let brushes = shape.brushes(bounds, &self.brush_tex())?;
        let mut entity = Entity::new(classname);
        entity.properties = properties;
        let trigger = is_trigger(&self.triggers, classname);
        let mut e = self.map.edit();
        let ent = e.insert(self.active_parent, NodeKind::Entity(entity))?;
        for mut b in brushes {
            b.solid()?;
            if trigger {
                b.faces.iter_mut().for_each(|f| f.material.clear());
            }
            e.insert(ent, NodeKind::Brush(b))?;
        }
        let c = e.finish();
        self.apply(&format!("Create {classname}"), c);
        self.selection = BTreeSet::from([ent]);
        Ok(ent)
    }

    /// Center of the selection's bounds, with point entities counted as their origin.
    pub fn selection_center(&self) -> Option<DVec3> {
        self.bounds_of(self.selection.iter().copied()).map(|b| b.center())
    }

    /// Bounds of `roots` and everything inside them, with point entities counted as their origin.
    pub fn bounds_of(&self, roots: impl IntoIterator<Item = NodeId>) -> Option<Aabb> {
        let roots: Vec<NodeId> = roots.into_iter().collect();
        let linked = roots.iter().any(|r| self.map.subtree(*r).iter().any(|n| mapcraft_map::link::copy_of(&self.map, *n).is_some()));
        // Linked copies hold nothing real, so their bounds come from the expanded map.
        let full = linked.then(|| mapcraft_map::mirror::expand(&self.map).0);
        let map = full.as_ref().unwrap_or(&self.map);
        let mut pts = Vec::new();
        let leaves: BTreeSet<NodeId> = roots.iter().flat_map(|r| map.subtree(*r)).collect();
        for id in leaves {
            match map.get(id).map(|n| &n.kind) {
                Some(NodeKind::Brush(b)) => {
                    if let Ok(bb) = b.bounds() {
                        pts.extend([bb.min, bb.max]);
                    }
                }
                Some(NodeKind::Entity(e)) if map.get(id).is_some_and(|n| n.children.is_empty()) => pts.extend(e.origin()),
                Some(NodeKind::Prefab(p)) => pts.push(p.origin),
                Some(NodeKind::Path(p)) => pts.extend(p.bounds().map(|b| [b.min, b.max]).into_iter().flatten()),
                _ => {}
            }
        }
        Aabb::from_points(pts)
    }

    /// Rotates the selection about an axis through its center.
    pub fn rotate_selection(&mut self, axis: DVec3, degrees: f64) -> Result<(), EngineError> {
        let c = self.selection_center().ok_or(EngineError::NothingSelected)?;
        let m = DMat4::from_translation(c)
            * DMat4::from_quat(DQuat::from_axis_angle(axis.normalize_or(DVec3::Z), degrees.to_radians()))
            * DMat4::from_translation(-c);
        self.transform_selection(&m, "Rotate", None)
    }

    /// Mirrors the selection along a world axis (0, 1 or 2) through its center.
    pub fn flip_selection(&mut self, axis: usize) -> Result<(), EngineError> {
        let c = self.selection_center().ok_or(EngineError::NothingSelected)?;
        let mut s = DVec3::ONE;
        if let Some(v) = s.as_mut().get_mut(axis) {
            *v = -1.0;
        }
        let m = DMat4::from_translation(c) * DMat4::from_scale(s) * DMat4::from_translation(-c);
        self.transform_selection(&m, "Flip", None)
    }

    /// Replaces the selected brushes with the convex hull around them.
    pub fn merge_selection(&mut self) -> Result<NodeId, EngineError> {
        let ids = self.selected_brushes();
        let brushes: Vec<Brush> = ids.iter().filter_map(|id| self.map.get(*id)?.kind.brush().cloned()).collect();
        if brushes.len() < 2 {
            return Err(EngineError::NothingSelected);
        }
        let merged = Brush::merge(&brushes)?;
        let flattened = displaced_faces(&brushes).saturating_sub(displaced_faces(std::slice::from_ref(&merged)));
        if !fills(&brushes, &merged)? {
            return Err(EngineError::Refused("those brushes don't make one convex shape, so merging would fill in the gaps; group them instead"));
        }
        let parent = ids.first().and_then(|id| self.map.get(*id)?.parent).unwrap_or(ROOT);
        let mut e = self.map.edit();
        for id in &ids {
            e.remove(*id)?;
        }
        let id = e.insert(parent, NodeKind::Brush(merged))?;
        let c = e.finish();
        self.apply("Merge", c);
        self.notice = flattened_notice(flattened);
        self.selection = BTreeSet::from([id]);
        Ok(id)
    }

    /// Moves brush corners: every selected brush corner at `from` goes to `to`, and each brush is
    /// rebuilt as the convex hull of its corners.
    pub fn move_vertices(&mut self, moves: &[(DVec3, DVec3)], coalesce: Option<&str>) -> Result<(), EngineError> {
        let ids = self.selected_brushes();
        let mut e = self.map.edit();
        for id in ids {
            let Some(b) = e.node(id).and_then(|n| n.kind.brush()).cloned() else { continue };
            let mut verts = b.vertices()?;
            let mut changed = false;
            for v in &mut verts {
                if let Some((_, to)) = moves.iter().find(|(from, _)| from.distance_squared(*v) < 1e-4) {
                    *v = *to;
                    changed = true;
                }
            }
            if changed {
                e.set_kind(id, NodeKind::Brush(Brush::from_vertices(&verts, &b.faces, &self.tex)?.like(&b)))?;
            }
        }
        let c = e.finish();
        self.apply_coalesced("Move vertices", c, coalesce);
        Ok(())
    }

    /// The selected faces a drag on `face` moves, with their polygons: those in its plane and opposite ones overlapping it across a seam.
    pub fn extrude_group(&self, id: NodeId, face: FaceId) -> Vec<(NodeId, FaceId, Winding)> {
        let solids: Vec<(NodeId, &Brush, Solid)> = self
            .selected_brushes()
            .into_iter()
            .filter_map(|b| {
                let brush = self.map.get(b)?.kind.brush()?;
                Some((b, brush, brush.solid().ok()?))
            })
            .collect();
        let picked = solids.iter().find(|(b, ..)| *b == id).and_then(|(_, brush, solid)| {
            let i = brush.faces.iter().position(|f| f.id == face)?;
            Some((brush.faces.get(i)?.plane()?, solid.faces.get(i)?.clone()?))
        });
        let Some((plane, outline)) = picked else { return Vec::new() };
        let mut out = Vec::new();
        for (b, brush, solid) in &solids {
            for (f, w) in brush.faces.iter().zip(&solid.faces) {
                let (Some(w), Some(p)) = (w, f.plane()) else { continue };
                if p.approx_eq(&plane, 1e-3) || (p.approx_eq(&plane.flipped(), 1e-3) && w.overlaps(&outline)) {
                    out.push((*b, f.id, w.clone()));
                }
            }
        }
        out
    }

    /// Where a brush growing out of brush `id` goes: beside it, but outside the groups that rebuild their contents and would wipe it.
    fn outgrowth_parent(&self, id: NodeId) -> NodeId {
        let above = self.map.ancestors(id);
        let outside = above.iter().rposition(|a| self.map.get(*a).is_some_and(|n| rebuilds(&n.kind))).map_or(0, |i| i + 1);
        above.get(outside).copied().unwrap_or(self.active_parent)
    }

    /// One step of a face drag. `faces` are the brushes as they were when the drag began, each
    /// with the face being dragged; `created` are the brushes the previous step added, which this
    /// step replaces. Neighboring faces that bend stay joined, stamps and pushes along the normal by a miter.
    /// Returns the brushes this step added. Steps sharing `coalesce` undo together.
    pub fn extrude(
        &mut self,
        faces: &[(NodeId, Brush, FaceId)],
        push: Push,
        mode: ExtrudeMode,
        created: &[NodeId],
        coalesce: Option<&str>,
    ) -> Result<Vec<NodeId>, EngineError> {
        let mut e = self.map.edit();
        let mut spare: Vec<NodeId> = created.iter().copied().filter(|id| self.map.get(*id).is_some()).collect();
        let lock = self.texture_lock;
        let label = match mode {
            ExtrudeMode::Resize | ExtrudeMode::AlongNormal => "Extrude",
            ExtrudeMode::Split => "Split",
            ExtrudeMode::Stamp => "Stamp",
            ExtrudeMode::Slide => "Slide",
        };
        let mut brushes: BTreeMap<NodeId, (&Brush, Vec<usize>)> = BTreeMap::new();
        let mut moves = Vec::with_capacity(faces.len());
        for (id, orig, face_id) in faces {
            let Some(face) = orig.faces.iter().find(|f| f.id == *face_id) else { continue };
            let Some(plane) = face.plane() else { continue };
            let shift = match push {
                Push::Distance(d) => plane.normal * d,
                Push::Offset(v) => v,
            };
            brushes.entry(*id).or_insert((orig, Vec::new())).1.push(moves.len());
            moves.push((*id, orig, face, plane.normal, shift, shift.dot(plane.normal)));
        }
        let outward = !moves.is_empty() && moves.iter().all(|m| m.5 > 1e-9);
        // Growing two faces of one brush leaves no plane to split the new brushes off at, so they are stamped.
        let mode = if mode == ExtrudeMode::Split && outward && brushes.len() < moves.len() { ExtrudeMode::Stamp } else { mode };
        if mode == ExtrudeMode::Stamp && !outward {
            return Err(EngineError::Refused("stamps go outward"));
        }
        let mut polygons = Vec::new();
        let (mut tops, mut beside) = (Vec::new(), Vec::new());
        if matches!(mode, ExtrudeMode::Stamp | ExtrudeMode::AlongNormal) && moves.iter().any(|m| m.5 > 1e-9) {
            for (_, orig, face, normal, _, distance) in &moves {
                let solid = orig.solid()?;
                let polygon = orig.faces.iter().position(|f| f.id == face.id).and_then(|i| solid.faces.into_iter().nth(i)?).ok_or(NO_VOLUME)?;
                polygons.push((polygon.0, *normal, *distance));
            }
            (tops, beside) = mapcraft_map::mitered(&polygons)?;
        }
        for (id, (orig, group)) in &brushes {
            let picked = || group.iter().filter_map(|i| moves.get(*i));
            let new = match mode {
                ExtrudeMode::Stamp => continue,
                ExtrudeMode::Split => None,
                _ if picked().all(|m| (if mode == ExtrudeMode::Slide { m.4.length() } else { m.5.abs() }) < 1e-9) => None,
                ExtrudeMode::Slide => {
                    let ids: Vec<FaceId> = picked().map(|m| m.2.id).collect();
                    let shift = picked().next().map_or(DVec3::ZERO, |m| m.4);
                    Some(orig.slide_faces(&ids, shift, lock).ok_or(EngineError::Refused("the face would lose its shape there"))?)
                }
                ExtrudeMode::AlongNormal if picked().any(|m| m.5 > 0.0) => {
                    let to: Vec<(FaceId, &[DVec3])> = group.iter().filter_map(|i| Some((moves.get(*i)?.2.id, tops.get(*i)?.as_slice()))).collect();
                    Some(orig.sweep_faces(&to, lock).ok_or(NO_VOLUME)?)
                }
                ExtrudeMode::Resize | ExtrudeMode::AlongNormal => {
                    let by: Vec<(FaceId, f64)> = picked().map(|m| (m.2.id, m.5)).collect();
                    Some(orig.extrude_faces(&by, lock).ok_or(NO_VOLUME)?)
                }
            };
            e.set_kind(*id, NodeKind::Brush(new.unwrap_or_else(|| (*orig).clone())))?;
        }
        let slip =
            if mode == ExtrudeMode::Stamp { texture_slip(&moves.iter().map(|m| m.2).collect::<Vec<_>>(), &polygons, &tops, &beside) } else { Vec::new() };
        let mut out = Vec::new();
        for (i, (id, orig, face, normal, _, distance)) in moves.iter().enumerate() {
            let tex = TexDefaults { material: face.material.clone(), scale: face.u.scale };
            let new = match mode {
                ExtrudeMode::Stamp => {
                    let (base, top) = polygons.get(i).zip(tops.get(i)).ok_or(NO_VOLUME)?;
                    let mut face = (*face).clone();
                    let by = slip.get(i).copied().flatten().unwrap_or_default();
                    face.u.offset += by.x;
                    face.v.offset += by.y;
                    Some(orig.stamp_face(&face, &base.0, top).ok_or(EngineError::Refused("the stamp has no volume"))?)
                }
                ExtrudeMode::Split if *distance > 1e-9 => {
                    let grown = orig.extrude_faces(&[(face.id, *distance)], lock).ok_or(NO_VOLUME)?;
                    grown.split(face.points, &tex)?.0
                }
                ExtrudeMode::Split if *distance < -1e-9 => {
                    let Some(whole) = e.node(*id).and_then(|n| n.kind.brush()).cloned() else { continue };
                    let (front, back) = whole.split(face.points.map(|p| p + *normal * *distance), &tex)?;
                    // A cut past the whole brush leaves it as it was.
                    let Some(mut kept) = back else { continue };
                    kept.adopt_face(face, *normal * *distance, lock);
                    e.set_kind(*id, NodeKind::Brush(kept))?;
                    front
                }
                _ => None,
            };
            let Some(new) = new else { continue };
            let mut parent = if *distance > 0.0 { self.outgrowth_parent(*id) } else { self.map.get(*id).and_then(|n| n.parent).unwrap_or(self.active_parent) };
            if self.extrude_top_level
                && let Some(above) = e.node(parent).filter(|p| matches!(p.kind, NodeKind::Entity(_))).and_then(|p| p.parent)
            {
                parent = above;
            }
            let new = NodeKind::Brush(new.with_new_ids());
            // A brush of the previous step takes the new shape and keeps its id, so a drag redraws no more than what it moves.
            out.push(match spare.iter().position(|id| self.map.get(*id).is_some_and(|n| n.parent == Some(parent))) {
                Some(i) => {
                    let id = spare.remove(i);
                    e.set_kind(id, new)?;
                    id
                }
                None => e.insert(parent, new)?,
            });
        }
        for id in spare {
            e.remove(id)?;
        }
        let c = e.finish();
        self.apply_coalesced(label, c, coalesce);
        Ok(out)
    }

    /// Copies the selected subtrees as clipboard text.
    pub fn copy_selection(&self) -> Result<String, EngineError> {
        let sel = self.require_selection()?;
        let roots: Vec<NodeId> = sel.iter().copied().filter(|id| !self.map.ancestors(*id).iter().any(|a| self.selection.contains(a))).collect();
        let copied: BTreeSet<NodeId> = roots.iter().flat_map(|id| self.map.subtree(*id)).collect();
        // A linked copy whose original stays behind takes what it shows along, for maps without that original.
        let stray = copied.iter().any(|id| mapcraft_map::link::copy_of(&self.map, *id).is_some_and(|(source, _)| !copied.contains(&source)));
        let filled = stray.then(|| {
            let mut map = self.map.clone();
            mapcraft_map::link::expand(&mut map, &mut BTreeMap::new());
            let real: Vec<(NodeId, Group)> = map.nodes().filter_map(|(id, _)| Some((id, mapcraft_map::link::made_real(&map, id)?))).collect();
            let mut e = map.edit();
            for (id, g) in real {
                let link = e.node(id).and_then(|n| if let NodeKind::Group(g) = &n.kind { g.link.clone() } else { None });
                let _ = e.set_kind(id, NodeKind::Group(Group { link, ..g }));
            }
            let c = e.finish();
            map.apply(c);
            map
        });
        let prefabs = copied.iter().any(|id| self.map.get(*id).is_some_and(|n| matches!(n.kind, NodeKind::Prefab(_))));
        let path = self.path.as_deref().filter(|_| prefabs).and_then(Path::to_str);
        Ok(mapcraft_format::clip_to_string(filled.as_ref().unwrap_or(&self.map), &roots, &self.token, path)?)
    }

    /// The box the copied nodes fill, so a paste can be aimed at the pointer.
    pub fn clip_bounds(clip: &Clip) -> Option<Aabb> {
        fragments_box(&clip.nodes)
    }

    /// Whether `clip` was copied from this map as it is open now.
    pub fn copied_here(&self, clip: &Clip) -> bool {
        clip.from == self.token
    }

    /// Pastes clipboard text offset by `delta` and selects the copies.
    pub fn paste(&mut self, text: &str, delta: DVec3) -> Result<(), EngineError> {
        self.paste_clip(mapcraft_format::clip_from_str(text)?, delta, None)
    }

    /// Pastes `clip` in `into`, or the nearest node above it that can hold it; `None` leaves the place to the active parent and the selection.
    pub fn paste_clip(&mut self, clip: Clip, delta: DVec3, into: Option<NodeId>) -> Result<(), EngineError> {
        let parent = self.paste_parent(&clip.nodes, into);
        let here = self.copied_here(&clip);
        let mut tags = self.map.tags.clone();
        let tag_ids = merge_tags(&mut tags, &clip.tags);
        let mut nodes = clip.nodes;
        let mut ids = BTreeSet::new();
        let mut open: Vec<&mapcraft_format::Fragment> = nodes.iter().collect();
        while let Some(f) = open.pop() {
            ids.extend(f.id);
            open.extend(&f.children);
        }
        let from = clip.map.as_deref().filter(|_| !here).map(Path::new);
        let mut open: Vec<&mut mapcraft_format::Fragment> = nodes.iter_mut().collect();
        open.iter_mut().for_each(|f| f.hidden = false);
        while let Some(f) = open.pop() {
            f.tags = f.tags.iter().filter_map(|t| tag_ids.get(t).copied()).collect();
            match &mut f.kind {
                NodeKind::Group(g) => match g.link.as_ref().and_then(|l| l.source) {
                    Some(source) if ids.contains(&source) || (here && self.map.get(source).is_some()) => {
                        f.children.clear();
                        (g.boolean, g.mirror) = (false, None);
                    }
                    Some(_) => g.link = None,
                    None => {}
                },
                NodeKind::Prefab(p) => {
                    if let Some(path) = from.and_then(|from| craft_docpath::resolve_absolute(&p.path, Some(from)).ok()) {
                        p.path = self.relative_path(&path);
                    }
                }
                _ => {}
            }
            open.extend(&mut f.children);
        }
        let mut e = self.map.edit();
        if tags.len() != self.map.tags.len() {
            e.set_tags(tags);
        }
        let roots = insert_fragments(&mut e, parent, nodes, &DMat4::from_translation(delta), self.texture_lock)?;
        let c = e.finish();
        self.apply("Paste", c);
        self.selection = roots.into_iter().collect();
        Ok(())
    }

    /// Where pasted `frags` go: `into` or the active parent once one is set, else beside the selection when its nodes share a parent that can hold them.
    fn paste_parent(&self, frags: &[mapcraft_format::Fragment], into: Option<NodeId>) -> NodeId {
        let holds = |id: &NodeId| {
            self.map
                .get(*id)
                .is_some_and(|p| !rebuilds(&p.kind) && frags.iter().filter(|f| !matches!(f.kind, NodeKind::World(_))).all(|f| p.kind.can_contain(&f.kind)))
        };
        if let Some(id) = into.or((self.active_parent != ROOT).then_some(self.active_parent)) {
            return std::iter::once(id).chain(self.map.ancestors(id)).find(holds).unwrap_or(ROOT);
        }
        let mut parents = self.selection.iter().map(|id| self.map.get(*id).and_then(|n| n.parent));
        let Some(Some(first)) = parents.next() else { return ROOT };
        if holds(&first) && parents.all(|p| p == Some(first)) { first } else { ROOT }
    }

    /// Edits every selected face in one undo step.
    pub fn edit_faces(&mut self, label: &str, coalesce: Option<&str>, f: impl Fn(&mut Face)) -> Result<(), EngineError> {
        if self.face_selection.is_empty() {
            return Err(EngineError::NothingSelected);
        }
        let picks = self.face_selection.clone();
        self.edit_face_set(&picks, label, coalesce, f)
    }

    /// Edits the faces `picks` in one undo step.
    pub fn edit_face_set(&mut self, picks: &BTreeSet<(NodeId, FaceId)>, label: &str, coalesce: Option<&str>, f: impl Fn(&mut Face)) -> Result<(), EngineError> {
        let mut e = self.map.edit();
        let brushes: BTreeSet<NodeId> = picks.iter().map(|(id, _)| *id).collect();
        for id in brushes {
            let Some(mut b) = e.node(id).and_then(|n| n.kind.brush()).cloned() else { continue };
            for face in b.faces.iter_mut().filter(|x| picks.contains(&(id, x.id))) {
                f(face);
            }
            if e.node(id).and_then(|n| n.kind.brush()) != Some(&b) {
                e.set_kind(id, NodeKind::Brush(b))?;
            }
        }
        let c = e.finish();
        self.apply_coalesced(label, c, coalesce);
        Ok(())
    }

    /// Gives the picked faces `src`'s material, alignment (wrapped across shared edges) and face attributes.
    pub fn paste_face(&mut self, src: &Face) -> Result<(), EngineError> {
        self.edit_faces("Paste face", None, |f| {
            f.wrap_from(src);
            f.attrs = src.attrs.clone();
        })
    }

    /// Gives one face a material (Hammer's apply-to-face click).
    pub fn apply_material_to_face(&mut self, id: NodeId, face: FaceId) -> Result<(), EngineError> {
        let Some(mut b) = self.map.get(id).and_then(|n| n.kind.brush()).cloned() else { return Ok(()) };
        for f in b.faces.iter_mut().filter(|f| f.id == face) {
            f.material = self.tex.material.clone();
        }
        self.set_kind(id, NodeKind::Brush(b), "Apply material", None)
    }

    pub fn create_point_entity(&mut self, classname: &str, origin: DVec3, properties: Vec<(String, String)>) -> Result<NodeId, EngineError> {
        let mut ent = Entity::new(classname);
        ent.properties = properties;
        ent.set("origin", fmt_vec(origin));
        let mut e = self.map.edit();
        let id = e.insert(self.active_parent, NodeKind::Entity(ent))?;
        let c = e.finish();
        self.apply("Create entity", c);
        self.selection = BTreeSet::from([id]);
        Ok(id)
    }

    /// Places a decal of the current material as one undo step at each spot: a point, the way its surface faces and where the picture's top points.
    pub fn place_decals(&mut self, spots: &[(DVec3, DVec3, DVec3)], size: DVec2, depth: f64) -> Result<Vec<NodeId>, EngineError> {
        if self.tex.material.is_empty() {
            return Err(EngineError::Refused("pick the decal's material in the Materials panel first"));
        }
        let positive = |v: f64, default: f64| if v.is_finite() && v > 0.0 { v } else { default };
        let mut e = self.map.edit();
        let mut ids = Vec::new();
        for (at, normal, up) in spots {
            let mut ent = Entity::new(decal::CLASS);
            for (key, value) in [
                ("origin", fmt_vec(*at)),
                ("angles", fmt_vec(Decal::angles(*normal, *up))),
                ("material", self.tex.material.clone()),
                ("width", fmt_num(positive(size.x, decal::DEFAULT_SIZE))),
                ("height", fmt_num(positive(size.y, decal::DEFAULT_SIZE))),
                ("depth", fmt_num(positive(depth, decal::DEFAULT_DEPTH))),
            ] {
                ent.set(key, value);
            }
            ids.push(e.insert(self.active_parent, NodeKind::Entity(ent))?);
        }
        if ids.is_empty() {
            return Err(EngineError::Refused("pick the faces to put a decal on with the Face tool first"));
        }
        let c = e.finish();
        self.apply("Place decal", c);
        self.selection = ids.iter().copied().collect();
        Ok(ids)
    }

    /// Places a decal of the current material on the middle of each picked face.
    pub fn place_decals_on_faces(&mut self, size: DVec2) -> Result<Vec<NodeId>, EngineError> {
        let brushes: BTreeSet<NodeId> = self.face_selection.iter().map(|f| f.0).collect();
        let spots: Vec<_> = crate::uv::face_polygons(&self.map, &brushes)
            .into_iter()
            .filter(|(pick, ..)| self.face_selection.contains(pick))
            .filter_map(|(_, face, polygon)| {
                let normal = face.plane()?.normal;
                Some((Winding(polygon).center(), normal, decal::upright(normal)))
            })
            .collect();
        self.place_decals(&spots, size, decal::DEFAULT_DEPTH)
    }

    pub fn delete_selection(&mut self) -> Result<(), EngineError> {
        let ids = self.require_selection()?;
        let mut e = self.map.edit();
        for id in ids {
            if e.node(id).is_some() {
                e.remove(id)?;
            }
        }
        let c = e.finish();
        self.apply("Delete", c);
        self.selection.clear();
        Ok(())
    }

    pub fn translate_selection(&mut self, delta: DVec3, coalesce: Option<&str>) -> Result<(), EngineError> {
        self.transform_selection(&DMat4::from_translation(delta), "Move", coalesce)
    }

    /// Applies an affine transform to everything selected, honoring texture lock.
    pub fn transform_selection(&mut self, m: &DMat4, label: &str, coalesce: Option<&str>) -> Result<(), EngineError> {
        self.scale_selection(m, &[], label, coalesce)
    }

    /// Like `transform_selection`, and also sets each listed model entity's uniform scale in the same step.
    pub fn scale_selection(&mut self, m: &DMat4, models: &[(NodeId, f64)], label: &str, coalesce: Option<&str>) -> Result<(), EngineError> {
        if let Some(mesh) = self.mesh.clone().filter(|f| self.selection.len() == 1 && self.selection.contains(&f.prop)) {
            return self.transform_mesh(&mesh, m, label, coalesce);
        }
        let roots = self.require_selection()?;
        let mut e = self.map.edit();
        self.transform_nodes(&mut e, &roots, m)?;
        for (id, scale) in models {
            let Some(NodeKind::Entity(mut ent)) = e.node(*id).map(|n| n.kind.clone()) else { continue };
            if (model_scale(&ent) - scale).abs() > 1e-9 {
                let key = if ent.get("scale").is_none() && ent.get("modelscale").is_some() { "modelscale" } else { "scale" };
                ent.set(key, fmt_num(*scale));
                e.set_kind(*id, NodeKind::Entity(ent))?;
            }
        }
        let c = e.finish();
        self.apply_coalesced(label, c, coalesce);
        let map = &self.map;
        let stretched = |id: &NodeId| map.get(*id).is_some_and(|n| matches!(&n.kind, NodeKind::Group(Group { generator: Some(g), .. }) if g.stretch.is_some()));
        self.stretched = roots.iter().flat_map(|r| map.subtree(*r)).filter(stretched).collect();
        Ok(())
    }

    /// Sets one mesh's changes on prop `id` in one undo step, merging steps that share `coalesce`.
    pub fn set_mesh_edit(&mut self, id: NodeId, name: &str, edit: &mapcraft_map::mesh_edit::MeshEdit, coalesce: Option<&str>) -> Result<(), EngineError> {
        let Some(NodeKind::Entity(mut ent)) = self.map.get(id).map(|n| n.kind.clone()) else { return Err(mapcraft_map::EditError::Missing(id).into()) };
        mapcraft_map::mesh_edit::set_mesh_edit(&mut ent, name, edit);
        let mut e = self.map.edit();
        e.set_kind(id, NodeKind::Entity(ent))?;
        let c = e.finish();
        self.apply_coalesced("Edit mesh", c, coalesce);
        Ok(())
    }

    /// Moves one mesh of a prop by the world transform `m`, rewriting its `mesh.<name>.` keys.
    fn transform_mesh(&mut self, mesh: &crate::session::MeshFrame, m: &DMat4, label: &str, coalesce: Option<&str>) -> Result<(), EngineError> {
        let Some(NodeKind::Entity(mut ent)) = self.map.get(mesh.prop).map(|n| n.kind.clone()) else {
            return Err(mapcraft_map::EditError::Missing(mesh.prop).into());
        };
        let edit = mapcraft_map::mesh_edit::mesh_edits(&ent).remove(&mesh.name).unwrap_or_default();
        let local = mesh.frame.inverse() * *m * mesh.frame * edit.matrix(mesh.pivot);
        let Some(moved) = edit.with_matrix(&local, mesh.pivot) else {
            return Err(EngineError::Argument("a mesh cannot be mirrored or flattened".into()));
        };
        mapcraft_map::mesh_edit::set_mesh_edit(&mut ent, &mesh.name, &moved);
        let mut e = self.map.edit();
        e.set_kind(mesh.prop, NodeKind::Entity(ent))?;
        let c = e.finish();
        self.apply_coalesced(label, c, coalesce);
        Ok(())
    }

    /// Applies an affine transform to `roots` and everything inside them, honoring texture lock.
    fn transform_nodes(&self, e: &mut Edit, roots: &[NodeId], m: &DMat4) -> Result<(), EngineError> {
        for id in self.leaves_of(roots.iter().copied()) {
            let Some(kind) = e.node(id).map(|n| n.kind.clone()) else { continue };
            if let Some(new) = transform_kind(kind, m, self.texture_lock, is_point_entity(e, id))? {
                e.set_kind(id, new)?;
            }
        }
        let inner: BTreeSet<NodeId> = roots.iter().flat_map(|id| self.map.subtree(*id)).collect();
        for &id in &inner {
            let Some(node) = e.node(id) else { continue };
            let moved = match node.kind.clone() {
                NodeKind::Group(g) => {
                    let mut g = moved_group(g, m);
                    if let Some(op) = g.curve.as_deref_mut().filter(|op| op.sources().iter().all(|s| inner.contains(s))) {
                        op.carry(m);
                    }
                    Some(NodeKind::Group(g)).filter(|k| *k != node.kind)
                }
                kind @ NodeKind::Entity(_) if !node.children.is_empty() => transform_kind(kind, m, self.texture_lock, false)?,
                _ => None,
            };
            if let Some(kind) = moved {
                e.set_kind(id, kind)?;
            }
        }
        Ok(())
    }

    /// Rounds every corner of the selected brushes to whole units.
    pub fn snap_vertices_to_integers(&mut self) -> Result<(), EngineError> {
        let ids = self.selected_brushes();
        if ids.is_empty() {
            return Err(EngineError::NothingSelected);
        }
        let mut e = self.map.edit();
        for id in ids {
            let Some(b) = e.node(id).and_then(|n| n.kind.brush()).cloned() else { continue };
            let verts: Vec<DVec3> = b.vertices()?.into_iter().map(|v| v.round()).collect();
            e.set_kind(id, NodeKind::Brush(Brush::from_vertices(&verts, &b.faces, &self.tex)?.like(&b)))?;
        }
        let c = e.finish();
        self.apply("Snap vertices to integers", c);
        Ok(())
    }

    /// Moves each selected object onto the grid without reshaping it: its brushes' lowest corner,
    /// or a point entity's or prefab's origin, lands on the nearest grid point. A plain group or
    /// layer snaps each thing in it; generated, mirrored, linked, curve and boolean groups move as one.
    pub fn snap_selection_to_grid(&mut self) -> Result<(), EngineError> {
        self.require_selection()?;
        let mut open: Vec<NodeId> = self.selection.iter().copied().filter(|id| !self.map.ancestors(*id).iter().any(|a| self.selection.contains(a))).collect();
        let mut seen = BTreeSet::new();
        let mut objects = Vec::new();
        while let Some(id) = open.pop() {
            let Some(n) = self.map.get(id).filter(|_| seen.insert(id)) else { continue };
            let plain = match &n.kind {
                NodeKind::Layer(_) => true,
                NodeKind::Group(g) => g.generator.is_none() && g.mirror.is_none() && g.link.is_none() && g.curve.is_none() && !g.boolean,
                _ => false,
            };
            if plain {
                open.extend(&n.children);
            } else {
                objects.push(id);
            }
        }
        let mut e = self.map.edit();
        for id in objects {
            let leaves = self.leaves_of([id]);
            let corner = leaves.iter().filter_map(|l| self.map.get(*l)?.kind.brush()?.bounds().ok()).reduce(|a, b| a.union(&b)).map(|b| b.min);
            let origin = || {
                leaves.iter().find_map(|l| match &self.map.get(*l)?.kind {
                    NodeKind::Entity(ent) => ent.origin(),
                    NodeKind::Prefab(p) => Some(p.origin),
                    NodeKind::Path(p) => p.points.first().map(|q| q.pos),
                    _ => None,
                })
            };
            let Some(anchor) = corner.or_else(origin) else { continue };
            let delta = mapcraft_geom::snap(anchor, self.grid) - anchor;
            if delta.length_squared() > 1e-12 {
                self.transform_nodes(&mut e, &[id], &DMat4::from_translation(delta))?;
            }
        }
        let c = e.finish();
        if !c.is_empty() {
            self.apply("Snap to grid", c);
        }
        Ok(())
    }

    /// Copies the selection, offset by `delta`, and selects the copies.
    pub fn duplicate_selection(&mut self, delta: DVec3, coalesce: Option<&str>) -> Result<(), EngineError> {
        let roots = self.require_selection()?;
        let mut e = self.map.edit();
        let mut copies = BTreeSet::new();
        let (mut ids, mut tubes) = (BTreeMap::new(), Vec::new());
        for root in roots {
            let Some(parent) = e.node(root).and_then(|n| n.parent) else { continue };
            let mut stack = vec![(root, parent)];
            let mut first = true;
            while let Some((src, dst_parent)) = stack.pop() {
                let Some(node) = e.node(src).cloned() else { continue };
                let tube = crate::curves::tube_of(&node.kind).cloned();
                let kind = match node.kind {
                    NodeKind::Brush(b) => {
                        let mut b = b.translated(delta, self.texture_lock);
                        b.faces.iter_mut().for_each(|f| f.id = Default::default());
                        NodeKind::Brush(b)
                    }
                    NodeKind::Entity(mut ent) => {
                        if let Some(origin) = ent.origin().or(node.children.is_empty().then_some(DVec3::ZERO)) {
                            ent.set("origin", fmt_vec(origin + delta));
                        }
                        NodeKind::Entity(ent)
                    }
                    NodeKind::Prefab(mut p) => {
                        p.origin += delta;
                        NodeKind::Prefab(p)
                    }
                    NodeKind::Group(g) => NodeKind::Group(Group { curve: None, ..moved_group(g, &DMat4::from_translation(delta)) }),
                    NodeKind::Path(p) => NodeKind::Path(p.transformed(&DMat4::from_translation(delta))),
                    other => other,
                };
                let id = e.insert(dst_parent, kind)?;
                ids.insert(src, id);
                tubes.extend(tube.map(|t| (id, t)));
                crate::shader::put_shader(&mut e, id, node.shader.map(|s| (s, node.shader_params)))?;
                if std::mem::take(&mut first) {
                    copies.insert(id);
                }
                stack.extend(node.children.iter().rev().map(|c| (*c, id)));
            }
        }
        crate::curves::follow_copies(&mut e, tubes, &ids, &DMat4::IDENTITY)?;
        let c = e.finish();
        self.apply_coalesced("Duplicate", c, coalesce);
        self.selection = copies;
        Ok(())
    }

    /// Copies the selection `count` times, each copy one `step` on from the last (Hammer's Paste Special).
    pub fn array_selection(&mut self, count: usize, step: &DMat4) -> Result<(), EngineError> {
        let roots = self.require_selection()?;
        if !(1..=mapcraft_map::curve::MAX_COPIES).contains(&count) {
            return Err(EngineError::Refused("make between 1 and 256 copies"));
        }
        let mut e = self.map.edit();
        let mut copies = BTreeSet::new();
        let mut m = DMat4::IDENTITY;
        for _ in 0..count {
            m = *step * m;
            for root in &roots {
                let Some(parent) = e.node(*root).and_then(|n| n.parent) else { continue };
                let mut stack = vec![(*root, parent, true)];
                while let Some((src, dst, top)) = stack.pop() {
                    let Some(node) = e.node(src).cloned() else { continue };
                    let point = matches!(node.kind, NodeKind::Entity(_)) && node.children.is_empty();
                    let mut kind = transform_kind(node.kind.clone(), &m, self.texture_lock, point)?.unwrap_or(node.kind);
                    if let NodeKind::Brush(b) = &mut kind {
                        b.faces.iter_mut().for_each(|f| f.id = Default::default());
                    }
                    let id = e.insert(dst, kind)?;
                    crate::shader::put_shader(&mut e, id, node.shader.map(|s| (s, node.shader_params)))?;
                    if top {
                        copies.insert(id);
                    }
                    stack.extend(node.children.iter().rev().map(|c| (*c, id, false)));
                }
            }
        }
        let c = e.finish();
        self.apply("Array", c);
        self.selection = copies;
        Ok(())
    }

    fn replace_brush(e: &mut Edit, id: NodeId, parts: Vec<Brush>) -> Result<Vec<NodeId>, EngineError> {
        let parent = e.node(id).and_then(|n| n.parent).ok_or(mapcraft_map::EditError::Missing(id))?;
        let index = e.node(parent).and_then(|p| p.children.iter().position(|c| *c == id)).unwrap_or(0);
        e.remove(id)?;
        let mut out = Vec::new();
        for (i, part) in parts.into_iter().enumerate() {
            out.push(e.insert_at(parent, index + i, NodeKind::Brush(part))?);
        }
        Ok(out)
    }

    /// Subtracts the selected brushes from every other visible brush they touch (Hammer's carve).
    pub fn carve(&mut self) -> Result<(), EngineError> {
        let cutters: Vec<Brush> = self.selected_brushes().iter().filter_map(|id| self.map.get(*id)?.kind.brush().cloned()).collect();
        if cutters.is_empty() {
            return Err(EngineError::NothingSelected);
        }
        let cutter_ids: BTreeSet<NodeId> = self.selected_brushes().into_iter().collect();
        let editable = self.map.editable_nodes();
        let mut e = self.map.edit();
        let mut flattened = 0;
        let targets: Vec<(NodeId, Brush)> = self
            .map
            .nodes()
            .filter(|(id, _)| !cutter_ids.contains(id) && editable.contains(id))
            .filter_map(|(id, n)| Some((id, n.kind.brush()?.clone())))
            .collect();
        for (id, brush) in targets {
            let mut parts = vec![brush.clone()];
            for cutter in &cutters {
                parts = parts.iter().map(|p| p.subtract(cutter)).collect::<Result<Vec<_>, _>>()?.into_iter().flatten().collect();
            }
            if parts != std::slice::from_ref(&brush) {
                // A brush carved away whole is gone, not flattened.
                if !parts.is_empty() {
                    flattened += displaced_faces(std::slice::from_ref(&brush)).saturating_sub(displaced_faces(&parts));
                }
                Self::replace_brush(&mut e, id, parts)?;
            }
        }
        let c = e.finish();
        self.apply("Carve", c);
        self.notice = flattened_notice(flattened);
        Ok(())
    }

    /// Turns each selected brush into walls and selects them; walls come in a group, except inside a brush entity.
    pub fn hollow(&mut self, thickness: f64) -> Result<(), EngineError> {
        let brushes = self.selected_brushes();
        if brushes.is_empty() {
            return Err(EngineError::NothingSelected);
        }
        let mut e = self.map.edit();
        let mut walls = BTreeSet::new();
        for id in brushes {
            let Some(b) = e.node(id).and_then(|n| n.kind.brush()).cloned() else { continue };
            let made = Self::replace_brush(&mut e, id, b.hollow(thickness)?)?;
            let group = NodeKind::Group(Group { name: "Hollow".into(), ..Group::default() });
            let parent = made.first().and_then(|w| e.node(*w)?.parent).filter(|p| made.len() > 1 && e.node(*p).is_some_and(|n| n.kind.can_contain(&group)));
            let Some(parent) = parent else {
                walls.extend(made);
                continue;
            };
            let index = e.node(parent).and_then(|p| p.children.iter().position(|c| made.first() == Some(c))).unwrap_or(0);
            let group = e.insert_at(parent, index, group)?;
            for w in made {
                e.reparent(w, group, None)?;
            }
            walls.insert(group);
        }
        let c = e.finish();
        self.apply("Hollow", c);
        self.selection = walls;
        Ok(())
    }

    /// Splits the selected brushes along the plane through three points (clockwise seen from the front).
    pub fn clip(&mut self, points: [DVec3; 3], keep: ClipKeep) -> Result<(), EngineError> {
        let brushes = self.selected_brushes();
        if brushes.is_empty() {
            return Err(EngineError::NothingSelected);
        }
        let mut e = self.map.edit();
        let mut kept = BTreeSet::new();
        let mut flattened = 0;
        for id in brushes {
            let Some(b) = e.node(id).and_then(|n| n.kind.brush()).cloned() else { continue };
            let (front, back) = b.split(points, &self.tex)?;
            let halves: Vec<Brush> = front.iter().chain(&back).cloned().collect();
            flattened += displaced_faces(std::slice::from_ref(&b)).saturating_sub(displaced_faces(&halves));
            let parts: Vec<Brush> = match keep {
                ClipKeep::Front => front.into_iter().collect(),
                ClipKeep::Back => back.into_iter().collect(),
                ClipKeep::Both => front.into_iter().chain(back).collect(),
            };
            kept.extend(Self::replace_brush(&mut e, id, parts)?);
        }
        let c = e.finish();
        self.apply("Clip", c);
        self.notice = flattened_notice(flattened);
        self.selection = kept;
        Ok(())
    }

    pub fn group_selection(&mut self) -> Result<NodeId, EngineError> {
        self.wrap_selection(Group { name: "Group".into(), ..Group::default() }, "Group")
    }

    /// Moves the selection into a new group and selects it.
    pub(crate) fn wrap_selection(&mut self, group: Group, label: &str) -> Result<NodeId, EngineError> {
        let ids = self.require_selection()?;
        let parent = ids.first().and_then(|id| self.map.get(*id)?.parent).ok_or(EngineError::NothingSelected)?;
        let mut e = self.map.edit();
        let group = e.insert(parent, NodeKind::Group(group))?;
        for id in ids {
            e.reparent(id, group, None)?;
        }
        let c = e.finish();
        self.apply(label, c);
        self.selection = BTreeSet::from([group]);
        Ok(group)
    }

    pub fn ungroup_selection(&mut self) -> Result<(), EngineError> {
        let ids = self.require_selection()?;
        let mut e = self.map.edit();
        let mut freed = BTreeSet::new();
        for id in ids {
            let Some(node) = e.node(id).cloned() else { continue };
            let (NodeKind::Group(_), Some(parent)) = (&node.kind, node.parent) else { continue };
            let index = e.node(parent).and_then(|p| p.children.iter().position(|c| *c == id)).unwrap_or(0);
            let cuts = matches!(&node.kind, NodeKind::Group(g) if !g.operation.is_add()) && mapcraft_map::boolean::group_of(&self.map, id).is_some();
            for (i, child) in node.children.iter().enumerate() {
                e.reparent(*child, parent, Some(index + i))?;
                if cuts {
                    crate::boolean::set_op(&mut e, *child, mapcraft_map::Operation::Subtract)?;
                }
                freed.insert(*child);
            }
            e.remove(id)?;
        }
        let c = e.finish();
        self.apply("Ungroup", c);
        self.selection = freed;
        Ok(())
    }

    /// Moves the selected world brushes into a new brush entity; a trigger's brushes lose their materials.
    pub fn tie_to_entity(&mut self, classname: &str) -> Result<NodeId, EngineError> {
        let brushes: Vec<NodeId> = self
            .selected_brushes()
            .into_iter()
            .filter(|id| self.map.ancestors(*id).first().and_then(|p| self.map.get(*p)).is_some_and(|p| !matches!(p.kind, NodeKind::Entity(_))))
            .collect();
        let parent = brushes.first().and_then(|id| self.map.get(*id)?.parent).ok_or(EngineError::NothingSelected)?;
        let mut e = self.map.edit();
        let ent = e.insert(parent, NodeKind::Entity(Entity::new(classname)))?;
        let trigger = is_trigger(&self.triggers, classname);
        for id in brushes {
            e.reparent(id, ent, None)?;
            if trigger {
                clear_materials(&mut e, id)?;
            }
        }
        let c = e.finish();
        self.apply("Tie to entity", c);
        self.selection = BTreeSet::from([ent]);
        Ok(ent)
    }

    /// Brush entities that are selected, inside the selection or hold a selected brush.
    pub fn selected_brush_entities(&self) -> Vec<NodeId> {
        let is_brush_entity = |id: &NodeId| self.map.get(*id).is_some_and(|n| matches!(n.kind, NodeKind::Entity(_)) && !n.children.is_empty());
        let mut out = BTreeSet::new();
        for id in &self.selection {
            out.extend(self.map.subtree(*id).into_iter().filter(is_brush_entity));
            out.extend(self.map.ancestors(*id).into_iter().find(is_brush_entity));
        }
        out.into_iter().collect()
    }

    /// Sets the origin of brush entities `ids` to `at`, or to the center of each one's brushes.
    pub fn set_origins(&mut self, ids: &[NodeId], at: Option<DVec3>, coalesce: Option<&str>) -> Result<(), EngineError> {
        if ids.is_empty() {
            return Err(EngineError::Refused("select a brush entity, such as a door, first"));
        }
        let mut e = self.map.edit();
        for id in ids {
            let Some(origin) = at.or_else(|| self.bounds_of([*id]).map(|b| b.center())) else { continue };
            let Some(NodeKind::Entity(mut ent)) = e.node(*id).map(|n| n.kind.clone()) else { continue };
            ent.set("origin", fmt_vec(origin));
            e.set_kind(*id, NodeKind::Entity(ent))?;
        }
        let c = e.finish();
        if !c.is_empty() {
            self.apply_coalesced("Set origin", c, coalesce);
        }
        Ok(())
    }

    /// A brush entity of `classname` standing on the selected brushes, `height` tall: a zone fitted
    /// to a platform, untextured when the class is a trigger and `tools/trigger` otherwise.
    pub fn zone_from_selection(&mut self, classname: &str, height: f64) -> Result<NodeId, EngineError> {
        if classname == "func_detail" {
            return Err(EngineError::Refused("pick a trigger class such as zone_start in the Entities tab first"));
        }
        let b = self
            .selected_brushes()
            .iter()
            .filter_map(|id| self.map.get(*id)?.kind.brush()?.bounds().ok())
            .reduce(|a, b| a.union(&b))
            .ok_or(EngineError::NothingSelected)?;
        let zone = Aabb::new(DVec3::new(b.min.x, b.min.y, b.max.z), DVec3::new(b.max.x, b.max.y, b.max.z + height));
        let tex = self.zone_tex(classname);
        let mut e = self.map.edit();
        let ent = e.insert(self.active_parent, NodeKind::Entity(Entity::new(classname)))?;
        e.insert(ent, NodeKind::Brush(Brush::cuboid(zone, &tex)))?;
        let c = e.finish();
        self.apply(&format!("Zone {classname}"), c);
        self.selection = BTreeSet::from([ent]);
        Ok(ent)
    }

    /// Takes the selected brushes out of their entities and, given a class, ties them to one new entity of it with `properties`.
    pub fn set_brush_class(&mut self, classname: Option<&str>, properties: Vec<(String, String)>) -> Result<(), EngineError> {
        let brushes = self.selected_brushes();
        if brushes.is_empty() {
            return Err(EngineError::NothingSelected);
        }
        let mut e = self.map.edit();
        let mut parents = Vec::new();
        for id in &brushes {
            let Some(parent) = e.node(*id).and_then(|n| n.parent) else { continue };
            let owner = e.node(parent).filter(|p| matches!(p.kind, NodeKind::Entity(_))).map(|p| (parent, p.parent));
            match owner {
                Some((entity, Some(above))) => {
                    e.reparent(*id, above, None)?;
                    if e.node(entity).is_some_and(|n| n.children.is_empty()) {
                        e.remove(entity)?;
                    }
                    parents.push(above);
                }
                _ => parents.push(parent),
            }
        }
        let mut selection: BTreeSet<NodeId> = brushes.iter().copied().collect();
        if let (Some(class), Some(parent)) = (classname, parents.first()) {
            let mut entity = Entity::new(class);
            entity.properties = properties;
            let ent = e.insert(*parent, NodeKind::Entity(entity))?;
            let trigger = is_trigger(&self.triggers, class);
            for id in &brushes {
                e.reparent(*id, ent, None)?;
                if trigger {
                    clear_materials(&mut e, *id)?;
                }
            }
            selection = BTreeSet::from([ent]);
        }
        let c = e.finish();
        self.apply(classname.map_or("Move to world".to_string(), |c| format!("Make {c}")).as_str(), c);
        self.selection = selection;
        Ok(())
    }

    pub fn move_to_world(&mut self) -> Result<(), EngineError> {
        let ids = self.require_selection()?;
        let mut e = self.map.edit();
        let mut freed = BTreeSet::new();
        for id in ids {
            let Some(node) = e.node(id).cloned() else { continue };
            let (NodeKind::Entity(_), Some(parent), false) = (&node.kind, node.parent, node.children.is_empty()) else { continue };
            for child in &node.children {
                e.reparent(*child, parent, None)?;
                freed.insert(*child);
            }
            e.remove(id)?;
        }
        let c = e.finish();
        self.apply("Move to world", c);
        self.selection = freed;
        Ok(())
    }

    pub fn set_property(&mut self, id: NodeId, key: &str, value: &str) -> Result<(), EngineError> {
        let mut e = self.map.edit();
        let kind = e.node(id).map(|n| n.kind.clone()).ok_or(mapcraft_map::EditError::Missing(id))?;
        let kind = match kind {
            NodeKind::Entity(mut ent) => {
                ent.set(key, value);
                NodeKind::Entity(ent)
            }
            NodeKind::World(mut ent) => {
                ent.set(key, value);
                NodeKind::World(ent)
            }
            NodeKind::Group(mut g) if key == "name" => {
                g.name = value.to_string();
                NodeKind::Group(g)
            }
            NodeKind::Layer(mut l) if key == "name" => {
                l.name = value.to_string();
                NodeKind::Layer(l)
            }
            _ => return Err(EngineError::Argument(format!("node {} takes no key `{key}`; groups and layers only take `name`", id.0))),
        };
        e.set_kind(id, kind)?;
        let c = e.finish();
        self.apply(&format!("Set {key}"), c);
        Ok(())
    }

    /// Replaces a node's content, e.g. an edited entity or a renamed group; edits with the same
    /// `coalesce` key merge into one undo step, so typing into a field is undone in one go.
    pub fn set_kind(&mut self, id: NodeId, kind: NodeKind, label: &str, coalesce: Option<&str>) -> Result<(), EngineError> {
        if self.map.get(id).is_some_and(|n| n.kind == kind) {
            return Ok(());
        }
        let mut e = self.map.edit();
        e.set_kind(id, kind)?;
        let c = e.finish();
        self.apply_coalesced(label, c, coalesce);
        Ok(())
    }

    pub fn set_hidden(&mut self, ids: &[NodeId], hidden: bool) -> Result<(), EngineError> {
        let mut e = self.map.edit();
        for id in ids {
            e.update(*id, |h, _, _, _| *h = hidden)?;
        }
        let c = e.finish();
        self.apply(if hidden { "Hide" } else { "Show" }, c);
        if hidden {
            let hidden_set: BTreeSet<NodeId> = ids.iter().flat_map(|id| self.map.subtree(*id)).collect();
            self.selection.retain(|id| !hidden_set.contains(id));
        }
        Ok(())
    }

    /// Locks or unlocks nodes; locked ones cannot be picked in the views or changed by tools.
    pub fn set_locked(&mut self, ids: &[NodeId], locked: bool) -> Result<(), EngineError> {
        let mut e = self.map.edit();
        for id in ids {
            e.update(*id, |_, l, _, _| *l = locked)?;
        }
        let c = e.finish();
        self.apply(if locked { "Lock" } else { "Unlock" }, c);
        if locked {
            let locked_set: BTreeSet<NodeId> = ids.iter().flat_map(|id| self.map.subtree(*id)).collect();
            self.selection.retain(|id| !locked_set.contains(id));
        }
        Ok(())
    }

    pub fn unlock_all(&mut self) -> Result<(), EngineError> {
        let ids: Vec<NodeId> = self.map.nodes().filter(|(_, n)| n.locked).map(|(id, _)| id).collect();
        if ids.is_empty() {
            return Ok(());
        }
        self.set_locked(&ids, false)
    }

    /// Hides every brush, entity and prefab outside the selection (Hammer's isolate).
    pub fn isolate_selection(&mut self) -> Result<(), EngineError> {
        self.require_selection()?;
        let keep: BTreeSet<NodeId> = self.selection.iter().flat_map(|id| self.map.subtree(*id).into_iter().chain(self.map.ancestors(*id))).collect();
        let hide: Vec<NodeId> = self
            .map
            .nodes()
            .filter(|(id, n)| !keep.contains(id) && !n.hidden && matches!(n.kind, NodeKind::Brush(_) | NodeKind::Entity(_) | NodeKind::Prefab(_)))
            .map(|(id, _)| id)
            .collect();
        self.set_hidden(&hide, true)
    }

    pub fn show_all(&mut self) -> Result<(), EngineError> {
        let hidden: Vec<NodeId> = self.map.nodes().filter(|(_, n)| n.hidden).map(|(id, _)| id).collect();
        self.set_hidden(&hidden, false)
    }

    pub fn create_layer(&mut self, name: &str) -> Result<NodeId, EngineError> {
        let mut e = self.map.edit();
        let id = e.insert(mapcraft_map::ROOT, NodeKind::Layer(mapcraft_map::Layer { name: name.into(), ..Default::default() }))?;
        let c = e.finish();
        self.apply("Create layer", c);
        self.active_parent = id;
        Ok(id)
    }

    /// Gives the current material to the picked faces, else to every face of the selected brushes.
    pub fn apply_material(&mut self) -> Result<(), EngineError> {
        let m = self.tex.material.clone();
        self.set_material(&m, "Apply material")
    }

    /// Takes the material off the picked faces, else off every face of the selected brushes.
    pub fn clear_material(&mut self) -> Result<(), EngineError> {
        self.set_material("", "Clear material")
    }

    fn set_material(&mut self, material: &str, label: &str) -> Result<(), EngineError> {
        if !self.face_selection.is_empty() {
            return self.edit_faces(label, None, |f| f.material = material.to_string());
        }
        let brushes = self.selected_brushes();
        if brushes.is_empty() {
            return Err(EngineError::NothingSelected);
        }
        let mut e = self.map.edit();
        for id in brushes {
            let Some(mut b) = e.node(id).and_then(|n| n.kind.brush()).cloned() else { continue };
            b.faces.iter_mut().for_each(|f| f.material = material.to_string());
            e.set_kind(id, NodeKind::Brush(b))?;
        }
        let c = e.finish();
        self.apply(label, c);
        Ok(())
    }

    /// Selected nodes not inside another selected node.
    fn selection_roots(&self) -> Vec<NodeId> {
        self.selection.iter().copied().filter(|id| !self.map.ancestors(*id).iter().any(|a| self.selection.contains(a))).collect()
    }

    /// Moves each selected object down onto the first visible solid brush below it, with `size` giving point entity boxes; returns how many found nothing.
    pub fn drop_to_floor(&mut self, size: &dyn Fn(&Entity) -> Option<Aabb>) -> Result<usize, EngineError> {
        self.require_selection()?;
        let roots = self.selection_roots();
        let moving: BTreeSet<NodeId> = roots.iter().flat_map(|r| self.map.subtree(*r)).collect();
        let visible = self.map.visible_nodes();
        let floors: Vec<&Brush> = self
            .map
            .nodes()
            .filter(|(id, n)| visible.contains(id) && !moving.contains(id) && !crate::organize::in_trigger(&self.map, &self.triggers, n))
            .filter_map(|(_, n)| n.kind.brush())
            .filter(|b| !b.faces.iter().all(|f| mapcraft_map::is_tool_material(&f.material)))
            .collect();
        let mut e = self.map.edit();
        let mut stuck = 0;
        for &root in &roots {
            let bounds = self
                .leaves_of([root])
                .into_iter()
                .filter_map(|l| match &self.map.get(l)?.kind {
                    NodeKind::Brush(b) => b.bounds().ok(),
                    NodeKind::Entity(ent) => size(ent).or_else(|| ent.origin().map(|o| Aabb::new(o, o))),
                    NodeKind::Prefab(p) => Some(Aabb::new(p.origin, p.origin)),
                    NodeKind::Path(p) => p.bounds(),
                    _ => None,
                })
                .reduce(|a, b| a.union(&b))
                .or_else(|| self.bounds_of([root]));
            let Some(b) = bounds else {
                stuck += 1;
                continue;
            };
            let (c, h) = (b.center(), b.size() * 0.49);
            // Rays start a unit above mid height so an object sunk into its floor rises onto it.
            let top = c.z + 1.0;
            let probes = [(0.0, 0.0), (1.0, 1.0), (1.0, -1.0), (-1.0, 1.0), (-1.0, -1.0)].map(|(x, y)| DVec3::new(c.x + h.x * x, c.y + h.y * y, top));
            let hit = probes.iter().flat_map(|p| floors.iter().filter_map(|f| f.ray_hit(*p, -DVec3::Z).map(|(t, _)| t))).min_by(f64::total_cmp);
            let Some(t) = hit else {
                stuck += 1;
                continue;
            };
            let drop = t - (top - b.min.z);
            if drop.abs() > 1e-9 {
                self.transform_nodes(&mut e, &[root], &DMat4::from_translation(-DVec3::Z * drop))?;
            }
        }
        if stuck == roots.len() {
            return Err(EngineError::Refused("nothing solid is below the selection"));
        }
        let c = e.finish();
        self.apply("Drop to floor", c);
        Ok(stuck)
    }

    /// Turns and scales each selected object about its own center within `r`, in one undo step; a seed repeats its result.
    pub fn randomize_selection(&mut self, r: &Randomize, coalesce: Option<&str>) -> Result<(), EngineError> {
        self.require_selection()?;
        let mut state = r.seed;
        let mut next = move || {
            state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
            let mut z = state;
            z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
            (z ^ (z >> 31)) as f64 / u64::MAX as f64 * 2.0 - 1.0
        };
        let mut e = self.map.edit();
        for root in self.selection_roots() {
            let (yaw, pitch, roll, grow) = (next() * r.yaw, next() * r.tilt, next() * r.tilt, 1.0 + next() * r.scale.clamp(0.0, 0.9));
            let point = is_point_entity(&e, root);
            if point && let Some(NodeKind::Entity(mut ent)) = e.node(root).map(|n| n.kind.clone()) {
                // Entities face by their angles key; turning about the origin would leave tilt unrecorded.
                match ent.get("angles").and_then(mapcraft_map::parse_vec3) {
                    None if ent.get("angle").is_some() => {
                        let a = ent.get("angle").and_then(|s| s.trim().parse::<f64>().ok()).unwrap_or(0.0);
                        ent.set("angle", fmt_num((a + yaw).rem_euclid(360.0)));
                    }
                    a => {
                        let a = a.unwrap_or_default();
                        ent.set("angles", fmt_vec(DVec3::new(a.x + pitch, (a.y + yaw).rem_euclid(360.0), a.z + roll)));
                    }
                }
                e.set_kind(root, NodeKind::Entity(ent))?;
                continue;
            }
            let Some(c) = self.bounds_of([root]).map(|b| b.center()) else { continue };
            let turn = DQuat::from_rotation_z(yaw.to_radians()) * DQuat::from_rotation_y(pitch.to_radians()) * DQuat::from_rotation_x(roll.to_radians());
            let m = DMat4::from_translation(c) * DMat4::from_quat(turn) * DMat4::from_scale(DVec3::splat(grow)) * DMat4::from_translation(-c);
            self.transform_nodes(&mut e, &[root], &m)?;
        }
        let c = e.finish();
        self.apply_coalesced("Randomize", c, coalesce);
        Ok(())
    }
}

/// Degrees of turn about Z and tilt about X and Y either way, and `scale` as a fraction (0.1 is 10%), for [`Session::randomize_selection`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Randomize {
    pub yaw: f64,
    pub tilt: f64,
    pub scale: f64,
    pub seed: u64,
}

impl Default for Randomize {
    fn default() -> Self {
        Self { yaw: 180.0, tilt: 0.0, scale: 0.0, seed: 1 }
    }
}

#[cfg(test)]
mod tests {
    use mapcraft_map::{ROOT, TexDefaults};

    use super::*;

    fn volume(s: &Session) -> f64 {
        s.map.nodes().filter_map(|(_, n)| n.kind.brush()).map(|b| b.solid().unwrap().volume()).sum()
    }

    fn session() -> Session {
        let mut s = Session::default();
        s.tex = TexDefaults { material: "dev/grid".into(), scale: 0.25 };
        s
    }

    fn brush(s: &Session, id: NodeId) -> Brush {
        s.map.get(id).unwrap().kind.brush().unwrap().clone()
    }

    fn face_toward(s: &Session, id: NodeId, n: DVec3) -> (NodeId, Brush, FaceId) {
        let b = brush(s, id);
        let f = b.faces.iter().find(|f| f.plane().unwrap().normal.dot(n) > 0.99).unwrap().id;
        (id, b, f)
    }

    #[test]
    fn decals_are_placed_resized_copied_and_undone() {
        let mut s = session();
        let floor = s.create_shape(Shape::Block, Aabb::new(DVec3::new(0.0, 0.0, -16.0), DVec3::new(128.0, 128.0, 0.0))).unwrap()[0];
        assert!(crate::execute(&mut s, "tools.place_decal").is_err(), "with no face picked there is nowhere to put it");
        s.face_selection = BTreeSet::from([(floor, face_toward(&s, floor, DVec3::Z).2)]);
        crate::execute(&mut s, "tools.place_decal").unwrap();
        let decals = |s: &Session| s.map.nodes().filter_map(|(id, n)| Some((id, Decal::of(n.kind.entity()?)?))).collect::<Vec<_>>();
        let (id, d) = decals(&s).remove(0);
        assert_eq!(s.selection, BTreeSet::from([id]));
        assert_eq!((d.origin, d.material.as_str(), d.half, d.depth), (DVec3::new(64.0, 64.0, 0.0), "dev/grid", DVec2::splat(32.0), decal::DEFAULT_DEPTH));
        assert!(d.normal.abs_diff_eq(DVec3::Z, 1e-9) && d.up.abs_diff_eq(DVec3::Y, 1e-9), "{d:?}");
        assert_eq!(decal::pieces(&s.map, None)[&id].len(), 1, "it lies on the floor's top");
        s.scale_selection(&DMat4::from_scale(DVec3::new(2.0, 1.0, 3.0)), &[], "Scale", None).unwrap();
        let d = decals(&s).remove(0).1;
        assert_eq!(
            (d.origin, d.half, d.depth),
            (DVec3::new(128.0, 64.0, 0.0), DVec2::new(64.0, 32.0), decal::DEFAULT_DEPTH * 3.0),
            "stretched along its own axes"
        );
        s.rotate_selection(DVec3::Z, 90.0).unwrap();
        let d = decals(&s).remove(0).1;
        assert!(d.normal.abs_diff_eq(DVec3::Z, 1e-6) && d.up.dot(DVec3::Y).abs() < 1e-6 && d.half == DVec2::new(64.0, 32.0), "{d:?}");
        s.duplicate_selection(DVec3::new(0.0, 32.0, 0.0), None).unwrap();
        assert_eq!(decals(&s).len(), 2);
        s.delete_selection().unwrap();
        assert_eq!(decals(&s).len(), 1);
        for _ in 0..5 {
            assert!(s.undo());
        }
        assert!(decals(&s).is_empty(), "placing is one undo step");
        assert!(s.redo());
        assert_eq!(decals(&s).len(), 1);
    }

    #[test]
    fn a_selected_mesh_moves_in_place_of_its_prop() {
        let mut s = session();
        let prop = s.create_point_entity("prop_static", DVec3::new(100.0, 0.0, 0.0), vec![("angles".into(), "0 90 0".into())]).unwrap();
        s.selection = BTreeSet::from([prop]);
        let turn = DMat4::from_quat(mapcraft_map::mesh_edit::hammer_turn(0.0, 90.0, 0.0));
        s.mesh = Some(crate::session::MeshFrame {
            prop,
            name: "Lid".into(),
            frame: DMat4::from_translation(DVec3::new(100.0, 0.0, 0.0)) * turn,
            pivot: DVec3::new(0.0, 0.0, 8.0),
        });
        s.translate_selection(DVec3::new(0.0, 10.0, 0.0), Some("drag")).unwrap();
        s.translate_selection(DVec3::new(0.0, 6.0, 0.0), Some("drag")).unwrap();
        let ent = |s: &Session| s.map.get(prop).unwrap().kind.entity().unwrap().clone();
        assert_eq!(ent(&s).get("mesh.Lid.origin"), Some("16 0 0"), "a move along the world's Y is along the turned prop's X");
        assert_eq!(ent(&s).origin(), Some(DVec3::new(100.0, 0.0, 0.0)), "the prop stays put");
        let about = DMat4::from_translation(DVec3::new(100.0, 16.0, 8.0));
        s.transform_selection(&(about * DMat4::from_rotation_z(90f64.to_radians()) * about.inverse()), "Rotate", None).unwrap();
        assert_eq!(ent(&s).get("mesh.Lid.angles"), Some("0 90 0"));
        assert_eq!(ent(&s).get("mesh.Lid.origin"), Some("16 0 0"), "turning about the mesh's own origin leaves it in place");
        s.undo();
        s.undo();
        assert_eq!(ent(&s).get("mesh.Lid.origin"), None, "one drag is one undo step");
    }

    #[test]
    fn face_drags_slide_stamp_and_seams() {
        let mut s = session();
        let w = s.create_shape(Shape::Wedge, Aabb::new(DVec3::ZERO, DVec3::splat(64.0))).unwrap()[0];
        let n = DVec3::new(1.0, 0.0, 1.0).normalize();
        let slope = vec![face_toward(&s, w, n)];
        s.extrude(&slope, Push::Offset(n * 16.0), ExtrudeMode::Slide, &[], Some("slide")).unwrap();
        assert_eq!(brush(&s, w).vertices().unwrap().len(), 6, "a slide tilts the neighbors instead of adding faces");
        assert!(s.extrude(&slope, Push::Offset(n * -200.0), ExtrudeMode::Slide, &[], Some("slide")).is_err());
        s.extrude(&slope, Push::Offset(DVec3::ZERO), ExtrudeMode::Slide, &[], Some("slide")).unwrap();
        assert_eq!(brush(&s, w), slope[0].1, "back at zero the wedge is as it was");
        assert_eq!(s.undo_label(), Some("Slide"));
        assert!(s.cancel_coalesce("slide"));

        let block = s.create_brush(Aabb::new(DVec3::new(100.0, 0.0, 0.0), DVec3::new(164.0, 64.0, 64.0))).unwrap();
        let top = vec![face_toward(&s, block, DVec3::Z)];
        assert!(s.extrude(&top, Push::Distance(-8.0), ExtrudeMode::Stamp, &[], None).is_err(), "stamps go outward");
        assert!(s.extrude(&top, Push::Distance(0.0), ExtrudeMode::Stamp, &[], None).is_err());
        let made = s.extrude(&top, Push::Distance(-100.0), ExtrudeMode::Split, &[], None).unwrap();
        assert!(made.is_empty(), "a cut past the whole brush adds nothing");
        assert_eq!(brush(&s, block), top[0].1);

        let left = s.create_brush(Aabb::new(DVec3::new(0.0, 100.0, 0.0), DVec3::new(64.0, 164.0, 64.0))).unwrap();
        let right = s.create_brush(Aabb::new(DVec3::new(64.0, 100.0, 0.0), DVec3::new(128.0, 164.0, 64.0))).unwrap();
        let far = s.create_brush(Aabb::new(DVec3::new(64.0, 300.0, 0.0), DVec3::new(128.0, 364.0, 64.0))).unwrap();
        s.selection = BTreeSet::from([left, right, far]);
        let seam = face_toward(&s, left, DVec3::X);
        let group = s.extrude_group(left, seam.2);
        assert_eq!(group.iter().map(|g| g.0).collect::<Vec<_>>(), vec![left, right], "the touching face joins, the far one does not");
        let faces: Vec<_> = group.iter().map(|(id, f, _)| (*id, brush(&s, *id), *f)).collect();
        let made = s.extrude(&faces, Push::Distance(16.0), ExtrudeMode::Stamp, &[], None).unwrap();
        assert_eq!(made.iter().map(|id| brush(&s, *id).bounds().unwrap().max.x).collect::<Vec<_>>(), vec![80.0, 64.0], "each side stamps its own way");
        s.undo();
        s.extrude(&faces, Push::Offset(DVec3::X * 16.0), ExtrudeMode::Resize, &[], None).unwrap();
        assert_eq!(brush(&s, left).bounds().unwrap().max.x, 80.0);
        assert_eq!(brush(&s, right).bounds().unwrap().min.x, 80.0, "the seam slides");
    }

    /// The volume brushes `ids` fill twice.
    fn overlap(s: &Session, ids: &[NodeId]) -> f64 {
        let brushes: Vec<Brush> = ids.iter().map(|id| brush(s, *id)).collect();
        let pairs = brushes.iter().enumerate().flat_map(|(i, a)| brushes[i + 1..].iter().map(move |b| (a, b)));
        pairs.filter_map(|(a, b)| a.intersect(b)?.solid().ok()).map(|s| s.volume()).sum()
    }

    fn filled(s: &Session, ids: &[NodeId]) -> f64 {
        ids.iter().map(|id| brush(s, *id).solid().unwrap().volume()).sum()
    }

    /// The faces of `ids` whose normal passes `keep` given the way out from the Z axis, as a drag takes them.
    fn faces_of(s: &Session, ids: &[NodeId], keep: impl Fn(DVec3, DVec3) -> bool) -> Vec<(NodeId, Brush, FaceId)> {
        let faces = ids.iter().flat_map(|id| {
            let b = brush(s, *id);
            let out = b.bounds().unwrap().center().with_z(0.0).normalize();
            let keep = &keep;
            b.faces.iter().filter(|f| keep(f.plane().unwrap().normal, out)).map(|f| (*id, b.clone(), f.id)).collect::<Vec<_>>()
        });
        faces.collect()
    }

    /// Both sides of a ring of sixteen blocks move out as rings of their own, exactly as large as rings with mitered corners are.
    #[test]
    fn a_bent_row_moves_out_with_mitered_joints() {
        let mut s = session();
        let shape = Shape::Arch { sides: 16, arc: 360.0, start: 0.0, thickness: 32.0 };
        let ids = s.create_shape(shape, Aabb::new(DVec3::new(-512.0, -512.0, 0.0), DVec3::new(512.0, 512.0, 64.0))).unwrap();
        let half = std::f64::consts::PI / 16.0;
        let ring = |a: f64, b: f64| 16.0 * half.tan() * (b * b - a * a) * 64.0;
        let (outer, inner) = (512.0 * half.cos(), 480.0 * half.cos());
        for (side, d, want) in [(1.0, 128.0, ring(outer, outer + 128.0)), (-1.0, 128.0, ring(inner - 128.0, inner))] {
            let faces = faces_of(&s, &ids, |n, out| n.dot(out) * side > 0.9);
            for mode in [ExtrudeMode::Stamp, ExtrudeMode::Split, ExtrudeMode::Resize, ExtrudeMode::AlongNormal] {
                let before = filled(&s, &ids);
                let made = s.extrude(&faces, Push::Distance(d), mode, &[], None).unwrap();
                let all: Vec<NodeId> = ids.iter().chain(&made).copied().collect();
                assert_eq!(made.len(), if matches!(mode, ExtrudeMode::Stamp | ExtrudeMode::Split) { 16 } else { 0 });
                assert!((filled(&s, &all) - before - want).abs() < want * 1e-6, "{mode:?} on side {side} fills the ring");
                assert!(overlap(&s, &all) < want * 1e-6, "{mode:?} on side {side} fills nothing twice");
                s.undo();
            }
        }
        let inside = faces_of(&s, &ids, |n, out| n.dot(out) < -0.9);
        for d in [inner + 1.0, 4000.0] {
            let refused = s.extrude(&inside, Push::Distance(d), ExtrudeMode::Stamp, &[], None).unwrap_err();
            assert_eq!(refused.to_string(), "the inside of the bend closes up 470 units out; stop before that");
        }
        assert_eq!(s.extrude(&inside, Push::Distance(469.0), ExtrudeMode::Stamp, &[], None).unwrap().len(), 16);
    }

    #[test]
    fn a_stamped_row_keeps_its_texture_running() {
        let mut s = session();
        let tex = s.tex.clone();
        let mut arch = Brush::arch(Aabb::new(DVec3::new(-512.0, -512.0, 0.0), DVec3::new(512.0, 512.0, 64.0)), 8, 180.0, 0.0, 32.0, &tex).unwrap();
        mapcraft_map::wrap_runs(&mut arch);
        // Out of order, so that no piece follows the one it touches.
        let mut e = s.map.edit();
        let ids: Vec<NodeId> = [0, 2, 4, 6, 1, 3, 5, 7].map(|i| e.insert(ROOT, NodeKind::Brush(arch[i].clone())).unwrap()).to_vec();
        let c = e.finish();
        s.apply("Arch", c);
        for side in [1.0, -1.0] {
            let faces = faces_of(&s, &ids, |n, out| n.dot(out) * side > 0.9);
            let made = s.extrude(&faces, Push::Distance(100.0), ExtrudeMode::Stamp, &[], None).unwrap();
            let tops: Vec<(Face, Vec<DVec3>)> = made
                .iter()
                .zip(&faces)
                .map(|(id, (_, from, f))| {
                    let (b, n) = (brush(&s, *id), from.faces.iter().find(|x| x.id == *f).unwrap().plane().unwrap().normal);
                    let i = b.faces.iter().position(|x| x.plane().unwrap().normal.dot(n) > 0.999).unwrap();
                    (b.faces[i].clone(), b.solid().unwrap().faces[i].clone().unwrap().0)
                })
                .collect();
            let mut joints = 0;
            for (i, (f, w)) in tops.iter().enumerate() {
                for (g, v) in &tops[i + 1..] {
                    for p in w.iter().filter(|p| v.iter().any(|q| q.distance(**p) < 1e-6)) {
                        assert!(f.texel(*p).distance(g.texel(*p)) < 1e-6, "{} beside {}", f.texel(*p), g.texel(*p));
                        joints += 1;
                    }
                }
            }
            assert_eq!(joints, 14, "seven joints with two corners each");
        }
    }

    #[test]
    fn a_twisted_row_moves_out_without_cracks() {
        let mut s = session();
        let tex = s.tex.clone();
        // Pieces of a band 256 wide that climbs around a bend and banks as it goes, meeting on shared ends.
        let end = |i: usize| {
            let (turn, bank) = ((i as f64 * 6.0).to_radians(), (i as f64 * 5.0).to_radians());
            let out = DVec3::new(turn.cos(), turn.sin(), 0.0);
            let (across, up) = (out * bank.cos() + DVec3::Z * bank.sin(), DVec3::Z * bank.cos() - out * bank.sin());
            [(-128.0, 0.0), (128.0, 0.0), (128.0, -64.0), (-128.0, -64.0)].map(|(x, z)| out * 1500.0 + DVec3::Z * i as f64 * 16.0 + across * x + up * z)
        };
        let mut e = s.map.edit();
        let ids: Vec<NodeId> =
            (0..8).map(|i| e.insert(ROOT, NodeKind::Brush(Brush::from_vertices(&[end(i), end(i + 1)].concat(), &[], &tex).unwrap())).unwrap()).collect();
        let c = e.finish();
        s.apply("Band", c);
        let top = |s: &Session, id: NodeId, i: usize| {
            let p = (end(i)[0] + end(i)[1] + end(i + 1)[0] + end(i + 1)[1]) / 4.0;
            brush(s, id)
                .faces
                .iter()
                .filter(|f| f.plane().unwrap().normal.z > 0.5)
                .min_by(|a, b| a.plane().unwrap().distance(p).abs().total_cmp(&b.plane().unwrap().distance(p).abs()))
                .unwrap()
                .id
        };
        s.face_selection = BTreeSet::from([(ids[0], top(&s, ids[0], 0))]);
        assert_eq!(s.select_faces_to((ids[7], top(&s, ids[7], 7))), 8);
        assert_eq!(s.face_selection.len(), 16, "each twisted side is two triangles");
        let faces: Vec<_> = s.face_selection.iter().map(|(id, f)| (*id, brush(&s, *id), *f)).collect();
        let made = s.extrude(&faces, Push::Distance(64.0), ExtrudeMode::Stamp, &[], None).unwrap();
        let (volume, twice) = (filled(&s, &made), overlap(&s, &made));
        println!("twisted row: {volume:.0} filled, {twice:.3} twice");
        assert!(twice < volume * 1e-3);
        for pair in made.chunks(2).collect::<Vec<_>>().windows(2) {
            let corners = |ids: &[NodeId]| ids.iter().flat_map(|id| brush(&s, *id).vertices().unwrap()).collect::<Vec<_>>();
            let (a, b) = (corners(pair[0]), corners(pair[1]));
            let mut shared: Vec<DVec3> = Vec::new();
            for p in a.iter().filter(|p| b.iter().any(|q| q.distance(**p) < 1e-3)) {
                if shared.iter().all(|q| q.distance(*p) > 1e-3) {
                    shared.push(*p);
                }
            }
            assert_eq!(shared.len(), 4, "neighbors meet on a whole side, so nothing gapes");
        }
    }

    #[test]
    fn faces_of_one_brush_move_together_and_new_brushes_leave_a_generator() {
        let mut s = session();
        let a = s.create_brush(Aabb::new(DVec3::ZERO, DVec3::splat(64.0))).unwrap();
        let faces = vec![face_toward(&s, a, DVec3::Z), face_toward(&s, a, DVec3::X)];
        for (mode, d, volume) in [
            (ExtrudeMode::Resize, 16.0, 80.0 * 80.0 * 64.0),
            (ExtrudeMode::AlongNormal, 16.0, 80.0 * 80.0 * 64.0),
            (ExtrudeMode::Resize, -16.0, 48.0 * 48.0 * 64.0),
            (ExtrudeMode::AlongNormal, -16.0, 48.0 * 48.0 * 64.0),
        ] {
            s.extrude(&faces, Push::Distance(d), mode, &[], None).unwrap();
            assert!((filled(&s, &[a]) - volume).abs() < 1e-6, "{mode:?} by {d}: {}", filled(&s, &[a]));
            s.undo();
        }
        for (mode, d) in [(ExtrudeMode::Split, 16.0), (ExtrudeMode::Split, -16.0), (ExtrudeMode::Stamp, 16.0)] {
            let made = s.extrude(&faces, Push::Distance(d), mode, &[], None).unwrap();
            let all = [vec![a], made].concat();
            assert_eq!((all.len(), overlap(&s, &all)), (3, 0.0), "{mode:?} by {d}");
            assert!((filled(&s, &all) - (64.0 + f64::max(d, 0.0)).powi(2) * 64.0).abs() < 1e-6);
            s.undo();
        }

        let generator = mapcraft_map::Generator {
            plugin: "surfsup".into(),
            command: "surf_ramp".into(),
            params: serde_json::json!({}),
            origin: DVec3::ZERO,
            angles: DVec3::ZERO,
            stretch: None,
            texture: None,
        };
        let block = |x: f64| {
            mapcraft_format::Fragment::new(
                NodeKind::Brush(Brush::cuboid(Aabb::new(DVec3::X * x, DVec3::new(x + 64.0, 64.0, 64.0)), &TexDefaults::default())),
                Vec::new(),
            )
        };
        let ramp = s.create_generator("Surf Ramp", generator.clone(), vec![block(0.0), block(64.0)]).unwrap();
        let faces: Vec<_> = s.selected_brushes().into_iter().map(|id| face_toward(&s, id, DVec3::Z)).collect();
        let made = s.extrude(&faces, Push::Distance(16.0), ExtrudeMode::Stamp, &[], None).unwrap();
        s.regenerate(ramp, generator, vec![block(0.0), block(64.0), block(128.0)], None).unwrap();
        assert!(made.iter().all(|id| s.map.get(*id).is_some_and(|n| n.parent == Some(ROOT))), "a cover outlives an edit of its ramp");
    }

    #[test]
    fn a_props_collision_pieces_become_clip_brushes() {
        let mut s = session();
        let mut prop = || s.create_point_entity("prop_static", DVec3::ZERO, vec![("model".into(), "models/ramp.glb".into())]).unwrap();
        let (ramp, sheet) = (prop(), prop());
        // Corners a float's noise off their faces, as a model lists them.
        let wedge = |x: f64| {
            vec![
                DVec3::new(x, 0.0, 0.0),
                DVec3::new(x + 64.0, 1e-3, 0.0),
                DVec3::new(x, 64.0, -1e-3),
                DVec3::new(x + 64.0, 64.0, 2e-3),
                DVec3::new(x, 0.0, 64.0),
                DVec3::new(x, 64.0, 64.0),
            ]
        };
        let flat = vec![DVec3::ZERO, DVec3::X, DVec3::Y, DVec3::new(1.0, 1.0, 0.0)];
        assert!(matches!(s.collision_to_brushes(&[(sheet, "sheet".into(), vec![flat.clone()])]), Err(EngineError::Refused(_))), "a flat piece makes no brush");
        let props = [(ramp, "ramp".to_string(), vec![wedge(0.0), wedge(64.0)]), (sheet, "sheet".to_string(), vec![wedge(0.0), flat])];
        assert_eq!(s.collision_to_brushes(&props).unwrap(), (2, 1));
        let group = *s.selection.iter().next().unwrap();
        let node = s.map.get(group).unwrap();
        assert!(matches!(&node.kind, NodeKind::Group(g) if g.name == "ramp collision") && node.parent == s.map.get(ramp).unwrap().parent);
        assert!(
            node.children.len() == 2 && node.children.iter().all(|c| brush(&s, *c).is_clip() && brush(&s, *c).faces.len() == 5),
            "one clip wedge for each piece"
        );
        let corners = brush(&s, node.children[1]).vertices().unwrap();
        assert!(corners.len() == 6 && wedge(64.0).iter().all(|p| corners.iter().any(|c| c.distance(*p) < 0.01)), "at the piece's corners: {corners:?}");
        let collision = |s: &Session, id: NodeId| s.map.get(id).unwrap().kind.entity().unwrap().get("collision").map(str::to_string);
        assert_eq!(collision(&s, ramp).as_deref(), Some("none"), "the prop stops colliding itself");
        assert_eq!((s.selection.len(), collision(&s, sheet)), (1, None), "a prop with a piece no brush matches is left as it was");
        s.undo();
        assert!(s.map.get(group).is_none() && collision(&s, ramp).is_none(), "in one step");
    }

    #[test]
    fn two_picked_faces_merge_into_a_brush_between_them() {
        let mut s = session();
        let face = |s: &Session, id: NodeId, n: DVec3| (id, brush(s, id).faces.iter().find(|f| f.plane().unwrap().normal.distance(n) < 1e-9).unwrap().id);
        let a = s.create_brush(Aabb::new(DVec3::ZERO, DVec3::splat(64.0))).unwrap();
        let b = s.create_brush(Aabb::new(DVec3::new(128.0, 16.0, 16.0), DVec3::new(192.0, 48.0, 48.0))).unwrap();
        s.face_selection = BTreeSet::from([face(&s, a, DVec3::X)]);
        assert!(matches!(s.merge_faces(), Err(EngineError::Refused(_))), "one face is not enough");
        s.face_selection = BTreeSet::from([face(&s, a, DVec3::X), face(&s, b, -DVec3::X)]);
        let bridge = s.merge_faces().unwrap();
        let bounds = brush(&s, bridge).bounds().unwrap();
        assert!(bounds.min.distance(DVec3::new(64.0, 0.0, 0.0)) < 1e-9 && bounds.max.distance(DVec3::new(128.0, 64.0, 64.0)) < 1e-9);
        assert_eq!(brush(&s, bridge).faces.len(), 6, "a frustum between the big face and the small one");
        assert!(s.face_selection.is_empty() && s.selection == BTreeSet::from([bridge]));
    }

    #[test]
    fn fix_z_fighting_hides_the_inner_face_and_shape_tools_follow_the_sdk() {
        let mut s = session();
        s.tex.material = "wall".into();
        let big = s.create_brush(Aabb::new(DVec3::ZERO, DVec3::splat(64.0))).unwrap();
        let small = s.create_brush(Aabb::new(DVec3::new(16.0, 16.0, 32.0), DVec3::new(48.0, 48.0, 64.0))).unwrap();
        s.fix_z_fighting().unwrap();
        let materials = |s: &Session, id: NodeId| brush(s, id).faces.iter().filter(|f| f.material == "tools/skip").count();
        assert_eq!((materials(&s, big), materials(&s, small)), (0, 1), "only the top inside the bigger top stops drawing");
        s.fix_z_fighting().unwrap();
        assert_eq!(s.notice.as_deref(), Some("No z-fighting faces found"));
        s.new_brush_material = Some("tools/skip".into());
        let fresh = s.create_brush(Aabb::new(DVec3::splat(256.0), DVec3::splat(320.0))).unwrap();
        assert_eq!(materials(&s, fresh), 6, "the current material stays for painting");
        assert_eq!(s.tex.material, "wall");
    }

    #[test]
    fn merge_refuses_shapes_that_are_not_convex() {
        let mut s = session();
        let a = s.create_brush(Aabb::new(DVec3::ZERO, DVec3::new(64.0, 32.0, 32.0))).unwrap();
        let b = s.create_brush(Aabb::new(DVec3::ZERO, DVec3::new(32.0, 64.0, 32.0))).unwrap();
        s.selection = BTreeSet::from([a, b]);
        assert!(matches!(s.merge_selection(), Err(EngineError::Refused(_))), "an L shape is not one brush");
        assert_eq!(s.map.len(), 3);
        let c = s.create_brush(Aabb::new(DVec3::new(16.0, 0.0, 0.0), DVec3::new(48.0, 32.0, 32.0))).unwrap();
        s.selection = BTreeSet::from([a, c]);
        s.merge_selection().unwrap();
        assert!((volume(&s) - (64.0 * 32.0 * 32.0 + 32.0 * 64.0 * 32.0)).abs() < 1e-6, "overlapping boxes inside one box merge");
    }

    #[test]
    fn apply_material_prefers_picked_faces() {
        let mut s = session();
        let b = s.create_brush(Aabb::new(DVec3::ZERO, DVec3::splat(64.0))).unwrap();
        let face = s.map.get(b).unwrap().kind.brush().unwrap().faces[0].id;
        s.selection.clear();
        s.face_selection = BTreeSet::from([(b, face)]);
        s.tex.material = "ramps/orange".into();
        s.apply_material().unwrap();
        let mats: Vec<String> = s.map.get(b).unwrap().kind.brush().unwrap().faces.iter().map(|f| f.material.clone()).collect();
        assert_eq!(mats.iter().filter(|m| *m == "ramps/orange").count(), 1, "only the picked face changes: {mats:?}");
    }

    #[test]
    fn clear_material_takes_picked_faces_else_whole_brushes() {
        let mut s = session();
        let b = s.create_brush(Aabb::new(DVec3::ZERO, DVec3::splat(64.0))).unwrap();
        let mats = |s: &Session| -> Vec<String> { s.map.get(b).unwrap().kind.brush().unwrap().faces.iter().map(|f| f.material.clone()).collect() };
        let face = s.map.get(b).unwrap().kind.brush().unwrap().faces[0].id;
        s.selection.clear();
        s.face_selection = BTreeSet::from([(b, face)]);
        s.clear_material().unwrap();
        assert_eq!(mats(&s).iter().filter(|m| m.is_empty()).count(), 1, "only the picked face is cleared");
        s.face_selection.clear();
        s.selection = BTreeSet::from([b]);
        s.clear_material().unwrap();
        assert!(mats(&s).iter().all(String::is_empty), "then every face of the selected brush");
        assert_eq!(s.undo_label(), Some("Clear material"));
        s.selection.clear();
        assert!(s.clear_material().is_err(), "nothing selected is refused");
    }

    #[test]
    fn arrays_step_each_copy_from_the_last() {
        let mut s = session();
        let a = s.create_brush(Aabb::new(DVec3::new(64.0, -8.0, 0.0), DVec3::new(80.0, 8.0, 16.0))).unwrap();
        s.selection = BTreeSet::from([a]);
        let quarter = DMat4::from_quat(DQuat::from_rotation_z(std::f64::consts::FRAC_PI_2));
        s.array_selection(3, &quarter).unwrap();
        let centers: Vec<DVec3> = s.selection.iter().map(|id| s.map.get(*id).unwrap().kind.brush().unwrap().bounds().unwrap().center()).collect();
        for want in [DVec3::new(0.0, 72.0, 8.0), DVec3::new(-72.0, 0.0, 8.0), DVec3::new(0.0, -72.0, 8.0)] {
            assert!(centers.iter().any(|c| c.distance(want) < 1e-6), "{want} in {centers:?}");
        }
        assert!(s.array_selection(0, &quarter).is_err());
        assert!(s.undo() && s.map.nodes().filter(|(_, n)| n.kind.brush().is_some()).count() == 1, "one undo step for the array");
    }

    #[test]
    fn brush_class_switches_in_one_step() {
        let mut s = session();
        let a = s.create_brush(Aabb::new(DVec3::ZERO, DVec3::splat(64.0))).unwrap();
        let b = s.create_brush(Aabb::new(DVec3::splat(64.0), DVec3::splat(128.0))).unwrap();
        s.selection = BTreeSet::from([a, b]);
        s.set_brush_class(Some("func_detail"), Vec::new()).unwrap();
        let detail = *s.selection.first().unwrap();
        assert_eq!(s.map.get(detail).unwrap().kind.entity().unwrap().classname, "func_detail");
        s.set_brush_class(Some("func_illusionary"), vec![("alpha".into(), "128".into())]).unwrap();
        let ill = *s.selection.first().unwrap();
        assert!(s.map.get(detail).is_none(), "the emptied entity goes");
        assert_eq!(s.map.get(ill).unwrap().children.len(), 2);
        assert_eq!(s.map.get(ill).unwrap().kind.entity().unwrap().get("alpha"), Some("128"));
        s.set_brush_class(None, Vec::new()).unwrap();
        assert!(s.map.get(ill).is_none() && s.map.get(a).unwrap().parent == Some(ROOT), "back in the world");
        assert!(s.undo() && s.map.get(ill).is_some(), "each switch is one undo step");
    }

    #[test]
    fn snapping_vertices_rounds_them_to_whole_units() {
        let mut s = session();
        let b = s.create_brush(Aabb::new(DVec3::ZERO, DVec3::new(64.0, 64.0, 64.0))).unwrap();
        s.selection = BTreeSet::from([b]);
        s.move_vertices(&[(DVec3::new(64.0, 64.0, 64.0), DVec3::new(64.4, 63.6, 64.0))], None).unwrap();
        s.snap_vertices_to_integers().unwrap();
        let verts = s.map.get(b).unwrap().kind.brush().unwrap().vertices().unwrap();
        assert!(verts.iter().all(|v| *v == v.round()));
    }

    #[test]
    fn clipboard_text_knows_its_middle_so_a_paste_can_aim_at_the_pointer() {
        let mut s = Session::default();
        let b = s.create_brush(Aabb::new(DVec3::ZERO, DVec3::splat(64.0))).unwrap();
        s.selection = BTreeSet::from([b]);
        let text = s.copy_selection().unwrap();
        let middle = |text: &str| Session::clip_bounds(&mapcraft_format::clip_from_str(text).unwrap()).unwrap().center();
        assert_eq!(middle(&text), DVec3::splat(32.0), "the middle of the copied brush");
        let aim = DVec3::new(200.0, 100.0, 0.0);
        s.paste(&text, aim - middle(&text)).unwrap();
        let pasted = *s.selection.iter().next().unwrap();
        assert_ne!(pasted, b);
        assert_eq!(s.map.get(pasted).unwrap().kind.brush().unwrap().bounds().unwrap().center(), aim, "and the paste lands there");
        assert!(s.paste("not mapcraft at all", aim).is_err(), "text that is not MapCraft's asks for nothing");
    }

    #[test]
    fn a_paste_lands_beside_the_selection() {
        let mut s = Session::default();
        let b = s.create_brush(Aabb::new(DVec3::ZERO, DVec3::splat(64.0))).unwrap();
        s.selection = BTreeSet::from([b]);
        let group = s.group_selection().unwrap();
        s.selection = BTreeSet::from([b]);
        let text = s.copy_selection().unwrap();
        let parent = |s: &Session| s.selection.iter().map(|id| s.map.get(*id).unwrap().parent).collect::<Vec<_>>();
        s.paste(&text, DVec3::X * 64.0).unwrap();
        assert_eq!(parent(&s), vec![Some(group)], "the copy joins the copied brush's group");
        s.paste(&text, DVec3::X * 128.0).unwrap();
        assert_eq!(parent(&s), vec![Some(group)], "and so does the next, beside the last copy");
        s.selection.clear();
        s.paste(&text, DVec3::Y * 64.0).unwrap();
        assert_eq!(parent(&s), vec![Some(ROOT)], "with nothing selected it goes to the world");
        let layer = s.create_layer("Detail").unwrap();
        s.active_parent = layer;
        s.selection = BTreeSet::from([b]);
        s.paste(&text, DVec3::Y * 128.0).unwrap();
        assert_eq!(parent(&s), vec![Some(layer)], "a chosen parent for new objects still wins");
    }

    #[test]
    fn a_paste_in_another_map_keeps_what_the_nodes_carry() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("project.godot"), "").unwrap();
        let (mut a, mut b) = (Session::default(), Session::default());
        a.path = Some(dir.path().join("maps/a.mcmap"));
        b.path = Some(dir.path().join("maps/deep/b.mcmap"));
        // The same ids mean other nodes in the other map.
        for i in 0..8 {
            b.create_brush(Aabb::new(DVec3::splat(500.0), DVec3::splat(564.0 + f64::from(i)))).unwrap();
        }
        b.selection.clear();
        b.create_tag("Lights").unwrap();

        let layer = a.create_layer("Course").unwrap();
        a.active_parent = layer;
        let brush = a.create_brush(Aabb::new(DVec3::ZERO, DVec3::splat(64.0))).unwrap();
        let original = a.group_selection().unwrap();
        let copy = a.duplicate_linked(DVec3::X * 128.0).unwrap();
        a.insert_prefab("../prefabs/gate.mcmap", DVec3::Z * 32.0).unwrap();
        a.selection = BTreeSet::from([brush]);
        let ramps = a.create_tag("Ramps").unwrap();
        let mut tags = a.map.tags.clone();
        tags.push(Tag { id: TagId(9), name: "Stage 1".into(), color: None, parent: None, hidden: false });
        tags.iter_mut().filter(|t| t.id == ramps).for_each(|t| t.parent = Some(TagId(9)));
        a.edit_tags(tags, "Edit tags").unwrap();
        a.set_hidden(&[brush], true).unwrap();

        a.selection = BTreeSet::from([layer]);
        let whole = a.copy_selection().unwrap();
        b.active_parent = b.create_layer("Mine").unwrap();
        b.paste(&whole, DVec3::ZERO).unwrap();
        let pasted = *b.selection.iter().next().unwrap();
        let node = |s: &Session, id: NodeId| s.map.get(id).unwrap().clone();
        assert_eq!(node(&b, pasted).parent, Some(ROOT), "a layer cannot go inside the active layer");
        let kids = node(&b, pasted).children;
        assert_eq!(kids.len(), 3);
        let source = |s: &Session, id| mapcraft_map::link::copy_of(&s.map, id).map(|l| l.0);
        assert_eq!(source(&b, kids[1]), Some(kids[0]), "the copy follows the pasted original");
        let inner = node(&b, node(&b, kids[0]).children[0]);
        assert!(inner.hidden, "what was hidden in it stays hidden");
        let name = |s: &Session, id: TagId| s.map.tags.iter().find(|t| t.id == id).map(|t| (t.name.clone(), t.parent)).unwrap();
        let (tag, above) = name(&b, inner.tags[0]);
        assert_eq!((tag.as_str(), name(&b, above.unwrap()).0.as_str()), ("Ramps", "Stage 1"));
        assert_eq!(b.map.tags.len(), 3);
        assert!(matches!(node(&b, kids[2]).kind, NodeKind::Prefab(p) if p.path == "../../prefabs/gate.mcmap"), "the prefab is found from the other folder");
        b.undo();
        assert_eq!(b.map.tags.len(), 1, "one undo takes the tags back too");

        a.selection = BTreeSet::from([copy]);
        let alone = a.copy_selection().unwrap();
        assert!(!alone.contains("a.mcmap"), "a path is written only for prefabs");
        b.paste(&alone, DVec3::ZERO).unwrap();
        let real = *b.selection.iter().next().unwrap();
        assert_eq!(source(&b, real), None);
        assert_eq!(
            b.map.get(node(&b, real).children[0]).unwrap().kind.brush().unwrap().bounds().unwrap().min,
            DVec3::X * 128.0,
            "without its original it is real"
        );
        a.paste(&alone, DVec3::ZERO).unwrap();
        let again = *a.selection.iter().next().unwrap();
        assert_eq!((source(&a, again), node(&a, again).children.len()), (Some(original), 0), "in its own map it still follows the original");
    }

    #[test]
    fn pasted_faces_take_material_alignment_and_attributes() {
        let mut s = session();
        let b = s.create_brush(Aabb::new(DVec3::ZERO, DVec3::splat(64.0))).unwrap();
        let faces = s.map.get(b).unwrap().kind.brush().unwrap().faces.clone();
        let mut src = faces[0].clone();
        src.material = "ramps/orange".into();
        src.u.offset = 7.0;
        src.attrs.insert("lightmapscale".into(), "8".into());
        s.face_selection = faces.iter().skip(1).map(|f| (b, f.id)).collect();
        let before = s.undo_label().map(str::to_string);
        s.paste_face(&src).unwrap();
        let after = s.map.get(b).unwrap().kind.brush().unwrap().faces.clone();
        assert!(after.iter().skip(1).all(|f| f.material == "ramps/orange" && f.attrs.get("lightmapscale").is_some_and(|v| v == "8")));
        assert_eq!(after[0].material, faces[0].material, "faces not picked keep theirs");
        assert!(s.undo() && s.undo_label().map(str::to_string) == before, "one undo step");
    }

    #[test]
    fn drop_to_floor_lands_each_object_on_what_is_below() {
        let mut s = session();
        s.create_brush(Aabb::new(DVec3::new(-512.0, -512.0, -64.0), DVec3::new(512.0, 512.0, 0.0))).unwrap();
        let shelf = s.create_brush(Aabb::new(DVec3::new(200.0, 200.0, 0.0), DVec3::new(300.0, 300.0, 32.0))).unwrap();
        let crate_ = s.create_brush(Aabb::new(DVec3::new(0.0, 0.0, 100.0), DVec3::new(32.0, 32.0, 132.0))).unwrap();
        let ent = s.create_point_entity("info_player_start", DVec3::new(250.0, 250.0, 300.0), vec![]).unwrap();
        let lost = s.create_point_entity("info_null", DVec3::new(5000.0, 0.0, 300.0), vec![]).unwrap();
        s.selection = BTreeSet::from([crate_, ent, lost]);
        let before = s.undo_label().map(str::to_string);
        assert_eq!(s.drop_to_floor(&|_| None).unwrap(), 1, "nothing is under the far entity");
        assert_eq!(brush(&s, crate_).bounds().unwrap().min.z, 0.0);
        assert_eq!(s.map.get(ent).unwrap().kind.entity().unwrap().origin(), Some(DVec3::new(250.0, 250.0, 32.0)), "lands on the shelf");
        assert_eq!(s.map.get(lost).unwrap().kind.entity().unwrap().origin(), Some(DVec3::new(5000.0, 0.0, 300.0)));
        assert!(s.undo() && s.undo_label().map(str::to_string) == before, "one undo step");
        s.selection = BTreeSet::from([ent]);
        let feet = |e: &Entity| e.origin().map(|o| Aabb::new(o - DVec3::new(16.0, 16.0, 24.0), o + DVec3::new(16.0, 16.0, 32.0)));
        s.drop_to_floor(&feet).unwrap();
        assert_eq!(s.map.get(ent).unwrap().kind.entity().unwrap().origin(), Some(DVec3::new(250.0, 250.0, 56.0)), "its box's bottom lands");
        assert!(s.map.get(shelf).is_some());
        s.selection = BTreeSet::from([lost]);
        assert!(matches!(s.drop_to_floor(&|_| None), Err(EngineError::Refused(_))), "nothing below anything selected");
    }

    #[test]
    fn drop_to_floor_passes_triggers_and_rises_out_of_its_floor() {
        let mut s = session();
        s.create_brush(Aabb::new(DVec3::new(-512.0, -512.0, -256.0), DVec3::new(512.0, 512.0, -128.0))).unwrap();
        s.create_brush(Aabb::new(DVec3::new(-256.0, -256.0, -16.0), DVec3::new(256.0, 256.0, 0.0))).unwrap();
        s.tex.material = "tools/trigger".into();
        s.create_brush(Aabb::new(DVec3::new(-64.0, -64.0, 0.0), DVec3::new(64.0, 64.0, 128.0))).unwrap();
        let ent = s.create_point_entity("info_player_start", DVec3::new(0.0, 0.0, 512.0), vec![]).unwrap();
        let sunk = s.create_point_entity("info_target", DVec3::new(128.0, 128.0, 0.0), vec![]).unwrap();
        s.selection = BTreeSet::from([ent, sunk]);
        let centered = |e: &Entity| e.origin().map(|o| Aabb::new(o - DVec3::splat(8.0), o + DVec3::splat(8.0)));
        assert_eq!(s.drop_to_floor(&centered).unwrap(), 0);
        let origin = |id| s.map.get(id).unwrap().kind.entity().unwrap().origin();
        assert_eq!(origin(ent), Some(DVec3::new(0.0, 0.0, 8.0)), "a zone trigger is not a floor");
        assert_eq!(origin(sunk), Some(DVec3::new(128.0, 128.0, 8.0)), "a box half in its floor rises onto it");
    }

    #[test]
    fn tilting_a_point_entity_records_pitch_and_roll() {
        let quat = |a: DVec3| DQuat::from_rotation_z(a.y.to_radians()) * DQuat::from_rotation_y(a.x.to_radians()) * DQuat::from_rotation_x(a.z.to_radians());
        let angles = |s: &Session, id| mapcraft_map::parse_vec3(s.map.get(id).unwrap().kind.entity().unwrap().get("angles").unwrap()).unwrap();
        let mut s = session();
        let prop = s.create_point_entity("prop_static", DVec3::ZERO, vec![("angles".into(), "0 90 0".into())]).unwrap();
        let bare = s.create_point_entity("prop_static", DVec3::splat(64.0), vec![]).unwrap();
        s.selection = BTreeSet::from([prop]);
        s.rotate_selection(DVec3::X, 90.0).unwrap();
        let expected = DQuat::from_rotation_x(90f64.to_radians()) * quat(DVec3::new(0.0, 90.0, 0.0));
        assert!(quat(angles(&s, prop)).abs_diff_eq(expected, 1e-9) || quat(angles(&s, prop)).abs_diff_eq(-expected, 1e-9), "{:?}", angles(&s, prop));
        s.selection = BTreeSet::from([bare]);
        s.rotate_selection(DVec3::Y, 45.0).unwrap();
        assert!(angles(&s, bare).abs_diff_eq(DVec3::new(45.0, 0.0, 0.0), 1e-9), "{:?}", angles(&s, bare));
        s.rotate_selection(DVec3::Z, 30.0).unwrap();
        assert!(angles(&s, bare).abs_diff_eq(DVec3::new(45.0, 30.0, 0.0), 1e-9), "a turn about Z adds to the yaw");
    }

    #[test]
    fn randomize_turns_each_object_about_itself_repeatably() {
        let mut s = session();
        let a = s.create_brush(Aabb::new(DVec3::ZERO, DVec3::new(128.0, 32.0, 32.0))).unwrap();
        let b = s.create_brush(Aabb::new(DVec3::splat(512.0), DVec3::new(640.0, 544.0, 544.0))).unwrap();
        let ent = s.create_point_entity("prop_static", DVec3::ZERO, vec![("angles".into(), "0 90 0".into())]).unwrap();
        s.selection = BTreeSet::from([a, b, ent]);
        let centers = |s: &Session| [a, b].map(|id| brush(s, id).bounds().unwrap().center());
        let before = centers(&s);
        let shape = brush(&s, a);
        let r = Randomize { yaw: 90.0, tilt: 0.0, scale: 0.0, seed: 7 };
        s.randomize_selection(&r, Some("randomize")).unwrap();
        let once = s.map.clone();
        for (c, was) in centers(&s).iter().zip(before) {
            assert!(c.distance(was) < 1e-6, "each object turns about its own center");
        }
        assert_ne!(brush(&s, a), shape, "it turned");
        let angles = s.map.get(ent).unwrap().kind.entity().unwrap().get("angles").unwrap().to_string();
        assert_ne!(angles, "0 90 0");
        assert!(s.cancel_coalesce("randomize"));
        s.randomize_selection(&r, Some("randomize")).unwrap();
        assert_eq!(s.map, once, "the same seed gives the same result");
    }

    #[test]
    fn carve_spares_what_is_hidden_and_locks_hold() {
        let mut s = session();
        let wall = s.create_brush(Aabb::new(DVec3::ZERO, DVec3::new(256.0, 32.0, 128.0))).unwrap();
        let layer = s.create_layer("Hidden").unwrap();
        let hidden = s.create_brush(Aabb::new(DVec3::new(0.0, 64.0, 0.0), DVec3::new(256.0, 96.0, 128.0))).unwrap();
        s.set_hidden(&[layer], true).unwrap();
        s.active_parent = ROOT;
        let cutter = s.create_brush(Aabb::new(DVec3::new(96.0, -32.0, 0.0), DVec3::new(160.0, 128.0, 64.0))).unwrap();
        s.selection = BTreeSet::from([cutter]);
        s.carve().unwrap();
        assert!(s.map.get(wall).is_none(), "the visible wall is cut");
        assert!(s.map.get(hidden).is_some(), "a brush in a hidden layer is left alone");

        s.selection = BTreeSet::from([cutter]);
        s.set_locked(&[cutter], true).unwrap();
        assert!(s.selection.is_empty() && s.map.get(cutter).unwrap().locked);
        s.unlock_all().unwrap();
        assert!(!s.map.get(cutter).unwrap().locked);
    }

    #[test]
    fn zones_stand_on_the_selected_platform() {
        let mut s = session();
        let platform = s.create_brush(Aabb::new(DVec3::new(0.0, 0.0, -32.0), DVec3::new(512.0, 256.0, 0.0))).unwrap();
        s.selection = BTreeSet::from([platform]);
        assert!(s.zone_from_selection("func_detail", 256.0).is_err(), "the default class is not a zone");
        let zone = s.zone_from_selection("zone_start", 256.0).unwrap();
        let node = s.map.get(zone).unwrap();
        assert_eq!(node.kind.entity().unwrap().classname, "zone_start");
        let b = s.map.get(node.children[0]).unwrap().kind.brush().unwrap();
        assert_eq!(b.bounds().unwrap(), Aabb::new(DVec3::ZERO, DVec3::new(512.0, 256.0, 256.0)));
        assert!(b.faces.iter().all(|f| f.material == "tools/trigger"));
        s.triggers = vec!["zone_*".into()];
        s.selection = BTreeSet::from([platform]);
        let zone = s.zone_from_selection("zone_start", 256.0).unwrap();
        let b = s.map.get(zone).and_then(|n| s.map.get(n.children[0])).unwrap().kind.brush().unwrap();
        assert!(b.faces.iter().all(|f| f.material.is_empty()), "a trigger zone is untextured");
    }

    #[test]
    fn tying_brushes_to_a_trigger_clears_their_materials() {
        let mut s = session();
        let a = s.create_brush(Aabb::new(DVec3::ZERO, DVec3::splat(64.0))).unwrap();
        let untextured = |s: &Session| brush(s, a).faces.iter().all(|f| f.material.is_empty());
        s.selection = BTreeSet::from([a]);
        s.tie_to_entity("func_door").unwrap();
        assert!(!untextured(&s), "a door keeps its materials");
        s.undo();
        s.selection = BTreeSet::from([a]);
        s.tie_to_entity("Trigger_Multiple").unwrap();
        assert!(untextured(&s));
        s.undo();
        assert!(!untextured(&s), "the materials come back with the same undo step");
        s.redo();
        let ent = s.create_point_entity("info_target", DVec3::new(32.0, 32.0, 256.0), vec![]).unwrap();
        s.selection = BTreeSet::from([ent]);
        assert!(s.drop_to_floor(&|_| None).is_err(), "a trigger is not a floor");
    }

    #[test]
    fn drawing_a_brush_entity_is_one_undo_step() {
        let mut s = session();
        let before = s.map.nodes().count();
        let ent = s.create_brush_entity(Shape::Block, Aabb::new(DVec3::ZERO, DVec3::splat(64.0)), "trigger_once", vec![("wait".into(), "1".into())]).unwrap();
        let node = s.map.get(ent).unwrap();
        assert_eq!(node.kind.entity().map(|e| (e.classname.as_str(), e.get("wait"))), Some(("trigger_once", Some("1"))));
        assert_eq!(node.children.len(), 1);
        assert!(brush(&s, node.children[0]).faces.iter().all(|f| f.material.is_empty()), "a trigger is untextured");
        assert_eq!(s.selection, BTreeSet::from([ent]));
        s.undo();
        assert_eq!(s.map.nodes().count(), before);
        let door = s.create_brush_entity(Shape::Block, Aabb::new(DVec3::ZERO, DVec3::splat(64.0)), "func_door", Vec::new()).unwrap();
        let child = s.map.get(door).unwrap().children[0];
        assert!(brush(&s, child).faces.iter().all(|f| !f.material.is_empty()), "a door keeps its material");
    }

    #[test]
    fn exports_fill_untextured_trigger_faces() {
        let mut s = session();
        let door = s.create_brush(Aabb::new(DVec3::ZERO, DVec3::splat(64.0))).unwrap();
        s.selection = BTreeSet::from([door]);
        s.clear_material().unwrap();
        s.tie_to_entity("func_door").unwrap();
        let trigger = s.create_brush(Aabb::new(DVec3::splat(128.0), DVec3::splat(192.0))).unwrap();
        s.selection = BTreeSet::from([trigger]);
        s.tie_to_entity("trigger_once").unwrap();
        crate::fill_trigger_materials(&mut s.map, &["trigger*".into()], "tools/toolstrigger");
        assert!(brush(&s, trigger).faces.iter().all(|f| f.material == "tools/toolstrigger"));
        assert!(brush(&s, door).faces.iter().all(|f| f.material.is_empty()), "only triggers are filled");
    }

    #[test]
    fn snap_selection_to_grid_moves_each_object() {
        let mut s = session();
        s.grid = 16.0;
        let loose = s.create_brush(Aabb::new(DVec3::new(3.0, 5.0, 0.0), DVec3::new(67.0, 69.0, 64.0))).unwrap();
        let ent = s.create_point_entity("info_player_start", DVec3::new(10.0, 30.0, 7.0), vec![]).unwrap();
        let inner = s.create_brush(Aabb::new(DVec3::new(96.0, 96.0, 0.0), DVec3::new(140.0, 140.0, 40.0))).unwrap();
        let off = s.create_brush(Aabb::new(DVec3::new(150.0, 150.0, 4.0), DVec3::new(170.0, 170.0, 24.0))).unwrap();
        let prop = s.create_point_entity("prop_static", DVec3::new(201.0, 203.0, 2.0), vec![]).unwrap();
        s.selection = BTreeSet::from([inner, off, prop]);
        let group = s.group_selection().unwrap();
        s.select_all();
        assert_eq!(s.selection, BTreeSet::from([loose, ent, group]));
        s.snap_selection_to_grid().unwrap();
        let bounds = |s: &Session, id| s.map.get(id).unwrap().kind.brush().unwrap().bounds().unwrap();
        assert_eq!((bounds(&s, loose).min, bounds(&s, loose).max), (DVec3::ZERO, DVec3::splat(64.0)), "moved, not reshaped");
        assert_eq!(s.map.get(ent).unwrap().kind.entity().unwrap().origin(), Some(DVec3::new(16.0, 32.0, 0.0)));
        assert_eq!(bounds(&s, inner).min, DVec3::new(96.0, 96.0, 0.0), "a plain group snaps each thing in it");
        assert_eq!(bounds(&s, off).min, DVec3::new(144.0, 144.0, 0.0), "even when its lowest corner is already on the grid");
        assert_eq!(s.map.get(prop).unwrap().kind.entity().unwrap().origin(), Some(DVec3::new(208.0, 208.0, 0.0)));
        let undo = s.undo_label().map(str::to_string);
        s.snap_selection_to_grid().unwrap();
        assert_eq!(s.undo_label().map(str::to_string), undo, "snapping what is on the grid adds no undo step");
    }

    #[test]
    fn rotating_a_point_entity_turns_its_facing() {
        let mut s = session();
        let props = |a: &str, b: &str| vec![(a.to_string(), b.to_string())];
        let spawn = s.create_point_entity("info_player_start", DVec3::new(32.0, 32.0, 0.0), props("angles", "0 30 0")).unwrap();
        let quake = s.create_point_entity("info_player_start", DVec3::new(32.0, 32.0, 0.0), props("angle", "90")).unwrap();
        let key = |s: &Session, id, k| s.map.get(id).unwrap().kind.entity().unwrap().get(k).map(str::to_string);
        s.selection = BTreeSet::from([spawn]);
        s.rotate_selection(DVec3::Z, 90.0).unwrap();
        assert_eq!(key(&s, spawn, "angles").as_deref(), Some("0 120 0"));
        assert_eq!(key(&s, spawn, "origin").as_deref(), Some("32 32 0"));
        s.selection = BTreeSet::from([quake]);
        s.rotate_selection(DVec3::Z, -135.0).unwrap();
        assert_eq!(key(&s, quake, "angle").as_deref(), Some("315"));
        s.translate_selection(DVec3::new(16.0, 0.0, 0.0), None).unwrap();
        assert_eq!(key(&s, quake, "angle").as_deref(), Some("315"), "moving leaves the facing alone");
    }

    #[test]
    fn brush_entity_origins_follow_their_brushes() {
        let mut s = session();
        let b = s.create_brush(Aabb::new(DVec3::ZERO, DVec3::new(64.0, 8.0, 128.0))).unwrap();
        let door = s.tie_to_entity("func_door_rotating").unwrap();
        let key = |s: &Session, id| s.map.get(id).unwrap().kind.entity().unwrap().get("origin").map(str::to_string);
        assert_eq!(s.selected_brush_entities(), [door]);
        s.selection = BTreeSet::from([b]);
        assert_eq!(s.selected_brush_entities(), [door], "a selected brush counts its entity");
        s.set_origins(&[door], Some(DVec3::new(0.0, 4.0, 0.0)), None).unwrap();
        s.selection = BTreeSet::from([door]);
        s.translate_selection(DVec3::new(32.0, 0.0, 0.0), None).unwrap();
        assert_eq!(key(&s, door).as_deref(), Some("32 4 0"), "the hinge moves with the door");
        s.rotate_selection(DVec3::Z, 90.0).unwrap();
        let hinge = s.map.get(door).unwrap().kind.entity().unwrap().origin().unwrap();
        let corner = s.bounds_of([door]).unwrap();
        assert!((hinge.x - corner.max.x + 4.0).abs() < 1e-6 && (hinge.y - corner.min.y).abs() < 1e-6, "and turns with it: {hinge:?} in {corner:?}");
        s.duplicate_selection(DVec3::new(0.0, 0.0, 256.0), None).unwrap();
        let copy = *s.selection.iter().next().unwrap();
        assert_eq!(s.map.get(copy).unwrap().kind.entity().unwrap().origin(), Some(hinge + DVec3::Z * 256.0), "and copies keep it in place");

        s.selection = BTreeSet::from([door]);
        crate::execute(&mut s, "tools.center_origins").unwrap();
        let (origin, center) = (s.map.get(door).unwrap().kind.entity().unwrap().origin().unwrap(), s.bounds_of([door]).unwrap().center());
        assert!(origin.abs_diff_eq(center, 1e-6), "{origin:?} is not {center:?}");
        assert_eq!(s.undo_label(), Some("Set origin"));
    }

    #[test]
    fn create_move_duplicate_delete() {
        let mut s = session();
        let b = s.create_brush(Aabb::new(DVec3::ZERO, DVec3::splat(64.0))).unwrap();
        let ent = s.create_point_entity("info_player_start", DVec3::new(32.0, 32.0, 0.0), vec![]).unwrap();
        s.selection = BTreeSet::from([b, ent]);
        s.translate_selection(DVec3::new(16.0, 0.0, 0.0), None).unwrap();
        assert_eq!(s.map.get(ent).unwrap().kind.entity().unwrap().get("origin"), Some("48 32 0"));
        assert_eq!(s.map.get(b).unwrap().kind.brush().unwrap().bounds().unwrap().min.x, 16.0);
        s.duplicate_selection(DVec3::new(0.0, 128.0, 0.0), None).unwrap();
        assert_eq!(s.selection.len(), 2);
        assert!(!s.selection.contains(&b));
        assert_eq!(s.map.len(), 5);
        s.delete_selection().unwrap();
        assert_eq!(s.map.len(), 3);
        s.undo();
        s.undo();
        assert_eq!(s.map.len(), 3);
        assert!(s.selection.contains(&b));
    }

    #[test]
    fn carve_hollow_clip() {
        let mut s = session();
        s.create_brush(Aabb::new(DVec3::ZERO, DVec3::splat(64.0))).unwrap();
        s.create_brush(Aabb::new(DVec3::splat(48.0), DVec3::splat(80.0))).unwrap();
        s.carve().unwrap();
        let expected = 64.0f64.powi(3) - 16.0f64.powi(3) + 32.0f64.powi(3);
        assert!((volume(&s) - expected).abs() < 1e-6);
        s.undo();
        assert!((volume(&s) - (64.0f64.powi(3) + 32.0f64.powi(3))).abs() < 1e-6);

        s.hollow(8.0).unwrap();
        assert_eq!(s.selection.len(), 1, "a hollowed brush is one group of walls");
        assert!(s.selection.iter().all(|g| s.map.get(*g).unwrap().children.len() == 6));

        let mut s = session();
        s.create_brush(Aabb::new(DVec3::ZERO, DVec3::splat(64.0))).unwrap();
        let pts = [DVec3::new(32.0, 1.0, 0.0), DVec3::new(32.0, 0.0, 0.0), DVec3::new(32.0, 0.0, 1.0)];
        s.clip(pts, ClipKeep::Both).unwrap();
        assert_eq!(s.selection.len(), 2);
        s.clip(pts, ClipKeep::Back).unwrap();
        assert_eq!(s.selection.len(), 1);
        assert!((volume(&s) - 64.0f64.powi(3) / 2.0).abs() < 1e-6);
    }

    #[test]
    fn groups_and_entities() {
        let mut s = session();
        let a = s.create_brush(Aabb::new(DVec3::ZERO, DVec3::splat(64.0))).unwrap();
        let b = s.create_brush(Aabb::new(DVec3::splat(100.0), DVec3::splat(164.0))).unwrap();
        s.selection = BTreeSet::from([a, b]);
        let g = s.group_selection().unwrap();
        assert_eq!(s.map.get(g).unwrap().children, vec![a, b]);
        s.ungroup_selection().unwrap();
        assert!(s.map.get(g).is_none());
        assert_eq!(s.map.get(a).unwrap().parent, Some(ROOT));

        s.selection = BTreeSet::from([a]);
        let ent = s.tie_to_entity("zone_start").unwrap();
        assert_eq!(s.map.get(a).unwrap().parent, Some(ent));
        s.set_property(ent, "course_id", "2").unwrap();
        assert_eq!(s.map.get(ent).unwrap().kind.entity().unwrap().get("course_id"), Some("2"));
        s.move_to_world().unwrap();
        assert!(s.map.get(ent).is_none());

        s.tex.material = "ramps/orange".into();
        s.selection = BTreeSet::from([a]);
        s.apply_material().unwrap();
        assert!(s.map.get(a).unwrap().kind.brush().unwrap().faces.iter().all(|f| f.material == "ramps/orange"));
        assert!(matches!(Session::default().carve(), Err(EngineError::NothingSelected)));
    }

    #[test]
    fn clipboard_rotate_merge_vertices() {
        let mut s = session();
        let a = s.create_brush(Aabb::new(DVec3::ZERO, DVec3::new(64.0, 32.0, 16.0))).unwrap();
        let text = s.copy_selection().unwrap();
        s.paste(&text, DVec3::new(0.0, 0.0, 64.0)).unwrap();
        assert_eq!(s.map.len(), 3);
        let copy = *s.selection.iter().next().unwrap();
        assert_ne!(copy, a);
        assert_eq!(s.map.get(copy).unwrap().kind.brush().unwrap().bounds().unwrap().min.z, 64.0);

        s.selection = BTreeSet::from([a]);
        s.rotate_selection(DVec3::Z, 90.0).unwrap();
        let b = s.map.get(a).unwrap().kind.brush().unwrap().bounds().unwrap();
        assert!((b.size().x - 32.0).abs() < 1e-6 && (b.size().y - 64.0).abs() < 1e-6);
        s.flip_selection(0).unwrap();
        assert!((s.map.get(a).unwrap().kind.brush().unwrap().solid().unwrap().volume() - 64.0 * 32.0 * 16.0).abs() < 1e-6);

        let mut s = session();
        let a = s.create_brush(Aabb::new(DVec3::ZERO, DVec3::splat(32.0))).unwrap();
        let b = s.create_brush(Aabb::new(DVec3::new(32.0, 0.0, 0.0), DVec3::new(64.0, 32.0, 32.0))).unwrap();
        s.selection = BTreeSet::from([a, b]);
        let m = s.merge_selection().unwrap();
        assert_eq!(s.map.len(), 2);
        s.move_vertices(&[(DVec3::new(64.0, 32.0, 32.0), DVec3::new(64.0, 32.0, 64.0))], None).unwrap();
        assert!(s.map.get(m).unwrap().kind.brush().unwrap().bounds().unwrap().max.z == 64.0);

        let w = s.create_shape(Shape::Wedge, Aabb::new(DVec3::ZERO, DVec3::splat(64.0))).unwrap()[0];
        let face = s.map.get(w).unwrap().kind.brush().unwrap().faces[0].id;
        s.face_selection = BTreeSet::from([(w, face)]);
        s.edit_faces("Scale", None, |f| f.u.scale = 2.0).unwrap();
        assert_eq!(s.map.get(w).unwrap().kind.brush().unwrap().faces[0].u.scale, 2.0);

        let block = s.create_brush(Aabb::new(DVec3::ZERO, DVec3::splat(64.0))).unwrap();
        let b = s.map.get(block).unwrap().kind.brush().unwrap().clone();
        let top = b.faces.iter().find(|f| f.plane().unwrap().normal.z > 0.99).unwrap().id;
        let faces = vec![(block, b.clone(), top)];
        assert!(s.extrude(&faces, Push::Distance(16.0), ExtrudeMode::Resize, &[], Some("x")).unwrap().is_empty());
        s.extrude(&faces, Push::Distance(32.0), ExtrudeMode::Resize, &[], Some("x")).unwrap();
        assert_eq!(s.map.get(block).unwrap().kind.brush().unwrap().bounds().unwrap().max.z, 96.0);
        assert!(s.extrude(&faces, Push::Distance(-64.0), ExtrudeMode::Resize, &[], Some("x")).is_err());
        s.end_coalesce();
        s.undo();
        let made = s.extrude(&faces, Push::Distance(32.0), ExtrudeMode::Split, &[], Some("y")).unwrap();
        let made = s.extrude(&faces, Push::Distance(48.0), ExtrudeMode::Split, &made, Some("y")).unwrap();
        assert_eq!(made.len(), 1);
        assert_eq!(s.map.get(made[0]).unwrap().kind.brush().unwrap().bounds().unwrap().min.z, 64.0);
        assert_eq!(s.map.get(block).unwrap().kind.brush().unwrap().bounds().unwrap().max.z, 64.0);
        let inward = s.extrude(&faces, Push::Distance(-16.0), ExtrudeMode::Split, &made, Some("y")).unwrap();
        assert_eq!(s.map.get(block).unwrap().kind.brush().unwrap().bounds().unwrap().max.z, 48.0);
        assert_eq!(s.map.get(inward[0]).unwrap().kind.brush().unwrap().bounds().unwrap().min.z, 48.0);
        let dragged = b.faces.iter().find(|f| f.id == top).unwrap();
        let cut = s.map.get(block).unwrap().kind.brush().unwrap().faces.iter().find(|f| f.id == top).unwrap().clone();
        assert_eq!(Face { points: dragged.points, ..cut }, *dragged, "the cut face takes the dragged face's id and texture");
        s.end_coalesce();
        s.undo();
        assert_eq!(s.map.get(block).unwrap().kind.brush().unwrap().bounds().unwrap().max.z, 64.0);
        assert!(s.map.get(inward[0]).is_none(), "a whole drag undoes in one step");

        let arch = Shape::Arch { sides: 6, arc: 180.0, start: 0.0, thickness: 16.0 };
        let ids = s.create_shape(arch, Aabb::new(DVec3::ZERO, DVec3::new(256.0, 256.0, 32.0))).unwrap();
        assert_eq!(ids.len(), 6);
        let group = s.map.get(ids[0]).unwrap().parent.unwrap();
        assert_eq!(s.selection, BTreeSet::from([group]), "an arch comes grouped");
        assert_eq!(s.map.get(group).unwrap().children.len(), 6);
    }

    #[test]
    fn hide_isolate_and_typing() {
        let mut s = session();
        let a = s.create_brush(Aabb::new(DVec3::ZERO, DVec3::splat(64.0))).unwrap();
        let b = s.create_brush(Aabb::new(DVec3::splat(100.0), DVec3::splat(164.0))).unwrap();
        s.selection = BTreeSet::from([a]);
        s.isolate_selection().unwrap();
        assert!(s.map.get(b).unwrap().hidden && !s.map.get(a).unwrap().hidden);
        s.show_all().unwrap();
        assert!(!s.map.get(b).unwrap().hidden);

        let ent = s.create_point_entity("info_target", DVec3::ZERO, vec![]).unwrap();
        for name in ["s", "sp", "spa", "spawn"] {
            let NodeKind::Entity(mut e) = s.map.get(ent).unwrap().kind.clone() else { panic!() };
            e.set("targetname", name);
            s.set_kind(ent, NodeKind::Entity(e), "Edit targetname", Some("prop:targetname")).unwrap();
        }
        assert_eq!(s.map.get(ent).unwrap().kind.entity().unwrap().get("targetname"), Some("spawn"));
        s.undo();
        assert_eq!(s.map.get(ent).unwrap().kind.entity().unwrap().get("targetname"), None);
    }

    #[test]
    fn scale_drags_rescale_models_in_one_step() {
        assert_eq!(dragged_model_scale(1.0, 1.4, true), 1.0);
        assert_eq!(dragged_model_scale(1.0, 2.6, true), 3.0);
        assert_eq!(dragged_model_scale(2.0, 0.1, true), 1.0, "snapping never goes below 1");
        assert_eq!(dragged_model_scale(1.0, 1.234, false), 1.23);
        assert!(dragged_model_scale(1.0, 0.0, false) > 0.0);
        assert_eq!(dragged_model_scale(2.0, f64::NAN, false), 2.0);

        let mut s = session();
        let ent = s.create_point_entity("prop", DVec3::new(8.0, 0.0, 0.0), vec![("modelscale".into(), "2".into())]).unwrap();
        let get = |s: &Session, k: &str| s.map.get(ent).unwrap().kind.entity().unwrap().get(k).map(str::to_owned);
        let m = DMat4::from_scale(DVec3::new(2.0, 1.0, 1.0));
        s.scale_selection(&m, &[(ent, 3.0)], "Scale", Some("drag-scale")).unwrap();
        s.scale_selection(&m, &[(ent, 4.0)], "Scale", Some("drag-scale")).unwrap();
        s.end_coalesce();
        assert_eq!(get(&s, "modelscale").as_deref(), Some("4"), "the key the entity already uses is kept");
        assert_eq!(get(&s, "scale"), None);
        assert_eq!(get(&s, "origin").as_deref(), Some("32 0 0"));
        s.undo();
        assert_eq!(get(&s, "modelscale").as_deref(), Some("2"), "the whole drag undoes at once");
        assert_eq!(get(&s, "origin").as_deref(), Some("8 0 0"));
    }
}
