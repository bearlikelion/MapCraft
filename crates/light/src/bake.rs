//! The baker: direct light with shadow rays, then gather passes for sky, emissive surfaces and bounce,
//! accumulated per luxel as the L1 spherical harmonics Godot's directional lightmaps hold.

use std::collections::BTreeSet;
use std::sync::atomic::Ordering;

use mapcraft_geom::{DVec2, DVec3};
use mapcraft_map::{FaceId, Map, NodeId, NodeKind};

use crate::bvh::{Bvh, Triangle};
use crate::charts::{self, Chart};
use crate::emit::{self, Emitter};
use crate::lights::{self, Kind, Light, Lights};
use crate::vrad::Vrad;
use crate::{BakeError, Dirt, FaceMap, Lightmap, Progress, Settings, Slice, Surface, rgbe};

/// Light dimmer than this adds nothing worth a shadow ray.
const DIM: f64 = 1.0 / 1024.0;

/// Triangles of faces that cast shadows but hold no chart.
const NO_CHART: u32 = u32::MAX;

/// Triangles of a Quake map's sky, where its sunlight comes from.
const SKY: u32 = u32::MAX - 1;

/// Moves a luxel's seed on for each of its sample points, so they aim their rays apart.
const STEP: DVec2 = DVec2::new(0.618_034, 0.754_878);

type Sh = [DVec3; 4];

/// A chart's luxels during the bake.
#[derive(Clone)]
struct Luxels {
    sh: Vec<Sh>,
    /// Light leaving each luxel toward others, for the next gather.
    exitant: Vec<DVec3>,
    /// A bit for each of a luxel's sample points the direct pass found inside a solid, such as a floor's under a wall standing on it.
    buried: Vec<u16>,
    /// The share of its light dirt leaves each luxel; empty without dirt.
    dirt: Vec<f32>,
    /// The light came with the ported map, so the bake adds nothing to it.
    prelit: bool,
}

/// What the workers share.
struct Scene<'a> {
    charts: &'a [Chart],
    surfaces: Vec<Surface>,
    bvh: Bvh,
    lights: Lights,
    settings: &'a Settings,
    progress: &'a Progress,
    vrad: Option<&'a Vrad>,
}

/// Whether light from `material` faces is blocked: triggers, clips, sky and other volumes let it pass.
fn casts_shadow(material: &str) -> bool {
    let m = material.to_ascii_lowercase();
    // An untextured face belongs to a zone or trigger drawn in its entity's color.
    if m.is_empty() {
        return false;
    }
    // Source names its tools `tools/toolsclip` and so on.
    let m = m.strip_prefix("tools/tools").map_or(m.clone(), |rest| format!("tools/{rest}"));
    ![
        "tools/trigger",
        "tools/clip",
        "tools/skip",
        "tools/hint",
        "tools/origin",
        "tools/areaportal",
        "tools/invisible",
        "tools/player",
        "tools/npcclip",
        "tools/skybox",
    ]
    .iter()
    .any(|t| m.starts_with(t))
}

fn is_sky(material: &str) -> bool {
    let m = material.to_ascii_lowercase();
    m.strip_prefix("tools/").is_some_and(|m| m.strip_prefix("tools").unwrap_or(m).starts_with("skybox"))
}

/// Triangles of every face that blocks light, each owned by its chart when it has one; with `quake`, the sky's too.
fn triangles(map: &Map, charts: &[Chart], quake: bool) -> Vec<Triangle> {
    let owner: std::collections::HashMap<(NodeId, usize), u32> = charts.iter().enumerate().map(|(i, c)| ((c.node, c.face), i as u32)).collect();
    let mut tris = Vec::new();
    for (id, node) in map.nodes() {
        let NodeKind::Brush(b) = &node.kind else { continue };
        if mapcraft_map::boolean::source_op(map, id).is_some() || b.is_clip() {
            continue;
        }
        let Ok(solid) = b.solid() else { continue };
        let displaced: std::collections::BTreeMap<usize, Vec<DVec3>> = b.displaced(&solid).into_iter().collect();
        for (index, (face, winding)) in b.faces.iter().zip(&solid.faces).enumerate() {
            let Some(w) = winding else { continue };
            let sky = quake && is_sky(&face.material);
            if !sky && !casts_shadow(&face.material) {
                continue;
            }
            let owner = if sky { SKY } else { owner.get(&(id, index)).copied().unwrap_or(NO_CHART) };
            let normal = face.plane().map(|p| p.normal);
            // Wound counter-clockwise about the face's normal, so a ray can tell a solid's outside from its inside.
            let wound = |a: DVec3, b: DVec3, c: DVec3| match normal {
                Some(n) if (b - a).cross(c - a).dot(n) < 0.0 => Triangle { a, b: c, c: b, owner },
                _ => Triangle { a, b, c, owner },
            };
            if let (Some(points), Some(d)) = (displaced.get(&index), &face.disp) {
                tris.extend(d.triangles().into_iter().filter_map(|[a, b, c]| Some(wound(*points.get(a)?, *points.get(b)?, *points.get(c)?))));
                continue;
            }
            if b.has_displacement() {
                continue;
            }
            for k in 1..w.0.len().saturating_sub(1) {
                tris.push(wound(w.0[0], w.0[k], w.0[k + 1]));
            }
        }
    }
    tris
}

