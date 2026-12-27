use std::collections::{BTreeMap, BTreeSet};

use egui::{Color32, Pos2, Rect, Sense, Stroke, Vec2};
use mapcraft_engine::{FacePick, FaceTransfer};
use mapcraft_geom::{Aabb, DMat3, DMat4, DQuat, DVec2, DVec3, snap};
use mapcraft_map::{FaceId, Group, Mirror, NodeId, NodeKind};
use mapcraft_render::{LineVertex, SELECTED_EDGE, box_lines};

use crate::app::MapCraftApp;
use crate::vertex::HandleKind;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tool {
    #[default]
    Select,
    /// Select, with move arrows in the 3D view.
    Move,
    /// Drag brush faces along their normal.
    Extrude,
    Rotate,
    /// Stretch the selection with handles.
    Scale,
    Block,
    Entity,
    Clip,
    /// Pick and texture individual faces.
    Face,
    /// Raise, lower and smooth displacements.
    Sculpt,
    /// Drag brush corners.
    Vertex,
    /// Click to add path points, drag to pull their handles.
    Path,
    /// Click corners, edges or faces to read the distance and angle between them.
    Measure,
}

#[derive(Clone, Debug, Default)]
pub enum Drag {
    #[default]
    None,
    Marquee {
        view: usize,
        start: Pos2,
    },
    UvMarquee {
        view: crate::uv::UvView,
        start: Pos2,
    },
    /// `anchor` is the selection's corner nearest the grab point; it is what snaps. With `clone` the next step makes a copy to move.
    Move {
        view: usize,
        start: DVec3,
        anchor: DVec3,
        applied: DVec3,
        clone: bool,
    },
    /// Moving the selection in the 3D view from `start`, the point grabbed, across its level or up and down when `vertical`.
    Move3d {
        view: usize,
        start: DVec3,
        anchor: DVec3,
        applied: DVec3,
        /// How far up it has been dragged, which a corner that catches it at another height leaves alone.
        level: f64,
        clone: bool,
        vertical: bool,
    },
    Resize {
        view: usize,
        handle: (i8, i8),
        bounds: Aabb,
        applied: Aabb,
        models: Vec<(NodeId, f64)>,
    },
    Block {
        view: usize,
        start: DVec3,
        end: DVec3,
    },
    /// Drawing the clip line; its ends are `clip_points`.
    Clip {
        view: usize,
    },
    /// Moving one of `clip_points`.
    ClipPoint {
        view: usize,
        point: usize,
    },
    /// A sculpt stroke; flatten levels toward `level`, where it began, paint spaces dabs from `from`, unset off every displacement, keeping Ctrl's `invert` from the press.
    Sculpt {
        view: usize,
        level: DVec3,
        last: std::time::Instant,
        from: Option<DVec3>,
        refused: bool,
        invert: bool,
    },
    /// Dragging the Vertex tool's selection; `originals` are each brush's corners as they began.
    Vertex {
        view: usize,
        originals: Vec<(NodeId, Vec<DVec3>)>,
        start: DVec3,
        anchor: DVec3,
        applied: DVec3,
    },
    /// Dragging the Vertex tool's selection in the 3D view across the grabbed handle's level
    /// plane, or up and down with Shift.
    Vertex3d {
        view: usize,
        originals: Vec<(NodeId, Vec<DVec3>)>,
        anchor: DVec3,
        applied: DVec3,
        /// How far up it has been dragged, which a corner that catches it at another height leaves alone.
        level: f64,
    },
    /// A box selecting Vertex tool handles; Shift adds to the selection and Ctrl takes away.
    ComponentBox {
        view: usize,
        start: Pos2,
        add: bool,
        remove: bool,
    },
    /// Dragging faces of `faces` (the brushes as they were) from the pointer's `start`; `paths` snap their corners, `created` is what a split or stamp added.
    Extrude {
        view: usize,
        faces: Vec<(NodeId, mapcraft_map::Brush, FaceId)>,
        normal: DVec3,
        anchor: DVec3,
        reference: Option<DVec3>,
        start: DVec3,
        paths: Vec<(DVec3, DVec3)>,
        mode: mapcraft_engine::ExtrudeMode,
        created: Vec<NodeId>,
        offset: DVec3,
    },
    /// Turning the selection about `axis` through `center` from pointer angle `start`; `turned` is
    /// the unwrapped angle in radians and `applied` the degrees already applied.
    Rotate {
        view: usize,
        axis: DVec3,
        center: DVec3,
        start: f64,
        last: f64,
        turned: f64,
        applied: f64,
    },
    /// Stretching the selection along one axis in the 3D view, from its low side when `low` is set.
    Scale {
        view: usize,
        axis: usize,
        low: bool,
        /// The axes `bounds` and `applied` run along.
        axes: DMat3,
        bounds: Aabb,
        start: f64,
        applied: Aabb,
        /// Model entities the drag rescales, with their scale when it began.
        models: Vec<(NodeId, f64)>,
    },
    /// Drawing a block on a surface in the 3D view: the base lies on the plane where `axis` is
    /// `offset`, and the block rises `height` toward `sign` along that axis.
    Block3d {
        view: usize,
        axis: usize,
        sign: f64,
        offset: f64,
        start: DVec3,
        end: DVec3,
        height: f64,
    },
    /// Dragging a path point or handle.
    Path {
        view: usize,
        grab: Box<crate::curves::PathDrag>,
    },
    /// Dragging a brush entity's origin handle in a 2D view.
    Origin {
        view: usize,
        entity: NodeId,
    },
    /// Moving the selection along one gizmo arrow in the 3D view.
    Axis {
        view: usize,
        axis: DVec3,
        center: DVec3,
        start: f64,
        /// The selection's low edge along the axis, which snaps to the grid.
        base: f64,
        applied: f64,
        clone: bool,
    },
    /// An Alt drag in the Face tool carrying `mode` onto each face it reaches from `last`, the face reached before; `done` lights up.
    Transfer {
        view: usize,
        mode: FaceTransfer,
        last: FacePick,
        done: BTreeSet<FacePick>,
    },
}

pub(crate) const AXES: [(DVec3, Color32); 3] =
    [(DVec3::X, Color32::from_rgb(230, 60, 60)), (DVec3::Y, Color32::from_rgb(70, 200, 70)), (DVec3::Z, Color32::from_rgb(70, 120, 240))];

pub(crate) fn segment_distance(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let ab = b - a;
    let t = if ab.length_sq() > 0.0 { ((p - a).dot(ab) / ab.length_sq()).clamp(0.0, 1.0) } else { 0.0 };
    p.distance(a + ab * t)
}

/// Parameter along the line `center + axis * t` closest to the ray.
pub(crate) fn closest_on_axis(center: DVec3, axis: DVec3, origin: DVec3, dir: DVec3) -> Option<f64> {
    let w = center - origin;
    let (a, b, c, d, e) = (axis.dot(axis), axis.dot(dir), dir.dot(dir), axis.dot(w), dir.dot(w));
    let denom = a * c - b * b;
    (denom.abs() > 1e-9).then_some((b * e - c * d) / denom)
}

pub(crate) const PREVIEW: [f32; 4] = [1.0, 1.0, 0.2, 1.0];
/// Units a brush's bounds grow by before a pick tests them, so rounding never hides a face a ray grazes.
const BOX_SLACK: f64 = 0.01;
const LEAK: [f32; 4] = [1.0, 0.1, 0.1, 1.0];

/// How close on screen, in points, a corner must be to catch a dragged point.
pub(crate) const SNAP_REACH: f64 = 8.0;

pub(crate) fn dvec(v: Vec2) -> DVec2 {
    DVec2::new(f64::from(v.x), f64::from(v.y))
}

/// The longer side of a newly placed decal is at most this many units, however large its picture.
const NEW_DECAL: f64 = 128.0;
/// Point entities can be clicked anywhere in a square this many pixels across, however far out the view is.
const POINT_PICK: f64 = 14.0;

impl MapCraftApp {
    fn point_box(&self, e: &mapcraft_map::Entity) -> Aabb {
        let (min, max) = mapcraft_render::entity_bounds(&self.project, e);
        Aabb::new(min, max)
    }

    /// Bounds of a brush or point entity.
    pub(crate) fn leaf_bounds(&self, id: NodeId) -> Option<Aabb> {
        let n = self.view_map().get(id)?;
        match &n.kind {
            NodeKind::Brush(b) => b.bounds().ok(),
            NodeKind::Entity(e) if n.children.is_empty() => Some(self.point_box(e)),
            NodeKind::Path(p) => p.bounds(),
            _ => None,
        }
    }

    /// Bounds of what the views show, for passing by what a ray misses.
    pub(crate) fn boxes(&self) -> &std::collections::BTreeMap<NodeId, Aabb> {
        self.boxes.get_or_init(|| self.view_map().nodes().filter_map(|(id, _)| Some((id, self.leaf_bounds(id)?))).collect())
    }

    /// Nearest visible, unlocked brush face on the ray, brushes `skip` names left out: its brush, face index and distance.
    pub(crate) fn face_on_ray(&self, origin: DVec3, dir: DVec3, skip: &dyn Fn(NodeId) -> bool) -> Option<(NodeId, usize, f64)> {
        let (map, boxes) = (self.view_map(), self.boxes());
        map.nodes()
            .filter(|(id, n)| n.kind.brush().is_some() && boxes.get(id).is_none_or(|b| b.expanded(BOX_SLACK).ray_hit(origin, dir).is_some()))
            .filter(|(id, n)| !n.locked && map.is_visible(*id) && mapcraft_map::boolean::source_op(map, *id).is_none() && !skip(*id))
            .filter_map(|(id, n)| n.kind.brush()?.ray_hit(origin, dir).map(|(t, i)| (id, i, t)))
            .min_by(|a, b| a.2.total_cmp(&b.2))
    }

    pub(crate) fn node_bounds(&self, id: NodeId) -> Option<Aabb> {
        self.view_map().subtree(id).into_iter().filter_map(|n| self.leaf_bounds(n)).reduce(|a, b| a.union(&b))
    }

    pub(crate) fn selection_bounds(&self) -> Option<Aabb> {
        if let Some(mesh) = &self.session.mesh
            && let Some(b) = self.mesh_bounds(mesh.prop, &mesh.name)
        {
            return Some(b);
        }
        self.selected(|s| &mut s.bounds, || self.session.selection.iter().filter_map(|id| self.node_bounds(*id)).reduce(|a, b| a.union(&b)))
    }

    /// The value `slot` holds for the selection as it is now, measured when it holds none.
    pub(crate) fn selected<T: Clone>(&self, slot: fn(&mut crate::app::Selected) -> &mut Option<T>, measure: impl FnOnce() -> T) -> T {
        let mut s = self.selected.take();
        if s.of != self.session.selection {
            s = crate::app::Selected { of: self.session.selection.clone(), ..Default::default() };
        }
        let known = slot(&mut s).clone();
        self.selected.set(s);
        known.unwrap_or_else(|| {
            let value = measure();
            let mut s = self.selected.take();
            *slot(&mut s) = Some(value.clone());
            self.selected.set(s);
            value
        })
    }

    /// [`mapcraft_engine::Session::selected_brushes`], listed once for the selection.
    pub(crate) fn selected_brushes(&self) -> std::rc::Rc<Vec<NodeId>> {
        self.selected(|s| &mut s.brushes, || std::rc::Rc::new(self.session.selected_brushes()))
    }

    /// [`mapcraft_engine::Session::selected_brush_entities`], listed once for the selection.
    pub(crate) fn selected_brush_entities(&self) -> std::rc::Rc<Vec<NodeId>> {
        self.selected(|s| &mut s.brush_entities, || std::rc::Rc::new(self.session.selected_brush_entities()))
    }

    /// Visible brushes and point entities on the ray, nearest first, as the nodes of the real map
    /// they belong to; locked ones count only as a `surface` to place on or aim at. `grow` gives the
    /// half size a point entity is picked at, at a distance, so small ones stay easy to click zoomed out.
    pub(crate) fn pick_all(&self, origin: DVec3, dir: DVec3, surface: bool, grow: &dyn Fn(f64) -> f64) -> Vec<(NodeId, f64)> {
        let map = self.view_map();
        let reach = if surface { map.visible_nodes() } else { map.editable_nodes() };
        let boxes = self.boxes();
        let mut hits: Vec<(NodeId, f64)> = Vec::new();
        for (id, n) in map.nodes() {
            if !reach.contains(&id) {
                continue;
            }
            let t = match &n.kind {
                NodeKind::Brush(_) if boxes.get(&id).is_some_and(|b| b.expanded(BOX_SLACK).ray_hit(origin, dir).is_none()) => None,
                // A boolean group's Add brushes are reached through the pieces of its result.
                NodeKind::Brush(_) if mapcraft_map::boolean::source_op(map, id) == Some(mapcraft_map::Operation::Add) => None,
                NodeKind::Brush(b) => b.ray_hit(origin, dir).map(|(t, _)| t),
                NodeKind::Entity(e) if n.children.is_empty() => {
                    let b = boxes.get(&id).copied().unwrap_or_else(|| self.point_box(e));
                    let half = (b.max - b.min) / 2.0;
                    let pad = DVec3::splat(grow(b.center().distance(origin)));
                    Aabb::new(b.center() - half.max(pad), b.center() + half.max(pad)).ray_hit(origin, dir)
                }
                _ => None,
            };
            if let Some(t) = t {
                hits.push((self.owner(id), t));
            }
        }
        hits.sort_by(|a, b| a.1.total_cmp(&b.1));
        let mut seen = BTreeSet::new();
        hits.retain(|(id, _)| seen.insert(*id));
        hits
    }

    /// Nearest visible brush or point entity on the ray, with the hit distance.
    pub(crate) fn pick(&self, origin: DVec3, dir: DVec3, surface: bool) -> Option<(NodeId, f64)> {
        self.pick_all(origin, dir, surface, &|_| 0.0).into_iter().next()
    }

    /// What a click in view `index` hits, best first. Depth means little in a 2D view, where a wall in front
    /// covers everything behind it, so there the smallest outline under the pointer comes first.
    fn view_hits(&self, index: usize, rect: Rect, origin: DVec3, dir: DVec3) -> Vec<(NodeId, f64)> {
        let mut hits = self.pick_all(origin, dir, false, &self.point_grow(index, rect));
        if let Some(cam) = self.panes.get(index).map(|p| p.camera).filter(|c| c.is_2d()) {
            let (u, v, _) = cam.view.axes();
            let area = |id: &NodeId| {
                self.node_bounds(*id).map_or(f64::INFINITY, |b| {
                    let d = b.max - b.min;
                    (d.dot(u).abs() * d.dot(v).abs()).max(1.0)
                })
            };
            hits.sort_by(|a, b| area(&a.0).total_cmp(&area(&b.0)).then(a.1.total_cmp(&b.1)));
        }
        hits
    }

