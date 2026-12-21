//! Boolean groups: brushes and groups marked Add or Subtract whose result, everything that adds less everything that subtracts, is built whenever the map is expanded.

use std::collections::BTreeMap;

use mapcraft_geom::{Aabb, Plane};
use serde::{Deserialize, Serialize};

use crate::map::MAX_DEPTH;
use crate::mirror::{Mirrored, insert};
use crate::{Brush, Face, FaceId, Group, Map, NodeId, NodeKind, TexDefaults};

/// One boolean group's result stops being cut past this many pieces, so a careless cutter cannot hang the editor.
pub const MAX_PIECES: usize = 4096;

/// What a brush or group does inside a boolean group; anywhere else everything adds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Operation {
    #[default]
    Add,
    Subtract,
}

impl Operation {
    pub fn is_add(&self) -> bool {
        *self == Operation::Add
    }
}

/// Whether `id` is a boolean group, or a linked copy of one, which holds the same brushes.
pub fn is_boolean_group(map: &Map, id: NodeId) -> bool {
    let flagged = |id: NodeId| matches!(map.get(id).map(|n| &n.kind), Some(NodeKind::Group(Group { boolean: true, .. })));
    flagged(id) || crate::link::copy_of(map, id).is_some_and(|(source, _)| flagged(source))
}

/// The group holding `id`, unless that is a boolean group's shown result.
fn parent_group(map: &Map, id: NodeId) -> Option<NodeId> {
    let parent = map.get(id)?.parent?;
    matches!(&map.get(parent)?.kind, NodeKind::Group(g) if !g.result).then_some(parent)
}

/// The nearest boolean group brush or group `id` takes part in, itself or through the groups it is in.
pub fn group_of(map: &Map, id: NodeId) -> Option<NodeId> {
    match &map.get(id)?.kind {
        NodeKind::Brush(_) => {}
        NodeKind::Group(g) if !g.result => {}
        _ => return None,
    }
    std::iter::successors(parent_group(map, id), |p| parent_group(map, *p)).take(MAX_DEPTH).find(|p| is_boolean_group(map, *p))
}

fn outermost(map: &Map, id: NodeId) -> Option<NodeId> {
    std::iter::successors(group_of(map, id), |g| group_of(map, *g)).take(MAX_DEPTH).last()
}

/// Subtract when `id` or a group between it and `outer` subtracts.
fn op_within(map: &Map, id: NodeId, outer: NodeId) -> Operation {
    let mut chain = std::iter::successors(Some(id), |p| parent_group(map, *p)).take(MAX_DEPTH).take_while(|p| *p != outer);
    let cuts = chain.any(|p| map.get(p).and_then(|n| n.kind.operation()).is_some_and(|o| !o.is_add()));
    if cuts { Operation::Subtract } else { Operation::Add }
}

/// What brush or group `id` does in its nearest boolean group.
pub fn part_op(map: &Map, id: NodeId) -> Option<Operation> {
    Some(op_within(map, id, group_of(map, id)?))
}

/// What brush or group `id` does in all the boolean groups around it, where a part of one that subtracts subtracts too.
pub fn source_op(map: &Map, id: NodeId) -> Option<Operation> {
    Some(op_within(map, id, outermost(map, id)?))
}

/// Group `group` with the brushes and groups in it at every depth, parents first; entities and what they hold take no part.
fn members(map: &Map, group: NodeId) -> Vec<NodeId> {
    let mut out = Vec::new();
    let mut stack = vec![group];
    while let Some(id) = stack.pop() {
        match map.get(id).map(|n| (&n.kind, &n.children)) {
            Some((NodeKind::Brush(_), _)) => out.push(id),
            Some((NodeKind::Group(g), children)) if !g.result => {
                out.push(id);
                stack.extend(children.iter().rev());
            }
            _ => {}
        }
    }
    out
}

struct Cutter {
    brush: Brush,
    bounds: Aabb,
    /// The box around it, wearing its first material.
    block: Brush,
}

impl Cutter {
    fn new(brush: Brush) -> Option<Self> {
        let (bounds, face) = (brush.bounds().ok()?, brush.faces.first()?);
        let block = Brush::cuboid(bounds, &TexDefaults { material: face.material.clone(), scale: face.u.scale });
        Some(Self { brush, bounds, block })
    }
}

