//! Extrude, rotate and scale tools (TrenchBroom's extrude tool with Godot-style transform modes).

use std::collections::BTreeSet;

use egui::{Color32, Pos2, Rect, Stroke, Vec2};
use mapcraft_engine::{ExtrudeMode, FacePick, Push};
use mapcraft_geom::{Aabb, DMat3, DMat4, DQuat, DVec3, Solid, snap_travel};
use mapcraft_map::{Brush, FaceId, NodeId, share_edge};
use mapcraft_render::{Camera, EntityStyle, LineVertex, box_lines};

use crate::app::MapCraftApp;
use crate::viewport::{AXES, Drag, Tool, box_transform, closest_on_axis, dvec, segment_distance, uniform_stretch};

/// `degrees` pulled to the nearest multiple of `step`, or itself when `step` is 0 and turns are free.
pub(crate) fn stepped(degrees: f64, step: f64) -> f64 {
    if step > 0.0 { (degrees / step).round() * step } else { degrees }
}

/// How close on screen, in points, the pointer must be to pick a face edge or a gizmo.
const REACH: f32 = 6.0;
/// How far past a brush, in points, Shift+drag in the select tools reaches for a silhouette edge in the 3D view.
const EDGE_REACH: f32 = 40.0;

/// The faces of one or more brushes an extrude would drag.
#[derive(Clone, Debug)]
pub(crate) struct ExtrudeHover {
    pub view: usize,
    pub faces: Vec<(NodeId, FaceId)>,
    pub polygons: Vec<Vec<DVec3>>,
    pub normal: DVec3,
    /// Where a 3D drag takes hold: the hit point or a point on the grabbed edge.
    pub anchor: DVec3,
    /// The visible face's normal when an edge was grabbed; the pointer then moves on its plane through `anchor`.
    pub reference: Option<DVec3>,
}

/// An edge of a selected brush between a face toward the eye and one edge-on or away from it.
struct Silhouette {
    screen: f32,
    id: NodeId,
    hidden: usize,
    visible: DVec3,
    ends: [DVec3; 2],
    /// The point of the edge nearest the pointer's ray.
    point: DVec3,
}

/// Each edge of `solid` with the indices of the two faces meeting there.
fn solid_edges(solid: &Solid) -> Vec<(DVec3, DVec3, usize, usize)> {
    let on = |w: &mapcraft_geom::Winding, p: DVec3| w.0.iter().any(|q| q.distance_squared(p) < 1e-6);
    let mut out = Vec::new();
    for (i, w) in solid.faces.iter().enumerate() {
        let Some(w) = w else { continue };
        for (a, b) in w.0.iter().zip(w.0.iter().cycle().skip(1)) {
            if let Some((j, _)) = solid.faces.iter().enumerate().skip(i + 1).find(|(_, o)| o.as_ref().is_some_and(|o| on(o, *a) && on(o, *b))) {
                out.push((*a, *b, i, j));
            }
        }
    }
    out
}

fn to_screen(cam: &Camera, rect: Rect, p: DVec3) -> Option<Pos2> {
    cam.project(p, dvec(rect.size())).map(|q| rect.min + Vec2::new(q.x as f32, q.y as f32))
}

/// The signed angle of `p` around `axis` through `center`, measured in a basis whose cross
/// product is `axis`, so a growing angle is a positive turn about it.
fn angle_about(axis: DVec3, center: DVec3, p: DVec3) -> f64 {
    let b1 = axis.any_orthonormal_vector();
    let b2 = axis.cross(b1);
    let d = p - center;
    d.dot(b2).atan2(d.dot(b1))
}

/// Points on the circle of `radius` about `axis` through `center`, from angle `from` to `to` as
/// `angle_about` measures them, at most one full turn.
fn arc_points(axis: DVec3, center: DVec3, radius: f64, from: f64, to: f64) -> Vec<DVec3> {
    let b1 = axis.any_orthonormal_vector();
    let b2 = axis.cross(b1);
    let sweep = (to - from).clamp(-std::f64::consts::TAU, std::f64::consts::TAU);
    let steps = ((sweep.abs() / std::f64::consts::TAU * 64.0).ceil() as usize).max(1);
    (0..=steps)
        .map(|k| {
            let a = from + sweep * k as f64 / steps as f64;
            center + (b1 * a.cos() + b2 * a.sin()) * radius
        })
        .collect()
}

/// `p` turned `degrees` about `axis` through `center`.
fn turn_about(axis: DVec3, center: DVec3, degrees: f64, p: DVec3) -> DVec3 {
    center + DQuat::from_axis_angle(axis, degrees.to_radians()) * (p - center)
}

/// The signed turn in degrees, with the unsnapped angle after it when snapping moved it.
fn turn_label(applied: f64, raw: f64) -> String {
    if (raw - applied).abs() < 0.05 { format!("{applied:+.1}\u{b0}") } else { format!("{applied:+.1}\u{b0} ({raw:+.1}\u{b0})") }
}

fn wrap(a: f64) -> f64 {
    (a + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU) - std::f64::consts::PI
}

impl MapCraftApp {
    /// Where a block drawn in the 3D view starts: on the face under the pointer, else on the
    /// ground plane. Returns the plane's axis, which way the block rises, and the snapped point.
    pub(crate) fn block_base(&self, index: usize, rect: Rect, pos: Pos2) -> Option<(usize, f64, DVec3)> {
        let cam = self.panes.get(index)?.camera;
        if cam.is_2d() {
            return None;
        }
        let (origin, dir) = cam.ray(dvec(pos - rect.min), dvec(rect.size()));
        let (normal, mut hit, dist) = match self.pick_face(origin, dir, true) {
            Some((id, face, t)) => {
                let plane = self.session.map.get(id)?.kind.brush()?.faces.iter().find(|f| f.id == face)?.plane()?;
                (plane.normal, origin + dir * t, plane.dist)
            }
            None if dir.z.abs() > 1e-9 && -origin.z / dir.z > 0.0 => (DVec3::Z * origin.z.signum(), origin + dir * (-origin.z / dir.z), 0.0),
            None => return None,
        };
        let axis = normal.abs().max_position();
        let sign = if normal[axis] >= 0.0 { 1.0 } else { -1.0 };
        // Ray hits drift off axis-aligned faces by rounding error.
        if (normal[axis].abs() - 1.0).abs() < 1e-9 {
            hit[axis] = dist * sign;
        }
        Some((axis, sign, self.snap_in_plane(axis, hit)))
    }

