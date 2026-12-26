//! The Measure tool: the distance and angle between two corners, edges or faces.

use egui::{Align2, Color32, Pos2, Rect, Stroke, Vec2};
use mapcraft_geom::{Aabb, DVec2, DVec3, Winding, snap};
use mapcraft_render::LineVertex;

use crate::app::MapCraftApp;
use crate::measure::{label, units};
use crate::viewport::{PREVIEW, SNAP_REACH, Tool, closest_on_axis, dvec};

/// Points closer together than this count as one.
const SAME: f64 = 1e-3;
const MARK: Color32 = Color32::from_rgb(255, 255, 51);

/// A corner (one point), an edge (two) or a face (more), and the spot on it under the pointer.
#[derive(Clone, Debug)]
pub(crate) struct Feature {
    points: Vec<DVec3>,
    at: DVec3,
}

/// What the Measure tool has been clicked on, at most two, and what the pointer is over in which view.
#[derive(Default)]
pub(crate) struct Ruler {
    clicked: Vec<Feature>,
    hover: Option<(usize, Feature)>,
}

fn on_segment(a: DVec3, b: DVec3, p: DVec3) -> DVec3 {
    let along = b - a;
    let length = along.length_squared();
    if length > 0.0 { a + along * ((p - a).dot(along) / length).clamp(0.0, 1.0) } else { a }
}

/// Where segments `a` to `b` and `c` to `d` pass each other closest, when that is not at an end of either.
fn passing((a, b): (DVec3, DVec3), (c, d): (DVec3, DVec3)) -> Option<(DVec3, DVec3)> {
    let (t, u) = (closest_on_axis(a, b - a, c, d - c)?, closest_on_axis(c, d - c, a, b - a)?);
    let within = 0.0..=1.0;
    (within.contains(&t) && within.contains(&u)).then(|| (a.lerp(b, t), c.lerp(d, u)))
}

impl Feature {
    fn corner(at: DVec3) -> Self {
        Self { points: vec![at], at }
    }

    fn is_face(&self) -> bool {
        self.points.len() > 2
    }

    fn sides(&self) -> impl Iterator<Item = (DVec3, DVec3)> + '_ {
        self.points.iter().copied().zip(self.points.iter().copied().cycle().skip(1))
    }

    /// An edge's direction or a face's normal.
    fn axis(&self) -> Option<DVec3> {
        match self.points[..] {
            [] | [_] => None,
            [a, b] => (b - a).try_normalize(),
            _ => Winding(self.points.clone()).area_vector().try_normalize(),
        }
    }

    fn nearest(&self, p: DVec3) -> DVec3 {
        if self.is_face()
            && let Some(n) = self.axis()
        {
            let foot = p - n * (p - self.at).dot(n);
            if self.sides().all(|(a, b)| (b - a).cross(foot - a).dot(n) >= 0.0) {
                return foot;
            }
        }
        self.sides().map(|(a, b)| on_segment(a, b, p)).min_by(|a, b| a.distance_squared(p).total_cmp(&b.distance_squared(p))).unwrap_or(self.at)
    }

    /// Where the segment `a` to `b` goes through this face.
    fn pierced(&self, (a, b): (DVec3, DVec3)) -> Option<DVec3> {
        let n = self.axis().filter(|_| self.is_face())?;
        let (from, to) = ((a - self.at).dot(n), (b - self.at).dot(n));
        let p = (from * to < 0.0).then(|| a.lerp(b, from / (from - to)))?;
        (self.nearest(p).distance(p) < SAME).then_some(p)
    }

    /// The points on this and `other` nearest each other, at the pointer where many are equally near.
    fn closest(&self, other: &Self) -> (DVec3, DVec3) {
        let mut pairs = vec![(self.nearest(other.at), other.at), (self.at, other.nearest(self.at))];
        pairs.extend(self.points.iter().map(|p| (*p, other.nearest(*p))));
        pairs.extend(other.points.iter().map(|p| (self.nearest(*p), *p)));
        pairs.extend(self.sides().flat_map(|s| other.sides().filter_map(move |o| passing(s, o))));
        pairs.extend(self.sides().filter_map(|s| other.pierced(s)).chain(other.sides().filter_map(|s| self.pierced(s))).map(|p| (p, p)));
        pairs.into_iter().reduce(|best, p| if p.0.distance(p.1) < best.0.distance(best.1) - 1e-6 { p } else { best }).unwrap_or((self.at, other.at))
    }

    /// Degrees between two edges or faces. Only edges that meet in a corner have one angle; others also have the rest of 180.
    fn angle(&self, other: &Self) -> Option<(f64, bool)> {
        let (u, v) = (self.axis()?, other.axis()?);
        if let ([a, b], [c, d]) = (&self.points[..], &other.points[..]) {
            let ends = [(a, b, c, d), (a, b, d, c), (b, a, c, d), (b, a, d, c)];
            if let Some((a, b, c, d)) = ends.into_iter().find(|(a, _, c, _)| a.distance(**c) < SAME) {
                return Some(((*b - *a).angle_between(*d - *c).to_degrees(), true));
            }
        }
        let between = u.dot(v).abs().min(1.0).acos().to_degrees();
        Some(if self.is_face() == other.is_face() { (between, false) } else { (90.0 - between, true) })
    }

    /// Degrees from level.
    fn slope(&self) -> Option<f64> {
        let up = self.axis()?.z.abs().min(1.0).asin().to_degrees();
        Some(if self.is_face() { 90.0 - up } else { up })
    }

    fn describe(&self) -> String {
        let slope = self.slope().map(|s| format!("Slope: {}", degrees(s))).unwrap_or_default();
        match self.points[..] {
            [a, b] => format!("Length: {}\n{slope}", units(a.distance(b))),
            _ if self.is_face() => slope,
            _ => format!("X {}  Y {}  Z {}", units(self.at.x), units(self.at.y), units(self.at.z)),
        }
    }
}