#[derive(Default)]
struct Parts {
    /// Each with the brush it came from.
    adds: Vec<(NodeId, Brush)>,
    cutters: Vec<Brush>,
}

/// Sorts what `id` stands for into `out`: a brush itself, a boolean group its result, any other group its contents.
fn gather(map: &Map, id: NodeId, cuts: bool, depth: usize, out: &mut Parts) {
    let Some(n) = map.get(id).filter(|_| depth <= MAX_DEPTH) else { return };
    match &n.kind {
        NodeKind::Brush(b) if cuts || !b.operation.is_add() => out.cutters.push(Brush { operation: Operation::Add, ..b.clone() }),
        NodeKind::Brush(b) => out.adds.push((id, b.clone())),
        NodeKind::Group(g) if !g.result => {
            let cuts = cuts || !g.operation.is_add();
            if !is_boolean_group(map, id) {
                n.children.iter().for_each(|c| gather(map, *c, cuts, depth + 1, out));
            } else if cuts {
                out.cutters.extend(combined(map, id, depth).into_iter().map(|(_, b)| b));
            } else {
                out.adds.extend(combined(map, id, depth));
            }
        }
        _ => {}
    }
}

fn combined(map: &Map, group: NodeId, depth: usize) -> Vec<(NodeId, Brush)> {
    let mut parts = Parts::default();
    for c in map.get(group).map(|n| n.children.as_slice()).unwrap_or_default() {
        gather(map, *c, false, depth + 1, &mut parts);
    }
    let cutters: Vec<Cutter> = parts.cutters.into_iter().filter_map(Cutter::new).collect();
    let mut out: Vec<(NodeId, Brush)> = Vec::new();
    for (id, b) in parts.adds {
        let Ok(whole) = b.bounds() else {
            out.push((id, b));
            continue;
        };
        let mut pieces = vec![(b, whole)];
        for c in cutters.iter().filter(|c| c.bounds.intersects(&whole)) {
            let mut total = out.len() + pieces.len();
            let mut next = Vec::with_capacity(pieces.len());
            for (p, bounds) in pieces {
                if total < MAX_PIECES && c.bounds.intersects(&bounds) {
                    let cut = carve(p, c);
                    total = (total + cut.len()).saturating_sub(1);
                    next.extend(cut.into_iter().map(|p| {
                        let bounds = p.bounds().unwrap_or(bounds);
                        (p, bounds)
                    }));
                } else {
                    next.push((p, bounds));
                }
            }
            pieces = next;
        }
        out.extend(pieces.into_iter().map(|(p, _)| (id, p.with_new_ids())));
    }
    out
}

/// Everything that adds in boolean group `group` less everything that subtracts, inner boolean groups worked out first, as convex pieces paired with the brush they came from.
pub fn result(map: &Map, group: NodeId) -> Vec<(NodeId, Brush)> {
    combined(map, group, 0)
}

/// The brushes `id` puts into a boolean group, whether they add or cut.
pub fn brushes_of(map: &Map, id: NodeId) -> Vec<Brush> {
    let mut parts = Parts::default();
    gather(map, id, false, 0, &mut parts);
    parts.adds.into_iter().map(|(_, b)| b).chain(parts.cutters).collect()
}

/// `p` less `cutter`, cut along the cutter's box first so the pieces away from it stay whole slabs instead of slivers.
fn carve(p: Brush, cutter: &Cutter) -> Vec<Brush> {
    let (Some(inside), Ok(mut out)) = (p.intersect(&cutter.block), p.subtract(&cutter.block)) else { return vec![p] };
    match inside.subtract(&cutter.brush) {
        Ok(rest) => out.extend(rest),
        Err(_) => out.push(inside),
    }
    out
}

