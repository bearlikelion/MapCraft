//! Decals: a material laid over the brush faces a `decal` point entity's box reaches, without cutting them.

use std::collections::{BTreeMap, BTreeSet};

use mapcraft_geom::{Aabb, DMat3, DQuat, DVec2, DVec3, EulerRot, Plane, Solid, Winding};

use crate::mesh_edit::hammer_turn;
use crate::{Brush, Entity, Map, NodeId, NodeKind};

/// The point entity class the views and importers draw as a decal.
pub const CLASS: &str = "decal";
pub const DEFAULT_SIZE: f64 = 64.0;
pub const DEFAULT_DEPTH: f64 = 8.0;
const MAX_SIZE: f64 = 65536.0;
/// Faces turned further from the decal than this cosine, about 72 degrees, take none of it.
const MIN_FACING: f64 = 0.3;

#[derive(Clone, Debug, PartialEq)]
pub struct Decal {
    pub material: String,
    pub origin: DVec3,
    /// Out of the surface, toward whoever looks at the picture.
    pub normal: DVec3,
    /// The picture's right and up, seen from the front.
    pub right: DVec3,
    pub up: DVec3,
    /// Half the width and height.
    pub half: DVec2,
    /// How far the decal reaches along `normal` on each side of `origin`.
    pub depth: f64,
    /// The picture's u and v at its left top corner, then at its right bottom corner.
    pub uv: [f64; 4],
}

/// A brush's drawn surface as convex polygons, counter-clockwise from outside.
#[derive(Clone, Debug, PartialEq)]
pub struct Receiver {
    pub brush: NodeId,
    pub bounds: Aabb,
    /// Each polygon with the index of its face in the brush.
    pub polygons: Vec<(usize, Vec<DVec3>)>,
}

/// The part of a decal lying on one face: corners counter-clockwise from the front, each with its texture coordinates.
#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    pub brush: NodeId,
    pub face: usize,
    pub normal: DVec3,
    pub points: Vec<(DVec3, DVec2)>,
}

fn numbers(e: &Entity, key: &str) -> Vec<f64> {
    e.get(key)
        .unwrap_or_default()
        .split_whitespace()
        .take(4)
        .map(|t| t.parse::<f64>().ok().filter(|v| v.is_finite()))
        .collect::<Option<Vec<_>>>()
        .unwrap_or_default()
}

impl Decal {
    /// The decal `e` describes; `None` for any other class.
    pub fn of(e: &Entity) -> Option<Self> {
        if e.classname != CLASS {
            return None;
        }
        let length = |key: &str, default: f64| numbers(e, key).first().copied().filter(|v| *v > 0.0).unwrap_or(default).min(MAX_SIZE);
        let [pitch, yaw, roll] = match numbers(e, "angles").as_slice() {
            &[p, y, r] => [p, y, r],
            _ => [0.0; 3],
        };
        let turn = DMat3::from_quat(hammer_turn(pitch, yaw, roll));
        let uv = match numbers(e, "uv").as_slice() {
            &[u0, v0, u1, v1] => [u0, v0, u1, v1],
            _ => [0.0, 0.0, 1.0, 1.0],
        };
        Some(Self {
            material: e.get("material").unwrap_or_default().trim().to_string(),
            origin: e.origin().unwrap_or_default(),
            normal: turn.x_axis,
            right: turn.y_axis,
            up: turn.z_axis,
            half: DVec2::new(length("width", DEFAULT_SIZE), length("height", DEFAULT_SIZE)) / 2.0,
            depth: length("depth", DEFAULT_DEPTH),
            uv,
        })
    }

    /// Pitch, yaw and roll in degrees of a decal facing along `normal` with its picture's top toward `up`.
    pub fn angles(normal: DVec3, up: DVec3) -> DVec3 {
        let n = normal.normalize_or(DVec3::Z);
        let right = up.cross(n).try_normalize().unwrap_or_else(|| n.any_orthonormal_vector());
        let turn = DMat3::from_cols(n, right, n.cross(right));
        let (yaw, pitch, roll) = DQuat::from_mat3(&turn).to_euler(EulerRot::ZYX);
        let tidy = |r: f64| {
            let d = (r.to_degrees() * 1e6).round() / 1e6;
            if d == 0.0 { 0.0 } else { d }
        };
        DVec3::new(tidy(pitch), tidy(yaw).rem_euclid(360.0), tidy(roll))
    }