    /// `p` with the two coordinates across `axis` on the grid while grid snapping is on.
    pub(crate) fn snap_in_plane(&self, axis: usize, p: DVec3) -> DVec3 {
        if !self.prefs.get().view.snap_grid {
            return p;
        }
        let g = self.session.grid;
        let mut out = p;
        for k in (0..3).filter(|k| *k != axis) {
            out[k] = (p[k] / g).round() * g;
        }
        out
    }

    pub(crate) fn begin_block_3d(&mut self, index: usize, rect: Rect, pos: Pos2) {
        let Some((axis, sign, start)) = self.block_base(index, rect, pos) else { return };
        let depth = self.last_box.size()[axis];
        let height = if depth > 0.0 { depth } else { self.session.grid.max(1.0) * 4.0 };
        self.drag = Drag::Block3d { view: index, axis, sign, offset: start[axis], start, end: start, height };
    }

    /// Drags the far corner across the base plane, or with Shift held, the height.
    pub(crate) fn update_block_3d(&mut self, index: usize, rect: Rect, pos: Pos2, shift: bool) {
        let Drag::Block3d { view, axis, sign, offset, start, end, height } = self.drag.clone() else { return };
        let Some(cam) = self.panes.get(index).map(|p| p.camera) else { return };
        let (origin, dir) = cam.ray(dvec(pos - rect.min), dvec(rect.size()));
        let mut normal = DVec3::ZERO;
        normal[axis] = sign;
        if shift {
            let Some(t) = closest_on_axis(end, normal, origin, dir) else { return };
            let g = self.session.grid.max(1.0);
            let h = if self.prefs.get().view.snap_grid { (t / g).round() * g } else { t };
            self.drag = Drag::Block3d { view, axis, sign, offset, start, end, height: h.max(g) };
            return;
        }
        let den = dir[axis];
        if den.abs() < 1e-9 {
            return;
        }
        let t = (offset - origin[axis]) / den;
        if t <= 0.0 {
            return;
        }
        let end = self.snap_in_plane(axis, origin + dir * t);
        self.snap_mark = Some((index, end, false));
        self.drag = Drag::Block3d { view, axis, sign, offset, start, end, height };
    }

    pub(crate) fn block_3d_box(&self) -> Option<Aabb> {
        self.block_3d_box_of(&self.drag)
    }

    /// The block a 3D block drag would make, if its base has an area.
    pub(crate) fn block_3d_box_of(&self, drag: &Drag) -> Option<Aabb> {
        let Drag::Block3d { axis, sign, offset, start, end, height, .. } = drag else { return None };
        let mut top = *end;
        top[*axis] = offset + sign * height;
        let b = Aabb::new(*start, top);
        let size = b.size();
        (0..3).filter(|k| k != axis).all(|k| size[k] > 1e-9).then_some(b)
    }

    /// Extrude takes over from the select tools while Shift is held, as in TrenchBroom, and from the Face tool where Alt+Shift transfers a look.
    pub(crate) fn extrude_wanted(&self, mods: egui::Modifiers) -> bool {
        match self.tool {
            Tool::Extrude => true,
            Tool::Select | Tool::Move => mods.shift,
            Tool::Face => mods.shift && (mods.command || !mods.alt),
            _ => false,
        }
    }

    /// Whether a face drag moves the picked faces, each along its own normal, instead of faces of the selected brushes.
    pub(crate) fn extrudes_picks(&self) -> bool {
        self.tool == Tool::Face || (self.tool == Tool::Extrude && !self.session.face_selection.is_empty())
    }

    /// The picked faces, when one of them is under the pointer in the 3D view or edge-on beside it in a 2D view.
    fn picks_hit(&self, index: usize, rect: Rect, pos: Pos2) -> Option<ExtrudeHover> {
        let cam = self.panes.get(index)?.camera;
        let picks = &self.session.face_selection;
        let (id, face, anchor) = if cam.is_2d() {
            let ids: BTreeSet<NodeId> = picks.iter().map(|(id, _)| *id).collect();
            let brushes = self.solids(ids);
            let (id, i) = self.edge_on_face(&cam, rect, pos, &brushes, picks)?;
            (id, brushes.iter().find(|(b, ..)| *b == id)?.1.faces.get(i)?.id, DVec3::ZERO)
        } else {
            let (origin, dir) = cam.ray(dvec(pos - rect.min), dvec(rect.size()));
            self.pick_face(origin, dir, false).filter(|(id, face, _)| picks.contains(&(*id, *face))).map(|(id, face, t)| (id, face, origin + dir * t))?
        };
        let normal = self.session.map.get(id)?.kind.brush()?.faces.iter().find(|f| f.id == face)?.plane()?.normal;
        Some(ExtrudeHover { view: index, faces: picks.iter().copied().collect(), polygons: Vec::new(), normal, anchor, reference: None })
    }

    /// The brushes a face drag reshapes, selected or not.
    pub(crate) fn extruding(&self) -> BTreeSet<NodeId> {
        let Drag::Extrude { faces, created, mode, .. } = &self.drag else { return BTreeSet::new() };
        faces.iter().filter(|_| *mode != ExtrudeMode::Stamp).map(|f| f.0).chain(created.iter().copied()).collect()
    }

