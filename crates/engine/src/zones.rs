//! Zones made over brushes, whose corners match the top they stand on and move with a height and a side growth.

use std::collections::BTreeSet;

use mapcraft_geom::{DVec3, EPSILON};
use mapcraft_map::{Brush, Entity, NodeId, NodeKind, TexDefaults};

use crate::{EngineError, Session, is_trigger};

/// The least a zone rises above what it stands on: 2 m.
pub const MIN_ZONE_HEIGHT: f64 = 2.0 * 39.37;
/// A new zone's height: the least, on the 16 unit grid.
pub const ZONE_HEIGHT: f64 = 80.0;
/// How the entity keys start that [`ZoneShape`] stands for.
pub const ZONE_KEYS: &str = "_zone_";
/// The entity key for how far a zone's sides stand out from the brush it was made over.
const GROW_KEY: &str = "_zone_grow";
/// The entity key for how far the brushes a zone was made over peak above the corners of the zone's underside.
const RISE_KEY: &str = "_zone_rise";
/// A face whose normal's Z is at most this, about 84 degrees steep, is a wall and not part of a brush's top.
const WALL: f64 = 0.1;
/// A face whose normal's Z is under this is upright.
const UPRIGHT: f64 = 1e-3;

fn number(entity: &Entity, key: &str) -> f64 {
    entity.get(key).and_then(|v| v.trim().parse().ok()).filter(|v: &f64| v.is_finite()).unwrap_or(0.0)
}

/// Sets `key`, or drops it at 0.
fn set_number(entity: &mut Entity, key: &str, value: f64) {
    entity.remove(key);
    if value != 0.0 {
        entity.set(key, value.to_string());
    }
}

/// What the inspector changes about a zone's shape.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ZoneShape {
    /// From the highest point the zone was made over to its level top.
    pub height: f64,
    pub grow: f64,
}

/// The space over `brush`: its top's corners, and the same corners level at `height` above its highest point.
fn over(brush: &Brush, height: f64, tex: &TexDefaults) -> Result<Brush, EngineError> {
    let (planes, solid) = (brush.planes()?, brush.solid()?);
    let level = brush.bounds()?.max.z + height;
    let corners = planes.iter().zip(&solid.faces).filter(|(p, _)| p.normal.z > WALL).filter_map(|(_, w)| w.as_ref()).flat_map(|w| w.0.iter());
    let points: Vec<DVec3> = corners.flat_map(|p| [*p, DVec3 { z: level, ..*p }]).collect();
    if points.is_empty() {
        return Err(EngineError::Refused("the brush has no top for a zone to stand on"));
    }
    Ok(Brush::from_vertices(&points, &[], tex)?)
}

/// The height of a brush's level top and of the highest corner of its underside; `None` without a level top.
fn span(brush: &Brush) -> Option<(f64, f64)> {
    let (planes, solid) = (brush.planes().ok()?, brush.solid().ok()?);
    let (mut top, mut floor) = (None, f64::NEG_INFINITY);
    for (p, w) in planes.iter().zip(&solid.faces) {
        let Some(w) = w else { continue };
        if p.normal.z > 1.0 - 1e-6 {
            top = w.0.first().map(|c| c.z);
        } else if p.normal.z < -UPRIGHT {
            floor = w.0.iter().fold(floor, |z, c| z.max(c.z));
        }
    }
    Some((top?, floor)).filter(|(_, floor)| floor.is_finite())
}

/// `brush` with its upright sides moved out by `out`, then its level top set `height` above its underside.
fn reshaped(brush: &Brush, height: f64, out: f64) -> Result<Brush, EngineError> {
    let refused = EngineError::Refused("the zone is too small for that shape");
    let sides = brush.solid()?.faces.iter().flatten().count();
    let mut b = brush.clone();
    let raise = |b: &mut Brush, by: f64| {
        for f in b.faces.iter_mut().filter(|f| f.plane().is_some_and(|p| p.normal.z > 1.0 - 1e-6)) {
            f.points = f.points.map(|p| p + DVec3::Z * by);
        }
    };
    for f in &mut b.faces {
        if let Some(p) = f.plane().filter(|p| p.normal.z.abs() < UPRIGHT) {
            f.points = f.points.map(|q| q + p.normal * out);
        }
    }
    // A sloped underside climbs as the sides move out, so the top gets out of its way before it is measured.
    raise(&mut b, out.abs() / WALL);
    let Some((top, floor)) = span(&b) else { return Err(refused) };
    raise(&mut b, floor + height - top);
    let b = Brush::pruned(b.faces)?.like(brush);
    if b.faces.len() == sides { Ok(b) } else { Err(refused) }
}

