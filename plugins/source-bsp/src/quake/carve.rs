//! Convex brushes rebuilt from a Quake node tree: its solid leafs, cut where their texture changes and joined wherever the result stays solid.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use glam::DVec3;

use super::bsp::{Bsp, EMPTY, ListedBrush, Node, SKY, SOLID};
use crate::world::{Bounds, STANDABLE, WALL, area, base_winding, chop, width, windings};

/// Pieces of a leaf thinner than this are the compiler's rounding, and so are sides closer than this.
const SLIVER: f64 = 0.05;
/// How far a brush reaches behind the faces it shows, since a sealed map is solid out to the end of the world.
const DEPTH: f64 = 64.0;
/// Brushes thinner than this try to reach deeper.
const THIN: f64 = 8.0;
/// Sides narrower than this are left out where the brush stays solid without them, and how far one is cut back otherwise.
const NARROW: f64 = 0.5;
/// Smallest overlap, in square units, that counts as a brush side showing a face.
const MIN_AREA: f64 = 0.5;
/// The key of sides cut by the import and not by the map.
const CUT: usize = usize::MAX;

#[derive(Clone)]
pub(crate) struct Side {
    pub(crate) normal: DVec3,
    pub(crate) dist: f64,
    key: usize,
    pub(super) winding: Vec<DVec3>,
}

pub(super) type Cell = Vec<Side>;

/// A tree to walk: the drawn one, whose leafs hold their contents, or a collision one, whose negative children are contents.
#[derive(Clone, Copy)]
pub(crate) struct Tree<'a> {
    pub(crate) planes: &'a [(DVec3, f64, usize)],
    pub(crate) nodes: &'a [Node],
    pub(crate) leafs: Option<&'a [i32]>,
    pub(crate) head: i32,
}

/// Where a walk ended: the node and which of its children, with that child's contents.
type Slot = (usize, i32);

impl<'a> Tree<'a> {
    pub(crate) fn drawn(bsp: &'a Bsp, head: i32) -> Self {
        Tree { planes: &bsp.planes, nodes: &bsp.nodes, leafs: Some(&bsp.leafs), head }
    }

    pub(crate) fn collision(bsp: &'a Bsp, head: i32) -> Self {
        Tree { planes: &bsp.planes, nodes: &bsp.clipnodes, leafs: None, head }
    }

    fn contents(&self, child: i32) -> i32 {
        self.leafs.map_or(child, |l| usize::try_from(-(child + 1)).ok().and_then(|i| l.get(i)).copied().unwrap_or(SOLID))
    }

    fn node(&self, at: i32) -> Option<(usize, &'a Node, (DVec3, f64, usize))> {
        let i = usize::try_from(at).ok()?;
        let node = self.nodes.get(i)?;
        Some((i, node, *self.planes.get(node.plane)?))
    }

    /// Errors unless every node hangs from one other, so walks end.
    pub(crate) fn check(&self) -> Result<(), String> {
        let mut seen = vec![false; self.nodes.len()];
        let mut stack = vec![self.head];
        while let Some(at) = stack.pop() {
            let Some((i, node, _)) = self.node(at) else { continue };
            if std::mem::replace(seen.get_mut(i).ok_or("a node lies outside the file")?, true) {
                return Err("the node tree runs in circles".into());
            }
            stack.extend(node.children);
        }
        Ok(())
    }

    /// The kinds of contents its leafs hold.
    pub(crate) fn contents_used(&self) -> BTreeSet<i32> {
        let mut out = BTreeSet::new();
        let mut stack = vec![self.head];
        while let Some(at) = stack.pop() {
            match self.node(at) {
                Some((_, node, _)) => stack.extend(node.children),
                None => drop(out.insert(self.contents(at))),
            }
        }
        out
    }

    pub(crate) fn contents_at(&self, p: DVec3) -> i32 {
        let mut at = self.head;
        while let Some((_, node, (n, d, _))) = self.node(at) {
            at = node.children[usize::from(n.dot(p) < d)];
        }
        self.contents(at)
    }

