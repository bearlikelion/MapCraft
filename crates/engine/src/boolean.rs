//! Boolean groups made from the selection, brushes and groups released from them, and their result applied as plain brushes.

use std::collections::{BTreeMap, BTreeSet};

use mapcraft_geom::Aabb;
use mapcraft_map::boolean::{brushes_of, group_of, is_boolean_group, part_op, source_op};
use mapcraft_map::mirror::{Mirrored, expand, expand_live, insert};
use mapcraft_map::{Brush, Edit, Group, Map, NodeId, NodeKind, Operation};

use crate::{EngineError, Session};

pub(crate) fn set_op(e: &mut Edit, id: NodeId, op: Operation) -> Result<(), EngineError> {
    let kind = match e.node(id).map(|n| n.kind.clone()) {
        Some(NodeKind::Brush(b)) if b.operation != op => NodeKind::Brush(Brush { operation: op, ..b }),
        Some(NodeKind::Group(g)) if g.operation != op => NodeKind::Group(Group { operation: op, ..g }),
        _ => return Ok(()),
    };
    Ok(e.set_kind(id, kind)?)
}

/// Marks `id` as `op` and everything in it as Add, so it all does what `id` does; boolean groups in it keep their own cutters.
fn mark(e: &mut Edit, id: NodeId, op: Operation) -> Result<(), EngineError> {
    set_op(e, id, op)?;
    let mut open = vec![id];
    while let Some(id) = open.pop() {
        let Some(n) = e.node(id) else { continue };
        if matches!(&n.kind, NodeKind::Group(g) if !g.boolean) {
            for c in n.children.clone() {
                set_op(e, c, Operation::Add)?;
                open.push(c);
            }
        }
    }
    Ok(())
}

fn in_entity(map: &Map, id: NodeId) -> bool {
    map.get(id).and_then(|n| n.parent).and_then(|p| map.get(p)).is_some_and(|p| matches!(p.kind, NodeKind::Entity(_)))
}

fn as_group(map: &Map, id: NodeId) -> Option<&Group> {
    match &map.get(id)?.kind {
        NodeKind::Group(g) => Some(g),
        _ => None,
    }
}

/// A group carrying the boolean flag itself, not a linked copy of one.
pub(crate) fn is_flagged(map: &Map, id: NodeId) -> bool {
    as_group(map, id).is_some_and(|g| g.boolean)
}

/// `id` of an expanded map with everything in it, its groups no longer built from anything.
fn baked(map: &Map, id: NodeId, depth: usize) -> Option<Mirrored> {
    let n = map.get(id).filter(|_| depth <= 256)?;
    let kind = match &n.kind {
        NodeKind::Group(g) => NodeKind::Group(Group { name: g.name.clone(), ..Group::default() }),
        k => k.clone(),
    };
    Some(Mirrored { source: id, kind, children: n.children.iter().filter_map(|c| baked(map, *c, depth + 1)).collect() })
}

/// The brushes of `full`, which is the map expanded, that `loose` touch and that do not subtract.
fn touched(full: &Map, owner: &BTreeMap<NodeId, NodeId>, editable: &BTreeSet<NodeId>, loose: &[NodeId]) -> Vec<NodeId> {
    let mine: BTreeSet<NodeId> = loose.iter().flat_map(|id| full.subtree(*id)).collect();
    let solids: Vec<(Brush, Aabb)> = loose.iter().flat_map(|id| brushes_of(full, *id)).filter_map(|b| b.bounds().ok().map(|bounds| (b, bounds))).collect();
    let touches = |b: &Brush| b.bounds().is_ok_and(|at| solids.iter().any(|(s, bounds)| bounds.intersects(&at) && s.intersect(b).is_some()));
    full.nodes()
        .filter(|(id, n)| {
            n.kind.brush().is_some()
                && editable.contains(owner.get(id).unwrap_or(id))
                && !mine.contains(id)
                && !in_entity(full, *id)
                && source_op(full, *id) != Some(Operation::Subtract)
        })
        .filter(|(_, n)| n.kind.brush().is_some_and(touches))
        .map(|(id, _)| id)
        .collect()
}

