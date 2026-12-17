//! Water as SourceGD's `_water_material` sets up SurfsUp's Source water shader. The parameters ride on each water face as `shader.<uniform>` attributes holding JSON, for the editor to embed with the shader.

use std::collections::{BTreeMap, BTreeSet};

use valve::vmt::{Material, number as atof};
use valve::{Found, Library, texture_name};

use crate::bsp::Texinfo;
use crate::key_values::number;

/// The `shader` attribute of a water face, and the prefix of its parameters.
pub(crate) const SHADER: &str = "source_water";
/// Ends the name of the picture holding every frame of a normal map.
const FRAMES: &str = "_frames";
/// Ends the name of the picture a cubemap unrolls into.
const PANORAMA: &str = "_panorama";
const UNITS_PER_METER: f64 = 39.37;
const IDENTITY: [[f64; 3]; 2] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];

/// What a water material puts on its faces.
struct Water {
    attrs: Vec<(String, String)>,
    /// The material's picture size over the size Source measures its texture coordinates in.
    scale: (f64, f64),
    pictures: Vec<String>,
}

fn json(v: f64) -> String {
    if (v as f32).is_finite() { number(v) } else { "0".into() }
}

fn list(v: &[f64]) -> String {
    format!("[{}]", v.iter().map(|c| json(*c)).collect::<Vec<_>>().join(", "))
}

/// `[r g b]` floats or `{r g b}` bytes; a lone number is a gray.
fn color(material: &Material, key: &str, fallback: [f64; 3]) -> [f64; 3] {
    let value = material.param(key);
    if value.is_empty() {
        return fallback;
    }
    let parts: Vec<f64> = value.split(|c: char| c.is_whitespace() || "[]{}".contains(c)).filter(|p| !p.is_empty()).map(atof).collect();
    let scale = if value.contains('{') { 1.0 / 255.0 } else { 1.0 };
    match parts.as_slice() {
        [r, g, b, ..] => [r * scale, g * scale, b * scale],
        _ => [atof(value); 3],
    }
}

fn linear(color: [f64; 3]) -> [f64; 3] {
    color.map(|c| if c < 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) })
}

/// A texture transform as the two rows that act on (u, v, 1): a 4x4 matrix, or `center scale rotate translate`.
fn texture_transform(value: &str) -> [[f64; 3]; 2] {
    let parts: Vec<&str> = value.split(|c: char| c.is_whitespace() || "[]".contains(c)).filter(|p| !p.is_empty()).collect();
    let n = |i: usize| parts.get(i).map_or(0.0, |p| atof(p));
    if value.trim_start().starts_with('[') && parts.len() == 16 {
        return [[n(0), n(1), n(3)], [n(4), n(5), n(7)]];
    }
    let field = |name: &str| parts.iter().rposition(|p| p.eq_ignore_ascii_case(name));
    let (Some(center), Some(scale), Some(rotate), Some(translate)) = (field("center"), field("scale"), field("rotate"), field("translate")) else {
        return IDENTITY;
    };
    if parts.len() < 10 {
        return IDENTITY;
    }
    let (cx, cy, sx, sy) = (n(center + 1), n(center + 2), n(scale + 1), n(scale + 2));
    let (sin, cos) = n(rotate + 1).to_radians().sin_cos();
    let offset = (cx + n(translate + 1) - (cos * sx * cx - sin * sy * cy), cy + n(translate + 2) - (sin * sx * cx + cos * sy * cy));
    [[cos * sx, -sin * sy, offset.0], [sin * sx, cos * sy, offset.1]]
}