    /// The convex cell of each leaf that is not empty, within `bounds`.
    fn cells(&self, (lo, hi): Bounds, wanted: impl Fn(i32) -> bool) -> Vec<(Slot, Cell)> {
        let mut out = Vec::new();
        let mut stack = vec![(self.head, (CUT, 0), boxed(lo, hi))];
        while let Some((at, slot, cell)) = stack.pop() {
            let Some((i, node, (n, d, key))) = self.node(at) else {
                let contents = self.contents(at);
                if wanted(contents) {
                    out.push(((slot.0, contents), cell));
                }
                continue;
            };
            let mut push = |side: usize, cell: Cell| stack.push((node.children[side], (i * 2 + side, 0), cell));
            match reach(cell.iter().flat_map(|s| &s.winding), n, d) {
                (_, high) if high <= SLIVER => push(1, cell),
                (low, _) if low >= -SLIVER => push(0, cell),
                _ => {
                    let [front, back] = split(&cell, n, d, key);
                    push(0, front);
                    push(1, back);
                }
            }
        }
        out
    }

    /// The parts of a polygon in each leaf just past it towards `toward`.
    pub(super) fn cast(&self, polygon: Vec<DVec3>, toward: DVec3, mut found: impl FnMut(Slot, Vec<DVec3>)) {
        let mut stack = vec![(self.head, CUT, polygon)];
        while let Some((at, slot, polygon)) = stack.pop() {
            let Some((i, node, (n, d, _))) = self.node(at) else {
                found((slot, self.contents(at)), polygon);
                continue;
            };
            let mut push = |side: usize, p: Vec<DVec3>| stack.push((node.children[side], i * 2 + side, p));
            match reach(&polygon, n, d) {
                (low, high) if low >= -SLIVER && high <= SLIVER => push(usize::from(n.dot(toward) < 0.0), polygon),
                (_, high) if high <= SLIVER => push(1, polygon),
                (low, _) if low >= -SLIVER => push(0, polygon),
                _ => {
                    push(0, chop(&polygon, -n, -d));
                    push(1, chop(&polygon, n, d));
                }
            }
        }
    }

    /// Whether a box can touch a leaf that is `solid`; leafs near its corners count too.
    fn touches(&self, (lo, hi): Bounds, solid: &impl Fn(i32) -> bool) -> bool {
        let (middle, half) = ((lo + hi) / 2.0, (hi - lo) / 2.0);
        let mut stack = vec![self.head];
        while let Some(at) = stack.pop() {
            let Some((_, node, (n, d, _))) = self.node(at) else {
                if solid(self.contents(at)) {
                    return true;
                }
                continue;
            };
            let (away, wide) = (n.dot(middle) - d, n.abs().dot(half));
            stack.extend((away > -wide).then_some(node.children[0]));
            stack.extend((away < wide).then_some(node.children[1]));
        }
        false
    }

    /// Whether every part of the cell lies in leafs that pass.
    fn holds(&self, cell: Cell, pass: &impl Fn(i32) -> bool) -> bool {
        let mut stack = vec![(self.head, cell)];
        while let Some((at, cell)) = stack.pop() {
            let Some((_, node, (n, d, _))) = self.node(at) else {
                if !pass(self.contents(at)) {
                    return false;
                }
                continue;
            };
            match reach(cell.iter().flat_map(|s| &s.winding), n, d) {
                (_, high) if high <= SLIVER => stack.push((node.children[1], cell)),
                (low, _) if low >= -SLIVER => stack.push((node.children[0], cell)),
                _ => stack.extend(node.children.into_iter().zip(split(&cell, n, d, CUT))),
            }
        }
        true
    }
}

/// How far points reach behind and in front of the plane.
pub(super) fn reach<'p>(points: impl IntoIterator<Item = &'p DVec3>, n: DVec3, d: f64) -> (f64, f64) {
    points.into_iter().map(|p| n.dot(*p) - d).fold((f64::MAX, f64::MIN), |(lo, hi), v| (lo.min(v), hi.max(v)))
}

