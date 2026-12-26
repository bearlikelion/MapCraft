//! Bezier paths and what curve groups build from them: faces swept along a path or spun about an
//! axis into runs of convex brushes, and copies placed along a path or at even steps.

use std::collections::BTreeSet;

use mapcraft_geom::curve::{self, Measured, Sample, Span};
use mapcraft_geom::{Aabb, DMat3, DMat4, DQuat, DVec2, DVec3, EPSILON, EulerRot, Plane, Winding, convex_hull};
use serde::{Deserialize, Serialize};

use crate::{Brush, Face, FaceId, NodeId, TexAxis, TexDefaults};

/// More brushes than this from one curve group are refused, so a careless setting cannot hang the editor.
pub const MAX_BRUSHES: usize = 4096;
pub const MAX_COPIES: usize = 256;

/// A path point and its two handles, all in map space.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PathPoint {
    pub pos: DVec3,
    #[serde(rename = "in")]
    pub handle_in: DVec3,
    #[serde(rename = "out")]
    pub handle_out: DVec3,
}

impl PathPoint {
    /// A sharp point: both handles sit on it.
    pub fn corner(pos: DVec3) -> Self {
        Self { pos, handle_in: pos, handle_out: pos }
    }
}

/// A curve of cubic Bezier spans through its points (Blender's Bezier curve); it builds nothing itself.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Path {
    pub points: Vec<PathPoint>,
    #[serde(default)]
    pub closed: bool,
}

impl Path {
    /// An open path that curves smoothly through `points`.
    pub fn smooth(points: &[DVec3]) -> Self {
        let at = |i: usize| points.get(i).or(points.last()).copied().unwrap_or_default();
        let point = |(i, pos): (usize, &DVec3)| {
            let t = (at(i + 1) - at(i.saturating_sub(1))) / 6.0;
            PathPoint { pos: *pos, handle_in: *pos - t, handle_out: *pos + t }
        };
        Self { points: points.iter().enumerate().map(point).collect(), closed: false }
    }

    pub fn spans(&self) -> Vec<Span> {
        let n = self.points.len();
        let count = if self.closed && n > 1 { n } else { n.saturating_sub(1) };
        (0..count)
            .filter_map(|i| {
                let (a, b) = (self.points.get(i)?, self.points.get((i + 1) % n)?);
                Some([a.pos, a.handle_out, b.handle_in, b.pos])
            })
            .collect()
    }

    /// The curve as a line through `per_span` points per span.
    pub fn polyline(&self, per_span: usize) -> Vec<DVec3> {
        let spans = self.spans();
        let per_span = per_span.max(1);
        let mut out: Vec<DVec3> = spans.iter().flat_map(|s| (0..per_span).map(move |k| curve::bezier(s, k as f64 / per_span as f64))).collect();
        out.extend(spans.last().map(|s| s[3]).or_else(|| self.points.first().map(|p| p.pos)));
        out
    }

    pub fn bounds(&self) -> Option<Aabb> {
        Aabb::from_points(self.polyline(16))
    }

    pub fn transformed(&self, m: &DMat4) -> Self {
        let t = |p: DVec3| m.transform_point3(p);
        let points = self.points.iter().map(|p| PathPoint { pos: t(p.pos), handle_in: t(p.handle_in), handle_out: t(p.handle_out) }).collect();
        Self { points, closed: self.closed }
    }

    /// The path with its corners rounded: a point without handles gets ones that bend evenly through its neighbors.
    pub fn smoothed(&self) -> Self {
        let n = self.points.len();
        let sharp = |p: &PathPoint| p.handle_in == p.pos && p.handle_out == p.pos;
        let near = |i: usize, back: bool| -> Option<&PathPoint> {
            let k = match (back, self.closed && n > 2) {
                (true, true) => (i + n - 1) % n,
                (false, true) => (i + 1) % n,
                (true, false) => i.checked_sub(1)?,
                (false, false) => i + 1,
            };
            self.points.get(k)
        };
        // The tangent of the circle through a point and its two neighbors.
        let through = |i: usize| -> Option<DVec3> {
            let p = self.points.get(i)?;
            if !sharp(p) {
                return Some((p.handle_out - p.handle_in).normalize_or_zero());
            }
            let (to, from) = (p.pos - near(i, true)?.pos, near(i, false)?.pos - p.pos);
            let (a, b) = (to.normalize_or_zero(), from.normalize_or_zero());
            Some((a * from.length() + b * to.length()).normalize_or(b))
        };
        // An end takes its neighbor's tangent mirrored over the chord, which keeps an arc round.
        let end = |chord: DVec3, next: Option<DVec3>| {
            let u = chord.normalize_or_zero();
            next.filter(|t| t.dot(u) > 0.0).map_or(u, |t| u * (2.0 * t.dot(u)) - t)
        };
        let reach = |chord: DVec3, t: DVec3| chord.length() * 2.0 / (3.0 * (1.0 + chord.normalize_or_zero().dot(t).max(0.0)));
        let points = self.points.iter().enumerate().map(|(i, p)| {
            if !sharp(p) {
                return *p;
            }
            let (prev, next) = (near(i, true).map(|q| p.pos - q.pos), near(i, false).map(|q| q.pos - p.pos));
            let t = match (prev, next) {
                (Some(_), Some(_)) => through(i).unwrap_or_default(),
                (None, Some(chord)) => end(chord, through(i + 1)),
                (Some(chord), None) => end(chord, i.checked_sub(1).and_then(through)),
                (None, None) => DVec3::ZERO,
            };
            let handle = |chord: Option<DVec3>| t * chord.map_or(0.0, |c| reach(c, t));
            PathPoint { pos: p.pos, handle_in: p.pos - handle(prev), handle_out: p.pos + handle(next) }
        });
        Self { points: points.collect(), closed: self.closed }
    }

    /// Adds a point at `t` of span `i`, keeping a curved span's shape; between two sharp points it is a sharp one at `at`. Returns its index.
    pub fn split(&mut self, i: usize, t: f64, at: DVec3) -> Option<usize> {
        let [a, b, c, d] = *self.spans().get(i)?;
        let next = (i + 1) % self.points.len();
        let point = if a == b && c == d {
            PathPoint::corner(at)
        } else {
            let (ab, bc, cd) = (a.lerp(b, t), b.lerp(c, t), c.lerp(d, t));
            let (handle_in, handle_out) = (ab.lerp(bc, t), bc.lerp(cd, t));
            self.points.get_mut(i)?.handle_out = ab;
            self.points.get_mut(next)?.handle_in = cd;
            PathPoint { pos: handle_in.lerp(handle_out, t), handle_in, handle_out }
        };
        self.points.insert(i + 1, point);
        Some(i + 1)
    }

