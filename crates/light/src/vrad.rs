//! VRAD's lightmaps from a ported Source map, which a bake keeps on the faces they still fit.
//!
//! The layout, little endian: `MCVR`, u32 version 1, u32 face count, then per face the plane
//! (normal and distance, 4 x f32), two rows (8 x f32) taking a point to its luxel (luxel centers
//! at whole numbers), u32 width, height and point count, the outline (3 x f32 each), and width x
//! height ColorRGBExp32 luxels row by row.

use std::collections::HashMap;

use mapcraft_geom::DVec3;

struct Face {
    normal: DVec3,
    dist: f64,
    rows: [[f64; 4]; 2],
    w: usize,
    h: usize,
    points: Vec<DVec3>,
    luxels: Vec<DVec3>,
}

/// Faces bucketed by plane distance, so a chart finds the ones on its plane quickly.
pub struct Vrad {
    /// A hash of the bytes it was read from, so a bake's fingerprint changes with them.
    pub print: u64,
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
        let mut by_dist: HashMap<i64, Vec<usize>> = HashMap::new();
        for (i, f) in faces.iter().enumerate() {
            by_dist.entry((f.dist / BUCKET).round() as i64).or_default().push(i);
        }
        let print = bytes.iter().fold(0xCBF2_9CE4_8422_2325u64, |h, &b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01B3));
        Some(Self { print, faces, by_dist })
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

    /// VRAD's light at `p` from the nearest of `faces`, when one lies within `reach` of it.
    pub(crate) fn light(&self, faces: &[usize], p: DVec3, reach: f64) -> Option<DVec3> {
        let (d, f) = faces.iter().filter_map(|&i| self.faces.get(i)).map(|f| (outside(f, p), f)).min_by(|a, b| a.0.total_cmp(&b.0))?;
        (d <= reach).then(|| sample(f, p))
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

/// The face's luxels at `p`, filtered between the four nearest.
fn sample(f: &Face, p: DVec3) -> DVec3 {
    let at = |r: &[f64; 4], n: usize| (r[0] * p.x + r[1] * p.y + r[2] * p.z + r[3]).clamp(0.0, n.saturating_sub(1) as f64);
    let (x, y) = (at(&f.rows[0], f.w), at(&f.rows[1], f.h));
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
        assert!((v.light(&faces, DVec3::new(32.0, 0.0, 0.0), 1.0).unwrap().x - 1.0).abs() < 1e-9);
        assert!((v.light(&faces, DVec3::new(0.0, 32.0, 0.0), 1.0).unwrap().x - 0.5).abs() < 1e-9);
        assert!(v.light(&faces, DVec3::new(0.0, 200.0, 0.0), 8.0).is_none(), "a point off every face finds no light");
        assert!(v.on_plane(DVec3::Z, DVec3::new(0.0, 0.0, 16.0)).is_empty());
        assert!(v.on_plane(-DVec3::Z, DVec3::ZERO).is_empty());
        let mut f = v.faces.into_iter().next().unwrap();
        assert_eq!(outside(&f, DVec3::new(32.0, 32.0, 0.0)), 0.0);
        f.points.reverse();
        assert_eq!(outside(&f, DVec3::new(32.0, 32.0, 0.0)), 0.0, "either winding holds its inside");
        assert!((outside(&f, DVec3::new(32.0, 80.0, 0.0)) - 16.0).abs() < 1e-9);
    }

    #[test]
    fn the_exponent_scales_by_powers_of_two() {
        assert!((luxel(255, 0, 0, 2).x - 4.0).abs() < 1e-9);
        assert!((luxel(255, 0, 0, 0xFF).x - 0.5).abs() < 1e-9);
    }
}