fn radical_inverse(mut i: u32) -> f64 {
    i = i.rotate_right(16);
    i = ((i & 0x5555_5555) << 1) | ((i & 0xAAAA_AAAA) >> 1);
    i = ((i & 0x3333_3333) << 2) | ((i & 0xCCCC_CCCC) >> 2);
    i = ((i & 0x0F0F_0F0F) << 4) | ((i & 0xF0F0_F0F0) >> 4);
    i = ((i & 0x00FF_00FF) << 8) | ((i & 0xFF00_FF00) >> 8);
    f64::from(i) / 4_294_967_296.0
}

/// Point `i` of `n` on the unit square, shifted by `seed` so neighboring luxels sample differently.
fn hammersley(i: u32, n: u32, seed: DVec2) -> DVec2 {
    let p = DVec2::new((f64::from(i) + 0.5) / f64::from(n.max(1)), radical_inverse(i)) + seed;
    p - p.floor()
}

/// The chart points luxel (i, j) samples: `side` squared of them, spread evenly over it.
fn sub_points(i: u32, j: u32, side: u32) -> impl Iterator<Item = DVec2> {
    let step = 1.0 / f64::from(side);
    (0..side * side).map(move |s| DVec2::new(f64::from(i) + (f64::from(s % side) + 0.5) * step, f64::from(j) + (f64::from(s / side) + 0.5) * step))
}

/// Which of a luxel's `count` sample points ray `r` leaves from: spread evenly, and apart from where the ray aims.
fn pick(r: u32, count: usize) -> usize {
    ((u64::from(r.wrapping_mul(2_654_435_761)) * count as u64) >> 32) as usize
}

/// The largest share of the light on it a surface may bounce; at all of it, bounces would never fade.
const MOST: f32 = 0.95;

/// `s` bouncing its albedo's color only as far as `keep`, 0 to 1, at the same brightness, then `scale` times as much light, up to [`MOST`] of it.
fn tinted(mut s: Surface, keep: f64, scale: f64) -> Surface {
    if keep < 1.0 {
        let gray = 0.2126 * s.albedo[0] + 0.7152 * s.albedo[1] + 0.0722 * s.albedo[2];
        s.albedo = s.albedo.map(|v| gray + (v - gray) * keep as f32);
    }
    if scale != 1.0 {
        // The brightest channel sets the limit for all three, so a color stays itself.
        let brightest = s.albedo.iter().copied().fold(1e-6, f32::max);
        let scale = (scale as f32).min((MOST / brightest).max(1.0));
        s.albedo = s.albedo.map(|v| v * scale);
    }
    s
}

