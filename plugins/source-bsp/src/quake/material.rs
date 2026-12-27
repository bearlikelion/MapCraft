//! The textures a Quake BSP carries, and its sky as the six pictures of a Source one.

use std::collections::BTreeMap;

use glam::DVec3;

use super::bsp::Bsp;
use super::wad::{Picture, decode};
use crate::import::SKY_FACES;
use crate::mapcraft::plugin::types::{BlendRole, Image, MaterialInfo};

pub(crate) const CLIP: &str = "tools/clip";
pub(crate) const TRIGGER: &str = "tools/trigger";
pub(crate) const SKY: &str = "tools/toolsskybox";
/// Where Quake's pictures go, apart from the game's own of the same name.
const FOLDER: &str = "quake/";
/// RGBA bytes a map's pictures may take at most; maps with more get smaller mips.
const PICTURE_BUDGET: u64 = 128 << 20;
const SKY_SIDE: u32 = 512;

/// The map's textures by number: name and data, or nothing for the ones its compiler could not find.
pub(crate) struct Textures<'a> {
    list: Vec<Option<(String, &'a [u8])>>,
    safe: Vec<String>,
}

impl<'a> Textures<'a> {
    pub(crate) fn read(bsp: &Bsp<'a>) -> Self {
        let list = bsp.textures();
        let mut taken: BTreeMap<String, &str> = BTreeMap::new();
        let safe = list.iter().enumerate().map(|(i, t)| {
            let name = t.as_ref().map_or("missing", |t| t.0.as_str());
            let safe: String = name.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' }).collect();
            if *taken.entry(safe.clone()).or_insert(name) == name { safe } else { format!("{safe}_{i}") }
        });
        Textures { safe: safe.collect(), list }
    }

    /// The texture's name in the letters a map pack allows, no two alike.
    pub(crate) fn safe(&self, texture: usize) -> &str {
        self.safe.get(texture).filter(|s| !s.is_empty()).map_or("missing", String::as_str)
    }

    pub(crate) fn name(&self, texture: usize) -> &str {
        self.list.get(texture).and_then(|t| t.as_ref()).map_or("", |t| t.0.as_str())
    }

    pub(crate) fn sky(&self, texture: usize) -> bool {
        self.name(texture).starts_with("sky")
    }

    /// Liquids and teleports, which Quake draws without light.
    pub(crate) fn liquid(&self, texture: usize) -> bool {
        self.name(texture).starts_with('*')
    }

    pub(crate) fn size(&self, texture: usize) -> Option<(u32, u32)> {
        let data = self.list.get(texture)?.as_ref()?.1;
        Some((valve::u32_at(data, 16), valve::u32_at(data, 20)))
    }

    /// The material a texture becomes at `alpha`, its opacity.
    pub(crate) fn material(&self, texture: usize, alpha: f64) -> String {
        if self.sky(texture) {
            return SKY.into();
        }
        let name = self.safe(texture);
        let percent = (alpha * 100.0).round();
        if percent < 100.0 { format!("{FOLDER}{name}_alpha{percent}") } else { format!("{FOLDER}{name}") }
    }
}

fn image(p: Picture) -> Image {
    Image { width: p.width, height: p.height, rgba: p.rgba }
}

fn info(name: String, pixels: Option<Image>, size: Option<(u32, u32)>) -> MaterialInfo {
    MaterialInfo { name, folder: None, image: None, color: None, pixels, size, pbr: None, uv_scale: None, pixelated: false, blend: BlendRole::Layer }
}

/// Texels of the squares a missing texture shows, as the engine draws one.
fn checker() -> Picture {
    let rgba = (0..256).flat_map(|i| if (i % 16 < 8) == (i / 16 < 8) { [0, 0, 0, 255] } else { [160, 0, 160, 255] }).collect();
    Picture { width: 16, height: 16, rgba, full: (16, 16) }
}