    fn solids(&self, ids: impl IntoIterator<Item = NodeId>) -> Vec<(NodeId, Brush, Solid)> {
        let solid = |id: NodeId| {
            let b = self.session.map.get(id)?.kind.brush()?.clone();
            let solid = b.solid().ok()?;
            Some((id, b, solid))
        };
        ids.into_iter().filter_map(solid).collect()
    }

    /// The faces a drag would move: the face hit or the hidden face at an outline edge in 3D, the nearest edge-on face in 2D.
    /// A stamp takes only the faces on its own side, since the other side of a seam is inside a neighbor.
    pub(crate) fn extrude_hit(&self, index: usize, rect: Rect, pos: Pos2, stamp: bool) -> Option<ExtrudeHover> {
        if self.extrudes_picks() {
            return self.picks_hit(index, rect, pos);
        }
        let cam = self.panes.get(index)?.camera;
        let brushes = self.solids(self.session.selected_brushes());
        let (id, i, anchor, reference) = if cam.is_2d() {
            self.edge_on_face(&cam, rect, pos, &brushes, &Default::default()).map(|(id, i)| (id, i, DVec3::ZERO, None))?
        } else {
            self.face_3d(&cam, rect, pos, &brushes, stamp)?
        };
        let brush = |id: NodeId| brushes.iter().find(|(b, ..)| *b == id).map(|(_, b, _)| b);
        let face = brush(id)?.faces.get(i)?;
        let normal = face.plane()?.normal;
        let along = |b: NodeId, f: FaceId| brush(b).and_then(|b| b.faces.iter().find(|x| x.id == f)?.plane()).is_some_and(|p| p.normal.dot(normal) > 0.0);
        let mut group = self.session.extrude_group(id, face.id);
        group.retain(|(b, f, _)| !stamp || along(*b, *f));
        let polygons: Vec<Vec<DVec3>> = group.iter().map(|(.., w)| w.0.clone()).collect();
        Some(ExtrudeHover { view: index, faces: group.iter().map(|(b, f, _)| (*b, *f)).collect(), polygons, normal, anchor, reference })
    }

    /// The edge-on face nearest the pointer in a 2D view, one of `picks` if there are any; off the selection the Extrude tool reaches it from any distance.
    fn edge_on_face(&self, cam: &Camera, rect: Rect, pos: Pos2, brushes: &[(NodeId, Brush, Solid)], picks: &BTreeSet<FacePick>) -> Option<(NodeId, usize)> {
        let (r, u, depth) = cam.view.axes();
        let cursor = cam.plane_point(dvec(pos - rect.min), dvec(rect.size()));
        let (mut near, mut any): (Option<(f64, NodeId, usize)>, Option<(f64, NodeId, usize)>) = (None, None);
        for (id, b, solid) in brushes {
            for (i, (f, w)) in b.faces.iter().zip(&solid.faces).enumerate() {
                let (Some(w), Some(n)) = (w, f.plane().map(|p| p.normal)) else { continue };
                if n.dot(depth).abs() > 1e-6 || !(picks.is_empty() || picks.contains(&(*id, f.id))) {
                    continue;
                }
                let pts: Vec<Pos2> = w.0.iter().filter_map(|p| to_screen(cam, rect, *p)).collect();
                let dist = pts.iter().zip(pts.iter().cycle().skip(1)).map(|(a, b)| segment_distance(pos, *a, *b)).fold(f32::INFINITY, f32::min);
                // Of two faces under the pointer, the one facing it wins.
                let facing = (cursor - w.center()).dot(n) >= 0.0;
                let score = f64::from(dist) - if facing { f64::from(REACH) } else { 0.0 };
                if dist < REACH && near.is_none_or(|(s, ..)| score < s) {
                    near = Some((score, *id, i));
                }
                if any.is_none_or(|(s, ..)| score < s) {
                    any = Some((score, *id, i));
                }
            }
        }
        let within = |s: &Solid, a: DVec3| (s.bounds.min.dot(a)..=s.bounds.max.dot(a)).contains(&cursor.dot(a));
        let inside = brushes.iter().any(|(.., s)| within(s, r) && within(s, u));
        let far = any.filter(|_| self.tool == Tool::Extrude && !inside);
        near.or(far).map(|(_, id, i)| (id, i))
    }

    /// The face to drag in the 3D view, the grabbed point, and for a grabbed edge the normal of the visible face the pointer moves on.
    fn face_3d(&self, cam: &Camera, rect: Rect, pos: Pos2, brushes: &[(NodeId, Brush, Solid)], stamp: bool) -> Option<(NodeId, usize, DVec3, Option<DVec3>)> {
        let (origin, dir) = cam.ray(dvec(pos - rect.min), dvec(rect.size()));
        let hit = brushes.iter().filter_map(|(id, b, _)| b.ray_hit(origin, dir).map(|(t, i)| (t, *id, i))).min_by(|a, b| a.0.total_cmp(&b.0));
        let mut edges: Vec<Silhouette> = Vec::new();
        for (id, b, solid) in brushes {
            let toward = |k: usize| b.faces.get(k).and_then(|f| f.plane()).is_some_and(|p| p.distance(cam.position) > 1e-6);
            for (a, q, i, j) in solid_edges(solid) {
                let (hidden, shown) = match (toward(i), toward(j)) {
                    (true, false) => (j, i),
                    (false, true) => (i, j),
                    _ => continue,
                };
                let (Some(sa), Some(sq), Some(normal)) = (to_screen(cam, rect, a), to_screen(cam, rect, q), b.faces.get(shown).and_then(|f| f.plane())) else {
                    continue;
                };
                let t = closest_on_axis(a, q - a, origin, dir).unwrap_or(0.5).clamp(0.0, 1.0);
                edges.push(Silhouette { screen: segment_distance(pos, sa, sq), id: *id, hidden, visible: normal.normal, ends: [a, q], point: a + (q - a) * t });
            }
        }
        let nearest = |reach: f32, seam: bool| {
            edges
                .iter()
                .filter(|e| {
                    e.screen < reach && (!seam || brushes.iter().any(|(o, _, s)| *o != e.id && s.faces.iter().flatten().any(|w| share_edge(&e.ends, &w.0))))
                })
                .min_by(|a, b| a.screen.total_cmp(&b.screen))
        };
        let grab = |e: &Silhouette| (e.id, e.hidden, e.point, Some(e.visible));
        let Some((t, id, i)) = hit else {
            let reach = if self.tool == Tool::Extrude { f32::INFINITY } else { EDGE_REACH };
            return nearest(reach, false).map(grab);
        };
        // A seam with another selected brush near the pointer wins, unless a face away from it is in front.
        let seam = nearest(REACH, true).filter(|_| !stamp).filter(|e| {
            let on_edge = brushes.iter().find(|(b, ..)| *b == id).and_then(|(.., s)| s.faces.get(i)?.as_ref()).is_some_and(|w| share_edge(&e.ends, &w.0));
            on_edge || t >= (e.point - origin).dot(dir)
        });
        Some(seam.map_or((id, i, origin + dir * t, None), grab))
    }