    /// The picture's corners on the decal's own plane, counter-clockwise from the front starting at the left bottom, with their texture coordinates.
    pub fn corners(&self) -> [(DVec3, DVec2); 4] {
        let (r, u) = (self.right * self.half.x, self.up * self.half.y);
        let [u0, v0, u1, v1] = self.uv;
        [
            (self.origin - r - u, DVec2::new(u0, v1)),
            (self.origin + r - u, DVec2::new(u1, v1)),
            (self.origin + r + u, DVec2::new(u1, v0)),
            (self.origin - r + u, DVec2::new(u0, v0)),
        ]
    }

    /// The box around everything the decal can reach.
    pub fn bounds(&self) -> Aabb {
        let reach = (self.right * self.half.x).abs() + (self.up * self.half.y).abs() + (self.normal * self.depth).abs();
        Aabb::new(self.origin - reach, self.origin + reach)
    }

    /// Appends the decal's pieces on `receivers`.
    pub fn project<'a>(&self, receivers: impl IntoIterator<Item = &'a Receiver>, out: &mut Vec<Piece>) {
        let bounds = self.bounds();
        let side = |normal: DVec3, reach: f64| Plane { normal, dist: normal.dot(self.origin) + reach };
        let planes = [
            side(self.normal, self.depth),
            side(-self.normal, self.depth),
            side(self.right, self.half.x),
            side(-self.right, self.half.x),
            side(self.up, self.half.y),
            side(-self.up, self.half.y),
        ];
        let [u0, v0, u1, v1] = self.uv;
        for receiver in receivers.into_iter().filter(|r| r.bounds.intersects(&bounds)) {
            for (face, polygon) in &receiver.polygons {
                let winding = Winding(polygon.clone());
                let normal = winding.area_vector().normalize_or_zero();
                if normal.dot(self.normal) < MIN_FACING {
                    continue;
                }
                let Some(cut) = planes.iter().try_fold(winding, |w, p| w.clip_back(p)) else { continue };
                let uv = |p: DVec3| {
                    let d = p - self.origin;
                    let (s, t) = (d.dot(self.right) / (self.half.x * 2.0) + 0.5, 0.5 - d.dot(self.up) / (self.half.y * 2.0));
                    DVec2::new(u0 + (u1 - u0) * s, v0 + (v1 - v0) * t)
                };
                out.push(Piece { brush: receiver.brush, face: *face, normal, points: cut.0.into_iter().map(|p| (p, uv(p))).collect() });
            }
        }
    }
}

impl Receiver {
    /// The faces of `brush` a decal can lie on; a brush entity's faces without a material are not drawn, so they take none.
    pub fn of(id: NodeId, brush: &Brush, solid: &Solid, in_entity: bool) -> Option<Self> {
        let takes = |face: &crate::Face| brush.draws(face) && !(in_entity && face.material.is_empty());
        let mut polygons = Vec::new();
        if brush.has_displacement() {
            for (index, grid) in brush.displaced(solid) {
                let Some(face) = brush.faces.get(index).filter(|f| takes(f)) else { continue };
                let triangles = face.disp.as_ref().map(|d| d.triangles()).unwrap_or_default();
                polygons.extend(triangles.into_iter().filter_map(|t| Some((index, vec![*grid.get(t[0])?, *grid.get(t[1])?, *grid.get(t[2])?]))));
            }
        } else {
            let faces = brush.faces.iter().zip(&solid.faces).enumerate();
            polygons.extend(faces.filter(|(_, (f, _))| takes(f)).filter_map(|(i, (_, w))| Some((i, w.as_ref()?.0.clone()))));
        }
        let bounds = Aabb::from_points(polygons.iter().flat_map(|(_, p)| p.iter().copied()))?;
        Some(Self { brush: id, bounds, polygons })
    }
}

/// Where the top of a picture on a surface facing `normal` points when nothing else says: up a wall, along +Y on a floor or ceiling.
pub fn upright(normal: DVec3) -> DVec3 {
    if normal.z.abs() > 0.7 { DVec3::Y } else { DVec3::Z }
}

/// Whether `brush` may lie within `bounds`: false only when one of its planes has the whole box in front of it.
pub fn may_reach(brush: &Brush, bounds: &Aabb) -> bool {
    // ponytail: displaced surfaces rise out of their brush, so those always count; bound them by their heights if big terrains get slow.
    let (center, half) = (bounds.center(), bounds.size() / 2.0);
    brush.has_displacement() || !brush.faces.iter().filter_map(|f| f.plane()).any(|p| p.distance(center) > half.dot(p.normal.abs()))
}