/// The pictures of the used materials, each named with its texture and opacity; `sky` is the texture the sky shows.
pub(crate) fn materials(textures: &Textures, used: &BTreeMap<String, (usize, f64)>, sky: Option<(usize, &str)>, palette: &[u8]) -> Vec<MaterialInfo> {
    let area = |t: &usize| textures.size(*t).map_or(0, |(w, h)| u64::from(w).saturating_mul(u64::from(h)).saturating_mul(4));
    let total = used.values().map(|(t, _)| area(t)).fold(0u64, u64::saturating_add);
    let mip = (0..4).find(|m| total >> (2 * m) <= PICTURE_BUDGET).unwrap_or(3);
    let picture = |texture: usize, mip: u32, sky: bool| {
        let (name, data) = textures.list.get(texture)?.as_ref()?;
        decode(data, palette, mip, sky, name.starts_with('{')).ok()
    };
    let mut out: Vec<MaterialInfo> = used
        .iter()
        .map(|(name, &(texture, alpha))| {
            let mut p = picture(texture, mip, false).unwrap_or_else(checker);
            if alpha < 1.0 {
                // Quake mixes glass in screen space, where the same opacity shows less of the glass than in linear light.
                for (i, c) in p.rgba.iter_mut().enumerate() {
                    *c = (f64::from(*c) * if i % 4 == 3 { alpha } else { 0.6 + 0.4 * alpha }).round() as u8;
                }
            }
            info(name.clone(), Some(image(Picture { full: p.full, ..p })), textures.size(texture))
        })
        .collect();
    if let Some((texture, name)) = sky
        && let Some(p) = picture(texture, 0, true)
    {
        out.extend(SKY_FACES.iter().map(|face| info(format!("skybox/{name}{face}"), Some(sky_face(&p, face)), None)));
        out.push(info(SKY.into(), Some(sky_face(&p, "up")), None));
    }
    out
}

/// Quake bends its flat sky over the player like a low dome: the far layer on the right half of the texture, clouds on the left.
fn sky_face(sky: &Picture, face: &str) -> Image {
    let half = (sky.width / 2).max(1);
    let texel = |x: f64, y: f64, right: bool| -> [u8; 4] {
        let wrap = |v: f64, n: u32| ((v - v.floor()) * f64::from(n)) as u32 % n.max(1);
        let at = (wrap(y, sky.height) * sky.width + wrap(x, half) + if right { half } else { 0 }) as usize * 4;
        sky.rgba.get(at..at + 4).and_then(|p| p.try_into().ok()).unwrap_or([0, 0, 0, 255])
    };
    let side = f64::from(SKY_SIDE);
    let rgba = (0..SKY_SIDE)
        .flat_map(|j| (0..SKY_SIDE).map(move |i| (i, j)))
        .flat_map(|(i, j)| {
            let (s, t) = ((f64::from(i) + 0.5) / side * 2.0 - 1.0, 1.0 - (f64::from(j) + 0.5) / side * 2.0);
            let d = match face {
                "rt" => DVec3::new(1.0, -s, t),
                "lf" => DVec3::new(-1.0, s, t),
                "bk" => DVec3::new(s, 1.0, t),
                "ft" => DVec3::new(-s, -1.0, t),
                "up" => DVec3::new(-t, -s, 1.0),
                _ => DVec3::new(t, -s, -1.0),
            };
            let flat = DVec3::new(d.x, d.y, d.z * 3.0);
            // 378 units out, at 128 units a repeat.
            let at = flat / flat.length() * (378.0 / 128.0);
            let cloud = texel(at.x, at.y, false);
            if cloud[3] != 0 { cloud } else { texel(at.x, at.y, true) }
        })
        .collect();
    Image { width: SKY_SIDE, height: SKY_SIDE, rgba }
}

/// A ramp from black to white, for a map read without Quake's palette.
pub(crate) fn gray() -> Vec<u8> {
    (0..=255u8).flat_map(|i| [i; 3]).collect()
}

/// Textures compilers leave undrawn; old ones drew them on brushes that were not what the texture says.
pub(crate) fn tool(name: &str) -> bool {
    matches!(
        name.trim_start_matches('*'),
        "clip" | "trigger" | "skip" | "hint" | "hintskip" | "null" | "nodraw" | "origin" | "waterskip" | "slimeskip" | "lavaskip"
    )
}