    /// How large a point entity is picked in view `index`: at least [`POINT_PICK`] pixels across.
    fn point_grow(&self, index: usize, rect: Rect) -> impl Fn(f64) -> f64 + use<> {
        let cam = self.panes.get(index).map(|p| p.camera);
        let height = f64::from(rect.height());
        move |d| cam.map_or(0.0, |c| c.units_per_pixel(d, height) * POINT_PICK / 2.0)
    }

    /// Nearest visible brush face on the ray, a boolean result's face counting as the face it lies on; locked ones count only as a `surface`.
    pub(crate) fn pick_face(&self, origin: DVec3, dir: DVec3, surface: bool) -> Option<(NodeId, FaceId, f64)> {
        let map = self.view_map();
        let reach = if surface { map.visible_nodes() } else { map.editable_nodes() };
        let mut best: Option<(NodeId, FaceId, f64)> = None;
        for (id, n) in map.nodes() {
            let (true, Some(b)) = (reach.contains(&id), n.kind.brush()) else { continue };
            if mapcraft_map::boolean::source_op(map, id).is_some() {
                continue;
            }
            let Some((t, i)) = b.ray_hit(origin, dir) else { continue };
            if best.is_some_and(|(_, _, bt)| t >= bt) {
                continue;
            }
            let Some(f) = b.faces.get(i) else { continue };
            let owner = self.owner(id);
            let hit = if owner == id { Some((id, f.id)) } else { mapcraft_map::boolean::source_face(&self.session.map, owner, f) };
            if let Some((id, face)) = hit {
                best = Some((id, face, t));
            }
        }
        best
    }

    /// The displaced surface under the pointer in the 3D view, and its face's normal.
    fn sculpt_hit(&self, index: usize, rect: Rect, pos: Pos2) -> Option<(DVec3, DVec3)> {
        self.sculpt_face(index, rect, pos).map(|(p, n, ..)| (p, n))
    }

    /// The displaced surface under the pointer, its face's normal, and the face.
    fn sculpt_face(&self, index: usize, rect: Rect, pos: Pos2) -> Option<(DVec3, DVec3, NodeId, FaceId)> {
        let cam = self.panes.get(index)?.camera;
        let (origin, dir) = cam.ray(dvec(pos - rect.min), dvec(rect.size()));
        let (id, face, t) = self.pick_face(origin, dir, false)?;
        let b = self.session.map.get(id)?.kind.brush()?;
        let normal = b.faces.iter().find(|f| f.id == face && f.disp.is_some())?.plane()?.normal;
        Some((origin + dir * t, normal, id, face))
    }

    /// Moves the sculpt ring to the pointer and, while painting, reads the blend there.
    fn hover_sculpt(&mut self, index: usize, rect: Rect, pos: Pos2) -> Option<(DVec3, DVec3)> {
        let hit = self.sculpt_face(index, rect, pos);
        self.sculpt_at = hit.map(|(p, n, ..)| (index, p, n));
        let painting = matches!(self.sculpt.0, mapcraft_engine::SculptMode::Paint | mapcraft_engine::SculptMode::Blur);
        self.blend_readout = hit.filter(|_| painting).and_then(|(p, _, id, face)| {
            let (f, w) = self.blend_under(id, face, p)?;
            let short = |m: &str| m.rsplit('/').next().unwrap_or(m).to_string();
            Some(format!("{} + {}: {:.0}%", short(&f.material), f.blend_layer().map_or_else(|| "weights".into(), short), w * 100.0))
        });
        hit.map(|(p, n, ..)| (p, n))
    }

    /// A displaced face and its second layer's share at the grid point nearest `p`.
    fn blend_under(&self, id: NodeId, face: FaceId, p: DVec3) -> Option<(&mapcraft_map::Face, f64)> {
        let b = self.session.map.get(id)?.kind.brush()?;
        let solid = b.solid().ok()?;
        let (i, grid) = b.displaced(&solid).into_iter().find(|(i, _)| b.faces.get(*i).is_some_and(|f| f.id == face))?;
        let f = b.faces.get(i)?;
        Some((f, f.disp.as_ref()?.blend_at(mapcraft_map::Displacement::nearest(&grid, p)?)))
    }

    /// The layer that shows most at `p` on a blended displacement: its second material from half up, else its own.
    fn dominant_layer(&self, id: NodeId, face: FaceId, p: DVec3) -> Option<String> {
        let (f, w) = self.blend_under(id, face, p)?;
        let b = f.blend_layer()?;
        Some(if w >= 0.5 { b } else { &f.material }.to_string())
    }

    /// Why a sculpt click found nothing to change.
    fn nothing_to_sculpt(&self) -> String {
        let any = self.session.map.nodes().any(|(_, n)| n.kind.brush().is_some_and(|b| b.has_displacement()));
        let face = self.chord("tool.face");
        if any {
            "Point at a displacement to sculpt it".into()
        } else {
            format!("Nothing to sculpt yet: pick a floor's top face with the Face tool ({face}) and click Make under Displacement in the inspector")
        }
    }

    /// Continues a sculpt stroke under the pointer.
    fn sculpt_step(&mut self, index: usize, rect: Rect, pos: Pos2, ctrl: bool) {
        let Drag::Sculpt { view, level, last, from, refused, invert } = self.drag.clone() else { return };
        let Some((p, _)) = self.hover_sculpt(index, rect, pos) else {
            self.drag = Drag::Sculpt { view, level, last, from: None, refused, invert };
            return;
        };
        let paint = self.sculpt.0 == mapcraft_engine::SculptMode::Paint;
        let centers = match from {
            Some(from) if paint => dabs_along(from, p, (self.paint.spacing * self.sculpt.1).max(1.0)),
            _ => vec![p],
        };
        let from = centers.last().copied().or(from);
        let mut refused = refused;
        if !centers.is_empty()
            && let Err(e) = self.dab(&centers, level, last.elapsed().as_secs_f64().min(0.1), if paint { invert } else { ctrl })
            && !refused
        {
            self.status = e;
            refused = true;
        }
        self.drag = Drag::Sculpt { view, level, last: std::time::Instant::now(), from, refused, invert };
    }

    /// Dabs of the sculpt brush at `centers` worth `dt` seconds as one step; `invert` swaps raise and lower, or paints back.
    fn dab(&mut self, centers: &[DVec3], level: DVec3, dt: f64, invert: bool) -> Result<(), String> {
        use mapcraft_engine::SculptMode as M;
        let (mode, radius, strength) = self.sculpt;
        let mode = match (mode, invert) {
            (M::Raise, true) => M::Lower,
            (M::Lower, true) => M::Raise,
            (m, _) => m,
        };
        let amount = match mode {
            M::Paint => self.paint.flow,
            M::Blur => (self.paint.flow * 8.0 * dt).min(1.0),
            M::Smooth | M::Flatten => (strength / 64.0 * dt).min(1.0),
            _ => strength * dt,
        };
        let Some(&center) = centers.first() else { return Ok(()) };
        let dab = mapcraft_engine::Sculpt { mode, center, radius, amount, level, falloff: self.sculpt_falloff, opacity: self.paint.opacity, invert };
        let result = match mode {
            M::Paint | M::Blur => self.session.paint_blend(&dab, centers, Some("sculpt")),
            _ => self.session.sculpt(&dab, Some("sculpt")),
        };
        match result {
            Ok(true) => self.mark_changed(),
            Ok(false) => {}
            Err(e) => return Err(e.to_string()),
        }
        Ok(())
    }

    /// `p` from a 2D view moved along the view's depth to the middle of the selection, so points
    /// placed in two views make a tilted cut through it.
    fn clip_depth(&self, index: usize, mut p: DVec3) -> DVec3 {
        if let (Some(cam), Some(b)) = (self.panes.get(index).map(|pane| pane.camera), self.selection_bounds()) {
            let k = cam.view.axes().2.abs().max_position();
            p[k] = b.center()[k];
        }
        p
    }

    /// A clip point under the pointer and the direction the clip plane runs through it: the view
    /// axis in a 2D view, the normal of the face under the pointer in the 3D view.
    fn clip_point(&mut self, index: usize, rect: Rect, pos: Pos2) -> Option<(DVec3, DVec3)> {
        let cam = self.panes.get(index)?.camera;
        if cam.is_2d() {
            let p = self.snapped_plane_point(index, pos, rect)?;
            return Some((self.clip_depth(index, p), cam.view.axes().2));
        }
        let (origin, dir) = cam.ray(dvec(pos - rect.min), dvec(rect.size()));
        let (id, face, t) = self.pick_face(origin, dir, true)?;
        let plane = self.session.map.get(id)?.kind.brush()?.faces.iter().find(|f| f.id == face)?.plane()?;
        let p = self.grid_on_plane(plane, origin + dir * t);
        self.snap_mark = Some((index, p, false));
        Some((p, plane.normal))
    }

    /// The far end of a clip line being dragged: on the view plane in 2D, on the first point's face in 3D.
    fn clip_drag_point(&mut self, index: usize, rect: Rect, pos: Pos2) -> Option<DVec3> {
        let cam = self.panes.get(index)?.camera;
        if cam.is_2d() {
            let p = self.snapped_plane_point(index, pos, rect)?;
            return Some(self.clip_depth(index, p));
        }
        let (a, normal) = (*self.clip_points.first()?, self.clip_view_axis?);
        let (origin, dir) = cam.ray(dvec(pos - rect.min), dvec(rect.size()));
        let den = dir.dot(normal);
        let t = (a - origin).dot(normal) / den;
        if den.abs() < 1e-9 || t <= 0.0 {
            return None;
        }
        let p = self.grid_on_plane(mapcraft_geom::Plane { normal, dist: normal.dot(a) }, origin + dir * t);
        self.snap_mark = Some((index, p, false));
        Some(p)
    }

    /// `p` with its in-plane coordinates on the grid, kept on `plane`.
    pub(crate) fn grid_on_plane(&self, plane: mapcraft_geom::Plane, p: DVec3) -> DVec3 {
        let axis = plane.normal.abs().max_position();
        let mut q = self.snap_in_plane(axis, p);
        let rest: f64 = (0..3).filter(|k| *k != axis).map(|k| plane.normal[k] * q[k]).sum();
        q[axis] = (plane.dist - rest) / plane.normal[axis];
        q
    }

    /// The clip plane: the line plus the direction of the view or face it was drawn on, or three clicked points.
    fn clip_plane(&self) -> Option<[DVec3; 3]> {
        match self.clip_points[..] {
            [a, b, c] if (b - a).cross(c - a).length() > 1e-6 => Some([a, b, c]),
            [a, b, ..] if a.distance(b) > 1e-6 => {
                let view = self.panes.iter().find(|p| p.camera.is_2d()).map_or(DVec3::Z, |p| p.camera.view.axes().2);
                Some([a, b, b + self.clip_view_axis.unwrap_or(view) * 64.0])
            }
            _ => None,
        }
    }

    /// Keeps the bigger part of the selected brushes, since a fresh cut usually trims a corner off, until the user picks a side.
    fn choose_clip_side(&mut self) {
        use mapcraft_engine::ClipKeep as K;
        if self.clip_keep_chosen {
            return;
        }
        let Some(plane) = self.clip_plane() else { return };
        let volume = |b: Option<mapcraft_map::Brush>| b.and_then(|b| b.solid().ok()).map_or(0.0, |s| s.volume());
        let (mut front, mut back) = (0.0, 0.0);
        for id in self.selected_brushes().iter().copied().take(64) {
            let Some(b) = self.session.map.get(id).and_then(|n| n.kind.brush()) else { continue };
            let Ok((f, k)) = b.split(plane, &self.session.tex) else { continue };
            front += volume(f);
            back += volume(k);
        }
        self.clip_keep = if front >= back { K::Front } else { K::Back };
    }