fn bounds<'p>(points: impl IntoIterator<Item = &'p DVec3>) -> Bounds {
    points.into_iter().fold((DVec3::MAX, DVec3::MIN), |(lo, hi), p| (lo.min(*p), hi.max(*p)))
}

fn touch(a: Bounds, b: Bounds, gap: f64) -> bool {
    a.0.cmple(b.1 + gap).all() && b.0.cmple(a.1 + gap).all()
}

fn box_planes(lo: DVec3, hi: DVec3) -> [(DVec3, f64); 6] {
    [(DVec3::X, hi.x), (DVec3::NEG_X, -lo.x), (DVec3::Y, hi.y), (DVec3::NEG_Y, -lo.y), (DVec3::Z, hi.z), (DVec3::NEG_Z, -lo.z)]
}

/// The cell these planes bound; of two that match, the map's own stays.
fn cell(planes: impl IntoIterator<Item = (DVec3, f64, usize)>) -> Cell {
    let mut own: Vec<(DVec3, f64, usize)> = Vec::new();
    let mut all: Vec<(DVec3, f64, usize)> = planes.into_iter().collect();
    all.sort_by_key(|p| p.2 == CUT);
    for p in all {
        if !own.iter().any(|o| (o.2 == p.2 && p.2 != CUT) || (o.0.dot(p.0) > 1.0 - 1e-9 && (o.1 - p.1).abs() < SLIVER)) {
            own.push(p);
        }
    }
    let flat: Vec<(DVec3, f64)> = own.iter().map(|p| (p.0, p.1)).collect();
    let sides = own.into_iter().zip(windings(&flat));
    sides.filter(|(_, w)| !w.is_empty()).map(|((normal, dist, key), winding)| Side { normal, dist, key, winding }).collect()
}

/// The cell with one side for each group that lies within a sliver, the map's own if there is one; the editor cannot close a brush with both.
pub(super) fn merged(mut cell: Cell) -> Cell {
    loop {
        let doubled = |a: &&Side| {
            let near = |b: &Side| matches!(reach(&a.winding, b.normal, b.dist), (low, high) if low > -SLIVER && high < SLIVER);
            cell.iter().any(|b| !std::ptr::eq(*a, b) && a.normal.dot(b.normal) > 1.0 - 1e-6 && near(b))
        };
        let Some(side) = cell.iter().filter(doubled).min_by_key(|s| s.key != CUT) else { return cell };
        let gone = (side.normal, side.dist);
        cell = self::cell(cell.iter().map(|s| (s.normal, s.dist, s.key)).filter(|s| (s.0, s.1) != gone));
    }
}

/// The part of the cell within a box.
fn within(cell: &[Side], (lo, hi): Bounds) -> Cell {
    self::cell(cell.iter().map(|s| (s.normal, s.dist, s.key)).chain(box_planes(lo, hi).map(|(n, d)| (n, d, CUT))))
}

pub(super) fn boxed(lo: DVec3, hi: DVec3) -> Cell {
    within(&[], (lo, hi))
}

/// The parts of the cell in front of and behind the plane.
pub(super) fn split(cell: &[Side], n: DVec3, d: f64, key: usize) -> [Cell; 2] {
    let mut cap = base_winding(n, d);
    for s in cell {
        cap = chop(&cap, s.normal, s.dist);
    }
    [(-n, -d, if key == CUT { CUT } else { key ^ 1 }), (n, d, key)].map(|(n, d, key)| {
        let kept = cell.iter().map(|s| Side { winding: chop(&s.winding, n, d), ..*s }).filter(|s| s.winding.len() >= 3);
        kept.chain((cap.len() >= 3).then(|| Side { normal: n, dist: d, key, winding: cap.clone() })).collect()
    })
}