impl Session {
    /// The selected brushes and groups, or a selected layer's own ones; what entities hold takes no part.
    fn boolean_units(&self) -> Vec<NodeId> {
        let map = &self.map;
        let mut open: Vec<NodeId> = self.selection.iter().copied().filter(|id| !map.ancestors(*id).iter().any(|a| self.selection.contains(a))).collect();
        let mut out = Vec::new();
        while let Some(id) = open.pop() {
            let Some(n) = map.get(id) else { continue };
            match &n.kind {
                NodeKind::World(_) | NodeKind::Layer(_) => open.extend(&n.children),
                NodeKind::Group(_) => out.push(id),
                NodeKind::Brush(_) if !in_entity(map, id) => out.push(id),
                _ => {}
            }
        }
        out.sort_unstable();
        out
    }

    /// Marks the selected brushes and groups `op`; those outside a boolean group join the selected one, else one holding a brush they touch, else a new one, around the brushes they touch too when subtracting.
    pub fn make_boolean(&mut self, op: Operation) -> Result<NodeId, EngineError> {
        let map = &self.map;
        let (full, owner) = expand_live(map);
        let (chosen, picked): (Vec<NodeId>, Vec<NodeId>) = self.boolean_units().into_iter().partition(|id| is_flagged(map, *id));
        // Boolean groups selected on their own are what to mark, not where to put things.
        let (chosen, picked) = if picked.is_empty() { (picked, chosen) } else { (chosen, picked) };
        let (inside, mut loose): (Vec<NodeId>, Vec<NodeId>) = picked.into_iter().partition(|id| group_of(map, *id).is_some());
        loose.retain(|id| !brushes_of(&full, *id).is_empty());
        let label = if op.is_add() { "Add" } else { "Subtract" };
        let mut e = map.edit();
        for id in &inside {
            let around = map.get(*id).and_then(|n| n.parent).filter(|p| !is_boolean_group(map, *p));
            if op.is_add() && around.and_then(|p| part_op(map, p)) == Some(Operation::Subtract) {
                return Err(EngineError::Refused("the group around it subtracts; switch that group to Add"));
            }
            mark(&mut e, *id, op)?;
        }
        let group = match (loose.is_empty(), inside.first(), chosen.as_slice()) {
            (true, Some(id), _) => group_of(map, *id).ok_or(EngineError::NothingSelected)?,
            (true, None, _) => return Err(EngineError::Refused("select brushes that are not part of an entity")),
            (false, _, [g]) => *g,
            (false, _, [_, _, ..]) => return Err(EngineError::Refused("select one boolean group to put them in")),
            (false, _, []) => {
                let touched = touched(&full, &owner, &map.editable_nodes(), &loose);
                match touched.iter().find_map(|id| group_of(&full, *id).filter(|g| is_flagged(map, *g))) {
                    Some(g) => g,
                    None => {
                        let mut adds: Vec<NodeId> = Vec::new();
                        for id in touched.into_iter().filter(|id| !op.is_add() && map.get(*id).is_some()) {
                            let built = |a: &NodeId| as_group(map, *a).is_some_and(|g| g.generator.is_some() || g.curve.is_some());
                            // A group that rebuilds its brushes joins whole, or its next rebuild would bring back the one taken out.
                            let unit = map.ancestors(id).into_iter().rfind(built).unwrap_or(id);
                            if !adds.contains(&unit) {
                                adds.push(unit);
                            }
                        }
                        if !op.is_add() && adds.is_empty() {
                            return Err(EngineError::Refused("the brushes cut nothing; move them into what they should cut first"));
                        }
                        let first = adds.first().or(loose.first()).copied().ok_or(EngineError::NothingSelected)?;
                        let parent = map.get(first).and_then(|n| n.parent).ok_or(EngineError::NothingSelected)?;
                        let index = map.get(parent).and_then(|p| p.children.iter().position(|c| *c == first)).unwrap_or(0);
                        let g = e.insert_at(parent, index, NodeKind::Group(Group { name: "Boolean".into(), boolean: true, ..Group::default() }))?;
                        for id in adds {
                            e.reparent(id, g, None)?;
                            mark(&mut e, id, Operation::Add)?;
                        }
                        g
                    }
                }
            }
        };
        for id in &loose {
            e.reparent(*id, group, None)?;
            mark(&mut e, *id, op)?;
        }
        let c = e.finish();
        self.apply(label, c);
        Ok(group)
    }

