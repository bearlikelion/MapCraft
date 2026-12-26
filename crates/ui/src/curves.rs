//! The Path tool, editing path points and handles in every view, drawing paths, and the inspector
//! for paths and curve groups (sweep, spin, array and tube along a path).

use std::borrow::Cow;
use std::collections::BTreeSet;

use egui::{Color32, Pos2, Rect, Stroke, Vec2};
use mapcraft_geom::DVec3;
use mapcraft_geom::curve::{Measured, bezier};
use mapcraft_map::{CurveOp, Group, Map, NodeId, NodeKind, Path, PathPoint, curve};
use mapcraft_render::{LineVertex, SELECTED_EDGE};

use crate::app::MapCraftApp;
use crate::inspect::{self, Action, Note, Prop, Section, Title};
use crate::measure::units;
use crate::viewport::{Drag, Tool, closest_on_axis, dvec, segment_distance};

pub(crate) const PATH_COLOR: Color32 = Color32::from_rgb(235, 120, 235);

/// How close on screen, in points, the pointer must be to a path or one of its handles.
const REACH: f32 = 6.0;

/// Which part of a path point a drag holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Part {
    Point,
    In,
    Out,
}

/// A path point or handle being dragged.
#[derive(Clone, Debug)]
pub(crate) struct PathDrag {
    path: NodeId,
    index: usize,
    part: Part,
    /// Pull both handles out of the point, mirrored, instead of moving it.
    pull: bool,
    /// Move one handle without turning the other.
    free: bool,
    original: Path,
    /// Where the held part was, and in a 2D view the pointer's plane point, when the drag began.
    from: DVec3,
    start: DVec3,
}

fn plural(n: usize, what: &str) -> String {
    if n == 1 { format!("1 {what}") } else { format!("{n} {what}s") }
}

fn path_of(kind: &NodeKind) -> Option<&Path> {
    match kind {
        NodeKind::Path(p) => Some(p),
        _ => None,
    }
}

/// The path whose points selecting `id` edits: itself, or the one a tube or a generator group follows.
fn shaping_path(map: &Map, id: NodeId) -> Option<(NodeId, &Path)> {
    let tube = match &map.get(id)?.kind {
        NodeKind::Group(Group { curve: Some(op), .. }) => op.sources().first().copied().filter(|_| matches!(**op, CurveOp::Tube(_))),
        _ => None,
    };
    let id = tube.or_else(|| mapcraft_engine::generator_path(map, id)).unwrap_or(id);
    Some((id, path_of(&map.get(id)?.kind)?))
}

/// The line path `id` stands for: a tube or a generator built along it rounds its corners.
fn drawn_line<'a>(map: &Map, id: NodeId, p: &'a Path) -> Cow<'a, Path> {
    let built = map.get(id).and_then(|n| n.parent).and_then(|g| shaping_path(map, g)).is_some_and(|(shaping, _)| shaping == id);
    if built { Cow::Owned(p.smoothed()) } else { Cow::Borrowed(p) }
}

impl MapCraftApp {
    fn shows_handles(&self) -> bool {
        matches!(self.tool, Tool::Select | Tool::Move | Tool::Path)
    }

    /// The points and handles of the paths the selection edits: path, point index, part and where it is.
    fn path_handles(&self) -> Vec<(NodeId, usize, Part, DVec3)> {
        let mut out = Vec::new();
        for (id, p) in self.session.selection.iter().filter_map(|id| shaping_path(&self.session.map, *id)) {
            for (i, q) in p.points.iter().enumerate() {
                out.push((id, i, Part::Point, q.pos));
                for (part, at) in [(Part::In, q.handle_in), (Part::Out, q.handle_out)] {
                    if at.distance_squared(q.pos) > 1e-9 {
                        out.push((id, i, part, at));
                    }
                }
            }
        }
        out
    }

    fn screen(&self, index: usize, rect: Rect, p: DVec3) -> Option<Pos2> {
        let cam = self.panes.get(index)?.camera;
        cam.project(p, dvec(rect.size())).map(|q| rect.min + Vec2::new(q.x as f32, q.y as f32))
    }