/// The part of convex polygon `a` within convex polygon `b` of the same plane.
fn overlap(a: &[DVec3], b: &[DVec3], normal: DVec3) -> Vec<DVec3> {
    let middle = b.iter().sum::<DVec3>() / b.len().max(1) as f64;
    let mut out = a.to_vec();
    for (&p, &q) in b.iter().zip(b.iter().cycle().skip(1)) {
        let n = (q - p).cross(normal).normalize_or_zero();
        let n = if n.dot(middle - p) > 0.0 { -n } else { n };
        if n != DVec3::ZERO && out.len() >= 3 {
            out = chop(&out, n, n.dot(p));
        }
    }
    if out.len() >= 3 { out } else { Vec::new() }
}

/// A drawn polygon, or with no texture an open one nothing is drawn on, on a side of the cell it shows.
#[derive(Clone)]
struct Shown {
    key: usize,
    normal: DVec3,
    texture: Option<usize>,
    points: Vec<DVec3>,
    bounds: Bounds,
    area: f64,
}

impl Shown {
    fn new(key: usize, normal: DVec3, texture: Option<usize>, points: Vec<DVec3>) -> Option<Self> {
        let area = area(&points);
        (points.len() >= 3 && area >= MIN_AREA && width(&points) >= SLIVER).then(|| Shown { key, normal, texture, bounds: bounds(&points), area, points })
    }
}

/// A brush: each plane with the texture its side shows, if any.
pub(crate) struct Rebuilt {
    pub(crate) planes: Vec<(DVec3, f64)>,
    pub(crate) textures: Vec<Option<usize>>,
    pub(crate) contents: i32,
}

/// A drawn face as the rebuild needs it; faces with the same `texture` continue each other.
pub(crate) struct Drawn<'a> {
    pub(crate) key: usize,
    pub(crate) normal: DVec3,
    pub(crate) texture: usize,
    pub(crate) points: &'a [DVec3],
}

/// The brushes of the leafs `wanted` picks, and the drawn polygons that lie on none of them; brushes may reach into leafs `pass` allows.
pub(crate) fn rebuild(tree: Tree, room: Bounds, faces: &[Drawn], wanted: impl Fn(i32) -> bool, pass: impl Fn(i32) -> bool) -> Vec<Rebuilt> {
    let cells = tree.cells(room, &wanted);
    let slots: HashMap<usize, usize> = cells.iter().enumerate().map(|(i, ((slot, _), _))| (*slot, i)).collect();
    let mut shown: Vec<Vec<Shown>> = vec![Vec::new(); cells.len()];
    for f in faces {
        tree.cast(f.points.to_vec(), -f.normal, |(slot, contents), points| {
            if wanted(contents)
                && let Some(list) = slots.get(&slot).and_then(|i| shown.get_mut(*i))
            {
                list.extend(Shown::new(f.key, f.normal, Some(f.texture), points));
            }
        });
    }
    let mut pieces: Vec<(i32, Cell, Vec<Shown>)> = Vec::new();
    for (((_, contents), cell), mut shown) in cells.into_iter().zip(shown) {
        for side in cell.iter().filter(|s| s.key != CUT && !shown.iter().any(|f| f.key == s.key)).collect::<Vec<_>>() {
            tree.cast(side.winding.clone(), side.normal, |(_, contents), points| {
                if !pass(contents) {
                    shown.extend(Shown::new(side.key, side.normal, None, points));
                }
            });
        }
        if !shown.is_empty() {
            part(cell, shown, &mut |cell, shown| pieces.push((contents, cell, shown)));
        }
    }
    join(tree, room, pieces, &pass)
}

/// Cuts a cell until each of its sides shows one texture.
fn part(cell: Cell, shown: Vec<Shown>, done: &mut impl FnMut(Cell, Vec<Shown>)) {
    let mut stack = vec![(cell, shown)];
    while let Some((cell, shown)) = stack.pop() {
        let Some((n, d)) = cut(&shown) else {
            done(cell, shown);
            continue;
        };
        for (cell, (n, d)) in split(&cell, n, d, CUT).into_iter().zip([(-n, -d), (n, d)]) {
            let kept: Vec<Shown> = shown.iter().filter_map(|s| Shown::new(s.key, s.normal, s.texture, chop(&s.points, n, d))).collect();
            if !kept.is_empty() {
                stack.push((cell, kept));
            }
        }
    }
}

