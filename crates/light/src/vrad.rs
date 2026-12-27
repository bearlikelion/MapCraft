//! The lightmaps a ported map was compiled with, by VRAD or a Quake light tool, which a bake keeps on the faces they still fit.
//!
//! The layout, little endian: `MCVR`, u32 version 1, u32 face count, then per face the plane
//! (normal and distance, 4 x f32), two rows (8 x f32) taking a point to its luxel (luxel centers
//! at whole numbers), u32 width, height and point count, the outline (3 x f32 each), and width x
//! height ColorRGBExp32 luxels row by row. A displacement's rows are zero: its luxels spread evenly
//! over its four-point outline, across from the first point to the last and down from the first to the second.
//! A blob may go on with light baked per model vertex: a u32 count, then per entry a u32 vertex count
//! and that many ColorRGBExp32 colors. An entity's `vertex_light` key names its entry.
//! After that it may end with the compiled map's sky, which starts with `MCSK` (`docs/mcsky-format.md`).

use std::collections::HashMap;

use mapcraft_geom::{DVec2, DVec3};

use crate::charts::inverse_bilinear;

struct Face {
    normal: DVec3,
    dist: f64,
    rows: [[f64; 4]; 2],
    w: usize,
    h: usize,
    points: Vec<DVec3>,
    luxels: Vec<DVec3>,
}

impl Face {
    /// A displacement comes with no rows and its base quad as the outline.
    fn displaced(&self) -> bool {
        self.rows == [[0.0; 4]; 2] && self.points.len() == 4
    }
}

/// Faces bucketed by plane distance, so a chart finds the ones on its plane quickly.
pub struct Vrad {
    /// A hash of the bytes it was read from, so a bake's fingerprint changes with them.
    pub print: u64,
    /// Light per vertex of a model, one entry per entity that names it.
    pub vertex_light: Vec<Vec<DVec3>>,
    faces: Vec<Face>,
    by_dist: HashMap<i64, Vec<usize>>,
}

const BUCKET: f64 = 4.0;

impl Vrad {
    pub fn read(bytes: &[u8]) -> Option<Self> {
        let mut r = Reader { bytes, at: 0 };
        if r.take(4)? != b"MCVR" || r.u32()? != 1 {
            return None;
        }
        let count = r.u32()?;
        let mut faces = Vec::new();
        for _ in 0..count {
            let mut f = [0f64; 12];
            for v in &mut f {
                *v = r.f32()?;
            }
            let (w, h, n) = (r.u32()? as usize, r.u32()? as usize, r.u32()? as usize);
            let mut points = Vec::with_capacity(n.min(64));
            for _ in 0..n {
                points.push(DVec3::new(r.f32()?, r.f32()?, r.f32()?));
            }
            let luxels = r.take(w.checked_mul(h)?.checked_mul(4)?)?.as_chunks::<4>().0.iter().map(|&[r, g, b, e]| luxel(r, g, b, e)).collect();
            let row = |k: usize| [f[k], f[k + 1], f[k + 2], f[k + 3]];
            faces.push(Face { normal: DVec3::new(f[0], f[1], f[2]), dist: f[3], rows: [row(4), row(8)], w, h, points, luxels });
        }
        let mut vertex_light = Vec::new();
        for _ in 0..r.u32().unwrap_or(0) {
            let n = r.u32()? as usize;
            vertex_light.push(r.take(n.checked_mul(4)?)?.as_chunks::<4>().0.iter().map(|&[r, g, b, e]| luxel(r, g, b, e)).collect());
        }
        let mut by_dist: HashMap<i64, Vec<usize>> = HashMap::new();
        for (i, f) in faces.iter().enumerate() {
            by_dist.entry((f.dist / BUCKET).round() as i64).or_default().push(i);
        }
        let print = bytes.iter().fold(0xCBF2_9CE4_8422_2325u64, |h, &b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01B3));
        Some(Self { print, vertex_light, faces, by_dist })
    }

    /// The faces lying on the plane through `origin` facing `normal`.
    pub(crate) fn on_plane(&self, normal: DVec3, origin: DVec3) -> Vec<usize> {
        let dist = normal.dot(origin);
        let key = (dist / BUCKET).round() as i64;
        (key - 1..=key + 1)
            .filter_map(|k| self.by_dist.get(&k))
            .flatten()
            .copied()
            .filter(|&i| self.faces.get(i).is_some_and(|f| f.normal.dot(normal) > 0.999 && (f.dist - dist).abs() < 1.0))
            .collect()
    }

    /// The compiled light at `p` from the nearest of `faces` within `reach` of it; a displacement takes its own before a flat face buried under it.
    pub(crate) fn light(&self, faces: &[usize], p: DVec3, reach: f64, displaced: bool) -> Option<DVec3> {
        let near = faces.iter().filter_map(|&i| self.faces.get(i)).map(|f| (f.displaced() != displaced, outside(f, p), f)).filter(|(_, d, _)| *d <= reach);
        near.min_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1))).map(|(_, _, f)| sample(f, p))
    }
}