/// A hash of a luxel's place, as an offset on the unit square.
fn seed(chart: usize, index: usize) -> DVec2 {
    let mut h = (chart as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (index as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F);
    h ^= h >> 31;
    h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h ^= h >> 29;
    DVec2::new((h & 0xFFFF_FFFF) as f64 / 4_294_967_296.0, (h >> 32) as f64 / 4_294_967_296.0)
}

fn frame(n: DVec3) -> (DVec3, DVec3) {
    let t = n.any_orthonormal_vector();
    (t, n.cross(t))
}

/// A cosine-weighted direction around `n` for unit-square point `u`.
fn cosine(n: DVec3, u: DVec2) -> DVec3 {
    let (t, b) = frame(n);
    let r = u.x.sqrt();
    let phi = std::f64::consts::TAU * u.y;
    (t * (r * phi.cos()) + b * (r * phi.sin()) + n * (1.0 - u.x).max(0.0).sqrt()).normalize_or(n)
}

/// A direction within `spread` radians of `axis` for unit-square point `u`.
fn cone(axis: DVec3, spread: f64, u: DVec2) -> DVec3 {
    if spread <= 0.0 {
        return axis;
    }
    let (t, b) = frame(axis);
    let cos_max = spread.cos();
    let z = 1.0 - u.x * (1.0 - cos_max);
    let r = (1.0 - z * z).max(0.0).sqrt();
    let phi = std::f64::consts::TAU * u.y;
    (t * (r * phi.cos()) + b * (r * phi.sin()) + axis * z).normalize_or(axis)
}

/// A map direction (Z up) in Godot's axes (Y up), the ones its lightmap shader reads the L1 bands along.
pub fn godot_axes(v: DVec3) -> DVec3 {
    DVec3::new(v.x, v.z, -v.y)
}

/// Adds light arriving from `dir` (toward the light) as Godot bakes a direct light; `light` already carries N.L.
fn add_direct(sh: &mut Sh, light: DVec3, dir: DVec3, ndl: f64) {
    let c0 = 1.0 / (1.0 + 4.0 * ndl);
    let c1 = (1.0 - c0) / ndl;
    sh[0] += light * c0;
    let g = godot_axes(dir);
    sh[1] += light * (c1 * g.y);
    sh[2] += light * (c1 * g.z);
    sh[3] += light * (c1 * g.x);
}

/// Adds light arriving from `dir` as Godot gathers it.
fn add_gathered(sh: &mut Sh, light: DVec3, dir: DVec3) {
    sh[0] += light * 0.25;
    let g = godot_axes(dir);
    sh[1] += light * g.y;
    sh[2] += light * g.z;
    sh[3] += light * g.x;
}

impl Scene<'_> {
    fn surface(&self, chart: usize) -> Surface {
        self.surfaces.get(chart).copied().unwrap_or_default()
    }

    /// The light a chart's material gives off.
    fn glow(&self, chart: usize) -> DVec3 {
        DVec3::from_array(self.surface(chart).emission.map(f64::from))
    }

    /// Whether the luxel at `p` facing `n` lies inside a solid, not merely on its side: every way up from it meets the back of a face first.
    /// VRAD's light over the chart when any of its luxels lie on a face VRAD lit; the others, such as a ramp's overlap VBSP cut away, take their neighbors' light.
    fn prelit(&self, c: &Chart, reflect: DVec3, full: u16) -> Option<Luxels> {
        let vrad = self.vrad?;
        let faces = vrad.on_plane(c.normal, c.origin);
        if faces.is_empty() {
            return None;
        }
        let n = (c.w * c.h) as usize;
        let dirt = if self.settings.dirt.is_some() { vec![1.0; n] } else { Vec::new() };
        let mut out = Luxels { sh: Vec::with_capacity(n), exitant: Vec::with_capacity(n), buried: Vec::with_capacity(n), dirt, prelit: true };
        for j in 0..c.h {
            for i in 0..c.w {
                // VRAD spreads a displacement's luxels over the flat face under it, as the chart does.
                let flat = c.flat_at(DVec2::new(f64::from(i) + 0.5, f64::from(j) + 0.5));
                let (light, mask) = vrad.light(&faces, flat, c.scale, c.bumps.is_some()).map_or((DVec3::ZERO, full), |l| (l, 0));
                out.sh.push([light, DVec3::ZERO, DVec3::ZERO, DVec3::ZERO]);
                out.exitant.push(light * reflect);
                out.buried.push(mask);
            }
        }
        out.buried.contains(&0).then_some(out)
    }

    fn buried(&self, c: &Chart, p: DVec3, n: DVec3) -> bool {
        let origin = p + n * self.settings.bias;
        [c.bu, -c.bu, c.bv, -c.bv].iter().all(|t| self.bvh.inside(origin, (n + *t * 0.5).normalize_or(n)))
    }

    /// Light from point, spot and sun lights reaching `p` on a face facing `n`.
    fn direct(&self, p: DVec3, n: DVec3, near: &[&Light], seed: DVec2) -> (Sh, DVec3) {
        let mut sh = [DVec3::ZERO; 4];
        let mut total = DVec3::ZERO;
        let bias = self.settings.bias;
        let origin = p + n * bias;
        // Quake lights add up as lightmap levels, turned into light once all are in.
        let (mut level, mut from) = (DVec3::ZERO, DVec3::ZERO);
        let mut add = |l: &Light, light: DVec3, dir: DVec3, ndl: f64| {
            if l.quake.is_some() {
                level += light;
                from += dir * light.max_element().max(0.0);
            } else {
                add_direct(&mut sh, light, dir, ndl);
                total += light;
            }
        };
        for l in near {
            match &l.kind {
                Kind::Sun { toward, spread, shadows } => {
                    let samples = if *spread > 0.0 { self.settings.sun_samples.max(1) } else { 1 };
                    for s in 0..samples {
                        let dir = cone(*toward, *spread, hammersley(s, samples, seed));
                        let ndl = n.dot(dir);
                        // Quake's sun shines from the sky's faces, whatever lies behind them.
                        let shaded = || match l.quake {
                            Some(_) => self.bvh.nearest(origin, dir, 1e9).is_some_and(|(_, owner)| owner != SKY),
                            None => *shadows && self.bvh.occluded(origin, dir, 1e9),
                        };
                        if ndl <= 1e-4 || shaded() {
                            continue;
                        }
                        add(l, l.color * (l.facing(ndl) / f64::from(samples)), dir, ndl);
                    }
                }
                Kind::Point | Kind::Spot { .. } if l.size > 0.0 => {
                    // A light with a size casts soft shadows: shadow rays spread over its sphere.
                    let to = l.pos - origin;
                    let d = to.length();
                    if d < 1e-6 || d > l.range {
                        continue;
                    }
                    let Some((light, dir, ndl)) = self.arrival(l, n, to, d) else { continue };
                    let samples = self.settings.sun_samples.max(1);
                    let spread = (l.size / 2.0 / d).min(1.0).asin();
                    let lit =
                        (0..samples).filter(|s| !self.bvh.occluded(origin, cone(dir, spread, hammersley(*s, samples, seed)), d - l.size / 2.0 - bias)).count();
                    if lit == 0 {
                        continue;
                    }
                    add(l, light * (lit as f64 / f64::from(samples)), dir, ndl);
                }
                Kind::Point | Kind::Spot { .. } => {
                    let to = l.pos - origin;
                    let d = to.length();
                    if d < 1e-6 || d > l.range {
                        continue;
                    }
                    let Some((light, dir, ndl)) = self.arrival(l, n, to, d) else { continue };
                    if self.bvh.occluded(origin, dir, d - bias) {
                        continue;
                    }
                    add(l, light, dir, ndl);
                }
            }
        }
        if level.max_element() > 0.0 {
            let light = self.lights.shown(level);
            let dir = from.normalize_or(n);
            add_direct(&mut sh, light, dir, n.dot(dir).max(1e-4));
            total += light;
        }
        (sh, total)
    }

    /// Light from point or spot `l` arriving along `to`, `d` long, at a face facing `n`, before shadows:
    /// the light times N.L, its direction and N.L; none when it is too dim or faces away.
    fn arrival(&self, l: &Light, n: DVec3, to: DVec3, d: f64) -> Option<(DVec3, DVec3, f64)> {
        let dir = to / d;
        let ndl = n.dot(dir);
        if ndl <= 1e-4 {
            return None;
        }
        let spot = match &l.kind {
            Kind::Spot { dir: aim, cos_outer, cos_inner, exponent } => {
                let c = aim.dot(-dir);
                if c <= *cos_outer {
                    return None;
                }
                if c >= *cos_inner { 1.0 } else { ((c - cos_outer) / (cos_inner - cos_outer).max(1e-6)).powf(*exponent) }
            }
            _ => 1.0,
        };
        let light = l.color * (l.attenuation(d) * spot * l.facing(ndl));
        (light.abs().max_element() >= DIM).then_some((light, dir, ndl))
    }

    /// Light from the glowing faces in `near` at a luxel's sample `points`: what each would shine there with nothing in the way, less the share the rays toward it find blocked.
    fn emitted(&self, points: &[(DVec3, DVec3)], near: &[&Emitter], seed: DVec2) -> (Sh, DVec3) {
        let mut sh = [DVec3::ZERO; 4];
        let mut total = DVec3::ZERO;
        let Some((p, n)) = points.get(points.len() / 2) else { return (sh, total) };
        let mut sum = 0.0;
        // Each emitter's stretch of the unit line is as long as its light here.
        let ends: Vec<f64> = near
            .iter()
            .map(|e| {
                sum += e.share(*p, *n) * e.power;
                sum
            })
            .collect();
        if sum < DIM * DIM {
            return (sh, total);
        }
        let rays = self.settings.rays.max(1);
        let mut weights = 0.0;
        for r in 0..rays {
            let u = hammersley(r, rays, seed);
            let at = u.x * sum;
            let k = ends.partition_point(|end| *end <= at);
            let (Some(e), Some(end), Some((p, n))) = (near.get(k), ends.get(k), points.get(pick(r, points.len()))) else { continue };
            let start = k.checked_sub(1).and_then(|k| ends.get(k)).copied().unwrap_or(0.0);
            let origin = *p + *n * self.settings.bias;
            let to = e.point((at - start) / (end - start).max(1e-12), u.y) - origin;
            let d = to.length();
            let dir = to / d.max(1e-9);
            let weight = e.weight(dir, d, *n) * e.power / (end - start).max(1e-12);
            weights += weight;
            if weight <= 0.0 || self.bvh.occluded(origin, dir, d - self.settings.bias) {
                continue;
            }
            let light = e.light * (weight / e.power);
            add_gathered(&mut sh, light, dir);
            total += light;
        }
        let k = if weights > 0.0 { sum / weights } else { 0.0 };
        (sh.map(|c| c * k), total * k)
    }

    /// Light gathered over the hemispheres at a luxel's sample `points`: what the previous pass left on the faces the rays hit.
    /// With `sampled`, it is the sky and the faces' own glow instead, less that of the faces listed, which [`Scene::emitted`] adds.
    fn gather(&self, points: &[(DVec3, DVec3)], prev: &[Luxels], sampled: Option<&[&Emitter]>, seed: DVec2) -> (Sh, DVec3) {
        let rays = self.settings.rays.max(1);
        let mut sh = [DVec3::ZERO; 4];
        let mut total = DVec3::ZERO;
        for r in 0..rays {
            let Some((p, n)) = points.get(pick(r, points.len())) else { continue };
            let origin = *p + *n * self.settings.bias;
            let dir = cosine(*n, hammersley(r, rays, seed));
            let light = match self.bvh.nearest(origin, dir, 1e9) {
                Some((t, owner)) if owner != NO_CHART => {
                    let (Some(c), Some(lux)) = (self.charts.get(owner as usize), prev.get(owner as usize)) else { continue };
                    let at = c.to_chart(origin + dir * t);
                    if c.surface_at(at).1.dot(dir) >= 0.0 {
                        continue;
                    }
                    match sampled {
                        Some(s) if lux.prelit || s.binary_search_by_key(&owner, |e| e.chart).is_ok() => continue,
                        Some(_) => self.glow(owner as usize),
                        None => {
                            let (i, j) = c.luxel(at);
                            lux.exitant.get((j * c.w + i) as usize).copied().unwrap_or_default()
                        }
                    }
                }
                Some(_) => continue,
                None if sampled.is_some() => self.lights.sky.as_ref().map_or(DVec3::ZERO, |s| s.radiance(dir)),
                None => continue,
            };
            add_gathered(&mut sh, light, dir);
            total += light;
        }
        let k = 1.0 / f64::from(rays);
        (sh.map(|c| c * k), total * k)
    }

    /// The share of its light dirt leaves a luxel sampled at `points`: less the nearer the faces crowding it.
    fn dirt(&self, d: &Dirt, points: &[(DVec3, DVec3)], seed: DVec2) -> f32 {
        let rays = self.settings.rays.max(1);
        let spread = d.angle.to_radians();
        let mut near = 0.0;
        for r in 0..rays {
            let Some((p, n)) = points.get(pick(r, points.len())) else { continue };
            let dir = cone(*n, spread, hammersley(r, rays, seed));
            if let Some((t, _)) = self.bvh.nearest(*p + *n * self.settings.bias, dir, d.depth).filter(|hit| hit.1 != SKY) {
                near += 1.0 - (t / d.depth).min(1.0);
            }
        }
        let crowded = near / f64::from(rays);
        (1.0 - (crowded.powf(d.gain) * d.scale).clamp(0.0, 1.0)) as f32
    }

    /// Runs `work` over every chart on all threads, in chart order.
    fn each_chart<F>(&self, work: F) -> Result<Vec<Luxels>, BakeError>
    where
        F: Fn(usize, &Chart) -> Luxels + Sync,
    {
        let next = std::sync::atomic::AtomicUsize::new(0);
        let threads = if self.settings.threads > 0 { self.settings.threads } else { std::thread::available_parallelism().map_or(4, |n| n.get()) };
        let mut parts: Vec<(usize, Luxels)> = std::thread::scope(|s| {
            let handles: Vec<_> = (0..threads)
                .map(|_| {
                    s.spawn(|| {
                        let mut out = Vec::new();
                        loop {
                            let i = next.fetch_add(1, Ordering::Relaxed);
                            let Some(c) = self.charts.get(i) else { break };
                            if self.progress.cancel.load(Ordering::Relaxed) {
                                break;
                            }
                            out.push((i, work(i, c)));
                            self.progress.done.fetch_add(u64::from(c.w) * u64::from(c.h), Ordering::Relaxed);
                        }
                        out
                    })
                })
                .collect();
            handles.into_iter().map(|h| h.join().map_err(|_| BakeError::Worker)).collect::<Result<Vec<_>, _>>().map(|v| v.into_iter().flatten().collect())
        })?;
        if self.progress.cancel.load(Ordering::Relaxed) {
            return Err(BakeError::Cancelled);
        }
        parts.sort_by_key(|p| p.0);
        Ok(parts.into_iter().map(|p| p.1).collect())
    }
}