/// The face of `add`, or for a cut face of the subtracting brush that cut it, that `face` of a piece of `add`'s result lies on.
pub fn source_face(map: &Map, add: NodeId, face: &Face) -> Option<(NodeId, FaceId)> {
    let group = outermost(map, add)?;
    let plane = face.plane()?;
    let flipped = Plane { normal: -plane.normal, dist: -plane.dist };
    let on = |f: &Face, p: &Plane| f.plane().is_some_and(|q| q.approx_eq(p, 1e-3));
    let own = map.get(add)?.kind.brush()?;
    if let Some(f) = own.faces.iter().find(|f| on(f, &plane)) {
        return Some((add, f.id));
    }
    members(map, group)
        .into_iter()
        .filter(|id| source_op(map, *id) == Some(Operation::Subtract))
        .filter_map(|id| Some((id, map.get(id)?.kind.brush()?)))
        .find_map(|(id, b)| b.faces.iter().find(|f| on(f, &flipped) || on(f, &plane)).map(|f| (id, f.id)))
}

/// Adds each outermost boolean group's result to `out`, every piece beside the brush it came from and owned by it: for a `game` in place of the group's own brushes, else in a plain group of its own.
pub fn expand(out: &mut Map, owner: &mut BTreeMap<NodeId, NodeId>, game: bool) {
    let groups: Vec<NodeId> = out.nodes().map(|(id, _)| id).filter(|id| is_boolean_group(out, *id) && group_of(out, *id).is_none()).collect();
    // All are worked out before any is replaced: a linked copy is told by its original's flag.
    let results: Vec<_> = groups.into_iter().map(|g| (g, result(out, g))).collect();
    for (g, pieces) in results {
        let mut beside: BTreeMap<NodeId, Vec<Mirrored>> = BTreeMap::new();
        for (source, b) in pieces {
            let Some(parent) = out.get(source).and_then(|n| n.parent) else { continue };
            beside.entry(parent).or_default().push(Mirrored { source, kind: NodeKind::Brush(b), children: Vec::new() });
        }
        let mut e = out.edit();
        for (home, items) in beside {
            let parent = match game {
                true => home,
                false => {
                    let Ok(shown) = e.insert(home, NodeKind::Group(Group { name: "Result".into(), result: true, ..Group::default() })) else { continue };
                    owner.insert(shown, owner.get(&home).copied().unwrap_or(home));
                    shown
                }
            };
            let Ok(added) = insert(&mut e, out, parent, items) else { continue };
            for (id, source) in added {
                owner.insert(id, owner.get(&source).copied().unwrap_or(source));
            }
        }
        // Deepest first, so a group that held only cutters goes once they are gone.
        for id in members(out, g).into_iter().rev().filter(|_| game) {
            let Some(n) = e.node(id).cloned() else { continue };
            match n.kind {
                NodeKind::Group(group) if id == g || !n.children.is_empty() => {
                    let _ = e.set_kind(id, NodeKind::Group(Group { boolean: false, operation: Operation::Add, ..group }));
                }
                _ => {
                    let _ = e.remove(id);
                }
            }
        }
        let c = e.finish();
        out.apply(c);
    }
}

#[cfg(test)]
mod tests {
    use mapcraft_geom::{Aabb, DVec3};

    use super::*;
    use crate::ROOT;

    #[test]
    fn a_cutter_left_outside_a_boolean_group_adds_and_link_copies_cut_like_their_source() {
        let mut map = Map::new();
        let mut e = map.edit();
        let g = e.insert(ROOT, NodeKind::Group(Group { boolean: true, ..Group::default() })).unwrap();
        let mut cutter = Brush::cuboid(Aabb::new(DVec3::ZERO, DVec3::splat(8.0)), &TexDefaults::default());
        cutter.operation = Operation::Subtract;
        let inside = e.insert(g, NodeKind::Brush(cutter.clone())).unwrap();
        let outside = e.insert(ROOT, NodeKind::Brush(cutter)).unwrap();
        let link = Some(Box::new(crate::Link { source: Some(g), frame: mapcraft_geom::DMat4::IDENTITY }));
        let copy = e.insert(ROOT, NodeKind::Group(Group { link, ..Group::default() })).unwrap();
        map.apply(e.finish());
        assert_eq!(source_op(&map, inside), Some(Operation::Subtract));
        assert_eq!(source_op(&map, outside), None);
        assert!(is_boolean_group(&map, copy));
    }
}