/// A blob's light and the sky it ends with; either is empty when the blob has none.
pub fn split_sky(bytes: &[u8]) -> (&[u8], &[u8]) {
    let light_end = || {
        let mut r = Reader { bytes, at: 0 };
        if r.take(4)? != b"MCVR" || r.u32()? != 1 {
            return None;
        }
        let faces = r.u32()?;
        for _ in 0..faces {
            r.take(48)?;
            let (w, h, n) = (r.u32()? as usize, r.u32()? as usize, r.u32()? as usize);
            r.take(n.checked_mul(12)?)?;
            r.take(w.checked_mul(h)?.checked_mul(4)?)?;
        }
        let entries = r.u32()?;
        for _ in 0..entries {
            let n = r.u32()? as usize;
            r.take(n.checked_mul(4)?)?;
        }
        Some((r.at, faces == 0 && entries == 0))
    };
    match light_end() {
        Some((at, bare)) if bytes.get(at..).is_some_and(|sky| sky.starts_with(b"MCSK")) => {
            let (light, sky) = bytes.split_at(at);
            (if bare { &[] } else { light }, sky)
        }
        _ => (bytes, &[]),
    }
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let s = self.bytes.get(self.at..self.at.checked_add(n)?)?;
        self.at += n;
        Some(s)
    }

    fn u32(&mut self) -> Option<u32> {
        self.take(4)?.try_into().ok().map(u32::from_le_bytes)
    }

    fn f32(&mut self) -> Option<f64> {
        self.take(4)?.try_into().ok().map(|b| f64::from(f32::from_le_bytes(b)))
    }
}

/// ColorRGBExp32: bytes scaled by a signed power of two.
fn luxel(r: u8, g: u8, b: u8, e: u8) -> DVec3 {
    DVec3::new(f64::from(r), f64::from(g), f64::from(b)) * (2f64.powi(i32::from(e as i8)) / 255.0)
}

/// How far `p` lies outside the face's convex outline, 0 inside it.
fn outside(f: &Face, p: DVec3) -> f64 {
    let n = f.points.len();
    // The outline's own winding, which runs either way round the plane's normal.
    let turn: DVec3 = (0..n).map(|k| f.points[k].cross(f.points[(k + 1) % n])).sum();
    let mut far = 0.0f64;
    for k in 0..n {
        let (a, b) = (f.points[k], f.points[(k + 1) % n]);
        let out = (b - a).cross(turn).normalize_or_zero();
        far = far.max((p - a).dot(out));
    }
    far
}