fn degrees(v: f64) -> String {
    format!("{}°", units((v * 100.0).round() / 100.0))
}

/// The measuring line between two features, and what it says.
fn measured(a: &Feature, b: &Feature) -> ((DVec3, DVec3), String) {
    let (p, q) = a.closest(b);
    let d = (q - p).abs();
    let mut lines = vec![format!("Distance: {}", units(d.length()))];
    let axes: Vec<String> = [("X", d.x), ("Y", d.y), ("Z", d.z)].iter().filter(|(_, v)| *v > SAME).map(|(n, v)| format!("{n} {}", units(*v))).collect();
    if axes.len() > 1 {
        lines.push(axes.join("  "));
    }
    match a.angle(b) {
        Some((v, _)) if v < 0.005 => lines.push("Parallel".into()),
        Some((v, false)) if v < 89.995 => lines.push(format!("Angle: {} ({})", degrees(v), degrees(180.0 - v))),
        Some((v, _)) => lines.push(format!("Angle: {}", degrees(v))),
        None if a.points.len() == b.points.len() && axes.len() > 1 && d.z > SAME => {
            lines.push(format!("Slope: {}", degrees((d.z / d.length()).min(1.0).asin().to_degrees())));
        }
        None => {}
    }
    ((p, q), lines.join("\n"))
}

impl Ruler {
    /// The two features measured: both clicked, or the first and the one under the pointer.
    fn pair(&self) -> Option<(&Feature, &Feature)> {
        let a = self.clicked.first()?;
        let b = self.clicked.get(1).or(self.hover.as_ref().map(|(_, f)| f))?;
        (a.points != b.points).then_some((a, b))
    }

    fn shown(&self) -> impl Iterator<Item = &Feature> {
        self.clicked.iter().chain(self.hover.as_ref().map(|(_, f)| f))
    }

    pub(crate) fn reading(&self) -> Option<String> {
        self.pair().map(|(a, b)| measured(a, b).1)
    }

    /// Lets go of what was clicked; false when that was nothing.
    pub(crate) fn clear(&mut self) -> bool {
        !std::mem::take(&mut self.clicked).is_empty()
    }
}