/// Bakes `map`. `surface` gives each material's albedo and emission; faces in `skip` get no lightmap.
/// Returns the lightmap and warnings about lights that were skipped.
pub fn bake(
    map: &Map,
    surface: &(dyn Fn(&str) -> Surface + Sync),
    skip: &BTreeSet<(NodeId, FaceId)>,
    settings: &Settings,
    vrad: Option<&Vrad>,
    progress: &Progress,
) -> Result<(Lightmap, Vec<String>), BakeError> {
    let mut charts = charts::build(map, skip, settings.luxel);
    let (lights, warnings) = lights::read(map);
    let surfaces = charts.iter().map(|c| tinted(surface(&c.material), settings.bounce_color, settings.bounce_scale)).collect::<Vec<_>>();
    let emissive = surfaces.iter().any(|s| s.emission.iter().any(|v| *v > 0.0));
    // The sky's and glowing faces' light arrives in a gather of its own, before any of the bounces.
    let arriving = u32::from(lights.sky.is_some() || emissive);
    let gathers = arriving + settings.bounces;
    let luxels: u64 = charts.iter().map(|c| u64::from(c.w) * u64::from(c.h)).sum();
    progress.total.store(luxels * (1 + u64::from(gathers)), Ordering::Relaxed);
    progress.done.store(0, Ordering::Relaxed);
    let scene = Scene { charts: &charts, surfaces, bvh: Bvh::new(triangles(map, &charts, lights.quake())), lights, settings, progress, vrad };
    let fingerprint = crate::bake_fingerprint(map, settings, surface, vrad);
    let side = match settings.extra {
        0 | 1 => 1,
        2 | 3 => 2,
        _ => 4,
    };
    let full = ((1u32 << (side * side)) - 1) as u16;

    let mut totals = scene.each_chart(|ci, c| {
        let near: Vec<&Light> = scene.lights.lights.iter().filter(|l| l.range.is_infinite() || chart_distance(c, l.pos) <= l.range).collect();
        let reflect = if settings.bounces > 0 { DVec3::from_array(scene.surface(ci).albedo.map(f64::from)) } else { DVec3::ZERO };
        if let Some(prelit) = scene.prelit(c, reflect, full) {
            return prelit;
        }
        let n = (c.w * c.h) as usize;
        let mut out = Luxels { sh: Vec::with_capacity(n), exitant: Vec::with_capacity(n), buried: Vec::with_capacity(n), dirt: Vec::new(), prelit: false };
        let mut open = Vec::with_capacity(16);
        for j in 0..c.h {
            for i in 0..c.w {
                let index = (j * c.w + i) as usize;
                let mut mask = 0u16;
                open.clear();
                for (s, at) in sub_points(i, j, side).enumerate() {
                    let (p, n) = c.sample_at(at);
                    if scene.buried(c, p, n) {
                        mask |= 1 << s;
                    } else {
                        open.push((p, n));
                    }
                }
                let mut sh = [DVec3::ZERO; 4];
                let mut total = DVec3::ZERO;
                for (s, (p, n)) in open.iter().enumerate() {
                    let (light, sum) = scene.direct(*p, *n, &near, seed(ci, index) + STEP * s as f64);
                    (0..4).for_each(|k| sh[k] += light[k]);
                    total += sum;
                }
                let k = 1.0 / open.len().max(1) as f64;
                out.sh.push(sh.map(|v| v * k));
                out.exitant.push(total * k * reflect);
                out.buried.push(mask);
                if let Some(d) = &settings.dirt {
                    out.dirt.push(scene.dirt(d, &open, seed(ci, index + 15_485_863)));
                }
            }
        }
        out
    })?;

    let blocks: BTreeSet<u32> = scene.bvh.owners().collect();
    let glowing = |(i, c): (usize, &Chart)| {
        let seen = blocks.contains(&(i as u32)) && totals.get(i).is_some_and(|t| !t.prelit);
        seen.then(|| Emitter::new(i, c, scene.glow(i))).flatten()
    };
    let emitters: Vec<Emitter> = charts.iter().enumerate().filter_map(glowing).collect();

    let mut prev = totals.clone();
    for pass in 0..gathers {
        let first = pass < arriving;
        let mut next = scene.each_chart(|ci, c| {
            let near = if first { emit::near(&emitters, c) } else { Vec::new() };
            let albedo = DVec3::from_array(scene.surface(ci).albedo.map(f64::from));
            let n = (c.w * c.h) as usize;
            let mut out = Luxels { sh: Vec::with_capacity(n), exitant: Vec::with_capacity(n), buried: Vec::new(), dirt: Vec::new(), prelit: false };
            if totals.get(ci).is_some_and(|t| t.prelit) {
                out.sh.resize(n, Sh::default());
                out.exitant.resize(n, DVec3::ZERO);
                return out;
            }
            let buried = totals.get(ci).map_or(&[][..], |t| t.buried.as_slice());
            let mut open = Vec::with_capacity(16);
            for j in 0..c.h {
                for i in 0..c.w {
                    let index = (j * c.w + i) as usize;
                    let mask = buried.get(index).copied().unwrap_or(0);
                    open.clear();
                    open.extend(sub_points(i, j, side).enumerate().filter(|(s, _)| mask & (1 << s) == 0).map(|(_, at)| c.sample_at(at)));
                    let aim = seed(ci, index + 7919 * (pass as usize + 1));
                    let (mut sh, mut total) =
                        if open.is_empty() { Default::default() } else { scene.gather(&open, &prev, first.then_some(near.as_slice()), aim) };
                    if !near.is_empty() {
                        let (light, sum) = scene.emitted(&open, &near, aim);
                        (0..4).for_each(|k| sh[k] += light[k]);
                        total += sum;
                    }
                    out.sh.push(sh);
                    out.exitant.push(total * albedo);
                }
            }
            out
        })?;
        if first {
            // What the lamps' light left on the faces waits for the first bounce.
            for (n, p) in next.iter_mut().zip(&prev) {
                n.exitant.iter_mut().zip(&p.exitant).for_each(|(a, b)| *a += *b);
            }
        }
        for (t, g) in totals.iter_mut().zip(&next) {
            for (a, b) in t.sh.iter_mut().zip(&g.sh) {
                for k in 0..4 {
                    a[k] += b[k];
                }
            }
        }
        prev = next;
    }

    let mut warnings = warnings;
    if vrad.is_some() {
        let kept = totals.iter().filter(|t| t.prelit).count();
        warnings.push(format!("{kept} of {} faces keep the light their map was compiled with; the rest are baked", charts.len()));
    }
    let min = scene.lights.minlight;
    // Quake's dirt darkens lightmap levels, which are screen space.
    let dirt_curve = if scene.lights.quake() { 2.2 } else { 1.0 };
    for (t, c) in totals.iter_mut().zip(&charts) {
        for (sh, left) in t.sh.iter_mut().zip(&t.dirt) {
            *sh = sh.map(|v| v * f64::from(*left).powf(dirt_curve));
        }
        let buried: Vec<bool> = t.buried.iter().map(|m| *m == full).collect();
        mend(&mut t.sh, &buried, c.w as usize, c.h as usize);
        if t.prelit {
            continue;
        }
        soften(&mut t.sh, c.w as usize, c.h as usize, settings.soft.min(8) as usize);
        if scene.lights.minlight_exclude.iter().any(|m| m.eq_ignore_ascii_case(&c.material)) {
            continue;
        }
        for sh in &mut t.sh {
            sh[0] = sh[0].max(min);
        }
    }
    let collapsed: Vec<Option<Sh>> = totals.iter().map(|t| uniform(&t.sh)).collect();
    for (c, flat) in charts.iter_mut().zip(&collapsed) {
        if flat.is_some() {
            (c.w, c.h) = (1, 1);
        }
    }
    let size = settings.slice.max(64);
    let count = charts::pack(&mut charts, size);
    let texels = (size as usize) * (size as usize);
    let mut slices: Vec<Slice> = (0..count).map(|_| Slice { layers: std::array::from_fn(|_| vec![0u32; texels]) }).collect();
    let mut faces = Vec::with_capacity(charts.len());
    for ((c, t), flat) in charts.iter().zip(&totals).zip(&collapsed) {
        let Some(slice) = slices.get_mut(c.slice as usize) else { continue };
        let mut put = |x: u32, y: u32, sh: &Sh| {
            let at = (y as usize) * (size as usize) + x as usize;
            for (k, v) in pack_sh(sh).iter().enumerate() {
                if let Some(texel) = slice.layers[k].get_mut(at) {
                    *texel = rgbe::encode(*v);
                }
            }
        };
        let uv = match flat {
            Some(sh) => {
                put(c.x, c.y, sh);
                let s = size as f32;
                [[0.0, 0.0, 0.0, (c.x as f32 + 0.5) / s], [0.0, 0.0, 0.0, (c.y as f32 + 0.5) / s]]
            }
            None => {
                for j in 0..c.h {
                    for i in 0..c.w {
                        if let Some(sh) = t.sh.get((j * c.w + i) as usize) {
                            put(c.x + i, c.y + j, sh);
                        }
                    }
                }
                c.uv_matrix(size)
            }
        };
        faces.push(FaceMap { node: c.node, face: c.face as u32, slice: c.slice, uv });
    }
    let vertex_light = vrad.map_or_else(Vec::new, |v| v.vertex_light.iter().map(|l| l.iter().map(|c| crate::rgbe::encode(*c)).collect()).collect());
    Ok((Lightmap { fingerprint, size, slices, faces, vertex_light }, warnings))
}