/// Where `p` falls among the face's luxels, by its rows or, with none, across its four-point outline.
fn luxel_at(f: &Face, p: DVec3) -> (f64, f64) {
    let within = |v: f64, n: usize| if v.is_finite() { v.clamp(0.0, n.saturating_sub(1) as f64) } else { 0.0 };
    if let ([a, b, c, d], true) = (f.points.as_slice(), f.displaced()) {
        let bu = (*d - *a).normalize_or_zero();
        let bv = f.normal.cross(bu);
        let flat = |q: DVec3| DVec2::new((q - *a).dot(bu), (q - *a).dot(bv));
        let (u, v) = inverse_bilinear([flat(*a), flat(*d), flat(*c), flat(*b)], flat(p)).unwrap_or_default();
        return (within(u * f.w.saturating_sub(1) as f64, f.w), within(v * f.h.saturating_sub(1) as f64, f.h));
    }
    let at = |r: &[f64; 4], n: usize| within(r[0] * p.x + r[1] * p.y + r[2] * p.z + r[3], n);
    (at(&f.rows[0], f.w), at(&f.rows[1], f.h))
}

/// The face's luxels at `p`, filtered between the four nearest.
fn sample(f: &Face, p: DVec3) -> DVec3 {
    let (x, y) = luxel_at(f, p);
    let (x0, y0) = (x.floor() as usize, y.floor() as usize);
    let (x1, y1) = ((x0 + 1).min(f.w.saturating_sub(1)), (y0 + 1).min(f.h.saturating_sub(1)));
    let (fx, fy) = (x - x0 as f64, y - y0 as f64);
    let get = |i: usize, j: usize| f.luxels.get(j * f.w + i).copied().unwrap_or_default();
    let top = get(x0, y0).lerp(get(x1, y0), fx);
    let bottom = get(x0, y1).lerp(get(x1, y1), fx);
    top.lerp(bottom, fy)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(luxels: [[u8; 4]; 4]) -> Vec<u8> {
        let mut b = b"MCVR".to_vec();
        for v in [1u32, 1] {
            b.extend(v.to_le_bytes());
        }
        // Floor at z 0 facing up, luxels 64 units apart from (0, 0).
        for v in [0.0f32, 0.0, 1.0, 0.0, 1.0 / 64.0, 0.0, 0.0, 0.0, 0.0, 1.0 / 64.0, 0.0, 0.0] {
            b.extend(v.to_le_bytes());
        }
        for v in [2u32, 2, 4] {
            b.extend(v.to_le_bytes());
        }
        for p in [[0.0f32, 0.0, 0.0], [64.0, 0.0, 0.0], [64.0, 64.0, 0.0], [0.0, 64.0, 0.0]] {
            p.iter().for_each(|v| b.extend(v.to_le_bytes()));
        }
        b.extend(luxels.concat());
        b
    }

    #[test]
    fn reads_and_filters_the_luxels_of_the_face_under_a_point() {
        let v = Vrad::read(&square([[255, 0, 0, 0], [255, 0, 0, 0], [0, 0, 0, 0], [0, 0, 0, 0]])).unwrap();
        let faces = v.on_plane(DVec3::Z, DVec3::new(5.0, 5.0, 0.0));
        assert_eq!(faces.len(), 1);
        assert!((v.light(&faces, DVec3::new(32.0, 0.0, 0.0), 1.0, false).unwrap().x - 1.0).abs() < 1e-9);
        assert!((v.light(&faces, DVec3::new(0.0, 32.0, 0.0), 1.0, false).unwrap().x - 0.5).abs() < 1e-9);
        assert!(v.light(&faces, DVec3::new(0.0, 200.0, 0.0), 8.0, false).is_none(), "a point off every face finds no light");
        assert!(v.on_plane(DVec3::Z, DVec3::new(0.0, 0.0, 16.0)).is_empty());
        assert!(v.on_plane(-DVec3::Z, DVec3::ZERO).is_empty());
        let mut f = v.faces.into_iter().next().unwrap();
        assert_eq!(outside(&f, DVec3::new(32.0, 32.0, 0.0)), 0.0);
        f.points.reverse();
        assert_eq!(outside(&f, DVec3::new(32.0, 32.0, 0.0)), 0.0, "either winding holds its inside");
        assert!((outside(&f, DVec3::new(32.0, 80.0, 0.0)) - 16.0).abs() < 1e-9);
    }

    #[test]
    fn a_displacements_luxels_spread_over_its_outline() {
        // A trapezoid from the start corner: down to (0, 64), across to (128, 0), its far corner pulled in to (64, 64).
        let points = vec![DVec3::ZERO, DVec3::new(0.0, 64.0, 0.0), DVec3::new(64.0, 64.0, 0.0), DVec3::new(128.0, 0.0, 0.0)];
        let f = Face { normal: DVec3::Z, dist: 0.0, rows: [[0.0; 4]; 2], w: 3, h: 2, points, luxels: (0..6).map(|k| DVec3::splat(f64::from(k))).collect() };
        let at = |x: f64, y: f64| sample(&f, DVec3::new(x, y, 0.0)).x;
        assert!((at(128.0, 0.0) - 2.0).abs() < 1e-9 && (at(0.0, 64.0) - 3.0).abs() < 1e-9 && (at(64.0, 64.0) - 5.0).abs() < 1e-9);
        assert!((at(32.0, 64.0) - 4.0).abs() < 1e-9, "halfway along the short side is the middle luxel");
        let bad = Face { points: vec![DVec3::NAN; 4], ..f };
        assert!(sample(&bad, DVec3::ZERO).is_finite());
    }

    #[test]
    fn a_displacement_takes_its_own_light_over_a_buried_face() {
        let mut bytes = square([[0, 0, 0, 0]; 4]);
        let terrain = square([[255, 0, 0, 0]; 4]);
        bytes.extend(&terrain[12..]);
        bytes[8] = 2;
        let rows = bytes.len() - terrain.len() + 12 + 16;
        bytes[rows..rows + 32].fill(0);
        let v = Vrad::read(&bytes).unwrap();
        let faces = v.on_plane(DVec3::Z, DVec3::ZERO);
        let at = DVec3::new(32.0, 32.0, 0.0);
        assert_eq!((v.light(&faces, at, 1.0, true).unwrap().x, v.light(&faces, at, 1.0, false).unwrap().x), (1.0, 0.0));
    }

    #[test]
    fn vertex_light_follows_the_faces() {
        let mut blob = square([[0, 0, 0, 0]; 4]);
        assert!(Vrad::read(&blob).unwrap().vertex_light.is_empty());
        blob.extend([1u32, 2].iter().flat_map(|v| v.to_le_bytes()));
        blob.extend([255, 0, 0, 0, 0, 255, 0, 1]);
        assert_eq!(Vrad::read(&blob).unwrap().vertex_light, [vec![DVec3::X, DVec3::Y * 2.0]]);
        assert!(Vrad::read(&blob[..blob.len() - 1]).is_none(), "a cut entry is damage");
    }

    #[test]
    fn a_blobs_sky_splits_off_its_end() {
        let mut blob = square([[0, 0, 0, 0]; 4]);
        assert!(split_sky(&blob).1.is_empty());
        blob.extend(0u32.to_le_bytes());
        let light = blob.len();
        blob.extend(b"MCSK\x01\0\0\0");
        let (kept, sky) = split_sky(&blob);
        assert_eq!((kept.len(), sky), (light, &b"MCSK\x01\0\0\0"[..]));
        assert!(Vrad::read(kept).is_some(), "the light reads without its sky");
        assert!(split_sky(&blob[4..]).1.is_empty(), "only a light blob has a sky");
        let unlit = split_sky(b"MCVR\x01\0\0\0\0\0\0\0\0\0\0\0MCSK");
        assert_eq!(unlit, (&[][..], &b"MCSK"[..]), "a sky alone leaves no light");
    }

    #[test]
    fn the_exponent_scales_by_powers_of_two() {
        assert!((luxel(255, 0, 0, 2).x - 4.0).abs() < 1e-9);
        assert!((luxel(255, 0, 0, 0xFF).x - 0.5).abs() < 1e-9);
    }
}
