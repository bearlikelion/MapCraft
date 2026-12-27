//! SURGE surf ramps as brushes: a cross-section swept along a path of frames, one convex brush
//! per path segment and cross-section part. Ported from SurfsUpSDK's `surf_ramp_math.gd`; lengths
//! are map units, the path starts at the origin heading -X with Z up.

use glam::{DAffine3, DVec2, DVec3};
use mapcraft_geom::curve::{self, Measured, Sample, Span};

const EPSILON: f64 = 1e-6;
/// How far a face's fourth corner may sit off the plane of the other three before it is split.
const TWIST: f64 = 1e-3;
const BANK_EASE_FRACTION: f64 = 0.2;
pub const SURF_MIN_ANGLE: f64 = 45.573;
/// How far past the segment angle two pieces of a drawn bend may meet, since its curve tightens within a piece.
pub const JOINT_SLACK: f64 = 1.3;
const CURVED_SEGMENTS_MIN: usize = 3;
const MAX_PIECES: usize = 4096;
/// Degrees of turn per curve segment above which seams start to catch players.
pub const MAX_SEGMENT_DEGREES: f64 = 5.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    Wedge,
    Thin,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Surf {
    Left,
    Right,
    Both,
    /// A trough: two half ramps facing each other across a floor `ridge` wide.
    Inside,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    Straight,
    Left,
    Right,
    Up,
    Down,
    Dip,
    Arc,
    Spiral,
    SCurve,
    /// Along [`Ramp::path`].
    Path,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Turn {
    Right,
    Left,
}

/// What closes the ends of an open ramp.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cap {
    None,
    /// The surf face turns around the end.
    Round,
    /// The end narrows to a nose.
    Point,
    /// The end leans out toward its base, or toward its top.
    Slope,
    Undercut,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Clip {
    None,
    /// Only what is inside the clip shape stays.
    Keep,
    /// What is inside the clip shape goes.
    Cut,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    Surf,
    /// The flat top, or a trough's floor.
    Ridge,
    /// The strip below the foot of a surf face; `under` when it faces down like the bottom, as on thin ramps.
    Tip {
        under: bool,
    },
    /// The long side behind a surf face.
    Back,
    /// Closes an end of the ramp.
    End,
    Bottom,
    /// A side that a clip cut.
    Side,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Ramp {
    pub shape: Shape,
    pub turn: Turn,
    /// Straight length, or the turn radius at the ramp's center line.
    pub size: f64,
    pub angle: f64,
    pub rise: f64,
    pub bank: f64,
    pub smoothness: usize,
    pub style: Style,
    pub surf: Surf,
    pub width: f64,
    pub height: f64,
    pub tip: f64,
    pub thickness: f64,
    /// Height lost over the ramp's length.
    pub drop: f64,
    /// Width of a flat top on the peak, or of the floor of an inside ramp.
    pub ridge: f64,
    /// Space left between consecutive pieces.
    pub gap: f64,
    /// How far a straight ramp's base reaches past its top at each end; negative undercuts.
    pub end_slope: f64,
    /// Straight runs before and after a curve.
    pub lead_in: f64,
    pub lead_out: f64,
    /// Trim bands along each surf face from its top and from its bottom edge, measured down the face.
    pub trim_top: f64,
    pub trim_bottom: f64,
    /// How far trim stands off the surf face.
    pub trim_depth: f64,
    /// The line a path ramp's base is centered on, and whether it ends where it starts.
    pub path: Vec<Span>,
    pub closed: bool,
    /// Most degrees a path ramp turns within one piece.
    pub segment_angle: f64,
    pub cap: Cap,
    /// How far a cap reaches; 0 matches the cross-section's width, so a round one keeps the surf angle.
    pub cap_length: f64,
    /// Takes the caps' room from the ramp instead of adding it.
    pub cap_cut: bool,
    /// Pieces in each quarter turn of a round cap.
    pub cap_segments: usize,
    pub clip: Clip,
    /// A convex outline over the cross-section, counter-clockwise.
    pub clip_shape: Vec<DVec2>,
    /// Keeps what the clip takes off, as trim.
    pub keep_clipped: bool,
}

impl Default for Ramp {
    fn default() -> Self {
        Self {
            shape: Shape::Straight,
            turn: Turn::Right,
            size: 1024.0,
            angle: 90.0,
            rise: 512.0,
            bank: 0.0,
            smoothness: 16,
            style: Style::Wedge,
            surf: Surf::Left,
            width: 416.0,
            height: 512.0,
            tip: 64.0,
            thickness: 64.0,
            drop: 0.0,
            ridge: 0.0,
            gap: 0.0,
            end_slope: 0.0,
            lead_in: 0.0,
            lead_out: 0.0,
            trim_top: 0.0,
            trim_bottom: 0.0,
            trim_depth: 1.0,
            path: Vec::new(),
            closed: false,
            segment_angle: MAX_SEGMENT_DEGREES,
            cap: Cap::None,
            cap_length: 0.0,
            cap_cut: false,
            cap_segments: 6,
            clip: Clip::None,
            clip_shape: Vec::new(),
            keep_clipped: false,
        }
    }
}

/// A texture axis in map units, `p . axis + offset`, before the texture scale divides it.
pub type UvAxis = (DVec3, f64);

/// A brush face: three points clockwise seen from outside, what part of the ramp it is, and its texture.
pub struct Face {
    pub points: [DVec3; 3],
    pub slot: Slot,
    pub uv: Option<(UvAxis, UvAxis)>,
    /// Pressed against another piece of the same ramp, so never seen.
    pub inner: bool,
    /// The face's `part` attribute, by which paint finds it on a ramp of other sizes; empty on inner faces.
    pub part: String,
}

impl Face {
    pub fn normal(&self) -> DVec3 {
        let [a, b, c] = self.points;
        (a - b).cross(c - b).normalize_or_zero()
    }
}

/// One brush, as the faces that bound it.
pub struct Piece {
    pub faces: Vec<Face>,
    /// Part of a cap on the ramp's end.
    pub cap: bool,
}

/// The surfable line across the cross-section, including any flat ridge or trough floor.
pub fn slope_line(surf: Surf, width: f64, height: f64, ridge: f64) -> Vec<DVec2> {
    let (half, g) = (width * 0.5, ridge.max(0.0) * 0.5);
    let mut line = match surf {
        Surf::Both => vec![DVec2::new(-width - g, 0.0), DVec2::new(-g, height), DVec2::new(g, height), DVec2::new(width + g, 0.0)],
        Surf::Left => vec![DVec2::new(half, 0.0), DVec2::new(-half, height), DVec2::new(-half - 2.0 * g, height)],
        Surf::Right => vec![DVec2::new(-half, 0.0), DVec2::new(half, height), DVec2::new(half + 2.0 * g, height)],
        Surf::Inside => vec![DVec2::new(-width - g, height), DVec2::new(-g, 0.0), DVec2::new(g, 0.0), DVec2::new(width + g, height)],
    };
    line.dedup_by(|a, b| same(*a, *b));
    line
}

pub fn slope_angle(width: f64, height: f64) -> f64 {
    if width <= EPSILON {
        return 90.0;
    }
    height.max(0.0).atan2(width).to_degrees()
}

fn same(a: DVec2, b: DVec2) -> bool {
    (a.x - b.x).abs() <= EPSILON && (a.y - b.y).abs() <= EPSILON
}

fn signed_area(points: &[DVec2]) -> f64 {
    (0..points.len()).map(|i| points[i].perp_dot(points[(i + 1) % points.len()])).sum::<f64>() * 0.5
}

/// Drops repeated points and makes the polygon counter-clockwise.
fn close(points: Vec<DVec2>) -> Vec<DVec2> {
    let mut out: Vec<DVec2> = Vec::new();
    for p in points {
        if out.last().is_none_or(|l| !same(p, *l)) {
            out.push(p);
        }
    }
    while out.len() > 1 && out.first().zip(out.last()).is_some_and(|(a, b)| same(*a, *b)) {
        out.pop();
    }
    if signed_area(&out) < 0.0 {
        out.reverse();
    }
    out
}

fn down_normal(a: DVec2, b: DVec2) -> DVec2 {
    let d = (b - a).normalize_or_zero();
    let n = DVec2::new(-d.y, d.x);
    if n.y < 0.0 { n } else { -n }
}

fn offset_polyline(points: &[DVec2], thickness: f64) -> Vec<DVec2> {
    let normals: Vec<DVec2> = points.windows(2).map(|w| down_normal(w[0], w[1])).collect();
    let (Some(first), Some(last)) = (normals.first(), normals.last()) else { return Vec::new() };
    let mut out = vec![points[0] + *first * thickness];
    for i in 1..points.len() - 1 {
        let (a0, da) = (points[i - 1] + normals[i - 1] * thickness, points[i] - points[i - 1]);
        let (b0, db) = (points[i] + normals[i] * thickness, points[i + 1] - points[i]);
        let den = da.perp_dot(db);
        out.push(if den.abs() < EPSILON { b0 } else { a0 + da * ((b0 - a0).perp_dot(db) / den) });
    }
    out.push(points[points.len() - 1] + *last * thickness);
    out
}

/// The convex parts of the cross-section, each counter-clockwise; empty when the dimensions
/// cannot make a ramp.
pub fn profile_parts(r: &Ramp) -> Vec<Vec<DVec2>> {
    if r.width <= EPSILON || r.height <= EPSILON {
        return Vec::new();
    }
    let line = slope_line(r.surf, r.width, r.height, r.ridge);
    if r.style == Style::Thin {
        if r.thickness <= EPSILON {
            return Vec::new();
        }
        let offset = offset_polyline(&line, r.thickness);
        // A thin ramp bends at the peak, so each slope gets its own brush.
        return (0..line.len() - 1).map(|i| close(vec![line[i], line[i + 1], offset[i + 1], offset[i]])).collect();
    }
    // A wedge is the area under the slope line down to the tip's slab below it, split where it stops being convex.
    let down = |p: DVec2| DVec2::new(p.x, -r.tip.max(0.0));
    if r.surf == Surf::Inside {
        // A floor on the ground has no area and would cover the real floor with a hidden face.
        return line.windows(2).map(|w| close(vec![down(w[0]), down(w[1]), w[1], w[0]])).filter(|p| p.len() >= 3).collect();
    }
    let (Some(first), Some(last)) = (line.first(), line.last()) else { return Vec::new() };
    let mut pts = vec![down(*first)];
    pts.extend(line.iter().copied());
    pts.push(down(*last));
    vec![close(pts)]
}

fn convex(p: &[DVec2]) -> bool {
    let n = p.len();
    n >= 3 && (0..n).all(|i| (p[(i + 1) % n] - p[i]).perp_dot(p[(i + 2) % n] - p[(i + 1) % n]) > EPSILON)
}

/// Slabs standing `trim_depth` off the surf line within `trim_top` of its highest points and `trim_bottom` of its lowest, one convex part per line segment.
fn trim_parts(r: &Ramp) -> Vec<Vec<DVec2>> {
    if r.trim_depth <= EPSILON || r.width <= EPSILON || r.height <= EPSILON {
        return Vec::new();
    }
    let line = slope_line(r.surf, r.width, r.height, r.ridge);
    let Some(last) = line.len().checked_sub(1).filter(|n| *n > 0) else { return Vec::new() };
    let at: Vec<f64> = std::iter::once(0.0)
        .chain(line.windows(2).scan(0.0, |s, w| {
            *s += w[0].distance(w[1]);
            Some(*s)
        }))
        .collect();
    let (lo, hi) = line.iter().fold((f64::MAX, f64::MIN), |(lo, hi), p| (lo.min(p.y), hi.max(p.y)));
    let mut spans = Vec::new();
    for (band, level) in [(r.trim_top, hi), (r.trim_bottom, lo)] {
        let on = |i: usize| line.get(i).is_some_and(|p| (p.y - level).abs() <= EPSILON);
        if band > EPSILON {
            // A flat ridge or trough floor at that level is trimmed whole.
            spans.extend((0..line.len()).filter(|i| on(*i)).map(|i| (at[i] - band, at[if on(i + 1) { i + 1 } else { i }] + band)));
        }
    }
    spans.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut merged: Vec<(f64, f64)> = Vec::new();
    for (a, b) in spans {
        match merged.last_mut() {
            Some(m) if a <= m.1 => m.1 = m.1.max(b),
            _ => merged.push((a, b)),
        }
    }
    // Ends within a unit of a corner move onto it, so no sliver is left past the corner.
    let snap = |t: f64| at.iter().copied().find(|v| (v - t).abs() < 1.0).unwrap_or(t).clamp(0.0, at[last]);
    let point = |t: f64| {
        let k = at.partition_point(|v| *v <= t).clamp(1, last);
        let span = at[k] - at[k - 1];
        if span <= EPSILON { line[k] } else { line[k - 1].lerp(line[k], (t - at[k - 1]) / span) }
    };
    let mut parts = Vec::new();
    for (a, b) in merged.into_iter().map(|(a, b)| (snap(a), snap(b))) {
        let mut band = vec![point(a)];
        band.extend(line.iter().zip(&at).filter(|(_, s)| **s > a + EPSILON && **s < b - EPSILON).map(|(p, _)| *p));
        band.push(point(b));
        band.dedup_by(|x, y| same(*x, *y));
        let outer = offset_polyline(&band, -r.trim_depth);
        parts.extend(band.windows(2).zip(outer.windows(2)).map(|(i, o)| close(vec![i[0], i[1], o[1], o[0]])).filter(|p| convex(p)));
    }
    parts
}

/// The part of convex, counter-clockwise `part` left of the line from `a` to `b`.
fn left_of(part: &[DVec2], a: DVec2, b: DVec2) -> Option<Vec<DVec2>> {
    let dir = (b - a).normalize_or_zero();
    let side = |p: DVec2| dir.perp_dot(p - a);
    let mut out = Vec::new();
    for (i, &p) in part.iter().enumerate() {
        let q = part[(i + 1) % part.len()];
        let (sp, sq) = (side(p), side(q));
        if sp >= -EPSILON {
            out.push(p);
        }
        if (sp > EPSILON && sq < -EPSILON) || (sp < -EPSILON && sq > EPSILON) {
            out.push(p.lerp(q, sp / (sp - sq)));
        }
    }
    let out = close(out);
    (out.len() >= 3 && signed_area(&out) > 1e-3).then_some(out)
}

/// Convex `parts` split into what lies inside convex `shape` and what lies outside, as convex parts.
fn split(parts: &[Vec<DVec2>], shape: &[DVec2]) -> [Vec<Vec<DVec2>>; 2] {
    let (mut inside, mut outside) = (Vec::new(), Vec::new());
    for part in parts {
        let mut rest = Some(part.clone());
        for (i, &a) in shape.iter().enumerate() {
            let b = shape[(i + 1) % shape.len()];
            let Some(p) = rest else { break };
            outside.extend(left_of(&p, b, a));
            rest = left_of(&p, a, b);
        }
        inside.extend(rest);
    }
    [inside, outside]
}

/// `parts` as the clip leaves them, and what it takes off.
fn clipped(r: &Ramp, parts: Vec<Vec<DVec2>>) -> [Vec<Vec<DVec2>>; 2] {
    let [inside, outside] = match r.clip {
        Clip::None => return [parts, Vec::new()],
        _ => split(&parts, &r.clip_shape),
    };
    if r.clip == Clip::Keep { [inside, outside] } else { [outside, inside] }
}

/// An outline as typed, such as `0 0, 64 0, 64 64`, when it is convex.
pub fn outline(text: &str) -> Option<Vec<DVec2>> {
    let numbers = text.split(|c: char| c == ',' || c.is_whitespace()).filter(|t| !t.is_empty()).map(|t| t.parse().ok());
    let numbers: Vec<f64> = numbers.collect::<Option<_>>()?;
    let points = close(numbers.chunks(2).map(|c| Some(DVec2::new(*c.first()?, *c.get(1)?)).filter(|p| p.is_finite())).collect::<Option<_>>()?);
    let behind = |a: DVec2, b: DVec2| points.iter().all(|p| (b - a).normalize_or_zero().perp_dot(*p - a) >= -EPSILON);
    let edges = points.iter().zip(points.iter().cycle().skip(1));
    (signed_area(&points) > EPSILON && edges.into_iter().all(|(a, b)| behind(*a, *b))).then_some(points)
}

/// Whether the edge from `a` to `b` lies on a segment of `line`.
fn on_line(a: DVec2, b: DVec2, line: &[DVec2]) -> bool {
    line.windows(2).any(|w| {
        let (d, len) = ((w[1] - w[0]).normalize_or_zero(), w[0].distance(w[1]));
        [a, b].iter().all(|p| d.perp_dot(*p - w[0]).abs() < 1e-4 && (-1e-4..=len + 1e-4).contains(&d.dot(*p - w[0])))
    })
}

/// What the edge from `a` to `b` is of a ramp surfed on `line`, whose cross-section is `whole` before any clip.
fn edge_slot(a: DVec2, b: DVec2, line: &[DVec2], whole: &[Vec<DVec2>]) -> Slot {
    let level = (a.y - b.y).abs() <= EPSILON;
    if on_line(a, b, line) {
        return if level { Slot::Ridge } else { Slot::Surf };
    }
    let under = (b - a).normalize_or_zero().x > 0.5;
    let edge = whole.iter().flat_map(|p| p.iter().zip(p.iter().cycle().skip(1))).find(|(c, d)| on_line(a, b, &[**c, **d]));
    let foot = |p: DVec2| on_line(p, p, line) && line.iter().all(|q| p.y <= q.y + EPSILON);
    let (c, d) = edge.map_or((a, b), |(c, d)| (*c, *d));
    if !level && (foot(c) || foot(d)) {
        Slot::Tip { under }
    } else if under {
        Slot::Bottom
    } else if edge.is_some() {
        Slot::Back
    } else {
        Slot::Side
    }
}

pub fn is_closed(r: &Ramp) -> bool {
    match r.shape {
        Shape::Path => r.closed,
        Shape::Straight | Shape::SCurve => false,
        _ => (r.angle - 360.0).abs() <= EPSILON && (r.shape != Shape::Spiral || r.rise.abs() < EPSILON),
    }
}

fn translation(x: f64, y: f64, z: f64) -> DAffine3 {
    DAffine3::from_translation(DVec3::new(x, y, z))
}

fn turn_about(theta: f64, radius: f64, sign: f64) -> DAffine3 {
    let offset = translation(0.0, sign * radius, 0.0);
    offset * DAffine3::from_axis_angle(DVec3::Z, -sign * theta) * offset.inverse()
}

fn pitch(theta: f64, radius: f64, sign: f64) -> DAffine3 {
    let offset = translation(0.0, 0.0, sign * radius);
    offset * DAffine3::from_axis_angle(DVec3::Y, sign * theta) * offset.inverse()
}

fn smoothstep(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn bank_weight(t: f64, closed: bool) -> f64 {
    if closed { 1.0 } else { smoothstep(t / BANK_EASE_FRACTION).min(smoothstep((1.0 - t) / BANK_EASE_FRACTION)) }
}

fn turn_sign(turn: Turn) -> f64 {
    if turn == Turn::Right { 1.0 } else { -1.0 }
}

fn turn_sign_at(shape: Shape, t: f64, turn: Turn) -> f64 {
    match shape {
        Shape::Left => -1.0,
        Shape::Right => 1.0,
        Shape::Spiral => turn_sign(turn),
        Shape::SCurve if t <= 0.5 => turn_sign(turn),
        Shape::SCurve => -turn_sign(turn),
        _ => 0.0,
    }
}

/// Length of the ramp's center line, over which `drop` and `gap` are spread.
pub fn path_length(r: &Ramp) -> f64 {
    let a = r.angle.to_radians();
    match r.shape {
        Shape::Straight => r.size,
        Shape::Up | Shape::Dip => (r.size + r.height) * a,
        _ => r.size * a,
    }
    .abs()
}

/// The ramp stretched by `s` along its own axes, keeping its angles; a curve stays round, following whichever axis of its plane was stretched more.
pub fn scaled(r: &Ramp, s: DVec3) -> Ramp {
    let more = |a: f64, b: f64| if a.ln().abs() >= b.ln().abs() { a } else { b };
    let (along, across, up) = match r.shape {
        Shape::Straight => (s.x, s.y, s.z),
        Shape::Up | Shape::Down | Shape::Arc | Shape::Dip => (more(s.x, s.z), s.y, more(s.x, s.z)),
        _ => (more(s.x, s.y), more(s.x, s.y), s.z),
    };
    let slope = DVec2::new(r.width, r.height);
    let stretched = DVec2::new(across * slope.x, up * slope.y).length();
    // A slab's depth across its slope scales with the cross-section's area over the slope's length.
    let depth = across * up * slope.length() / stretched.max(EPSILON);
    let down_slope = stretched / slope.length().max(EPSILON);
    // Caps as long as the ramp is wide grow with the width, so the rest of a straight ramp makes up the length.
    let caps = if r.shape == Shape::Straight && r.cap != Cap::None && !r.cap_cut && r.cap_length <= EPSILON { 2.0 * cap_width(r) } else { 0.0 };
    // Settings this shape and style ignore stay as they are.
    let used = |yes: bool, k: f64| if yes { k } else { 1.0 };
    Ramp {
        size: ((r.size + caps) * along - caps * across).max(0.0),
        gap: r.gap * along,
        end_slope: r.end_slope * used(r.shape == Shape::Straight, along),
        lead_in: r.lead_in * along,
        lead_out: r.lead_out * along,
        width: r.width * across,
        ridge: r.ridge * across,
        height: r.height * up,
        tip: r.tip * used(r.style == Style::Wedge, up),
        thickness: r.thickness * used(r.style == Style::Thin, depth),
        drop: r.drop * s.z,
        rise: r.rise * used(r.shape == Shape::Spiral, s.z),
        trim_top: r.trim_top * down_slope,
        trim_bottom: r.trim_bottom * down_slope,
        trim_depth: r.trim_depth * depth,
        cap_length: r.cap_length * along,
        clip_shape: r.clip_shape.iter().map(|p| *p * DVec2::new(across, up)).collect(),
        ..r.clone()
    }
}

fn frame(r: &Ramp, t: f64) -> DAffine3 {
    let theta = r.angle.to_radians() * t;
    translation(0.0, 0.0, -r.drop * t)
        * match r.shape {
            Shape::Straight => translation(-r.size * t, 0.0, 0.0),
            Shape::Left => turn_about(theta, r.size, -1.0),
            Shape::Right => turn_about(theta, r.size, 1.0),
            Shape::Spiral => translation(0.0, 0.0, r.rise * t) * turn_about(theta, r.size, turn_sign(r.turn)),
            Shape::SCurve => {
                let sign = turn_sign(r.turn);
                let half = r.angle.to_radians() * 0.5;
                if theta <= half { turn_about(theta, r.size, sign) } else { turn_about(half, r.size, sign) * turn_about(theta - half, r.size, -sign) }
            }
            Shape::Up | Shape::Dip => pitch(theta, r.size + r.height, 1.0),
            Shape::Down | Shape::Arc => pitch(theta, r.size, -1.0),
            Shape::Path => DAffine3::IDENTITY,
        }
}

/// Points along a drawn path, a new one wherever it turned by the segment angle, so straights take one piece and tight bends many.
fn path_samples(r: &Ramp) -> Vec<Sample> {
    const FINE: usize = 64;
    let m = Measured::new(&r.path);
    let mut joints = m.samples(1, r.closed).into_iter();
    let mut out = Vec::new();
    for (i, span) in r.path.iter().enumerate() {
        let (a, b) = m.span_range(i);
        if b - a < 1e-6 {
            continue;
        }
        out.extend(joints.next());
        if curve::is_straight(span) {
            continue;
        }
        let fine: Vec<Sample> = (0..=FINE).filter_map(|k| m.at(a + (b - a) * k as f64 / FINE as f64)).collect();
        let mut turned = vec![0.0];
        for w in fine.windows(2) {
            let turn = w[0].tangent.angle_between(w[1].tangent).to_degrees();
            turned.push(turned[turned.len() - 1] + if turn.is_finite() { turn } else { 0.0 });
        }
        let total = turned[turned.len() - 1];
        let pieces = (total / r.segment_angle.max(0.1) - 1e-3).ceil().clamp(1.0, 1024.0) as usize;
        for c in 1..pieces {
            let turn = total * c as f64 / pieces as f64;
            let k = turned.partition_point(|t| *t < turn).clamp(1, FINE);
            let within = (turn - turned[k - 1]) / (turned[k] - turned[k - 1]).max(EPSILON);
            out.extend(m.at(a + (b - a) * (k as f64 - 1.0 + within.clamp(0.0, 1.0)) / FINE as f64));
        }
    }
    out.extend(joints.next());
    out
}

/// Frames along a drawn path, leaning into each turn by how tight it is next to the tightest.
fn path_frames(r: &Ramp) -> Vec<DAffine3> {
    let samples = path_samples(r);
    let (n, last) = (samples.len(), samples.len().saturating_sub(1));
    // Where the neighbors of a sample are; a closed path's last sample is its first again.
    let around = |i: usize| match (i, r.closed) {
        (0, true) => (last.saturating_sub(1), 1.min(last)),
        (i, true) if i == last => (last.saturating_sub(1), 1.min(last)),
        _ => (i.saturating_sub(1), (i + 1).min(last)),
    };
    let mut lean = vec![0.0; n];
    if r.bank.abs() > EPSILON && n > 2 {
        for (i, l) in lean.iter_mut().enumerate() {
            let (a, b) = around(i);
            let (t0, t1) = (samples[a].tangent.truncate(), samples[b].tangent.truncate());
            let run = samples[a].at.distance(samples[i].at) + samples[i].at.distance(samples[b].at);
            *l = -t0.perp_dot(t1).atan2(t0.dot(t1)) / run.max(EPSILON);
        }
        // Eases the lean in and out, so it never jumps where a straight meets a bend.
        for _ in 0..8 {
            lean = (0..n).map(|i| (lean[around(i).0] + 2.0 * lean[i] + lean[around(i).1]) * 0.25).collect();
        }
        let most = lean.iter().fold(0.0_f64, |m, l| m.max(l.abs()));
        lean.iter_mut().for_each(|l| *l *= if most > 1e-9 { -r.bank.to_radians() / most } else { 0.0 });
    }
    let mut out: Vec<DAffine3> = curve::frames(&samples, r.closed)
        .into_iter()
        .zip(lean)
        // Ramps run along -X, paths along +X.
        .map(|(m, roll)| DAffine3::from_mat4(m) * DAffine3::from_axis_angle(DVec3::Z, std::f64::consts::PI) * DAffine3::from_axis_angle(DVec3::X, roll))
        .collect();
    if r.closed {
        out.pop();
    }
    out
}

/// Degrees between the directions of the two consecutive pieces that turn the most.
pub fn sharpest_joint(r: &Ramp) -> f64 {
    let at: Vec<DVec3> = frames(r).iter().map(|f| f.translation).collect();
    let step = |i: usize| at[(i + 1) % at.len()] - at[i % at.len()];
    let joints = if is_closed(r) { at.len() } else { at.len().saturating_sub(2) };
    (0..joints).map(|i| step(i).angle_between(step(i + 1)).to_degrees()).filter(|a| a.is_finite()).fold(0.0, f64::max)
}

pub fn frames(r: &Ramp) -> Vec<DAffine3> {
    if r.shape == Shape::Path {
        return path_frames(r);
    }
    let closed = is_closed(r);
    // A straight ramp needs pieces only when gaps break it up.
    let segments = if r.shape == Shape::Straight && r.gap <= EPSILON { 1 } else { r.smoothness.clamp(CURVED_SEGMENTS_MIN, 256) };
    let count = if closed { segments } else { segments + 1 };
    let mut out: Vec<DAffine3> = (0..count)
        .map(|i| {
            let t = i as f64 / segments as f64;
            let mut f = frame(r, t);
            if r.bank.abs() > EPSILON {
                let roll = -turn_sign_at(r.shape, t, r.turn) * r.bank.to_radians() * bank_weight(t, closed);
                f *= DAffine3::from_axis_angle(DVec3::X, roll);
            }
            f
        })
        .collect();
    if matches!(r.shape, Shape::Arc | Shape::Dip) {
        let middle = frame(r, 0.5).inverse();
        out.iter_mut().for_each(|f| *f = middle * *f);
    }
    if !closed {
        let slope = if path_length(r) > EPSILON { r.drop / path_length(r) } else { 0.0 };
        if r.lead_in > EPSILON
            && let Some(first) = out.first().copied()
        {
            out.insert(0, translation(0.0, 0.0, slope * r.lead_in) * first * translation(r.lead_in, 0.0, 0.0));
        }
        if r.lead_out > EPSILON
            && let Some(last) = out.last().copied()
        {
            out.push(translation(0.0, 0.0, -slope * r.lead_out) * last * translation(-r.lead_out, 0.0, 0.0));
        }
    }
    out
}

fn local(p: DVec2) -> DVec3 {
    DVec3::new(0.0, p.x, p.y)
}

/// Distance down the outline from its highest corner to each corner, walking whichever way runs downhill.
fn down_from_top(part: &[DVec2]) -> Vec<f64> {
    let n = part.len();
    let top = (0..n).max_by(|i, j| part[*i].y.total_cmp(&part[*j].y)).unwrap_or(0);
    let mut out = vec![f64::INFINITY; n];
    out[top] = 0.0;
    for step in [1, n.saturating_sub(1)] {
        let (mut i, mut d) = (top, 0.0);
        for _ in 1..n {
            let k = (i + step) % n;
            if part[k].y > part[i].y + EPSILON {
                break;
            }
            d += part[i].distance(part[k]);
            out[k] = out[k].min(d);
            i = k;
        }
    }
    out.into_iter().map(|d| if d.is_finite() { d } else { 0.0 }).collect()
}

/// The face through `tri` turned to point along `out`; none when the points are in a line.
fn facing(tri: [DVec3; 3], out: DVec3, slot: Slot, uv: Option<(UvAxis, UvAxis)>) -> Option<Face> {
    let n = (tri[0] - tri[1]).cross(tri[2] - tri[1]);
    if n.length() <= EPSILON {
        return None;
    }
    Some(Face { points: if n.dot(out) < 0.0 { [tri[2], tri[1], tri[0]] } else { tri }, slot, uv, inner: false, part: String::new() })
}

/// Texture flat on a face with v running down it, as Align to Face does.
fn facing_uv(n: DVec3) -> Option<(UvAxis, UvAxis)> {
    let n = n.normalize_or_zero();
    let v = (n * n.z - DVec3::Z).normalize_or_zero();
    (v != DVec3::ZERO && n.z.abs() < 0.999).then(|| ((n.cross(v), 0.0), (v, 0.0)))
}

/// Texture like SURGE's Follow Active Quads: u runs `along` the center line, v down the outline from `below` its top.
fn strip_uv(a: DAffine3, b: DAffine3, along: (f64, f64), (p, q): (DVec2, DVec2), below: (f64, f64), out: DVec3) -> Option<(UvAxis, UvAxis)> {
    let (hi, lo, top) = if p.y >= q.y { (p, q, below.0) } else { (q, p, below.1) };
    let mid = local((p + q) * 0.5);
    let (ma, mb) = (a.transform_point3(mid), b.transform_point3(mid));
    let len = ma.distance(mb);
    if len <= EPSILON {
        return None;
    }
    let dir = (mb - ma) / len;
    let down = a.transform_vector3(local(lo - hi)) + b.transform_vector3(local(lo - hi));
    let v = (down - dir * down.dot(dir)).normalize_or_zero();
    if v == DVec3::ZERO {
        return None;
    }
    let sign = if out.cross(v).dot(dir) < 0.0 { -1.0 } else { 1.0 };
    let step = along.1 - along.0;
    // Inner and outer faces of a curve stretch to the center line's length so their textures line up.
    let u = dir * sign * if step > EPSILON { step / len } else { 1.0 };
    Some(((u, sign * along.0 - ma.dot(u)), (v, top - a.transform_point3(local(hi)).dot(v))))
}

/// The brushes of a ramp, or why it cannot be built.
pub fn build(r: &Ramp) -> Result<Vec<Piece>, String> {
    let parts = profile_parts(r);
    if parts.is_empty() {
        return Err("These dimensions cannot make a ramp.".into());
    }
    if r.clip != Clip::None && r.clip_shape.is_empty() {
        return Err("The clip shape needs three or more points around a convex outline, such as 0 0, 64 0, 64 64.".into());
    }
    let [parts, _] = clipped(r, parts);
    if parts.is_empty() {
        return Err("The clip leaves nothing of the ramp.".into());
    }
    if r.shape == Shape::Path && !(Measured::new(&r.path).length() > EPSILON && r.path.iter().flatten().all(|p| p.is_finite())) {
        return Err("The ramp needs a path of at least two points apart.".into());
    }
    if r.shape != Shape::Straight && r.angle <= 0.0 {
        return Err("A curved ramp needs an angle above zero.".into());
    }
    sweep(r, &parts, &slope_line(r.surf, r.width, r.height, r.ridge))
}

/// The ramp's trim as brushes, with what a clip took off when that is kept; empty when it has none.
pub fn trim(r: &Ramp) -> Result<Vec<Piece>, String> {
    let [mut parts, _] = clipped(r, trim_parts(r));
    if r.keep_clipped {
        let [_, off] = clipped(r, profile_parts(r));
        parts.extend(off);
    }
    if parts.is_empty() {
        return Ok(Vec::new());
    }
    sweep(r, &parts, &[])
}

/// Names each edge of `parts`, and then its ends, after the place it has in the cross-section `whole` was before any clip, with how much of that it covers.
fn names(parts: &[Vec<DVec2>], line: &[DVec2], whole: &[Vec<DVec2>]) -> Vec<Vec<(String, [f64; 2])>> {
    // Trim has no surf line.
    if line.is_empty() {
        return parts.iter().enumerate().map(|(i, p)| (0..=p.len()).map(|j| (format!("trim{i}.{j}"), [0.0, 1.0])).collect()).collect();
    }
    let mut count = std::collections::BTreeMap::new();
    let mut name = |what: &str, (p, q): (DVec2, DVec2)| {
        let what = format!(
            "{what}{}",
            if (q.y - p.y).abs() <= EPSILON {
                ""
            } else if q.y > p.y {
                "+"
            } else {
                "-"
            }
        );
        let n = count.entry(what.clone()).or_insert(0);
        *n += 1;
        format!("{what}{n}")
    };
    let edges = |p: &[DVec2]| p.iter().copied().zip(p.iter().copied().cycle().skip(1)).collect::<Vec<_>>();
    let places: Vec<_> = whole
        .iter()
        .flat_map(|p| edges(p))
        .map(|e| {
            let what = match edge_slot(e.0, e.1, line, whole) {
                Slot::Surf => "surf",
                Slot::Ridge => "ridge",
                Slot::Tip { .. } => "tip",
                Slot::Bottom => "bottom",
                Slot::Back | Slot::End | Slot::Side => "back",
            };
            (e, name(what, e))
        })
        .collect();
    let home = |part: &[DVec2]| {
        let middle = part.iter().sum::<DVec2>() / part.len().max(1) as f64;
        whole.iter().position(|w| edges(w).iter().all(|(a, b)| (*b - *a).perp_dot(middle - *a) >= -EPSILON)).unwrap_or(0)
    };
    let homes: Vec<usize> = parts.iter().map(|p| home(p)).collect();
    parts
        .iter()
        .enumerate()
        .map(|(i, part)| {
            let mut out: Vec<_> = edges(part)
                .into_iter()
                .map(|(p, q)| match places.iter().find(|((c, d), _)| on_line(p, q, &[*c, *d])) {
                    Some(((c, d), name)) => {
                        let at = |p: DVec2| (p - *c).dot(*d - *c) / (*d - *c).length_squared().max(EPSILON);
                        (name.clone(), [at(p).min(at(q)), at(p).max(at(q))])
                    }
                    None => (name("cut", (p, q)), [0.0, 1.0]),
                })
                .collect();
            // A clip can split an end into several pieces.
            let same_home = |parts: &[usize]| parts.iter().filter(|h| Some(*h) == homes.get(i)).count() as f64;
            let (before, all) = (same_home(homes.get(..i).unwrap_or_default()), same_home(&homes));
            out.push((format!("end{}", homes.get(i).copied().unwrap_or(0)), [before / all, (before + 1.0) / all]));
            out
        })
        .collect()
}

/// Frames to carry cross-section parts along: the ramp itself, or one side of a cap.
struct Run<'a> {
    /// Starts the names of its faces' parts.
    name: String,
    frames: Vec<DAffine3>,
    parts: &'a [Vec<DVec2>],
    closed: bool,
    cap: bool,
    gap: f64,
    /// How far the base reaches past the top at each end.
    end_slope: f64,
    /// Where the texture starts, and the point of the cross-section its length is measured at.
    start: f64,
    gauge: DVec3,
    /// Whether the first and the last end press against another run.
    joined: [bool; 2],
}

/// Lowest and highest corner of `parts` in each direction.
fn bounds(parts: &[Vec<DVec2>]) -> (DVec2, DVec2) {
    parts.iter().flatten().fold((DVec2::MAX, DVec2::MIN), |(lo, hi), p| (lo.min(*p), hi.max(*p)))
}

/// The width a cap turns through: half of a ramp with two sides, or all of it.
fn cap_width(r: &Ramp) -> f64 {
    let (lo, hi) = bounds(&clipped(r, profile_parts(r))[0]);
    if matches!(r.surf, Surf::Both | Surf::Inside) { (hi.x - lo.x) * 0.5 } else { hi.x - lo.x }.max(0.0)
}

/// `frames` with `length` taken off the end, turned around; none when they are shorter.
fn shortened(mut frames: Vec<DAffine3>, mut length: f64) -> Option<Vec<DAffine3>> {
    while let [.., a, b] = frames[..] {
        let step = a.translation.distance(b.translation);
        frames.pop();
        if step > length + EPSILON {
            // Blended as the pieces' corners are, so a shortened face stays in its plane.
            let t = length / step;
            frames.push(DAffine3 { matrix3: b.matrix3 * (1.0 - t) + a.matrix3 * t, translation: b.translation.lerp(a.translation, t) });
            length = 0.0;
            break;
        }
        length -= step;
    }
    frames.reverse();
    (length <= EPSILON).then_some(frames)
}

/// Brushes for cross-section `parts` swept along the ramp's path and around its caps; edges on `line` are surf faces.
fn sweep(r: &Ramp, parts: &[Vec<DVec2>], line: &[DVec2]) -> Result<Vec<Piece>, String> {
    let mut frames = frames(r);
    let closed = is_closed(r);
    let capped = r.cap != Cap::None && !closed;
    let width = cap_width(r);
    let reach = if r.cap_length > EPSILON { r.cap_length } else { width };
    if capped && r.cap_cut {
        let cut = shortened(frames, reach).and_then(|f| shortened(f, reach));
        frames = cut.ok_or("The caps are longer than the ramp; make them shorter or add them past its ends.")?;
    }
    let (Some(first), Some(last)) = (frames.first().copied(), frames.last().copied()) else { return Ok(Vec::new()) };
    let length: f64 = frames.windows(2).map(|w| w[0].translation.distance(w[1].translation)).sum();
    let end_slope = if r.shape == Shape::Straight && !capped { r.end_slope } else { 0.0 };
    let mut out = Vec::new();
    // Caps on a ramp without length stand back to back.
    if !capped || length > EPSILON {
        sweep_run(
            r,
            Run { name: String::new(), frames, parts, closed, cap: false, gap: r.gap, end_slope, start: 0.0, gauge: DVec3::ZERO, joined: [capped; 2] },
            line,
            &mut out,
        )?;
    }
    if !capped {
        return Ok(out);
    }
    let (lo, hi) = bounds(&clipped(r, profile_parts(r))[0]);
    let trim = bounds(&trim_parts(r));
    let (low, high) = (lo.y.min(trim.0.y), hi.y.max(trim.1.y));
    // The upright line each side of the cross-section turns around, and which way the side lies from it.
    let sides: &[(f64, f64)] = match r.surf {
        Surf::Left => &[(lo.x, 1.0)],
        Surf::Right => &[(hi.x, -1.0)],
        Surf::Both => &[(0.0, -1.0), (0.0, 1.0)],
        Surf::Inside => &[(lo.x, 1.0), (hi.x, -1.0)],
    };
    // Caps reach forward along +X at the ramp's start and -X at its end.
    for (end, forward) in [(first, 1.0), (last, -1.0)] {
        let mut add = |half: usize, mut frames: Vec<DAffine3>, parts: &[Vec<DVec2>], gauge: DVec3, meets: bool| {
            let (mut start, mut joined) = (length, [true, meets]);
            if forward > 0.0 {
                start = -frames.windows(2).map(|w| w[0].transform_point3(gauge).distance(w[1].transform_point3(gauge))).sum::<f64>();
                frames.reverse();
                joined.reverse();
            }
            let name = format!("cap{}{half}.", if forward > 0.0 { "+" } else { "-" });
            sweep_run(r, Run { name, frames, parts, closed: false, cap: true, gap: 0.0, end_slope: 0.0, start, gauge, joined }, line, &mut out)
        };
        if matches!(r.cap, Cap::Slope | Cap::Undercut) {
            let (still, lean) = if r.cap == Cap::Slope { (high, -reach) } else { (low, reach) };
            let lean = lean * forward / (high - low).max(EPSILON);
            let mut far = translation(-lean * still, 0.0, 0.0);
            far.matrix3.z_axis.x = lean;
            add(0, vec![end, end * far], parts, local(DVec2::new(0.0, (low + high) * 0.5)), false)?;
            continue;
        }
        let steps = if r.cap == Cap::Point { 1 } else { r.cap_segments.clamp(1, 64) };
        for (i, &(axis, side)) in sides.iter().enumerate() {
            let half: Vec<Vec<DVec2>> = if sides.len() == 1 {
                parts.to_vec()
            } else {
                parts.iter().filter_map(|p| left_of(p, DVec2::ZERO, if i == 0 { DVec2::Y } else { DVec2::NEG_Y })).collect()
            };
            let stretch = DAffine3::from_scale(DVec3::new(reach / width.max(EPSILON), 1.0, 1.0));
            let about = translation(0.0, axis, 0.0);
            let turned = |i: usize| -side * forward * std::f64::consts::FRAC_PI_2 * i as f64 / steps as f64;
            let frames = (0..=steps).map(|i| end * about * stretch * DAffine3::from_rotation_z(turned(i)) * about.inverse()).collect();
            // The halves of a ramp with two sides meet at the nose, unless a clip made them differ.
            add(i, frames, &half, local(DVec2::new(axis + side * width * 0.5, 0.0)), r.surf == Surf::Both && r.clip == Clip::None)?;
        }
    }
    Ok(out)
}

/// The brushes of one run.
fn sweep_run(r: &Ramp, run: Run, line: &[DVec2], out: &mut Vec<Piece>) -> Result<(), String> {
    let Run { name, frames, parts, closed, cap, gap, end_slope, start, gauge, joined } = run;
    let steps = if closed { frames.len() } else { frames.len().saturating_sub(1) };
    if steps * parts.len() > MAX_PIECES {
        return Err("That would make too many brushes; use fewer segments.".into());
    }
    let whole = profile_parts(r);
    // A turning cap ends flush with the ramp's back.
    let closing = if cap && matches!(r.cap, Cap::Round | Cap::Point) { Slot::Back } else { Slot::End };
    let mut along = vec![start];
    for s in 0..steps {
        along.push(along[s] + frames[s].transform_point3(gauge).distance(frames[(s + 1) % frames.len()].transform_point3(gauge)));
    }
    let names = names(parts, line, &whole);
    let whole_length = (along[steps] - start).max(EPSILON);
    let label = |inner: bool, what: &str, (place, [from, to]): &(String, [f64; 2]), (u, v): (f64, f64)| {
        let (u, v) = ((u - start) / whole_length, (v - start) / whole_length);
        if inner {
            String::new()
        } else if to - from > 0.9999 {
            format!("{name}{what}{place} {u:.5} {v:.5}")
        } else {
            format!("{name}{what}{place} {u:.5} {v:.5} {from:.5} {to:.5}")
        }
    };
    for s in 0..steps {
        let (a, b) = (frames[s], frames[(s + 1) % frames.len()]);
        // Each piece gives up half the gap at every end it shares with another piece.
        let half_gap = if gap > EPSILON { gap * 0.5 / a.translation.distance(b.translation).max(EPSILON) } else { 0.0 };
        let u0 = if closed || s > 0 { half_gap } else { 0.0 };
        let u1 = if closed || s + 1 < steps { 1.0 - half_gap } else { 1.0 };
        if u0 >= u1 {
            return Err("The gap is longer than a piece of the ramp; use fewer segments or a smaller gap.".into());
        }
        let ahead = b.translation - a.translation;
        let folds = |p: &DVec2| (b.transform_point3(local(*p)) - a.transform_point3(local(*p))).dot(ahead) <= EPSILON;
        if r.shape == Shape::Path && !cap && parts.iter().flatten().any(folds) {
            return Err("The path bends tighter than the ramp is wide; widen the bend or make the ramp narrower.".into());
        }
        for (part, names) in parts.iter().zip(&names) {
            let end = |u: f64| -> Vec<DVec3> { part.iter().map(|p| a.transform_point3(local(*p)).lerp(b.transform_point3(local(*p)), u)).collect() };
            let (mut pa, mut pb) = (end(u0), end(u1));
            // Sloped ends lean each point along the path by how far below the peak it sits.
            if end_slope.abs() > EPSILON {
                let reach = |p: &DVec2| end_slope * (1.0 - p.y / r.height.max(EPSILON));
                if s == 0 {
                    pa.iter_mut().zip(part).for_each(|(q, p)| q.x += reach(p));
                }
                if s + 1 == steps {
                    pb.iter_mut().zip(part).for_each(|(q, p)| q.x -= reach(p));
                }
            }
            let mut faces = Vec::new();
            let area = |t: &[DVec3; 3]| (t[1] - t[0]).cross(t[2] - t[0]).length_squared();
            let touching = gap <= EPSILON;
            let pressed = [if s > 0 || closed { touching } else { joined[0] }, if s + 1 < steps || closed { touching } else { joined[1] }];
            let ends = [
                (if s == 0 && !closed { "start_" } else { "first_" }, &pa, a.transform_vector3(DVec3::X), pressed[0]),
                (if s + 1 == steps && !closed { "finish_" } else { "last_" }, &pb, b.transform_vector3(-DVec3::X), pressed[1]),
            ];
            for (which, end, outward, inner) in ends {
                let tri = (1..end.len().saturating_sub(1)).map(|i| [end[0], end[i], end[i + 1]]).max_by(|x, y| area(x).total_cmp(&area(y)));
                if let Some(mut f) = tri.and_then(|t| facing(t, outward, closing, None)) {
                    f.uv = facing_uv(f.normal());
                    f.inner = inner;
                    f.part = label(inner, which, &names[part.len()], (along[s], along[s + 1]));
                    faces.push(f);
                }
            }
            let below = down_from_top(part);
            for j in 0..part.len() {
                let k = (j + 1) % part.len();
                let (p, q) = (part[j], part[k]);
                let slot = edge_slot(p, q, line, &whole);
                let inner = parts.iter().any(|o| (0..o.len()).any(|i| same(o[i], q) && same(o[(i + 1) % o.len()], p)));
                // Counter-clockwise, so outward is the edge direction turned clockwise.
                let d = q - p;
                let outward = local(DVec2::new(d.y, -d.x));
                let outward = a.transform_vector3(outward) + b.transform_vector3(outward);
                let uv = strip_uv(a, b, (along[s], along[s + 1]), (p, q), (below[j], below[k]), outward).or_else(|| facing_uv(outward));
                let quad = [pa[j], pa[k], pb[k], pb[j]];
                let first = (quad[1] - quad[0]).cross(quad[2] - quad[0]);
                let first = if first.length() <= EPSILON { DVec3::ZERO } else { first.normalize_or_zero() * first.dot(outward).signum() };
                let bend = first.dot(quad[3] - quad[0]);
                // A twisted face is two triangles, split along the diagonal that keeps the brush convex.
                let tris: &[[usize; 3]] = if first == DVec3::ZERO {
                    &[[0, 2, 3]]
                } else if bend.abs() <= TWIST {
                    &[[0, 1, 2]]
                } else if bend < 0.0 {
                    &[[0, 1, 2], [0, 2, 3]]
                } else {
                    &[[0, 1, 3], [1, 2, 3]]
                };
                let step = (along[s + 1] - along[s]) / tris.len() as f64;
                for (i, t) in tris.iter().enumerate() {
                    let from = along[s] + step * i as f64;
                    let part = label(inner, "", &names[j], (from, from + step));
                    faces.extend(facing(t.map(|i| quad[i]), outward, slot, uv).map(|f| Face { inner, part, ..f }));
                }
            }
            out.push(Piece { faces, cap });
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn straight_wedge_is_one_brush_with_a_surfable_face() {
        let r = Ramp::default();
        let pieces = build(&r).unwrap();
        assert_eq!(pieces.len(), 1);
        assert_eq!(pieces[0].faces.len(), 6, "two ends, the surf face, the tip, the back and the bottom");
        let n = pieces[0].faces.iter().find(|f| f.slot == Slot::Surf).unwrap().normal();
        assert!(n.z > 0.0 && n.y > 0.0, "a left surf faces up and to +Y: {n:?}");
        let angle = slope_angle(r.width, r.height);
        assert!((angle - 50.91).abs() < 0.01, "the default face is 416 wide and 512 tall: {angle}");
        assert!(corners(&pieces[0]).any(|p| (p.x + r.size).abs() < 1e-9));
    }

    #[test]
    fn faces_know_which_part_of_the_ramp_they_are() {
        let count = |r: &Ramp, slot: Slot| build(r).unwrap().iter().flat_map(|p| &p.faces).filter(|f| !f.inner && f.slot == slot).count();
        let (tip, under) = (Slot::Tip { under: false }, Slot::Tip { under: true });
        let flat = Ramp { ridge: 64.0, ..Ramp::default() };
        for (r, pieces) in [
            (flat.clone(), 1),
            (Ramp { shape: Shape::Right, smoothness: 18, ..flat.clone() }, 18),
            (Ramp { surf: Surf::Right, shape: Shape::Spiral, bank: 15.0, ..flat.clone() }, 16),
            (Ramp { ridge: 64.0, ..drawn(1024.0) }, 16),
        ] {
            let what = format!("{:?}", r.shape);
            assert_eq!(count(&r, Slot::End), 2, "{what}");
            for slot in [Slot::Ridge, tip, Slot::Back, Slot::Bottom] {
                assert!((pieces..=2 * pieces).contains(&count(&r, slot)), "{what}: a {slot:?} on every piece, twisted ones in two");
            }
            assert_eq!(count(&r, Slot::Side), 0, "{what}");
            assert_eq!(count(&Ramp { ridge: 0.0, tip: 0.0, ..r.clone() }, Slot::Ridge) + count(&Ramp { tip: 0.0, ..r }, tip), 0, "{what}");
        }
        let both = Ramp { surf: Surf::Both, ..flat.clone() };
        assert_eq!((count(&both, tip), count(&both, Slot::Back)), (2, 0), "a strip on each side, and no back");
        let thin = Ramp { style: Style::Thin, ..flat.clone() };
        assert_eq!((count(&thin, under), count(&thin, tip), count(&thin, Slot::Back)), (1, 0, 1));

        let round = Ramp { cap: Cap::Round, ..flat.clone() };
        assert_eq!((count(&round, Slot::End), count(&round, Slot::Back)), (0, 3), "a round cap ends flush with the back");
        assert_eq!(count(&Ramp { cap: Cap::Slope, ..flat.clone() }, Slot::End), 2);
        let trough = Ramp { surf: Surf::Inside, ..round };
        assert!(count(&trough, Slot::Ridge) > 0 && count(&trough, tip) > 0 && count(&trough, Slot::Side) == 0, "its floor, and the low edge its caps open");

        let clip = |r: &Ramp, shape: &str| Ramp { clip: Clip::Cut, clip_shape: outline(shape).unwrap(), ..r.clone() };
        let peak = "-416 384, 416 384, 416 640, -416 640";
        assert_eq!((count(&clip(&flat, peak), Slot::Side), count(&clip(&flat, peak), Slot::Back)), (1, 1), "the cut is a side, the back stays the back");
        assert_eq!((count(&clip(&both, peak), Slot::Side), count(&clip(&both, peak), Slot::Back)), (1, 0));
        assert_eq!(count(&clip(&flat, "200 -40, 300 -40, 300 64, 200 64"), tip), 1, "what a cut leaves of the low edge");
    }

    #[test]
    fn curves_close_and_thin_ramps_split_at_the_peak() {
        let ring = Ramp { shape: Shape::Right, angle: 360.0, smoothness: 12, ..Ramp::default() };
        assert!(is_closed(&ring));
        assert_eq!(build(&ring).unwrap().len(), 12);
        let f = frames(&ring);
        assert_eq!(f.len(), 12);

        let thin = Ramp { style: Style::Thin, surf: Surf::Both, ..Ramp::default() };
        assert_eq!(build(&thin).unwrap().len(), 2);
        let arc = Ramp { shape: Shape::Arc, smoothness: 8, ..Ramp::default() };
        let f = frames(&arc);
        assert!(f[4].translation.length() < 1e-9, "an arc is centered on its middle frame");
        assert!(build(&Ramp { width: 0.0, ..Ramp::default() }).is_err());
    }

    /// A drawn quarter turn to the right from the origin along -X, as one span.
    fn drawn(size: f64) -> Ramp {
        let k = size * 0.552_284_75;
        let path = vec![[DVec3::ZERO, DVec3::new(-k, 0.0, 0.0), DVec3::new(-size, size - k, 0.0), DVec3::new(-size, size, 0.0)]];
        Ramp { shape: Shape::Path, path, segment_angle: 90.0 / 16.0, ..Ramp::default() }
    }

    #[test]
    fn a_drawn_path_builds_what_the_same_shape_would() {
        let near = |a: &Ramp, b: &Ramp| {
            let points = |r: &Ramp| build(r).unwrap().iter().flat_map(|p| corners(p).collect::<Vec<_>>()).collect::<Vec<_>>();
            assert_eq!(build(a).unwrap().len(), build(b).unwrap().len());
            let (a, b) = (points(a), points(b));
            let off = |a: &[DVec3], b: &[DVec3]| a.iter().map(|p| b.iter().map(|q| p.distance(*q)).fold(f64::MAX, f64::min)).fold(0.0, f64::max);
            off(&a, &b).max(off(&b, &a))
        };
        let line = vec![[DVec3::ZERO, DVec3::ZERO, DVec3::X * -1024.0, DVec3::X * -1024.0]];
        assert!(near(&Ramp { shape: Shape::Path, path: line, ..Ramp::default() }, &Ramp::default()) < 1e-6);
        let turn = Ramp { shape: Shape::Right, trim_top: 32.0, ..Ramp::default() };
        assert!(near(&Ramp { trim_top: 32.0, ..drawn(1024.0) }, &turn) < 2.0, "a drawn quarter circle is the Right shape");
        assert!((sharpest_joint(&drawn(1024.0)) - 90.0 / 16.0).abs() < 0.2);

        // One long, gentle span and one tight one: the cuts go where the turning is.
        let hook = vec![[DVec3::ZERO, DVec3::X * -3000.0, DVec3::new(-4000.0, 0.0, 0.0), DVec3::new(-4000.0, 1000.0, 0.0)]];
        let hook = Ramp { path: hook, segment_angle: 5.0, ..drawn(1024.0) };
        assert_eq!(build(&hook).unwrap().len(), 18);
        assert!(sharpest_joint(&hook) < 5.0 * JOINT_SLACK, "{}", sharpest_joint(&hook));

        let tilt = |r: &Ramp| frames(r).iter().map(|f| f.transform_vector3(DVec3::Y).z).fold(0.0, |m: f64, z| if z.abs() > m.abs() { z } else { m });
        let (own, shape) = (tilt(&Ramp { bank: 20.0, ..drawn(1024.0) }), tilt(&Ramp { bank: 20.0, ..turn }));
        assert!((own - shape).abs() < 1e-6 && own != 0.0, "it leans into the turn as far and to the same side: {own} {shape}");
    }

    #[test]
    fn drawn_loops_close_and_bad_paths_say_why() {
        let quarter = &drawn(1024.0).path[0];
        let turned = |i: usize| {
            let m = DAffine3::from_translation(DVec3::Y * 1024.0) * DAffine3::from_rotation_z(-std::f64::consts::FRAC_PI_2 * i as f64);
            quarter.map(|p| m.transform_point3(p - DVec3::Y * 1024.0))
        };
        let ring = Ramp { path: (0..4).map(turned).collect(), closed: true, bank: 10.0, ..drawn(1024.0) };
        let pieces = build(&ring).unwrap();
        assert_eq!(pieces.len(), 64);
        assert!(pieces.iter().all(|p| p.faces.iter().filter(|f| f.inner).count() == 2), "every end meets another piece");
        assert!(sharpest_joint(&ring) < 6.0);

        let why = |r: &Ramp| build(r).err().unwrap_or_default();
        assert!(why(&drawn(200.0)).contains("tighter"), "the inside of the bend would fold over");
        assert!(why(&Ramp { path: Vec::new(), ..drawn(1024.0) }).contains("two points"));
        assert!(why(&Ramp { path: vec![[DVec3::ONE; 4]], ..drawn(1024.0) }).contains("two points"));
        assert!(why(&Ramp { path: vec![[DVec3::ZERO, DVec3::ZERO, DVec3::NAN, DVec3::X]], ..drawn(1024.0) }).contains("two points"));
        assert!(why(&Ramp { path: vec![drawn(1024.0).path[0]; 40], segment_angle: 0.5, ..drawn(1024.0) }).contains("too many"));
    }

    /// Whether every corner of the piece is behind all of its faces, so its planes bound what was meant.
    fn is_convex(p: &Piece) -> bool {
        p.faces.len() >= 4 && p.faces.iter().all(|f| corners(p).all(|q| (q - f.points[0]).dot(f.normal()) < 0.01))
    }

    fn reach(pieces: &[Piece]) -> (DVec3, DVec3) {
        pieces.iter().flat_map(corners).fold((DVec3::MAX, DVec3::MIN), |(lo, hi), p| (lo.min(p), hi.max(p)))
    }

    #[test]
    fn caps_close_every_ramp_with_whole_brushes() {
        let caps = [Cap::Round, Cap::Point, Cap::Slope, Cap::Undercut];
        let shapes =
            [Ramp::default(), Ramp { shape: Shape::Spiral, bank: 15.0, ..Ramp::default() }, Ramp { shape: Shape::Up, ..Ramp::default() }, drawn(1024.0)];
        for (cap, shape, surf, style, ridge, cap_cut) in caps.into_iter().flat_map(|c| shapes.iter().map(move |s| (c, s))).flat_map(|(c, s)| {
            let sides = [Surf::Left, Surf::Right, Surf::Both, Surf::Inside];
            let kinds = [(Style::Wedge, 0.0, false), (Style::Thin, 0.0, true), (Style::Wedge, 96.0, true), (Style::Thin, 96.0, false)];
            sides.into_iter().flat_map(move |side| kinds.map(|(style, ridge, cut)| (c, s, side, style, ridge, cut)))
        }) {
            let r = Ramp { cap, surf, style, ridge, cap_cut, cap_length: 300.0, trim_top: 48.0, trim_bottom: 32.0, trim_depth: 8.0, ..shape.clone() };
            let what = format!("{cap:?} {:?} {surf:?} {style:?} ridge {ridge} cut {cap_cut}", r.shape);
            let pieces = build(&r).unwrap();
            assert!(pieces.iter().filter(|p| p.cap).count() >= 2, "{what}");
            for p in pieces.iter().chain(&trim(&r).unwrap()) {
                assert!(is_convex(p), "{what}: a dented brush");
            }
        }
    }

    #[test]
    fn caps_go_past_the_ends_or_into_them() {
        let r = Ramp { surf: Surf::Both, cap: Cap::Round, ..Ramp::default() };
        let (lo, hi) = reach(&build(&r).unwrap());
        assert!((hi.x - r.width).abs() < 1e-6 && (lo.x + r.size + r.width).abs() < 1e-6, "as long as the ramp is wide: {lo} {hi}");
        for p in build(&r).unwrap().iter().filter(|p| p.cap) {
            let n = p.faces.iter().find(|f| f.slot == Slot::Surf).unwrap().normal();
            assert!(n.z.acos().to_degrees() >= slope_angle(r.width, r.height) - 1e-6, "the surf face turns the corner at its own angle or steeper");
        }
        let cut = Ramp { cap_cut: true, cap_length: 128.0, ..r.clone() };
        let (lo, hi) = reach(&build(&cut).unwrap());
        assert!(hi.x.abs() < 1e-6 && (lo.x + r.size).abs() < 1e-6, "cut caps keep the length: {lo} {hi}");
        assert!(build(&Ramp { cap_length: 600.0, ..cut }).err().unwrap().contains("longer than the ramp"));
        assert!(build(&Ramp { size: 0.0, ..r.clone() }).unwrap().iter().all(|p| p.cap), "two caps make a cone");
        let ring = Ramp { shape: Shape::Right, angle: 360.0, ..r.clone() };
        assert!(build(&ring).unwrap().iter().all(|p| !p.cap), "a loop has no ends");

        let s = DVec3::new(1.5, 1.2, 1.0);
        let ((lo, hi), (a, b)) = (reach(&build(&r).unwrap()), reach(&build(&scaled(&r, s)).unwrap()));
        assert!(((b - a) - (hi - lo) * s).length() < 1e-6, "a stretched ramp fits with its caps");
    }

    #[test]
    fn clips_shape_the_cross_section() {
        let area = |parts: &[Vec<DVec2>]| parts.iter().map(|p| signed_area(p)).sum::<f64>();
        let top = outline("-416 384, 416 384, 416 512, -416 512").unwrap();
        let r = Ramp { surf: Surf::Both, clip: Clip::Cut, clip_shape: top.clone(), ..Ramp::default() };
        let whole = profile_parts(&r);
        let [on, off] = clipped(&r, whole.clone());
        assert!((area(&on) + area(&off) - area(&whole)).abs() < 1e-6 && area(&off) > 1.0);
        assert_eq!(reach(&build(&r).unwrap()).1.z, 384.0, "the peak is gone");
        assert!(trim(&r).unwrap().is_empty());
        let kept = Ramp { keep_clipped: true, ..r.clone() };
        assert_eq!(zs(&trim(&kept).unwrap()), (384.0, 512.0), "and comes back as trim");
        let only = Ramp { clip: Clip::Keep, ..r.clone() };
        assert_eq!(zs(&build(&only).unwrap()), (384.0, 512.0));
        assert_eq!(build(&r).unwrap().iter().flat_map(|p| &p.faces).filter(|f| f.slot == Slot::Surf).count(), 2, "what is left of the slopes is still surfed");
        let hole = Ramp { clip_shape: outline("-32 0 32 0 32 64 -32 64").unwrap(), cap: Cap::Round, ..r.clone() };
        assert!(build(&hole).unwrap().iter().all(is_convex));

        for bad in ["", "0 0, 64 0", "0 0, 64 0, 64", "a b c", "0 0, 64 0, 16 16, 0 64", "0 0, 9 7, -2 7, 7 0, 4 10", "0 0, inf 0, 0 64"] {
            assert!(outline(bad).is_none(), "{bad}");
        }
        assert_eq!(outline("0 64, 64 64, 64 0, 0 0").map(|p| signed_area(&p)), Some(4096.0), "either way around will do");
        assert!(build(&Ramp { clip_shape: Vec::new(), ..r.clone() }).err().unwrap().contains("clip shape"));
        assert!(build(&Ramp { clip_shape: outline("-1 -1, 1 -1, 0 -2").unwrap(), clip: Clip::Keep, tip: 0.0, ..r }).err().unwrap().contains("nothing"));
    }

    #[test]
    fn faces_pressed_between_pieces_are_inner() {
        let inner = |r: &Ramp| build(r).unwrap().iter().flat_map(|p| &p.faces).filter(|f| f.inner).count();
        assert_eq!(inner(&Ramp::default()), 0);
        let curve = Ramp { shape: Shape::Right, smoothness: 8, ..Ramp::default() };
        assert_eq!(inner(&curve), 14, "both caps of each of the 7 seams, not the two open ends");
        assert_eq!(inner(&Ramp { shape: Shape::Right, angle: 360.0, smoothness: 8, ..Ramp::default() }), 16);
        assert_eq!(inner(&Ramp { gap: 32.0, ..curve }), 0, "a gap opens every seam");
        assert_eq!(inner(&Ramp { style: Style::Thin, surf: Surf::Both, ..Ramp::default() }), 2, "the two slabs meet under the peak");
        let trough = Ramp { surf: Surf::Inside, tip: 0.0, ridge: 64.0, ..Ramp::default() };
        assert_eq!(build(&trough).unwrap().len(), 2, "a floor on the ground makes no flat brush");
        assert_eq!(inner(&trough), 0, "the two halves stand apart across the open floor");
    }

    fn corners(p: &Piece) -> impl Iterator<Item = DVec3> + '_ {
        p.faces.iter().flat_map(|f| f.points)
    }

    fn zs(pieces: &[Piece]) -> (f64, f64) {
        pieces.iter().flat_map(|p| corners(p).map(|q| q.z)).fold((f64::MAX, f64::MIN), |(lo, hi), z| (lo.min(z), hi.max(z)))
    }

    #[test]
    fn drop_and_leads_extend_the_path() {
        let r = Ramp { drop: 256.0, ..Ramp::default() };
        let piece = &build(&r).unwrap()[0];
        let far: Vec<f64> = corners(piece).filter(|p| (p.x + r.size).abs() < 1e-9).map(|p| p.z).collect();
        assert!(far.iter().all(|z| *z <= r.height - 256.0 + 1e-9), "the far end sits lower: {far:?}");
        let curve = Ramp { shape: Shape::Right, smoothness: 18, lead_in: 512.0, lead_out: 256.0, ..Ramp::default() };
        let f = frames(&curve);
        assert_eq!(f.len(), 21, "a lead adds a frame at each end");
        assert!((f[0].translation.x - 512.0).abs() < 1e-9, "the lead in starts behind the curve");
        assert_eq!(build(&curve).unwrap().len(), 20);
    }

    #[test]
    fn ridges_troughs_and_gaps() {
        let ridge = Ramp { surf: Surf::Both, ridge: 64.0, ..Ramp::default() };
        let top: Vec<f64> = profile_parts(&ridge)[0].iter().filter(|p| (p.y - ridge.height).abs() < 1e-9).map(|p| p.x).collect();
        assert_eq!(top.len(), 2, "a ridge flattens the peak");
        assert!((top[0] - top[1]).abs() - 64.0 < 1e-9);

        let trough = Ramp { surf: Surf::Inside, ridge: 128.0, ..Ramp::default() };
        let pieces = build(&trough).unwrap();
        assert_eq!(pieces.len(), 3, "two walls and the floor between them");
        let surf: Vec<DVec3> = pieces.iter().flat_map(|p| p.faces.iter().filter(|f| f.slot == Slot::Surf).map(Face::normal)).collect();
        assert!(surf.iter().any(|n| n.y > 0.1) && surf.iter().any(|n| n.y < -0.1), "the walls face each other");

        let broken = Ramp { gap: 64.0, smoothness: 4, ..Ramp::default() };
        let pieces = build(&broken).unwrap();
        assert_eq!(pieces.len(), 4);
        let ends: Vec<(f64, f64)> = pieces.iter().map(|p| corners(p).map(|q| q.x).fold((f64::MAX, f64::MIN), |(a, b), x| (a.min(x), b.max(x)))).collect();
        assert!((ends[0].0 - ends[1].1 - 64.0).abs() < 1e-9, "pieces stand a gap apart: {ends:?}");
        assert!(build(&Ramp { gap: 4096.0, smoothness: 4, ..Ramp::default() }).is_err());
    }

    #[test]
    fn sloped_ends_and_pyramids() {
        let hip = Ramp { surf: Surf::Both, end_slope: 256.0, ..Ramp::default() };
        let p = &build(&hip).unwrap()[0];
        let at = |z: f64| corners(p).filter(|q| (q.z - z).abs() < 1e-9).map(|q| q.x).fold(f64::MIN, f64::max);
        assert!((at(0.0) - 256.0).abs() < 1e-9, "the base reaches past the start");
        assert!(at(hip.height).abs() < 1e-9, "the peak stays put");
        let pyramid = Ramp { surf: Surf::Both, size: 0.0, end_slope: 512.0, ..Ramp::default() };
        let (lo, hi) = zs(&build(&pyramid).unwrap());
        assert_eq!((lo, hi), (-pyramid.tip, pyramid.height));
    }

    #[test]
    fn tip_builds_under_the_surf_face_without_changing_it() {
        let surf = |r: &Ramp| build(r).unwrap()[0].faces.iter().find(|f| f.slot == Slot::Surf).unwrap().normal();
        let (with, without) = (Ramp { tip: 96.0, ..Ramp::default() }, Ramp { tip: 0.0, ..Ramp::default() });
        assert!(surf(&with).distance(surf(&without)) < 1e-12);
        assert_eq!(zs(&build(&with).unwrap()), (-96.0, with.height));
    }

    #[test]
    fn stretched_settings_build_the_stretched_ramp() {
        let r = Ramp { surf: Surf::Both, ridge: 32.0, end_slope: 128.0, drop: 64.0, ..Ramp::default() };
        let s = DVec3::new(1.5, 2.0, 0.75);
        let want: Vec<DVec3> = build(&r).unwrap().iter().flat_map(|p| corners(p).map(|q| q * s).collect::<Vec<_>>()).collect();
        let got: Vec<DVec3> = build(&scaled(&r, s)).unwrap().iter().flat_map(|p| corners(p).collect::<Vec<_>>()).collect();
        assert_eq!(want.len(), got.len());
        assert!(want.iter().zip(&got).all(|(a, b)| a.distance(*b) < 1e-6), "{want:?} {got:?}");

        let curve = scaled(&Ramp { shape: Shape::Right, ..Ramp::default() }, DVec3::new(2.0, 1.2, 1.0));
        assert_eq!((curve.size, curve.width, curve.height, curve.angle), (2048.0, 832.0, 512.0, 90.0), "a curve stays round");

        let t = Ramp { trim_top: 64.0, trim_depth: 2.0, ..Ramp::default() };
        let low = |r: &Ramp| zs(&trim(r).unwrap()).0;
        assert!((low(&scaled(&t, s)) - low(&t) * s.z).abs() < 1e-6, "the band keeps its place down the stretched face");
    }

    #[test]
    fn trim_is_off_by_default_and_leaves_the_collision_alone() {
        assert!(trim(&Ramp::default()).unwrap().is_empty());
        let points = |r: &Ramp| build(r).unwrap().iter().flat_map(|p| corners(p).collect::<Vec<_>>()).collect::<Vec<_>>();
        for r in [Ramp::default(), Ramp { shape: Shape::Spiral, surf: Surf::Both, bank: 10.0, ..Ramp::default() }] {
            let trimmed = Ramp { trim_top: 64.0, trim_bottom: 32.0, trim_depth: 4.0, ..r.clone() };
            assert!(!trim(&trimmed).unwrap().is_empty());
            assert_eq!(points(&r), points(&trimmed), "the ramp's own brushes do not change");
        }
    }

    #[test]
    fn trim_bands_sit_on_the_surf_face() {
        let r = Ramp { trim_top: 64.0, trim_bottom: 32.0, trim_depth: 2.0, ..Ramp::default() };
        let face = build(&r).unwrap().remove(0).faces.into_iter().find(|f| f.slot == Slot::Surf).unwrap();
        let (n, o) = (face.normal(), face.points[0]);
        let pieces = trim(&r).unwrap();
        assert_eq!(pieces.len(), 2, "a band at the top and one at the bottom");
        let sin = r.height / DVec2::new(r.width, r.height).length();
        let mut bands: Vec<(f64, f64)> = pieces
            .iter()
            .map(|p| {
                assert!(corners(p).all(|q| (-1e-6..=2.0 + 1e-6).contains(&(q - o).dot(n))), "the band stands off the face, never into it");
                assert!(corners(p).any(|q| ((q - o).dot(n) - 2.0).abs() < 1e-6) && p.faces.iter().any(|f| f.normal().dot(n) > 1.0 - 1e-9));
                corners(p).filter(|q| (*q - o).dot(n).abs() < 1e-6).fold((f64::MAX, f64::MIN), |(lo, hi), q| (lo.min(q.z), hi.max(q.z)))
            })
            .collect();
        bands.sort_by(|a, b| a.0.total_cmp(&b.0));
        assert!(bands[0].0.abs() < 1e-6 && (bands[0].1 - 32.0 * sin).abs() < 1e-6, "{bands:?}");
        assert!((bands[1].0 - r.height + 64.0 * sin).abs() < 1e-6 && (bands[1].1 - r.height).abs() < 1e-6, "{bands:?}");
    }

    #[test]
    fn trim_covers_both_sides_peaks_and_floors() {
        let both = Ramp { surf: Surf::Both, trim_top: 64.0, trim_bottom: 32.0, ..Ramp::default() };
        let parts = trim_parts(&both);
        assert_eq!(parts.len(), 4, "two halves of the cap and a band at each foot");
        assert_eq!(parts.iter().filter(|p| p.iter().map(|q| q.x).sum::<f64>() < 0.0).count(), 2, "as much on each side");
        let top = parts.iter().flatten().map(|p| p.y).fold(f64::MIN, f64::max);
        assert!(top > both.height + both.trim_depth, "the cap stands over the pointy peak: {top}");
        assert_eq!(trim_parts(&Ramp { ridge: 64.0, trim_bottom: 0.0, ..both }).len(), 3, "a flat ridge is capped whole");
        let trough = Ramp { surf: Surf::Inside, ridge: 128.0, trim_bottom: 32.0, ..Ramp::default() };
        assert_eq!(trim_parts(&trough).len(), 3, "the floor and the foot of each wall");
        assert!(trim_parts(&Ramp { trim_top: 64.0, trim_depth: 0.0, ..Ramp::default() }).is_empty());
    }

    #[test]
    fn trim_follows_curves_piece_by_piece() {
        let r = Ramp { shape: Shape::Right, smoothness: 16, trim_top: 48.0, trim_depth: 2.0, ..Ramp::default() };
        let (ramp, band) = (build(&r).unwrap(), trim(&r).unwrap());
        assert_eq!(band.len(), ramp.len());
        for (piece, strip) in ramp.iter().zip(&band) {
            let face = piece.faces.iter().find(|f| f.slot == Slot::Surf).unwrap();
            let (n, o) = (face.normal(), face.points[0]);
            assert!(strip.faces.iter().any(|f| f.normal().dot(n) > 1.0 - 1e-9), "the band's face is parallel to the surf face");
            assert!(corners(strip).all(|q| (-1e-6..=2.0 + 1e-6).contains(&(q - o).dot(n))));
        }
        for w in band.windows(2) {
            let mut shared: Vec<DVec3> = Vec::new();
            for p in corners(&w[0]).filter(|p| corners(&w[1]).any(|q| p.distance(q) < 1e-6)) {
                if !shared.iter().any(|s| s.distance(p) < 1e-6) {
                    shared.push(p);
                }
            }
            assert_eq!(shared.len(), 4, "neighboring pieces share the whole end of the band");
        }
    }

    #[test]
    fn curved_textures_follow_the_path_and_meet_at_seams() {
        let r = Ramp { shape: Shape::Right, smoothness: 16, ..Ramp::default() };
        let pieces = build(&r).unwrap();
        let surf: Vec<&Face> = pieces.iter().map(|p| p.faces.iter().find(|f| f.slot == Slot::Surf).unwrap()).collect();
        let tex = |f: &Face, p: DVec3| {
            let ((u, uo), (v, vo)) = f.uv.unwrap();
            DVec2::new(p.dot(u) + uo, p.dot(v) + vo)
        };
        let line = slope_line(r.surf, r.width, r.height, r.ridge);
        let mid = local((line[0] + line[1]) * 0.5);
        let f = frames(&r);
        for (i, w) in surf.windows(2).enumerate() {
            let seam = f[i + 1].transform_point3(mid);
            assert!(tex(w[0], seam).distance(tex(w[1], seam)) < 1e-6, "segment {i} meets the next");
        }
        for face in &surf {
            let ((_, _), (v, _)) = face.uv.unwrap();
            let n = face.normal();
            assert!(v.dot((n * n.z - DVec3::Z).normalize()) > 0.999, "v runs straight down every face");
        }
        let (first, last) = (tex(surf[0], f[0].transform_point3(mid)), tex(surf[15], f[16].transform_point3(mid)));
        assert!(((last.x - first.x).abs() - path_length(&r)).abs() < 2.0, "u runs the length of the center line");
    }
}
