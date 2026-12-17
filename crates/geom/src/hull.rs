use glam::DVec3;

use crate::{EPSILON, Plane};

/// The most points whose hull is found by trying every triple when growing one fails.
const EXACT: usize = 256;

/// Planes of the convex hull of `points`, each with three of its vertices in the map file order
/// (clockwise seen from outside). `None` when the points do not span a volume.
pub fn convex_hull(points: &[DVec3]) -> Option<Vec<[DVec3; 3]>> {
    convex_hull_within(points, EPSILON)
}

/// [`convex_hull`] with corners up to `flat` off a face still counted as on it, which makes one face of a side that measured or converted corners leave slightly bent.
/// `None` as well for more than [`EXACT`] points when `flat` is looser than the kernel's own tolerance.
pub fn convex_hull_within(points: &[DVec3], flat: f64) -> Option<Vec<[DVec3; 3]>> {
    let mut pts: Vec<DVec3> = Vec::with_capacity(points.len());
    for p in points {
        if p.is_finite() && !pts.iter().any(|q| q.distance_squared(*p) < EPSILON * EPSILON) {
            pts.push(*p);
        }
    }
    let first = *pts.first()?;
    let b = (1..pts.len()).max_by(|&i, &j| pts[i].distance_squared(first).total_cmp(&pts[j].distance_squared(first)))?;
    let line = pts[b] - first;
    let c = (1..pts.len()).filter(|&i| i != b).max_by(|&i, &j| {
        let d = |k: usize| (pts[k] - first).cross(line).length_squared();
        d(i).total_cmp(&d(j))
    })?;
    let normal = line.cross(pts[c] - first);
    if normal.length() < EPSILON {
        return None;
    }
    let d =
        (1..pts.len()).filter(|&i| i != b && i != c).max_by(|&i, &j| ((pts[i] - first).dot(normal)).abs().total_cmp(&((pts[j] - first).dot(normal)).abs()))?;
    if ((pts[d] - first).dot(normal)).abs() / normal.length() < EPSILON {
        return None;
    }

    let mut faces = if flat > EPSILON { Vec::new() } else { grown(&pts, b, c, d) };
    // Nearly coplanar points can fold a grown triangle inward, which leaves a point in front of it.
    let folded = faces.iter().map(|f| plane(f, &pts)).any(|(n, dist)| pts.iter().any(|p| n.dot(*p) - dist > 2.0 * EPSILON));
    // ponytail: trying every triple is exact but cubic, so a set past EXACT keeps its grown hull, folds and all.
    if (folded || faces.is_empty()) && pts.len() <= EXACT {
        faces = supporting(&pts, flat);
        let area = |f: &[usize; 3]| (pts[f[1]] - pts[f[0]]).cross(pts[f[2]] - pts[f[0]]).length_squared();
        faces.sort_by(|f, g| area(g).total_cmp(&area(f)));
    }

    // Merge coplanar triangles into one plane each, judged by their corners: far from the origin a
    // tiny tilt moves a plane's distance by more than the tolerance.
    let mut out: Vec<(Plane, [DVec3; 3])> = Vec::new();
    for f in &faces {
        let (n, dist) = plane(f, &pts);
        if n == DVec3::ZERO {
            continue;
        }
        let p = Plane { normal: n, dist };
        if out.iter().any(|(q, _)| q.normal.dot(n) > 1.0 - EPSILON && f.iter().all(|&k| q.distance(pts[k]).abs() <= flat)) {
            continue;
        }
        // Reversed so the points run clockwise seen from outside.
        out.push((p, [pts[f[2]], pts[f[1]], pts[f[0]]]));
    }
    (out.len() >= 4).then(|| out.into_iter().map(|(_, pts)| pts).collect())
}

/// A triangle's unit normal and distance, counter-clockwise seen from the front.
fn plane(f: &[usize; 3], pts: &[DVec3]) -> (DVec3, f64) {
    let n = (pts[f[1]] - pts[f[0]]).cross(pts[f[2]] - pts[f[0]]).normalize_or_zero();
    (n, n.dot(pts[f[0]]))
}

/// Every triangle of three points that no point lies more than `flat` in front of, facing out: the hull's faces, which nearly coplanar points cannot fold inward.
fn supporting(pts: &[DVec3], flat: f64) -> Vec<[usize; 3]> {
    let mut out = Vec::new();
    for i in 0..pts.len() {
        for j in i + 1..pts.len() {
            for k in j + 1..pts.len() {
                let (u, v) = (pts[j] - pts[i], pts[k] - pts[i]);
                let cross = u.cross(v);
                // A sliver's normal is noise.
                if cross.length_squared() < EPSILON * EPSILON * u.length_squared().max(v.length_squared()).max((v - u).length_squared()) {
                    continue;
                }
                let n = cross.normalize();
                let dist = n.dot(pts[i]);
                let (mut front, mut back) = (false, false);
                for p in pts {
                    let side = n.dot(*p) - dist;
                    front |= side > flat;
                    back |= side < -flat;
                    if front && back {
                        break;
                    }
                }
                match (front, back) {
                    (false, _) => out.push([i, j, k]),
                    (true, false) => out.push([i, k, j]),
                    (true, true) => {}
                }
            }
        }
    }
    out
}