/// A plane through the edge that best parts two textures sharing a side.
fn cut(shown: &[Shown]) -> Option<(DVec3, f64)> {
    let mut sides: BTreeMap<usize, Vec<&Shown>> = BTreeMap::new();
    for s in shown {
        sides.entry(s.key).or_default().push(s);
    }
    let mixed = sides.into_values().find(|list| list.iter().any(|s| s.texture != list[0].texture))?;
    let mut best: Option<(f64, (DVec3, f64))> = None;
    for s in &mixed {
        for (&a, &b) in s.points.iter().zip(s.points.iter().cycle().skip(1)) {
            let n = (b - a).cross(s.normal).normalize_or_zero();
            let d = n.dot(a);
            if n == DVec3::ZERO {
                continue;
            }
            let (mut sides, mut cost) = ([0usize; 2], 0.0);
            // Textures wholly on one side of the cut need no more cuts between them.
            let mut textures: BTreeMap<Option<usize>, [bool; 2]> = BTreeMap::new();
            for o in &mixed {
                let (low, high) = reach(&o.points, n, d);
                let on = [low < -SLIVER, high > SLIVER];
                sides = [sides[0] + usize::from(on[0]), sides[1] + usize::from(on[1])];
                cost += f64::from(u8::from(on[0] && on[1]));
                let seen = textures.entry(o.texture).or_default();
                *seen = [seen[0] || on[0], seen[1] || on[1]];
            }
            if sides[0] == 0 || sides[1] == 0 {
                continue;
            }
            cost += textures.values().filter(|t| t[0] && t[1]).count() as f64 * 4.0;
            cost -= sides[0].min(sides[1]) as f64 / mixed.len() as f64;
            if best.is_none_or(|b| cost < b.0) {
                best = Some((cost, (n, d)));
            }
        }
    }
    best.map(|b| b.1)
}

struct Piece {
    contents: i32,
    cell: Cell,
    bounds: Bounds,
    shown: Vec<usize>,
}

/// The planes of either cell that hold both, within the room.
fn around(a: &Cell, b: &Cell, room: Bounds) -> Cell {
    let holds = |s: &&Side, c: &Cell| reach(c.iter().flat_map(|s| &s.winding), s.normal, s.dist).1 <= SLIVER;
    let both: Cell = a.iter().filter(|s| holds(s, b)).chain(b.iter().filter(|s| holds(s, a))).cloned().collect();
    within(&both, room)
}

