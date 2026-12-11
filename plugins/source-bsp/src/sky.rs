//! The compiled map's sky faces and what each vis cluster sees past them, as SourceGD's `SourceWorld` builds its sky windows.
//! The math is single precision in SourceGD's order, so a leaf or row picked at a plane's edge is the one SourceGD picks.

use std::collections::{BTreeMap, HashMap};

use glam::Vec3;
use valve::u16_at;

use crate::bsp::{Bsp, DISP_VERTS, DISPINFO, EDGES, FACES, LEAFFACES, MODELS, SURFEDGES, TEXINFO, Tree, VERTEXES, VISIBILITY, cluster_count, pvs};
use crate::byte_reader::{f32_at, i16_at, i32_at, index, vec_at};
use crate::model::Place;
use crate::world::Map;

const SURF_SKY2D: i32 = 0x2;
const SURF_SKY: i32 = 0x4;
const SURF_NODRAW: i32 = 0x80;
const CONTENTS_SOLID: i32 = 0x1;
const VERT_NORMALS: usize = 30;
const VERT_NORMAL_INDICES: usize = 31;
const FACE_SIZE: usize = 56;
const TEXINFO_SIZE: usize = 72;
const DISPINFO_SIZE: usize = 176;
const DISP_VERT_SIZE: usize = 20;
/// SourceGD's `MAX_SKY_VIS_ROWS`; faces past it hide nothing.
const MAX_ROWS: usize = 16384;
/// Half the side of the box a static prop blocks a displacement's reach with.
const PROP_BLOCK: f32 = 64.0;

type Plane = (Vec3, f32);
type Box3 = (Vec3, Vec3);

struct Lumps<'a> {
    tree: &'a Tree,
    planes: Vec<Plane>,
    vertexes: Vec<Vec3>,
    edges: Vec<[usize; 2]>,
    surfedges: Vec<i32>,
    faces: &'a [[u8; FACE_SIZE]],
    /// Each texinfo's surface flags.
    flags: Vec<i32>,
    dispinfo: &'a [u8],
    disp_verts: &'a [u8],
}

impl Lumps<'_> {
    fn flags(&self, face: &[u8]) -> Option<i32> {
        usize::try_from(i16_at(face, 10)).ok().and_then(|t| self.flags.get(t)).copied()
    }

    fn plane(&self, face: &[u8]) -> Option<Plane> {
        self.planes.get(usize::from(u16_at(face, 0))).copied()
    }

    /// The face's outline; empty when an edge or vertex is missing.
    fn vertices(&self, face: &[u8]) -> Vec<Vec3> {
        let (first, count) = (index(i32_at(face, 4)), usize::try_from(i16_at(face, 8)).unwrap_or(0));
        let point = |k: usize| {
            let edge = *self.surfedges.get(first.checked_add(k)?)?;
            let [a, b] = *self.edges.get(index(edge.checked_abs()?))?;
            self.vertexes.get(if edge >= 0 { a } else { b }).copied()
        };
        (0..count).map(point).collect::<Option<Vec<Vec3>>>().unwrap_or_default()
    }

    /// A displacement's vertices, as SourceGD's `build_disp_surface` places them.
    fn disp_points(&self, face: &[u8]) -> Option<Vec<Vec3>> {
        let info = self.dispinfo.get(usize::try_from(i16_at(face, 12)).ok()?.checked_mul(DISPINFO_SIZE)?..)?.get(..DISPINFO_SIZE)?;
        self.flags(face)?;
        let power = u32::try_from(i32_at(info, 20)).ok().filter(|p| (2..=4).contains(p))?;
        let corners = self.vertices(face);
        if corners.len() != 4 {
            return None;
        }
        let start_at = vec_at(info, 0).as_vec3();
        let start = (0..4).min_by(|&a, &b| corners[a].distance_squared(start_at).total_cmp(&corners[b].distance_squared(start_at)))?;
        let corner = |k: usize| corners[(start + k) % 4];
        let lerp = |a: Vec3, b: Vec3, t: f32| a + (b - a) * t;
        let side = (1usize << power) + 1;
        let first = index(i32_at(info, 12));
        let step = 1.0 / (side - 1) as f32;
        let mut points = Vec::with_capacity(side * side);
        for i in 0..side {
            let (row0, row1) = (lerp(corner(0), corner(1), i as f32 * step), lerp(corner(3), corner(2), i as f32 * step));
            for j in 0..side {
                let vert = first.checked_add(i * side + j).and_then(|v| self.disp_verts.get(v.checked_mul(DISP_VERT_SIZE)?..)?.get(..DISP_VERT_SIZE));
                points.push(lerp(row0, row1, j as f32 * step) + vert.map_or(Vec3::ZERO, |v| vec_at(v, 0).as_vec3() * f32_at(v, 12) as f32));
            }
        }
        Some(points)
    }

    /// The leaf of the world model holding `p`.
    fn point_leaf(&self, p: Vec3) -> Option<usize> {
        let mut node = *self.tree.heads.first()?;
        for _ in 0..65536 {
            if node < 0 {
                return Some(index(-(node + 1)));
            }
            let &(plane, children) = self.tree.nodes.get(index(node))?;
            let &(normal, dist) = self.planes.get(plane)?;
            node = if normal.dot(p) - dist >= 0.0 { children[0] } else { children[1] };
        }
        None
    }

    /// The leaves of the world model a box touches.
    fn box_leaves(&self, (lo, hi): Box3) -> Vec<usize> {
        let (center, extent) = ((lo + hi) * 0.5, (hi - lo) * 0.5);
        let mut leaves = Vec::new();
        let mut stack: Vec<i32> = self.tree.heads.first().copied().into_iter().collect();
        while let Some(node) = stack.pop().filter(|_| stack.len() < 65535) {
            if node < 0 {
                leaves.push(index(-(node + 1)));
                continue;
            }
            let Some(&(plane, [front, back])) = self.tree.nodes.get(index(node)) else { continue };
            let Some(&(normal, dist)) = self.planes.get(plane) else { continue };
            let distance = normal.dot(center) - dist;
            let radius = normal.x.abs() * extent.x + normal.y.abs() * extent.y + normal.z.abs() * extent.z;
            if distance > -radius {
                stack.push(front);
            }
            if distance < radius {
                stack.push(back);
            }
        }
        leaves
    }
}