    fn measured_samples(&self, pieces: usize) -> Result<(Vec<Sample>, f64), &'static str> {
        let spans = self.spans();
        let m = Measured::new(&spans);
        let len = m.length();
        let samples = m.samples(pieces, self.closed);
        if !len.is_finite() || len <= EPSILON || samples.len() < 2 || samples.iter().any(|s| s.tangent == DVec3::ZERO) {
            return Err("the path needs at least two points apart");
        }
        Ok((samples, len))
    }
}

/// A tunnel along `path`, or an open flume with `opening` degrees cut out of its top; `wall` is counted inside `width` and `height`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Tube {
    pub path: NodeId,
    pub width: f64,
    pub height: f64,
    pub sides: usize,
    pub wall: f64,
    #[serde(default)]
    pub opening: f64,
    /// Least slope of the floor in degrees: walls lying flatter give way to a V that reaches below `height`; 0 keeps the floor round.
    #[serde(default)]
    pub floor: f64,
    pub segments: usize,
    pub inside: String,
    pub outside: String,
    #[serde(default = "one")]
    pub scale: f64,
}

/// What a curve group builds from other nodes; its children are rebuilt when they or these settings change.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum CurveOp {
    /// Each face swept along `path`, `segments` brushes per curved span, turning `twist` degrees
    /// and scaling its cross-section to `scale` by the end; `bind` places the faces' center in the
    /// frame of the path's start.
    Sweep {
        path: NodeId,
        faces: Vec<(NodeId, FaceId)>,
        segments: usize,
        #[serde(default)]
        twist: f64,
        #[serde(default = "one")]
        scale: f64,
        bind: DMat4,
    },
    /// Each face turned `angle` degrees about `axis` through `pivot`, one brush per step.
    Spin {
        faces: Vec<(NodeId, FaceId)>,
        axis: DVec3,
        pivot: DVec3,
        angle: f64,
        steps: usize,
    },
    /// Copies of `nodes` along `path`: `count` of them, or one every `spacing` units when that is
    /// above zero, each turned with the path (about Z only with `yaw_only`); `bind` is as for a sweep.
    Array {
        path: NodeId,
        nodes: Vec<NodeId>,
        count: usize,
        #[serde(default)]
        spacing: f64,
        #[serde(default)]
        yaw_only: bool,
        bind: DMat4,
    },
    /// `copies` more of `nodes`, each one [`step`] on from the one before it.
    Repeat {
        nodes: Vec<NodeId>,
        copies: usize,
        offset: DVec3,
        #[serde(default)]
        turn: DVec3,
        #[serde(default)]
        pivot: DVec3,
    },
    Tube(Tube),
}

/// Turns by `turn` degrees about X, then Y, then Z through `pivot`, then moves by `offset`.
pub fn step(offset: DVec3, turn: DVec3, pivot: DVec3) -> DMat4 {
    let [x, y, z] = turn.to_array().map(f64::to_radians);
    let turn = DQuat::from_rotation_z(z) * DQuat::from_rotation_y(y) * DQuat::from_rotation_x(x);
    DMat4::from_translation(offset + pivot) * DMat4::from_quat(turn) * DMat4::from_translation(-pivot)
}

fn one() -> f64 {
    1.0
}

impl CurveOp {
    pub fn sources(&self) -> Vec<NodeId> {
        match self {
            Self::Sweep { path, faces, .. } => std::iter::once(*path).chain(faces.iter().map(|f| f.0)).collect(),
            Self::Spin { faces, .. } => faces.iter().map(|f| f.0).collect(),
            Self::Array { path, nodes, .. } => std::iter::once(*path).chain(nodes.iter().copied()).collect(),
            Self::Repeat { nodes, .. } => nodes.clone(),
            Self::Tube(t) => vec![t.path],
        }
    }

    pub fn name(&self) -> &'static str {
        match self {
            Self::Sweep { .. } => "Sweep",
            Self::Spin { .. } => "Spin",
            Self::Array { .. } => "Path Array",
            Self::Repeat { .. } => "Array",
            Self::Tube(_) => "Tube",
        }
    }

    /// Keeps an array's steps true to its copies, and a tube's size to its path, when `m` moves them together.
    pub fn carry(&mut self, m: &DMat4) {
        if let Self::Tube(t) = self {
            let grown = |axis: DVec3| m.transform_vector3(axis).length();
            // A stretch along one level axis lengthens a tube, it does not widen it.
            for (size, factor) in [(&mut t.width, grown(DVec3::X).min(grown(DVec3::Y))), (&mut t.height, grown(DVec3::Z))] {
                if factor.is_finite() && (factor - 1.0).abs() > 1e-9 {
                    *size *= factor;
                }
            }
        }
        let Self::Repeat { offset, turn, pivot, .. } = self else { return };
        let before = DMat3::from_mat4(step(DVec3::ZERO, *turn, DVec3::ZERO));
        let after = DMat3::from_mat4(*m) * before * DMat3::from_mat4(*m).inverse();
        if m.is_finite() && after.is_finite() {
            (*offset, *pivot) = (m.transform_vector3(*offset), m.transform_point3(*pivot));
            if !after.abs_diff_eq(before, 1e-12) {
                let (z, y, x) = DQuat::from_mat3(&after).normalize().to_euler(EulerRot::ZYX);
                *turn = DVec3::new(x, y, z).map(|r| (r.to_degrees() * 1e9).round() / 1e9);
            }
        }
    }
}

/// A face to sweep or spin: its polygon, the face, and the face beside each edge from `polygon[j]`
/// to `polygon[j + 1]`, whose material and texture the side faces carry on.
#[derive(Clone, Debug)]
pub struct Profile {
    pub polygon: Vec<DVec3>,
    pub face: Face,
    pub sides: Vec<Option<Face>>,
}

impl Profile {
    pub fn of(brush: &Brush, id: FaceId) -> Option<Self> {
        let solid = brush.solid().ok()?;
        let i = brush.faces.iter().position(|f| f.id == id)?;
        let polygon = solid.faces.get(i)?.as_ref()?.0.clone();
        let near = |a: &DVec3, b: DVec3| a.distance_squared(b) < 1e-6;
        let n = polygon.len();
        let sides = (0..n)
            .map(|j| {
                let (a, b) = (polygon[j], polygon[(j + 1) % n]);
                brush
                    .faces
                    .iter()
                    .zip(&solid.faces)
                    .enumerate()
                    .find(|(k, (_, w))| *k != i && w.as_ref().is_some_and(|w| w.0.iter().any(|p| near(p, a)) && w.0.iter().any(|p| near(p, b))))
                    .map(|(_, (f, _))| f.clone())
            })
            .collect();
        Some(Self { polygon, face: brush.faces.get(i)?.clone(), sides })
    }
}