/// Joins pieces into the fewest brushes found greedily, each solid throughout and showing one texture a side.
fn join(tree: Tree, room: Bounds, pieces: Vec<(i32, Cell, Vec<Shown>)>, pass: &impl Fn(i32) -> bool) -> Vec<Rebuilt> {
    let mut shown: Vec<Shown> = Vec::new();
    let mut on: HashMap<usize, Vec<usize>> = HashMap::new();
    let mut list: Vec<Piece> = Vec::with_capacity(pieces.len());
    for (contents, cell, own) in pieces {
        let (lo, hi) = bounds(own.iter().flat_map(|s| &s.points));
        let cell = within(&cell, (lo - DEPTH, hi + DEPTH));
        if cell.len() < 4 {
            continue;
        }
        let first = shown.len();
        for s in own {
            on.entry(s.key).or_default().push(shown.len());
            shown.push(s);
        }
        list.push(Piece { contents, bounds: bounds(cell.iter().flat_map(|s| &s.winding)), cell, shown: (first..shown.len()).collect() });
    }
    let steep = |s: &Shown| s.normal.z > WALL && s.normal.z < STANDABLE;
    // The texture of each side, or none when a side would show two, or with `covered` part of a face or one another brush shows.
    let textures = |cell: &Cell, covered: Option<&[bool]>| -> Option<Vec<Option<usize>>> {
        cell.iter()
            .map(|side| {
                let near = bounds(&side.winding);
                let mut texture = None;
                for (i, s) in on.get(&side.key).into_iter().flatten().filter_map(|i| Some((*i, shown.get(*i)?))) {
                    if (texture == Some(s.texture) && covered.is_none()) || !touch(near, s.bounds, 0.0) {
                        continue;
                    }
                    let shared = overlap(&s.points, &side.winding, side.normal);
                    if area(&shared) < MIN_AREA || width(&shared) < SLIVER {
                        continue;
                    }
                    let taken = |c: &[bool]| c.get(i) == Some(&true) || area(&shared) < s.area * 0.98;
                    if texture.is_some_and(|t| t != s.texture) || (s.texture.is_some() && !steep(s) && covered.is_some_and(taken)) {
                        return None;
                    }
                    texture = Some(s.texture);
                }
                Some(texture.flatten())
            })
            .collect()
    };
    let shows = |side: &Side| {
        let near = bounds(&side.winding);
        let mut faces = on.get(&side.key).into_iter().flatten().filter_map(|i| shown.get(*i)).filter(|s| touch(near, s.bounds, 0.0));
        faces.any(|s| area(&overlap(&s.points, &side.winding, side.normal)) >= MIN_AREA)
    };
    let mut order: Vec<usize> = (0..list.len()).collect();
    let weight = |i: &usize| -> (bool, f64) {
        let own = || list.get(*i).into_iter().flat_map(|p| &p.shown).filter_map(|s| shown.get(*s));
        (own().any(steep), own().map(|s| s.area).fold(0.0, f64::max))
    };
    order.sort_by(|a, b| {
        let (a, b) = (weight(a), weight(b));
        b.0.cmp(&a.0).then(b.1.total_cmp(&a.1))
    });
    let mut covered = vec![false; shown.len()];
    let mut out = Vec::new();
    for seed in order {
        let Some(piece) = list.get(seed) else { continue };
        let open = |p: &Piece, covered: &[bool]| p.shown.iter().any(|s| covered.get(*s) == Some(&false));
        if !open(piece, &covered) {
            continue;
        }
        let ramp = weight(&seed).0;
        let mut cell = piece.cell.clone();
        let mut near = piece.bounds;
        let mut joined = vec![seed];
        loop {
            let mut found: Vec<(f64, usize)> = list
                .iter()
                .enumerate()
                .filter(|(i, p)| p.contents == piece.contents && touch(near, p.bounds, 1.0) && !joined.contains(i) && open(p, &covered))
                .map(|(i, p)| {
                    let flush = |s: &Shown| cell.iter().any(|c| c.key == s.key);
                    (p.shown.iter().filter_map(|s| shown.get(*s)).filter(|s| flush(s)).map(|s| s.area).sum(), i)
                })
                .collect();
            found.sort_by(|a, b| b.0.total_cmp(&a.0));
            let before = joined.len();
            for (_, i) in found {
                let Some(other) = list.get(i) else { continue };
                if !between(&tree, &cell, &other.cell, pass) {
                    continue;
                }
                let both = around(&cell, &other.cell, room);
                if both.len() < 4 || textures(&both, (!ramp).then_some(&covered)).is_none() || !tree.holds(both.clone(), pass) {
                    continue;
                }
                near = bounds(both.iter().flat_map(|s| &s.winding));
                cell = both;
                joined.push(i);
            }
            if joined.len() == before {
                break;
            }
        }
        // Cutting back to what shows keeps the walls of a sealed map from filling the void around it.
        let mut seen = (DVec3::MAX, DVec3::MIN);
        for side in &cell {
            for &i in on.get(&side.key).into_iter().flatten() {
                let Some(s) = shown.get(i).filter(|s| touch(s.bounds, near, 0.0)) else { continue };
                let shared = overlap(&s.points, &side.winding, side.normal);
                if shared.is_empty() {
                    continue;
                }
                let (lo, hi) = bounds(&shared);
                seen = (seen.0.min(lo), seen.1.max(hi));
                if area(&shared) >= s.area * 0.98
                    && let Some(c) = covered.get_mut(i)
                {
                    *c = true;
                }
            }
        }
        for s in &piece.shown {
            if let Some(c) = covered.get_mut(*s) {
                *c = true;
            }
        }
        if seen.0.cmple(seen.1).all() {
            let near = (seen.0 - DEPTH, seen.1 + DEPTH);
            cell = within(&cell, near);
            // Compilers leave thin skins of solid behind a face where buried brushes meet; the brush goes on through them.
            // Physics engines refuse a brush with a side next to nothing wide, so one that has to stay is cut back.
            for side in cell.clone() {
                let thin = reach(cell.iter().flat_map(|s| &s.winding), side.normal, side.dist).0 > -THIN;
                if !(thin || width(&side.winding) < NARROW) || shows(&side) {
                    continue;
                }
                let rest: Cell = cell.iter().filter(|s| (s.normal, s.dist) != (side.normal, side.dist)).cloned().collect();
                let deeper = within(&rest, near);
                if deeper.len() >= 4 && textures(&deeper, None).is_some() && tree.holds(deeper.clone(), pass) {
                    cell = deeper;
                } else if width(&side.winding) < SLIVER {
                    let [_, blunt] = split(&cell, side.normal, side.dist - NARROW, side.key);
                    cell = if blunt.len() >= 4 { blunt } else { cell };
                }
            }
        }
        let one = merged(cell.clone());
        if textures(&one, None).is_some() {
            cell = one;
        }
        if cell.len() < 4 {
            continue;
        }
        let textures = textures(&cell, None).unwrap_or_else(|| vec![None; cell.len()]);
        out.push(Rebuilt { planes: cell.iter().map(|s| (s.normal, s.dist)).collect(), textures, contents: piece.contents });
    }
    out
}