/// The hull grown a point at a time from the tetrahedron of the first point and `b`, `c`, `d`.
fn grown(pts: &[DVec3], b: usize, c: usize, d: usize) -> Vec<[usize; 3]> {
    let mut faces: Vec<[usize; 3]> = vec![[0, b, c], [0, c, d], [0, d, b], [b, d, c]];
    let centroid = (pts[0] + pts[b] + pts[c] + pts[d]) / 4.0;
    for f in &mut faces {
        let (n, dist) = plane(f, pts);
        if n.dot(centroid) - dist > 0.0 {
            f.swap(1, 2);
        }
    }
    for i in 0..pts.len() {
        if [0, b, c, d].contains(&i) {
            continue;
        }
        let p = pts[i];
        let visible: Vec<bool> = faces
            .iter()
            .map(|f| {
                let (n, dist) = plane(f, pts);
                n.dot(p) - dist > EPSILON
            })
            .collect();
        if !visible.iter().any(|v| *v) {
            continue;
        }
        let mut horizon = Vec::new();
        for (f, _) in faces.iter().zip(&visible).filter(|(_, v)| **v) {
            for k in 0..3 {
                let (a, e) = (f[k], f[(k + 1) % 3]);
                let shared = faces.iter().zip(&visible).any(|(g, v)| *v && (0..3).any(|m| g[m] == e && g[(m + 1) % 3] == a));
                if !shared {
                    horizon.push((a, e));
                }
            }
        }
        faces = faces.into_iter().zip(visible).filter(|(_, v)| !v).map(|(f, _)| f).collect();
        faces.extend(horizon.into_iter().map(|(a, e)| [a, e, i]));
    }
    faces
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Solid;

    fn cube_points() -> Vec<DVec3> {
        let mut v = Vec::new();
        for x in [0.0, 64.0] {
            for y in [0.0, 64.0] {
                for z in [0.0, 64.0] {
                    v.push(DVec3::new(x, y, z));
                }
            }
        }
        v
    }

    fn volume(planes: &[[DVec3; 3]]) -> f64 {
        let planes: Vec<Plane> = planes.iter().map(|p| Plane::from_points(p[0], p[1], p[2]).unwrap()).collect();
        Solid::from_planes(&planes).unwrap().volume()
    }

    /// A barely twisted side far from the origin splits into two triangles whose planes differ in
    /// distance by more than the tolerance; they still make one face.
    #[test]
    fn far_twisted_prism_has_volume() {
        let pts = [
            DVec3::new(-11.0236, 5012.839155456906, -1156.1988059226474),
            DVec3::new(11.0236, 5012.839155456906, -1156.1988059226474),
            DVec3::new(0.0, 5015.469276057457, -1139.8739194364705),
            DVec3::new(-11.0236, 5148.055643845252, -1176.6054358167867),
            DVec3::new(11.0236, 5148.055643845252, -1176.6054358167867),
            DVec3::new(0.0, 5150.363721539663, -1160.2319135776177),
        ];
        let hull = convex_hull(&pts).unwrap();
        assert_eq!(hull.len(), 5);
        assert!(volume(&hull) > 20_000.0);
    }

    /// A wedge of a curved ramp as a model's collision lists it: five corners on each end plane, off it by float noise.
    #[test]
    fn noisy_coplanar_corners_make_no_inward_face() {
        let pts = [
            DVec3::new(-462.78459, 707.97426, -351.99992),
            DVec3::new(-462.78463, 707.97426, -320.00001),
            DVec3::new(-963.59623, 601.52339, 320.00005),
            DVec3::new(-994.89674, 594.87014, 320.00005),
            DVec3::new(-994.89659, 594.86999, -351.99992),
            DVec3::new(-472.90794, 760.05468, -319.99993),
            DVec3::new(-472.90801, 760.05476, -351.99992),
            DVec3::new(-977.1296, 671.14681, 320.00008),
            DVec3::new(-1008.64336, 665.59005, 320.00008),
            DVec3::new(-1008.64321, 665.59005, -351.99992),
        ];
        let hull = convex_hull(&pts).unwrap();
        let planes: Vec<Plane> = hull.iter().map(|p| Plane::from_points(p[0], p[1], p[2]).unwrap()).collect();
        assert!(planes.iter().all(|pl| pts.iter().all(|p| pl.distance(*p) < 0.01)), "every corner is behind every face");
        let solid = Solid::from_planes(&planes).unwrap();
        assert!(solid.vertices().all(|v| pts.iter().any(|p| p.distance(v) < 0.01)), "and the solid has no corner of its own");
        assert_eq!(solid.faces.iter().flatten().count(), 7);
    }

    #[test]
    fn cube_hull() {
        let mut pts = cube_points();
        pts.push(DVec3::splat(32.0));
        pts.push(DVec3::new(0.0, 0.0, 0.0));
        let hull = convex_hull(&pts).unwrap();
        assert_eq!(hull.len(), 6);
        assert!((volume(&hull) - 64.0f64.powi(3)).abs() < 1e-6);
    }

    #[test]
    fn moved_vertex() {
        let mut pts = cube_points();
        let last = pts.len() - 1;
        pts[last] = DVec3::new(96.0, 96.0, 96.0);
        let hull = convex_hull(&pts).unwrap();
        assert!(volume(&hull) > 64.0f64.powi(3));
        let wedge: Vec<DVec3> = cube_points().into_iter().filter(|p| !(p.x == 64.0 && p.z == 64.0)).collect();
        let hull = convex_hull(&wedge).unwrap();
        assert_eq!(hull.len(), 5);
        assert!((volume(&hull) - 64.0f64.powi(3) / 2.0).abs() < 1e-6);
    }

    #[test]
    fn degenerate() {
        assert!(convex_hull(&[]).is_none());
        assert!(convex_hull(&[DVec3::ZERO, DVec3::X, DVec3::Y, DVec3::new(1.0, 1.0, 0.0)]).is_none());
        assert!(convex_hull(&[DVec3::ZERO, DVec3::X, DVec3::X * 2.0]).is_none());
    }
}