    /// The point under the pointer a face drag measures from: on the view plane in 2D, else on the normal through `anchor` or on the `reference` plane.
    fn extrude_point(&self, index: usize, rect: Rect, pos: Pos2, normal: DVec3, anchor: DVec3, reference: Option<DVec3>) -> Option<DVec3> {
        let cam = self.panes.get(index)?.camera;
        let size = dvec(rect.size());
        if cam.is_2d() {
            return Some(cam.plane_point(dvec(pos - rect.min), size));
        }
        let (origin, dir) = cam.ray(dvec(pos - rect.min), size);
        match reference {
            Some(r) => {
                let den = dir.dot(r);
                let t = (anchor - origin).dot(r) / den;
                (den.abs() > 1e-9 && t > 0.0).then(|| origin + dir * t)
            }
            None => closest_on_axis(anchor, normal, origin, dir).map(|t| anchor + normal * t),
        }
    }

    /// Starts dragging the face under the pointer; Ctrl splits off a new brush, Ctrl+Alt stamps one and Alt slides the face.
    pub(crate) fn begin_extrude(&mut self, index: usize, rect: Rect, pos: Pos2, mods: egui::Modifiers) -> bool {
        let Some(h) = self.extrude_hit(index, rect, pos, mods.command && mods.alt) else { return false };
        let Some(start) = self.extrude_point(index, rect, pos, h.normal, h.anchor, h.reference) else { return false };
        let faces: Vec<(NodeId, Brush, FaceId)> =
            h.faces.iter().filter_map(|(id, f)| Some((*id, self.session.map.get(*id)?.kind.brush()?.clone(), *f))).collect();
        let picks = self.extrudes_picks();
        let seam =
            !picks && faces.iter().any(|(_, b, f)| b.faces.iter().find(|x| x.id == *f).and_then(|x| x.plane()).is_some_and(|p| p.normal.dot(h.normal) < 0.0));
        let mode = match (mods.command, mods.alt) {
            (true, true) => ExtrudeMode::Stamp,
            // Faces across a seam point both ways, so there is no single side to split off.
            (true, false) if !seam => ExtrudeMode::Split,
            (false, true) => ExtrudeMode::Slide,
            _ if self.prefs.get().view.extrude_along_normal => ExtrudeMode::AlongNormal,
            _ => ExtrudeMode::Resize,
        };
        let paths = match mode {
            // Corners of a bent row are all off the grid by other amounts, so the distance snaps instead.
            _ if picks => vec![(DVec3::ZERO, DVec3::X)],
            ExtrudeMode::Resize | ExtrudeMode::Split => faces.iter().flat_map(|(_, b, f)| b.corner_paths(*f, h.normal)).collect(),
            ExtrudeMode::AlongNormal | ExtrudeMode::Stamp => h.polygons.iter().flatten().map(|c| (*c, h.normal)).collect(),
            ExtrudeMode::Slide => Vec::new(),
        };
        self.session.end_coalesce();
        self.extrude_hover = None;
        self.selected.take();
        self.drag = Drag::Extrude {
            view: index,
            faces,
            normal: h.normal,
            anchor: h.anchor,
            reference: h.reference,
            start,
            paths,
            mode,
            created: Vec::new(),
            offset: DVec3::ZERO,
        };
        true
    }

    pub(crate) fn update_extrude(&mut self, index: usize, rect: Rect, pos: Pos2) {
        let Drag::Extrude { faces, normal, anchor, reference, start, paths, mode, created, offset, .. } = &self.drag else { return };
        let (normal, start, mode, offset) = (*normal, *start, *mode, *offset);
        let Some(p) = self.extrude_point(index, rect, pos, normal, *anchor, *reference) else { return };
        let snap = self.prefs.get().view.snap_grid;
        let g = self.session.grid;
        let raw = p - start;
        let moved = if mode == ExtrudeMode::Slide {
            // In a 2D view a slide moves freely in the view plane.
            let free = self.panes.get(index).is_some_and(|pane| pane.camera.is_2d());
            let v = if free { raw } else { normal * raw.dot(normal) };
            if snap { mapcraft_geom::snap(v, g) } else { v }
        } else {
            let d = raw.dot(normal);
            normal * if snap { snap_travel(paths, d, g) } else { d }
        };
        if (moved - offset).length() < 1e-9 {
            return;
        }
        let push = if self.extrudes_picks() && mode != ExtrudeMode::Slide { Push::Distance(moved.dot(normal)) } else { Push::Offset(moved) };
        match self.session.extrude(faces, push, mode, created, Some("drag-extrude")) {
            Ok(made) => {
                if let Drag::Extrude { created, offset, .. } = &mut self.drag {
                    (*created, *offset) = (made, moved);
                }
                self.mark_changed();
            }
            Err(e) => self.status = format!("Cannot extrude there: {e}"),
        }
    }