/// The shader parameters of `raw`, a material as the map names it, when Source draws it as water; `face` is the name its faces carry.
fn water(raw: &str, face: &str, library: &Library) -> Option<Water> {
    let m = library.material(raw).filter(|m| m.shader == "water")?;
    let mut p: BTreeMap<&str, String> = BTreeMap::new();
    let mut pictures = Vec::new();
    let normal = Some(m.param("$normalmap")).filter(|n| !n.is_empty()).unwrap_or(m.param("$bumpmap"));
    let grid = Some(normal).filter(|n| !n.is_empty()).and_then(|n| library.frame_grid(n));
    if let Some((frames, columns)) = grid {
        let atlas = format!("{}{FRAMES}", texture_name(normal));
        p.insert("normal_map", format!("\"{atlas}\""));
        pictures.push(atlas);
        if frames > 1 {
            // Without an AnimatedTexture proxy the atlas stays on its first frame.
            p.extend([("frame_count", frames.to_string()), ("frame_columns", columns.to_string()), ("frame_rate", "0".into())]);
        }
    }
    let [u, v] = texture_transform(m.param("$bumptransform"));
    p.extend([("base_transform_u", list(&u)), ("base_transform_v", list(&v))]);
    for (proxy, values) in &m.proxies {
        let target = |key: &str| values.get(key).map(|v| v.to_ascii_lowercase()).unwrap_or_default();
        if proxy == "texturescroll" && target("texturescrollvar") == "$bumptransform" {
            let rate = m.proxy_number(values, "texturescrollrate", 1.0);
            let (sin, cos) = m.proxy_number(values, "texturescrollangle", 0.0).to_radians().sin_cos();
            p.extend([
                ("use_scroll", "true".into()),
                ("scroll_rate", list(&[cos * rate, sin * rate])),
                ("scroll_scale", json(m.proxy_number(values, "texturescale", 1.0))),
            ]);
        } else if proxy == "animatedtexture" && ["$normalmap", "$bumpmap"].contains(&target("animatedtexturevar").as_str()) && grid.is_some_and(|g| g.0 > 1) {
            p.insert("frame_rate", json(values.get("animatedtextureframerate").map_or(15.0, |r| atof(r))));
        }
    }
    let (scroll1, scroll2) = (color(&m, "$scroll1", [0.0; 3]), color(&m, "$scroll2", [0.0; 3]));
    let amount = |key: &str, unset: f64| if m.param(key).is_empty() { unset } else { m.number(key) };
    let fog_range = m.number("$fogend") - m.number("$fogstart");
    p.extend([
        ("use_multitexture", (scroll1[0].abs() > 0.0).to_string()),
        ("scroll1", list(&scroll1[..2])),
        ("scroll2", list(&scroll2[..2])),
        ("refract_tint", list(&linear(color(&m, "$refracttint", [1.0; 3])))),
        ("refract_amount", json(m.number("$refractamount"))),
        ("reflect_tint", list(&linear(color(&m, "$reflecttint", [1.0; 3])))),
        ("reflect_amount", json(amount("$reflectamount", 0.8))),
        ("reflect_scene", (!m.param("$reflecttexture").is_empty() && !m.flag("$forcecheap")).to_string()),
        ("water_fog_color", list(&linear(color(&m, "$fogcolor", [1.0, 0.0, 0.0])))),
        ("fog_inv_range", json(if fog_range > 0.0 { UNITS_PER_METER / fog_range } else { 0.0 })),
        ("above_water", (m.param("$abovewater") != "0").to_string()),
    ]);
    if let Some(cubemap) = Some(m.param("$envmap")).filter(|e| !e.is_empty()).and_then(|e| library.cubemap(e)) {
        let panorama = format!("{cubemap}{PANORAMA}");
        // The panorama is sRGB bytes even from an HDR cubemap, whose light above 1 is lost.
        p.extend([("use_envmap", "true".into()), ("envmap_panorama", format!("\"{panorama}\"")), ("envmap_srgb", "true".into())]);
        pictures.push(panorama);
    }
    let mapping = library.mapping_size(&m);
    let scale = library.picture_size(face).map_or((1.0, 1.0), |(w, h)| (f64::from(w) / mapping.0, f64::from(h) / mapping.1));
    let attrs = std::iter::once(("shader".to_string(), SHADER.to_string())).chain(p.into_iter().map(|(k, v)| (format!("shader.{k}"), v))).collect();
    Some(Water { attrs, scale: if scale.0 > 0.0 && scale.1 > 0.0 { scale } else { (1.0, 1.0) }, pictures })
}

/// Puts the water shader's attributes on every texinfo Source draws as water, with its axes in texels of the material's picture, and returns the pictures those attributes name.
pub(crate) fn shade(texinfos: &mut [Texinfo], library: &Library) -> BTreeSet<String> {
    let mut known: BTreeMap<String, Option<Water>> = BTreeMap::new();
    let mut pictures = BTreeSet::new();
    for info in texinfos {
        let Some(water) = known.entry(info.raw.clone()).or_insert_with(|| water(&info.raw, &info.material, library)) else { continue };
        info.attrs.clone_from(&water.attrs);
        info.s = (info.s.0 * water.scale.0, info.s.1 * water.scale.0);
        info.t = (info.t.0 * water.scale.1, info.t.1 * water.scale.1);
        pictures.extend(water.pictures.iter().cloned());
    }
    pictures
}

/// A picture the water attributes name: every frame of a normal map, or a cubemap's panorama.
pub(crate) fn picture(library: &Library, name: &str, max: usize) -> Option<Found> {
    match name.strip_suffix(FRAMES) {
        Some(texture) => library.frames(texture, max),
        None => library.panorama(name.strip_suffix(PANORAMA)?),
    }
}