impl Session {
    /// What new brushes of `classname` wear: nothing when it is a trigger.
    pub(crate) fn zone_tex(&self, classname: &str) -> TexDefaults {
        let material = if is_trigger(&self.triggers, classname) { "" } else { "tools/trigger" };
        TexDefaults { material: material.into(), scale: self.tex.scale }
    }

    /// Whether `id` is a brush of a trigger entity.
    pub fn is_zone_brush(&self, id: NodeId) -> bool {
        self.map.get(id).filter(|n| n.kind.brush().is_some()).is_some_and(|n| {
            let owner = n.parent.and_then(|p| self.map.get(p)?.kind.entity());
            owner.is_some_and(|e| is_trigger(&self.triggers, &e.classname))
        })
    }

    /// Whether `id` is a brush a zone can stand on.
    pub fn takes_zone(&self, id: NodeId) -> bool {
        self.map.get(id).is_some_and(|n| n.kind.brush().is_some()) && !self.is_zone_brush(id)
    }

    /// One `classname` entity with `properties` and a zone over each of `brushes`, shaped like its top and `height` tall, 2 m at least.
    pub fn generate_zone(&mut self, brushes: &[NodeId], classname: &str, properties: Vec<(String, String)>, height: f64) -> Result<NodeId, EngineError> {
        let tex = self.zone_tex(classname);
        let height = height.max(MIN_ZONE_HEIGHT);
        let mut zones = brushes.iter().filter_map(|id| self.map.get(*id)?.kind.brush()).map(|b| over(b, height, &tex)).collect::<Result<Vec<_>, _>>()?;
        if zones.is_empty() {
            return Err(EngineError::NothingSelected);
        }
        let mut entity = Entity::new(classname);
        entity.properties = properties;
        // One rise for all of them keeps their heights one number.
        let peaks = brushes.iter().filter_map(|id| self.map.get(*id)?.kind.brush()?.bounds().ok()).map(|b| b.max.z);
        let rise = peaks.zip(&zones).filter_map(|(peak, z)| Some(peak - span(z)?.1)).filter(|r| *r > EPSILON).fold(0.0, f64::max);
        if rise > 0.0 {
            zones = zones.iter().map(|z| reshaped(z, height + rise, 0.0)).collect::<Result<_, _>>()?;
        }
        set_number(&mut entity, RISE_KEY, rise);
        let mut e = self.map.edit();
        let id = e.insert(self.active_parent, NodeKind::Entity(entity))?;
        for zone in zones {
            e.insert(id, NodeKind::Brush(zone))?;
        }
        let c = e.finish();
        self.apply(&format!("Generate {classname}"), c);
        self.selection = BTreeSet::from([id]);
        Ok(id)
    }

    /// The shape of the trigger entity `id`, its height taken from its first brush; `None` for anything else or a brush with no level top.
    pub fn zone_shape(&self, id: NodeId) -> Option<ZoneShape> {
        let node = self.map.get(id)?;
        let entity = node.kind.entity().filter(|e| is_trigger(&self.triggers, &e.classname))?;
        let spans = node.children.iter().map(|c| span(self.map.get(*c)?.kind.brush()?)).collect::<Option<Vec<_>>>()?;
        let (top, floor) = spans.first()?;
        Some(ZoneShape { height: top - floor - number(entity, RISE_KEY), grow: number(entity, GROW_KEY) })
    }