    /// The clip point drawn under the pointer in view `index`, if any.
    fn clip_handle_at(&self, index: usize, rect: Rect, pos: Pos2) -> Option<usize> {
        let cam = self.panes.get(index)?.camera;
        let size = dvec(rect.size());
        let screen = |p: DVec3| cam.project(p, size).map(|q| rect.min + Vec2::new(q.x as f32, q.y as f32));
        self.clip_points
            .iter()
            .enumerate()
            .filter_map(|(i, p)| Some((i, screen(*p)?.distance(pos))))
            .filter(|(_, d)| *d <= 8.0)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i)
    }

    /// The clip points as square handles, with their coordinates in the 2D views.
    fn draw_clip_points(&self, ui: &egui::Ui, index: usize, rect: Rect) {
        let Some(cam) = self.panes.get(index).map(|p| p.camera).filter(|_| self.tool == Tool::Clip) else { return };
        let painter = ui.painter_at(rect);
        let (r, u, _) = cam.view.axes();
        let (ri, ui_) = (r.abs().max_position(), u.abs().max_position());
        for p in &self.clip_points {
            let Some(q) = cam.project(*p, dvec(rect.size())) else { continue };
            let c = rect.min + Vec2::new(q.x as f32, q.y as f32);
            painter.rect(
                Rect::from_center_size(c, Vec2::splat(8.0)),
                1.0,
                Color32::from_rgb(255, 255, 51),
                Stroke::new(1.0, Color32::BLACK),
                egui::StrokeKind::Middle,
            );
            if cam.is_2d() {
                let text = format!("{} {}", crate::measure::units(p[ri]), crate::measure::units(p[ui_]));
                crate::measure::label(&painter, c + Vec2::new(8.0, -8.0), egui::Align2::LEFT_BOTTOM, text);
            }
        }
    }

    pub(crate) fn apply_clip(&mut self) {
        let Some(points) = self.clip_plane() else { return };
        if let Err(e) = self.session.clip(points, self.clip_keep) {
            self.status = e.to_string();
        }
        self.clip_points.clear();
        self.mark_changed();
    }

    /// Takes back the last clip point placed.
    pub(crate) fn pop_clip_point(&mut self) {
        if self.clip_points.pop().is_none() {
            self.status = "No clip points to remove".into();
        } else if self.clip_points.is_empty() {
            self.clip_view_axis = None;
        } else {
            self.choose_clip_side();
        }
    }

    /// Puts the clip plane on the plane of the face under the pointer in 3D, so the cut meets it without a gap.
    fn clip_to_face(&mut self, index: usize, rect: Rect, pos: Pos2) {
        let Some(cam) = self.panes.get(index).map(|p| p.camera) else { return };
        let (origin, dir) = cam.ray(dvec(pos - rect.min), dvec(rect.size()));
        let face =
            self.pick_face(origin, dir, true).and_then(|(id, face, _)| self.session.map.get(id)?.kind.brush()?.faces.iter().find(|f| f.id == face).cloned());
        if let Some(f) = face {
            self.clip_points = f.points.to_vec();
            self.clip_view_axis = f.plane().map(|p| p.normal);
            self.clip_view = Some(index);
            self.choose_clip_side();
        }
    }

    /// The block being dragged out, drawn as the shape it will make inside a faint box.
    fn shape_ghost(&self, out: &mut Vec<LineVertex>, b: Aabb) {
        if self.shape == mapcraft_engine::Shape::Block {
            box_lines(out, b.min, b.max, PREVIEW);
            return;
        }
        box_lines(out, b.min, b.max, [PREVIEW[0], PREVIEW[1], PREVIEW[2], 0.3]);
        for brush in self.shape.brushes(b, &self.session.brush_tex()).unwrap_or_default() {
            let Ok(solid) = brush.solid() else { continue };
            for w in solid.faces.iter().flatten() {
                for (i, p) in w.0.iter().enumerate() {
                    out.push(LineVertex::new(*p, PREVIEW));
                    out.push(LineVertex::new(w.0[(i + 1) % w.0.len()], PREVIEW));
                }
            }
        }
    }

    fn overlay_lines(&self, flat: bool) -> Vec<LineVertex> {
        let mut out = Vec::new();
        if let Drag::Block { start, end, .. } = &self.drag {
            self.shape_ghost(&mut out, self.block_box(*start, *end));
        }
        if let Some(b) = self.block_3d_box() {
            self.shape_ghost(&mut out, b);
        }
        if let (Tool::Clip, [a, b, c]) = (self.tool, &self.clip_points[..]) {
            out.extend([a, b, b, c, c, a].map(|p| LineVertex::new(*p, PREVIEW)));
        } else if self.tool == Tool::Clip
            && let (Some(a), Some(b), Some(t)) = (self.clip_points.first(), self.clip_points.get(1), self.clip_view_axis)
        {
            let dir = (*b - *a).normalize_or_zero();
            let (a, b) = (*a - dir * 100_000.0, *b + dir * 100_000.0);
            for d in [-1.0, 1.0] {
                out.push(LineVertex::new(a + t * d * 100_000.0, PREVIEW));
                out.push(LineVertex::new(b + t * d * 100_000.0, PREVIEW));
            }
            out.push(LineVertex::new(a, PREVIEW));
            out.push(LineVertex::new(b, PREVIEW));
        }
        if self.tool == Tool::Clip
            && let Some(plane) = self.clip_plane()
        {
            use mapcraft_engine::ClipKeep as K;
            for id in self.selected_brushes().iter().copied().take(64) {
                let Some(brush) = self.session.map.get(id).and_then(|n| n.kind.brush()) else { continue };
                let Ok((front, back)) = brush.split(plane, &self.session.tex) else { continue };
                for (part, kept) in [(front, self.clip_keep != K::Back), (back, self.clip_keep != K::Front)] {
                    let Some(solid) = part.and_then(|p| p.solid().ok()) else { continue };
                    let color = if kept { PREVIEW } else { [0.95, 0.22, 0.18, 1.0] };
                    for w in solid.faces.iter().flatten() {
                        for (i, p) in w.0.iter().enumerate() {
                            out.push(LineVertex::new(*p, color));
                            out.push(LineVertex::new(w.0[(i + 1) % w.0.len()], color));
                        }
                    }
                }
            }
        }
        if self.tool == Tool::Sculpt
            && let Some((_, p, n)) = self.sculpt_at
        {
            let (u, v) = (n.any_orthonormal_vector(), n.cross(n.any_orthonormal_vector()));
            let ring = |k: usize| {
                let a = k as f64 / 48.0 * std::f64::consts::TAU;
                p + n + (u * a.cos() + v * a.sin()) * self.sculpt.1
            };
            out.extend((0..48).flat_map(|k| [LineVertex::new(ring(k), PREVIEW), LineVertex::new(ring(k + 1), PREVIEW)]));
        }
        if self.tool == Tool::Block
            && let Some((_, at)) = self.ghost_at
        {
            out.extend(self.ghost_lines(at).into_iter().flat_map(|[a, b]| [LineVertex::new(a, PREVIEW), LineVertex::new(b, PREVIEW)]));
        }
        if self.tool == Tool::Entity
            && let Some((_, at)) = self.ghost_at
        {
            let b = self.new_entity_box(at);
            box_lines(&mut out, b.min, b.max, PREVIEW);
        }
        if let (Some(shift), Some(b)) = (self.reposition, self.selection_bounds()) {
            box_lines(&mut out, b.min + shift, b.max + shift, PREVIEW);
        }
        if let Some(trail) = &self.pointfile {
            out.extend(trail.points.windows(2).flat_map(|w| w.iter().map(|p| LineVertex::new(*p, LEAK))));
        }
        self.link_lines(&mut out);
        self.mirror_lines(&mut out);
        self.path_lines(&mut out);
        self.ruler_lines(&mut out);
        for c in self.session.map.cordons.iter().filter(|c| c.active) {
            box_lines(&mut out, c.bounds.min, c.bounds.max, [0.3, 0.6, 1.0, 1.0]);
        }
        if let Some((low, high)) = self.project.game.map_size.filter(|(low, high)| flat && low < high) {
            box_lines(&mut out, DVec3::splat(low as f64), DVec3::splat(high as f64), [0.7, 0.25, 0.25, 1.0]);
        }
        if matches!(self.drag, Drag::None | Drag::Extrude { .. }) {
            for poly in self.manipulated_faces() {
                out.extend(poly.iter().zip(poly.iter().cycle().skip(1)).flat_map(|(a, b)| [LineVertex::new(*a, PREVIEW), LineVertex::new(*b, PREVIEW)]));
            }
        }
        let guide = match self.drag {
            Drag::Extrude { .. } => self.measured_box(),
            _ => self.selection_bounds().filter(|_| matches!(self.tool, Tool::Select | Tool::Move | Tool::Rotate | Tool::Scale)),
        };
        if let Some(b) = guide {
            box_lines(&mut out, b.min, b.max, [SELECTED_EDGE[0], SELECTED_EDGE[1], SELECTED_EDGE[2], 0.35]);
        }
        self.rotate_ghost(&mut out, [PREVIEW[0], PREVIEW[1], PREVIEW[2], 0.4]);
        self.array_ghost(&mut out, PREVIEW);
        out
    }

    /// The plane of each mirror group that is selected or holds the selection, outlined across the group.
    fn mirror_lines(&self, out: &mut Vec<LineVertex>) {
        let map = &self.session.map;
        let mut mirrors: BTreeMap<NodeId, Mirror> = BTreeMap::new();
        for id in &self.session.selection {
            for a in std::iter::once(*id).chain(map.ancestors(*id)) {
                if let Some(NodeKind::Group(Group { mirror: Some(m), .. })) = map.get(a).map(|n| &n.kind) {
                    mirrors.insert(a, *m);
                }
            }
        }
        let color = egui::Rgba::from(crate::chrome::MIRROR).to_array();
        for (g, m) in mirrors {
            let Some(b) = self.node_bounds(g).map(|b| b.expanded(32.0)) else { continue };
            let (i, j, k) = (m.axis.index(), (m.axis.index() + 1) % 3, (m.axis.index() + 2) % 3);
            let corner = |u: f64, v: f64| {
                let mut p = DVec3::ZERO;
                (p[i], p[j], p[k]) = (m.offset, u, v);
                p
            };
            let c = [corner(b.min[j], b.min[k]), corner(b.max[j], b.min[k]), corner(b.max[j], b.max[k]), corner(b.min[j], b.max[k])];
            for (a, b) in c.iter().zip(c.iter().cycle().skip(1)) {
                out.push(LineVertex::new(*a, color));
                out.push(LineVertex::new(*b, color));
            }
        }
    }

    /// Lines from selected entities to the entities their keys and outputs name.
    fn link_lines(&self, out: &mut Vec<LineVertex>) {
        let map = &self.session.map;
        let center = |id: NodeId| self.node_bounds(id).map(|b| b.center());
        for sel in &self.session.selection {
            let Some(e) = map.get(*sel).and_then(|n| n.kind.entity()) else { continue };
            let class = self.project.game.class(&e.classname);
            let names: Vec<&str> = e
                .properties
                .iter()
                .filter(|(k, _)| crate::logic::is_link_key(class.as_ref(), k))
                .map(|(_, v)| v.as_str())
                .chain(e.connections.iter().map(|c| c.target.as_str()))
                .filter(|n| !n.is_empty())
                .collect();
            if names.is_empty() {
                continue;
            }
            let Some(from) = center(*sel) else { continue };
            for (id, n) in map.nodes() {
                let Some(t) = n.kind.entity().and_then(|t| t.get("targetname")) else { continue };
                if names.contains(&t)
                    && let Some(to) = center(id)
                {
                    out.push(LineVertex::new(from, [1.0, 0.85, 0.2, 1.0]));
                    out.push(LineVertex::new(to, [1.0, 0.85, 0.2, 1.0]));
                }
            }
        }
    }

    /// The box a block drag makes: the dragged rectangle, with the depth of the last selected brushes.
    pub(crate) fn block_box(&self, start: DVec3, end: DVec3) -> Aabb {
        let mut b = Aabb::new(start, end);
        for axis in 0..3 {
            if (b.max[axis] - b.min[axis]).abs() < 1e-9 {
                b.min[axis] = self.last_box.min[axis];
                b.max[axis] = self.last_box.max[axis];
            }
        }
        b
    }

    /// Brush corners and point entity origins that drags snap to, with the node each belongs to.
    /// Those of nodes edited since the last call may be out of date when the caller reads none outside `skipped`.
    pub(crate) fn snap_candidates(&mut self, skipped: &BTreeSet<NodeId>) -> &[(NodeId, DVec3)] {
        if self.snap_points.is_none() || !self.snap_stale.is_subset(skipped) {
            self.snap_stale.clear();
            let map = self.view_map();
            let visible = map.visible_nodes();
            let mut pts = Vec::new();
            for (id, n) in map.nodes().filter(|(id, _)| visible.contains(id)) {
                match &n.kind {
                    NodeKind::Brush(b) => pts.extend(b.vertices().unwrap_or_default().into_iter().map(|v| (self.owner(id), v))),
                    NodeKind::Entity(e) if n.children.is_empty() => pts.extend(e.origin().map(|o| (self.owner(id), o))),
                    NodeKind::Path(p) => pts.extend(p.points.iter().map(|q| (self.owner(id), q.pos))),
                    _ => {}
                }
            }
            self.snap_points = Some(pts);
        }
        self.snap_points.as_deref().unwrap_or_default()
    }

    /// The selected nodes and everything inside them, which a move drags along.
    pub(crate) fn moving_nodes(&self) -> BTreeSet<NodeId> {
        self.session.selection.iter().flat_map(|id| self.session.map.subtree(*id)).collect()
    }

    /// Where a point moved in a 2D view lands: on a corner or entity origin within reach of it on
    /// screen, else on the grid, keeping the view's depth. Points of `moving` nodes and points at
    /// `skip` cannot catch it. The flag says whether a corner caught it.
    pub(crate) fn snap_point(&mut self, index: usize, rect: Rect, p: DVec3, moving: &BTreeSet<NodeId>, skip: &[DVec3]) -> (DVec3, bool) {
        let Some(cam) = self.panes.get(index).map(|pane| pane.camera) else { return (p, false) };
        let (r, u, d) = cam.view.axes();
        let size = dvec(rect.size());
        let view = self.prefs.get().view.clone();
        let g = self.session.grid;
        let on_grid = |x: f64| (x / g).round() * g;
        let grid_point = view.snap_grid.then(|| r * on_grid(p.dot(r)) + u * on_grid(p.dot(u)) + d * p.dot(d));
        if view.snap_vertices
            && let Some(at) = cam.project(p, size)
        {
            // A corner wins only over a farther grid point, so aiming at a grid line lands on it.
            let reach = grid_point.and_then(|q| cam.project(q, size)).map_or(SNAP_REACH, |q| (q - at).length().min(SNAP_REACH));
            let best = self
                .snap_candidates(moving)
                .iter()
                .filter(|(id, v)| !moving.contains(id) && !skip.iter().any(|s| s.distance_squared(*v) < 1e-6))
                .filter_map(|(_, v)| Some(((cam.project(*v, size)? - at).length(), *v)))
                .filter(|(dist, _)| *dist < reach)
                .min_by(|a, b| a.0.total_cmp(&b.0));
            if let Some((_, v)) = best {
                return (r * v.dot(r) + u * v.dot(u) + d * p.dot(d), true);
            }
        }
        (grid_point.unwrap_or(p), false)
    }

    /// The grid lines a view draws: coarser than the grid size in a zoomed out 2D view, which still snaps to the grid size.
    pub(crate) fn view_grid(&self, index: usize) -> f64 {
        match self.panes.get(index).map(|p| p.camera) {
            Some(cam) if cam.is_2d() => mapcraft_render::grid_step(self.session.grid, cam.zoom),
            _ => self.session.grid,
        }
    }

    /// The snapped point under the cursor, remembered so the view can mark it.
    fn snapped_plane_point(&mut self, index: usize, pos: Pos2, rect: Rect) -> Option<DVec3> {
        let cam = self.panes.get(index)?.camera;
        let p = cam.plane_point(dvec(pos - rect.min), dvec(rect.size()));
        let (snapped, caught) = self.snap_point(index, rect, p, &BTreeSet::new(), &[]);
        self.snap_mark = Some((index, snapped, caught));
        Some(snapped)
    }

    fn draw_snap_mark(&self, ui: &egui::Ui, index: usize, rect: Rect) {
        let (Some((view, p, caught)), Some(cam)) = (self.snap_mark, self.panes.get(index).map(|pane| pane.camera)) else { return };
        if view != index {
            return;
        }
        let Some(q) = cam.project(p, dvec(rect.size())) else { return };
        let c = rect.min + Vec2::new(q.x as f32, q.y as f32);
        let painter = ui.painter_at(rect);
        if caught {
            painter.circle_stroke(c, 6.0, Stroke::new(2.0, Color32::from_rgb(255, 220, 60)));
            painter.circle_filled(c, 2.0, Color32::from_rgb(255, 220, 60));
        } else {
            let s = Stroke::new(1.5, crate::chrome::ACCENT);
            painter.line_segment([c - Vec2::new(5.0, 0.0), c + Vec2::new(5.0, 0.0)], s);
            painter.line_segment([c - Vec2::new(0.0, 5.0), c + Vec2::new(0.0, 5.0)], s);
        }
    }

    pub(crate) fn viewport(&mut self, ui: &mut egui::Ui, index: usize, rect: Rect) {
        if rect.width() < 2.0 || rect.height() < 2.0 {
            return;
        }
        let ppp = ui.ctx().pixels_per_point();
        let px = [(rect.width() * ppp).round() as u32, (rect.height() * ppp).round() as u32];
        let overlay = self.overlay_lines(self.panes.get(index).is_some_and(|p| p.camera.is_2d()));
        let grid = (self.prefs.get().view.grid_3d || self.panes.get(index).is_some_and(|p| p.camera.is_2d())).then_some(self.view_grid(index));
        let mode = self.render_mode;
        let view = &self.prefs.get().view;
        let (sky, nodraw, triggers, heights) = (view.sky, view.nodraw, view.triggers_in_lit, view.heights_2d);
        let settled = self.grab.is_none() && !ui.input(|i| i.pointer.any_down());
        let weights = self.tool == Tool::Sculpt
            && matches!(self.sculpt.0, mapcraft_engine::SculptMode::Paint | mapcraft_engine::SculptMode::Blur)
            && self.paint.show_weights;
        if let (Some(gpu), Some(pane)) = (&mut self.gpu, self.panes.get_mut(index)) {
            pane.rect = rect;
            gpu.renderer.show_sky = sky;
            gpu.renderer.show_nodraw = nodraw;
            gpu.renderer.triggers_in_lit = triggers;
            gpu.renderer.heights = heights;
            gpu.renderer.settled = settled;
            gpu.renderer.units_per_meter = self.project.sdk.as_ref().map_or(39.37, |s| s.manifest.units_per_meter);
            if pane.target.as_ref().is_none_or(|t| t.size != px) {
                let target = gpu.renderer.target(px);
                let mut egui_renderer = gpu.state.renderer.write();
                pane.texture = Some(match pane.texture {
                    Some(id) => {
                        egui_renderer.update_egui_texture_from_wgpu_texture(&gpu.state.device, &target.display, wgpu_filter(), id);
                        id
                    }
                    None => egui_renderer.register_native_texture(&gpu.state.device, &target.display, wgpu_filter()),
                });
                pane.target = Some(target);
            }
            if let Some(t) = &pane.target {
                gpu.renderer.set_weight_overlay(if weights { 0.5 } else { 0.0 });
                // The target is in physical pixels, the camera's zoom in points.
                let camera = mapcraft_render::Camera { zoom: pane.camera.zoom * f64::from(ppp), ..pane.camera };
                let started = std::time::Instant::now();
                gpu.renderer.render(t, &camera, mode, grid, &overlay);
                if self.wait_gpu {
                    let _ = gpu.state.device.poll(eframe::egui_wgpu::wgpu::PollType::wait_indefinitely());
                }
                if self.render_ms.len() <= index {
                    self.render_ms.resize(index + 1, 0.0);
                }
                if let Some(ms) = self.render_ms.get_mut(index) {
                    *ms = started.elapsed().as_secs_f32() * 1000.0;
                }
            }
            if let Some(tex) = pane.texture {
                ui.painter().image(tex, rect, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
            }
        } else {
            ui.painter().rect_filled(rect, 0.0, Color32::BLACK);
            ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, "No GPU renderer", egui::FontId::proportional(14.0), Color32::GRAY);
        }
        let response = ui.interact(rect, ui.id().with(("viewport", index)), Sense::click_and_drag());
        self.viewport_input(ui, index, rect, &response);
        if let Drag::Marquee { view, start } = &self.drag
            && *view == index
            && let Some(p) = response.interact_pointer_pos()
        {
            ui.painter_at(rect).rect_stroke(Rect::from_two_pos(*start, p), 0.0, Stroke::new(1.0, Color32::YELLOW), egui::StrokeKind::Inside);
        }
        if matches!(self.tool, Tool::Select | Tool::Move | Tool::Scale) {
            self.draw_handles(ui, index, rect);
        }
        if self.tool == Tool::Vertex {
            self.draw_components(ui, index, rect);
        }
        self.draw_path_handles(ui, index, rect);
        for (_, a, b, color) in self.gizmo(index, rect) {
            ui.painter_at(rect).line_segment([a, b], Stroke::new(3.0, color));
            ui.painter_at(rect).circle_filled(b, 5.0, color);
        }
        self.draw_transform_gizmos(ui, index, rect);
        self.draw_grab(ui, index, rect);
        self.draw_measurements(ui, index, rect);
        self.draw_clip_points(ui, index, rect);
        self.draw_ruler(ui, index, rect);
        self.draw_snap_mark(ui, index, rect);
        self.draw_fps(ui, index, rect);
        self.draw_fly_speed(ui, index, rect);
    }

    /// The fly speed, near the bottom of the 3D view the wheel just changed it in, fading after a moment.
    fn draw_fly_speed(&self, ui: &egui::Ui, index: usize, rect: Rect) {
        const SHOWN: f32 = 1.5;
        let Some((_, at)) = self.fly_speed_changed.filter(|(v, _)| *v == index) else { return };
        let age = at.elapsed().as_secs_f32();
        if age > SHOWN {
            return;
        }
        ui.ctx().request_repaint();
        let alpha = ((SHOWN - age) / 0.4).clamp(0.0, 1.0);
        let speed = self.prefs.get().view.fly_speed;
        let painter = ui.painter_at(rect);
        let text = Color32::WHITE.gamma_multiply(alpha);
        let galley = painter.layout_no_wrap(format!("Fly speed {speed:.0} units/s"), egui::FontId::proportional(15.0), text);
        let bar = egui::vec2(galley.size().x.max(160.0), 4.0);
        let size = egui::vec2(bar.x, galley.size().y + 8.0 + bar.y);
        let back = Rect::from_center_size(rect.center_bottom() - egui::vec2(0.0, 48.0 + size.y / 2.0), size).expand(8.0);
        painter.rect_filled(back, 6.0, Color32::from_black_alpha((170.0 * alpha) as u8));
        painter.galley(egui::pos2(back.center().x - galley.size().x / 2.0, back.min.y + 8.0), galley, text);
        // The bar fills on a log scale across the 16 to 8192 range Preferences allows.
        let fill = ((speed / 16.0).ln() / 512f64.ln()).clamp(0.0, 1.0) as f32;
        let track = Rect::from_min_size(egui::pos2(back.min.x + 8.0, back.max.y - 8.0 - bar.y), bar);
        painter.rect_filled(track, 2.0, Color32::from_white_alpha((50.0 * alpha) as u8));
        painter.rect_filled(Rect::from_min_size(track.min, egui::vec2(bar.x * fill, bar.y)), 2.0, crate::chrome::ACCENT.gamma_multiply(alpha));
    }

    /// Frames per second over the last frames, and the time the last render of this view took on the CPU.
    fn draw_fps(&self, ui: &egui::Ui, index: usize, rect: Rect) {
        if !self.prefs.get().view.show_fps || self.panes.get(index).is_none_or(|p| p.camera.is_2d()) {
            return;
        }
        let span = match (self.frames.front(), self.frames.back()) {
            (Some(a), Some(b)) if self.frames.len() > 1 => b.duration_since(*a).as_secs_f32() / (self.frames.len() - 1) as f32,
            _ => 0.0,
        };
        let fps = if span > 0.0 { 1.0 / span } else { 0.0 };
        let render = self.render_ms.get(index).copied().unwrap_or_default();
        let text = format!("{fps:.0} fps  {:.1} ms frame  {render:.1} ms render", span * 1000.0);
        let at = rect.right_top() + egui::vec2(-8.0, 30.0);
        let font = egui::FontId::monospace(12.0);
        let painter = ui.painter_at(rect);
        let galley = painter.layout_no_wrap(text, font, Color32::WHITE);
        let back = Rect::from_min_size(at - egui::vec2(galley.size().x, 0.0), galley.size()).expand(3.0);
        painter.rect_filled(back, 3.0, Color32::from_black_alpha(160));
        painter.galley(back.min + egui::vec2(3.0, 3.0), galley, Color32::WHITE);
    }

    /// The move arrows drawn at the selection's center in the 3D view: axis, screen start and end.
    fn gizmo(&self, index: usize, rect: Rect) -> Vec<(DVec3, Pos2, Pos2, Color32)> {
        let (Some(cam), Some(b)) = (self.panes.get(index).map(|p| p.camera), self.selection_bounds()) else { return Vec::new() };
        if cam.is_2d() || self.tool != Tool::Move {
            return Vec::new();
        }
        let size = dvec(rect.size());
        let c = self.pivot().unwrap_or(b.center());
        let axes = self.gizmo_axes();
        let len = cam.position.distance(c) * 0.12;
        let to_screen = |p: DVec3| cam.project(p, size).map(|q| rect.min + Vec2::new(q.x as f32, q.y as f32));
        let Some(start) = to_screen(c) else { return Vec::new() };
        AXES.iter().map(|(axis, color)| (axes * *axis, *color)).filter_map(|(axis, color)| Some((axis, start, to_screen(c + axis * len)?, color))).collect()
    }

    fn handle_rects(&self, index: usize, rect: Rect) -> Vec<((i8, i8), Rect)> {
        let (Some(pane), Some(b)) = (self.panes.get(index), self.selection_bounds()) else { return Vec::new() };
        if !pane.camera.is_2d() {
            return Vec::new();
        }
        let size = dvec(rect.size());
        let (Some(a), Some(c)) = (pane.camera.project(b.min, size), pane.camera.project(b.max, size)) else { return Vec::new() };
        let (lo, hi) = (a.min(c), a.max(c));
        let mut out = Vec::new();
        for hx in [-1i8, 0, 1] {
            for hy in [-1i8, 0, 1] {
                if hx == 0 && hy == 0 {
                    continue;
                }
                let x = match hx {
                    -1 => lo.x - 6.0,
                    1 => hi.x + 6.0,
                    _ => (lo.x + hi.x) / 2.0,
                };
                // Screen y grows down while the view's up axis grows up.
                let y = match hy {
                    1 => lo.y - 6.0,
                    -1 => hi.y + 6.0,
                    _ => (lo.y + hi.y) / 2.0,
                };
                out.push(((hx, hy), Rect::from_center_size(rect.min + Vec2::new(x as f32, y as f32), Vec2::splat(7.0))));
            }
        }
        out
    }

    fn draw_handles(&self, ui: &egui::Ui, index: usize, rect: Rect) {
        for (_, r) in self.handle_rects(index, rect) {
            ui.painter_at(rect).rect_filled(r, 0.0, Color32::WHITE);
            ui.painter_at(rect).rect_stroke(r, 0.0, Stroke::new(1.0, Color32::BLACK), egui::StrokeKind::Inside);
        }
        for (_, c) in self.origin_handles(index, rect) {
            let painter = ui.painter_at(rect);
            painter.circle(c, 5.0, Color32::WHITE, Stroke::new(1.0, Color32::BLACK));
            painter.line_segment([c - Vec2::new(3.0, 0.0), c + Vec2::new(3.0, 0.0)], Stroke::new(1.0, Color32::BLACK));
            painter.line_segment([c - Vec2::new(0.0, 3.0), c + Vec2::new(0.0, 3.0)], Stroke::new(1.0, Color32::BLACK));
        }
    }

    /// Where the origins of the selected brush entities show as handles in a 2D view.
    fn origin_handles(&self, index: usize, rect: Rect) -> Vec<(NodeId, Pos2)> {
        let Some(cam) = self.panes.get(index).map(|p| p.camera).filter(|c| c.is_2d()) else { return Vec::new() };
        let size = dvec(rect.size());
        self.selected_brush_entities()
            .iter()
            .filter_map(|id| {
                let q = cam.project(self.session.map.get(*id)?.kind.entity()?.origin()?, size)?;
                Some((*id, rect.min + Vec2::new(q.x as f32, q.y as f32)))
            })
            .collect()
    }

    fn origin_handle_at(&self, index: usize, rect: Rect, pos: Pos2) -> Option<NodeId> {
        self.origin_handles(index, rect).into_iter().find(|(_, c)| c.distance(pos) <= 7.0).map(|(id, _)| id)
    }

    fn viewport_input(&mut self, ui: &egui::Ui, index: usize, rect: Rect, response: &egui::Response) {
        let Some(pane) = self.panes.get(index).filter(|_| !self.uv_busy) else { return };
        let cam = pane.camera;
        let size = dvec(rect.size());
        let ctx = ui.ctx();
        let hover = response.hover_pos();
        // A text field only lets go of the keyboard on a click, and holding a button to fly is not one.
        if hover.is_some() && ctx.input(|i| i.pointer.any_pressed()) {
            ctx.memory_mut(|m| m.stop_text_input());
        }
        if let Some(h) = hover {
            self.cursor_world = cam.is_2d().then(|| cam.plane_point(dvec(h - rect.min), size));
            // The paste event is read before this pass runs, and the right click menu covers the spot it is about, so keep where the pointer was.
            self.paste_spot = Some((index, rect, h));
        } else if self.paste_spot.is_some_and(|(v, _, _)| v == index) && !egui::Popup::is_any_open(ctx) {
            self.paste_spot = None;
        }
        if matches!(self.drag, Drag::None) {
            let mods = ctx.input(|i| i.modifiers);
            match hover {
                Some(h) if self.extrude_wanted(mods) => self.extrude_hover = self.extrude_hit(index, rect, h, mods.command && mods.alt),
                _ if self.extrude_hover.as_ref().is_some_and(|x| x.view == index) => self.extrude_hover = None,
                _ => {}
            }
        }
        // Tools that place things show where a click would land.
        if matches!(self.drag, Drag::None) {
            if self.tool == Tool::Sculpt {
                match hover {
                    Some(h) => {
                        self.hover_sculpt(index, rect, h);
                    }
                    None if self.sculpt_at.is_some_and(|(v, ..)| v == index) => (self.sculpt_at, self.blend_readout) = (None, None),
                    None => {}
                }
            }
            if self.tool == Tool::Measure {
                self.hover_ruler(index, rect, hover);
            }
            // The ghost stays where the pointer left it, so inspector edits show on it.
            if self.tool == Tool::Block
                && self.plugin_shape.is_some()
                && let Some(h) = hover
            {
                self.ghost_at = self.placement_at(index, rect, h).map(|p| (index, p)).or(self.ghost_at);
            }
            if self.tool == Tool::Entity {
                match hover {
                    Some(h) => self.ghost_at = self.entity_spot(index, rect, h).map(|p| (index, p)),
                    None if self.ghost_at.is_some_and(|(v, _)| v == index) => self.ghost_at = None,
                    None => {}
                }
            }
            match hover {
                Some(h) if cam.is_2d() && matches!(self.tool, Tool::Block | Tool::Clip | Tool::Entity | Tool::Path) => {
                    self.snapped_plane_point(index, h, rect);
                }
                Some(h) if matches!(self.tool, Tool::Block | Tool::Path) => {
                    self.snap_mark = self.block_base(index, rect, h).map(|(_, _, p)| (index, p, false));
                }
                _ if self.snap_mark.is_some_and(|(v, ..)| v == index) => self.snap_mark = None,
                _ => {}
            }
        }

        if cam.is_2d() {
            if let Some(h) = hover {
                let scroll = ctx.input(|i| i.smooth_scroll_delta.y);
                if scroll != 0.0
                    && let Some(p) = self.panes.get_mut(index)
                {
                    p.camera.zoom_at(dvec(h - rect.min), size, (f64::from(scroll) / 200.0).exp());
                    let zoom = p.camera.zoom;
                    if self.prefs.get().view.link_zoom {
                        for other in self.panes.iter_mut().filter(|o| o.camera.is_2d()) {
                            other.camera.zoom = zoom;
                        }
                    }
                }
            }
            if response.dragged_by(egui::PointerButton::Middle) || response.dragged_by(egui::PointerButton::Secondary) {
                let d = response.drag_delta();
                if let Some(p) = self.panes.get_mut(index) {
                    p.camera.center -= DVec2::new(f64::from(d.x), -f64::from(d.y)) / p.camera.zoom;
                }
            }
            if hover.is_some() && !ctx.egui_wants_keyboard_input() {
                self.nudge(ui, index);
            }
        } else {
            self.fly(ui, index, response);
            if response.hovered() && !ctx.egui_wants_keyboard_input() {
                self.nudge(ui, index);
            }
        }

        if self.reposition.is_some() {
            self.reposition_input(hover.is_some(), response);
            return;
        }
        let primary_pos = response.interact_pointer_pos();
        // Drags start where the button went down, not where the drag threshold was crossed.
        if response.drag_started_by(egui::PointerButton::Primary)
            && let Some(p) = ctx.input(|i| i.pointer.press_origin()).or(primary_pos)
        {
            let mods = ctx.input(|i| i.modifiers);
            self.begin_drag(index, rect, p, mods);
        }
        if response.dragged_by(egui::PointerButton::Primary)
            && let Some(p) = primary_pos
        {
            let mods = ctx.input(|i| i.modifiers);
            if matches!(self.drag, Drag::Sculpt { view, .. } if view == index) {
                self.sculpt_step(index, rect, p, mods.command);
                // Holding still keeps sculpting.
                ctx.request_repaint();
            } else {
                self.update_drag(index, rect, p, mods);
            }
        }
        if response.drag_stopped()
            && let Some(p) = primary_pos.or(hover)
        {
            self.end_drag(index, rect, p);
        }
        let alt = ctx.input(|i| i.modifiers.alt);
        let mut looped = false;
        let painting = self.tool == Tool::Sculpt && matches!(self.sculpt.0, mapcraft_engine::SculptMode::Paint | mapcraft_engine::SculptMode::Blur);
        let primary = response.clicked_by(egui::PointerButton::Primary);
        let transfer = self.transfer_mode(ctx.input(|i| i.modifiers)).filter(|_| primary && !cam.is_2d());
        let hammer = self.hammer_transfer(ctx.input(|i| i.modifiers)).filter(|_| !cam.is_2d());
        if let (Some((from, mode)), Some(p)) = (transfer, primary_pos) {
            // egui counts a quick double click soon after a click elsewhere as a triple click.
            self.transfer_click(index, rect, p, from, mode, response.double_clicked() || response.triple_clicked());
        } else if let (Some((from, mode)), Some(p), true) = (hammer, hover, response.clicked_by(egui::PointerButton::Secondary)) {
            self.transfer_click(index, rect, p, from, mode, false);
        } else if alt && (!cam.is_2d() || (painting && primary)) && (primary || response.clicked_by(egui::PointerButton::Secondary)) {
            if let Some(p) = primary_pos.or(hover) {
                let (origin, dir) = cam.ray(dvec(p - rect.min), size);
                if let Some((id, face, t)) = self.pick_face(origin, dir, primary) {
                    if primary {
                        let material = self.session.map.get(id).and_then(|n| n.kind.brush()).and_then(|b| b.faces.iter().find(|f| f.id == face)).cloned();
                        if let Some(layer) = self.dominant_layer(id, face, origin + dir * t).filter(|_| painting) {
                            self.status = format!("Picked {layer}");
                            self.session.tex.material = layer;
                        } else if let Some(f) = material {
                            self.status = format!("Picked {}", f.material);
                            self.session.tex.material = f.material.clone();
                            self.picked_face = Some(f);
                        }
                    } else {
                        let result = match (&self.picked_face, ctx.input(|i| i.modifiers.shift)) {
                            (Some(src), true) => self.session.wrap_face(id, face, &src.clone()),
                            _ => self.session.apply_material_to_face(id, face),
                        };
                        if let Err(e) = result {
                            self.status = e.to_string();
                        }
                    }
                    self.mark_changed();
                }
            }
        } else if primary && let Some(p) = primary_pos {
            let mods = ctx.input(|i| i.modifiers);
            if mods.shift && !cam.is_2d() && matches!(self.tool, Tool::Select | Tool::Move) {
                self.pick_face_at(index, rect, p);
            } else if response.double_clicked() && matches!(self.tool, Tool::Select | Tool::Move) && self.double_click_select(index, rect, p) {
                self.mark_changed();
            } else {
                if !(self.tool == Tool::Face && mods.shift && !mods.command && self.row_click(index, rect, p)) {
                    self.click(index, rect, p, mods.command || (mods.shift && self.tool != Tool::Sculpt));
                }
                looped = response.double_clicked() && self.loop_click(index, rect, p);
            }
        }
        if response.double_clicked() && cam.is_2d() && !looped {
            self.frame_selection();
        } else if response.double_clicked()
            && self.tool == Tool::Clip
            && let Some(p) = primary_pos
        {
            self.clip_to_face(index, rect, p);
        }
        // Alt+right click applies materials and right click cancels a bevel being sized.
        if !alt && self.vertex.bevel.is_none() && hammer.is_none() {
            if response.secondary_clicked()
                && let Some(p) = primary_pos
            {
                let (origin, dir) = cam.ray(dvec(p - rect.min), dvec(rect.size()));
                let hits: Vec<NodeId> = self.view_hits(index, rect, origin, dir).into_iter().map(|(id, _)| id).collect();
                let selected = hits.iter().find(|id| self.session.selection.contains(id) && self.session.takes_zone(**id));
                // Zones are seen through, anything else in front hides the brush behind it.
                let front = hits.iter().find(|id| !self.session.is_zone_brush(**id)).filter(|id| self.session.takes_zone(**id));
                self.menu_brush = selected.or(front).copied();
            }
            response.context_menu(|ui| self.viewport_menu(ui, index));
        }
    }

    pub(crate) fn frame_selection(&mut self) {
        if let Some(b) = self.selection_bounds() {
            self.frame_bounds(b);
        }
    }

    /// Where a click places something: on the view plane at the last brush's depth in 2D, on the
    /// ground or the face under the pointer in 3D.
    pub(crate) fn placement_at(&mut self, index: usize, rect: Rect, pos: Pos2) -> Option<DVec3> {
        let cam = self.panes.get(index)?.camera;
        if !cam.is_2d() {
            return self.block_base(index, rect, pos).map(|(_, _, p)| p);
        }
        let p = self.snapped_plane_point(index, pos, rect)?;
        let depth = cam.view.axes().2.abs();
        Some(p + depth * self.last_box.min.dot(depth))
    }

    /// The keys a new entity of the picked class starts with: its class defaults and model.
    pub(crate) fn new_entity_keys(&self) -> Vec<(String, String)> {
        let class = &self.entity_class;
        let defaults = self.project.game.class(class).map(|c| mapcraft_engine::class_defaults(&c)).unwrap_or_default();
        self.project.with_model(class, defaults)
    }

    /// The box a new entity of the picked class fills with its origin at `at`.
    fn new_entity_box(&self, at: DVec3) -> Aabb {
        let mut e = mapcraft_map::Entity::new(self.entity_class.clone());
        e.properties = self.new_entity_keys();
        e.set("origin", format!("{} {} {}", at.x, at.y, at.z));
        self.point_box(&e)
    }

    /// Where the Entity tool puts a new entity's origin: its box resting on the face or ground
    /// under the pointer in the 3D view, at the last brush's depth in 2D.
    pub(crate) fn entity_spot(&mut self, index: usize, rect: Rect, pos: Pos2) -> Option<DVec3> {
        let cam = self.panes.get(index)?.camera;
        if cam.is_2d() {
            return self.placement_at(index, rect, pos);
        }
        let (origin, dir) = cam.ray(dvec(pos - rect.min), dvec(rect.size()));
        let map = self.view_map();
        let plane = match self.face_on_ray(origin, dir, &|_| false) {
            Some((id, i, _)) => map.get(id)?.kind.brush()?.faces.get(i)?.plane()?,
            None if dir.z.abs() > 1e-9 && (0.0..=4096.0).contains(&(-origin.z / dir.z)) => {
                mapcraft_geom::Plane { normal: DVec3::Z * origin.z.signum(), dist: 0.0 }
            }
            None => return Some(if self.prefs.get().view.snap_grid { snap(origin + dir * 256.0, self.session.grid) } else { origin + dir * 256.0 }),
        };
        let den = dir.dot(plane.normal);
        if den.abs() < 1e-9 {
            return None;
        }
        let hit = self.grid_on_plane(plane, origin + dir * ((plane.dist - origin.dot(plane.normal)) / den));
        let b = self.new_entity_box(DVec3::ZERO);
        let n = plane.normal;
        let lowest = DVec3::select(n.cmpge(DVec3::ZERO), b.min, b.max);
        Some(hit - n * lowest.dot(n))
    }

    /// Places a decal of the current material on each picked face, else on the surface under the pointer in a 3D view or at the middle of one.
    pub(crate) fn place_decal(&mut self) {
        let material = self.session.tex.material.clone();
        // A material no face uses yet has no size until it is uploaded.
        if let Some(gpu) = &mut self.gpu {
            self.project.upload_materials(&mut gpu.renderer, [material.as_str()].into_iter());
        }
        let texture = crate::uv::texture_size(self.gpu.as_ref().map(|g| &g.renderer), &material) * self.session.tex.scale;
        let size = texture * (NEW_DECAL / texture.max_element()).min(1.0);
        let placed = if !self.session.face_selection.is_empty() {
            let placed = self.session.place_decals_on_faces(size);
            if placed.is_ok() {
                self.set_tool(Tool::Select);
            }
            placed
        } else if let Some((spot, displaced)) = self.decal_spot() {
            let depth = if displaced { size.max_element() / 2.0 } else { mapcraft_map::decal::DEFAULT_DEPTH };
            self.session.place_decals(&[spot], size, depth)
        } else {
            self.status = "Point at a surface in the 3D view, or pick faces with the Face tool, to place a decal".into();
            return;
        };
        match placed {
            Ok(ids) if ids.len() == 1 => self.status = format!("Placed a decal of {material}"),
            Ok(ids) => self.status = format!("Placed {} decals of {material}", ids.len()),
            Err(e) => self.status = e.to_string(),
        }
        self.mark_changed();
    }

    /// Where a new decal goes, how that surface faces and where the picture's top points, and whether the surface is displaced.
    fn decal_spot(&self) -> Option<((DVec3, DVec3, DVec3), bool)> {
        let free = |i: usize| self.panes.get(i).is_some_and(|p| !p.camera.is_2d() && p.uv.is_none()) && self.maximized.is_none_or(|m| m == i);
        let (index, rect, at) = self.paste_spot.filter(|s| free(s.0)).or_else(|| {
            let index = (0..self.panes.len()).find(|i| free(*i))?;
            let rect = self.panes.get(index)?.rect;
            Some((index, rect, rect.center()))
        })?;
        let (origin, dir) = self.panes.get(index)?.camera.ray(dvec(at - rect.min), dvec(rect.size()));
        let map = self.view_map();
        let (id, face, t) = self.face_on_ray(origin, dir, &|_| false)?;
        let brush = map.get(id)?.kind.brush()?;
        let plane = brush.faces.get(face)?.plane()?;
        let displaced = brush.faces.get(face)?.disp.is_some();
        let hit = origin + dir * t;
        // A picture on a floor or ceiling reads from where it was placed.
        let up = if plane.normal.z.abs() > 0.7 { nearest_axis(dir) } else { DVec3::Z };
        Some(((if displaced { hit } else { self.grid_on_plane(plane, hit) }, plane.normal, up), displaced))
    }

    /// The active picked face and what an Alt click or drag in the Face tool's 3D view carries from it.
    fn transfer_mode(&self, mods: egui::Modifiers) -> Option<(FacePick, FaceTransfer)> {
        let from = self.session.active_pick().filter(|_| mods.alt && self.tool == Tool::Face)?;
        let mode = if mods.command {
            FaceTransfer::Material
        } else if mods.shift {
            FaceTransfer::Rotated
        } else {
            FaceTransfer::Projected
        };
        Some((from, mode))
    }

    /// What a right click in the Face tool's 3D view carries from the active face, as in Hammer.
    fn hammer_transfer(&self, mods: egui::Modifiers) -> Option<(FacePick, FaceTransfer)> {
        let from = self.session.active_pick().filter(|_| !mods.alt && self.tool == Tool::Face)?;
        let mode = if mods.command {
            FaceTransfer::Material
        } else if mods.shift {
            FaceTransfer::Projected
        } else {
            FaceTransfer::Rotated
        };
        Some((from, mode))
    }

    /// Transfers onto the face clicked, or with a double click onto every face of its brush.
    fn transfer_click(&mut self, index: usize, rect: Rect, pos: Pos2, from: FacePick, mode: FaceTransfer, double: bool) {
        let Some(cam) = self.panes.get(index).map(|p| p.camera) else { return };
        let (origin, dir) = cam.ray(dvec(pos - rect.min), dvec(rect.size()));
        let Some((id, face, _)) = self.pick_face(origin, dir, false) else { return };
        let to: BTreeSet<FacePick> = if double {
            self.session.map.get(id).and_then(|n| n.kind.brush()).map(|b| b.faces.iter().map(|f| (id, f.id)).collect()).unwrap_or_default()
        } else {
            BTreeSet::from([(id, face)])
        };
        let serial = self.session.current_serial();
        if double && self.transfer_step == Some(serial) {
            self.session.undo();
        }
        let result = self.session.transfer_face(from, &to, mode, None);
        self.transfer_step = Some(self.session.current_serial()).filter(|s| !double && *s != serial);
        self.status = match result {
            Ok(()) => mode.label().into(),
            Err(e) => e.to_string(),
        };
        self.mark_changed();
    }

    /// Carries a transfer drag onto the face under the pointer from the face it reached before.
    fn transfer_drag(&mut self, index: usize, rect: Rect, pos: Pos2) {
        let (Drag::Transfer { mode, last, .. }, Some(cam)) = (&self.drag, self.panes.get(index).map(|p| p.camera)) else { return };
        let (mode, from) = (*mode, *last);
        let (origin, dir) = cam.ray(dvec(pos - rect.min), dvec(rect.size()));
        let Some((id, face, _)) = self.pick_face(origin, dir, false).filter(|(id, face, _)| (*id, *face) != from) else { return };
        if let Err(e) = self.session.transfer_face(from, &BTreeSet::from([(id, face)]), mode, Some("face-transfer")) {
            self.status = e.to_string();
            return;
        }
        if let Drag::Transfer { last, done, .. } = &mut self.drag {
            *last = (id, face);
            done.insert((id, face));
        }
        self.mark_changed();
    }

    /// Picks every face from the active one to the one under the pointer; false when they are not in one row.
    fn row_click(&mut self, index: usize, rect: Rect, pos: Pos2) -> bool {
        let Some(cam) = self.panes.get(index).map(|p| p.camera) else { return false };
        let (origin, dir) = cam.ray(dvec(pos - rect.min), dvec(rect.size()));
        let count = self.pick_face(origin, dir, false).map_or(0, |(id, face, _)| self.session.select_faces_to((id, face)));
        if count > 0 {
            self.status = format!("Picked {count} faces in a row");
            self.mark_changed();
        }
        count > 0
    }

    /// Adds the loop through the edge handle or face under a double click; false when there is none.
    fn loop_click(&mut self, index: usize, rect: Rect, pos: Pos2) -> bool {
        let looped = match self.tool {
            Tool::Vertex if self.vertex.mode == crate::vertex::HandleKind::Edge => self.vertex_loop_at(index, rect, pos),
            Tool::Face => {
                let Some(cam) = self.panes.get(index).map(|p| p.camera) else { return false };
                let (origin, dir) = cam.ray(dvec(pos - rect.min), dvec(rect.size()));
                let count = self.pick_face(origin, dir, false).map_or(0, |(id, face, t)| self.session.select_face_loop((id, face), origin + dir * t));
                if count > 0 {
                    self.status = format!("Picked a loop of {count} faces");
                }
                count > 0
            }
            _ => false,
        };
        if looped {
            self.mark_changed();
        }
        looped
    }

    /// Picks the face under the pointer in the Face tool, as Shift+click does from Select or Move.
    fn pick_face_at(&mut self, index: usize, rect: Rect, pos: Pos2) {
        let Some(cam) = self.panes.get(index).map(|p| p.camera) else { return };
        let (origin, dir) = cam.ray(dvec(pos - rect.min), dvec(rect.size()));
        let Some((id, face, _)) = self.pick_face(origin, dir, false) else { return };
        self.session.selection.clear();
        self.run_action("tool.face");
        self.session.face_selection = BTreeSet::from([(id, face)]);
        self.session.active_face = Some((id, face));
        self.mark_changed();
    }

    /// Swaps a lone selected node for the group or entity it belongs to, or with click_groups for the part under the pointer; false when there is none.
    fn double_click_select(&mut self, index: usize, rect: Rect, pos: Pos2) -> bool {
        if self.session.select_mode != mapcraft_engine::SelectMode::Groups {
            return false;
        }
        let mut ids = self.session.selection.iter();
        let (Some(id), None) = (ids.next(), ids.next()) else { return false };
        let pick = if self.session.click_groups {
            let Some(cam) = self.panes.get(index).map(|p| p.camera) else { return false };
            let (origin, dir) = cam.ray(dvec(pos - rect.min), dvec(rect.size()));
            self.view_hits(index, rect, origin, dir).first().map(|(h, _)| *h).filter(|h| h != id)
        } else {
            mapcraft_engine::whole_object(&self.session.map, *id)
        };
        let Some(pick) = pick else { return false };
        self.session.selection = BTreeSet::from([pick]);
        true
    }

    fn click(&mut self, index: usize, rect: Rect, pos: Pos2, additive: bool) {
        let Some(cam) = self.panes.get(index).map(|p| p.camera) else { return };
        if self.tool == Tool::Block && self.plugin_shape.is_some() {
            if let Some(p) = self.placement_at(index, rect, pos) {
                self.place_plugin_shape(p);
            }
            return;
        }
        if self.path_click(index, rect, pos, additive) {
            return;
        }
        if self.tool == Tool::Vertex && self.vertex_click(index, rect, pos, additive) {
            self.mark_changed();
            return;
        }
        let size = dvec(rect.size());
        let (origin, dir) = cam.ray(dvec(pos - rect.min), size);
        match self.tool {
            Tool::Select | Tool::Move | Tool::Extrude | Tool::Rotate | Tool::Scale | Tool::Block | Tool::Vertex => {
                // Clicking the same spot again steps to the next object behind (drill select).
                let mut targets = BTreeSet::new();
                let hits: Vec<NodeId> =
                    self.view_hits(index, rect, origin, dir).into_iter().map(|(id, _)| id).filter(|id| targets.insert(self.session.pick(*id))).collect();
                let again = self.last_click.is_some_and(|(v, p)| v == index && p.distance(pos) < 4.0);
                let current = hits.iter().position(|h| {
                    let t = self.session.pick(*h);
                    self.session.selection.len() == 1 && self.session.selection.contains(&t)
                });
                let i = match current {
                    Some(c) if again && !additive && !hits.is_empty() => (c + 1) % hits.len(),
                    _ => 0,
                };
                self.last_click = Some((index, pos));
                if self.tool == Tool::Extrude {
                    self.session.face_selection.clear();
                }
                self.session.click(hits.get(i).copied(), additive);
                let prop = hits.get(i).copied().filter(|h| !additive && self.session.selection.len() == 1 && self.session.selection.contains(h));
                self.picked_mesh = prop.filter(|h| self.editable_children(*h)).and_then(|h| Some((h, self.pick_mesh(h, origin, dir)?)));
                self.sync_mesh_frame();
                self.mark_changed();
            }
            Tool::Sculpt => match self.sculpt_hit(index, rect, pos) {
                Some((p, _)) => {
                    self.session.end_coalesce();
                    if let Err(e) = self.dab(&[p], p, 0.05, additive) {
                        self.status = e;
                    }
                    self.session.end_coalesce();
                }
                None => self.status = self.nothing_to_sculpt(),
            },
            Tool::Face => {
                let hit = self.pick_face(origin, dir, false).map(|(id, f, _)| (id, f));
                if !additive {
                    self.session.face_selection.clear();
                }
                if let Some(h) = hit
                    && !self.session.face_selection.remove(&h)
                {
                    self.session.face_selection.insert(h);
                    self.session.active_face = Some(h);
                }
                self.mark_changed();
            }
            Tool::Entity => {
                let Some(point) = self.entity_spot(index, rect, pos) else { return };
                let class = self.entity_class.clone();
                if let Err(e) = self.session.create_point_entity(&class, point, self.new_entity_keys()) {
                    self.status = e.to_string();
                }
                self.mark_changed();
            }
            Tool::Clip => {
                // Clicking again in the 2D view that drew the line starts a new line; a third point elsewhere tilts the cut.
                if self.clip_points.len() >= 3 || (self.clip_points.len() == 2 && cam.is_2d() && self.clip_view == Some(index)) {
                    self.clip_points.clear();
                }
                if let Some((p, t)) = self.clip_point(index, rect, pos) {
                    if let [a, b] = self.clip_points[..]
                        && (b - a).cross(p - a).length() < 1e-6
                    {
                        self.status = "That point lines up with the other two; put the third off their line to tilt the cut".into();
                        return;
                    }
                    if self.clip_points.is_empty() {
                        self.clip_view_axis = Some(t);
                        self.clip_view = Some(index);
                    }
                    self.clip_points.push(p);
                    self.choose_clip_side();
                }
            }
            Tool::Path => {}
            Tool::Measure => self.ruler_click(index, rect, pos),
        }
    }

    fn begin_drag(&mut self, index: usize, rect: Rect, pos: Pos2, mods: egui::Modifiers) {
        let Some(cam) = self.panes.get(index).map(|p| p.camera) else { return };
        let size = dvec(rect.size());
        // Off the picked faces Ctrl+Alt+Shift still transfers the material.
        if self.tool == Tool::Face && self.extrude_wanted(mods) && self.begin_extrude(index, rect, pos, mods) {
            return;
        }
        if !cam.is_2d()
            && let Some((last, mode)) = self.transfer_mode(mods)
        {
            self.session.end_coalesce();
            self.status = mode.label().into();
            self.drag = Drag::Transfer { view: index, mode, last, done: BTreeSet::new() };
            self.transfer_drag(index, rect, pos);
            return;
        }
        if self.begin_path_drag(index, rect, pos, mods) {
            return;
        }
        if self.extrude_wanted(mods) && self.begin_extrude(index, rect, pos, mods) {
            return;
        }
        if self.tool == Tool::Rotate {
            self.begin_rotate(index, rect, pos);
            return;
        }
        if self.tool == Tool::Block && self.plugin_shape.is_some() {
            return;
        }
        if self.tool == Tool::Clip {
            if let Some(point) = self.clip_handle_at(index, rect, pos) {
                self.drag = Drag::ClipPoint { view: index, point };
                return;
            }
            if let Some((p, t)) = self.clip_point(index, rect, pos) {
                self.clip_points = vec![p, p];
                self.clip_view_axis = Some(t);
                self.clip_view = Some(index);
                self.drag = Drag::Clip { view: index };
            }
            return;
        }
        if self.tool == Tool::Sculpt {
            match self.sculpt_hit(index, rect, pos) {
                Some((p, _)) => {
                    self.session.end_coalesce();
                    let result = self.dab(&[p], p, 1.0 / 60.0, mods.command);
                    if let Err(e) = &result {
                        self.status = e.clone();
                    }
                    self.drag =
                        Drag::Sculpt { view: index, level: p, last: std::time::Instant::now(), from: Some(p), refused: result.is_err(), invert: mods.command };
                }
                None => self.status = self.nothing_to_sculpt(),
            }
            return;
        }
        if self.tool == Tool::Vertex {
            self.begin_vertex_drag(index, rect, pos, mods);
            return;
        }
        if !cam.is_2d() {
            if self.tool == Tool::Scale && self.begin_scale(index, rect, pos) {
                return;
            }
            if self.tool == Tool::Block {
                self.begin_block_3d(index, rect, pos);
                return;
            }
            let arrow = self.gizmo(index, rect).into_iter().find(|(_, a, b, _)| segment_distance(pos, *a, *b) < 6.0);
            if let (Some((axis, ..)), Some(b)) = (arrow, self.selection_bounds()) {
                let (origin, dir) = cam.ray(dvec(pos - rect.min), size);
                let center = self.pivot().unwrap_or(b.center());
                if let Some(start) = closest_on_axis(center, axis, origin, dir) {
                    // Along a tilted axis the grid counts steps traveled, as no side of the box lies square to it.
                    let base = if axis.abs().max_element() > 1.0 - 1e-9 { b.min.dot(axis) } else { 0.0 };
                    self.drag = Drag::Axis { view: index, axis, center, start, base, applied: 0.0, clone: mods.command };
                }
                return;
            }
        }
        match self.tool {
            Tool::Select | Tool::Move | Tool::Scale => {
                if let Some(entity) = self.origin_handle_at(index, rect, pos) {
                    self.drag = Drag::Origin { view: index, entity };
                    return;
                }
                if let Some((handle, _)) = self.handle_rects(index, rect).into_iter().find(|(_, r)| r.expand(3.0).contains(pos))
                    && let Some(b) = self.selection_bounds()
                {
                    let models = if self.tool == Tool::Scale { self.selected_models() } else { Vec::new() };
                    self.drag = Drag::Resize { view: index, handle, bounds: b, applied: b, models };
                    return;
                }
                let (origin, dir) = cam.ray(dvec(pos - rect.min), size);
                let hits = self.view_hits(index, rect, origin, dir);
                let selected = self.moving_nodes();
                // The selection under the pointer drags even when something else is nearer the camera.
                let grabbed = hits.iter().find(|(id, _)| selected.contains(id)).copied();
                if self.tool == Tool::Select && !cam.is_2d() && grabbed.is_none() {
                    self.begin_block_3d(index, rect, pos);
                    return;
                }
                match grabbed.or(hits.first().copied()) {
                    Some((first, t)) => {
                        if grabbed.is_none() {
                            self.session.selection = BTreeSet::from([self.session.pick(first)]);
                            self.mark_changed();
                        }
                        let start = if cam.is_2d() { cam.plane_point(dvec(pos - rect.min), size) } else { origin + dir * t };
                        let moving = self.moving_nodes();
                        let press = dvec(pos - rect.min);
                        let nearest = self
                            .snap_candidates(&BTreeSet::new())
                            .iter()
                            .filter(|(id, _)| moving.contains(id))
                            .filter_map(|(_, v)| Some(((cam.project(*v, size)? - press).length(), *v)))
                            .min_by(|a, b| a.0.total_cmp(&b.0))
                            .map(|(_, v)| v);
                        let anchor = nearest.or(self.selection_bounds().map(|b| b.min)).unwrap_or(start);
                        if !cam.is_2d() {
                            let vertical = mods.shift || mods.alt;
                            if !vertical && self.begin_surface_drag(index, pos, mods.command) {
                                return;
                            }
                            self.drag = Drag::Move3d { view: index, start, anchor, applied: DVec3::ZERO, level: 0.0, clone: mods.command, vertical };
                            return;
                        }
                        // Only the in-view part of the anchor moves with the cursor.
                        let (_, _, d) = cam.view.axes();
                        let anchor = anchor - d * (anchor - start).dot(d);
                        self.drag = Drag::Move { view: index, start, anchor, applied: DVec3::ZERO, clone: mods.command };
                    }
                    None if cam.is_2d() => self.drag = Drag::Marquee { view: index, start: pos },
                    None => {}
                }
            }
            Tool::Block => {
                if let Some(p) = self.snapped_plane_point(index, pos, rect) {
                    self.drag = Drag::Block { view: index, start: p, end: p };
                }
            }
            Tool::Entity | Tool::Clip | Tool::Face | Tool::Extrude | Tool::Rotate | Tool::Sculpt | Tool::Vertex | Tool::Path | Tool::Measure => {}
        }
    }

    /// Follows the pointer in a drag; Shift, or Alt where it means nothing else, moves 3D view handles and the selection up and down.
    fn update_drag(&mut self, index: usize, rect: Rect, pos: Pos2, mods: egui::Modifiers) {
        let vertical = mods.shift || mods.alt;
        let Some(cam) = self.panes.get(index).map(|p| p.camera) else { return };
        let size = dvec(rect.size());
        let g = self.session.grid;
        let (r, u, _) = cam.view.axes();
        let cursor = cam.plane_point(dvec(pos - rect.min), size);
        let on_grid = self.prefs.get().view.snap_grid;
        match self.drag.clone() {
            Drag::Extrude { view, .. } if view == index => self.update_extrude(index, rect, pos),
            Drag::Block3d { view, .. } if view == index => self.update_block_3d(index, rect, pos, vertical),
            Drag::Clip { view } if view == index => {
                if let Some(p) = self.clip_drag_point(index, rect, pos)
                    && let Some(end) = self.clip_points.get_mut(1)
                {
                    *end = p;
                    self.choose_clip_side();
                }
            }
            Drag::ClipPoint { view, point } if view == index => {
                let old = self.clip_points.get(point).copied();
                let moved = if cam.is_2d() {
                    // Points keep their depth, so a point placed in another view stays put along this one.
                    let depth = cam.view.axes().2.abs().max_position();
                    self.snapped_plane_point(index, pos, rect).zip(old).map(|(mut p, old)| {
                        p[depth] = old[depth];
                        p
                    })
                } else {
                    self.clip_point(index, rect, pos).map(|(p, _)| p)
                };
                if let (Some(p), Some(slot)) = (moved, self.clip_points.get_mut(point)) {
                    *slot = p;
                    self.choose_clip_side();
                }
            }
            Drag::Rotate { view, .. } if view == index => self.update_rotate(index, rect, pos),
            Drag::Transfer { view, .. } if view == index => self.transfer_drag(index, rect, pos),
            // Alt on a path point pulls out its handles.
            Drag::Path { view, .. } if view == index => self.update_path_drag(index, rect, pos, mods.shift),
            Drag::Origin { view, entity } if view == index => {
                let Some(old) = self.session.map.get(entity).and_then(|n| n.kind.entity()).and_then(|e| e.origin()) else { return };
                let d = cam.view.axes().2;
                let (p, caught) = self.snap_point(index, rect, cursor + d * old.dot(d), &BTreeSet::new(), &[]);
                self.snap_mark = Some((index, p, caught));
                if let Err(e) = self.session.set_origins(&[entity], Some(p), Some("drag-origin")) {
                    self.status = e.to_string();
                }
                self.mark_changed();
            }
            Drag::Scale { view, .. } if view == index => self.update_scale(index, rect, pos),
            Drag::Move { view, start, anchor, applied, clone } if view == index => {
                let moving = self.moving_nodes();
                let (snapped, caught) = self.snap_point(index, rect, anchor + (cursor - start), &moving, &[]);
                self.snap_mark = Some((index, snapped, caught));
                let total = snapped - anchor;
                let step = total - applied;
                if step.length_squared() > 1e-12 {
                    self.clone_once(clone);
                    if let Err(e) = self.session.translate_selection(step, Some("drag-move")) {
                        self.status = e.to_string();
                    }
                    self.drag = Drag::Move { view, start, anchor, applied: total, clone: false };
                    self.mark_changed();
                }
            }
            Drag::Move3d { view, start, anchor, applied, level, clone, vertical: was } if view == index => {
                let (origin, dir) = cam.ray(dvec(pos - rect.min), size);
                let at = start + DVec3::new(applied.x, applied.y, level);
                let raw = if vertical {
                    let Some(t) = closest_on_axis(at, DVec3::Z, origin, dir) else { return };
                    DVec3::new(applied.x, applied.y, level + t)
                } else {
                    let t = (at.z - origin.z) / dir.z;
                    if dir.z.abs() < 1e-9 || t <= 0.0 {
                        return;
                    }
                    let p = origin + dir * t;
                    DVec3::new(p.x - start.x, p.y - start.y, level)
                };
                if vertical != was {
                    // Taking up the pointer's offset keeps the selection still when the modifier changes.
                    self.drag = Drag::Move3d { view, start: start + raw - applied, anchor, applied, level: applied.z, clone, vertical };
                    return;
                }
                let snap_to = |k: usize| if on_grid { ((anchor[k] + raw[k]) / g).round() * g - anchor[k] } else { raw[k] };
                let on_level = if vertical { DVec3::new(applied.x, applied.y, snap_to(2)) } else { DVec3::new(snap_to(0), snap_to(1), level) };
                let moving = self.moving_nodes();
                let (landed, caught) = self.land_3d(index, rect, anchor + raw, anchor + on_level, &moving, &[]);
                let total = if vertical { DVec3::new(applied.x, applied.y, landed.z - anchor.z) } else { landed - anchor };
                let level = if vertical { total.z } else { level };
                self.snap_mark = Some((index, landed, caught));
                if (total - applied).length_squared() > 1e-12 {
                    self.clone_once(clone);
                    if let Err(e) = self.session.translate_selection(total - applied, Some("drag-move")) {
                        self.status = e.to_string();
                    }
                    self.drag = Drag::Move3d { view, start, anchor, applied: total, level, clone: false, vertical };
                    self.mark_changed();
                }
            }
            Drag::Resize { view, handle, bounds, applied, models } if view == index => {
                let moving = self.moving_nodes();
                let (p, caught) = self.snap_point(index, rect, cursor, &moving, &[]);
                self.snap_mark = Some((index, p, caught));
                let mut target = bounds;
                for (axis, side) in [(r, handle.0), (u, handle.1)] {
                    let i = axis.abs().max_position();
                    let v = p.dot(axis.abs());
                    match side {
                        1 => target.max[i] = v.max(target.min[i] + g),
                        -1 => target.min[i] = v.min(target.max[i] - g),
                        _ => {}
                    }
                }
                if target != applied {
                    self.stretch_selection(DMat3::IDENTITY, &bounds, &applied, &target, &models, "Resize", "drag-resize");
                    self.drag = Drag::Resize { view, handle, bounds, applied: target, models };
                    self.mark_changed();
                }
            }
            Drag::Vertex { view, originals, start, anchor, applied } if view == index => {
                let (snapped, caught) = if self.vertex.mode == HandleKind::Vertex {
                    let dragged: Vec<DVec3> = originals.iter().flat_map(|(_, c)| c.iter().map(|o| *o + applied)).collect();
                    self.snap_point(index, rect, anchor + (cursor - start), &BTreeSet::new(), &dragged)
                } else {
                    // Edges and faces snap how far they travel, so corners that start on the grid stay on it.
                    let step = |x: f64| if on_grid { (x / g).round() * g } else { x };
                    let d = cursor - start;
                    (anchor + r * step(d.dot(r)) + u * step(d.dot(u)), false)
                };
                self.snap_mark = Some((index, snapped, caught));
                let total = snapped - anchor;
                if (total - applied).length_squared() > 1e-12 && self.drag_corners(&originals, applied, total) {
                    self.drag = Drag::Vertex { view, originals, start, anchor, applied: total };
                }
            }
            Drag::Vertex3d { view, originals, anchor, applied, level } if view == index => {
                let (origin, dir) = cam.ray(dvec(pos - rect.min), size);
                let relative = self.vertex.mode != HandleKind::Vertex;
                let snap_to = |x: f64, from: f64| match (on_grid, relative) {
                    (false, _) => x,
                    (true, false) => (x / g).round() * g,
                    (true, true) => from + ((x - from) / g).round() * g,
                };
                let at = anchor + DVec3::new(applied.x, applied.y, level);
                let raw = if vertical {
                    let Some(t) = closest_on_axis(at, DVec3::Z, origin, dir) else { return };
                    DVec3::new(at.x, at.y, at.z + t)
                } else {
                    let t = (at.z - origin.z) / dir.z;
                    if dir.z.abs() < 1e-9 || t <= 0.0 {
                        return;
                    }
                    let p = origin + dir * t;
                    DVec3::new(p.x, p.y, at.z)
                };
                let on_level = if vertical {
                    DVec3::new(at.x, at.y, snap_to(raw.z, anchor.z))
                } else {
                    DVec3::new(snap_to(raw.x, anchor.x), snap_to(raw.y, anchor.y), at.z)
                };
                let (landed, caught) = if relative {
                    (on_level, false)
                } else {
                    let dragged: Vec<DVec3> = originals.iter().flat_map(|(_, c)| c.iter().map(|o| *o + applied)).collect();
                    self.land_3d(index, rect, raw, on_level, &BTreeSet::new(), &dragged)
                };
                let target = if vertical { DVec3::new(at.x, at.y, landed.z) } else { landed };
                let level = if vertical { target.z - anchor.z } else { level };
                self.snap_mark = Some((index, landed, caught));
                let total = target - anchor;
                if (total - applied).length_squared() > 1e-12 && self.drag_corners(&originals, applied, total) {
                    self.drag = Drag::Vertex3d { view, originals, anchor, applied: total, level };
                }
            }
            Drag::Axis { view, axis, center, start, base, applied, clone } if view == index => {
                let (origin, dir) = cam.ray(dvec(pos - rect.min), size);
                let Some(t) = closest_on_axis(center, axis, origin, dir) else { return };
                let total = if self.prefs.get().view.snap_grid { ((base + t - start) / g).round() * g - base } else { t - start };
                if total != applied {
                    self.clone_once(clone);
                    if let Err(e) = self.session.translate_selection(axis * (total - applied), Some("drag-move")) {
                        self.status = e.to_string();
                    }
                    self.drag = Drag::Axis { view, axis, center, start, base, applied: total, clone: false };
                    self.mark_changed();
                }
            }
            Drag::Block { view, start, .. } if view == index => {
                if let Some(end) = self.snapped_plane_point(index, pos, rect) {
                    self.drag = Drag::Block { view, start, end };
                }
            }
            _ => {}
        }
    }

    /// Copies the selection in place as the first step of a Ctrl drag, so undo takes the copy and its move together.
    fn clone_once(&mut self, now: bool) {
        if now && let Err(e) = self.session.duplicate_selection(DVec3::ZERO, Some("drag-move")) {
            self.status = e.to_string();
        }
    }

    fn end_drag(&mut self, index: usize, rect: Rect, pos: Pos2) {
        let size = dvec(rect.size());
        self.snap_mark = None;
        let dragged = self.drag.clone();
        match std::mem::take(&mut self.drag) {
            Drag::Marquee { view, start } if view == index => {
                let Some(cam) = self.panes.get(index).map(|p| p.camera) else { return };
                let (a, b) = (cam.plane_point(dvec(start - rect.min), size), cam.plane_point(dvec(pos - rect.min), size));
                let (r, u, _) = cam.view.axes();
                let (h0, h1) = (a.dot(r).min(b.dot(r)), a.dot(r).max(b.dot(r)));
                let (v0, v1) = (a.dot(u).min(b.dot(u)), a.dot(u).max(b.dot(u)));
                let editable = self.view_map().editable_nodes();
                let mut picked = BTreeSet::new();
                for (id, _) in self.view_map().nodes() {
                    if !editable.contains(&id) {
                        continue;
                    }
                    let Some(bb) = self.leaf_bounds(id) else { continue };
                    let (bh0, bh1) = (bb.min.dot(r).min(bb.max.dot(r)), bb.min.dot(r).max(bb.max.dot(r)));
                    let (bv0, bv1) = (bb.min.dot(u).min(bb.max.dot(u)), bb.min.dot(u).max(bb.max.dot(u)));
                    if bh0 >= h0 && bh1 <= h1 && bv0 >= v0 && bv1 <= v1 {
                        picked.insert(self.session.pick(self.owner(id)));
                    }
                }
                self.session.selection = picked;
                self.mark_changed();
            }
            Drag::ComponentBox { view, start, add, remove } if view == index => self.box_select_components(index, rect, start, pos, add, remove),
            Drag::Move { .. }
            | Drag::Move3d { .. }
            | Drag::Resize { .. }
            | Drag::Vertex { .. }
            | Drag::Vertex3d { .. }
            | Drag::Axis { .. }
            | Drag::Rotate { .. }
            | Drag::Scale { .. }
            | Drag::Path { .. }
            | Drag::Transfer { .. }
            | Drag::Origin { .. } => self.session.end_coalesce(),
            d @ Drag::Extrude { .. } => self.end_extrude(d),
            Drag::Block3d { .. } => {
                if let Some(b) = self.block_3d_box_of(&dragged) {
                    self.draw_block(b);
                }
            }
            Drag::Sculpt { .. } => self.session.end_coalesce(),
            Drag::Clip { .. } => {
                if let [a, b] = self.clip_points[..]
                    && a.distance(b) < 1e-6
                {
                    self.clip_points.truncate(1);
                }
            }
            Drag::Block { start, end, .. } => {
                let b = self.block_box(start, end);
                if b.size().min_element() > 0.0 {
                    self.draw_block(b);
                }
            }
            _ => {}
        }
    }

    /// Makes the Block tool's shape filling `b`, as a brush entity of the picked class when there is one.
    fn draw_block(&mut self, b: Aabb) {
        let made = match self.block_class.clone() {
            Some(class) => {
                let keys = self.project.game.class(&class).map(|c| mapcraft_engine::class_defaults(&c)).unwrap_or_default();
                self.session.create_brush_entity(self.shape, b, &class, keys).map(|_| ())
            }
            None => self.session.create_shape(self.shape, b).map(|_| ()),
        };
        match made {
            Ok(()) => self.last_box = b,
            Err(e) => self.status = e.to_string(),
        }
        self.mark_changed();
    }

    /// Arrow keys move the selection a grid step the way they point in the view; Shift moves it one unit and Ctrl moves a copy.
    fn nudge(&mut self, ui: &egui::Ui, index: usize) {
        let Some(cam) = self.panes.get(index).map(|p| p.camera) else { return };
        let mods = ui.input(|i| i.modifiers);
        let (r, u) = if cam.is_2d() {
            let (r, u, _) = cam.view.axes();
            (r, u)
        } else {
            nudge_axes_3d(&cam, mods.alt)
        };
        let g = if mods.shift { 1.0 } else { self.session.grid };
        let mut d = DVec3::ZERO;
        ui.input(|i| {
            if i.key_pressed(egui::Key::ArrowLeft) {
                d -= r * g;
            }
            if i.key_pressed(egui::Key::ArrowRight) {
                d += r * g;
            }
            if i.key_pressed(egui::Key::ArrowUp) {
                d += u * g;
            }
            if i.key_pressed(egui::Key::ArrowDown) {
                d -= u * g;
            }
        });
        if d != DVec3::ZERO && self.tool == Tool::Vertex && !self.vertex.selected.is_empty() {
            self.nudge_components(d);
        } else if d != DVec3::ZERO && !self.session.selection.is_empty() {
            let moved = if mods.command {
                let copied = self.session.duplicate_selection(DVec3::ZERO, Some("clone-nudge"));
                let moved = copied.and_then(|()| self.session.translate_selection(d, Some("clone-nudge")));
                self.session.end_coalesce();
                moved
            } else {
                self.session.translate_selection(d, Some("nudge"))
            };
            if let Err(e) = moved {
                self.status = e.to_string();
            }
            self.mark_changed();
        }
    }

    /// Hold the right mouse button to look around (WASD moves, Q/E go down/up, Shift is faster), or Alt and it to orbit. The middle button pans, or orbits a view that looks straight down an axis.
    fn fly(&mut self, ui: &egui::Ui, index: usize, response: &egui::Response) {
        let speed = self.prefs.get().view.fly_speed;
        let turn_away = response.drag_started_by(egui::PointerButton::Middle) && self.panes.get(index).is_some_and(|p| along_axis(&p.camera));
        if turn_away || response.drag_started_by(egui::PointerButton::Secondary) && ui.input(|i| i.modifiers.alt) {
            self.orbit = self.orbit_pivot(ui, index, response).map(|p| (index, p));
        }
        let turning = [egui::PointerButton::Secondary, egui::PointerButton::Middle].iter().any(|b| response.dragged_by(*b));
        if !turning && self.orbit.is_some_and(|(v, _)| v == index) {
            self.orbit = None;
        }
        let pivot = self.orbit.filter(|(v, _)| *v == index).map(|(_, p)| p);
        let looking = response.dragged_by(egui::PointerButton::Secondary);
        self.looking |= looking;
        let d = if looking && self.mouse_lock.is_some() { response.drag_motion() * self.mouse_ratio } else { response.drag_delta() };
        let Some(pane) = self.panes.get_mut(index) else { return };
        let cam = &mut pane.camera;
        if let Some(pivot) = pivot {
            let scroll = ui.input(|i| i.smooth_scroll_delta.y);
            let yaw = -f64::from(d.x) * 0.25;
            let pitch = (cam.pitch - f64::from(d.y) * 0.25).clamp(-89.0, 89.0) - cam.pitch;
            // Turning the camera and its offset together keeps the pivot under the pointer.
            let turn = DQuat::from_rotation_z(yaw.to_radians()) * DQuat::from_axis_angle(cam.right(), pitch.to_radians());
            let off = turn * (cam.position - pivot);
            let dist = (off.length() * (-f64::from(scroll) / 250.0).exp()).max(32.0);
            cam.position = pivot + off.normalize_or_zero() * dist;
            cam.yaw += yaw;
            cam.pitch += pitch;
            return;
        }
        if looking {
            cam.yaw -= f64::from(d.x) * 0.25;
            cam.pitch = (cam.pitch - f64::from(d.y) * 0.25).clamp(-89.0, 89.0);
            let dt = f64::from(ui.input(|i| i.stable_dt)).min(0.1);
            let fast = if ui.input(|i| i.modifiers.shift) { 3.0 } else { 1.0 };
            let (f, r) = (cam.forward(), cam.right());
            let mut v = DVec3::ZERO;
            ui.input(|i| {
                for (key, dir) in
                    [(egui::Key::W, f), (egui::Key::S, -f), (egui::Key::D, r), (egui::Key::A, -r), (egui::Key::E, DVec3::Z), (egui::Key::Q, -DVec3::Z)]
                {
                    if i.key_down(key) {
                        v += dir;
                    }
                }
            });
            cam.position += v * speed * fast * dt;
            ui.ctx().request_repaint();
        }
        if response.dragged_by(egui::PointerButton::Middle) {
            let (r, up) = (cam.right(), cam.right().cross(cam.forward()));
            cam.position += (-r * f64::from(d.x) + up * f64::from(d.y)) * 2.0;
        }
        let scroll = ui.input(|i| i.smooth_scroll_delta.y);
        // Shift turns the wheel into a sideways scroll, and Shift is held for flying fast.
        let fly_scroll = ui.input(|i| if i.smooth_scroll_delta.y != 0.0 { i.smooth_scroll_delta.y } else { i.smooth_scroll_delta.x });
        if fly_scroll != 0.0 && looking {
            let speed = fly_speed_scrolled(speed, fly_scroll);
            self.prefs.update(|p| p.view.fly_speed = speed);
            self.status = format!("Fly speed {speed:.0} units/s");
            self.fly_speed_changed = Some((index, std::time::Instant::now()));
        } else if scroll != 0.0 && response.hovered() {
            cam.position += cam.forward() * f64::from(scroll) * 2.0;
        }
    }

    /// Hides the mouse and holds it where it is while the 3D view turns with it, so looking around never stops at the edge of the screen.
    pub(crate) fn lock_mouse(&mut self, ctx: &egui::Context) {
        let (at, moved, motion, focused) = ctx.input(|i| (i.pointer.interact_pos(), i.pointer.delta().length(), i.pointer.motion(), i.focused));
        // Without raw motion, as over a remote desktop, a locked mouse would turn nothing.
        let looking = std::mem::take(&mut self.looking) && focused && motion.is_some();
        let lock = if looking { self.mouse_lock.or(at) } else { None };
        if lock.is_some() != self.mouse_lock.is_some() {
            let grab = if lock.is_some() { egui::CursorGrab::Locked } else { egui::CursorGrab::None };
            ctx.send_viewport_cmd(egui::ViewportCommand::CursorGrab(grab));
        }
        let raw = motion.map_or(0.0, egui::Vec2::length);
        if let Some(at) = lock {
            ctx.set_cursor_icon(egui::CursorIcon::None);
            // X11 cannot lock the mouse, so it is put back every frame.
            if cfg!(target_os = "linux") {
                ctx.send_viewport_cmd(egui::ViewportCommand::CursorPosition(at));
            }
        } else if self.mouse_lock.is_none() && moved > 0.0 && raw > 0.0 {
            self.mouse_ratio += ((moved / raw).clamp(0.05, 20.0) - self.mouse_ratio) * 0.1;
        }
        self.mouse_lock = lock;
    }

    /// Where the pointer is in view `index`: on the view plane in 2D, on the face or ground under it in 3D, where `skip` nodes are no face.
    pub(crate) fn paste_point(&self, index: usize, rect: Rect, pos: Pos2, skip: &BTreeSet<NodeId>) -> Option<DVec3> {
        let cam = self.panes.get(index)?.camera;
        let (at, size) = (dvec(pos - rect.min), dvec(rect.size()));
        if cam.is_2d() {
            return Some(cam.plane_point(at, size));
        }
        let (origin, dir) = cam.ray(at, size);
        let ground = || Some(-origin.z / dir.z).filter(|t| *t > 0.0 && *t < 16384.0).unwrap_or(1024.0);
        let hit = self.pick_all(origin, dir, true, &|_| 0.0).into_iter().find(|(id, _)| !skip.contains(id));
        Some(origin + dir * hit.map_or_else(ground, |(_, t)| t))
    }

    /// Carries the Move to Pointer preview under the pointer; a click sets the selection down there and a right click leaves it be.
    fn reposition_input(&mut self, hovered: bool, response: &egui::Response) {
        if response.secondary_clicked() {
            self.reposition = None;
        } else if response.clicked() || response.drag_stopped_by(egui::PointerButton::Primary) {
            self.end_reposition();
        } else if hovered && let Some(shift) = self.selection_bounds().and_then(|b| self.pointer_shift(b, &self.moving_nodes())) {
            self.reposition = Some(shift);
        }
    }

    /// Starts carrying a preview of the selection under the pointer, or sets the selection down where the preview is.
    pub(crate) fn toggle_reposition(&mut self) {
        if self.reposition.is_some() {
            self.end_reposition();
        } else if self.session.selection.is_empty() {
            self.status = "Select something to move to the pointer".into();
        } else if matches!(self.drag, Drag::None) {
            self.reposition = Some(DVec3::ZERO);
            self.status = format!("Click or press {} again to set it down, Escape to leave it", self.chord("tools.move_to_pointer"));
        }
    }

    fn end_reposition(&mut self) {
        let Some(shift) = self.reposition.take().filter(|s| s.length_squared() > 1e-12) else { return };
        if let Err(e) = self.session.translate_selection(shift, None) {
            self.status = e.to_string();
        }
        self.mark_changed();
    }

    /// What an orbit in view `index` turns about: the surface under the press, else a point ahead.
    fn orbit_pivot(&self, ui: &egui::Ui, index: usize, response: &egui::Response) -> Option<DVec3> {
        let cam = self.panes.get(index)?.camera;
        let press = ui.input(|i| i.pointer.press_origin()).unwrap_or(response.rect.center());
        let (origin, dir) = cam.ray(dvec(press - response.rect.min), dvec(response.rect.size()));
        Some(origin + dir * self.pick(origin, dir, true).map_or(1024.0, |(_, t)| t))
    }
}