    /// The selected path's point or handle under the pointer; points win over handles on them.
    fn path_handle_at(&self, index: usize, rect: Rect, pos: Pos2) -> Option<(NodeId, usize, Part, DVec3)> {
        if !self.shows_handles() {
            return None;
        }
        self.path_handles()
            .into_iter()
            .filter_map(|h| {
                let d = self.screen(index, rect, h.3)?.distance(pos) - if h.2 == Part::Point { 0.5 } else { 0.0 };
                (d < REACH).then_some((d, h))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, h)| h)
    }

    /// The visible path whose line passes under the pointer, as a node of the real map.
    pub(crate) fn pick_path(&self, index: usize, rect: Rect, pos: Pos2) -> Option<NodeId> {
        let map = self.view_map();
        let editable = map.editable_nodes();
        let mut best: Option<(f32, NodeId)> = None;
        for (id, n) in map.nodes() {
            let (Some(p), true) = (path_of(&n.kind), editable.contains(&id)) else { continue };
            let pts: Vec<Option<Pos2>> = drawn_line(map, id, p).polyline(24).into_iter().map(|q| self.screen(index, rect, q)).collect();
            for w in pts.windows(2) {
                if let [Some(a), Some(b)] = w {
                    let d = segment_distance(pos, *a, *b);
                    if d < REACH && best.is_none_or(|(bd, _)| d < bd) {
                        best = Some((d, self.owner(id)));
                    }
                }
            }
        }
        best.map(|(_, id)| id)
    }

    /// The path the Path tool is drawing: the one selected path, or the one shaping the selected tube or generator.
    fn drawing_path(&self) -> Option<(NodeId, Path)> {
        match self.session.selection.iter().collect::<Vec<_>>()[..] {
            [id] => shaping_path(&self.session.map, *id).map(|(id, p)| (id, p.clone())),
            _ => None,
        }
    }

    /// Adds a point to the path being drawn where its line passes under the pointer; returns the path, the point's index and where it is.
    fn split_path_at(&mut self, index: usize, rect: Rect, pos: Pos2) -> Option<(NodeId, usize, DVec3)> {
        const STEPS: usize = 32;
        let (id, mut p) = self.drawing_path()?;
        let line = drawn_line(&self.session.map, id, &p).into_owned();
        let mut best: Option<(f32, usize, f64)> = None;
        for (i, s) in line.spans().iter().enumerate() {
            let at = |k: usize| self.screen(index, rect, bezier(s, k as f64 / STEPS as f64));
            for k in 0..STEPS {
                let (Some(a), Some(b)) = (at(k), at(k + 1)) else { continue };
                let d = segment_distance(pos, a, b);
                if d < REACH && best.is_none_or(|(bd, ..)| d < bd) {
                    let along = ((pos - a).dot(b - a) / (b - a).length_sq().max(1e-6)).clamp(0.0, 1.0);
                    best = Some((d, i, (k as f64 + f64::from(along)) / STEPS as f64));
                }
            }
        }
        let (_, span, t) = best?;
        let i = p.split(span, t, bezier(line.spans().get(span)?, t))?;
        let at = p.points.get(i)?.pos;
        self.session.end_coalesce();
        if let Err(e) = self.session.set_kind(id, NodeKind::Path(p), "Add path point", Some("drag-path")) {
            self.status = e.to_string();
            return None;
        }
        self.mark_changed();
        Some((id, i, at))
    }

    /// Adds a point at `at` to the path being drawn, or starts a new path; returns the path and the point's index.
    fn add_path_point(&mut self, at: DVec3) -> Option<(NodeId, usize)> {
        self.session.end_coalesce();
        let result = match self.drawing_path() {
            Some((id, mut p)) if !p.closed => {
                p.points.push(PathPoint::corner(at));
                let index = p.points.len() - 1;
                self.session.set_kind(id, NodeKind::Path(p), "Add path point", Some("drag-path")).map(|()| (id, index))
            }
            _ => self.session.create_path(vec![PathPoint::corner(at)]).map(|id| (id, 0)),
        };
        self.mark_changed();
        result.map_err(|e| self.status = e.to_string()).ok()
    }