/// A quick look at whether the space between two cells is solid, before the exact and slower one.
fn between(tree: &Tree, a: &Cell, b: &Cell, pass: &impl Fn(i32) -> bool) -> bool {
    let corners = |c: &Cell| -> Vec<DVec3> {
        let all: Vec<DVec3> = c.iter().flat_map(|s| s.winding.iter().copied()).collect();
        let middle = all.iter().sum::<DVec3>() / all.len().max(1) as f64;
        all.iter().step_by((all.len() / 10).max(1)).map(|p| *p + (middle - *p) * 0.02).collect()
    };
    let (a, b) = (corners(a), corners(b));
    a.iter().all(|p| b.iter().all(|q| [0.5, 0.25, 0.75].iter().all(|t| pass(tree.contents_at(p.lerp(*q, *t))))))
}

/// The planes of brushes only players bump into: what is solid in `hull`, whose solids are grown by the player's box, but not `drawn`.
pub(crate) fn clips(drawn: Tree, hull: Tree, room: Bounds, player: Bounds, solid: impl Fn(i32) -> bool) -> Vec<Vec<(DVec3, f64)>> {
    if hull.node(hull.head).is_none() {
        return Vec::new();
    }
    // Somewhere a player would stop at it without touching anything else.
    let blocks = |b: &Rebuilt| {
        windings(&b.planes).iter().zip(&b.planes).filter(|(w, _)| !w.is_empty()).any(|(w, (n, _))| {
            let middle = w.iter().sum::<DVec3>() / w.len() as f64;
            w.iter().flat_map(|p| [0.1, 0.5, 1.0].map(|t| p.lerp(middle, t))).any(|p| {
                let at = p - n * 2.0;
                !solid(hull.contents_at(p + n)) && !drawn.touches((at + player.0 + 0.5, at + player.1 - 0.5), &solid)
            })
        })
    };
    // Pushed into the solid around it, so it keeps a body once the player's size is off.
    let deepened = |b: Rebuilt| {
        let mut planes = b.planes;
        for i in 0..planes.len() {
            let Some(&(n, d)) = planes.get(i) else { continue };
            for share in [1.0, 0.75, 0.5, 0.25, 0.0] {
                if let Some(p) = planes.get_mut(i) {
                    p.1 = d + n.abs().dot(player.1 - player.0) * share;
                }
                if share > 0.0 && hull.holds(cell(planes.iter().map(|&(n, d)| (n, d, CUT))), &solid) {
                    break;
                }
            }
        }
        planes
    };
    let shrunk = |planes: &[(DVec3, f64)], gap: f64| cell(planes.iter().map(|&(n, d)| (n, d + (n * player.0).min(n * player.1).element_sum() - gap, CUT)));
    rebuild(hull, room, &[], &solid, &solid)
        .into_iter()
        .filter(blocks)
        .map(deepened)
        // A sharp edge grows past what a box can touch, and shrinks back into its own brush.
        .filter(|b| Some(shrunk(b, 1.0)).filter(|c| c.len() >= 4).is_some_and(|c| !drawn.holds(c, &solid)))
        .map(|b| merged(shrunk(&b, 0.0)).into_iter().map(|s| (s.normal, s.dist)).collect())
        .collect()
}