/// Gives each buried luxel the light of the luxels around it, nearest first, so filtering beside a brush that sits on the face reads no darkness from under it.
fn mend(sh: &mut [Sh], buried: &[bool], w: usize, h: usize) {
    let mut open = buried.to_vec();
    if sh.len() != w * h || open.len() != w * h || !open.contains(&false) {
        return;
    }
    loop {
        let mut filled = Vec::new();
        for at in (0..w * h).filter(|at| open[*at]) {
            let (i, j) = (at % w, at / w);
            let mut sum = [DVec3::ZERO; 4];
            let mut count = 0.0;
            for y in j.saturating_sub(1)..(j + 2).min(h) {
                for x in i.saturating_sub(1)..(i + 2).min(w) {
                    if !open[y * w + x] {
                        (0..4).for_each(|k| sum[k] += sh[y * w + x][k]);
                        count += 1.0;
                    }
                }
            }
            if count > 0.0 {
                filled.push((at, sum.map(|v| v / count)));
            }
        }
        if filled.is_empty() {
            return;
        }
        for (at, light) in filled {
            sh[at] = light;
            open[at] = false;
        }
    }
}

/// Averages each luxel with those up to `n` away on every side, inside its chart.
fn soften(sh: &mut [Sh], w: usize, h: usize, n: usize) {
    if n == 0 || sh.len() != w * h {
        return;
    }
    // Rows, then columns: (luxels along a line, the step between them, lines, the step between lines).
    for (len, stride, lines, step) in [(w, 1, h, w), (h, w, w, 1)] {
        let from = sh.to_vec();
        for line in 0..lines {
            for at in 0..len {
                let (lo, hi) = (at.saturating_sub(n), (at + n + 1).min(len));
                let mut sum = [DVec3::ZERO; 4];
                for near in lo..hi {
                    (0..4).for_each(|k| sum[k] += from[line * step + near * stride][k]);
                }
                sh[line * step + at * stride] = sum.map(|v| v / (hi - lo) as f64);
            }
        }
    }
}