/// The fly speed after scrolling while flying, as Godot's freelook does; the range matches Preferences.
fn nearest_axis(v: DVec3) -> DVec3 {
    let flat = DVec3::new(v.x, v.y, 0.0);
    if flat.x.abs() >= flat.y.abs() { DVec3::X * flat.x.signum() } else { DVec3::Y * flat.y.signum() }
}

/// Whether a 3D view looks straight down a world axis, as a click on the axes in its corner leaves it; that stops 0.1 degrees short of vertical.
fn along_axis(cam: &mapcraft_render::Camera) -> bool {
    cam.forward().abs().max_element() > 0.999_995
}

/// The axes nearest the 3D view's right and up: up raises under a level camera and runs along the ground under a steep one, swapped by `other`.
fn nudge_axes_3d(cam: &mapcraft_render::Camera, other: bool) -> (DVec3, DVec3) {
    let (right, forward) = (cam.right(), cam.forward());
    let level = cam.pitch.abs() < 45.0;
    let up = match (level, other) {
        (true, false) | (false, true) => DVec3::Z,
        (true, true) => nearest_axis(forward),
        (false, false) => nearest_axis(right.cross(forward)),
    };
    (nearest_axis(right), up)
}

fn fly_speed_scrolled(speed: f64, scroll: f32) -> f64 {
    (speed * (f64::from(scroll) / 250.0).exp()).clamp(16.0, 8192.0)
}

