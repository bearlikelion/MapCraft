//! Static props from the game lump, as in SourceGD's `model`.

use std::borrow::Cow;

use glam::DVec3;
use valve::{u16_at, u32_at};

use crate::bsp::{Bsp, GAME_LUMP, STATIC_PROPS};
use crate::byte_reader::{c_str, f32_at, i32_at, index, unlzma, vec_at};
use crate::key_values::number;
use crate::light::exp32;
use crate::mapcraft::plugin::types::Entity;

/// The flag that keeps VRAD's vertex lighting off a static prop.
const NO_VERTEX_LIGHTING: u32 = 0x40;

/// A prop's flags: the 2013 SDK's 72 byte version 10 keeps them as a word after the fade fields and pads the byte after `solid`, where every other layout keeps them.
fn prop_flags(r: &[u8], version: u16) -> u32 {
    if version == 10 && (72..76).contains(&r.len()) { u32_at(r, 64) } else { u32::from(r.get(31).copied().unwrap_or(0)) }
}

/// A prop's `.vhv` as ColorRGBExp32 light: VRAD's color per vertex of its finest level of detail, in the file's order; `None` for a file that is not one.
fn vertex_light(vhv: &[u8]) -> Option<Vec<u8>> {
    let meshes = index(i32_at(vhv, 20));
    if vhv.len() < 40 || u32_at(vhv, 12) != 4 {
        return None;
    }
    // Source shows a prop's color doubled, then turned from gamma 2.2 to linear.
    let shown: Vec<f64> = (0..=255u8).map(|c| (f64::from(c) / 255.0 * 2.0).powf(2.2)).collect();
    let light = |c: u8| shown.get(usize::from(c)).copied().unwrap_or(0.0);
    let mut out = Vec::new();
    for header in vhv.get(40..)?.as_chunks::<28>().0.iter().take(meshes).filter(|h| u32_at(*h, 0) == 0) {
        let (vertices, offset) = (index(i32_at(header, 4)), index(i32_at(header, 8)));
        for bgra in vhv.get(offset..)?.get(..vertices.checked_mul(4)?)?.as_chunks::<4>().0 {
            out.extend(exp32(DVec3::new(light(bgra[2]), light(bgra[1]), light(bgra[0]))));
        }
    }
    (!out.is_empty()).then_some(out)
}

/// Where a static prop stands and the leaves it touches.
pub(crate) type Place = (DVec3, Vec<usize>);

/// `prop_static` entities, the vertex light their `vertex_light` keys count into, and each prop's place.
pub(crate) type Props = (Vec<Entity>, Vec<Vec<u8>>, Vec<Place>);