    /// The Path tool's click and selecting a path by clicking its line; true when it used the click.
    pub(crate) fn path_click(&mut self, index: usize, rect: Rect, pos: Pos2, additive: bool) -> bool {
        let handle = self.path_handle_at(index, rect, pos);
        if self.tool == Tool::Path {
            match (handle, self.drawing_path()) {
                (Some((id, 0, Part::Point, _)), Some((drawing, mut p))) if !additive && id == drawing && p.points.len() >= 3 && !p.closed => {
                    p.closed = true;
                    if let Err(e) = self.session.set_kind(id, NodeKind::Path(p), "Close path", None) {
                        self.status = e.to_string();
                    }
                    self.mark_changed();
                }
                (Some((id, i, Part::Point, _)), Some((drawing, mut p))) if additive && id == drawing && p.points.len() > 2 => {
                    p.points.remove(i);
                    p.closed &= p.points.len() > 2;
                    if let Err(e) = self.session.set_kind(id, NodeKind::Path(p), "Remove path point", None) {
                        self.status = e.to_string();
                    }
                    self.mark_changed();
                }
                (Some(_), _) => {}
                (None, _) => {
                    if self.split_path_at(index, rect, pos).is_none()
                        && let Some(at) = self.placement_at(index, rect, pos)
                    {
                        self.add_path_point(at);
                    }
                }
            }
            return true;
        }
        if handle.is_some() {
            return true;
        }
        if !matches!(self.tool, Tool::Select | Tool::Move | Tool::Rotate | Tool::Scale | Tool::Face) {
            return false;
        }
        let Some(id) = self.pick_path(index, rect, pos) else { return false };
        if self.tool == Tool::Face {
            self.session.selection = BTreeSet::from([id]);
        } else {
            self.session.click(Some(id), additive);
        }
        self.mark_changed();
        true
    }

    /// Starts dragging a selected path's point or handle, a new point's handles in the Path tool,
    /// or a path line in a 2D view to move it; true when it took the drag.
    pub(crate) fn begin_path_drag(&mut self, index: usize, rect: Rect, pos: Pos2, mods: egui::Modifiers) -> bool {
        let Some(cam) = self.panes.get(index).map(|p| p.camera) else { return false };
        let press = dvec(pos - rect.min);
        let start = cam.plane_point(press, dvec(rect.size()));
        let grab = |path: NodeId, index: usize, part: Part, pull: bool, from: DVec3, original: Path| PathDrag {
            path,
            index,
            part,
            pull,
            free: mods.alt,
            original,
            from,
            start,
        };
        if let Some((id, i, part, at)) = self.path_handle_at(index, rect, pos) {
            let Some(p) = self.session.map.get(id).and_then(|n| path_of(&n.kind)).cloned() else { return false };
            self.session.end_coalesce();
            let pull = part == Part::Point && mods.alt;
            self.drag = Drag::Path { view: index, grab: Box::new(grab(id, i, part, pull, at, p)) };
            return true;
        }
        if self.tool == Tool::Path {
            if let Some((id, i, at)) = self.split_path_at(index, rect, pos) {
                if let Some(p) = self.session.map.get(id).and_then(|n| path_of(&n.kind)).cloned() {
                    self.drag = Drag::Path { view: index, grab: Box::new(grab(id, i, Part::Point, false, at, p)) };
                }
                return true;
            }
            let Some(at) = self.placement_at(index, rect, pos) else { return true };
            if let Some((id, i)) = self.add_path_point(at)
                && let Some(p) = self.session.map.get(id).and_then(|n| path_of(&n.kind)).cloned()
            {
                self.drag = Drag::Path { view: index, grab: Box::new(grab(id, i, Part::Point, true, at, p)) };
            }
            return true;
        }
        if !cam.is_2d() || !matches!(self.tool, Tool::Select | Tool::Move) {
            return false;
        }
        let Some(id) = self.pick_path(index, rect, pos) else { return false };
        if !self.session.selection.contains(&id) {
            self.session.click(Some(id), false);
            self.mark_changed();
        }
        let points: Vec<DVec3> = self.session.map.get(id).and_then(|n| path_of(&n.kind)).map(|p| p.points.iter().map(|q| q.pos).collect()).unwrap_or_default();
        let nearest = points.into_iter().min_by(|a, b| {
            let d = |p: &DVec3| self.screen(index, rect, *p).map_or(f32::MAX, |s| s.distance(pos));
            d(a).total_cmp(&d(b))
        });
        let (_, _, d) = cam.view.axes();
        let anchor = nearest.unwrap_or(start);
        self.drag = Drag::Move { view: index, start, anchor: anchor - d * (anchor - start).dot(d), applied: DVec3::ZERO, clone: false };
        true
    }