/// The uniform factor a stretch from box `from` to box `to` scales models by: its largest axis change.
pub(crate) fn uniform_stretch(from: &Aabb, to: &Aabb) -> f64 {
    let (a, b) = (from.size(), to.size());
    (0..3).filter(|i| a[*i] > 1e-9 && b[*i] > 1e-9).map(|i| b[i] / a[i]).max_by(|x, y| x.ln().abs().total_cmp(&y.ln().abs())).unwrap_or(1.0)
}

/// Maps box `from` onto box `to`.
pub(crate) fn box_transform(from: &Aabb, to: &Aabb) -> DMat4 {
    let s = from.size();
    let scale = DVec3::new(
        if s.x.abs() > 1e-9 { to.size().x / s.x } else { 1.0 },
        if s.y.abs() > 1e-9 { to.size().y / s.y } else { 1.0 },
        if s.z.abs() > 1e-9 { to.size().z / s.z } else { 1.0 },
    );
    DMat4::from_translation(to.min) * DMat4::from_scale(scale) * DMat4::from_translation(-from.min)
}

/// Paint dab centers every `step` units from `from` toward `to`, past `from` and at most 64.
fn dabs_along(from: DVec3, to: DVec3, step: f64) -> Vec<DVec3> {
    let d = to - from;
    let count = (d.length() / step).floor().clamp(0.0, 64.0) as usize;
    let dir = d.normalize_or_zero();
    (1..=count).map(|i| from + dir * (step * i as f64)).collect()
}

