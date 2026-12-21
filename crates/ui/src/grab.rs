//! Grab, rotate and scale that follow the pointer (Blender's modal transforms), the pivot and axes gizmos use, and where a move in the 3D view lands.

use std::collections::BTreeSet;

use egui::{Color32, Key, Pos2, Rect, Stroke, Vec2};
use mapcraft_geom::{Aabb, DMat3, DMat4, DQuat, DVec3};
use mapcraft_map::{Brush, Group, NodeId, NodeKind};
use mapcraft_render::{Camera, EntityStyle};
use serde::{Deserialize, Serialize};

use crate::app::MapCraftApp;
use crate::measure::units;
use crate::viewport::{AXES, Drag, SNAP_REACH, closest_on_axis, dvec};

/// The coalesce keys of a running transform and of the copy it carries.
const KEY: &str = "grab";
const COPY: &str = "grab-copy";
/// The most corners near the pointer tested for being hidden behind something.
const SIGHT_TESTS: usize = 4;

/// What Rotate and Scale turn and stretch the selection about.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Pivot {
    /// The middle of the selection's box.
    #[default]
    Center,
    /// The selected entity's, prefab's or generated shape's own origin.
    Origin,
    /// The point Place Pivot set.
    Placed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GrabMode {
    Move,
    Rotate,
    Scale,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Lock {
    #[default]
    Free,
    Axis(usize),
    /// Everything but this axis.
    Plane(usize),
}

/// A move, turn or stretch of the selection that follows the pointer until a click or Enter applies it.
#[derive(Clone, Debug)]
pub(crate) struct Grab {
    pub(crate) mode: GrabMode,
    view: usize,
    /// The pointer as the transform began, taken on its first frame.
    start: Option<Pos2>,
    last: Pos2,
    /// The pointer's turn about the pivot on screen, counterclockwise, in radians.
    turned: f64,
    pivot: DVec3,
    /// The selection's own axes.
    frame: DMat3,
    bounds: Aabb,
    /// The selection's size along its own axes.
    own_size: DVec3,
    /// What rests on a surface: the object's origin, else the middle of the selection's underside, and every corner of the selection.
    foot: DVec3,
    corners: Vec<DVec3>,
    lock: Lock,
    /// The lock runs along the selection's own axes instead of the world's.
    local: bool,
    typed: String,
    models: Vec<(NodeId, f64)>,
    /// Moves a copy, which Escape takes away again.
    copy: bool,
    /// A drag, which applies on release.
    drag: bool,
    applied: Option<DMat4>,
    done: String,
}

/// The digits typed so far as a number; a lone sign or point is none yet.
fn number(typed: &str) -> Option<f64> {
    typed.parse::<f64>().ok().filter(|v| v.is_finite())
}

/// Adds typed text to a number, a minus turning its sign over wherever it is typed.
fn type_into(typed: &mut String, text: &str) {
    for c in text.chars() {
        match c {
            '-' if typed.starts_with('-') => {
                typed.remove(0);
            }
            '-' => typed.insert(0, '-'),
            '.' | ',' if !typed.contains('.') => typed.push('.'),
            '0'..='9' if typed.len() < 12 => typed.push(c),
            _ => {}
        }
    }
}

/// The lock after pressing an axis key: the world's axis, then the selection's own, then none, starting from its own when `own` is set.
fn next_lock(lock: Lock, local: bool, pressed: Lock, own: bool) -> (Lock, bool) {
    match (lock == pressed, local == own) {
        (false, _) => (pressed, own),
        (true, true) => (pressed, !own),
        (true, false) => (Lock::Free, own),
    }
}

/// The factor bringing `size` times `f` onto the grid, at least one step of it.
fn grid_factor(size: f64, f: f64, grid: f64) -> f64 {
    if size > 1e-9 && grid > 0.0 { ((size * f / grid).round() * grid).max(grid) / size } else { f }
}

/// `m` applied about `pivot`.
pub(crate) fn about(pivot: DVec3, m: DMat3) -> DMat4 {
    DMat4::from_translation(pivot) * DMat4::from_mat3(m) * DMat4::from_translation(-pivot)
}

fn wrap(a: f64) -> f64 {
    (a + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU) - std::f64::consts::PI
}

/// A brush's own axes: square to its largest face and along that face's longest edge, each named after the world axis it is nearest.
fn brush_frame(b: &Brush) -> Option<DMat3> {
    let solid = b.solid().ok()?;
    let area = |w: &mapcraft_geom::Winding| {
        let first = w.0.first().copied().unwrap_or_default();
        w.0.windows(2).map(|e| (e[0] - first).cross(e[1] - first)).sum::<DVec3>().length()
    };
    let (i, face) = solid.faces.iter().enumerate().filter_map(|(i, w)| Some((i, w.as_ref()?))).max_by(|a, b| area(a.1).total_cmp(&area(b.1)))?;
    let normal = b.faces.get(i)?.plane()?.normal;
    let edges = face.0.iter().zip(face.0.iter().cycle().skip(1)).map(|(a, b)| *b - *a);
    let along = edges.max_by(|a, b| a.length_squared().total_cmp(&b.length_squared()))?.reject_from(normal).try_normalize()?;
    Some(nearest_world(DMat3::from_cols(along, normal.cross(along), normal)))
}

/// The columns of `m` reordered and flipped so each sits as near its world axis as it can.
fn nearest_world(m: DMat3) -> DMat3 {
    const ORDERS: [[usize; 3]; 6] = [[0, 1, 2], [0, 2, 1], [1, 0, 2], [1, 2, 0], [2, 0, 1], [2, 1, 0]];
    let score = |o: &[usize; 3]| (0..3).map(|k| m.col(o[k])[k].abs()).sum::<f64>();
    let order = ORDERS.into_iter().max_by(|a, b| score(a).total_cmp(&score(b))).unwrap_or([0, 1, 2]);
    let axis = |k: usize| m.col(order[k]) * if m.col(order[k])[k] < 0.0 { -1.0 } else { 1.0 };
    let (x, y) = (axis(0), axis(1));
    DMat3::from_cols(x, y, x.cross(y))
}

/// Where the pointer's ray meets the plane through `on` square to `normal`, no farther than the views reach.
fn ray_on_plane(origin: DVec3, dir: DVec3, on: DVec3, normal: DVec3) -> Option<DVec3> {
    let den = dir.dot(normal);
    let t = (on - origin).dot(normal) / den;
    (den.abs() > 1e-9 && t > 0.0 && t < 65536.0).then(|| origin + dir * t)
}

/// Which way displaced ground faces around `at`, from where rays beside it meet the surface, on the side `out` points to.
fn terrain_normal(brush: &Brush, at: DVec3, out: DVec3) -> DVec3 {
    let side = out.any_orthonormal_vector();
    let above = |d: DVec3| {
        let from = at + out * 4.0 + d;
        brush.ray_hit(from, -out).map(|(t, _)| from - out * t)
    };
    let (Some(a), Some(b), Some(c)) = (above(side), above(out.cross(side)), above(-side - out.cross(side))) else { return out };
    let n = (b - a).cross(c - a).normalize_or(out);
    if n.dot(out) < 0.0 { -n } else { n }
}

fn screen(cam: &Camera, rect: Rect, p: DVec3) -> Option<Pos2> {
    cam.project(p, dvec(rect.size())).map(|q| rect.min + Vec2::new(q.x as f32, q.y as f32))
}

impl Grab {
    fn axes(&self) -> DMat3 {
        if self.local { self.frame } else { DMat3::IDENTITY }
    }

    /// The axis a turn runs about: the locked one, else the one the view looks along, or Z in the 3D view.
    fn turn_axis(&self, cam: &Camera) -> DVec3 {
        match self.lock {
            Lock::Axis(i) | Lock::Plane(i) => self.axes().col(i),
            Lock::Free if cam.is_2d() => {
                let (r, u, _) = cam.view.axes();
                r.cross(u)
            }
            Lock::Free => DVec3::Z,
        }
    }

    pub(crate) fn hint(&self) -> String {
        let done = if self.done.is_empty() { "Move the pointer".to_string() } else { self.done.clone() };
        if self.drag {
            return format!("{done}; release to set it down, Esc cancels");
        }
        format!(
            "{done}; X, Y or Z locks an axis, again for its own, Shift+X, Y or Z a plane, type a number, Ctrl flips snapping, click or Enter applies, Esc cancels"
        )
    }

    /// The lock in words, such as ` along its own X`.
    fn lock_words(&self) -> String {
        let own = if self.local { "its own " } else { "" };
        let name = |i: usize| ["X", "Y", "Z"].get(i).copied().unwrap_or("");
        match (self.lock, self.mode) {
            (Lock::Free, _) => String::new(),
            (Lock::Axis(i), GrabMode::Rotate) | (Lock::Plane(i), GrabMode::Rotate) => format!(" about {own}{}", name(i)),
            (Lock::Axis(i), _) => format!(" along {own}{}", name(i)),
            (Lock::Plane(i), _) => format!(" across {own}{}{}", name(usize::from(i == 0)), name(if i == 2 { 1 } else { 2 })),
        }
    }
}

impl MapCraftApp {
    /// The point turns and stretches run about, as the pivot setting asks.
    pub(crate) fn pivot(&self) -> Option<DVec3> {
        let center = self.selection_bounds()?.center();
        Some(match self.prefs.get().view.pivot {
            Pivot::Center => center,
            Pivot::Origin => self.own_origin().unwrap_or(center),
            Pivot::Placed => self.pivot_point.unwrap_or(center),
        })
    }

    /// The origin of the one selected object that has one.
    fn own_origin(&self) -> Option<DVec3> {
        let mut roots = self.session.selection.iter();
        let (Some(id), None) = (roots.next(), roots.next()) else { return None };
        match &self.session.map.get(*id)?.kind {
            NodeKind::Entity(e) => e.origin(),
            NodeKind::Prefab(p) => Some(p.origin),
            NodeKind::Path(p) => p.points.first().map(|q| q.pos),
            NodeKind::Group(Group { generator: Some(g), .. }) => Some(g.origin),
            _ => None,
        }
    }

    /// The axes gizmos show: the selection's own with Local Axes on, else the world's.
    pub(crate) fn gizmo_axes(&self) -> DMat3 {
        if self.prefs.get().view.local_axes { self.own_axes() } else { DMat3::IDENTITY }
    }

    /// The selection's own axes: those one entity, prefab, generated shape or brush is turned to, the world's for anything else.
    pub(crate) fn own_axes(&self) -> DMat3 {
        if self.session.mesh.is_some() {
            return DMat3::IDENTITY;
        }
        self.selected(|s| &mut s.axes, || self.measure_axes().unwrap_or(DMat3::IDENTITY))
    }

    fn measure_axes(&self) -> Option<DMat3> {
        let mut roots = self.session.selection.iter();
        let (Some(id), None) = (roots.next(), roots.next()) else { return None };
        let n = self.session.map.get(*id)?;
        let turned = |angles: DVec3| DMat3::from_mat4(mapcraft_engine::placement(DVec3::ZERO, angles));
        let only_brush = || match n.children[..] {
            [one] => self.session.map.get(one)?.kind.brush().and_then(brush_frame),
            _ => None,
        };
        match &n.kind {
            NodeKind::Brush(b) => brush_frame(b),
            NodeKind::Prefab(p) => Some(turned(p.angles)),
            NodeKind::Group(Group { generator: Some(g), .. }) => Some(turned(g.angles)),
            NodeKind::Entity(e) if n.children.is_empty() => {
                let m = mapcraft_render::entity_transform(e);
                Some(DMat3::from_cols(
                    m.x_axis.truncate().normalize_or(DVec3::X),
                    m.y_axis.truncate().normalize_or(DVec3::Y),
                    m.z_axis.truncate().normalize_or(DVec3::Z),
                ))
            }
            NodeKind::Entity(_) => only_brush(),
            _ => None,
        }
    }

    /// Every corner of what is selected: brush corners, model boxes turned with their model, and entity boxes.
    fn selection_corners(&self) -> Vec<DVec3> {
        let map = self.view_map();
        let corners =
            |min: DVec3, max: DVec3| (0..8).map(move |i| DVec3::new([min.x, max.x][i & 1], [min.y, max.y][(i >> 1) & 1], [min.z, max.z][(i >> 2) & 1]));
        let mut out = Vec::new();
        for id in self.session.selection.iter().flat_map(|id| map.subtree(*id)) {
            match map.get(id).map(|n| (&n.kind, n.children.is_empty())) {
                Some((NodeKind::Brush(b), _)) => out.extend(b.vertices().unwrap_or_default()),
                Some((NodeKind::Entity(e), true)) => match self.project.model(e) {
                    Some(m) => {
                        let at = mapcraft_render::entity_transform(e);
                        out.extend(corners(m.min, m.max).map(|p| at.transform_point3(p)));
                    }
                    None => out.extend(self.leaf_bounds(id).into_iter().flat_map(|b| corners(b.min, b.max))),
                },
                Some((NodeKind::Path(p), _)) => out.extend(p.points.iter().map(|q| q.pos)),
                _ => {}
            }
        }
        out
    }

    /// The selection's box along its own axes, in their space.
    fn own_box(&self) -> Option<Aabb> {
        let inverse = self.own_axes().transpose();
        let measure = || self.selection_corners().into_iter().map(|p| inverse * p).map(|p| Aabb::new(p, p)).reduce(|a, b| a.union(&b));
        self.selected(|s| &mut s.own_box, measure)
    }

    /// The axes gizmos run along and the selection's box in their space.
    pub(crate) fn gizmo_box(&self) -> Option<(DMat3, Aabb)> {
        let axes = self.gizmo_axes();
        let b = if axes.abs_diff_eq(DMat3::IDENTITY, 1e-9) { self.selection_bounds() } else { self.own_box() };
        Some((axes, b?))
    }

    /// Puts the pivot on the corner or surface under the pointer and switches to it.
    pub(crate) fn place_pivot(&mut self) {
        let Some((index, rect, pos)) = self.paste_spot else {
            self.status = "Point at a spot in a view first, then place the pivot with its shortcut or the right click menu".into();
            return;
        };
        let Some(cam) = self.panes.get(index).map(|p| p.camera) else { return };
        let none = BTreeSet::new();
        let Some(mut at) = self.paste_point(index, rect, pos, &none) else { return };
        if cam.is_2d() {
            let depth = cam.view.axes().2.abs();
            if let Some(b) = self.selection_bounds() {
                at += depth * (b.center() - at).dot(depth);
            }
            at = self.snap_point(index, rect, at, &none, &[]).0;
        } else if let Some(corner) = self.corner_near(index, rect, at, SNAP_REACH, &none, &[]) {
            at = corner;
        }
        self.pivot_point = Some(at);
        self.prefs.update(|p| p.view.pivot = Pivot::Placed);
        self.status = format!("Pivot at {} {} {}", units(at.x), units(at.y), units(at.z));
    }

    /// The corner or entity origin nearest `p` on screen, within `reach` of it and in plain sight in a 3D view.
    pub(crate) fn corner_near(&mut self, index: usize, rect: Rect, p: DVec3, reach: f64, moving: &BTreeSet<NodeId>, skip: &[DVec3]) -> Option<DVec3> {
        let cam = self.panes.get(index)?.camera;
        let size = dvec(rect.size());
        let at = cam.project(p, size)?;
        let mut near: Vec<(f64, DVec3)> = self
            .snap_candidates(moving)
            .iter()
            .filter(|(id, v)| !moving.contains(id) && !skip.iter().any(|s| s.distance_squared(*v) < 1e-6))
            .filter_map(|(_, v)| Some(((cam.project(*v, size)? - at).length(), *v)))
            .filter(|(d, _)| *d < reach)
            .collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        near.into_iter().take(SIGHT_TESTS).map(|(_, v)| v).find(|v| {
            let to = *v - cam.position;
            let Some(dir) = to.try_normalize() else { return true };
            let first = self.pick_all(cam.position, dir, true, &|_| 0.0).into_iter().find(|(id, _)| !moving.contains(id));
            first.is_none_or(|(_, t)| t > to.length() - 1.0)
        })
    }

    /// Where a point dragged to `p` in a 3D view lands: on a corner nearer on screen than the `grid` spot it would take, else on that spot.
    pub(crate) fn land_3d(&mut self, index: usize, rect: Rect, p: DVec3, grid: DVec3, moving: &BTreeSet<NodeId>, skip: &[DVec3]) -> (DVec3, bool) {
        let view = &self.prefs.get().view;
        let Some(cam) = self.panes.get(index).map(|q| q.camera).filter(|_| view.snap_vertices) else { return (grid, false) };
        let size = dvec(rect.size());
        let apart = cam.project(p, size).zip(cam.project(grid, size)).map(|(a, b)| (a - b).length());
        let reach = if view.snap_grid { apart.map_or(SNAP_REACH, |d| d.min(SNAP_REACH)) } else { SNAP_REACH };
        self.corner_near(index, rect, p, reach, moving, skip).map_or((grid, false), |c| (c, true))
    }

    /// What is selected stands on something, so it can lean with the ground: a prop, a prefab or brushes, not a spawn or a light.
    fn leans(&self) -> bool {
        self.session.selection.iter().all(|id| match self.session.map.get(*id).map(|n| (&n.kind, n.children.is_empty())) {
            Some((NodeKind::Entity(e), true)) => self.project.model(e).is_some(),
            Some(_) => true,
            None => false,
        })
    }

    /// The transform setting the selection, as it was when `g` began, down on the face under the pointer, turned to stand on it with Align to Surface on.
    fn rest_on_surface(&self, g: &Grab, rect: Rect, pointer: Pos2, snap: bool, moving: &BTreeSet<NodeId>) -> Option<DMat4> {
        let cam = self.panes.get(g.view)?.camera;
        let (origin, dir) = cam.ray(dvec(pointer - rect.min), dvec(rect.size()));
        let (id, face, t) = self.face_on_ray(origin, dir, &|id| moving.contains(&self.owner(id)))?;
        let brush = self.view_map().get(id)?.kind.brush()?;
        let face = brush.faces.get(face)?;
        let plane = face.plane()?;
        let hit = origin + dir * t;
        let (hit, normal) = match face.disp {
            Some(_) => (hit, terrain_normal(brush, hit, plane.normal)),
            None if snap => (self.grid_on_plane(plane, hit), plane.normal),
            None => (hit, plane.normal),
        };
        let turn = if self.prefs.get().view.align_to_surface && self.leans() { DQuat::from_rotation_arc(g.frame.z_axis, normal) } else { DQuat::IDENTITY };
        let lowest = g.corners.iter().map(|p| (turn * (*p - g.foot)).dot(normal)).fold(f64::INFINITY, f64::min);
        let lift = if lowest.is_finite() { -lowest } else { 0.0 };
        Some(DMat4::from_translation(hit + normal * lift) * DMat4::from_quat(turn) * DMat4::from_translation(-g.foot))
    }

    fn grab_blocked(&mut self) -> bool {
        if self.session.selection.is_empty() || self.selection_bounds().is_none() {
            self.status = "Select something first".into();
            return true;
        }
        !matches!(self.drag, Drag::None) || self.vertex.bevel.is_some() || self.uv_modal.is_some()
    }

    fn new_grab(&self, mode: GrabMode, view: usize, copy: bool) -> Option<Grab> {
        let frame = self.own_axes();
        let bounds = self.selection_bounds()?;
        let under = DVec3::new(bounds.center().x, bounds.center().y, bounds.min.z);
        Some(Grab {
            mode,
            view,
            start: None,
            last: Pos2::ZERO,
            turned: 0.0,
            pivot: self.pivot()?,
            frame,
            bounds,
            own_size: self.own_box().map_or(bounds.size(), |b| b.size()),
            foot: self.own_origin().unwrap_or(under),
            corners: if self.prefs.get().view.snap_surfaces { self.selection_corners() } else { Vec::new() },
            lock: Lock::Free,
            local: self.prefs.get().view.local_axes,
            typed: String::new(),
            models: self.selected_models(),
            copy,
            drag: false,
            applied: None,
            done: String::new(),
        })
    }

    /// Starts a transform of the selection in the view under the pointer, else the first one showing; `copy` carries a copy instead.
    pub(crate) fn begin_grab(&mut self, mode: GrabMode, copy: bool) {
        if self.grab_blocked() {
            return;
        }
        let shown = |i: &usize| self.panes.get(*i).is_some_and(|p| p.uv.is_none() && p.rect.is_positive()) && self.maximized.is_none_or(|m| m == *i);
        let Some(view) = self.hovered_pane.filter(shown).or_else(|| (0..self.panes.len()).find(shown)) else { return };
        self.reposition = None;
        self.session.end_coalesce();
        if copy && let Err(e) = self.session.duplicate_selection(DVec3::ZERO, Some(COPY)) {
            self.status = e.to_string();
            return;
        }
        self.mark_changed();
        self.grab = self.new_grab(mode, view, copy);
    }

    /// Starts a drag that slides the selection over the faces under the pointer; false when Snap to Surfaces is off.
    pub(crate) fn begin_surface_drag(&mut self, view: usize, pos: Pos2, copy: bool) -> bool {
        if !self.prefs.get().view.snap_surfaces || self.grab_blocked() {
            return false;
        }
        self.begin_grab(GrabMode::Move, copy);
        let Some(g) = &mut self.grab else { return false };
        (g.view, g.drag, g.start, g.last) = (view, true, Some(pos), pos);
        true
    }

    /// Drives a running transform from the pointer and keys; every other shortcut waits for it.
    pub(crate) fn grab_input(&mut self, ctx: &egui::Context) {
        let Some(mut g) = self.grab.take() else { return };
        let Some((cam, rect)) = self.panes.get(g.view).map(|p| (p.camera, p.rect)).filter(|(_, r)| r.is_positive()) else {
            self.cancel_grab(&g);
            return;
        };
        let (pointer, mods, enter, escape, confirm, cancel, unfocused) = ctx.input(|i| {
            (
                i.pointer.latest_pos(),
                i.modifiers,
                i.key_pressed(Key::Enter),
                i.key_pressed(Key::Escape),
                if g.drag { !i.pointer.primary_down() } else { i.pointer.primary_released() },
                i.pointer.button_released(egui::PointerButton::Secondary),
                i.events.iter().any(|e| matches!(e, egui::Event::WindowFocused(false))),
            )
        });
        if escape || cancel || unfocused {
            self.cancel_grab(&g);
            return;
        }
        if !g.drag {
            self.grab_keys(ctx, &mut g);
        }
        if let Some(pointer) = pointer.or(g.start) {
            let start = *g.start.get_or_insert(pointer);
            if g.last == Pos2::ZERO {
                g.last = start;
            }
            self.turn_pointer(&mut g, &cam, rect, pointer);
            if let Some((m, scales, done)) = self.grab_transform(&g, &cam, rect, start, pointer, mods.command) {
                g.done = done;
                if !g.applied.unwrap_or(DMat4::IDENTITY).abs_diff_eq(m, 1e-9) && !self.apply_grab(&mut g, m, &scales) {
                    return;
                }
            }
        }
        if enter || confirm {
            self.finish_grab(&g);
        } else {
            self.grab = Some(g);
        }
    }

    fn grab_keys(&mut self, ctx: &egui::Context, g: &mut Grab) {
        let own = self.prefs.get().view.local_axes;
        let events = ctx.input(|i| i.events.clone());
        for e in events {
            match e {
                egui::Event::Text(t) => type_into(&mut g.typed, &t),
                egui::Event::Key { key: Key::Backspace, pressed: true, .. } => {
                    g.typed.pop();
                }
                egui::Event::Key { key, pressed: true, repeat: false, modifiers, .. } => {
                    let axis = [Key::X, Key::Y, Key::Z].iter().position(|k| *k == key);
                    let mode = [(Key::G, GrabMode::Move), (Key::R, GrabMode::Rotate), (Key::S, GrabMode::Scale)].iter().find(|(k, _)| *k == key);
                    if let Some(i) = axis {
                        let pressed = if modifiers.shift { Lock::Plane(i) } else { Lock::Axis(i) };
                        (g.lock, g.local) = next_lock(g.lock, g.local, pressed, own);
                    } else if let Some((_, mode)) = mode.filter(|(_, m)| *m != g.mode && !modifiers.any()) {
                        (g.mode, g.start, g.last, g.turned) = (*mode, None, Pos2::ZERO, 0.0);
                        g.typed.clear();
                    }
                }
                _ => {}
            }
        }
    }

    /// Follows the pointer around the pivot on screen, so a turn can go past half way round.
    fn turn_pointer(&self, g: &mut Grab, cam: &Camera, rect: Rect, pointer: Pos2) {
        if let Some(c) = screen(cam, rect, g.pivot) {
            let angle = |p: Pos2| f64::from(-(p.y - c.y)).atan2(f64::from(p.x - c.x));
            if g.last.distance(c) > 1.0 && pointer.distance(c) > 1.0 {
                g.turned += wrap(angle(pointer) - angle(g.last));
            }
        }
        g.last = pointer;
    }

    /// The whole transform for the pointer at `pointer`, the scale of each model it changes and what it does in words.
    fn grab_transform(&mut self, g: &Grab, cam: &Camera, rect: Rect, start: Pos2, pointer: Pos2, flip: bool) -> Option<(DMat4, Vec<(NodeId, f64)>, String)> {
        let view = self.prefs.get().view.clone();
        let snap = view.snap_grid != flip;
        let typed = number(&g.typed);
        let words = g.lock_words();
        match g.mode {
            GrabMode::Move => {
                let m = match typed {
                    Some(v) => {
                        let axis = match g.lock {
                            Lock::Axis(i) => i,
                            Lock::Plane(0) => 1,
                            Lock::Free | Lock::Plane(_) => 0,
                        };
                        DMat4::from_translation(g.axes().col(axis) * v)
                    }
                    None => self.grab_travel(g, cam, rect, start, pointer, snap)?,
                };
                let d = m.transform_point3(g.bounds.center()) - g.bounds.center();
                Some((m, Vec::new(), format!("Moved {} {} {}{words}", units(d.x), units(d.y), units(d.z))))
            }
            GrabMode::Rotate => {
                let axis = g.turn_axis(cam);
                let (r, u, _) = cam.view.axes();
                let toward = if cam.is_2d() { r.cross(u) } else { cam.position - g.pivot };
                let turned = g.turned.to_degrees() * if axis.dot(toward) < 0.0 { -1.0 } else { 1.0 };
                let step = match (flip, view.rotate_step) {
                    (false, step) => step,
                    (true, step) if step > 0.0 => 0.0,
                    (true, _) => 15.0,
                };
                let degrees = typed.unwrap_or_else(|| crate::transform::stepped(turned, step));
                Some((about(g.pivot, DMat3::from_axis_angle(axis, degrees.to_radians())), Vec::new(), format!("Turned {degrees:.1} degrees{words}")))
            }
            GrabMode::Scale => {
                let c = screen(cam, rect, g.pivot)?;
                let from = f64::from(start.distance(c));
                let pulled = if from > 1.0 { f64::from(pointer.distance(c)) / from } else { 1.0 };
                let acts = |i: usize| match g.lock {
                    Lock::Free => true,
                    Lock::Axis(a) => i == a,
                    Lock::Plane(a) => i != a,
                };
                let size = if g.local { g.own_size } else { g.bounds.size() };
                let widest = (0..3).filter(|i| acts(*i)).map(|i| size[i]).fold(0.0, f64::max);
                let f = match typed {
                    Some(v) if v.abs() > 1e-6 => v,
                    Some(_) => return None,
                    None if snap => grid_factor(widest, pulled, self.session.grid),
                    None => pulled.max(0.001),
                };
                let factors = DVec3::from_array([0, 1, 2].map(|i| if acts(i) { f } else { 1.0 }));
                let axes = g.axes();
                let m = about(g.pivot, axes * DMat3::from_diagonal(factors) * axes.transpose());
                let even = g.lock == Lock::Free && f > 0.0;
                let scale = |base: f64| if typed.is_some() { base * f } else { mapcraft_engine::dragged_model_scale(base, f, snap) };
                let scales = if even { g.models.iter().map(|(id, base)| (*id, scale(*base))).collect() } else { Vec::new() };
                Some((m, scales, format!("Scaled {f:.3} times{words}")))
            }
        }
    }

    /// Where the pointer has carried the selection, snapped.
    fn grab_travel(&mut self, g: &Grab, cam: &Camera, rect: Rect, start: Pos2, pointer: Pos2, snap: bool) -> Option<DMat4> {
        let grid = self.session.grid;
        let size = dvec(rect.size());
        let axes = g.axes();
        let on_world = axes.abs_diff_eq(DMat3::IDENTITY, 1e-9);
        // World moves land the selection's low side on the grid; moves along its own axes go in whole steps.
        let stepped = |axis: usize, t: f64| {
            let base = if on_world { g.bounds.min[axis] } else { 0.0 };
            if snap && grid > 0.0 { ((base + t) / grid).round() * grid - base } else { t }
        };
        let locked = |d: DVec3| match g.lock {
            Lock::Axis(i) => axes.col(i) * stepped(i, d.dot(axes.col(i))),
            Lock::Plane(k) => (0..3).filter(|i| *i != k).map(|i| axes.col(i) * stepped(i, d.dot(axes.col(i)))).sum(),
            Lock::Free => d,
        };
        if cam.is_2d() {
            let d = cam.plane_point(dvec(pointer - rect.min), size) - cam.plane_point(dvec(start - rect.min), size);
            let d = match g.lock {
                Lock::Free => {
                    let moving = self.moving_nodes();
                    let (at, caught) = if snap { self.snap_point(g.view, rect, g.bounds.min + d, &moving, &[]) } else { (g.bounds.min + d, false) };
                    self.snap_mark = Some((g.view, at, caught));
                    at - g.bounds.min
                }
                Lock::Axis(i) => {
                    // An axis tilted out of the view still follows the pointer along the line it shows as.
                    let depth = cam.view.axes().2;
                    let shown = axes.col(i).reject_from(depth);
                    let t = if shown.length_squared() > 1e-6 { d.dot(shown) / shown.length_squared() } else { 0.0 };
                    axes.col(i) * stepped(i, t)
                }
                Lock::Plane(_) => locked(d),
            };
            return Some(DMat4::from_translation(d));
        }
        let ray = |p: Pos2| cam.ray(dvec(p - rect.min), size);
        let ((o0, d0), (o1, d1)) = (ray(start), ray(pointer));
        let d = match g.lock {
            Lock::Axis(i) => {
                let a = axes.col(i);
                a * stepped(i, closest_on_axis(g.pivot, a, o1, d1)? - closest_on_axis(g.pivot, a, o0, d0)?)
            }
            Lock::Plane(i) => locked(ray_on_plane(o1, d1, g.pivot, axes.col(i))? - ray_on_plane(o0, d0, g.pivot, axes.col(i))?),
            Lock::Free => {
                let moving = self.moving_nodes();
                if self.prefs.get().view.snap_surfaces
                    && let Some(m) = self.rest_on_surface(g, rect, pointer, snap, &moving)
                {
                    return Some(m);
                }
                let d = ray_on_plane(o1, d1, g.pivot, DVec3::Z)? - ray_on_plane(o0, d0, g.pivot, DVec3::Z)?;
                let at = g.bounds.min + d;
                let on_grid = if snap && grid > 0.0 { DVec3::new((at.x / grid).round() * grid, (at.y / grid).round() * grid, at.z) } else { at };
                let (to, caught) = self.land_3d(g.view, rect, at, on_grid, &moving, &[]);
                self.snap_mark = Some((g.view, to, caught));
                to - g.bounds.min
            }
        };
        Some(DMat4::from_translation(d))
    }

    /// Puts `m` in place of what the transform applied so far, from the selection as it began; false when something else edited the map meanwhile, which ends it.
    fn apply_grab(&mut self, g: &mut Grab, m: DMat4, scales: &[(NodeId, f64)]) -> bool {
        if g.applied.is_some() && !self.session.cancel_coalesce(KEY) {
            self.mark_changed();
            return false;
        }
        g.applied = None;
        if m.abs_diff_eq(DMat4::IDENTITY, 1e-9) {
            self.mark_changed();
            return true;
        }
        let label = match g.mode {
            GrabMode::Move => "Move",
            GrabMode::Rotate => "Rotate",
            GrabMode::Scale => "Scale",
        };
        match self.session.scale_selection(&m, scales, label, Some(KEY)) {
            Ok(()) => g.applied = Some(m),
            Err(e) => self.status = e.to_string(),
        }
        self.mark_changed();
        true
    }

    fn finish_grab(&mut self, g: &Grab) {
        self.snap_mark = None;
        if g.copy && g.applied.is_some() {
            self.session.join_last_steps(COPY, KEY);
        }
        self.session.end_coalesce();
    }

    pub(crate) fn cancel_running_grab(&mut self) {
        if let Some(g) = self.grab.take() {
            self.cancel_grab(&g);
        }
    }

    fn cancel_grab(&mut self, g: &Grab) {
        self.snap_mark = None;
        if g.applied.is_some() {
            self.session.cancel_coalesce(KEY);
        }
        if g.copy {
            self.session.cancel_coalesce(COPY);
        }
        self.session.end_coalesce();
        self.mark_changed();
    }

    /// The pivot, the line or plane a running transform is locked to, and how far it has gone by the pointer.
    pub(crate) fn draw_grab(&self, ui: &egui::Ui, index: usize, rect: Rect) {
        let painter = ui.painter_at(rect);
        let Some(cam) = self.panes.get(index).map(|p| p.camera) else { return };
        if self.prefs.get().view.pivot == Pivot::Placed
            && let Some(c) = self.pivot_point.and_then(|p| screen(&cam, rect, p))
        {
            painter.circle_stroke(c, 5.0, Stroke::new(1.5, crate::chrome::ACCENT));
            painter.line_segment([c - Vec2::new(9.0, 0.0), c + Vec2::new(9.0, 0.0)], Stroke::new(1.0, crate::chrome::ACCENT));
            painter.line_segment([c - Vec2::new(0.0, 9.0), c + Vec2::new(0.0, 9.0)], Stroke::new(1.0, crate::chrome::ACCENT));
        }
        let Some(g) = &self.grab else { return };
        let Some(c) = screen(&cam, rect, g.pivot) else { return };
        for (i, (_, color)) in AXES.iter().enumerate() {
            let shown = match g.lock {
                Lock::Free => false,
                Lock::Axis(a) => i == a,
                Lock::Plane(a) => i != a,
            };
            let reach = if cam.is_2d() { 1.0 / cam.zoom.max(1e-9) } else { cam.position.distance(g.pivot) * 0.01 };
            if shown && let Some(d) = screen(&cam, rect, g.pivot + g.axes().col(i) * reach).map(|q| q - c).filter(|d| d.length() > 1e-3) {
                let far = d.normalized() * rect.size().length();
                painter.line_segment([c - far, c + far], Stroke::new(1.5, *color));
            }
        }
        if index != g.view {
            return;
        }
        if g.mode != GrabMode::Move {
            painter.add(egui::Shape::dashed_line(&[c, g.last], Stroke::new(1.0, Color32::from_white_alpha(170)), 5.0, 4.0));
        }
        let text = if g.typed.is_empty() { g.done.clone() } else { format!("{} [{}]", g.done, g.typed) };
        if !text.is_empty() {
            crate::measure::label(&painter, g.last + Vec2::new(18.0, 22.0), egui::Align2::LEFT_TOP, text);
        }
    }

    /// Whether the view shows how far a move or turn has come, in place of the size it leaves alone.
    pub(crate) fn grab_labels(&self, index: usize) -> bool {
        self.grab.as_ref().is_some_and(|g| g.view == index && g.mode != GrabMode::Scale)
    }

    /// The top bar's pivot and axes choices for the tools that move, turn and stretch.
    pub(crate) fn pivot_options(&mut self, ui: &mut egui::Ui) {
        ui.separator();
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.x = 1.0;
            for (id, label, tip) in [
                ("view.pivot_center", "Pivot: Center", "Turn and scale about the middle of the selection"),
                ("view.pivot_origin", "Pivot: Origin", "Turn and scale about the selected object's own origin"),
                ("view.pivot_placed", "Pivot: Placed", "Turn and scale about the point Place Pivot set"),
                ("view.local_axes", "Local Axes", "Run gizmos and axis locks along the selected object's own axes instead of the world's"),
            ] {
                let on = self.action_checked(id).unwrap_or(false);
                let icon = crate::icons::action_icon(id).unwrap_or("help");
                if crate::chrome::icon_button(ui, icon, label, 24.0, on).on_hover_text(tip).clicked() {
                    self.run_action(id);
                }
            }
        });
    }

    pub(crate) fn set_pivot(&mut self, pivot: Pivot) {
        self.prefs.update(|p| p.view.pivot = pivot);
        if pivot == Pivot::Placed && self.pivot_point.is_none() {
            self.status = format!("Point at a spot in a view and press {} to place the pivot", self.chord("tools.place_pivot"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typing_builds_a_number_and_minus_turns_it_over() {
        let mut t = String::new();
        type_into(&mut t, "g12x.5.");
        assert_eq!(number(&t), Some(12.5));
        type_into(&mut t, "-");
        assert_eq!(number(&t), Some(-12.5));
        type_into(&mut t, "-");
        assert_eq!(number(&t), Some(12.5));
        assert_eq!((number("-"), number(".")), (None, None));
    }

    #[test]
    fn an_axis_key_locks_to_the_world_then_its_own_axis_then_lets_go() {
        let x = Lock::Axis(0);
        let mut at = (Lock::Free, false);
        let mut seen = Vec::new();
        for _ in 0..3 {
            at = next_lock(at.0, at.1, x, false);
            seen.push(at);
        }
        assert_eq!(seen, [(x, false), (x, true), (Lock::Free, false)]);
        assert_eq!(next_lock(Lock::Free, true, x, true), (x, true), "Local Axes starts with its own");
        assert_eq!(next_lock(x, true, Lock::Axis(1), false), (Lock::Axis(1), false), "another axis starts over");
    }

    #[test]
    fn a_brush_takes_the_axes_it_is_turned_to() {
        let b = Brush::cuboid(Aabb::new(DVec3::ZERO, DVec3::new(256.0, 64.0, 16.0)), &mapcraft_map::TexDefaults::default());
        assert!(brush_frame(&b).unwrap().abs_diff_eq(DMat3::IDENTITY, 1e-9));
        let turn = DMat3::from_rotation_z(30f64.to_radians()) * DMat3::from_rotation_y(20f64.to_radians());
        let own = brush_frame(&b.transformed(&DMat4::from_mat3(turn), true).unwrap()).unwrap();
        assert!(own.abs_diff_eq(turn, 1e-6), "{own} is not {turn}");
        assert!((own.determinant() - 1.0).abs() < 1e-9);
    }

    #[test]
    fn a_transform_about_a_pivot_leaves_the_pivot_still() {
        let pivot = DVec3::new(64.0, 0.0, 8.0);
        let m = about(pivot, DMat3::from_diagonal(DVec3::new(2.0, 1.0, 0.5)));
        assert!(m.transform_point3(pivot).abs_diff_eq(pivot, 1e-9));
        assert!(m.transform_point3(DVec3::ZERO).abs_diff_eq(DVec3::new(-64.0, 0.0, 4.0), 1e-9));
    }

    #[test]
    fn a_stretch_lands_on_the_grid_and_never_goes_flat() {
        assert_eq!(grid_factor(64.0, 1.3, 16.0), 80.0 / 64.0);
        assert_eq!(grid_factor(64.0, 0.01, 16.0), 0.25);
        assert_eq!(grid_factor(0.0, 1.3, 16.0), 1.3);
    }
}
