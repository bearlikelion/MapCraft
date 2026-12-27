//! What was painted by hand on a generator's faces, and keeping it when they are built again.

use std::collections::{BTreeMap, BTreeSet};

use mapcraft_format::Fragment;
use mapcraft_map::{Brush, Changes, Face, FaceId, Generator, Group, Map, Node, NodeId, NodeKind, TexDefaults, is_tool_material};

use crate::{Session, generator_transform};

/// The face `extra` that holds what was changed by hand, as a sum of the numbers below.
const PAINTED: &str = "painted";
const MATERIAL: u64 = 1;
const ALIGNMENT: u64 = 2;
const ATTRIBUTES: u64 = 4;
/// The face `extra` that names the part of the output a face is; empty on a face nobody sees.
const PART: &str = "part";
/// The least of a new face that painted faces have to cover for it to take their paint.
const MIN_COVER: f64 = 0.3;
/// Deepest nesting of brushes in a generator's output that is looked at.
const MAX_DEPTH: usize = 8;

fn marks(f: &Face) -> u64 {
    f.extra.get(PAINTED).and_then(serde_json::Value::as_u64).unwrap_or(0)
}

fn mark(f: &mut Face, what: u64) {
    let hidden = f.extra.get(PART).is_some_and(|p| p.as_str() == Some(""));
    if what != 0 && !hidden {
        f.extra.insert(PAINTED.into(), (marks(f) | what).into());
    }
}

fn differences(a: &Face, b: &Face) -> u64 {
    let flag = |differs: bool, what: u64| if differs { what } else { 0 };
    flag(a.material != b.material, MATERIAL) | flag((a.u, a.v, a.rotation) != (b.u, b.v, b.rotation), ALIGNMENT) | flag(a.attrs != b.attrs, ATTRIBUTES)
}

/// The part a face is and how much of it the face covers: from and to along it, then across it.
fn part(f: &Face) -> Option<(&str, [f64; 4])> {
    let mut words = f.extra.get(PART)?.as_str()?.split_whitespace();
    let name = words.next()?;
    let mut area = [0.0, 1.0, 0.0, 1.0];
    for (a, word) in area.iter_mut().zip(words) {
        *a = word.parse().ok()?;
    }
    Some((name, area))
}

fn size([a0, a1, a2, a3]: [f64; 4]) -> f64 {
    (a1 - a0) * (a3 - a2)
}

/// How much two areas share.
fn shared([a0, a1, a2, a3]: [f64; 4], [b0, b1, b2, b3]: [f64; 4]) -> f64 {
    (a1.min(b1) - a0.max(b0)).max(0.0) * (a3.min(b3) - a2.max(b2)).max(0.0)
}

/// The generator group `id` is or is in.
pub fn generator_group(map: &Map, id: NodeId) -> Option<NodeId> {
    let is = |n: &NodeId| map.get(*n).is_some_and(|n| matches!(&n.kind, NodeKind::Group(g) if g.generator.is_some()));
    std::iter::once(id).chain(map.ancestors(id)).find(is)
}

/// The generators' faces under `id` that were painted, aligned or given attributes by hand.
pub fn painted_faces(map: &Map, id: NodeId) -> BTreeSet<(NodeId, FaceId)> {
    let brushes = map.subtree(id).into_iter().filter_map(|n| Some((n, map.get(n)?.kind.brush()?)));
    let painted = brushes.filter(|(n, b)| b.faces.iter().any(|f| marks(f) != 0) && generator_group(map, *n).is_some());
    painted.flat_map(|(n, b)| b.faces.iter().filter(|f| marks(f) != 0).map(move |f| (n, f.id))).collect()
}

/// Marks the faces of generators that `changes` paints where they are.
pub(crate) fn mark_edits(map: &Map, changes: &mut Changes) {
    for (id, new) in &mut changes.nodes {
        let (Some(NodeKind::Brush(new)), Some(NodeKind::Brush(old))) = (new.as_mut().map(|n| &mut n.kind), map.get(*id).map(|n| &n.kind)) else { continue };
        let edits: Vec<u64> =
            new.faces.iter().map(|f| old.faces.iter().find(|o| o.id == f.id && o.points == f.points).map_or(0, |o| differences(o, f))).collect();
        if edits.iter().any(|e| *e != 0) && generator_group(map, *id).is_some() {
            new.faces.iter_mut().zip(edits).for_each(|(f, e)| mark(f, e));
        }
    }
}