    /// Moves the held point or handle to the pointer, snapped like other drags.
    pub(crate) fn update_path_drag(&mut self, index: usize, rect: Rect, pos: Pos2, shift: bool) {
        let Drag::Path { grab, .. } = &self.drag else { return };
        let g = grab.as_ref().clone();
        let Some(cam) = self.panes.get(index).map(|p| p.camera) else { return };
        let size = dvec(rect.size());
        let target = if cam.is_2d() {
            let cursor = cam.plane_point(dvec(pos - rect.min), size);
            let map = &self.session.map;
            let built = map.nodes().filter(|(_, n)| matches!(&n.kind, NodeKind::Group(Group { curve: Some(op), .. }) if op.sources().contains(&g.path)));
            let generated = map.get(g.path).and_then(|n| n.parent).filter(|p| mapcraft_engine::generator_path(map, *p) == Some(g.path));
            // Each rebuild replaces the brushes built along the path, so the old ones are skipped too.
            let gone = self.snap_stale.iter().copied().filter(|id| map.get(*id).is_none());
            let moving: BTreeSet<NodeId> = built.map(|(id, _)| id).chain(generated).flat_map(|id| map.subtree(id)).chain(gone).chain([g.path]).collect();
            let (snapped, caught) = self.snap_point(index, rect, g.from + (cursor - g.start), &moving, &[]);
            self.snap_mark = Some((index, snapped, caught));
            snapped
        } else {
            let (origin, dir) = cam.ray(dvec(pos - rect.min), size);
            let step = self.session.grid;
            let snap = |x: f64| if self.prefs.get().view.snap_grid && step > 0.0 { (x / step).round() * step } else { x };
            let t = if shift {
                closest_on_axis(g.from, DVec3::Z, origin, dir)
            } else {
                Some((g.from.z - origin.z) / dir.z).filter(|t| dir.z.abs() > 1e-9 && *t > 0.0)
            };
            let Some(t) = t else { return };
            let p = if shift {
                DVec3::new(g.from.x, g.from.y, snap(g.from.z + t))
            } else {
                (origin + dir * t).with_x(snap((origin + dir * t).x)).with_y(snap((origin + dir * t).y))
            };
            self.snap_mark = Some((index, p, false));
            p
        };
        let mut p = g.original.clone();
        let Some(q) = p.points.get_mut(g.index) else { return };
        let other = |handle: DVec3, pos: DVec3, toward: DVec3| {
            let len = handle.distance(pos);
            let dir = (pos - toward).normalize_or_zero();
            if len > 1e-9 && !g.free {
                pos + dir * len
            } else if g.free {
                handle
            } else {
                pos * 2.0 - toward
            }
        };
        match (g.part, g.pull) {
            (Part::Point, true) => {
                (q.handle_out, q.handle_in) = (target, q.pos * 2.0 - target);
            }
            (Part::Point, false) => {
                let d = target - q.pos;
                (q.pos, q.handle_in, q.handle_out) = (q.pos + d, q.handle_in + d, q.handle_out + d);
            }
            (Part::Out, _) => (q.handle_out, q.handle_in) = (target, other(q.handle_in, q.pos, target)),
            (Part::In, _) => (q.handle_in, q.handle_out) = (target, other(q.handle_out, q.pos, target)),
        }
        let kind = NodeKind::Path(p);
        if self.session.map.get(g.path).is_some_and(|n| n.kind == kind) {
            return;
        }
        if let Err(e) = self.session.set_kind(g.path, kind, "Edit path", Some("drag-path")) {
            self.status = e.to_string();
        }
        self.mark_changed();
    }