/// The material `node` draws as a decal.
pub fn material(node: &crate::Node) -> Option<&str> {
    node.kind.entity().filter(|e| e.classname == CLASS && node.children.is_empty())?.get("material").map(str::trim).filter(|m| !m.is_empty())
}

/// Whether `id` is a point entity of the decal class.
pub fn is_decal(map: &Map, id: NodeId) -> bool {
    map.get(id).is_some_and(|n| n.children.is_empty() && matches!(&n.kind, NodeKind::Entity(e) if e.classname == CLASS))
}

/// The receiver of brush `id`; none for a boolean group's own brushes, which only their result draws.
pub fn receiver(map: &Map, id: NodeId) -> Option<Receiver> {
    let node = map.get(id)?;
    let brush = node.kind.brush()?;
    if crate::boolean::source_op(map, id).is_some() {
        return None;
    }
    let in_entity = node.parent.and_then(|p| map.get(p)).is_some_and(|p| matches!(p.kind, NodeKind::Entity(_)));
    Receiver::of(id, brush, &brush.solid().ok()?, in_entity)
}

/// The pieces of every decal in `map` on the brushes in `only` (all with `None`), by decal node.
pub fn pieces(map: &Map, only: Option<&BTreeSet<NodeId>>) -> BTreeMap<NodeId, Vec<Piece>> {
    let decals: Vec<(NodeId, Decal)> =
        map.nodes().filter(|(id, _)| is_decal(map, *id)).filter_map(|(id, n)| Some((id, Decal::of(n.kind.entity()?)?))).collect();
    if decals.is_empty() {
        return BTreeMap::new();
    }
    let receivers: Vec<Receiver> = map.nodes().filter(|(id, _)| only.is_none_or(|o| o.contains(id))).filter_map(|(id, _)| receiver(map, id)).collect();
    decals
        .into_iter()
        .map(|(id, decal)| {
            let mut out = Vec::new();
            decal.project(&receivers, &mut out);
            (id, out)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ROOT, TexDefaults};

    fn decal(origin: &str, angles: &str) -> Entity {
        let mut e = Entity::new(CLASS);
        for (k, v) in [("origin", origin), ("angles", angles), ("material", "signs/arrow"), ("width", "32"), ("height", "16")] {
            e.set(k, v);
        }
        e
    }

    fn floor() -> Brush {
        Brush::cuboid(Aabb::new(DVec3::new(0.0, 0.0, -16.0), DVec3::new(64.0, 64.0, 0.0)), &TexDefaults { material: "floor".into(), ..TexDefaults::default() })
    }

    fn map_with(brush: Brush, e: Entity) -> (Map, NodeId) {
        let mut map = Map::new();
        let mut edit = map.edit();
        edit.insert(ROOT, NodeKind::Brush(brush)).unwrap();
        let id = edit.insert(ROOT, NodeKind::Entity(e)).unwrap();
        let changes = edit.finish();
        map.apply(changes);
        (map, id)
    }

    #[test]
    fn a_decal_reads_its_keys_and_only_its_class() {
        assert_eq!(Decal::of(&Entity::new("info_player_start")), None);
        let d = Decal::of(&decal("8 8 0", "-90 270 0")).unwrap();
        assert!(d.normal.abs_diff_eq(DVec3::Z, 1e-9) && d.right.abs_diff_eq(DVec3::X, 1e-9) && d.up.abs_diff_eq(DVec3::Y, 1e-9), "{d:?}");
        assert_eq!((d.half, d.depth, d.uv), (DVec2::new(16.0, 8.0), DEFAULT_DEPTH, [0.0, 0.0, 1.0, 1.0]));
        let mut odd = decal("0 0 0", "nan 0 0");
        odd.set("width", "-4");
        odd.set("depth", "1e99");
        let d = Decal::of(&odd).unwrap();
        assert_eq!((d.half.x, d.depth, d.normal), (DEFAULT_SIZE / 2.0, MAX_SIZE, DVec3::X));
    }

    #[test]
    fn angles_face_a_decal_along_a_normal_with_its_top_up() {
        for (normal, up) in [(DVec3::X, DVec3::Z), (DVec3::Z, DVec3::Y), (-DVec3::Z, DVec3::Y), (DVec3::new(0.0, -0.6, 0.8), DVec3::Z), (DVec3::Z, DVec3::Z)] {
            let a = Decal::angles(normal, up);
            let d = Decal::of(&decal("0 0 0", &format!("{} {} {}", a.x, a.y, a.z))).unwrap();
            assert!(d.normal.abs_diff_eq(normal, 1e-6), "{normal} gave {a}");
            assert!(d.up.dot(up) > -1e-6 && d.right.cross(d.up).abs_diff_eq(d.normal, 1e-6), "{normal} {up} gave {d:?}");
        }
    }

    #[test]
    fn a_decal_is_cut_to_the_faces_it_lies_on() {
        // Hanging 8 units over the floor's edge at x = 0, so half of its 32 units of width is cut away.
        let (map, id) = map_with(floor(), decal("8 32 0", "-90 270 0"));
        let pieces = pieces(&map, None).remove(&id).unwrap();
        let [piece] = pieces.as_slice() else { panic!("{pieces:?}") };
        assert!(piece.normal.abs_diff_eq(DVec3::Z, 1e-9));
        let (lo, hi) = piece.points.iter().fold((DVec3::MAX, DVec3::MIN), |(lo, hi), (p, _)| (lo.min(*p), hi.max(*p)));
        assert!(lo.abs_diff_eq(DVec3::new(0.0, 24.0, 0.0), 1e-9) && hi.abs_diff_eq(DVec3::new(24.0, 40.0, 0.0), 1e-9), "{lo} {hi}");
        let (u_lo, u_hi) = piece.points.iter().fold((f64::MAX, f64::MIN), |(lo, hi), (_, uv)| (lo.min(uv.x), hi.max(uv.x)));
        assert!((u_lo - 0.25).abs() < 1e-9 && (u_hi - 1.0).abs() < 1e-9, "{u_lo} {u_hi}");
        let top_left = piece.points.iter().find(|(p, _)| p.abs_diff_eq(DVec3::new(0.0, 40.0, 0.0), 1e-9)).unwrap();
        assert!(top_left.1.abs_diff_eq(DVec2::new(0.25, 0.0), 1e-9), "v grows down the picture");
        assert!(Winding(piece.points.iter().map(|p| p.0).collect()).area_vector().z > 0.0, "counter-clockwise from the front");
    }

    #[test]
    fn a_decal_skips_what_it_cannot_reach_or_does_not_face() {
        let on = |origin: &str, angles: &str, brush: Brush| {
            let (map, id) = map_with(brush, decal(origin, angles));
            pieces(&map, None).remove(&id).unwrap().len()
        };
        assert_eq!(on("32 32 0", "-90 270 0", floor()), 1);
        assert_eq!(on("32 32 9", "-90 270 0", floor()), 0, "beyond its depth");
        assert_eq!(on("32 32 0", "90 0 0", floor()), 0, "facing down, away from the top face");
        let mut hidden = floor();
        hidden.faces.iter_mut().for_each(|f| f.material = "tools/nodraw".into());
        assert_eq!(on("32 32 0", "-90 270 0", hidden), 0, "tool faces are not drawn");
        let (map, _) = map_with(floor(), Entity::new("light"));
        assert!(pieces(&map, None).is_empty());
    }

    #[test]
    fn a_decal_follows_a_displaced_face() {
        let mut brush = floor();
        let top = brush.faces.iter().position(|f| f.plane().is_some_and(|p| p.normal.z > 0.9)).unwrap();
        let mut disp = crate::Displacement::new(2, DVec3::new(0.0, 0.0, 0.0));
        disp.heights = vec![4.0; 25];
        brush.faces[top].disp = Some(disp);
        let (map, id) = map_with(brush, decal("32 32 0", "-90 270 0"));
        let pieces = pieces(&map, None).remove(&id).unwrap();
        assert!(pieces.len() > 1, "one piece per grid triangle it crosses");
        assert!(pieces.iter().all(|p| p.face == top && p.points.iter().all(|(q, _)| (q.z - 4.0).abs() < 1e-6)));
        let area: f64 = pieces.iter().map(|p| Winding(p.points.iter().map(|q| q.0).collect()).area()).sum();
        assert!((area - 32.0 * 16.0).abs() < 1e-6, "{area}");
    }
}
