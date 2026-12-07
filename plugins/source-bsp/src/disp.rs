//! Displacements as thin brushes whose top face carries the grid, the way Hammer keeps them; VBSP drops the brush itself.

use glam::{DMat3, DVec3};
use valve::u16_at;

use crate::bsp::{Bsp, DISP_VERTS, DISPINFO, EDGES, FACES, NODRAW, SURFEDGES, Texinfo, VERTEXES};
use crate::byte_reader::{f32_at, i16_at, i32_at, index, vec_at};
use crate::mapcraft::plugin::types::{Brush, Displacement, Face};
use crate::world::{Bounds, MASK_PLAYERSOLID, plane_points, tex_axis, v3};

/// How far the brush under a displaced face reaches behind it.
const THICKNESS: f64 = 8.0;
const FACE_SIZE: usize = 56;
const DISPINFO_SIZE: usize = 176;
const DISP_VERT_SIZE: usize = 20;
/// Set in a displacement's minimum tessellation when the rest of it holds flags.
const FLAGS_MAGIC: i32 = i32::MIN;
/// The flag Hammer's "No Hull Collision" sets: players pass through the surface.
const NO_HULL: i32 = 0x4;

#[derive(Default)]
pub(crate) struct Disps {
    pub(crate) brushes: Vec<(Brush, Bounds)>,
    pub(crate) skipped: usize,
    /// Grids with vertices moved along the face as well as off it.
    pub(crate) sideways: usize,
}

struct Lumps<'a> {
    planes: &'a [(DVec3, f64)],
    texinfos: &'a [Texinfo],
    vertexes: Vec<DVec3>,
    edges: Vec<[usize; 2]>,
    surfedges: Vec<i32>,
    infos: &'a [u8],
    verts: &'a [u8],
}

pub(crate) fn displacements(bsp: &Bsp, planes: &[(DVec3, f64)], texinfos: &[Texinfo]) -> Result<Disps, String> {
    let infos = bsp.lump(DISPINFO)?;
    let verts = bsp.lump(DISP_VERTS)?;
    let lumps = Lumps {
        planes,
        texinfos,
        vertexes: bsp.lump(VERTEXES)?.as_chunks::<12>().0.iter().map(|r| vec_at(r, 0)).collect(),
        edges: bsp.lump(EDGES)?.as_chunks::<4>().0.iter().map(|r| [usize::from(u16_at(r, 0)), usize::from(u16_at(r, 2))]).collect(),
        surfedges: bsp.lump(SURFEDGES)?.as_chunks::<4>().0.iter().map(|r| i32_at(r, 0)).collect(),
        infos: &infos,
        verts: &verts,
    };
    let mut out = Disps::default();
    for face in bsp.lump(FACES)?.as_chunks::<FACE_SIZE>().0 {
        let Ok(disp) = usize::try_from(i16_at(face, 12)) else { continue };
        match lumps.brush(face, disp) {
            Some((brush, bounds, sideways)) => {
                out.brushes.push((brush, bounds));
                out.sideways += usize::from(sideways);
            }
            None => out.skipped += 1,
        }
    }
    Ok(out)
}