    /// Lines for every visible path, the selected ones' handles, and the axis of a selected spin.
    pub(crate) fn path_lines(&self, out: &mut Vec<LineVertex>) {
        let map = self.view_map();
        let mut visible = None;
        let color = egui::Rgba::from(PATH_COLOR).to_array();
        for (id, n) in map.nodes() {
            let Some(p) = path_of(&n.kind).filter(|_| visible.get_or_insert_with(|| map.visible_nodes()).contains(&id)) else { continue };
            let c = if self.session.selection.contains(&self.owner(id)) { SELECTED_EDGE } else { color };
            for w in drawn_line(map, id, p).polyline(24).windows(2) {
                out.extend([LineVertex::new(w[0], c), LineVertex::new(w[1], c)]);
            }
        }
        if self.shows_handles() {
            let grey = [0.6, 0.6, 0.6, 1.0];
            for (id, i, part, at) in self.path_handles() {
                let pos = self.session.map.get(id).and_then(|n| path_of(&n.kind)).and_then(|p| p.points.get(i)).map(|q| q.pos);
                if let (Some(pos), true) = (pos, part != Part::Point) {
                    out.extend([LineVertex::new(pos, grey), LineVertex::new(at, grey)]);
                }
            }
        }
        let mirror = egui::Rgba::from(crate::chrome::MIRROR).to_array();
        for id in &self.session.selection {
            if let Some(NodeKind::Group(g)) = self.session.map.get(*id).map(|n| &n.kind)
                && let Some(CurveOp::Spin { axis, pivot, .. }) = g.curve.as_deref()
            {
                let a = axis.normalize_or(DVec3::Z) * 4096.0;
                out.extend([LineVertex::new(*pivot - a, mirror), LineVertex::new(*pivot + a, mirror)]);
            }
        }
    }

    /// Squares on the selected paths' points (the first one green) and dots on their handles.
    pub(crate) fn draw_path_handles(&self, ui: &egui::Ui, index: usize, rect: Rect) {
        if !self.shows_handles() {
            return;
        }
        let painter = ui.painter_at(rect);
        for (_, i, part, at) in self.path_handles() {
            let Some(p) = self.screen(index, rect, at).filter(|p| rect.contains(*p)) else { continue };
            if part == Part::Point {
                let fill = if i == 0 { Color32::from_rgb(90, 220, 90) } else { Color32::WHITE };
                let r = Rect::from_center_size(p, Vec2::splat(7.0));
                painter.rect_filled(r, 0.0, fill);
                painter.rect_stroke(r, 0.0, Stroke::new(1.0, Color32::BLACK), egui::StrokeKind::Inside);
            } else {
                painter.circle_filled(p, 3.5, PATH_COLOR);
                painter.circle_stroke(p, 3.5, Stroke::new(1.0, Color32::BLACK));
            }
        }
    }

    /// Runs Sweep, Spin or Tube, spinning about the point under the pointer in a 2D view, then shows
    /// the result's settings.
    pub(crate) fn run_curve(&mut self, id: &str) {
        let hover = self.hovered_pane.and_then(|i| self.panes.get(i)).filter(|p| p.camera.is_2d()).and(self.cursor_world);
        let result = match id {
            "tools.spin" => {
                let pivot = hover.map(|p| mapcraft_geom::snap(p, self.session.grid)).or_else(|| self.session.selection_center()).unwrap_or_default();
                self.session.spin_faces(pivot)
            }
            "tools.tube" => self.session.make_tube(),
            _ => self.session.sweep_faces(),
        };
        match result {
            Ok(_) => {
                self.run_action("tool.select");
                self.status = match id {
                    "tools.tube" => "Drag the path's points to bend it; its settings are in the inspector",
                    _ => "Its settings are in the inspector; edit the path or faces and it follows",
                }
                .into();
            }
            Err(e) => self.status = e.to_string(),
        }
        self.mark_changed();
    }

