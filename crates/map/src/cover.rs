//! Faces hidden between touching brushes, which engines need not draw.

use std::collections::{BTreeSet, HashMap};

use mapcraft_geom::{Aabb, DVec3, Plane, Winding};

use crate::{FaceId, Map, NodeId, NodeKind};

/// Faces closer than this to an opposite face count as touching it.
const TOUCH: f64 = 0.01;

/// A face's plane rounded so touching opposite faces share a key; a near miss only leaves a face uncovered.
fn key(normal: DVec3, dist: f64) -> [i64; 4] {
    let q = |v: f64, s: f64| (v * s).round() as i64;
    [q(normal.x, 1e4), q(normal.y, 1e4), q(normal.z, 1e4), q(dist, 1.0 / TOUCH)]
}

/// The part of `face` inside `other`, a convex polygon on the same plane facing the other way.
fn overlap(face: &Winding, other: &Winding, normal: DVec3) -> Option<Winding> {
    let n = other.0.len();
    (0..n).try_fold(face.clone(), |w, i| {
        let (a, b) = (other.0[i], other.0[(i + 1) % n]);
        let out = (b - a).cross(-normal).normalize_or_zero();
        w.clip_back(&Plane { normal: out, dist: out.dot(a) })
    })
}

fn inside(p: DVec3, w: &Winding, normal: DVec3) -> bool {
    let n = w.0.len();
    (0..n).all(|i| (w.0[(i + 1) % n] - w.0[i]).cross(-normal).dot(p - w.0[i]) <= TOUCH)
}

/// Faces of world brushes in `only` (all with `None`) wholly covered by touching faces of other world brushes.
/// Faces whose material `see_through` names, such as glass or grates, cover nothing, and neither do a shaded brush's, such as water's.
pub fn covered_faces(map: &Map, only: Option<&BTreeSet<NodeId>>, see_through: &dyn Fn(&str) -> bool) -> BTreeSet<(NodeId, FaceId)> {
    let mut faces: Vec<(NodeId, FaceId, Winding, Plane, Aabb, bool)> = Vec::new();
    for (id, node) in map.nodes() {
        let NodeKind::Brush(b) = &node.kind else { continue };
        // Brush entities may move or be invisible in the game, so they neither cover nor get covered.
        if b.has_displacement() || b.is_clip() || map.ancestors(id).iter().any(|a| map.get(*a).is_some_and(|n| matches!(n.kind, NodeKind::Entity(_)))) {
            continue;
        }
        let Ok(solid) = b.solid() else { continue };
        for (f, w) in b.faces.iter().zip(solid.faces) {
            if let (Some(w), Some(p), false) = (w, f.plane(), !b.draws(f))
                && let Some(bounds) = w.bounds()
            {
                faces.push((id, f.id, w, p, bounds, node.shader.is_some() || see_through(&f.material)));
            }
        }
    }
    let mut by_plane: HashMap<[i64; 4], Vec<usize>> = HashMap::new();
    for (i, f) in faces.iter().enumerate() {
        by_plane.entry(key(f.3.normal, f.3.dist)).or_default().push(i);
    }
    let mut out = BTreeSet::new();
    for (id, face, w, p, bounds, _) in faces.iter().filter(|f| only.is_none_or(|o| o.contains(&f.0))) {
        let Some(others) = by_plane.get(&key(-p.normal, -p.dist)) else { continue };
        let near = Aabb::new(bounds.min - TOUCH, bounds.max + TOUCH);
        let covers: Vec<&Winding> = others.iter().filter_map(|&j| faces.get(j)).filter(|o| o.0 != *id && !o.5 && o.4.intersects(&near)).map(|o| &o.2).collect();
        let area: f64 = covers.iter().filter_map(|o| overlap(w, o, p.normal)).map(|o| o.area()).sum();
        if area < w.area() - TOUCH {
            continue;
        }
        // Overlapping covers can add up to the area and still leave a gap, so spot check points too.
        let c = w.center();
        let n = w.0.len();
        let samples = (0..n).flat_map(|i| [w.0[i], (w.0[i] + w.0[(i + 1) % n]) / 2.0]).map(|q| q + (c - q) * 0.01).chain([c]);
        if samples.into_iter().all(|q| covers.iter().any(|o| inside(q, o, p.normal))) {
            out.insert((*id, *face));
        }
    }
    out
}

/// Overlaps smaller than this, in square units, are faces that merely share an edge.
const MIN_OVERLAP: f64 = 0.1;

/// Faces that flicker because another brush's face lies on the same plane facing the same way.
#[derive(Debug, Default, PartialEq)]
pub struct ZFighting {
    /// Faces the others wholly cover, which can simply stop drawing.
    pub hidden: BTreeSet<(NodeId, FaceId)>,
    /// Faces that only partly overlap, which takes reshaping a brush.
    pub partial: BTreeSet<(NodeId, FaceId)>,
}