fn wgpu_filter() -> eframe::wgpu::FilterMode {
    eframe::wgpu::FilterMode::Linear
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arrows_in_the_3d_view_follow_the_screen() {
        let cam = |yaw: f64, pitch: f64| mapcraft_render::Camera { yaw, pitch, ..mapcraft_render::Camera::new(mapcraft_render::View::Perspective) };
        assert_eq!(nudge_axes_3d(&cam(0.0, -20.0), false), (-DVec3::Y, DVec3::Z), "looking along +X from the front, up raises");
        assert_eq!(nudge_axes_3d(&cam(0.0, -20.0), true), (-DVec3::Y, DVec3::X), "and Alt pushes away along the ground");
        assert_eq!(nudge_axes_3d(&cam(100.0, -70.0), false), (DVec3::X, DVec3::Y), "looking down, up runs away along the ground");
        assert_eq!(nudge_axes_3d(&cam(100.0, -70.0), true), (DVec3::X, DVec3::Z), "and Alt raises");
        assert_eq!(nudge_axes_3d(&cam(100.0, 70.0), false), (DVec3::X, -DVec3::Y), "from below, up on screen comes back toward the camera");
    }

    #[test]
    fn scrolling_while_flying_scales_the_speed_within_range() {
        assert!(fly_speed_scrolled(512.0, 50.0) > 512.0);
        assert!(fly_speed_scrolled(512.0, -50.0) < 512.0);
        assert_eq!(fly_speed_scrolled(8000.0, 5000.0), 8192.0);
        assert_eq!(fly_speed_scrolled(20.0, -5000.0), 16.0);
    }

    #[test]
    fn paint_dabs_are_spaced_and_capped() {
        let dabs = dabs_along(DVec3::ZERO, DVec3::new(100.0, 0.0, 0.0), 32.0);
        assert_eq!(dabs, [DVec3::new(32.0, 0.0, 0.0), DVec3::new(64.0, 0.0, 0.0), DVec3::new(96.0, 0.0, 0.0)]);
        assert!(dabs_along(DVec3::ZERO, DVec3::new(10.0, 0.0, 0.0), 32.0).is_empty(), "holding still adds nothing");
        assert_eq!(dabs_along(DVec3::ZERO, DVec3::new(1e6, 0.0, 0.0), 1.0).len(), 64);
        assert!(dabs_along(DVec3::ZERO, DVec3::splat(f64::NAN), 1.0).is_empty());
    }
}
