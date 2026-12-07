//! VRAD's lightmaps, packed for MapCraft's baker to read in `mapcraft_light::vrad`.

use glam::DVec3;
use valve::u16_at;

use crate::bsp::{Bsp, DISPINFO, EDGES, FACES, SURFEDGES, TEXINFO, VERTEXES};
use crate::byte_reader::{f32_at, i16_at, i32_at, index, vec_at};

const LIGHTING: usize = 8;
const LIGHTING_HDR: usize = 53;
const WORLDLIGHTS_HDR: usize = 54;
const FACES_HDR: usize = 58;
const FACE_SIZE: usize = 56;
const TEXINFO_SIZE: usize = 72;
const DISPINFO_SIZE: usize = 176;
const SURF_UNLIT: i32 = 0x2 | 0x4 | 0x80 | 0x400;

/// Every lit face's plane, luxel mapping, outline and style 0 luxels, in the layout `mapcraft_light::vrad` documents.
pub(crate) fn lighting(bsp: &Bsp, planes: &[(DVec3, f64)]) -> Result<Vec<u8>, String> {
    // HDR wherever the map has it, as Source's Map_CheckForHDR picks.
    let hdr = bsp.lump_size(LIGHTING_HDR) > 0 && bsp.lump_size(WORLDLIGHTS_HDR) > 0;
    let hdr = hdr || bsp.lump_size(LIGHTING) == 0;
    let lighting = bsp.lump(if hdr { LIGHTING_HDR } else { LIGHTING })?;
    // The HDR lump's offsets are in the HDR copy of the faces; the plain faces point into the LDR lump.
    let faces_lump = if hdr && bsp.lump_size(FACES_HDR) > 0 { FACES_HDR } else { FACES };
    let vertexes: Vec<DVec3> = bsp.lump(VERTEXES)?.as_chunks::<12>().0.iter().map(|r| vec_at(r, 0)).collect();
    let edges: Vec<[u16; 2]> = bsp.lump(EDGES)?.as_chunks::<4>().0.iter().map(|r| [u16_at(r, 0), u16_at(r, 2)]).collect();
    let surfedges: Vec<i32> = bsp.lump(SURFEDGES)?.as_chunks::<4>().0.iter().map(|r| i32_at(r, 0)).collect();
    let texinfo = bsp.lump(TEXINFO)?;
    let dispinfo = bsp.lump(DISPINFO)?;
    let mut faces = Vec::new();
    let mut count = 0u32;
    for face in bsp.lump(faces_lump)?.as_chunks::<FACE_SIZE>().0 {
        let Some(info) = usize::try_from(i16_at(face, 10)).ok().and_then(|t| texinfo.get(t * TEXINFO_SIZE..)?.get(..TEXINFO_SIZE)) else { continue };
        let (light, w, h) = (i32_at(face, 20), i32_at(face, 36) + 1, i32_at(face, 40) + 1);
        if i32_at(info, 64) & SURF_UNLIT != 0 || light < 0 || w <= 0 || h <= 0 || face.get(16) == Some(&255) {
            continue;
        }
        let (w, h) = (index(w), index(h));
        let Some(luxels) = lighting.get(index(light)..).and_then(|l| l.get(..w * h * 4)) else { continue };
        let Some(&(normal, dist)) = planes.get(usize::from(u16_at(face, 0))) else { continue };
        let (first, edge_count) = (index(i32_at(face, 4)), index(i32::from(i16_at(face, 8))));
        let points: Option<Vec<DVec3>> = (0..edge_count)
            .map(|k| {
                let edge = *surfedges.get(first.checked_add(k)?)?;
                let [a, b] = *edges.get(index(edge.checked_abs()?))?;
                vertexes.get(usize::from(if edge >= 0 { a } else { b })).copied()
            })
            .collect();
        let Some(mut points) = points.filter(|p| p.len() >= 3) else { continue };
        let mins = [f64::from(i32_at(face, 28)), f64::from(i32_at(face, 32))];
        let rows = if let Ok(disp) = usize::try_from(i16_at(face, 12)) {
            // A displacement's luxels spread evenly over its base quad from the start corner, so its outline starts there and it has no rows.
            let Some(start) = dispinfo.get(disp * DISPINFO_SIZE..).filter(|i| i.len() >= 12 && points.len() == 4).map(|i| vec_at(i, 0)) else { continue };
            let first = (0..4).min_by(|&a, &b| points[a].distance_squared(start).total_cmp(&points[b].distance_squared(start))).unwrap_or(0);
            points.rotate_left(first);
            [[0.0; 4]; 2]
        } else {
            [0usize, 1].map(|r| {
                let v = |k: usize| f32_at(info, 32 + r * 16 + k * 4);
                [v(0), v(1), v(2), v(3) - mins[r]]
            })
        };
        let mut put = |v: f64| faces.extend_from_slice(&(v as f32).to_le_bytes());
        normal.to_array().into_iter().chain([dist]).chain(rows.into_iter().flatten()).for_each(&mut put);
        for v in [w, h, points.len()] {
            faces.extend_from_slice(&(v as u32).to_le_bytes());
        }
        points.iter().flat_map(|p| p.to_array()).for_each(|v| faces.extend_from_slice(&(v as f32).to_le_bytes()));
        faces.extend_from_slice(luxels);
        count += 1;
    }
    let mut out = b"MCVR".to_vec();
    out.extend_from_slice(&1u32.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend(faces);
    Ok(out)
}
