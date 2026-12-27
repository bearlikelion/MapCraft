//! Quake's lightmaps, packed for MapCraft's baker to read in `mapcraft_light::vrad`.

use glam::DVec3;

use super::bsp::{Bsp, Face};
use crate::byte_reader::index;
use crate::light::exp32;

/// World units per luxel in the steps of a face's texture.
const LUXEL: f64 = 16.0;

/// How a face is lit.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Glow {
    /// By its lightmap, black without one.
    Lightmap,
    /// Always at its texture's own brightness, as liquids and maps without light are.
    Full,
    /// Not drawn, or part of the sky.
    None,
}

/// Quake shows a texture times twice its lightmap in screen space; the port's gain of 2 is taken off here.
fn shown(byte: u8) -> f64 {
    (f64::from(byte) / 127.5).powf(2.2) / 2.0
}

/// A face's first luxel in texels, and its luxel count, across and down.
pub(crate) fn extents(bsp: &Bsp, face: &Face) -> Option<([f64; 2], [usize; 2])> {
    let axes = &bsp.texinfos.get(face.texinfo)?.axes;
    let mut mins = [0.0; 2];
    let mut size = [0; 2];
    for ((min, size), (v, w)) in mins.iter_mut().zip(&mut size).zip(axes) {
        let (lo, hi) = face.points.iter().map(|p| p.dot(*v) + w).fold((f64::MAX, f64::MIN), |(lo, hi), t| (lo.min(t), hi.max(t)));
        *min = (lo / LUXEL).floor() * LUXEL;
        *size = ((hi / LUXEL).ceil() - (lo / LUXEL).floor()) as usize + 1;
    }
    (size[0] <= 4096 && size[1] <= 4096).then_some((mins, size))
}

/// The world's sky faces, as `docs/mcsky-format.md` lays them out: Quake paints its sky on them, so each hides all that lies behind it.
pub(crate) fn sky(bsp: &Bsp, sky: impl Fn(usize) -> bool) -> Vec<u8> {
    let mut out = b"MCSK\x02\0\0\0\0\0\0\0".to_vec();
    let mut count = 0u32;
    let world = bsp.models.first().and_then(|m| bsp.faces.get(m.faces.clone())).unwrap_or_default();
    for face in world.iter().filter(|f| sky(f.texinfo) && f.points.len() >= 3) {
        let turn: DVec3 = face.points.iter().zip(face.points.iter().cycle().skip(1)).map(|(a, b)| a.cross(*b)).sum();
        let mut points = face.points.clone();
        if turn.dot(face.normal) > 0.0 {
            points.reverse();
        }
        out.extend(1u32.to_le_bytes());
        out.extend([0; 8]);
        out.extend((-1i32).to_le_bytes());
        out.extend((points.len() as u32).to_le_bytes());
        out.extend(points.iter().flat_map(|p| p.to_array().into_iter().chain(face.normal.to_array())).flat_map(|v| (v as f32).to_le_bytes()));
        count += 1;
    }
    if count == 0 {
        return Vec::new();
    }
    if let Some(slot) = out.get_mut(8..12) {
        slot.copy_from_slice(&count.to_le_bytes());
    }
    // No visibility picture, no tree and no clusters.
    out.extend([0; 24]);
    out
}

/// Every drawn face of the models placed at `offsets`, in the layout `mapcraft_light::vrad` documents, and its luxel count.
pub(crate) fn lighting(bsp: &Bsp, offsets: &[Option<DVec3>], glow: impl Fn(usize) -> Glow) -> (Vec<u8>, usize) {
    let table: Vec<f64> = (0..=255u8).map(shown).collect();
    // The shared exponent of each peak and the scale from linear to its bytes.
    let scales: Vec<(u8, f64)> = table
        .iter()
        .map(|v| {
            let [_, _, _, e] = exp32(DVec3::splat(*v));
            (e, 255.0 / 2f64.powi(i32::from(e as i8)))
        })
        .collect();
    let pack = |rgb: [u8; 3]| {
        let (e, scale) = scales.get(usize::from(rgb.into_iter().max().unwrap_or(0))).copied().unwrap_or_default();
        let [r, g, b] = rgb.map(|c| (table.get(usize::from(c)).copied().unwrap_or(0.0) * scale).round().clamp(0.0, 255.0) as u8);
        [r, g, b, e]
    };
    let mut out = b"MCVR\x01\0\0\0\0\0\0\0".to_vec();
    let (mut count, mut luxels) = (0u32, 0);
    let placed = bsp.models.iter().zip(offsets).filter_map(|(m, o)| Some((bsp.faces.get(m.faces.clone())?, (*o)?)));
    for (face, offset) in placed.flat_map(|(faces, o)| faces.iter().map(move |f| (f, o))) {
        let glow = glow(face.texinfo);
        let (Some((mins, [w, h])), Some(info)) = (extents(bsp, face), bsp.texinfos.get(face.texinfo)) else { continue };
        if glow == Glow::None || face.points.len() < 3 {
            continue;
        }
        let size = w * h;
        // Switchable lights keep a layer each, all on as the map starts.
        let layers = |lump: &[u8], channels: usize, i: usize, c: usize| -> u8 {
            let at = |l: usize| (index(face.light) + l * size + i) * channels + c;
            (0..face.layers).map(|l| lump.get(at(l)).copied().unwrap_or(0)).fold(0, u8::saturating_add)
        };
        let lit = glow == Glow::Lightmap && face.layers > 0 && face.light >= 0 && index(face.light).saturating_add(size) <= bsp.lighting.len();
        let (w, h) = if lit { (w, h) } else { (1, 1) };
        let mut put = |v: f64| out.extend_from_slice(&(v as f32).to_le_bytes());
        face.normal.to_array().into_iter().chain([face.dist + face.normal.dot(offset)]).for_each(&mut put);
        for ((v, o), min) in info.axes.iter().zip(mins) {
            (*v / LUXEL).to_array().into_iter().chain([(o - min - v.dot(offset)) / LUXEL]).for_each(&mut put);
        }
        for v in [w, h, face.points.len()] {
            out.extend_from_slice(&(v as u32).to_le_bytes());
        }
        face.points.iter().flat_map(|p| (*p + offset).to_array()).for_each(|v| out.extend_from_slice(&(v as f32).to_le_bytes()));
        if !lit {
            out.extend(if glow == Glow::Full { exp32(DVec3::splat(0.5)) } else { [0; 4] });
        } else if let Some(color) = bsp.colored {
            out.extend((0..size).flat_map(|i| pack([0, 1, 2].map(|c| layers(color, 3, i, c)))));
        } else {
            out.extend((0..size).flat_map(|i| pack([layers(bsp.lighting, 1, i, 0); 3])));
        }
        count += 1;
        luxels += w * h;
    }
    if let Some(slot) = out.get_mut(8..12) {
        slot.copy_from_slice(&count.to_le_bytes());
    }
    (out, luxels)
}