    /// Ends a face drag as one undo step, or none if it changed nothing; splits and stamps select what they made, inward splits add it.
    pub(crate) fn end_extrude(&mut self, drag: Drag) {
        let Drag::Extrude { faces, normal, mode, created, offset, .. } = drag else { return };
        if created.is_empty() && (offset.length() < 1e-9 || matches!(mode, ExtrudeMode::Split | ExtrudeMode::Stamp)) {
            self.cancel_extrude();
            return;
        }
        self.session.end_coalesce();
        if !created.is_empty() {
            let picks = self.extrudes_picks();
            if picks {
                self.set_tool(Tool::Select);
            }
            if mode == ExtrudeMode::Split && offset.dot(normal) < 0.0 {
                self.session.selection.extend(faces.iter().filter(|_| picks).map(|f| f.0).chain(created));
            } else {
                self.session.selection = created.into_iter().collect();
            }
            self.mark_changed();
        }
    }

    /// Puts back what the face drag changed and removes the brushes it made.
    pub(crate) fn cancel_extrude(&mut self) {
        self.drag = Drag::None;
        if self.session.cancel_coalesce("drag-extrude") {
            self.mark_changed();
        }
    }

    /// The rotation rings drawn around the selection in the 3D view: axis and screen polyline.
    fn rotate_rings(&self, index: usize, rect: Rect) -> Vec<(DVec3, Vec<Pos2>, Color32)> {
        let (Some(cam), Some(c)) = (self.panes.get(index).map(|p| p.camera), self.pivot()) else { return Vec::new() };
        if cam.is_2d() || self.tool != Tool::Rotate {
            return Vec::new();
        }
        let axes = self.gizmo_axes();
        let radius = cam.position.distance(c) * 0.12;
        AXES.iter()
            .map(|(axis, color)| {
                let axis = axes * *axis;
                let b1 = axis.any_orthonormal_vector();
                let b2 = axis.cross(b1);
                let pts = (0..=48)
                    .filter_map(|k| {
                        let a = std::f64::consts::TAU * f64::from(k) / 48.0;
                        to_screen(&cam, rect, c + (b1 * a.cos() + b2 * a.sin()) * radius)
                    })
                    .collect();
                (axis, pts, *color)
            })
            .collect()
    }

    /// Starts turning the selection: about a picked ring in the 3D view, or about the view's
    /// depth axis through the pivot in a 2D view.
    pub(crate) fn begin_rotate(&mut self, index: usize, rect: Rect, pos: Pos2) {
        let (Some(cam), Some(center)) = (self.panes.get(index).map(|p| p.camera), self.pivot()) else { return };
        let size = dvec(rect.size());
        let axis = if cam.is_2d() {
            let (r, u, _) = cam.view.axes();
            r.cross(u)
        } else {
            let near = |pts: &Vec<Pos2>| (1..pts.len()).map(|k| segment_distance(pos, pts[k - 1], pts[k])).fold(f32::INFINITY, f32::min);
            let Some((axis, ..)) =
                self.rotate_rings(index, rect).into_iter().filter(|(_, pts, _)| near(pts) < REACH).min_by(|a, b| near(&a.1).total_cmp(&near(&b.1)))
            else {
                return;
            };
            axis
        };
        let Some(angle) = self.rotate_angle(&cam, size, pos - rect.min, axis, center) else { return };
        self.drag = Drag::Rotate { view: index, axis, center, start: angle, last: angle, turned: 0.0, applied: 0.0 };
    }

    fn rotate_angle(&self, cam: &Camera, size: mapcraft_geom::DVec2, at: Vec2, axis: DVec3, center: DVec3) -> Option<f64> {
        let p = if cam.is_2d() {
            cam.plane_point(dvec(at), size)
        } else {
            let (origin, dir) = cam.ray(dvec(at), size);
            let den = dir.dot(axis);
            if den.abs() < 1e-9 {
                return None;
            }
            origin + dir * ((center - origin).dot(axis) / den)
        };
        Some(angle_about(axis, center, p))
    }

    pub(crate) fn update_rotate(&mut self, index: usize, rect: Rect, pos: Pos2) {
        let Drag::Rotate { view, axis, center, start, last, turned, applied } = self.drag.clone() else { return };
        let Some(cam) = self.panes.get(index).map(|p| p.camera) else { return };
        let Some(angle) = self.rotate_angle(&cam, dvec(rect.size()), pos - rect.min, axis, center) else { return };
        let turned = turned + wrap(angle - last);
        let degrees = stepped(turned.to_degrees(), self.prefs.get().view.rotate_step);
        let mut applied_now = applied;
        if (degrees - applied).abs() > 1e-9 {
            let m = DMat4::from_translation(center)
                * DMat4::from_quat(DQuat::from_axis_angle(axis, (degrees - applied).to_radians()))
                * DMat4::from_translation(-center);
            match self.session.transform_selection(&m, "Rotate", Some("drag-rotate")) {
                Ok(()) => applied_now = degrees,
                Err(e) => self.status = e.to_string(),
            }
            self.mark_changed();
        }
        self.drag = Drag::Rotate { view, axis, center, start, last: angle, turned, applied: applied_now };
    }

    /// 3D scale handles on both sides of each axis: axis, low side, screen start and end, color.
    fn scale_handles(&self, index: usize, rect: Rect) -> Vec<(usize, bool, Pos2, Pos2, Color32)> {
        let (Some(cam), Some((axes, b))) = (self.panes.get(index).map(|p| p.camera), self.gizmo_box()) else { return Vec::new() };
        if cam.is_2d() || self.tool != Tool::Scale {
            return Vec::new();
        }
        let c = axes * b.center();
        let len = cam.position.distance(c) * 0.12;
        let Some(start) = to_screen(&cam, rect, c) else { return Vec::new() };
        let mut out = Vec::new();
        for (i, (axis, color)) in AXES.iter().enumerate() {
            for low in [false, true] {
                let (dir, color) = if low { (-*axis, color.gamma_multiply(0.6)) } else { (*axis, *color) };
                if let Some(end) = to_screen(&cam, rect, c + axes * dir * len) {
                    out.push((i, low, start, end, color));
                }
            }
        }
        out
    }