/// Every brush under `ids` with its place: its order among its siblings, after that of what it is in.
fn old_brushes<'a>(node: &impl Fn(NodeId) -> Option<&'a Node>, ids: &[NodeId], place: &[usize], out: &mut Vec<(Vec<usize>, NodeId, &'a Brush)>) {
    let (mut brushes, mut holders) = (0.., 0..);
    for (id, n) in ids.iter().filter_map(|id| Some((*id, node(*id)?))) {
        match &n.kind {
            NodeKind::Brush(b) => out.push(([place, &[brushes.next().unwrap_or(0)]].concat(), id, b)),
            NodeKind::Entity(_) | NodeKind::Group(_) if place.len() < MAX_DEPTH => {
                old_brushes(node, &n.children, &[place, &[holders.next().unwrap_or(0)]].concat(), out);
            }
            _ => {}
        }
    }
}

/// [`old_brushes`] for output that is not in the map yet.
fn new_brushes<'a>(frags: &'a mut [Fragment], place: &[usize], out: &mut Vec<(Vec<usize>, &'a mut Brush)>) {
    let (mut brushes, mut holders) = (0.., 0..);
    for f in frags {
        match &mut f.kind {
            NodeKind::Brush(b) => out.push(([place, &[brushes.next().unwrap_or(0)]].concat(), b)),
            NodeKind::Entity(_) | NodeKind::Group(_) if place.len() < MAX_DEPTH => {
                new_brushes(&mut f.children, &[place, &[holders.next().unwrap_or(0)]].concat(), out);
            }
            _ => {}
        }
    }
}

/// Whether each face of `frags` is in `material`, in the order [`fill`] takes them.
pub(crate) fn faces_in(frags: &mut [Fragment], material: &str) -> Vec<bool> {
    let mut new = Vec::new();
    new_brushes(frags, &[], &mut new);
    new.iter().flat_map(|(_, b)| &b.faces).map(|f| f.material == material).collect()
}

/// Gives the `chosen` faces of `frags` `material`, all but those painted by hand unless that is every one of them.
pub(crate) fn fill(frags: &mut [Fragment], chosen: &[bool], material: &str) {
    let mut new = Vec::new();
    new_brushes(frags, &[], &mut new);
    let faces: Vec<&mut Face> = new.into_iter().flat_map(|(_, b)| &mut b.faces).zip(chosen).filter(|(_, c)| **c).map(|(f, _)| f).collect();
    let by_hand = |f: &Face| marks(f) & MATERIAL != 0;
    let all = faces.iter().all(|f| by_hand(f));
    for f in faces.into_iter().filter(|f| all || !by_hand(f)) {
        f.material = material.into();
        match marks(f) & !MATERIAL {
            0 => drop(f.extra.remove(PAINTED)),
            rest => drop(f.extra.insert(PAINTED.into(), rest.into())),
        }
    }
}

struct Painted {
    /// In the generator's own space.
    face: Face,
    kept: bool,
}

impl Painted {
    fn paint(&self, f: &mut Face) {
        let what = marks(&self.face);
        if what & ALIGNMENT != 0 {
            let material = f.material.clone();
            f.wrap_from(&self.face);
            f.material = material;
        }
        if what & MATERIAL != 0 {
            f.material = self.face.material.clone();
        }
        if what & ATTRIBUTES != 0 {
            f.attrs = self.face.attrs.clone();
        }
        mark(f, what);
    }

    fn looks_like(&self, other: &Self) -> bool {
        let what = marks(&self.face);
        what == marks(&other.face) && differences(&self.face, &other.face) & what & !ALIGNMENT == 0
    }
}