impl Lumps<'_> {
    fn corners(&self, face: &[u8]) -> Option<[DVec3; 4]> {
        let (first, count) = (index(i32_at(face, 4)), i16_at(face, 8));
        if count != 4 {
            return None;
        }
        let mut corners = [DVec3::ZERO; 4];
        for (k, corner) in corners.iter_mut().enumerate() {
            let edge = *self.surfedges.get(first.checked_add(k)?)?;
            let [a, b] = *self.edges.get(index(edge.checked_abs()?))?;
            *corner = *self.vertexes.get(if edge >= 0 { a } else { b })?;
        }
        Some(corners)
    }

    /// The brush, its bounds with the grid, and whether any vertex moved sideways.
    fn brush(&self, face: &[u8], disp: usize) -> Option<(Brush, Bounds, bool)> {
        let corners = self.corners(face)?;
        let &(normal, _) = self.planes.get(usize::from(u16_at(face, 0)))?;
        let info = self.infos.get(disp.checked_mul(DISPINFO_SIZE)?..)?.get(..DISPINFO_SIZE)?;
        let power = u32::try_from(i32_at(info, 20)).ok().filter(|p| (2..=4).contains(p))?;
        let n = (1usize << power) + 1;
        let start = index(i32_at(info, 12)).checked_mul(DISP_VERT_SIZE)?;
        let verts = self.verts.get(start..)?.get(..n * n * DISP_VERT_SIZE)?.as_chunks::<DISP_VERT_SIZE>().0;
        let start_at = vec_at(info, 0);
        let first = (0..4).min_by(|&a, &b| corners[a].distance_squared(start_at).total_cmp(&corners[b].distance_squared(start_at)))?;
        let corner = |k: usize| corners[(first + k) % 4];
        // Source runs each row toward the face's fourth corner, MapCraft toward the next one counter-clockwise from outside.
        let flip = (corner(3) - corner(0)).cross(corner(1) - corner(0)).dot(normal) <= 0.0;
        let verts: Vec<&[u8; DISP_VERT_SIZE]> = (0..n * n).filter_map(|k| verts.get(if flip { (k % n) * n + k / n } else { k })).collect();
        let offsets: Vec<DVec3> = verts.iter().map(|v| vec_at(*v, 0) * f32_at(*v, 12)).collect();
        let heights: Vec<f64> = offsets.iter().map(|o| o.dot(normal)).collect();
        let moves: Vec<DVec3> = offsets.iter().zip(&heights).map(|(o, h)| *o - normal * *h).collect();
        let sideways = moves.iter().any(|m| m.length_squared() > 0.01 * 0.01);
        let blend = verts.iter().map(|v| (f32_at(*v, 16) / 255.0).clamp(0.0, 1.0)).collect();

        let lo = heights.iter().copied().fold(0.0, f64::min);
        let hi = heights.iter().copied().fold(0.0, f64::max);
        let bounds =
            corners.iter().flat_map(|&c| [c + normal * (lo - THICKNESS), c + normal * hi]).fold((DVec3::MAX, DVec3::MIN), |(a, b), p| (a.min(p), b.max(p)));

        let center = corners.iter().sum::<DVec3>() / 4.0;
        let plain = |normal: DVec3, at: DVec3| {
            let [a, b, c] = plane_points(normal, at).map(v3);
            Face { points: (a, b, c), material: NODRAW.into(), uv: None, attrs: Vec::new(), disp: None }
        };
        let texinfo = usize::try_from(i16_at(face, 10)).ok().and_then(|t| self.texinfos.get(t));
        let at = |axis| tex_axis(DMat3::IDENTITY, DVec3::ZERO, axis);
        let start = v3(start_at);
        let (tessellation, contents) = (i32_at(info, 24), i32_at(info, 32));
        let flags = if tessellation & FLAGS_MAGIC != 0 { tessellation & !FLAGS_MAGIC } else { 0 };
        let solid = contents & MASK_PLAYERSOLID != 0 && flags & NO_HULL == 0;
        let top = Face {
            material: texinfo.map_or(NODRAW, |t| t.material.as_str()).to_string(),
            uv: texinfo.and_then(|t| at(t.s).zip(at(t.t))),
            attrs: if solid { Vec::new() } else { vec![("collision".into(), "none".into())] },
            disp: Some(Displacement {
                power,
                corners: (start, start, start, start),
                heights,
                blend,
                offsets: if sideways { moves.into_iter().map(v3).collect() } else { Vec::new() },
                blend_material: None,
            }),
            ..plain(normal, center)
        };
        let mut faces = vec![top, plain(-normal, center - normal * THICKNESS)];
        for (&a, &b) in corners.iter().zip(corners.iter().cycle().skip(1)) {
            let side = (b - a).cross(normal).normalize_or_zero();
            if side == DVec3::ZERO {
                return None;
            }
            faces.push(plain(if side.dot(center - a) > 0.0 { -side } else { side }, a));
        }
        Some((Brush::Faces(faces), bounds, sideways))
    }
}