/// The frame at the start of `path`, as [`curve::frames`] makes it.
pub fn start_frame(path: &Path) -> Result<DMat4, &'static str> {
    let (samples, _) = path.measured_samples(1)?;
    curve::frames(&samples, path.closed).first().copied().ok_or("the path needs at least two points apart")
}

/// Where the profiles' corners sit on average.
pub fn centroid(profiles: &[Profile]) -> DVec3 {
    let pts: Vec<DVec3> = profiles.iter().flat_map(|p| p.polygon.iter().copied()).collect();
    pts.iter().sum::<DVec3>() / pts.len().max(1) as f64
}

/// Each profile, moved by `place` to the start of `path`, swept along it.
pub fn sweep(path: &Path, profiles: &[Profile], segments: usize, twist: f64, scale: f64, place: &DMat4) -> Result<Vec<Brush>, &'static str> {
    let (samples, len) = path.measured_samples(segments.clamp(1, 64))?;
    if samples.len().saturating_sub(1).saturating_mul(profiles.len()) > MAX_BRUSHES {
        return Err("that would make too many brushes; use fewer segments");
    }
    // A closed path's ends must meet, so it turns in whole turns and keeps its size.
    let (twist, scale) = match (path.closed, twist.is_finite(), scale.is_finite()) {
        (true, true, _) => ((twist / 360.0).round() * 360.0, 1.0),
        (true, false, _) => (0.0, 1.0),
        (false, t, s) => (if t { twist } else { 0.0 }, if s { scale.clamp(0.01, 100.0) } else { 1.0 }),
    };
    let frames = curve::frames(&samples, path.closed);
    let shaped: Vec<DMat4> = frames.iter().zip(&samples).map(|(f, s)| curve::twisted(f, twist * s.dist / len, 1.0 + (scale - 1.0) * s.dist / len)).collect();
    let start = shaped.first().ok_or("the path needs at least two points apart")?.inverse();
    let rings: Vec<DMat4> = shaped.iter().map(|f| *f * start * *place).collect();
    // Side textures unroll from the faces where they sit, so the start direction is taken back there.
    let t0 = place.inverse().transform_vector3(samples.first().map_or(DVec3::X, |s| s.tangent));
    loft_all(profiles, &rings, &|_| t0)
}

/// Most degrees of a tube its opening may take away.
pub const MAX_OPENING: f64 = 270.0;
/// Steepest floor a tube can ask for; past this its V gets needlessly deep.
pub const MAX_FLOOR: f64 = 75.0;

impl Tube {
    /// The outer and inner outline across the path, counter-clockwise from the top: Y runs left of the path and Z up.
    /// Edge `i` of one is parallel to edge `i` of the other.
    fn outlines(&self) -> Result<[Vec<DVec3>; 2], &'static str> {
        if ![self.width, self.height, self.wall].iter().all(|v| v.is_finite() && *v > 0.01 && *v < 1e6) {
            return Err("a tube needs a width, a height and a wall above zero");
        }
        let n = self.sides.clamp(3, 64);
        let round: Vec<DVec3> = (0..n).map(|k| std::f64::consts::TAU * (k as f64 + 0.5) / n as f64).map(|a| DVec3::new(0.0, a.sin(), -a.cos())).collect();
        let b = Aabb::from_points(round.iter().copied()).ok_or("a tube needs at least three sides")?;
        let size = DVec3::new(0.0, self.width, self.height);
        let mut outer: Vec<DVec3> = round.iter().map(|p| (*p - b.center()) * size / b.size().with_x(1.0)).collect();
        let slope = if self.floor.is_finite() { self.floor.clamp(0.0, MAX_FLOOR).to_radians().tan() } else { 0.0 };
        if slope > 0.0 {
            let steep = |k: &usize| outer.get(*k).zip(outer.get(k + 1)).is_some_and(|(a, b)| b.z - a.z >= slope * (b.y - a.y));
            let first = (0..n / 2).find(steep).unwrap_or(0);
            let foot = outer.get(first).copied().unwrap_or_default();
            outer = outer.get(first..n - first).unwrap_or_default().to_vec();
            outer.push(DVec3::new(0.0, 0.0, foot.z - foot.y * slope));
        }
        let top = outer.iter().position(|p| p.y <= 1e-9 && p.z > 0.0).unwrap_or(0);
        outer.rotate_left(top);
        let m = outer.len();
        let along: Vec<DVec3> = (0..m).map(|i| (outer[(i + 1) % m] - outer[i]).normalize_or_zero()).collect();
        let inward = |d: DVec3| DVec3::new(0.0, -d.z, d.y);
        let inner: Vec<DVec3> = (0..m)
            .map(|i| {
                let (a, b) = (inward(along[(i + m - 1) % m]), inward(along[i]));
                outer[i] + (a + b) * (self.wall / (1.0 + a.dot(b)))
            })
            .collect();
        if (0..m).any(|i| (inner[(i + 1) % m] - inner[i]).dot(along[i]) < 0.01) {
            return Err("the wall is too thick for a tube this size");
        }
        Ok([outer, inner])
    }

    /// The walls across the path: one between each pair of parallel edges, less the opening.
    fn profiles(&self) -> Result<Vec<Profile>, &'static str> {
        let [outer, inner] = self.outlines()?;
        let half = if self.opening.is_finite() { (self.opening / 2.0).clamp(0.0, MAX_OPENING / 2.0).to_radians() } else { 0.0 };
        // The half of the tube on `side` of the middle that is turned at least `half` from the top.
        let kept = |w: &Winding, side: f64| {
            let through = |normal: DVec3| Plane { normal, dist: 0.0 };
            w.clip_back(&through(DVec3::Y * -side))?.clip_back(&through(DVec3::new(0.0, -side * half.cos(), half.sin())))
        };
        let scale = if self.scale.is_finite() && self.scale.abs() > 1e-6 { self.scale } else { 1.0 };
        let plain = |points: [DVec3; 3]| Face::new(points, &TexDefaults { material: self.outside.clone(), scale });
        let m = outer.len();
        let mut out = Vec::new();
        let mut run = [0.0; 2];
        for i in 0..m {
            let j = (i + 1) % m;
            let whole = Winding(vec![outer[i], outer[j], inner[j], inner[i]]);
            let parts: Vec<Winding> = [1.0, -1.0].iter().filter_map(|s| kept(&whole, *s)).filter(|w| w.area() > 1.0).collect();
            let uncut = half == 0.0 || (parts.iter().map(Winding::area).sum::<f64>() - whole.area()).abs() < 1e-6;
            let along = (outer[j] - outer[i]).normalize_or_zero();
            let normal = DVec3::new(0.0, along.z, -along.y);
            // The texture runs along the path and, unbroken, around the tube.
            let skins = [(outer[i], &self.outside, run[0]), (inner[i], &self.inside, run[1])].map(|(start, material, run)| {
                let u = TexAxis { axis: DVec3::X, offset: 0.0, scale };
                let v = TexAxis { axis: along, offset: (run - start.dot(along)) / scale, scale };
                (start, Face { material: material.clone(), u, v, ..plain([start, start + along, start + DVec3::X]) })
            });
            for w in if uncut { vec![whole] } else { parts } {
                let [a, b, c, ..] = w.0[..] else { continue };
                let sides = (0..w.0.len()).map(|k| {
                    let on = |start: DVec3| [w.0[k], w.0[(k + 1) % w.0.len()]].iter().all(|p| (*p - start).dot(normal).abs() < 1e-6);
                    Some(skins.iter().find(|(start, _)| on(*start)).map_or_else(|| plain([a, b, c]), |(_, f)| f.clone()))
                });
                out.push(Profile { sides: sides.collect(), face: plain([a, b, c]), polygon: w.0.clone() });
            }
            run = [run[0] + outer[i].distance(outer[j]), run[1] + inner[i].distance(inner[j])];
        }
        Ok(out)
    }

    /// The frames the walls are joined at: plumb where the path is gentle, so no floor is flatter than `floor`, and square to a steep path.
    fn rings(&self, path: &Path) -> Result<Vec<DMat4>, &'static str> {
        let path = path.smoothed();
        let (samples, _) = path.measured_samples(self.segments.clamp(1, 64))?;
        let plumb = |(f, s): (DMat4, &Sample)| {
            let pitch = s.tangent.z.clamp(-1.0, 1.0).asin();
            f * DMat4::from_rotation_y(pitch.abs().min(std::f64::consts::FRAC_PI_2 - pitch.abs()).copysign(pitch))
        };
        Ok(curve::frames(&samples, path.closed).into_iter().zip(&samples).map(plumb).collect())
    }

    pub fn build(&self, path: &Path) -> Result<Vec<Brush>, &'static str> {
        let (profiles, rings) = (self.profiles()?, self.rings(path)?);
        if rings.len().saturating_mul(profiles.len()) > MAX_BRUSHES {
            return Err("that would make too many brushes; use fewer segments or sides");
        }
        loft_all(&profiles, &rings, &|_| DVec3::X)
    }

    /// Whether `path`, its corners rounded, bends tighter than the tube is wide somewhere, so that its walls run into each other.
    pub fn pinches(&self, path: &Path) -> bool {
        let (Ok([outer, _]), Ok(rings)) = (self.outlines(), self.rings(path)) else { return false };
        rings.windows(2).any(|w| {
            let ahead = w[0].x_axis.truncate() + w[1].x_axis.truncate();
            outer.iter().any(|p| (w[1].transform_point3(*p) - w[0].transform_point3(*p)).dot(ahead) <= 0.0)
        })
    }
}