/// Paints `frags` as the faces of `group` were by hand, all but `forget`; returns how many of those have no place in it.
pub(crate) fn keep<'a>(node: &impl Fn(NodeId) -> Option<&'a Node>, group: NodeId, frags: &mut [Fragment], forget: &BTreeSet<(NodeId, FaceId)>) -> usize {
    let Some(Node { kind: NodeKind::Group(Group { generator: Some(g), .. }), children, .. }) = node(group) else { return 0 };
    let back = generator_transform(g).inverse();
    let mut old = Vec::new();
    old_brushes(node, children, &[], &mut old);
    let mut painted = Vec::new();
    let mut parts: BTreeMap<String, Vec<([f64; 4], usize)>> = BTreeMap::new();
    // Faces of a plugin that names no parts, by the place of their brush.
    let mut places: BTreeMap<Vec<usize>, Vec<usize>> = BTreeMap::new();
    for (place, id, brush) in old {
        let counts = |f: &Face| marks(f) != 0 && !forget.contains(&(id, f.id));
        if !brush.faces.iter().any(counts) {
            continue;
        }
        let local = brush.transformed(&back, true).unwrap_or_else(|_| brush.clone());
        for face in local.faces.into_iter().filter(counts) {
            match part(&face) {
                Some((name, area)) => parts.entry(name.into()).or_default().push((area, painted.len())),
                None => places.entry(place.clone()).or_default().push(painted.len()),
            }
            painted.push(Painted { face, kept: false });
        }
    }
    if painted.is_empty() {
        return 0;
    }
    for list in parts.values_mut() {
        list.sort_by(|(a, _), (b, _)| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    }
    let mut new = Vec::new();
    new_brushes(frags, &[], &mut new);
    for (place, brush) in new {
        for f in &mut brush.faces {
            let Some((list, area)) = part(f).and_then(|(name, area)| Some((parts.get(name)?, area))) else { continue };
            let near = list.iter().skip(list.partition_point(|(a, _)| a[1] <= area[0])).take_while(|(a, _)| a[0] < area[1]);
            // Each old face with its paint on this one: how much of the smaller of the two both cover, and how much of this one.
            let over: Vec<(f64, f64, usize)> = near
                .map(|(a, i)| (shared(*a, area), size(*a), *i))
                .map(|(s, a, i)| (s / a.min(size(area)), s / size(area), i))
                .filter(|o| o.0 > 0.01)
                .collect();
            let Some(best) = over.iter().filter(|o| o.0 >= 0.5).max_by(|a, b| a.0.total_cmp(&b.0)).and_then(|o| painted.get(o.2)) else { continue };
            let same: Vec<&(f64, f64, usize)> = over.iter().filter(|o| painted.get(o.2).is_some_and(|p| p.looks_like(best))).collect();
            // A little paint does not take over a face that is much larger.
            if same.iter().map(|o| o.1).sum::<f64>() < MIN_COVER {
                continue;
            }
            best.paint(f);
            for i in same.into_iter().map(|o| o.2).collect::<Vec<_>>() {
                if let Some(p) = painted.get_mut(i) {
                    p.kept = true;
                }
            }
        }
        for i in places.get(&place).into_iter().flatten() {
            let Some((p, normal)) = painted.get_mut(*i).and_then(|p| p.face.plane().map(|plane| (p, plane.normal))) else { continue };
            let toward = |f: &Face| f.plane().map_or(-1.0, |plane| plane.normal.dot(normal));
            if let Some(f) = brush.faces.iter_mut().max_by(|a, b| toward(a).total_cmp(&toward(b))).filter(|f| toward(f) > 0.7) {
                p.paint(f);
                p.kept = true;
            }
        }
    }
    painted.iter().filter(|p| !p.kept).count()
}

impl Session {
    /// The texture generator group `group` was placed with, which parts without a material of their own keep.
    pub fn placed_texture(&self, group: NodeId) -> TexDefaults {
        let Some(node) = self.map.get(group) else { return self.tex.clone() };
        let NodeKind::Group(Group { generator: Some(g), .. }) = &node.kind else { return self.tex.clone() };
        if let Some(t) = &g.texture {
            return t.clone();
        }
        // An older map does not say, but shows it on the faces no parameter names a material for.
        let named: BTreeSet<&str> = g.params.as_object().into_iter().flat_map(|p| p.values()).filter_map(|v| v.as_str()).collect();
        let mut old = Vec::new();
        old_brushes(&|id| self.map.get(id), &node.children, &[], &mut old);
        let mut shown: BTreeMap<&str, (usize, &Brush)> = BTreeMap::new();
        for (_, _, b) in &old {
            for f in b.faces.iter().filter(|f| marks(f) == 0 && !is_tool_material(&f.material) && f.material != self.nodraw) {
                shown.entry(&f.material).or_insert((0, *b)).0 += 1;
            }
        }
        let Some((material, (_, brush))) = shown.into_iter().max_by_key(|(m, (n, _))| (!named.contains(m), *n)) else { return self.tex.clone() };
        let local = brush.transformed(&generator_transform(g).inverse(), true).unwrap_or_else(|_| brush.clone());
        let scale = local.faces.iter().find(|f| f.material == material).map(|f| f.u.scale.abs());
        TexDefaults { material: material.into(), scale: scale.filter(|s| s.is_finite() && *s > 0.0).unwrap_or(self.tex.scale) }
    }

    /// The faces of `brushes`, all from one generator, on the parts that its output `frags` shows in `material`; every face when none is.
    pub fn faces_of_parts(&self, brushes: &BTreeSet<NodeId>, mut frags: Vec<Fragment>, material: &str) -> BTreeSet<(NodeId, FaceId)> {
        let mut new = Vec::new();
        new_brushes(&mut frags, &[], &mut new);
        let shown = new.iter().flat_map(|(_, b)| &b.faces).filter(|f| f.material == material);
        let parts: BTreeSet<&str> = shown.filter_map(|f| Some(part(f)?.0)).collect();
        let faces = || brushes.iter().filter_map(|id| Some((*id, self.map.get(*id)?.kind.brush()?))).flat_map(|(id, b)| b.faces.iter().map(move |f| (id, f)));
        let on: BTreeSet<_> = faces().filter(|(_, f)| part(f).is_some_and(|p| parts.contains(p.0))).map(|(id, f)| (id, f.id)).collect();
        if on.is_empty() { faces().map(|(id, f)| (id, f.id)).collect() } else { on }
    }

    /// Marks what was painted by hand on `group` from before that was kept, by comparing it to `frags`, its output for the parameters it has.
    pub fn adopt_paint(&mut self, group: NodeId, mut frags: Vec<Fragment>) {
        let Some(NodeKind::Group(Group { generator: Some(g), .. })) = self.map.get(group).map(|n| &n.kind) else { return };
        let back = generator_transform(g).inverse();
        let mut old = Vec::new();
        old_brushes(&|id| self.map.get(id), self.map.get(group).map_or(&[], |n| &n.children), &[], &mut old);
        let mut new = Vec::new();
        new_brushes(&mut frags, &[], &mut new);
        let new: BTreeMap<_, _> = new.into_iter().collect();
        let mut e = self.map.edit();
        for (place, id, brush) in old {
            let Some(fresh) = new.get(&place).filter(|b| b.faces.len() == brush.faces.len()) else { continue };
            let Ok(local) = brush.transformed(&back, true) else { continue };
            let mut brush = brush.clone();
            // An older plugin can list a brush's faces in another order.
            for (f, normal) in brush.faces.iter_mut().zip(local.faces.iter().map(|f| f.plane().map(|p| p.normal))) {
                let toward = |x: &Face| x.plane().zip(normal).map_or(-1.0, |(p, n)| p.normal.dot(n));
                let Some(fresh) = fresh.faces.iter().max_by(|a, b| toward(a).total_cmp(&toward(b))).filter(|x| toward(x) > 0.7) else { continue };
                f.extra.extend(fresh.extra.clone());
                // Another alignment can come from an older plugin, so only the material tells.
                mark(f, differences(f, fresh) & MATERIAL);
            }
            if e.set_kind(id, NodeKind::Brush(brush)).is_err() {
                return;
            }
        }
        let changes = e.finish();
        self.write_marks(changes);
    }
}

/// `generator` with the texture it is placed with, unless it has one.
pub(crate) fn placed(mut generator: Generator, tex: &TexDefaults) -> Generator {
    generator.texture.get_or_insert_with(|| tex.clone());
    generator
}

#[cfg(test)]
mod tests {
    use mapcraft_geom::{Aabb, DVec3};
    use serde_json::json;

    use super::*;

    /// A plank along X in `n` pieces, its top and front in the materials `params` name and the rest in `picked`; `named` tells the parts.
    fn plank(n: usize, length: f64, params: &serde_json::Value, picked: &str, named: bool) -> Vec<Fragment> {
        let step = length / n as f64;
        let piece = |i: usize| {
            let from = DVec3::X * step * i as f64;
            let mut b = Brush::cuboid(Aabb::new(from, from + DVec3::new(step, 64.0, 16.0)), &TexDefaults { material: picked.into(), scale: 1.0 });
            for f in &mut b.faces {
                let normal = f.plane().unwrap().normal;
                let what = [("top", DVec3::Z), ("front", DVec3::NEG_Y), ("back", DVec3::Y), ("bottom", DVec3::NEG_Z)].into_iter().find(|w| w.1 == normal);
                if let Some(m) = what.and_then(|w| params[w.0].as_str()) {
                    f.material = m.into();
                }
                if named {
                    let part = what.map_or(String::new(), |w| format!("{} {} {}", w.0, i as f64 / n as f64, (i + 1) as f64 / n as f64));
                    f.extra.insert(PART.into(), part.into());
                }
            }
            Fragment::new(NodeKind::Brush(b), Vec::new())
        };
        (0..n).map(piece).collect()
    }

    fn generator(params: serde_json::Value) -> Generator {
        let (plugin, command) = ("p".into(), "plank".into());
        Generator { plugin, command, params, origin: DVec3::new(100.0, 0.0, 0.0), angles: DVec3::new(0.0, 90.0, 0.0), stretch: None, texture: None }
    }

    fn faces(s: &Session, group: NodeId, normal: DVec3) -> Vec<(NodeId, Face)> {
        let turned = generator_transform(&generator(json!({}))).transform_vector3(normal);
        let brushes = s.map.get(group).unwrap().children.iter().map(|id| (*id, s.map.get(*id).unwrap().kind.brush().unwrap()));
        brushes.map(|(id, b)| (id, b.faces.iter().find(|f| f.plane().unwrap().normal.dot(turned) > 0.99).unwrap().clone())).collect()
    }

    fn shown(s: &Session, group: NodeId, normal: DVec3) -> String {
        faces(s, group, normal).into_iter().map(|(_, f)| f.material).collect::<Vec<_>>().join(" ")
    }

    fn paint(s: &mut Session, group: NodeId, normal: DVec3, piece: usize, f: impl Fn(&mut Face)) {
        let (id, face) = faces(s, group, normal)[piece].clone();
        s.face_selection = BTreeSet::from([(id, face.id)]);
        s.edit_faces("Paint", None, f).unwrap();
    }

    fn plain(s: &mut Session, group: NodeId, n: usize, length: f64, params: serde_json::Value, key: Option<&str>) {
        let g = generator(params);
        let frags = plank(n, length, &g.params, "oak", true);
        s.regenerate(group, Generator { texture: Some(s.placed_texture(group)), ..g }, frags, key).unwrap();
    }

    #[test]
    fn paint_outlives_the_edits_of_its_generator() {
        let mut s = Session::default();
        let start = json!({"top": "steel", "front": "brick"});
        let group = s.create_generator("Plank", generator(start.clone()), plank(4, 256.0, &start, "oak", true)).unwrap();
        paint(&mut s, group, DVec3::Z, 1, |f| f.material = "gold".into());
        paint(&mut s, group, DVec3::NEG_Y, 2, |f| f.u.offset = 7.0);
        let tidy = (s.map.clone(), faces(&s, group, DVec3::NEG_Y)[2].1.clone());

        plain(&mut s, group, 4, 256.0, json!({"top": "iron", "front": "stone"}), None);
        assert_eq!(shown(&s, group, DVec3::Z), "iron gold iron iron", "faces nobody painted follow the parameter");
        assert_eq!(shown(&s, group, DVec3::NEG_Y), "stone stone stone stone", "and so does the material of one that was only aligned");
        assert_eq!(faces(&s, group, DVec3::NEG_Y)[2].1.u, tidy.1.u, "which keeps its alignment");
        assert_eq!(s.notice, None);
        assert_eq!(s.face_selection.len(), 1, "picked faces stay picked");

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("plank.mcmap");
        s.save_as(&path).unwrap();
        let mut s = Session::open(&path).unwrap();
        plain(&mut s, group, 8, 512.0, start.clone(), None);
        assert_eq!(shown(&s, group, DVec3::Z), "steel steel gold gold steel steel steel steel", "a piece cut in two keeps its paint on both, saved or not");
        plain(&mut s, group, 3, 512.0, start.clone(), None);
        assert_eq!(shown(&s, group, DVec3::Z), "steel gold steel", "a wider piece takes the paint that covers enough of it");
        assert_eq!(s.notice, None);
        s.undo();
        plain(&mut s, group, 1, 512.0, start.clone(), None);
        assert_eq!(shown(&s, group, DVec3::Z), "steel", "but not a little of it");
        assert!(s.notice.take().is_some_and(|n| n.starts_with("4 faces painted by hand have no place")), "which is told");
        s.undo();
        s.undo();
        assert_eq!(shown(&s, group, DVec3::Z), "iron gold iron iron", "each edit is one step");

        let gone = |n: usize| {
            plank(n, 64.0, &start, "oak", true).into_iter().map(|mut f| {
                if let NodeKind::Brush(b) = &mut f.kind {
                    b.faces.iter_mut().for_each(|f| drop(f.extra.insert(PART.into(), "other".into())));
                }
                f
            })
        };
        let g = Generator { texture: Some(s.placed_texture(group)), ..generator(start.clone()) };
        s.regenerate(group, g.clone(), gone(4).collect(), Some("drag")).unwrap();
        assert!(s.notice.take().is_some_and(|n| n.starts_with("2 faces painted by hand have no place")), "lost paint is told");
        s.regenerate(group, g, gone(5).collect(), Some("drag")).unwrap();
        assert_eq!(s.notice, None, "but once");
        plain(&mut s, group, 4, 256.0, start.clone(), Some("drag"));
        assert_eq!(shown(&s, group, DVec3::Z), "steel gold steel steel", "a drag that goes back finds the paint again");
        assert!(s.notice.take().is_some_and(|n| n.contains("all back")));
        s.undo();
        assert_eq!(shown(&s, group, DVec3::Z), "iron gold iron iron", "and is one step");

        let painted = painted_faces(&s.map, group);
        assert_eq!(painted.len(), 2);
        let top = painted.iter().copied().find(|(id, _)| *id == faces(&s, group, DVec3::Z)[1].0).unwrap();
        let g = Generator { texture: Some(s.placed_texture(group)), ..generator(start.clone()) };
        s.reset_paint(group, g, plank(4, 256.0, &start, "oak", true), &BTreeSet::from([top])).unwrap();
        assert_eq!((shown(&s, group, DVec3::Z), painted_faces(&s.map, group).len()), ("steel steel steel steel".into(), 1), "one face goes back alone");
        s.undo();
        assert_eq!(shown(&s, group, DVec3::Z), "iron gold iron iron");
    }

    #[test]
    fn paint_outlives_a_resize_folded_into_the_parameters() {
        let mut s = Session::default();
        let params = json!({"top": "steel"});
        let group = s.create_generator("Plank", generator(params.clone()), plank(4, 256.0, &params, "oak", true)).unwrap();
        paint(&mut s, group, DVec3::Z, 1, |f| f.material = "gold".into());
        s.transform_selection(&mapcraft_geom::DMat4::from_scale(DVec3::new(1.0, 2.0, 1.0)), "Scale", None).unwrap();
        let NodeKind::Group(Group { generator: Some(g), .. }) = s.map.get(group).unwrap().kind.clone() else { panic!() };
        s.refit(group, Generator { stretch: None, ..g }, plank(8, 512.0, &params, "oak", true)).unwrap();
        assert_eq!(shown(&s, group, DVec3::Z), "steel steel gold gold steel steel steel steel");
        s.undo();
        assert_eq!(shown(&s, group, DVec3::Z), "steel gold steel steel", "one undo takes back both");
    }

    #[test]
    fn output_without_named_parts_keeps_paint_piece_by_piece() {
        let mut s = Session::default();
        let params = json!({"top": "steel"});
        let make = |n: usize| plank(n, 64.0 * n as f64, &params, "oak", false);
        let group = s.create_generator("Stairs", generator(params.clone()), make(4)).unwrap();
        paint(&mut s, group, DVec3::Z, 1, |f| f.material = "gold".into());
        paint(&mut s, group, DVec3::Z, 3, |f| f.material = "gold".into());
        s.regenerate(group, generator(params.clone()), make(6), None).unwrap();
        assert_eq!((shown(&s, group, DVec3::Z), s.notice.take()), ("steel gold steel gold steel steel".into(), None));
        s.regenerate(group, generator(params.clone()), make(3), None).unwrap();
        assert_eq!(shown(&s, group, DVec3::Z), "steel gold steel");
        assert!(s.notice.take().is_some_and(|n| n.starts_with("1 face painted")), "the piece it was on is gone");
    }

    /// A map from before the texture and hand paint were kept shows both.
    #[test]
    fn older_groups_tell_what_was_painted() {
        let mut s = Session::default();
        s.tex.material = "oak".into();
        let params = json!({"top": "steel"});
        let group = s.create_generator("Plank", generator(params.clone()), plank(4, 256.0, &params, "oak", false)).unwrap();
        assert_eq!(s.placed_texture(group).material, "oak");
        s.tex.material = "marble".into();
        assert_eq!(s.placed_texture(group).material, "oak", "picking another material later changes nothing");
        paint(&mut s, group, DVec3::Z, 1, |f| f.material = "gold".into());
        let mut e = s.map.edit();
        let NodeKind::Group(mut g) = s.map.get(group).unwrap().kind.clone() else { panic!() };
        g.generator.as_mut().unwrap().texture = None;
        e.set_kind(group, NodeKind::Group(g)).unwrap();
        for (id, _) in faces(&s, group, DVec3::Z) {
            let mut b = s.map.get(id).unwrap().kind.brush().unwrap().clone();
            b.faces.iter_mut().for_each(|f| f.extra.clear());
            e.set_kind(id, NodeKind::Brush(b)).unwrap();
        }
        let c = e.finish();
        s.map.apply(c);

        assert_eq!(s.placed_texture(group), TexDefaults { material: "oak".into(), scale: 1.0 }, "the material no parameter names");
        s.adopt_paint(group, plank(4, 256.0, &params, "oak", true));
        assert_eq!(painted_faces(&s.map, group).len(), 1);
        plain(&mut s, group, 8, 256.0, json!({"top": "iron"}), None);
        assert_eq!(shown(&s, group, DVec3::Z), "iron iron gold gold iron iron iron iron", "and its parts are named, so its pieces can change");
    }

    /// Edits of ordinary brushes and moves of a whole generator leave no marks.
    #[test]
    fn only_paint_on_generators_is_marked() {
        let mut s = Session::default();
        let params = json!({});
        let group = s.create_generator("Plank", generator(params.clone()), plank(2, 64.0, &params, "oak", true)).unwrap();
        s.translate_selection(DVec3::splat(16.0), None).unwrap();
        s.rotate_selection(DVec3::Z, 90.0).unwrap();
        s.texture_lock = false;
        s.translate_selection(DVec3::splat(16.0), None).unwrap();
        assert!(painted_faces(&s.map, group).is_empty());
        paint(&mut s, group, DVec3::Z, 0, |f| f.material = "gold".into());
        let step = s.current_serial();
        paint(&mut s, group, DVec3::Z, 1, |f| f.material = "gold".into());
        s.undo_step(step).unwrap();
        assert_eq!(painted_faces(&s.map, group).len(), 1, "undoing one step on its own is not painting");
        s.face_selection.clear();
        s.tex.material = "gold".into();
        s.apply_material().unwrap();
        assert_eq!(painted_faces(&s.map, group).len(), 2 * 4, "a hidden end is never kept");
        s.selection = BTreeSet::from([group]);
        s.ungroup_selection().unwrap();
        assert!(painted_faces(&s.map, mapcraft_map::ROOT).is_empty(), "nothing builds these again");
    }
}