/// A brush the compiler listed, each side with the texture that covers most of it.
pub(crate) fn listed(brush: &ListedBrush, faces: &[Drawn]) -> Rebuilt {
    let textures = windings(&brush.planes)
        .iter()
        .zip(&brush.planes)
        .map(|(w, (n, d))| {
            let near = bounds(w);
            let mut shares: BTreeMap<usize, f64> = BTreeMap::new();
            for f in faces.iter().filter(|f| f.normal.dot(*n) > 1.0 - 1e-5) {
                if f.points.first().is_some_and(|p| (n.dot(*p) - d).abs() < SLIVER) && touch(near, bounds(f.points), 0.0) {
                    *shares.entry(f.texture).or_default() += area(&overlap(f.points, w, *n));
                }
            }
            shares.into_iter().filter(|s| s.1 >= MIN_AREA).max_by(|a, b| a.1.total_cmp(&b.1)).map(|s| s.0)
        })
        .collect();
    Rebuilt { planes: brush.planes.clone(), textures, contents: brush.contents }
}

/// Drawn faces with the same air or liquid on both sides, such as cobwebs, as brushes one unit thick.
pub(crate) fn sheets(tree: Tree, faces: &[Drawn]) -> Vec<Rebuilt> {
    let mut out = Vec::new();
    for f in faces {
        let (mut loose, mut backed) = (Vec::new(), false);
        tree.cast(f.points.to_vec(), -f.normal, |(_, contents), part| {
            // A liquid's surface parts it from the air.
            let middle = part.iter().sum::<DVec3>() / part.len().max(1) as f64;
            let hangs = contents != SOLID && contents != SKY && tree.contents_at(middle + f.normal * 0.5) == contents;
            if hangs { loose.push(part) } else { backed = true }
        });
        if !backed && !loose.is_empty() {
            loose = vec![f.points.to_vec()];
        }
        for part in loose.into_iter().filter(|p| area(p) >= MIN_AREA && width(p) >= SLIVER) {
            let middle = part.iter().sum::<DVec3>() / part.len() as f64;
            let dist = f.normal.dot(middle);
            let edges = part.iter().zip(part.iter().cycle().skip(1)).filter_map(|(a, b)| {
                let n = (*b - *a).cross(f.normal).normalize_or_zero();
                let n = if n.dot(middle - *a) > 0.0 { -n } else { n };
                (n != DVec3::ZERO).then_some((n, n.dot(*a), CUT))
            });
            let cell = merged(cell([(f.normal, dist, CUT), (-f.normal, 1.0 - dist, CUT)].into_iter().chain(edges)));
            if cell.len() >= 5 {
                let textures = cell.iter().map(|s| (s.normal == f.normal).then_some(f.texture)).collect();
                out.push(Rebuilt { planes: cell.iter().map(|s| (s.normal, s.dist)).collect(), textures, contents: EMPTY });
            }
        }
    }
    out
}