    pub(crate) fn path_header(&mut self, ui: &mut egui::Ui, p: &Path) {
        let len = Measured::new(&p.spans()).length();
        let tip = format!(
            "Drag points and handles in any view; Alt+drag a point pulls out its handles, Alt+drag a handle turns it alone. Pick faces with the Face tool and Sweep ({}), or select objects with the path and Array Along Path ({}).",
            self.chord("tools.sweep"),
            self.chord("tools.array_path")
        );
        let icon = self.node_icon_of(&NodeKind::Path(Path::default()));
        inspect::header(ui, icon, Title::Fixed(&format!("{} point path", p.points.len())), &tip, &[], |ui| {
            inspect::weak(ui, &format!("{} units long", units(len)));
        });
    }

    pub(crate) fn path_body(&mut self, ui: &mut egui::Ui, id: NodeId) {
        let Some(NodeKind::Path(p)) = self.session.map.get(id).map(|n| n.kind.clone()) else { return };
        if self.section(ui, &Section { key: "path", title: "Shape", icon: Some(("itinerary", crate::chrome::TEXT_WEAK)), ..Default::default() }) {
            let mut closed = p.closed;
            let out = inspect::row(ui, &Prop { label: "Closed", key: "closed", tip: "Join the last point back to the first", ..Default::default() }, |ui| {
                inspect::toggle(ui, &mut closed, false, "Closed")
            });
            if out.changed {
                if let Err(e) = self.session.set_kind(id, NodeKind::Path(Path { closed, ..p }), "Close path", None) {
                    self.status = e.to_string();
                }
                self.mark_changed();
            }
        }
        inspect::note(ui, Note::Info, "Drag points in any view; Alt+drag a point pulls out its handles.");
        if self.free_path() == Some(id) {
            let generators = self.path_generators();
            let items: Vec<Action> = generators.iter().map(|(_, c)| Action { icon: "road", label: &c.label, tip: &c.menu, enabled: true }).collect();
            if let Some((plugin, c)) = inspect::actions(ui, &items).and_then(|i| generators.get(i)) {
                self.convert_path(plugin, c);
            }
        }
    }