    /// Sets the height or side growth of the zones `ids`; `None` keeps each one's own.
    pub fn set_zone_shape(&mut self, ids: &[NodeId], height: Option<f64>, grow: Option<f64>, coalesce: Option<&str>) -> Result<(), EngineError> {
        if height.into_iter().chain(grow).any(|v| !v.is_finite()) {
            return Err(EngineError::Argument("a zone's height and growth are numbers".into()));
        }
        let mut e = self.map.edit();
        for id in ids {
            let (Some(old), Some(node)) = (self.zone_shape(*id), self.map.get(*id)) else { continue };
            let out = grow.map_or(0.0, |g| g - old.grow);
            let rise = node.kind.entity().map_or(0.0, |e| number(e, RISE_KEY));
            for child in &node.children {
                let Some(b) = self.map.get(*child).and_then(|n| n.kind.brush()) else { continue };
                let Some((top, floor)) = span(b) else { continue };
                let height = height.map_or(top - floor, |h| h.max(MIN_ZONE_HEIGHT) + rise);
                e.set_kind(*child, NodeKind::Brush(reshaped(b, height, out)?))?;
            }
            if let (Some(grow), NodeKind::Entity(mut entity)) = (grow, node.kind.clone()) {
                set_number(&mut entity, GROW_KEY, grow);
                e.set_kind(*id, NodeKind::Entity(entity))?;
            }
        }
        let c = e.finish();
        self.apply_coalesced("Shape zone", c, coalesce);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use mapcraft_geom::Aabb;
    use mapcraft_map::{Map, ROOT};

    use super::*;

    fn session(brushes: Vec<Brush>) -> (Session, Vec<NodeId>) {
        let mut map = Map::default();
        let mut e = map.edit();
        let ids = brushes.into_iter().map(|b| e.insert(ROOT, NodeKind::Brush(b)).unwrap()).collect();
        let c = e.finish();
        map.apply(c);
        let mut s = Session::new(map);
        s.triggers = vec!["zone_*".into(), "bhop_zone".into()];
        (s, ids)
    }

    fn cube(min: [f64; 3], max: [f64; 3]) -> Aabb {
        Aabb::new(DVec3::from(min), DVec3::from(max))
    }

    fn zone(s: &Session, id: NodeId, i: usize) -> &Brush {
        s.map.get(s.map.get(id).unwrap().children[i]).unwrap().kind.brush().unwrap()
    }

    fn has(b: &Brush, p: DVec3) -> bool {
        b.vertices().unwrap().iter().any(|q| q.distance(p) < 1e-6)
    }

    #[test]
    fn a_zone_takes_the_corners_of_the_top_it_stands_on() {
        let pad = Brush::cylinder(cube([0.0, 0.0, -32.0], [256.0, 256.0, 0.0]), 6, &TexDefaults::default()).unwrap();
        let (mut s, ids) = session(vec![pad.clone()]);
        let id = s.generate_zone(&ids, "zone_start", vec![("course_id".into(), "0".into())], 10.0).unwrap();
        let z = zone(&s, id, 0);
        assert_eq!((z.faces.len(), z.vertices().unwrap().len()), (8, 12), "a hexagon, not its box");
        for p in pad.vertices().unwrap().into_iter().filter(|p| p.z == 0.0) {
            assert!(has(z, p) && has(z, DVec3 { z: MIN_ZONE_HEIGHT, ..p }), "{p}: 2 m at least, straight up");
        }
        assert!(z.faces.iter().all(|f| f.material.is_empty()), "zones are untextured");
        let entity = s.map.get(id).unwrap().kind.entity().unwrap();
        assert_eq!((entity.classname.as_str(), entity.get("course_id")), ("zone_start", Some("0")));
        assert_eq!(s.selection, BTreeSet::from([id]));
        assert!(!s.takes_zone(s.map.get(id).unwrap().children[0]) && s.takes_zone(ids[0]) && !s.takes_zone(id));
        assert!(s.undo() && s.map.get(id).is_none(), "one undo step");
    }

    #[test]
    fn a_zone_on_a_slope_follows_it_and_clears_its_peak() {
        let ramp = Brush::wedge(cube([0.0, 0.0, 0.0], [128.0, 64.0, 64.0]), &TexDefaults::default()).unwrap();
        let (mut s, ids) = session(vec![ramp]);
        let id = s.generate_zone(&ids, "zone_booster", Vec::new(), ZONE_HEIGHT).unwrap();
        let z = zone(&s, id, 0);
        assert!(has(z, DVec3::new(0.0, 0.0, 64.0)) && has(z, DVec3::new(128.0, 0.0, 0.0)), "the underside lies on the slope");
        assert_eq!(z.bounds().unwrap().max.z, 64.0 + ZONE_HEIGHT);
        s.set_zone_shape(&[id], None, Some(256.0), None).unwrap();
        let z = zone(&s, id, 0);
        assert!(has(z, DVec3::new(-256.0, -256.0, 192.0)), "the slope carries on under sides moved far out");
        assert!((s.zone_shape(id).unwrap().height - ZONE_HEIGHT).abs() < 1e-6, "and the height above it stays");
    }

    #[test]
    fn height_counts_from_the_peak_of_a_folded_top() {
        let tex = TexDefaults::default();
        let spike = Brush::spike(cube([0.0; 3], [128.0, 128.0, 64.0]), 6, &tex).unwrap();
        let (mut s, ids) = session(vec![spike, Brush::cuboid(cube([256.0, 0.0, 0.0], [320.0, 64.0, 16.0]), &tex)]);
        let id = s.generate_zone(&ids[..1], "zone_start", Vec::new(), ZONE_HEIGHT).unwrap();
        let near = |a: f64, b: f64| (a - b).abs() < 1e-6;
        assert!(near(zone(&s, id, 0).bounds().unwrap().max.z, 64.0 + ZONE_HEIGHT) && near(s.zone_shape(id).unwrap().height, ZONE_HEIGHT));
        s.set_zone_shape(&[id], Some(0.0), Some(8.0), None).unwrap();
        let top = zone(&s, id, 0).bounds().unwrap().max.z;
        assert!(near(top, 64.0 + MIN_ZONE_HEIGHT), "2 m over the peak, not over the corners below it");

        let both = s.generate_zone(&ids, "zone_start", Vec::new(), ZONE_HEIGHT).unwrap();
        assert!(zone(&s, both, 1).bounds().unwrap().max.z >= 16.0 + ZONE_HEIGHT);
        assert!(near(s.zone_shape(both).unwrap().height, ZONE_HEIGHT));
    }

    #[test]
    fn height_and_growth_move_a_zones_corners_and_back() {
        let tex = TexDefaults::default();
        let (mut s, ids) =
            session(vec![Brush::cuboid(cube([0.0; 3], [64.0, 64.0, 16.0]), &tex), Brush::cuboid(cube([128.0, 0.0, 0.0], [192.0, 64.0, 48.0]), &tex)]);
        let id = s.generate_zone(&ids, "bhop_zone", Vec::new(), ZONE_HEIGHT).unwrap();
        let bounds = |s: &Session| [0, 1].map(|i| zone(s, id, i).bounds().unwrap());
        let made = bounds(&s);
        assert_eq!(made, [cube([0.0, 0.0, 16.0], [64.0, 64.0, 96.0]), cube([128.0, 0.0, 48.0], [192.0, 64.0, 128.0])], "one over each brush");

        s.set_zone_shape(&[id], Some(100.0), Some(8.0), None).unwrap();
        assert_eq!(bounds(&s), [cube([-8.0, -8.0, 16.0], [72.0, 72.0, 116.0]), cube([120.0, -8.0, 48.0], [200.0, 72.0, 148.0])]);
        assert_eq!(s.zone_shape(id), Some(ZoneShape { height: 100.0, grow: 8.0 }));
        s.set_zone_shape(&[id], Some(1.0), None, None).unwrap();
        assert_eq!(s.zone_shape(id), Some(ZoneShape { height: MIN_ZONE_HEIGHT, grow: 8.0 }), "never under 2 m");

        assert!(s.set_zone_shape(&[id], None, Some(-32.0), None).is_err(), "nothing is left of a zone pulled in that far");
        assert!(s.set_zone_shape(&[id], Some(f64::NAN), None, None).is_err());
        s.set_zone_shape(&[id], Some(ZONE_HEIGHT), Some(0.0), None).unwrap();
        assert_eq!(bounds(&s), made);
        assert_eq!(s.map.get(id).unwrap().kind.entity().unwrap().get(GROW_KEY), None, "a zone at its brush's size keeps no key");
        assert_eq!(s.zone_shape(ids[0]), None, "a plain brush is no zone");
    }
}