/// Each profile turned `angle` degrees about `axis` through `pivot` in `steps` brushes.
pub fn spin(profiles: &[Profile], axis: DVec3, pivot: DVec3, angle: f64, steps: usize) -> Result<Vec<Brush>, &'static str> {
    let axis = axis.normalize_or_zero();
    if axis == DVec3::ZERO || !pivot.is_finite() {
        return Err("the spin axis needs a direction");
    }
    let angle = if angle.is_finite() { angle.clamp(-360.0, 360.0) } else { 360.0 };
    if angle.abs() < 1e-6 {
        return Err("the spin angle must not be zero");
    }
    let steps = steps.clamp(1, 256);
    if steps.saturating_mul(profiles.len()) > MAX_BRUSHES {
        return Err("that would make too many brushes; use fewer steps");
    }
    let turn = |k: usize| {
        // The last step of a full turn lands exactly on the first.
        let a = if k == steps && angle.abs() == 360.0 { 0.0 } else { angle * k as f64 / steps as f64 };
        DMat4::from_translation(pivot) * DMat4::from_quat(DQuat::from_axis_angle(axis, a.to_radians())) * DMat4::from_translation(-pivot)
    };
    let motion = |c: DVec3| axis.cross(c - pivot) * angle.signum();
    loft_all(profiles, &(0..=steps).map(turn).collect::<Vec<_>>(), &motion)
}

/// The moves from the start of `path` to each copy's spot along it: `count` copies at even steps,
/// or one every `spacing` units when that is above zero.
pub fn placements(path: &Path, count: usize, spacing: f64, yaw_only: bool) -> Result<Vec<DMat4>, &'static str> {
    let (samples, len) = path.measured_samples(16)?;
    let spans = path.spans();
    let m = Measured::new(&spans);
    let dists: Vec<f64> = if spacing.is_finite() && spacing > EPSILON {
        let n = ((len / spacing + 1e-9).floor().min(MAX_COPIES as f64)) as usize;
        (1..=n).map(|i| i as f64 * spacing).filter(|d| !path.closed || *d < len - 1e-6).collect()
    } else {
        let count = count.clamp(1, MAX_COPIES);
        let step = len / if path.closed { count + 1 } else { count } as f64;
        (1..=count).map(|i| i as f64 * step).collect()
    };
    if dists.is_empty() {
        return Err("the spacing is longer than the path");
    }
    // The copies' spots join the path's own samples, so rotation-minimizing frames see every bend.
    let mut all: Vec<(Sample, bool)> = samples.into_iter().map(|s| (s, false)).chain(dists.iter().filter_map(|d| Some((m.at(*d)?, true)))).collect();
    all.sort_by(|a, b| a.0.dist.total_cmp(&b.0.dist));
    let only: Vec<Sample> = all.iter().map(|a| a.0).collect();
    let frames = curve::frames(&only, path.closed);
    let (Some(f0), Some(s0)) = (frames.first(), only.first()) else { return Err("the path needs at least two points apart") };
    let start = f0.inverse();
    let yaw0 = curve::yaw(s0.tangent).unwrap_or(0.0);
    Ok(all
        .iter()
        .zip(&frames)
        .filter(|((_, copy), _)| *copy)
        .map(|((s, _), f)| {
            if yaw_only {
                let turn = curve::yaw(s.tangent).map_or(0.0, |y| y - yaw0);
                DMat4::from_translation(s.at) * DMat4::from_rotation_z(turn.to_radians()) * DMat4::from_translation(-s0.at)
            } else {
                *f * start
            }
        })
        .collect())
}

/// `motion` gives the direction a point sets off in, which side textures unroll along.
fn loft_all(profiles: &[Profile], rings: &[DMat4], motion: &dyn Fn(DVec3) -> DVec3) -> Result<Vec<Brush>, &'static str> {
    let out: Vec<Brush> = profiles.iter().flat_map(|p| loft(p, rings, motion)).collect();
    if out.is_empty() {
        return Err("nothing to build: each face must cross its path, not lie along it");
    }
    Ok(out)
}