    pub(crate) fn begin_scale(&mut self, index: usize, rect: Rect, pos: Pos2) -> bool {
        let handle = self
            .scale_handles(index, rect)
            .into_iter()
            .filter(|(_, _, a, b, _)| segment_distance(pos, *a, *b) < REACH)
            .min_by(|x, y| x.3.distance(pos).total_cmp(&y.3.distance(pos)));
        let (Some((axis, low, ..)), Some((axes, b)), Some(cam)) = (handle, self.gizmo_box(), self.panes.get(index).map(|p| p.camera)) else {
            return false;
        };
        let (origin, dir) = cam.ray(dvec(pos - rect.min), dvec(rect.size()));
        let Some(start) = closest_on_axis(axes * b.center(), axes.col(axis), origin, dir) else { return false };
        self.drag = Drag::Scale { view: index, axis, low, axes, bounds: b, start, applied: b, models: self.selected_models() };
        true
    }

    pub(crate) fn update_scale(&mut self, index: usize, rect: Rect, pos: Pos2) {
        let Drag::Scale { view, axis, low, axes, bounds, start, applied, models } = self.drag.clone() else { return };
        let Some(cam) = self.panes.get(index).map(|p| p.camera) else { return };
        let (origin, dir) = cam.ray(dvec(pos - rect.min), dvec(rect.size()));
        let Some(t) = closest_on_axis(axes * bounds.center(), axes.col(axis), origin, dir) else { return };
        let g = self.session.grid;
        let mut edge = if low { bounds.min[axis] } else { bounds.max[axis] } + (t - start);
        if self.prefs.get().view.snap_grid {
            // Along its own axes the selection's size lands on the grid, as its sides lie on none.
            let from = match (axes.abs_diff_eq(DMat3::IDENTITY, 1e-9), low) {
                (true, _) => 0.0,
                (false, true) => bounds.max[axis],
                (false, false) => bounds.min[axis],
            };
            edge = from + ((edge - from) / g).round() * g;
        }
        let mut target: Aabb = bounds;
        if low {
            target.min[axis] = edge.min(bounds.max[axis] - g.max(1.0));
        } else {
            target.max[axis] = edge.max(bounds.min[axis] + g.max(1.0));
        }
        if target != applied {
            self.stretch_selection(axes, &bounds, &applied, &target, &models, "Scale", "drag-scale");
            self.drag = Drag::Scale { view, axis, low, axes, bounds, start, applied: target, models };
            self.mark_changed();
        }
    }

    /// Selected point entities that show a model, with their current scale.
    pub(crate) fn selected_models(&self) -> Vec<(NodeId, f64)> {
        let map = &self.session.map;
        self.session
            .selection
            .iter()
            .flat_map(|id| map.subtree(*id))
            .filter_map(|id| {
                let n = map.get(id)?;
                let e = n.kind.entity().filter(|e| n.children.is_empty() && self.project.model(e).is_some())?;
                Some((id, mapcraft_engine::model_scale(e)))
            })
            .collect()
    }

    /// Moves the selection from box `applied` to `target`, both in the space of `axes`, and scales `models` by the whole stretch from `bounds`.
    pub(crate) fn stretch_selection(
        &mut self,
        axes: DMat3,
        bounds: &Aabb,
        applied: &Aabb,
        target: &Aabb,
        models: &[(NodeId, f64)],
        label: &str,
        coalesce: &str,
    ) {
        let snap = self.prefs.get().view.snap_grid;
        let factor = uniform_stretch(bounds, target);
        let scales: Vec<(NodeId, f64)> = models.iter().map(|(id, base)| (*id, mapcraft_engine::dragged_model_scale(*base, factor, snap))).collect();
        let m = DMat4::from_mat3(axes) * box_transform(applied, target) * DMat4::from_mat3(axes.transpose());
        if let Err(e) = self.session.scale_selection(&m, &scales, label, Some(coalesce)) {
            self.status = e.to_string();
        }
    }

    /// The Rotate tool's turn step: how far the drag turns at a time, 0 to follow the pointer freely.
    pub(crate) fn rotate_options(&mut self, ui: &mut egui::Ui) {
        ui.separator();
        let steps = [
            (0.0, "Free", "The drag follows the pointer, as it always has"),
            (1.0, "1°", "Turn one degree at a time"),
            (5.0, "5°", "Turn five degrees at a time"),
            (15.0, "15°", "Turn fifteen degrees at a time, as MapCraft always did"),
            (45.0, "45°", "Turn forty five degrees at a time"),
            (90.0, "90°", "Turn a quarter turn at a time"),
        ];
        let asked = self.prefs.get().view.rotate_step;
        let mut step = asked;
        Self::segmented(ui, &mut step, &steps);
        let r = crate::inspect::number(ui, egui::DragValue::new(&mut step).range(0.0..=180.0).speed(0.5).prefix("step ").suffix("°"));
        r.on_hover_text("How far a drag turns at a time; 0 follows the pointer. Type any step you want here.");
        if step != asked {
            self.prefs.update(|p| p.view.rotate_step = step);
            self.status =
                if step > 0.0 { format!("Rotation steps by {} degrees", (step * 10.0).round() / 10.0) } else { "Rotation follows the pointer".into() };
        }
    }