/// The closest distance from `p` to any point of the chart's rectangle.
pub(crate) fn chart_distance(c: &Chart, p: DVec3) -> f64 {
    let local = c.to_chart(p);
    let clamped = local.clamp(DVec2::ZERO, DVec2::new(f64::from(c.w), f64::from(c.h)));
    let plane = (p - c.origin).dot(c.normal);
    let reach = c.bumps.as_ref().map_or(0.0, |b| b.reach);
    ((((local - clamped) * c.scale).length_squared() + plane * plane).sqrt() - reach).max(0.0)
}

/// The one value every luxel shares, when they all match closely enough to need a single luxel.
fn uniform(sh: &[Sh]) -> Option<Sh> {
    let first = *sh.first()?;
    let close = |a: DVec3, b: DVec3| (a - b).abs().max_element() <= 1e-3 + 0.01 * a.abs().max(b.abs()).max_element();
    sh.iter().all(|s| (0..4).all(|k| close(s[k], first[k]))).then_some(first)
}

/// The four texels Godot stores: L0 as is, and each L1 band divided by 8 L0 and shifted into 0 to 1.
fn pack_sh(sh: &Sh) -> [DVec3; 4] {
    let l0 = sh[0].max(DVec3::ZERO);
    let band = |l1: DVec3| (l1 / (l0 * 8.0 + DVec3::splat(1e-6)) + DVec3::splat(0.5)).clamp(DVec3::ZERO, DVec3::ONE);
    [l0, band(sh[1]), band(sh[2]), band(sh[3])]
}