/// How side faces along one profile edge are textured: like the face beside that edge on the
/// profile's brush, unrolled along the way the profile travels.
struct SideTex {
    src: Face,
    /// Texel coordinates at the edge's two ends.
    base: [DVec2; 2],
    /// Texels per unit travelled.
    rate: DVec2,
}

impl SideTex {
    fn new(p: &Profile, j: usize, dir: DVec3) -> Self {
        let n = p.polygon.len();
        let src = p.sides.get(j).cloned().flatten().unwrap_or_else(|| p.face.clone());
        let grad = |a: &TexAxis| if a.scale != 0.0 { a.axis / a.scale } else { DVec3::ZERO };
        let mut rate = DVec2::new(grad(&src.u).dot(dir), grad(&src.v).dot(dir));
        if !rate.length().is_finite() || rate.length() <= 1e-9 {
            rate = DVec2::new(1.0 / if src.u.scale.abs() > 1e-9 { src.u.scale.abs() } else { 1.0 }, 0.0);
        }
        let at = |k: usize| p.polygon.get(k % n).map_or(DVec2::ZERO, |q| src.texel(*q));
        Self { base: [at(j), at(j + 1)], rate, src }
    }
}

/// One convex brush between each pair of neighboring rings, where ring `k` is the profile moved by `rings[k]`.
fn loft(p: &Profile, rings: &[DMat4], motion: &dyn Fn(DVec3) -> DVec3) -> Vec<Brush> {
    let n = p.polygon.len();
    if n < 3 {
        return Vec::new();
    }
    let pts: Vec<Vec<DVec3>> = rings.iter().map(|m| p.polygon.iter().map(|q| m.transform_point3(*q)).collect()).collect();
    // How far each corner has travelled by each ring, which side textures run along.
    let mut tracks: Vec<Vec<f64>> = vec![vec![0.0; n]];
    for w in pts.windows(2) {
        let last = tracks.last().cloned().unwrap_or_default();
        tracks.push(last.iter().zip(w[0].iter().zip(&w[1])).map(|(t, (a, b))| t + a.distance(*b)).collect());
    }
    let center = p.polygon.iter().sum::<DVec3>() / n as f64;
    let normal = p.face.plane().map_or(DVec3::Z, |pl| pl.normal);
    let dir = motion(center).try_normalize().unwrap_or(normal);
    let sides: Vec<SideTex> = (0..n).map(|j| SideTex::new(p, j, dir)).collect();
    let mut out = Vec::new();
    for k in 0..rings.len().saturating_sub(1) {
        let corners: Vec<(usize, usize, DVec3)> = (k..=k + 1).flat_map(|r| pts[r].iter().enumerate().map(move |(j, q)| (r, j, *q))).collect();
        let Some(hull) = convex_hull(&corners.iter().map(|c| c.2).collect::<Vec<_>>()) else { continue };
        let mut faces = Vec::with_capacity(hull.len());
        for tri in hull {
            let Some(plane) = Plane::from_points(tri[0], tri[1], tri[2]) else { continue };
            let on: Vec<(usize, usize, DVec3)> = corners.iter().copied().filter(|c| plane.distance(c.2).abs() < EPSILON).collect();
            let full = |r: usize| on.iter().filter(|c| c.0 == r).count() == n;
            let face = match (full(k), full(k + 1)) {
                (true, false) => cap(p, &rings[k], tri),
                (false, true) => cap(p, &rings[k + 1], tri),
                _ => side(&sides, n, &plane, tri, &on, &tracks),
            };
            faces.push(face.unwrap_or_else(|| {
                let mut f = Face::new(tri, &TexDefaults { material: p.face.material.clone(), scale: p.face.u.scale });
                f.align_to_face();
                f
            }));
        }
        if let Ok(b) = Brush::pruned(faces) {
            out.push(b);
        }
    }
    out
}

/// A face across the sweep, textured as the profile face would be if moved there.
fn cap(p: &Profile, m: &DMat4, tri: [DVec3; 3]) -> Option<Face> {
    let mut f = Brush { faces: vec![p.face.clone()], ..Brush::default() }.transformed(m, true).ok()?.faces.pop()?;
    (f.id, f.points, f.disp) = (FaceId(0), tri, None);
    Some(f)
}

/// A face along the sweep, its texture fitted to the unrolled coordinates of its corners.
fn side(sides: &[SideTex], n: usize, plane: &Plane, tri: [DVec3; 3], on: &[(usize, usize, DVec3)], tracks: &[Vec<f64>]) -> Option<Face> {
    let idx: BTreeSet<usize> = on.iter().map(|c| c.1).collect();
    let j = (0..n).find(|j| idx.contains(j) && idx.contains(&((j + 1) % n)))?;
    let s = sides.get(j)?;
    let pts: Vec<(DVec3, DVec2)> = on
        .iter()
        .filter_map(|&(r, i, q)| {
            let end = if i == j {
                0
            } else if i == (j + 1) % n {
                1
            } else {
                return None;
            };
            Some((q, s.base[end] + s.rate * *tracks.get(r)?.get(i)?))
        })
        .collect();
    let (u, v) = fit(plane, &pts)?;
    Some(Face { id: FaceId(0), points: tri, u, v, rotation: 0.0, disp: None, ..s.src.clone() })
}