/// The props of the `sprp` game lump; every version keeps the fields read here at the same offsets, but for its flags. `read` finds a file the map embeds.
pub(crate) fn static_props(bsp: &Bsp, hdr: bool, read: &dyn Fn(&str) -> Option<Vec<u8>>) -> Result<Props, String> {
    let dir = bsp.lump(GAME_LUMP)?;
    let count = index(i32_at(&dir, 0));
    let Some(entry) = dir.get(4..).unwrap_or_default().as_chunks::<16>().0.iter().take(count).find(|e| u32_at(*e, 0) == STATIC_PROPS) else {
        return Ok(Default::default());
    };
    let (flags, version, offset, length) = (u16_at(entry, 4), u16_at(entry, 6), index(i32_at(entry, 8)), index(i32_at(entry, 12)));
    let raw = bsp.file.get(offset..).unwrap_or_default();
    let body: Cow<[u8]> = if flags & 1 != 0 && raw.starts_with(b"LZMA") {
        Cow::Owned(unlzma(raw).map_err(|e| format!("static props: {e}"))?)
    } else {
        Cow::Borrowed(raw.get(..length).ok_or("the static prop lump lies outside the file")?)
    };
    let names = index(i32_at(&body, 0));
    let dict: Vec<String> =
        body.get(4..).unwrap_or_default().as_chunks::<128>().0.iter().take(names).map(|n| c_str(n).to_ascii_lowercase().replace('\\', "/")).collect();
    let mut at = 4 + dict.len() * 128;
    let leaves = body.get(at.saturating_add(4)..).unwrap_or_default().as_chunks::<2>().0;
    let leaves = leaves.get(..index(i32_at(&body, at)).min(leaves.len())).unwrap_or_default();
    at = at.saturating_add(4).saturating_add(index(i32_at(&body, at)).saturating_mul(2));
    let props = index(i32_at(&body, at));
    if props == 0 {
        return Ok(Default::default());
    }
    let rest = body.get(at.saturating_add(4)..).unwrap_or_default();
    let stride = rest.len().checked_div(props).unwrap_or(0);
    if dict.len() != names || stride < 56 {
        return Err("the static prop lump is malformed".into());
    }
    let format = |v: DVec3| format!("{} {} {}", number(v.x), number(v.y), number(v.z));
    let mut lights = Vec::new();
    let places = rest
        .chunks_exact(stride)
        .take(props)
        .map(|r| {
            let (first, count) = (usize::from(u16_at(r, 26)), usize::from(u16_at(r, 28)));
            (vec_at(r, 0), leaves.iter().skip(first).take(count).map(|l| usize::from(u16::from_le_bytes(*l))).collect())
        })
        .collect();
    let entities = rest
        .chunks_exact(stride)
        .take(props)
        .enumerate()
        .map(|(n, r)| {
            let solid = r.get(30).copied().unwrap_or(0);
            let mut properties = vec![
                ("model".into(), dict.get(usize::from(u16_at(r, 24))).cloned().unwrap_or_default()),
                ("origin".into(), format(vec_at(r, 0))),
                ("angles".into(), format(vec_at(r, 12))),
                ("skin".into(), i32_at(r, 32).to_string()),
                ("solid".into(), solid.to_string()),
            ];
            // Source collides only with props solid as a box or as their physics hulls; MapCraft's collide unless told not to.
            if solid != 2 && solid != 6 {
                properties.push(("collision".into(), "none".into()));
            }
            let files = if hdr { [format!("sp_hdr_{n}.vhv"), format!("sp_{n}.vhv")] } else { [format!("sp_{n}.vhv"), format!("sp_hdr_{n}.vhv")] };
            let lit = prop_flags(r, version) & NO_VERTEX_LIGHTING == 0;
            if let Some(light) = files.iter().filter(|_| lit).find_map(|f| read(f)).and_then(|vhv| vertex_light(&vhv)) {
                properties.push(("vertex_light".into(), lights.len().to_string()));
                lights.push(light);
            }
            let (near, far) = (f32_at(r, 36), f32_at(r, 40));
            if far > 0.0 && far.is_finite() && near.is_finite() {
                properties.push(("fademindist".into(), number(near.clamp(0.0, far))));
                properties.push(("fademaxdist".into(), number(far)));
            }
            Entity { classname: "prop_static".into(), properties, connections: Vec::new(), brushes: Vec::new() }
        })
        .collect();
    Ok((entities, lights, places))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_props_vertex_light_is_its_finest_meshes_colors() {
        let mut vhv = vec![0u8; 40 + 2 * 28];
        vhv[12] = 4;
        vhv[20] = 2;
        // Mesh 0 at level of detail 0 with two vertices, mesh 1 at level 1 with one.
        vhv[40 + 4] = 2;
        vhv[40 + 8] = 96;
        vhv[68] = 1;
        vhv[68 + 4] = 1;
        vhv[68 + 8] = 104;
        vhv.extend([0, 0, 128, 255, 0, 0, 128, 255, 255, 255, 255, 255]);
        assert_eq!(vertex_light(&vhv).unwrap(), [129, 0, 0, 1, 129, 0, 0, 1], "(128 / 255 x 2)^2.2 is 1.009, 129 / 255 x 2");
        for cut in 0..vhv.len() {
            vertex_light(&vhv[..cut]);
        }
        assert_eq!(vertex_light(&[0; 64]), None);
    }

    #[test]
    fn version_10_keeps_its_flags_after_the_fade_fields() {
        let mut r = [0u8; 72];
        r[31] = NO_VERTEX_LIGHTING as u8;
        assert_eq!(prop_flags(&r, 10) & NO_VERTEX_LIGHTING, 0, "the byte after solid is padding there");
        r[64] = NO_VERTEX_LIGHTING as u8;
        assert_ne!(prop_flags(&r, 10) & NO_VERTEX_LIGHTING, 0);
        r[64] = 0;
        assert_ne!(prop_flags(&r[..64], 6) & NO_VERTEX_LIGHTING, 0, "older versions keep them in that byte");
        assert_ne!(prop_flags(&[&r[..], &[0; 4]].concat(), 10) & NO_VERTEX_LIGHTING, 0, "and so does CS:GO's wider version 10");
    }
}