pub fn z_fighting(map: &Map) -> ZFighting {
    let mut faces: Vec<(NodeId, FaceId, Winding, Plane, Aabb)> = Vec::new();
    for (id, node) in map.nodes() {
        let NodeKind::Brush(b) = &node.kind else { continue };
        if b.has_displacement() || b.is_clip() || crate::boolean::source_op(map, id).is_some() {
            continue;
        }
        let Ok(solid) = b.solid() else { continue };
        for (f, w) in b.faces.iter().zip(solid.faces) {
            if let (Some(w), Some(p), true) = (w, f.plane(), b.draws(f))
                && let Some(bounds) = w.bounds()
            {
                faces.push((id, f.id, w, p, bounds));
            }
        }
    }
    let mut by_plane: HashMap<[i64; 4], Vec<usize>> = HashMap::new();
    for (i, f) in faces.iter().enumerate() {
        by_plane.entry(key(f.3.normal, f.3.dist)).or_default().push(i);
    }
    let mut out = ZFighting::default();
    // Smallest first, so of two faces the same size one keeps drawing.
    let mut order: Vec<usize> = (0..faces.len()).collect();
    order.sort_by(|a, b| faces.get(*a).map(|f| f.2.area()).partial_cmp(&faces.get(*b).map(|f| f.2.area())).unwrap_or(std::cmp::Ordering::Equal));
    for i in order {
        let Some((id, face, w, p, bounds)) = faces.get(i) else { continue };
        let Some(group) = by_plane.get(&key(p.normal, p.dist)) else { continue };
        let others: Vec<&(NodeId, FaceId, Winding, Plane, Aabb)> =
            group.iter().filter_map(|j| faces.get(*j)).filter(|o| o.0 != *id && o.4.intersects(bounds) && !out.hidden.contains(&(o.0, o.1))).collect();
        let shared: Vec<f64> = others.iter().map(|o| overlap(w, &o.2, -p.normal).map_or(0.0, |x| x.area())).collect();
        if shared.iter().sum::<f64>() >= w.area() - TOUCH {
            // Overlapping covers can add up to the area and still leave a gap, so spot check points too.
            let (c, n) = (w.center(), w.0.len());
            let samples = (0..n).flat_map(|k| [w.0[k], (w.0[k] + w.0[(k + 1) % n]) / 2.0]).map(|q| q + (c - q) * 0.01).chain([c]);
            if samples.into_iter().all(|q| others.iter().any(|o| inside(q, &o.2, -p.normal))) {
                out.hidden.insert((*id, *face));
                continue;
            }
        }
        out.partial.extend(others.iter().zip(&shared).filter(|(_, a)| **a >= MIN_OVERLAP).flat_map(|(o, _)| [(o.0, o.1), (*id, *face)]));
    }
    out.partial.retain(|f| !out.hidden.contains(f));
    out
}

#[cfg(test)]
mod tests {
    use mapcraft_geom::Aabb;

    use super::*;
    use crate::{Brush, ROOT, TexDefaults};

    fn map(boxes: &[(DVec3, DVec3, &str)]) -> (Map, Vec<NodeId>) {
        let mut m = Map::new();
        let mut e = m.edit();
        let ids = boxes
            .iter()
            .map(|(lo, hi, mat)| {
                e.insert(ROOT, NodeKind::Brush(Brush::cuboid(Aabb::new(*lo, *hi), &TexDefaults { material: (*mat).into(), scale: 1.0 }))).unwrap()
            })
            .collect();
        m.apply(e.finish());
        (m, ids)
    }

    fn facing(m: &Map, id: NodeId, normal: DVec3) -> FaceId {
        m.get(id).unwrap().kind.brush().unwrap().faces.iter().find(|f| f.plane().unwrap().normal.distance(normal) < 1e-9).unwrap().id
    }

    #[test]
    fn faces_on_one_plane_facing_one_way_z_fight() {
        let boxes = [
            (DVec3::ZERO, DVec3::splat(64.0), "a"),
            (DVec3::new(16.0, 16.0, 32.0), DVec3::new(48.0, 48.0, 64.0), "b"),
            (DVec3::new(32.0, 0.0, 0.0), DVec3::new(96.0, 64.0, 16.0), "c"),
            (DVec3::new(64.0, 0.0, 16.0), DVec3::new(128.0, 64.0, 64.0), "d"),
        ];
        let (m, ids) = map(&boxes);
        let found = z_fighting(&m);
        assert_eq!(found.hidden, BTreeSet::from([(ids[1], facing(&m, ids[1], DVec3::Z))]), "the small top inside the big one stops drawing");
        let partial = [(0, -DVec3::Z), (2, -DVec3::Z), (0, -DVec3::Y), (2, -DVec3::Y), (0, DVec3::Y), (2, DVec3::Y)];
        assert_eq!(found.partial, partial.into_iter().map(|(i, n)| (ids[i], facing(&m, ids[i], n))).collect(), "tops that touch along an edge do not fight");
        let wall = [
            (DVec3::ZERO, DVec3::new(64.0, 64.0, 16.0), "a"),
            (DVec3::new(64.0, 0.0, 0.0), DVec3::new(128.0, 64.0, 16.0), "b"),
            (DVec3::new(32.0, 16.0, 8.0), DVec3::new(96.0, 48.0, 16.0), "c"),
        ];
        let (m, ids) = map(&wall);
        let found = z_fighting(&m);
        assert_eq!(found.hidden, BTreeSet::from([(ids[2], facing(&m, ids[2], DVec3::Z))]), "two faces together cover a third");
        assert!(found.partial.is_empty());
    }