/// Texture axes on `plane` that give each point its texel coordinates, as nearly as one plane mapping can.
fn fit(plane: &Plane, pts: &[(DVec3, DVec2)]) -> Option<(TexAxis, TexAxis)> {
    let (e1, e2) = plane.basis();
    let mean = pts.iter().map(|p| p.0).sum::<DVec3>() / pts.len().max(1) as f64;
    let (mut m, mut ru, mut rv) = (DMat3::ZERO, DVec3::ZERO, DVec3::ZERO);
    for (p, t) in pts {
        let d = *p - mean;
        let r = DVec3::new(d.dot(e1), d.dot(e2), 1.0);
        m += DMat3::from_cols(r * r.x, r * r.y, r * r.z);
        ru += r * t.x;
        rv += r * t.y;
    }
    let det = m.determinant().abs();
    if !det.is_finite() || det <= 1e-9 {
        return None;
    }
    let inv = m.inverse();
    let axis = |c: DVec3| {
        let g = e1 * c.x + e2 * c.y;
        let len = g.length();
        (len > 1e-12 && len.is_finite()).then(|| TexAxis { axis: g / len, scale: 1.0 / len, offset: c.z - g.dot(mean) })
    };
    Some((axis(inv * ru)?, axis(inv * rv)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A box whose faces are numbered, with the side faces given materials.
    fn block(min: DVec3, max: DVec3) -> Brush {
        let mut b = Brush::cuboid(Aabb::new(min, max), &TexDefaults { material: "trim".into(), scale: 0.5 });
        for (i, f) in b.faces.iter_mut().enumerate() {
            f.id = FaceId(i as u64 + 1);
        }
        b
    }

    fn face_toward(b: &Brush, n: DVec3) -> FaceId {
        b.faces.iter().find(|f| f.plane().unwrap().normal.abs_diff_eq(n, 1e-9)).unwrap().id
    }

    fn smooth(points: &[(DVec3, DVec3)], closed: bool) -> Path {
        Path { points: points.iter().map(|(p, d)| PathPoint { pos: *p, handle_in: *p - *d, handle_out: *p + *d }).collect(), closed }
    }

    fn s_curve() -> Path {
        smooth(&[(DVec3::ZERO, DVec3::X * 256.0), (DVec3::new(512.0, 256.0, 0.0), DVec3::X * 200.0), (DVec3::new(1024.0, 0.0, 0.0), DVec3::X * 256.0)], false)
    }

    fn shared(a: &[DVec3], b: &[DVec3]) -> Vec<DVec3> {
        a.iter().filter(|p| b.iter().any(|q| q.distance(**p) < 1e-6)).copied().collect()
    }

    #[test]
    fn corners_round_into_even_bends() {
        let on_circle = |deg: f64| DVec3::new(deg.to_radians().cos(), deg.to_radians().sin(), 0.0) * 1000.0;
        let corners = |degrees: &[f64], closed: bool| Path { points: degrees.iter().map(|d| PathPoint::corner(on_circle(*d))).collect(), closed };
        for path in [corners(&[0.0, 30.0, 75.0, 90.0], false), corners(&[0.0, 90.0, 180.0, 270.0], true)] {
            for p in path.smoothed().polyline(16) {
                assert!((p.length() - 1000.0).abs() < 2.0, "points on a circle make a round bend: {}", p.length());
            }
        }
        let line = Path { points: [0.0, 100.0, 900.0].map(|x| PathPoint::corner(DVec3::X * x)).to_vec(), closed: false }.smoothed();
        assert!(line.spans().iter().all(curve::is_straight), "points in a row stay straight");
        assert_eq!(s_curve().smoothed(), s_curve(), "handles pulled by hand stay");
        for few in [vec![], vec![PathPoint::corner(DVec3::X)], vec![PathPoint::corner(DVec3::X); 3]] {
            for closed in [false, true] {
                let p = Path { points: few.clone(), closed }.smoothed();
                assert!(p.points.iter().all(|p| p.handle_in.is_finite() && p.handle_out.is_finite()));
            }
        }
    }

    #[test]
    fn splitting_a_span_keeps_its_shape() {
        let (before, mut path) = (s_curve(), s_curve());
        assert_eq!(path.split(1, 0.25, DVec3::ZERO), Some(2));
        assert_eq!(path.points.len(), 4);
        let (old, new) = (before.spans()[1], path.spans());
        for k in 0..=8 {
            let t = k as f64 / 8.0;
            assert!(curve::bezier(&new[1], t).distance(curve::bezier(&old, t * 0.25)) < 1e-9);
            assert!(curve::bezier(&new[2], t).distance(curve::bezier(&old, 0.25 + t * 0.75)) < 1e-9);
        }
        let mut sharp = Path { points: vec![PathPoint::corner(DVec3::ZERO), PathPoint::corner(DVec3::X)], closed: true };
        assert_eq!(sharp.split(1, 0.5, DVec3::Y), Some(2), "the span back to the first point");
        assert_eq!(sharp.points[2], PathPoint::corner(DVec3::Y));
        assert_eq!(sharp.split(9, 0.5, DVec3::Y), None);
    }

    /// Every brush is a closed convex solid, and each meets the next across a whole ring.
    fn check_solids(brushes: &[Brush], ring: usize) {
        for b in brushes {
            let s = b.solid().unwrap();
            let closure: DVec3 = s.faces.iter().flatten().map(|w| w.area_vector()).sum();
            assert!(closure.length() < 1e-6, "closed");
            let planes = b.planes().unwrap();
            assert!(s.vertices().all(|p| planes.iter().all(|q| q.distance(p) < 1e-6)), "convex");
            assert!(s.volume() > 1.0);
        }
        for w in brushes.windows(2) {
            assert_eq!(shared(&w[0].vertices().unwrap(), &w[1].vertices().unwrap()).len(), ring, "neighbors share a ring with no gap");
        }
    }

    /// Where two brushes share an edge between faces of one material, both faces give it the same texels.
    fn check_seams(brushes: &[Brush]) -> usize {
        let mut seams = 0;
        for w in brushes.windows(2) {
            let (sa, sb) = (w[0].solid().unwrap(), w[1].solid().unwrap());
            for (f, x) in w[0].faces.iter().zip(&sa.faces) {
                for (g, y) in w[1].faces.iter().zip(&sb.faces) {
                    let (Some(x), Some(y)) = (x, y) else { continue };
                    let common = shared(&x.0, &y.0);
                    if common.len() < 2 || f.material != g.material || f.plane().unwrap().normal.dot(g.plane().unwrap().normal) < 0.5 {
                        continue;
                    }
                    // A flat quad where the curve is not a circle can match only three corners, leaving a hair of seam.
                    for p in common {
                        assert!(f.texel(p).abs_diff_eq(g.texel(p), 0.25), "{} parts at {p:?}: {:?} {:?}", f.material, f.texel(p), g.texel(p));
                    }
                    seams += 1;
                }
            }
        }
        seams
    }

    #[test]
    fn sweeps_follow_an_s_curve_with_textures_running_on() {
        let mut b = block(DVec3::new(-16.0, -32.0, 0.0), DVec3::new(0.0, 32.0, 16.0));
        let top = face_toward(&b, DVec3::Z);
        for f in b.faces.iter_mut().filter(|f| f.id == top) {
            f.material = "road".into();
            f.u.offset = 7.0;
        }
        let profile = Profile::of(&b, face_toward(&b, DVec3::X)).unwrap();
        let brushes = sweep(&s_curve(), std::slice::from_ref(&profile), 8, 0.0, 1.0, &DMat4::IDENTITY).unwrap();
        assert_eq!(brushes.len(), 16);
        check_solids(&brushes, 4);
        assert!(check_seams(&brushes) >= 15 * 4, "every side runs on across every join");
        let first = &brushes[0];
        let start = first.faces.iter().find(|f| f.plane().unwrap().normal.abs_diff_eq(-DVec3::X, 1e-9)).unwrap();
        let p = DVec3::new(0.0, 10.0, 5.0);
        assert!(start.texel(p).abs_diff_eq(profile.face.texel(p), 1e-6), "the start keeps the profile face's mapping");
        let road: Vec<&Face> = brushes.iter().flat_map(|b| &b.faces).filter(|f| f.material == "road").collect();
        assert_eq!(road.len(), 16, "the top keeps its own material");
        // u runs along the path: one texel per half unit travelled, from the profile's own offset.
        let (corner, end) = (DVec3::new(0.0, 32.0, 16.0), brushes.last().unwrap());
        let last = end.faces.iter().rfind(|f| f.material == "road").unwrap();
        let tip = end.vertices().unwrap().into_iter().filter(|v| v.x > 1000.0 && v.z > 15.0).max_by(|a, b| a.y.total_cmp(&b.y)).unwrap();
        let travelled = last.texel(tip).x - b.faces.iter().find(|f| f.id == top).unwrap().texel(corner).x;
        assert!(travelled > 1100.0 * 2.0 && travelled < 1400.0 * 2.0, "{travelled}");
        assert!(brushes.iter().all(|b| b.vertices().unwrap().iter().all(|v| v.z > -1e-6 && v.z < 16.0 + 1e-6)), "a level path never banks");
    }

    #[test]
    fn twist_scale_and_refusals() {
        let b = block(DVec3::new(-16.0, -32.0, -16.0), DVec3::new(0.0, 32.0, 16.0));
        let profile = Profile::of(&b, face_toward(&b, DVec3::X)).unwrap();
        let line = smooth(&[(DVec3::ZERO, DVec3::ZERO), (DVec3::X * 512.0, DVec3::ZERO)], false);
        let straight = sweep(&line, std::slice::from_ref(&profile), 8, 0.0, 0.5, &DMat4::IDENTITY).unwrap();
        assert_eq!(straight.len(), 1, "a straight span is one brush");
        let end = straight[0].bounds().unwrap();
        assert!((end.max.y - 32.0).abs() < 1e-6);
        let twisted = sweep(&s_curve(), std::slice::from_ref(&profile), 8, 90.0, 1.0, &DMat4::IDENTITY).unwrap();
        check_solids(&twisted, 4);
        check_seams(&twisted);
        let flat = Profile::of(&b, face_toward(&b, DVec3::Z)).unwrap();
        assert!(sweep(&line, &[flat], 8, 0.0, 1.0, &DMat4::IDENTITY).is_err(), "a face lying along the path makes nothing");
        assert!(sweep(&Path::default(), std::slice::from_ref(&profile), 8, 0.0, 1.0, &DMat4::IDENTITY).is_err());
        let many: Vec<Profile> = (0..400).map(|_| profile.clone()).collect();
        assert!(sweep(&s_curve(), &many, 64, 0.0, 1.0, &DMat4::IDENTITY).is_err(), "too many brushes are refused");
    }

    #[test]
    fn spins_close_at_360() {
        let b = block(DVec3::new(64.0, 0.0, 0.0), DVec3::new(128.0, 16.0, 32.0));
        let profile = Profile::of(&b, face_toward(&b, -DVec3::Y)).unwrap();
        let ring = spin(std::slice::from_ref(&profile), DVec3::Z, DVec3::ZERO, 360.0, 16).unwrap();
        assert_eq!(ring.len(), 16);
        check_solids(&ring, 4);
        assert!(check_seams(&ring) >= 15 * 3);
        assert_eq!(shared(&ring[0].vertices().unwrap(), &ring[15].vertices().unwrap()).len(), 4, "the last brush meets the first");
        let volume: f64 = ring.iter().map(|b| b.solid().unwrap().volume()).sum();
        let a = std::f64::consts::TAU / 16.0;
        let want = 16.0 * 0.5 * a.sin() * (128.0f64.powi(2) - 64.0f64.powi(2)) * 32.0;
        assert!((volume - want).abs() < 1e-3, "{volume} {want}");
        let floor = block(DVec3::new(64.0, 0.0, 0.0), DVec3::new(96.0, 32.0, 16.0));
        let arch = spin(&[Profile::of(&floor, face_toward(&floor, -DVec3::Z)).unwrap()], -DVec3::Y, DVec3::ZERO, 180.0, 8).unwrap();
        assert_eq!(arch.len(), 8);
        check_solids(&arch, 4);
        assert!(arch.iter().all(|b| b.bounds().unwrap().min.z > -1e-6), "the arch rises over the axis");
        let flat = Profile::of(&b, face_toward(&b, DVec3::Z)).unwrap();
        assert!(spin(&[flat], DVec3::Z, DVec3::ZERO, 90.0, 4).is_err(), "a face turning in its own plane makes nothing");
        assert!(spin(&[profile], DVec3::ZERO, DVec3::ZERO, 90.0, 4).is_err());
    }

    fn tube() -> Tube {
        Tube {
            path: NodeId(1),
            width: 256.0,
            height: 256.0,
            sides: 8,
            wall: 16.0,
            opening: 0.0,
            floor: 50.0,
            segments: 12,
            inside: "in".into(),
            outside: "out".into(),
            scale: 1.0,
        }
    }

    fn winding(drop: f64) -> Path {
        Path::smooth(&[(0.0, 0.0, 0.0), (1024.0, 512.0, -1.0), (2048.0, -512.0, -2.0), (3072.0, 0.0, -3.0)].map(|(x, y, z)| DVec3::new(x, y, z * drop)))
    }

    /// Slopes in degrees of the inside faces a player could stand on.
    fn floors(brushes: &[Brush]) -> Vec<f64> {
        let faces = brushes.iter().flat_map(|b| b.faces.iter().zip(b.solid().unwrap().faces)).filter(|(f, w)| f.material == "in" && w.is_some());
        faces.map(|(f, _)| f.plane().unwrap().normal.z).filter(|z| *z > 1e-3).map(|z| z.acos().to_degrees()).collect()
    }

    #[test]
    fn a_tube_is_hollow_joined_and_too_steep_to_stand_in() {
        for drop in [0.0, 100.0, 256.0, 700.0] {
            let path = winding(drop);
            let t = tube();
            assert!(!t.pinches(&path));
            let brushes = t.build(&path).unwrap();
            let walls = t.profiles().unwrap().len();
            assert_eq!((walls, brushes.len()), (7, 7 * 36));
            for run in brushes.chunks(36) {
                for b in run {
                    let s = b.solid().unwrap();
                    let open: DVec3 = s.faces.iter().flatten().map(|w| w.area_vector()).sum();
                    let skin: f64 = s.faces.iter().flatten().map(|w| w.area()).sum();
                    assert!(open.length() < 1e-4 * skin && s.volume() > 1.0, "closed: {open}");
                    let planes = b.planes().unwrap();
                    assert!(s.vertices().all(|p| planes.iter().all(|q| q.distance(p) < 2.0 * EPSILON)), "convex");
                }
                for w in run.windows(2) {
                    let (a, b) = (w[0].vertices().unwrap(), w[1].vertices().unwrap());
                    let met = a.iter().filter(|p| b.iter().any(|q| q.distance(**p) < 0.02)).count();
                    assert!(met >= 4, "drop {drop}: {met} corners meet the next piece");
                }
            }
            let inside = |p: DVec3| brushes.iter().any(|b| b.planes().unwrap().iter().all(|q| q.distance(p) < -1e-6));
            assert!(path.polyline(8).into_iter().all(|p| !inside(p)), "nothing stands in the way along the path");

            let volume = |b: &Brush| b.solid().unwrap().volume();
            let shared: f64 = (0..walls)
                .flat_map(|w| (0..36).map(move |s| (w * 36 + s, (w + 1) % walls * 36 + s)))
                .filter_map(|(a, b)| brushes[a].intersect(&brushes[b]))
                .map(|b| volume(&b))
                .sum();
            assert!(shared < 1e-3 * brushes.iter().map(volume).sum::<f64>(), "walls overlap by no more than the bow of a twisted joint: {shared}");

            let slopes = floors(&brushes);
            let least = slopes.iter().copied().fold(90.0, f64::min);
            println!("drop {drop}: floor {least:.2} degrees or more, overlap {shared:.1}");
            assert!(least > 49.8 && least.to_radians().cos() < 0.7, "drop {drop}: {least}");
        }
        let corners = [(0.0, 0.0), (1024.0, 0.0), (1024.0, 1024.0)].map(|(x, y)| PathPoint::corner(DVec3::new(x, y, 0.0)));
        let drawn = Path { points: corners.to_vec(), closed: false };
        assert!(!tube().pinches(&drawn) && tube().build(&drawn).unwrap().len() == 7 * 24, "a drawn corner becomes a bend");
        let round = floors(&Tube { floor: 0.0, ..tube() }.build(&winding(100.0)).unwrap());
        assert!(round.iter().any(|a| *a < 20.0), "a round floor has a bottom to stand on");
    }

    #[test]
    fn a_tube_keeps_its_size_and_opens_at_the_top() {
        let line = Path { points: [DVec3::ZERO, DVec3::X * 512.0].map(PathPoint::corner).to_vec(), closed: false };
        let bounds = |t: &Tube| t.build(&line).unwrap().iter().map(|b| b.bounds().unwrap()).reduce(|a, b| a.union(&b)).unwrap();
        for sides in 3..=33 {
            let b = bounds(&Tube { sides, floor: 0.0, width: 200.0, wall: 4.0, ..tube() });
            assert!(b.min.distance(DVec3::new(0.0, -100.0, -128.0)) < 1e-6 && b.max.distance(DVec3::new(512.0, 100.0, 128.0)) < 1e-6, "{sides}: {b:?}");
            let v = Tube { sides, wall: 4.0, ..tube() };
            assert!(floors(&v.build(&line).unwrap()).iter().all(|a| *a > 50.0 - 1e-6), "{sides} sides");
        }
        let area = |o: &[DVec3]| Winding(o.to_vec()).area();
        let [outer, inner] = tube().outlines().unwrap();
        let volume = |t: &Tube| t.build(&line).unwrap().iter().map(|b| b.solid().unwrap().volume()).sum::<f64>();
        assert!((volume(&tube()) - (area(&outer) - area(&inner)) * 512.0).abs() < 1e-3, "straight walls neither overlap nor leave gaps");

        for opening in [10.0, 60.0, 90.0, 180.0, 250.0] {
            for floor in [0.0, 50.0] {
                let made = Tube { opening, floor, ..tube() }.build(&line).unwrap();
                let turned = |p: DVec3| p.y.abs().atan2(p.z).to_degrees();
                let least = made.iter().flat_map(|b| b.vertices().unwrap()).map(turned).fold(180.0, f64::min);
                assert!((least - opening / 2.0).abs() < 1e-6, "{opening} degrees open: {least}");
                check_solids(&made[..1], 0);
            }
        }
        assert_eq!(bounds(&Tube { opening: 180.0, ..tube() }).max.z, 0.0, "half a turn leaves the lower half");

        for bad in [Tube { wall: 200.0, ..tube() }, Tube { width: f64::NAN, ..tube() }, Tube { height: 0.0, ..tube() }] {
            assert!(bad.build(&line).is_err());
        }
        let odd = Tube { sides: usize::MAX, segments: usize::MAX, opening: f64::NAN, floor: f64::INFINITY, scale: 0.0, ..tube() };
        assert!(odd.build(&line).is_ok(), "a damaged file's settings are kept in range");
        assert!(tube().pinches(&Path::smooth(&[DVec3::ZERO, DVec3::X * 200.0, DVec3::new(200.0, 60.0, 0.0), DVec3::Y * 60.0])), "a hairpin is too tight");
    }

    #[test]
    fn copies_spread_along_the_path() {
        let line = smooth(&[(DVec3::ZERO, DVec3::ZERO), (DVec3::X * 400.0, DVec3::ZERO)], false);
        let at = |m: &[DMat4]| m.iter().map(|m| m.transform_point3(DVec3::ZERO).x.round()).collect::<Vec<_>>();
        assert_eq!(at(&placements(&line, 4, 0.0, false).unwrap()), vec![100.0, 200.0, 300.0, 400.0]);
        assert_eq!(at(&placements(&line, 4, 150.0, false).unwrap()), vec![150.0, 300.0]);
        assert!(placements(&line, 4, 500.0, false).is_err());
        let r = 256.0;
        let k = 0.5523 * r;
        let circle = smooth(
            &[
                (DVec3::new(r, 0.0, 0.0), DVec3::Y * k),
                (DVec3::new(0.0, r, 0.0), -DVec3::X * k),
                (DVec3::new(-r, 0.0, 0.0), -DVec3::Y * k),
                (DVec3::new(0.0, -r, 0.0), DVec3::X * k),
            ],
            true,
        );
        let copies = placements(&circle, 3, 0.0, true).unwrap();
        assert_eq!(copies.len(), 3);
        let half = copies[1];
        assert!(half.transform_point3(DVec3::new(r, 0.0, 0.0)).distance(DVec3::new(-r, 0.0, 0.0)) < 1.0, "the middle copy is across the loop");
        assert!(half.transform_vector3(DVec3::Y).distance(-DVec3::Y) < 1e-3, "and turned to face along it");
        let full = placements(&circle, 3, 0.0, false).unwrap();
        assert!(full[0].transform_vector3(DVec3::Z).distance(DVec3::Z) < 1e-9, "a level loop keeps copies upright");
    }
}