fn bounds(points: &[Vec3]) -> Box3 {
    points.iter().fold((Vec3::MAX, Vec3::MIN), |(lo, hi), p| (lo.min(*p), hi.max(*p)))
}

struct Disp {
    face: usize,
    bounds: Box3,
    points: Vec<Vec3>,
}

/// Depth behind a sky face of the deepest displacement past `depth`, which the engine draws whole once a leaf it touches is visible.
fn disp_reach(face: &[Vec3], (n, dist): Plane, depth: f32, disps: &[Disp]) -> (f32, Option<usize>) {
    let (lo, hi) = bounds(face);
    let (lo, hi) = (lo - Vec3::ONE, hi + Vec3::ONE);
    let mut reach = depth;
    let mut deepest = None;
    for (d, disp) in disps.iter().enumerate() {
        let (disp_lo, disp_hi) = disp.bounds;
        let apart = (0..3).any(|i| n[i].abs() < 0.1 && (disp_hi[i] < lo[i] || disp_lo[i] > hi[i]));
        let deep = Vec3::select(n.cmpgt(Vec3::ZERO), disp_lo, disp_hi);
        if apart || dist - n.dot(deep) <= reach {
            continue;
        }
        for p in &disp.points {
            let behind = dist - n.dot(*p);
            let on_plane = *p + n * behind;
            if behind > reach && on_plane.cmpge(lo).all() && on_plane.cmple(hi).all() {
                reach = behind;
                deepest = Some(d);
            }
        }
    }
    (if deepest.is_some() { reach + 1.0 } else { 0.0 }, deepest)
}

/// Anything else seen through the face within the reach would show, so it stops at the nearest drawn face or prop up to 45 degrees off it.
fn clamp_reach(face: &[Vec3], (n, dist): Plane, depth: f32, reach: f32, blockers: &[Box3]) -> f32 {
    let (lo, hi) = bounds(face);
    let mut clamped = reach;
    for (box_lo, box_hi) in blockers {
        let apart = (0..3).any(|i| n[i].abs() < 0.1 && (box_hi[i] < lo[i] - reach || box_lo[i] > hi[i] + reach));
        let front = n.cmpgt(Vec3::ZERO);
        let (near, far) = (Vec3::select(front, *box_hi, *box_lo), Vec3::select(front, *box_lo, *box_hi));
        if !apart && dist - n.dot(far) > depth {
            clamped = clamped.min((dist - n.dot(near)).max(depth));
        }
    }
    clamped
}

/// One row of the vis picture: the cluster past a sky face, and those its deepest displacement touches.
struct Row {
    behind: i32,
    disp_clusters: Vec<i32>,
}