/// What Godot's shader shows for packed texels on a face with normal `n`.
pub fn shade(texels: &[DVec3; 4], n: DVec3) -> DVec3 {
    let n = godot_axes(n);
    let l0 = texels[0];
    let l1 = |t: DVec3| (t - DVec3::splat(0.5)) * 2.0;
    l0 + l1(texels[1]) * n.y * (l0 * 4.0) + l1(texels[2]) * n.z * (l0 * 4.0) + l1(texels[3]) * n.x * (l0 * 4.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sky_brushes_let_the_sun_through() {
        assert!(!casts_shadow("tools/toolsskybox"));
        assert!(!casts_shadow("TOOLS/toolsskybox2d"));
        assert!(!casts_shadow("tools/toolsplayerclip"));
        assert!(!casts_shadow("tools/toolstrigger"));
        assert!(casts_shadow("tools/toolsnodraw"));
        assert!(casts_shadow("tools/toolsblocklight"));
    }

    #[test]
    fn a_direct_light_shades_back_to_its_brightness() {
        for (dir, n) in [(DVec3::Z, DVec3::Z), (DVec3::new(0.6, 0.0, 0.8), DVec3::Z), (DVec3::new(0.0, 0.8, 0.6), DVec3::new(0.0, 0.6, 0.8))] {
            let ndl = n.dot(dir);
            let mut sh = [DVec3::ZERO; 4];
            add_direct(&mut sh, DVec3::ONE * ndl, dir, ndl);
            let seen = shade(&pack_sh(&sh), n);
            assert!((seen.x - ndl).abs() < 0.01, "{dir} on {n}: {seen} vs {ndl}");
        }
    }

    #[test]
    fn light_from_one_side_points_the_l1_band_that_way() {
        let mut sh = [DVec3::ZERO; 4];
        let dir = DVec3::new(0.7, 0.0, 0.714).normalize();
        add_direct(&mut sh, DVec3::ONE * dir.z, dir, dir.z);
        let packed = pack_sh(&sh);
        assert!(packed[3].x > 0.5, "Godot's x band, the map's x: {}", packed[3]);
        assert!(packed[1].x > 0.5, "Godot's y band is the map's up: {}", packed[1]);
        assert!((packed[2].x - 0.5).abs() < 1e-9, "Godot's z band, the map's -y: {}", packed[2]);
    }

    #[test]
    fn buried_luxels_take_the_light_around_them() {
        let lit = |v: f64| [DVec3::splat(v), DVec3::ZERO, DVec3::ZERO, DVec3::ZERO];
        let mut sh = [lit(1.0), lit(0.0), lit(0.0), lit(0.0), lit(3.0)];
        mend(&mut sh, &[false, true, true, true, false], 5, 1);
        assert_eq!(sh.map(|s| s[0].x), [1.0, 1.0, 2.0, 3.0, 3.0]);
        let mut all = [lit(0.0); 4];
        mend(&mut all, &[true; 4], 2, 2);
        assert_eq!(all, [lit(0.0); 4], "a face buried whole has no light to take");
    }

    #[test]
    fn soften_averages_neighbors_inside_the_chart() {
        let lit = |v: f64| [DVec3::splat(v), DVec3::ZERO, DVec3::ZERO, DVec3::ZERO];
        let mut row = [lit(0.0), lit(0.0), lit(3.0), lit(0.0), lit(0.0)];
        soften(&mut row, 5, 1, 1);
        assert_eq!(row.map(|s| s[0].x), [0.0, 1.0, 1.0, 1.0, 0.0]);
        let mut column = [lit(0.0), lit(4.0)];
        soften(&mut column, 1, 2, 1);
        assert_eq!(column.map(|s| s[0].x), [2.0, 2.0], "the chart's edge averages only what is there");
        let mut same = [lit(1.0), lit(5.0)];
        soften(&mut same, 2, 1, 0);
        assert_eq!(same.map(|s| s[0].x), [1.0, 5.0]);
    }

    #[test]
    fn bounce_color_scale_grays_the_albedo_at_the_same_brightness() {
        let red = Surface { albedo: [0.8, 0.1, 0.1], emission: [0.0; 3] };
        assert_eq!(tinted(red, 1.0, 1.0), red);
        let gray = tinted(red, 0.0, 1.0).albedo;
        assert!(gray[0] == gray[1] && gray[1] == gray[2], "{gray:?}");
        assert!((gray[0] - (0.2126 * 0.8 + 0.7152 * 0.1 + 0.0722 * 0.1)).abs() < 1e-6, "{gray:?}");
    }

    #[test]
    fn uniform_charts_collapse_and_varied_ones_do_not() {
        let a = [DVec3::splat(0.2), DVec3::ZERO, DVec3::ZERO, DVec3::ZERO];
        let mut b = a;
        b[0] = DVec3::splat(0.4);
        assert!(uniform(&[a, a, a]).is_some());
        assert!(uniform(&[a, b]).is_none());
    }
}