    /// The Scale tool's amounts: a factor per axis, each showing the size it would make, and Apply.
    pub(crate) fn scale_options(&mut self, ui: &mut egui::Ui) {
        ui.separator();
        let size = self.gizmo_box().map(|(_, b)| b.size());
        let mut apply = false;
        for (i, axis) in ['x', 'y', 'z'].into_iter().enumerate() {
            let mut factor = self.scale_factors[i];
            let label = format!("{axis} ");
            let r = crate::inspect::number(ui, egui::DragValue::new(&mut factor).speed(0.02).range(0.001..=1024.0).prefix(label.as_str()).suffix("×"));
            if r.changed() {
                self.scale_factors[i] = factor;
            }
            if let Some(s) = size {
                let tip = format!("{:.0} units becomes {:.0}; the pivot stays put", s[i], s[i] * factor);
                ui.label(egui::RichText::new(format!("→ {:.0}", s[i] * factor)).small()).on_hover_text(tip);
            }
            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                apply = true;
            }
        }
        let can = size.is_some() && !self.scale_factors.abs_diff_eq(DVec3::ONE, 1e-9);
        let r = ui.add_enabled_ui(can, |ui| crate::chrome::icon_button(ui, "checkmark_in_square", "Apply scale", 24.0, false)).inner;
        if r.on_hover_text("Scale the selection by these factors about the pivot, in one undo step").clicked() {
            apply = true;
        }
        if size.is_none() {
            ui.label(egui::RichText::new("pick something first").weak().small());
        }
        if apply {
            self.apply_scale_factors();
        }
    }

    /// Scales the selection by the Scale tool's factors about the pivot, in one undo step, and puts the fields back to 1.
    pub(crate) fn apply_scale_factors(&mut self) {
        let (Some((axes, b)), Some(pivot)) = (self.gizmo_box(), self.pivot()) else { return };
        let f = self.scale_factors;
        if !f.to_array().iter().all(|v| v.is_finite() && *v > 0.0) {
            self.status = "Scale factors must be numbers above zero".into();
            return;
        }
        if f.abs_diff_eq(DVec3::ONE, 1e-9) {
            return;
        }
        let m = crate::grab::about(pivot, axes * DMat3::from_diagonal(f) * axes.transpose());
        let (size, min) = (b.size(), self.session.grid.max(1.0));
        if (0..3).any(|i| size[i] > 1e-9 && size[i] * f[i] < min - 1e-9) {
            self.status = format!("That would make the selection thinner than {min} units");
            return;
        }
        // Models only take one scale, so they change only when all three factors match.
        let uniform = (f.x - f.y).abs() < 1e-9 && (f.y - f.z).abs() < 1e-9;
        let scales: Vec<(NodeId, f64)> = self.selected_models().into_iter().map(|(id, base)| (id, if uniform { base * f.x } else { base })).collect();
        match self.session.scale_selection(&m, &scales, "Scale", None) {
            Ok(()) => {
                self.mark_changed();
                self.scale_factors = DVec3::ONE;
                let s = size * f;
                self.status = format!("Scaled to {:.0} x {:.0} x {:.0}", s.x, s.y, s.z);
            }
            Err(e) => self.status = e.to_string(),
        }
    }

    /// Rotation rings or a 2D pivot mark, and scale handles, for the active tool.
    pub(crate) fn draw_transform_gizmos(&self, ui: &egui::Ui, index: usize, rect: Rect) {
        let painter = ui.painter_at(rect);
        for (_, pts, color) in self.rotate_rings(index, rect) {
            painter.add(egui::Shape::line(pts, Stroke::new(2.5, color)));
        }
        if self.tool == Tool::Rotate
            && let (Some(cam), Some(pivot)) = (self.panes.get(index).map(|p| p.camera).filter(|c| c.is_2d()), self.pivot())
            && let Some(c) = to_screen(&cam, rect, pivot)
        {
            painter.circle_stroke(c, 48.0, Stroke::new(1.5, crate::chrome::ACCENT.gamma_multiply(0.8)));
            painter.line_segment([c - Vec2::new(5.0, 0.0), c + Vec2::new(5.0, 0.0)], Stroke::new(1.5, crate::chrome::ACCENT));
            painter.line_segment([c - Vec2::new(0.0, 5.0), c + Vec2::new(0.0, 5.0)], Stroke::new(1.5, crate::chrome::ACCENT));
        }
        for (_, _, a, b, color) in self.scale_handles(index, rect) {
            painter.line_segment([a, b], Stroke::new(3.0, color));
            painter.rect_filled(Rect::from_center_size(b, Vec2::splat(9.0)), 1.0, color);
        }
        self.draw_rotate_sweep(&painter, index, rect);
    }

    /// The slice a rotate drag has swept, from where it began to where the selection is now, and the angle turned.
    fn draw_rotate_sweep(&self, painter: &egui::Painter, index: usize, rect: Rect) {
        let Drag::Rotate { view, axis, center, start, turned, applied, .. } = self.drag else { return };
        let Some(cam) = self.panes.get(index).map(|p| p.camera).filter(|_| view == index) else { return };
        let Some(c) = to_screen(&cam, rect, center) else { return };
        let (radius, color) = if cam.is_2d() {
            (48.0 / cam.zoom.max(1e-9), crate::chrome::ACCENT)
        } else {
            let axes = self.gizmo_axes();
            let color = AXES.iter().find(|(a, _)| (axes * *a).abs_diff_eq(axis, 1e-6)).map_or(crate::chrome::ACCENT, |(_, color)| *color);
            (cam.position.distance(center) * 0.12, color)
        };
        let pts: Vec<Pos2> =
            arc_points(axis, center, radius, start, start + applied.to_radians()).into_iter().filter_map(|p| to_screen(&cam, rect, p)).collect();
        let (Some(first), Some(last)) = (pts.first().copied(), pts.last().copied()) else { return };
        let mut fan = egui::Mesh::default();
        let fill = color.gamma_multiply(0.3);
        fan.colored_vertex(c, fill);
        for p in &pts {
            fan.colored_vertex(*p, fill);
        }
        for k in 1..pts.len() as u32 {
            fan.add_triangle(0, k, k + 1);
        }
        painter.add(egui::Shape::mesh(fan));
        painter.add(egui::Shape::line(pts, Stroke::new(2.5, color)));
        painter.line_segment([c, first], Stroke::new(1.5, Color32::from_white_alpha(160)));
        painter.line_segment([c, last], Stroke::new(2.0, color));
        let out = (last - c).normalized();
        let out = if out.is_finite() { out } else { Vec2::X };
        // The pointer sits at `last`, so the text starts past it and runs away from the center.
        let align = if out.x < 0.0 { egui::Align2::RIGHT_CENTER } else { egui::Align2::LEFT_CENTER };
        crate::measure::label(painter, last + out * 28.0, align, turn_label(applied, turned.to_degrees()));
    }

    /// Where the selection was when the rotate drag began: its brush edges and point entity boxes turned back.
    pub(crate) fn rotate_ghost(&self, out: &mut Vec<LineVertex>, color: [f32; 4]) {
        let Drag::Rotate { axis, center, applied, .. } = self.drag else { return };
        if applied.abs() < 1e-9 {
            return;
        }
        out.extend(self.selection_edges().into_iter().map(|p| LineVertex::new(turn_about(axis, center, -applied, p), color)));
    }

    /// Where the open Array window would put its copies.
    pub(crate) fn array_ghost(&self, out: &mut Vec<LineVertex>, color: [f32; 4]) {
        const MOST: usize = 100_000;
        let Some((copies, step)) = self.dialogs.array.steps() else { return };
        let mut edges = self.selection_edges();
        if edges.len().saturating_mul(copies) > MOST
            && let Some(b) = self.selection_bounds()
        {
            let mut lines = Vec::new();
            box_lines(&mut lines, b.min, b.max, color);
            edges = lines.iter().map(|v| DVec3::from(v.pos.map(f64::from))).collect();
        }
        let mut m = DMat4::IDENTITY;
        for _ in 0..copies {
            m = step * m;
            out.extend(edges.iter().map(|p| LineVertex::new(m.transform_point3(*p), color)));
        }
    }

    /// The selection's brush edges and point entity boxes, as pairs of points.
    fn selection_edges(&self) -> Vec<DVec3> {
        let map = &self.session.map;
        let mut out = Vec::new();
        for id in self.session.selection.iter().flat_map(|id| map.subtree(*id)).take(256) {
            match map.get(id).map(|n| &n.kind) {
                Some(mapcraft_map::NodeKind::Brush(brush)) => {
                    let Ok(solid) = brush.solid() else { continue };
                    for w in solid.faces.iter().flatten() {
                        out.extend(w.0.iter().zip(w.0.iter().cycle().skip(1)).flat_map(|(a, b)| [*a, *b]));
                    }
                }
                Some(mapcraft_map::NodeKind::Entity(_)) => {
                    if let Some(b) = self.leaf_bounds(id) {
                        let mut lines = Vec::new();
                        box_lines(&mut lines, b.min, b.max, [0.0; 4]);
                        out.extend(lines.iter().map(|v| DVec3::from(v.pos.map(f64::from))));
                    }
                }
                _ => {}
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arc_runs_from_start_to_current_angle() {
        let (axis, center) = (DVec3::Z, DVec3::new(10.0, 20.0, 5.0));
        let from = angle_about(axis, center, center + DVec3::X);
        let pts = arc_points(axis, center, 4.0, from, from + 135f64.to_radians());
        let (first, last) = (pts[0], pts[pts.len() - 1]);
        assert!((angle_about(axis, center, first) - from).abs() < 1e-9);
        assert!((wrap(angle_about(axis, center, last) - from) - 135f64.to_radians()).abs() < 1e-9);
        assert!(pts.iter().all(|p| ((p.distance(center)) - 4.0).abs() < 1e-9 && (p.z - center.z).abs() < 1e-9));
        // From +X toward +Y is a positive turn about Z.
        let quarter = arc_points(axis, center, 1.0, from, from + 90f64.to_radians());
        assert!(quarter[quarter.len() - 1].abs_diff_eq(center + DVec3::Y, 1e-9));
    }

    #[test]
    fn a_turn_step_snaps_and_zero_leaves_it_free() {
        assert_eq!(stepped(47.3, 15.0), 45.0);
        assert_eq!(stepped(-47.3, 15.0), -45.0);
        assert_eq!(stepped(8.0, 5.0), 10.0, "halfway goes away from zero");
        assert_eq!(stepped(2.4, 1.0), 2.0);
        assert_eq!(stepped(37.7, 0.0), 37.7, "no step means the pointer's own angle");
    }

    #[test]
    fn turning_back_returns_to_the_start_pose() {
        let (axis, center, p) = (DVec3::Z, DVec3::new(0.0, 24.0, 32.0), DVec3::new(16.0, 32.0, 0.0));
        assert!(turn_about(axis, center, 90.0, center + DVec3::X).abs_diff_eq(center + DVec3::Y, 1e-9));
        assert!(turn_about(axis, center, -60.0, turn_about(axis, center, 60.0, p)).abs_diff_eq(p, 1e-9));
    }

    #[test]
    fn arc_stops_at_one_turn() {
        let pts = arc_points(DVec3::X, DVec3::ZERO, 1.0, 0.0, -20.0);
        assert!(pts[0].abs_diff_eq(pts[pts.len() - 1], 1e-9));
        assert_eq!(arc_points(DVec3::Y, DVec3::ZERO, 1.0, 1.0, 1.0).len(), 2);
    }

    #[test]
    fn turn_label_is_signed_and_shows_the_unsnapped_angle() {
        assert_eq!(turn_label(-45.0, -45.0), "-45.0\u{b0}");
        assert_eq!(turn_label(45.0, 47.3), "+45.0\u{b0} (+47.3\u{b0})");
    }
}