/// The sky of a compiled map, in the layout `docs/mcsky-format.md` gives; `None` for a map with no sky face outside its 3D skybox.
pub(crate) fn sky(bsp: &Bsp, tree: &Tree, map: &Map, skybox: &[bool], props: &[Place]) -> Result<Option<Vec<u8>>, String> {
    let (faces, texinfo, dispinfo, disp_verts) = (bsp.lump(FACES)?, bsp.lump(TEXINFO)?, bsp.lump(DISPINFO)?, bsp.lump(DISP_VERTS)?);
    let lumps = Lumps {
        tree,
        planes: map.planes.iter().map(|(n, d)| (n.as_vec3(), *d as f32)).collect(),
        vertexes: bsp.lump(VERTEXES)?.as_chunks::<12>().0.iter().map(|r| vec_at(r, 0).as_vec3()).collect(),
        edges: bsp.lump(EDGES)?.as_chunks::<4>().0.iter().map(|r| [usize::from(u16_at(r, 0)), usize::from(u16_at(r, 2))]).collect(),
        surfedges: bsp.lump(SURFEDGES)?.as_chunks::<4>().0.iter().map(|r| i32_at(r, 0)).collect(),
        faces: faces.as_chunks::<FACE_SIZE>().0,
        flags: texinfo.as_chunks::<TEXINFO_SIZE>().0.iter().map(|r| i32_at(r, 64)).collect(),
        dispinfo: &dispinfo,
        disp_verts: &disp_verts,
    };
    let is_sky = |flags: i32| flags & (SURF_SKY | SURF_SKY2D) != 0;
    let model = bsp.lump(MODELS)?;
    let (first, count) = (index(i32_at(&model, 40)), index(i32_at(&model, 44)));
    let world = lumps.faces.iter().enumerate().skip(first).take(count);
    if model.len() < 48 || !world.clone().any(|(_, f)| lumps.flags(f).is_some_and(is_sky)) {
        return Ok(None);
    }

    let in_skybox = |leaf: usize| skybox.get(leaf).copied().unwrap_or(false);
    let mut skybox_face = vec![false; lumps.faces.len()];
    let leaffaces = bsp.lump(LEAFFACES)?;
    let leaffaces = leaffaces.as_chunks::<2>().0;
    for (_, leaf) in tree.leafs.iter().enumerate().filter(|(i, _)| in_skybox(*i)) {
        for face in leaffaces.iter().skip(leaf.faces.0).take(leaf.faces.1) {
            if let Some(f) = skybox_face.get_mut(usize::from(u16::from_le_bytes(*face))) {
                *f = true;
            }
        }
    }
    // Displacements are not in the leaf faces; the engine links them to the leaves their bounds touch.
    let disp_points: Vec<Option<Vec<Vec3>>> = lumps.faces.iter().map(|f| lumps.disp_points(f).filter(|p| !p.is_empty())).collect();
    for (face, points) in skybox_face.iter_mut().zip(&disp_points) {
        if points.as_deref().is_some_and(|p| lumps.box_leaves(bounds(p)).into_iter().any(in_skybox)) {
            *face = true;
        }
    }
    let in_skybox_face = |face: usize| skybox_face.get(face).copied().unwrap_or(false);

    let mut plane_brushes: HashMap<usize, Vec<usize>> = HashMap::new();
    for (b, &(first, count)) in map.brushes.iter().enumerate() {
        for &(plane, texinfo, bevel) in map.sides.iter().skip(first).take(count) {
            if !bevel && usize::try_from(texinfo).ok().and_then(|t| lumps.flags.get(t)).is_some_and(|f| is_sky(*f)) {
                plane_brushes.entry(plane).or_default().push(b);
            }
        }
    }

    // VRAD's normal of each face corner, which SourceGD's sky faces carry; a map without them falls back to the face's plane.
    let (vert_normals, normal_indices) = (bsp.lump(VERT_NORMALS)?, bsp.lump(VERT_NORMAL_INDICES)?);
    let (vert_normals, normal_indices) = (vert_normals.as_chunks::<12>().0, normal_indices.as_chunks::<2>().0);
    let corners = |f: &[u8; FACE_SIZE]| usize::try_from(i16_at(f, 8)).unwrap_or(0);
    let first_normal: Vec<usize> = lumps.faces.iter().scan(0usize, |at, f| Some(std::mem::replace(at, at.saturating_add(corners(f))))).collect();
    let corner_normal = |face: usize, corner: usize| {
        let at = first_normal.get(face)?.checked_add(corner)?;
        vert_normals.get(usize::from(u16::from_le_bytes(*normal_indices.get(at)?))).map(|n| vec_at(n, 0).as_vec3())
    };

    let vis = bsp.lump(VISIBILITY)?;
    let clusters = cluster_count(&vis);
    // Source hides what is past an undrawn sky face only through the PVS, so this is its brush's depth and the open cluster past it.
    let depth_of = |face: &[u8], vertices: &[Vec3]| -> (f32, i32) {
        let Some((normal, _)) = lumps.plane(face).filter(|_| !vertices.is_empty()) else { return (0.0, -1) };
        let center = vertices.iter().sum::<Vec3>() / vertices.len() as f32;
        let plane = usize::from(u16_at(face, 0));
        let exit = |&brush: &usize| {
            let &(first, count) = map.brushes.get(brush)?;
            let mut exit = f32::MAX;
            for &(side, _, bevel) in map.sides.iter().skip(first).take(count) {
                let Some(&(n, d)) = lumps.planes.get(side).filter(|_| !bevel && side != plane) else { continue };
                let dist = n.dot(center) - d;
                if dist > 0.5 {
                    return None;
                }
                let along = n.dot(normal);
                if along < -1e-4 {
                    exit = exit.min(dist / along);
                }
            }
            (exit < f32::MAX).then_some(exit)
        };
        let thickness = plane_brushes.get(&plane).and_then(|owners| owners.iter().find_map(exit)).unwrap_or(0.0);
        let behind = lumps.point_leaf(center - normal * (thickness + 2.0)).and_then(|l| tree.leafs.get(l));
        let Some(behind) = behind.filter(|l| l.contents & CONTENTS_SOLID == 0) else { return (thickness, -1) };
        let cluster = i32::from(behind.cluster);
        // Without vis the engine draws every leaf, so nothing past the face is hidden.
        (if cluster < 0 || clusters == 0 { -1.0 } else { thickness }, cluster)
    };

    let mut disps: Option<(Vec<Disp>, Vec<Box3>)> = None;
    let mut rows: Vec<Row> = Vec::new();
    let mut lookup: BTreeMap<(i32, Option<usize>), usize> = BTreeMap::new();
    let mut out = b"MCSK".to_vec();
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    let mut written = 0u32;
    for (fi, face) in world {
        let Some(flags) = lumps.flags(face).filter(|f| is_sky(*f) && !in_skybox_face(fi)) else { continue };
        let vertices = lumps.vertices(face);
        let (mut depth, behind) = depth_of(face, &vertices);
        let (mut row, mut reach) = (-1i32, 0.0);
        if let Some(plane) = lumps.plane(face).filter(|_| depth >= 0.0) {
            let (world_disps, blockers) = disps.get_or_insert_with(|| {
                let outside = disp_points.iter().enumerate().filter(|(di, _)| !in_skybox_face(*di));
                let world_disps = outside.filter_map(|(face, p)| p.as_ref().map(|p| Disp { face, bounds: bounds(p), points: p.clone() })).collect();
                let drawn = |(bi, other): (usize, &[u8; FACE_SIZE])| {
                    let hidden = lumps.flags(other).is_none_or(|f| f & (SURF_SKY | SURF_SKY2D | SURF_NODRAW) != 0);
                    let outline = Some(lumps.vertices(other)).filter(|v| i16_at(other, 12) < 0 && !hidden && !in_skybox_face(bi) && !v.is_empty());
                    outline.map(|v| bounds(&v))
                };
                let mut blockers: Vec<Box3> = lumps.faces.iter().enumerate().filter_map(drawn).collect();
                let outside = props.iter().filter(|(_, leaves)| !leaves.iter().any(|l| in_skybox(*l)));
                blockers.extend(outside.map(|(origin, _)| (origin.as_vec3() - PROP_BLOCK, origin.as_vec3() + PROP_BLOCK)));
                (world_disps, blockers)
            });
            let mut deepest = None;
            if !vertices.is_empty() {
                (reach, deepest) = disp_reach(&vertices, plane, depth, world_disps);
                if deepest.is_some() {
                    reach = clamp_reach(&vertices, plane, depth, reach, blockers);
                    deepest = deepest.filter(|_| reach > depth);
                }
            }
            let deepest = deepest.and_then(|d| world_disps.get(d));
            if behind >= 0 || deepest.is_some() {
                let key = (behind, deepest.map(|d| d.face));
                if !lookup.contains_key(&key) && rows.len() < MAX_ROWS {
                    let touched = deepest.map(|d| lumps.box_leaves(d.bounds)).unwrap_or_default();
                    let open = touched.iter().filter_map(|l| tree.leafs.get(*l)).filter(|l| l.contents & CONTENTS_SOLID == 0 && l.cluster >= 0);
                    lookup.insert(key, rows.len());
                    rows.push(Row { behind, disp_clusters: open.map(|l| i32::from(l.cluster)).collect() });
                }
                match lookup.get(&key) {
                    Some(&found) => row = found as i32,
                    None => depth = -1.0,
                }
            }
        }
        // A sky face that is a displacement has no flat outline to draw.
        let Some((normal, _)) = lumps.plane(face).filter(|_| i16_at(face, 12) < 0 && vertices.len() >= 3) else { continue };
        out.extend_from_slice(&(if flags & SURF_SKY2D != 0 { 2u32 } else { 1 }).to_le_bytes());
        [if depth < 0.0 { -1.0 } else { depth }, reach].iter().for_each(|v| out.extend_from_slice(&v.to_le_bytes()));
        out.extend_from_slice(&row.to_le_bytes());
        out.extend_from_slice(&(vertices.len() as u32).to_le_bytes());
        for (corner, point) in vertices.iter().enumerate() {
            let floats = point.to_array().into_iter().chain(corner_normal(fi, corner).unwrap_or(normal).to_array());
            floats.for_each(|v| out.extend_from_slice(&v.to_le_bytes()));
        }
        written += 1;
    }
    if written == 0 {
        return Ok(None);
    }
    if let Some(count) = out.get_mut(8..12) {
        count.copy_from_slice(&written.to_le_bytes());
    }

    // One row per sky face lookup: red bits for the view clusters that see past the face, green for those that see its deepest displacement.
    let width = if rows.is_empty() { 0 } else { clusters.div_ceil(8) };
    let mut picture = vec![0u8; width * rows.len() * 2];
    for view in 0..if width > 0 { clusters } else { 0 } {
        let seen = pvs(&vis, view as i32);
        let sees = |cluster: i32| usize::try_from(cluster).ok().is_some_and(|c| seen.get(c / 8).is_some_and(|b| b & (1 << (c % 8)) != 0));
        let bit = 1u8 << (view % 8);
        for (r, row) in rows.iter().enumerate() {
            let at = (r * width + view / 8) * 2;
            if let Some(red) = picture.get_mut(at).filter(|_| sees(row.behind)) {
                *red |= bit;
            }
            if let Some(green) = picture.get_mut(at + 1).filter(|_| row.disp_clusters.iter().any(|c| sees(*c))) {
                *green |= bit;
            }
        }
    }
    out.extend_from_slice(&(width as u32).to_le_bytes());
    out.extend_from_slice(&(if width > 0 { rows.len() as u32 } else { 0 }).to_le_bytes());
    out.extend_from_slice(&picture);
    // The world's node tree, for finding the cluster a camera is in.
    let (nodes, leafs) = if width > 0 { (tree.nodes.as_slice(), tree.leafs.as_slice()) } else { (&[][..], &[][..]) };
    out.extend_from_slice(&tree.heads.first().copied().unwrap_or(-1).to_le_bytes());
    out.extend_from_slice(&(nodes.len() as u32).to_le_bytes());
    for &(plane, children) in nodes {
        let (normal, dist) = lumps.planes.get(plane).copied().unwrap_or((Vec3::ZERO, 0.0));
        normal.to_array().into_iter().chain([dist]).for_each(|v| out.extend_from_slice(&v.to_le_bytes()));
        children.iter().for_each(|c| out.extend_from_slice(&c.to_le_bytes()));
    }
    out.extend_from_slice(&(leafs.len() as u32).to_le_bytes());
    leafs.iter().for_each(|l| out.extend_from_slice(&i32::from(l.cluster).to_le_bytes()));
    // Every cluster's PVS, so a sky face hides exactly what Source would not draw behind it.
    let seers = if width > 0 && clusters <= MAX_ROWS { clusters } else { 0 };
    out.extend_from_slice(&(seers as u32).to_le_bytes());
    for view in 0..seers {
        let mut seen = pvs(&vis, view as i32);
        seen.resize(clusters.div_ceil(8), 0);
        out.extend_from_slice(&seen);
    }
    Ok(Some(out))
}