    /// Moves the selected brushes and groups out of their boolean groups, just after them, where everything adds.
    pub fn release_from_boolean(&mut self) -> Result<(), EngineError> {
        let map = &self.map;
        let member = |id: &NodeId| self.selection.contains(id) && group_of(map, *id).is_some();
        let ids: Vec<NodeId> = self.selection.iter().copied().filter(|id| member(id) && !map.ancestors(*id).iter().any(member)).collect();
        if ids.is_empty() {
            return Err(EngineError::Refused("select brushes or groups inside a boolean group"));
        }
        let mut e = map.edit();
        for id in ids {
            let Some(group) = group_of(map, id) else { continue };
            let Some(parent) = e.node(group).and_then(|n| n.parent) else { continue };
            let index = e.node(parent).and_then(|p| p.children.iter().position(|c| *c == group)).map(|i| i + 1);
            e.reparent(id, parent, index)?;
            mark(&mut e, id, Operation::Add)?;
        }
        let c = e.finish();
        self.apply("Release from boolean", c);
        Ok(())
    }

    /// Replaces the brushes of the selected boolean groups, or of those holding what is selected, with their result, leaving plain groups at every depth.
    pub fn apply_boolean(&mut self) -> Result<(), EngineError> {
        let map = &self.map;
        let mut groups: BTreeSet<NodeId> =
            self.selection.iter().filter_map(|id| if is_flagged(map, *id) { Some(*id) } else { group_of(map, *id) }).filter(|g| is_flagged(map, *g)).collect();
        let all = groups.clone();
        groups.retain(|g| !map.ancestors(*g).iter().any(|a| all.contains(a)));
        if groups.is_empty() {
            return Err(EngineError::Refused("select a boolean group"));
        }
        let mut alone = map.clone();
        let mut e = alone.edit();
        for g in &groups {
            let inside: BTreeSet<NodeId> = map.subtree(*g).into_iter().collect();
            let copies = |(id, _): (NodeId, _)| mapcraft_map::link::copy_of(map, id).filter(|_| !inside.contains(&id));
            if map.nodes().filter_map(copies).any(|(source, _)| source != *g && inside.contains(&source)) {
                return Err(EngineError::Refused("a group in it has linked copies elsewhere; make those real first"));
            }
            // A boolean group around it would cut it further.
            for a in map.ancestors(*g) {
                if let Some(around) = as_group(map, a).filter(|a| a.boolean) {
                    e.set_kind(a, NodeKind::Group(Group { boolean: false, ..around.clone() }))?;
                }
            }
        }
        let c = e.finish();
        alone.apply(c);
        let (game, _) = expand(&alone);
        let mut e = map.edit();
        for g in &groups {
            for id in map.subtree(*g) {
                if e.node(id).is_none() {
                    continue;
                }
                let Some(n) = game.get(id) else {
                    e.remove(id)?;
                    continue;
                };
                insert(&mut e, &game, id, n.children.iter().filter(|c| map.get(**c).is_none()).filter_map(|c| baked(&game, *c, 0)).collect())?;
                if let Some(was) = as_group(map, id) {
                    let (link, operation) = if id == *g { (was.link.clone(), was.operation) } else { Default::default() };
                    e.set_kind(id, NodeKind::Group(Group { name: was.name.clone(), link, operation, ..Group::default() }))?;
                }
            }
        }
        let c = e.finish();
        self.apply("Apply boolean", c);
        self.selection = groups;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use mapcraft_geom::{Aabb, DVec3};
    use mapcraft_map::ROOT;
    use mapcraft_map::boolean::is_boolean_group;

    use super::*;
    use crate::ops::Shape;

    /// Volume of what games get from `s`: every brush once mirrors, links and booleans are expanded.
    fn game_volume(s: &Session) -> f64 {
        let (game, _) = mapcraft_map::mirror::expand(&s.map);
        game.nodes().filter_map(|(_, n)| n.kind.brush()?.solid().ok()).map(|s| s.volume()).sum()
    }

    fn game_brushes(s: &Session) -> Vec<Brush> {
        let (game, _) = mapcraft_map::mirror::expand(&s.map);
        game.nodes().filter_map(|(_, n)| n.kind.brush().cloned()).collect()
    }

    /// Whether `p` is inside some brush games get.
    fn solid_at(s: &Session, p: DVec3) -> bool {
        game_brushes(s).iter().any(|b| b.planes().is_ok_and(|planes| planes.iter().all(|pl| pl.distance(p) < -1e-6)))
    }

    /// A 256 x 16 x 128 wall and a 16-sided upright cylinder through it, 64 across, centered on `at`.
    fn wall_and_cutter(s: &mut Session, at: DVec3) -> (NodeId, NodeId) {
        s.tex.material = "wall".into();
        let wall = s.create_brush(Aabb::new(DVec3::new(-128.0, -8.0, 0.0), DVec3::new(128.0, 8.0, 128.0))).unwrap();
        s.tex.material = "trim".into();
        let tube = Aabb::new(at - DVec3::new(32.0, 32.0, 96.0), at + DVec3::new(32.0, 32.0, 96.0));
        let cutter = s.create_shape(Shape::Cylinder(16), tube).unwrap()[0];
        // Turned to run through the wall along Y.
        s.rotate_selection(DVec3::X, 90.0).unwrap();
        (wall, cutter)
    }

    #[test]
    fn a_block_minus_a_cylinder_is_a_live_hole_in_convex_pieces() {
        let mut s = Session::default();
        let (wall, cutter) = wall_and_cutter(&mut s, DVec3::new(0.0, 0.0, 64.0));
        let whole = game_volume(&s);
        let tube = s.map.get(cutter).unwrap().kind.brush().unwrap().clone();
        let plug = tube.intersect(s.map.get(wall).unwrap().kind.brush().unwrap()).unwrap().solid().unwrap().volume();

        let g = s.make_boolean(Operation::Subtract).unwrap();
        assert_eq!(s.map.get(g).unwrap().children, vec![wall, cutter], "the wall it touches joins as Add, the cutter as Subtract");
        assert_eq!(s.selection, BTreeSet::from([cutter]), "the cutter stays selected, ready to move");
        let wall_volume = 256.0 * 16.0 * 128.0;
        assert!((game_volume(&s) - (wall_volume - plug)).abs() < 1e-3, "the pieces fill the wall less the hole, with no overlap");
        assert!(whole > wall_volume, "before, the cutter was solid too");
        assert!(!solid_at(&s, DVec3::new(0.0, 0.0, 64.0)) && solid_at(&s, DVec3::new(100.0, 0.0, 64.0)));
        let pieces = game_brushes(&s);
        assert!(pieces.len() > 1 && pieces.iter().all(|b| b.solid().is_ok() && b.operation.is_add()), "convex pieces, none a cutter");
        assert!(pieces.iter().flat_map(|b| &b.faces).any(|f| f.material == "trim"), "the hole is lined with the cutter's material");
        let (live, _, _) = crate::flatten(&s.map, &mut |_| None);
        let shown = live.nodes().filter(|(id, n)| n.kind.brush().is_some() && mapcraft_map::boolean::source_op(&live, *id).is_none()).count();
        assert_eq!(shown, pieces.len(), "the editor shows the pieces as ordinary brushes beside the group's own");

        s.translate_selection(DVec3::new(64.0, 0.0, 0.0), None).unwrap();
        assert!(solid_at(&s, DVec3::new(0.0, 0.0, 64.0)) && !solid_at(&s, DVec3::new(64.0, 0.0, 64.0)), "moving the cutter moves the hole");
        s.undo();
        assert!(!solid_at(&s, DVec3::new(0.0, 0.0, 64.0)) && solid_at(&s, DVec3::new(64.0, 0.0, 30.0)));
        s.undo();
        assert!(solid_at(&s, DVec3::new(0.0, 0.0, 64.0)) && s.map.get(g).is_none(), "undo takes the group away again");
        assert!((game_volume(&s) - whole).abs() < 1e-6);
        s.redo();

        s.selection = BTreeSet::from([g]);
        let before = game_volume(&s);
        s.apply_boolean().unwrap();
        assert!(!is_boolean_group(&s.map, g));
        assert!(s.map.get(wall).is_none() && s.map.get(cutter).is_none(), "the sources are gone");
        assert!((game_volume(&s) - before).abs() < 1e-6, "applying changes nothing games get");
        assert!(s.map.get(g).unwrap().children.iter().all(|c| s.map.get(*c).unwrap().kind.brush().is_some_and(|b| b.operation.is_add())));
        s.undo();
        assert!(is_boolean_group(&s.map, g) && s.map.get(cutter).is_some());
    }

    #[test]
    fn switching_releasing_and_more_cutters() {
        let mut s = Session::default();
        let (wall, _) = wall_and_cutter(&mut s, DVec3::new(-64.0, 0.0, 64.0));
        let g = s.make_boolean(Operation::Subtract).unwrap();
        let second = s.create_brush(Aabb::new(DVec3::new(32.0, -32.0, 32.0), DVec3::new(64.0, 32.0, 64.0))).unwrap();
        assert_eq!(s.make_boolean(Operation::Subtract).unwrap(), g, "a cutter touching the wall joins its group");
        assert_eq!(s.map.get(second).unwrap().parent, Some(g));
        assert!(!solid_at(&s, DVec3::new(48.0, 0.0, 48.0)));

        s.make_boolean(Operation::Add).unwrap();
        assert!(solid_at(&s, DVec3::new(48.0, 0.0, 48.0)) && solid_at(&s, DVec3::new(48.0, 20.0, 48.0)), "switched to Add it adds");
        s.release_from_boolean().unwrap();
        assert_eq!(s.map.get(ROOT).unwrap().children, vec![g, second], "released just after its group");
        assert_eq!(mapcraft_map::boolean::group_of(&s.map, second), None);

        s.selection = BTreeSet::from([wall]);
        s.make_boolean(Operation::Subtract).unwrap();
        assert!(game_brushes(&s).len() == 1, "with nothing to add the group gives nothing; only the released brush is left");
        s.undo();

        s.selection = BTreeSet::from([g, second]);
        s.make_boolean(Operation::Subtract).unwrap();
        assert_eq!(s.map.get(second).unwrap().parent, Some(g), "a selected boolean group takes the brushes");
        let lonely = s.create_brush(Aabb::new(DVec3::splat(1000.0), DVec3::splat(1064.0))).unwrap();
        s.selection = BTreeSet::from([lonely]);
        assert!(s.make_boolean(Operation::Subtract).is_err(), "a cutter touching nothing is refused");
        assert_ne!(s.make_boolean(Operation::Add).unwrap(), g, "Add on a loose brush makes a new group");
    }

    #[test]
    fn the_file_and_exports_hold_only_the_result() {
        let mut s = Session::default();
        wall_and_cutter(&mut s, DVec3::new(0.0, 0.0, 64.0));
        let g = s.make_boolean(Operation::Subtract).unwrap();
        let text = mapcraft_format::to_string(&s.map, None, &serde_json::Value::Null).unwrap();
        let v: serde_json::Value = serde_json::from_str(&text).unwrap();
        let group = &v["map"]["root"]["children"][0];
        assert_eq!(group["boolean"], true);
        assert_eq!(v["schema_version"], 3, "older builds refuse the map instead of opening an empty group");
        let kids = group["children"].as_array().unwrap();
        assert!(kids.len() > 1 && kids.iter().all(|c| c["derived"] == true && c.get("operation").is_none()), "importers get the pieces");
        assert_eq!(group["sources"].as_array().unwrap().len(), 2, "the wall and cutter sit where importers do not look");
        assert!(group["sources"][1]["operation"] == "subtract");
        let back = mapcraft_format::from_str(&text).unwrap();
        assert_eq!(back.map, s.map, "the editor reads the sources back and rebuilds the result");

        let (game, _) = mapcraft_map::mirror::expand(&s.map);
        let fragment = mapcraft_format::clip_to_string(&s.map, &[g], "", None).unwrap();
        assert!(fragment.contains("subtract"), "copies keep the cutter live");
        assert!(game.nodes().all(|(_, n)| !matches!(&n.kind, NodeKind::Brush(b) if !b.operation.is_add())), "games never see a cutter");
    }

    fn at(s: &mut Session, min: [f64; 3], max: [f64; 3]) -> NodeId {
        s.create_brush(Aabb::new(DVec3::from(min), DVec3::from(max))).unwrap()
    }

    fn wrap(s: &mut Session, ids: &[NodeId], group: Group) -> NodeId {
        s.selection = ids.iter().copied().collect();
        s.wrap_selection(group, "Wrap").unwrap()
    }

    fn subtract(s: &mut Session, id: NodeId) -> NodeId {
        s.selection = BTreeSet::from([id]);
        s.make_boolean(Operation::Subtract).unwrap()
    }

    /// Everything the editor and games show of `s` agrees: the pieces beside the sources fill what games get.
    fn shown_volume(s: &Session) -> f64 {
        let (live, _, _) = crate::flatten(&s.map, &mut |_| None);
        let shown = live.nodes().filter(|(id, _)| source_op(&live, *id).is_none()).filter_map(|(_, n)| n.kind.brush()?.solid().ok()).map(|s| s.volume());
        shown.sum()
    }

    const WALL: f64 = 256.0 * 16.0 * 128.0;

    #[test]
    fn a_mirror_group_cuts_and_is_cut_on_both_sides() {
        let mut s = Session::default();
        let wall = at(&mut s, [-128.0, -8.0, 0.0], [128.0, 8.0, 128.0]);
        let window = at(&mut s, [-96.0, -16.0, 32.0], [-64.0, 16.0, 64.0]);
        let mirror = mapcraft_map::Mirror { axis: mapcraft_map::Axis::X, offset: 0.0, texture_lock: true };
        let pair = wrap(&mut s, &[window], Group { name: "Pair".into(), mirror: Some(mirror), ..Group::default() });
        let g = subtract(&mut s, pair);
        assert_eq!(s.map.get(g).unwrap().children, vec![wall, pair], "the group goes in whole");
        assert_eq!(s.map.get(pair).unwrap().kind.operation(), Some(Operation::Subtract));
        let hole = 32.0 * 16.0 * 32.0;
        assert!((game_volume(&s) - (WALL - 2.0 * hole)).abs() < 1e-3, "the window and its mirror image are both cut");
        assert!((shown_volume(&s) - game_volume(&s)).abs() < 1e-3);
        s.selection = BTreeSet::from([window]);
        s.translate_selection(DVec3::new(16.0, 0.0, 0.0), None).unwrap();
        assert!(!solid_at(&s, DVec3::new(56.0, 0.0, 48.0)) && solid_at(&s, DVec3::new(90.0, 0.0, 48.0)), "both follow the one that moves");

        let (live, owner) = expand_live(&s.map);
        let cut = live
            .nodes()
            .filter(|(id, _)| owner.get(id) == Some(&wall))
            .filter_map(|(_, n)| n.kind.brush())
            .flat_map(|b| &b.faces)
            .filter_map(|f| mapcraft_map::boolean::source_face(&s.map, wall, f))
            .any(|(id, _)| id == window);
        assert!(cut, "a click in the hole picks the window's own face, inside its group");

        s.selection = BTreeSet::from([pair]);
        s.make_boolean(Operation::Add).unwrap();
        assert!((game_volume(&s) - (WALL + 2.0 * 32.0 * 32.0 * 32.0)).abs() < 1e-3, "switched to Add nothing cuts");
        s.undo();
        s.undo();
        s.undo();
        assert!(s.map.get(g).is_none() && s.map.get(pair).unwrap().kind.operation() == Some(Operation::Add), "one step makes the group and marks the mirror");
    }

    #[test]
    fn generated_groups_join_whole_and_boolean_groups_nest() {
        let mut s = Session::default();
        let generator = || {
            let origin = DVec3::ZERO;
            Some(mapcraft_map::Generator {
                plugin: "p".into(),
                command: "c".into(),
                params: serde_json::Value::Null,
                origin,
                angles: origin,
                stretch: None,
                texture: None,
            })
        };
        let (a, b) = (at(&mut s, [-128.0, -8.0, 0.0], [0.0, 8.0, 128.0]), at(&mut s, [0.0, -8.0, 0.0], [128.0, 8.0, 128.0]));
        let made = wrap(&mut s, &[a, b], Group { name: "Made".into(), generator: generator(), ..Group::default() });
        let block = at(&mut s, [-32.0, -8.0, 32.0], [-8.0, 8.0, 96.0]);
        let g = subtract(&mut s, block);
        assert_eq!(s.map.get(g).unwrap().children, vec![made, block], "a cutter takes in the whole generated group it touches");
        let hole = 24.0 * 16.0 * 64.0;
        assert!((game_volume(&s) - (WALL - hole)).abs() < 1e-3);

        // The cutter less a bar through it leaves the bar standing in the hole.
        let bar = at(&mut s, [-24.0, -8.0, 32.0], [-16.0, 8.0, 96.0]);
        let inner = wrap(&mut s, &[block], Group { name: "Frame".into(), boolean: true, ..Group::default() });
        s.selection = BTreeSet::from([inner, bar]);
        assert_eq!(s.make_boolean(Operation::Subtract).unwrap(), inner);
        s.selection = BTreeSet::from([block]);
        s.make_boolean(Operation::Add).unwrap();
        assert_eq!(subtract(&mut s, inner), g, "a boolean group selected on its own is marked in the one around it");
        let want = WALL - hole + 8.0 * 16.0 * 64.0;
        assert!((game_volume(&s) - want).abs() < 1e-3, "{} {want}", game_volume(&s));
        assert!((shown_volume(&s) - want).abs() < 1e-3);
        assert!(solid_at(&s, DVec3::new(-20.0, 0.0, 64.0)) && !solid_at(&s, DVec3::new(-28.0, 0.0, 64.0)));
        assert_eq!(mapcraft_map::boolean::part_op(&s.map, block), Some(Operation::Add));
        assert_eq!(source_op(&s.map, block), Some(Operation::Subtract), "the views outline all of a cutter");

        let text = mapcraft_format::to_string(&s.map, None, &serde_json::Value::Null).unwrap();
        let back = mapcraft_format::from_str(&text).unwrap().map;
        assert!(back.nodes().map(|(id, n)| (id, n.parent, &n.kind)).eq(s.map.nodes().map(|(id, n)| (id, n.parent, &n.kind))), "nested groups load back");
        assert_eq!(serde_json::from_str::<serde_json::Value>(&text).unwrap()["schema_version"], 6);

        let whole = s.map.clone();
        s.selection = BTreeSet::from([inner]);
        s.release_from_boolean().unwrap();
        assert_eq!(s.map.get(ROOT).unwrap().children, vec![g, inner]);
        assert!((game_volume(&s) - (WALL + 16.0 * 16.0 * 64.0)).abs() < 1e-3, "released it adds, still less its own cutter");
        s.undo();
        s.selection = BTreeSet::from([g]);
        s.apply_boolean().unwrap();
        assert!((game_volume(&s) - want).abs() < 1e-3, "applying changes nothing games get");
        assert!(s.map.get(inner).is_none(), "a group of cutters goes with them");
        let Some(NodeKind::Group(plain)) = s.map.get(made).map(|n| &n.kind) else { panic!() };
        assert!(plain.generator.is_none() && !is_boolean_group(&s.map, g), "nothing left rebuilds the brushes");
        s.undo();
        assert!(s.map.nodes().eq(whole.nodes()), "one undo brings all of it back");
    }

    #[test]
    fn plain_groups_in_a_boolean_group_change_nothing_by_themselves() {
        let mut s = Session::default();
        let wall = at(&mut s, [-128.0, -8.0, 0.0], [128.0, 8.0, 128.0]);
        let hole = at(&mut s, [-32.0, -8.0, 32.0], [32.0, 8.0, 96.0]);
        subtract(&mut s, hole);
        let cut = game_volume(&s);
        let folder = wrap(&mut s, &[hole], Group::default());
        assert!((game_volume(&s) - cut).abs() < 1e-3, "grouping a cutter leaves it cutting");
        subtract(&mut s, folder);
        s.selection = BTreeSet::from([hole]);
        assert!(s.make_boolean(Operation::Add).is_err(), "a brush cannot add from inside a group that subtracts");
        s.selection = BTreeSet::from([folder]);
        s.ungroup_selection().unwrap();
        assert_eq!(s.map.get(hole).unwrap().kind.operation(), Some(Operation::Subtract), "nor does ungrouping make it solid");
        assert!((game_volume(&s) - cut).abs() < 1e-3);
        let light = {
            let mut e = s.map.edit();
            let id = e.insert(folder_parent(&s, wall), NodeKind::Entity(mapcraft_map::Entity::new("light"))).unwrap();
            let c = e.finish();
            s.apply("Light", c);
            id
        };
        let lit = wrap(&mut s, &[hole, light], Group::default());
        s.selection = BTreeSet::from([lit]);
        s.apply_boolean().unwrap();
        assert_eq!(s.map.get(lit).unwrap().children, vec![light], "entities stay where they are");
        assert!((game_volume(&s) - cut).abs() < 1e-3);
    }

    fn folder_parent(s: &Session, id: NodeId) -> NodeId {
        s.map.get(id).unwrap().parent.unwrap()
    }

    #[test]
    fn linked_copies_cut_and_a_cycle_of_links_ends() {
        let mut s = Session::default();
        let wall = at(&mut s, [-128.0, -8.0, 0.0], [128.0, 8.0, 128.0]);
        let hole = at(&mut s, [-96.0, -8.0, 32.0], [-64.0, 8.0, 64.0]);
        let first = wrap(&mut s, &[hole], Group::default());
        let copy = s.duplicate_linked(DVec3::X * 128.0).unwrap();
        s.selection = BTreeSet::from([first, copy]);
        let g = s.make_boolean(Operation::Subtract).unwrap();
        assert_eq!(s.map.get(g).unwrap().children, vec![wall, first, copy]);
        assert!((game_volume(&s) - (WALL - 2.0 * 32.0 * 16.0 * 32.0)).abs() < 1e-3, "the copy cuts as its original does");
        s.selection = BTreeSet::from([copy]);
        s.duplicate_linked(DVec3::X * 48.0).unwrap();
        assert!((game_volume(&s) - (WALL - 3.0 * 32.0 * 16.0 * 32.0)).abs() < 1e-3, "a linked duplicate of a cutter cuts too");
        s.undo();
        s.selection = BTreeSet::from([copy]);
        s.release_from_boolean().unwrap();
        s.selection = BTreeSet::from([g]);
        assert!(s.apply_boolean().is_err(), "applying would empty the copy outside");
        s.undo();
        s.selection = BTreeSet::from([g]);
        let before = game_volume(&s);
        s.apply_boolean().unwrap();
        assert!((game_volume(&s) - before).abs() < 1e-3);
        s.undo();

        // The original now copies its own copy, and holds one of the whole boolean group too.
        let link = |source: NodeId| Some(Box::new(mapcraft_map::Link { source: Some(source), frame: mapcraft_geom::DMat4::IDENTITY }));
        let mut e = s.map.edit();
        e.set_kind(first, NodeKind::Group(Group { link: link(copy), ..Group::default() })).unwrap();
        e.insert(first, NodeKind::Group(Group { link: link(g), operation: Operation::Subtract, ..Group::default() })).unwrap();
        let c = e.finish();
        s.apply("Loop", c);
        assert!(game_volume(&s).is_finite() && shown_volume(&s).is_finite());
        s.selection = BTreeSet::from([g]);
        s.make_boolean(Operation::Add).unwrap();
    }

    #[test]
    fn older_boolean_groups_load_and_save_unchanged() {
        let mut s = Session::default();
        wall_and_cutter(&mut s, DVec3::new(0.0, 0.0, 64.0));
        let g = s.make_boolean(Operation::Subtract).unwrap();
        let block = at(&mut s, [512.0, 0.0, 0.0], [576.0, 64.0, 64.0]);
        let inner = wrap(&mut s, &[block], Group { name: "Inner".into(), ..Group::default() });
        s.move_nodes(&[inner], g, 2).unwrap();
        let text = mapcraft_format::to_string(&s.map, None, &serde_json::Value::Null).unwrap();
        assert_eq!(text.matches("\"operation\"").count(), 1, "only the cutter names its operation, as before groups had one");
        let v: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(v["schema_version"], 3, "a map without a subtracting group stays readable by older builds");
        let back = mapcraft_format::from_str(&text).unwrap().map;
        assert_eq!(back.get(inner).unwrap().kind.operation(), Some(Operation::Add));
        assert_eq!(back, s.map);
    }
}