    #[test]
    fn touching_faces_hide_each_other() {
        let (m, ids) = map(&[(DVec3::ZERO, DVec3::splat(64.0), "a"), (DVec3::new(64.0, 0.0, 0.0), DVec3::new(128.0, 64.0, 64.0), "b")]);
        let covered = covered_faces(&m, None, &|_| false);
        assert_eq!(covered, BTreeSet::from([(ids[0], facing(&m, ids[0], DVec3::X)), (ids[1], facing(&m, ids[1], -DVec3::X))]));
        assert_eq!(covered_faces(&m, Some(&BTreeSet::from([ids[0]])), &|_| false).len(), 1);
    }

    #[test]
    fn see_through_faces_cover_nothing() {
        let (m, ids) = map(&[(DVec3::ZERO, DVec3::splat(64.0), "stone"), (DVec3::new(64.0, 0.0, 0.0), DVec3::new(128.0, 64.0, 64.0), "glass")]);
        let covered = covered_faces(&m, None, &|name| name == "glass");
        assert_eq!(covered, BTreeSet::from([(ids[1], facing(&m, ids[1], -DVec3::X))]), "the stone shows through the glass, which stays hidden against it");
        let (mut m, ids) = map(&[(DVec3::ZERO, DVec3::splat(64.0), "stone"), (DVec3::new(64.0, 0.0, 0.0), DVec3::new(128.0, 64.0, 64.0), "water")]);
        let mut e = m.edit();
        e.set_shader(ids[1], Some("shader_type spatial;".into())).unwrap();
        m.apply(e.finish());
        assert_eq!(
            covered_faces(&m, None, &|_| false),
            BTreeSet::from([(ids[1], facing(&m, ids[1], -DVec3::X))]),
            "nor does a brush its shader may show through"
        );
    }

    #[test]
    fn brush_entities_take_no_part() {
        let (mut m, ids) = map(&[(DVec3::ZERO, DVec3::splat(64.0), "a"), (DVec3::new(64.0, 0.0, 0.0), DVec3::new(128.0, 64.0, 64.0), "b")]);
        let mut e = m.edit();
        let zone = e.insert(ROOT, NodeKind::Entity(crate::Entity::new("zone_start"))).unwrap();
        e.reparent(ids[1], zone, None).unwrap();
        m.apply(e.finish());
        assert!(covered_faces(&m, None, &|_| false).is_empty());
    }

    #[test]
    fn partly_covered_tool_and_split_covers() {
        // The small box covers only part of the big one's side; the big one covers all of the small one's.
        let (m, ids) = map(&[(DVec3::ZERO, DVec3::splat(64.0), "a"), (DVec3::new(64.0, 0.0, 0.0), DVec3::new(96.0, 32.0, 32.0), "b")]);
        assert_eq!(covered_faces(&m, None, &|_| false), BTreeSet::from([(ids[1], facing(&m, ids[1], -DVec3::X))]));
        let (m, _) = map(&[(DVec3::ZERO, DVec3::splat(64.0), "a"), (DVec3::new(64.0, 0.0, 0.0), DVec3::new(128.0, 64.0, 64.0), "tools/toolstrigger")]);
        assert!(covered_faces(&m, None, &|_| false).is_empty(), "a trigger hides nothing");
        let (mut m, ids) = map(&[(DVec3::ZERO, DVec3::splat(64.0), "a"), (DVec3::new(64.0, 0.0, 0.0), DVec3::new(128.0, 64.0, 64.0), "b")]);
        let mut clipped = m.get(ids[1]).and_then(|n| n.kind.brush()).unwrap().clone();
        clipped.faces[0].material = "tools/clip".into();
        let mut e = m.edit();
        e.set_kind(ids[1], NodeKind::Brush(clipped)).unwrap();
        m.apply(e.finish());
        assert!(covered_faces(&m, None, &|_| false).is_empty(), "one clip face makes the whole brush hide nothing");
        // Two halves together cover the big side.
        let (m, ids) = map(&[
            (DVec3::ZERO, DVec3::splat(64.0), "a"),
            (DVec3::new(64.0, 0.0, 0.0), DVec3::new(96.0, 32.0, 64.0), "b"),
            (DVec3::new(64.0, 32.0, 0.0), DVec3::new(96.0, 64.0, 64.0), "b"),
        ]);
        assert!(covered_faces(&m, None, &|_| false).contains(&(ids[0], facing(&m, ids[0], DVec3::X))));
    }
}