    /// Blender's adjust last operation for a curve group: changing a setting rebuilds it in place.
    pub(crate) fn curve_section(&mut self, ui: &mut egui::Ui, id: NodeId, op: CurveOp) {
        let (icon, title) = match &op {
            CurveOp::Sweep { .. } => ("road", "Sweep"),
            CurveOp::Spin { .. } => ("orbit", "Spin"),
            CurveOp::Array { .. } => ("files", "Array along path"),
            CurveOp::Repeat { .. } => ("duplicate", "Array"),
            CurveOp::Tube(_) => ("cylinder", "Tube"),
        };
        if !self.section(ui, &Section { key: "curve", title, icon: Some((icon, PATH_COLOR)), ..Default::default() }) {
            return;
        }
        let map = &self.session.map;
        let label = |p: &NodeId| map.get(*p).map_or("a deleted path".to_string(), |n| format!("{} {}", n.kind.label(), p.0));
        let mut source = match &op {
            CurveOp::Sweep { path, faces, .. } => format!("Sweeps {} along {}", plural(faces.len(), "face"), label(path)),
            CurveOp::Spin { faces, .. } => format!("Spins {}", plural(faces.len(), "face")),
            CurveOp::Array { path, nodes, .. } => format!("Copies {} along {}", plural(nodes.len(), "object"), label(path)),
            CurveOp::Repeat { nodes, .. } => format!("Copies {}", plural(nodes.len(), "object")),
            CurveOp::Tube(t) => format!("Follows {}", label(&t.path)),
        };
        let gone = op.sources().iter().filter(|s| map.get(**s).is_none()).count();
        inspect::row(ui, &Prop { label: "Source", key: "source", readonly: Some(""), ..Default::default() }, |ui| inspect::text(ui, &mut source, "", false));
        let pinches = matches!(&op, CurveOp::Tube(t) if map.get(t.path).and_then(|n| path_of(&n.kind)).is_some_and(|p| t.pinches(p)));
        let mut edited = op.clone();
        let current = self.session.tex.material.clone();
        let ctx = ui.ctx().clone();
        let (project, thumbs) = (&self.project, &mut self.thumbs);
        let row = |ui: &mut egui::Ui, label: &str, tip: &str, value: &mut dyn FnMut(&mut egui::Ui) -> egui::Response| {
            inspect::row(ui, &Prop { label, key: label, tip, ..Default::default() }, |ui| value(ui));
        };
        match &mut edited {
            CurveOp::Sweep { segments, twist, scale, .. } => {
                row(ui, "Segments", "Brushes per curved span; straight spans take one", &mut |ui: &mut egui::Ui| {
                    inspect::num(ui, segments, 1..=64, 1.0, "", None)
                });
                row(ui, "Twist", "Turns the cross-section by the end; a closed path turns in whole turns", &mut |ui: &mut egui::Ui| {
                    inspect::num(ui, twist, -inspect::ANGLE_LIMIT..=inspect::ANGLE_LIMIT, 1.0, "°", None)
                });
                row(ui, "End scale", "Size of the cross-section at the end of an open path", &mut |ui: &mut egui::Ui| {
                    inspect::num(ui, scale, 0.01..=100.0, 0.01, "", None)
                });
            }
            CurveOp::Spin { axis, pivot, angle, steps, .. } => {
                row(ui, "Angle", "Degrees the faces turn in all", &mut |ui: &mut egui::Ui| inspect::num(ui, angle, -360.0..=360.0, 1.0, "°", None));
                row(ui, "Steps", "Brushes around the turn", &mut |ui: &mut egui::Ui| inspect::num(ui, steps, 1..=256, 1.0, "", None));
                let mut pick = (0..3).find(|i| axis.abs_diff_eq(DVec3::AXES[*i], 1e-9)).unwrap_or(3);
                let mut turned = false;
                row(ui, "Axis", "The axis the faces turn about", &mut |ui: &mut egui::Ui| {
                    let axes = [(0, "X", "Turn about X"), (1, "Y", "Turn about Y"), (2, "Z", "Turn about Z")];
                    let mut r = ui.scope(|ui| turned = Self::segmented(ui, &mut pick, &axes)).response;
                    if turned {
                        r.mark_changed();
                    }
                    r
                });
                if turned {
                    *axis = DVec3::AXES.get(pick).copied().unwrap_or(DVec3::Z);
                }
                inspect::row(ui, &Prop { label: "Pivot", key: "pivot", tip: "The point the turn goes through", wide: true, ..Default::default() }, |ui| {
                    inspect::vec(ui, pivot.as_mut(), inspect::XYZ, -inspect::LIMIT..=inspect::LIMIT, 1.0, "", [false; 3]).0
                });
            }
            CurveOp::Array { count, spacing, yaw_only, .. } => {
                let readonly = (*spacing > 0.0).then_some("Spacing sets the count; set Spacing to 0 to type one.");
                inspect::row(ui, &Prop { label: "Count", key: "count", tip: "Copies along the path", readonly, ..Default::default() }, |ui| {
                    inspect::num(ui, count, 1..=256, 1.0, "", None)
                });
                row(ui, "Spacing", "Units between copies; 0 spreads Count evenly", &mut |ui: &mut egui::Ui| {
                    inspect::num(ui, spacing, 0.0..=65536.0, 1.0, "", None)
                });
                row(ui, "Turn", "How each copy turns with the path", &mut |ui: &mut egui::Ui| {
                    let turns = [(false, "Follow", "Turn with the path"), (true, "Yaw only", "Turn about Z only, staying upright")];
                    let mut changed = false;
                    let mut r = ui.scope(|ui| changed = Self::segmented(ui, yaw_only, &turns)).response;
                    if changed {
                        r.mark_changed();
                    }
                    r
                });
            }
            CurveOp::Repeat { copies, offset, turn, pivot, .. } => {
                row(ui, "Copies", "How many copies, not counting what they copy", &mut |ui: &mut egui::Ui| {
                    inspect::num(ui, copies, 1..=mapcraft_map::curve::MAX_COPIES, 1.0, "", None)
                });
                let vecs = [
                    ("Offset", "How far each copy moves from the one before it", offset, inspect::LIMIT, ""),
                    ("Turn", "Degrees each copy turns from the one before it", turn, inspect::ANGLE_LIMIT, "°"),
                    ("Pivot", "The point the turns go through", pivot, inspect::LIMIT, ""),
                ];
                for (label, tip, value, limit, unit) in vecs {
                    inspect::row(ui, &Prop { label, key: label, tip, wide: true, ..Default::default() }, |ui| {
                        inspect::vec(ui, value.as_mut(), inspect::XYZ, -limit..=limit, 1.0, unit, [false; 3]).0
                    });
                }
            }
            CurveOp::Tube(t) => {
                let sizes = [
                    ("Width", "Across the outside", &mut t.width, 8.0..=65536.0, 8.0, ""),
                    ("Height", "Up the outside, not counting the V of a sloped floor", &mut t.height, 8.0..=65536.0, 8.0, ""),
                    ("Wall", "How thick the walls are", &mut t.wall, 1.0..=4096.0, 1.0, ""),
                    ("Opening", "How much of the top is cut away; 0 is a tunnel, 180 an open slide", &mut t.opening, 0.0..=curve::MAX_OPENING, 15.0, "°"),
                    (
                        "Floor slope",
                        "The flattest the floor gets, making a V to surf in; 0 is round, with a bottom to walk on",
                        &mut t.floor,
                        0.0..=curve::MAX_FLOOR,
                        1.0,
                        "°",
                    ),
                ];
                for (label, tip, value, range, step, unit) in sizes {
                    row(ui, label, tip, &mut |ui: &mut egui::Ui| inspect::num(ui, value, range.clone(), step, unit, None));
                }
                row(ui, "Sides", "Walls around the tube", &mut |ui: &mut egui::Ui| inspect::num(ui, &mut t.sides, 3..=64, 1.0, "", None));
                row(ui, "Segments", "Pieces per bend; more make it smoother", &mut |ui: &mut egui::Ui| {
                    inspect::num(ui, &mut t.segments, 1..=64, 1.0, "", None)
                });
                for (label, name) in [("Inside", &mut t.inside), ("Outside", &mut t.outside)] {
                    let thumb = inspect::material_thumb(project, thumbs, &ctx, name);
                    inspect::row(ui, &Prop { label, key: label, tip: "Its material", ..Default::default() }, |ui| {
                        let slot = inspect::material_field(ui, thumb, name, "material", false);
                        if let Some(picked) = slot.dropped.or(slot.bucket.then(|| current.clone())) {
                            *name = picked;
                        }
                        slot.response
                    });
                }
            }
        }
        if pinches {
            inspect::note(
                ui,
                Note::Warn,
                "A bend is tighter than the tube is wide, so its walls run into each other. Move the points apart or make it narrower.",
            );
        }
        if gone > 0 {
            inspect::note(ui, Note::Warn, &format!("{gone} of its sources are gone, so it no longer follows them."));
        }
        if edited != op {
            if let Err(e) = self.session.set_curve(id, edited, Some(&format!("curve:{}", id.0))) {
                self.status = e.to_string();
            }
            self.mark_changed();
        }
        let tip = format!("Keep the brushes and stop following what they came from  ({})", self.chord("tools.curve_make_real"));
        if inspect::actions(ui, &[Action { icon: "Unlinked", label: "Make real", tip: &tip, enabled: true }]).is_some() {
            self.run_action("tools.curve_make_real");
        }
    }
}