impl MapCraftApp {
    /// The corner, edge or face under the pointer. A 2D view sees faces from the side, so there it is the grid point instead of a face.
    fn feature_at(&self, index: usize, rect: Rect, pos: Pos2) -> Option<Feature> {
        let cam = self.panes.get(index)?.camera;
        let (size, press) = (dvec(rect.size()), dvec(pos - rect.min));
        let (origin, dir) = cam.ray(press, size);
        let map = self.view_map();
        let first = self.ruler.clicked.first().filter(|_| self.ruler.clicked.len() == 1).map(|f| f.at);
        let depth = if cam.is_2d() { cam.view.axes().2 } else { DVec3::ZERO };
        let under = |pixel: DVec2| {
            let (origin, dir) = cam.ray(pixel, size);
            let (id, face, t) = self.face_on_ray(origin, dir, &|_| false)?;
            let points = map.get(id)?.kind.brush()?.solid().ok()?.faces.into_iter().nth(face)??.0;
            Some(Feature { points, at: origin + dir * t })
        };
        let face = if cam.is_2d() { None } else { under(press) };
        let polygons: Vec<Vec<DVec3>> = if cam.is_2d() {
            let reachable = map.editable_nodes();
            let reach = SNAP_REACH / cam.zoom.max(1e-9);
            let near = |b: &Aabb| b.expanded(reach).ray_hit(origin, dir).is_some();
            let brushes = self.boxes().iter().filter(|(id, b)| near(b) && reachable.contains(id)).filter_map(|(id, _)| map.get(*id)?.kind.brush());
            brushes.filter_map(|b| b.solid().ok()).flat_map(|s| s.faces.into_iter().flatten()).map(|w| w.0).collect()
        } else {
            // An outer edge is also caught from just beside what it belongs to.
            let around = [DVec2::X, -DVec2::X, DVec2::Y, -DVec2::Y].into_iter().filter_map(|d| under(press + d * SNAP_REACH * 0.75));
            face.iter().cloned().chain(around).map(|f| f.points).collect()
        };
        // Of those one behind the other in a 2D view, the one level with the first click wins, else the one in front.
        let behind = |p: DVec3| first.map_or(-p.dot(depth), |f| (p - f).dot(depth).abs());
        let best = |features: &mut dyn Iterator<Item = Feature>| {
            let near = features.filter_map(|f| {
                let away = (cam.project(f.at, size)? - press).length();
                (away <= SNAP_REACH).then(|| ((away * 4.0).round(), behind(f.at), f))
            });
            near.min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1))).map(|(.., f)| f)
        };
        let edge = |a: DVec3, b: DVec3| {
            let share = closest_on_axis(a, b - a, origin, dir).unwrap_or(0.0).clamp(0.0, 1.0);
            Feature { points: vec![a, b], at: a.lerp(b, share) }
        };
        let sides = |w: &Vec<DVec3>| w.iter().copied().zip(w.iter().copied().cycle().skip(1)).collect::<Vec<_>>();
        best(&mut polygons.iter().flatten().map(|p| Feature::corner(*p)))
            .or_else(|| best(&mut polygons.iter().flat_map(sides).map(|(a, b)| edge(a, b))))
            .or_else(|| {
                if cam.is_2d() {
                    let at = cam.plane_point(press, size);
                    let p = if self.prefs.get().view.snap_grid { snap(at, self.session.grid) } else { at };
                    return Some(Feature::corner(p + depth * first.map_or(0.0, |f| f.dot(depth))));
                }
                face
            })
    }

    pub(crate) fn hover_ruler(&mut self, index: usize, rect: Rect, hover: Option<Pos2>) {
        match hover {
            Some(h) => self.ruler.hover = self.feature_at(index, rect, h).map(|f| (index, f)),
            None if self.ruler.hover.as_ref().is_some_and(|(v, _)| *v == index) => self.ruler.hover = None,
            None => {}
        }
    }

    /// The first click starts a measurement, the second keeps it, and the third starts the next.
    pub(crate) fn ruler_click(&mut self, index: usize, rect: Rect, pos: Pos2) {
        if self.ruler.clicked.len() > 1 {
            self.ruler.clicked.clear();
        }
        match self.feature_at(index, rect, pos) {
            Some(f) => self.ruler.clicked.push(f),
            None => self.ruler.clicked.clear(),
        }
    }

    pub(crate) fn ruler_lines(&self, out: &mut Vec<LineVertex>) {
        if self.tool != Tool::Measure {
            return;
        }
        out.extend(self.ruler.shown().flat_map(Feature::sides).flat_map(|(a, b)| [LineVertex::new(a, PREVIEW), LineVertex::new(b, PREVIEW)]));
        if let Some((a, b)) = self.ruler.pair() {
            let (p, q) = a.closest(b);
            out.extend([p, q].map(|p| LineVertex::new(p, [1.0; 4])));
        }
    }

    pub(crate) fn draw_ruler(&self, ui: &egui::Ui, index: usize, rect: Rect) {
        let Some(cam) = self.panes.get(index).map(|p| p.camera).filter(|_| self.tool == Tool::Measure) else { return };
        let painter = ui.painter_at(rect);
        let screen = |p: DVec3| cam.project(p, dvec(rect.size())).map(|q| rect.min + Vec2::new(q.x as f32, q.y as f32));
        for f in self.ruler.shown() {
            let Some(points) = f.points.iter().map(|p| screen(*p)).collect::<Option<Vec<Pos2>>>() else { continue };
            match points[..] {
                [p] => _ = painter.circle(p, 4.5, MARK, Stroke::new(1.0, Color32::BLACK)),
                [a, b] => _ = painter.line_segment([a, b], Stroke::new(3.0, MARK)),
                _ => _ = painter.add(egui::Shape::convex_polygon(points, MARK.gamma_multiply(0.2), Stroke::new(2.0, MARK))),
            }
        }
        let (at, text) = match (self.ruler.pair(), &self.ruler.hover) {
            (Some((a, b)), _) => {
                let ((p, q), text) = measured(a, b);
                if let (Some(p), Some(q)) = (screen(p), screen(q)) {
                    painter.line_segment([p, q], Stroke::new(2.0, Color32::WHITE));
                    for end in [p, q] {
                        painter.circle(end, 3.5, Color32::WHITE, Stroke::new(1.0, Color32::BLACK));
                    }
                }
                ((p + q) / 2.0, text)
            }
            (None, Some((view, f))) if *view == index => (f.at, f.describe()),
            _ => return,
        };
        if let Some(p) = screen(at) {
            label(&painter, p + Vec2::new(12.0, -12.0), Align2::LEFT_BOTTOM, text);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn feature(points: &[[f64; 3]]) -> Feature {
        let points: Vec<DVec3> = points.iter().map(|p| DVec3::from_array(*p)).collect();
        Feature { at: points.iter().sum::<DVec3>() / points.len() as f64, points }
    }

    /// A square facing up, `size` wide from `x`, at height `z`.
    fn floor(x: f64, z: f64, size: f64) -> Feature {
        feature(&[[x, 0.0, z], [x + size, 0.0, z], [x + size, size, z], [x, size, z]])
    }

    fn says(a: &Feature, b: &Feature) -> String {
        assert!((a.closest(b).0.distance(a.closest(b).1) - b.closest(a).0.distance(b.closest(a).1)).abs() < 1e-6, "the same both ways");
        measured(a, b).1
    }

    #[test]
    fn distances_run_between_the_nearest_points() {
        assert_eq!(says(&feature(&[[0.0; 3]]), &feature(&[[30.0, 0.0, 40.0]])), "Distance: 50\nX 30  Z 40\nSlope: 53.13°");
        assert_eq!(says(&feature(&[[10.0, 10.0, 70.0]]), &floor(0.0, 6.0, 64.0)), "Distance: 64", "straight down onto the face");
        assert_eq!(says(&floor(0.0, 0.0, 64.0), &floor(0.0, 128.0, 64.0)), "Distance: 128\nParallel");
        assert_eq!(says(&floor(0.0, 0.0, 64.0), &floor(94.0, 40.0, 64.0)), "Distance: 50\nX 30  Z 40\nParallel", "from side to side");
        let (across, over) = (feature(&[[-50.0, 0.0, 0.0], [50.0, 0.0, 0.0]]), feature(&[[0.0, -50.0, 8.0], [0.0, 50.0, 8.0]]));
        assert_eq!(says(&across, &over), "Distance: 8\nAngle: 90°", "edges that cross meet in their middles");
        let through = feature(&[[10.0, 10.0, -8.0], [10.0, 10.0, 8.0]]);
        assert_eq!(says(&through, &floor(0.0, 0.0, 64.0)), "Distance: 0\nAngle: 90°");
    }

    #[test]
    fn the_line_follows_the_pointer_between_level_faces() {
        let (a, mut b) = (floor(0.0, 0.0, 64.0), floor(0.0, 128.0, 64.0));
        b.at = DVec3::new(5.0, 7.0, 128.0);
        assert_eq!(a.closest(&b), (DVec3::new(5.0, 7.0, 0.0), b.at));
    }

    #[test]
    fn angles_between_edges_and_faces() {
        let ramp = feature(&[[0.0, 0.0, 0.0], [64.0, 0.0, 64.0], [64.0, 64.0, 64.0], [0.0, 64.0, 0.0]]);
        assert_eq!(says(&ramp, &floor(0.0, 0.0, 64.0)), "Distance: 0\nAngle: 45° (135°)");
        assert_eq!(ramp.describe(), "Slope: 45°");
        assert_eq!(says(&feature(&[[0.0; 3], [0.0, 0.0, 64.0]]), &ramp), "Distance: 0\nAngle: 45°");
        let (level, back) = (feature(&[[0.0; 3], [64.0, 0.0, 0.0]]), feature(&[[-64.0, 0.0, 64.0], [0.0; 3]]));
        assert_eq!(says(&level, &back), "Distance: 0\nAngle: 135°", "edges that meet have the angle in their corner");
        assert_eq!(back.describe(), "Length: 90.51\nSlope: 45°");
    }
}
