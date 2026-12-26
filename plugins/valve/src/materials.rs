//! Finds the pictures of a map's materials in its embedded pakfile and in the game's VPK packages.

use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap};

use crate::mdl::Shading;
use crate::{lzma, u16_at, u32_at, vmt, vtf};

/// Game files the plugin may read: the host in the editor, the disk in tests.
pub trait Files {
    fn read(&self, path: &str) -> Option<Vec<u8>>;
    fn read_range(&self, path: &str, offset: u64, length: u64) -> Option<Vec<u8>>;
}

/// The packages CS:S looks in after the map's own pakfile, in order.
const PACKAGES: &[&str] = &["cstrike_pak_dir.vpk", "hl2_textures_dir.vpk", "hl2_misc_dir.vpk"];
const MAX_INCLUDES: usize = 8;
/// Enough of a VTF for its header and resource list.
const HEADER: usize = 4096;
/// A sky's six pictures, `skybox/<name><face>`, in the order of a cubemap's faces.
const SKY_FACES: [&str; 6] = ["rt", "lf", "bk", "ft", "up", "dn"];
/// The textures a material's coordinates may be measured in, in the order Source looks for one.
const MAPPING_TEXTURES: [&str; 6] = ["$basetexture", "$flowmap", "$envmapmask", "$bumpmap", "$dudvmap", "$normalmap"];
/// Largest cubemap face a panorama unrolls, for a panorama no wider than a SurfsUp map pack carries.
const PANORAMA_FACE: usize = 1024;
/// Source's alpha test reference for a material that sets none, as SourceGD's `DEFAULT_ALPHA_TEST_REFERENCE`.
const DEFAULT_ALPHA_TEST_REFERENCE: f64 = 0.7;

/// Where a file was found.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Origin {
    Map,
    Game,
}

fn normalize(path: &str) -> String {
    pack_safe(path.trim().to_ascii_lowercase().replace('\\', "/").trim_start_matches('/'))
}

/// A texture as materials name it: lowercase, without `materials/` or `.vtf`.
pub fn texture_name(texture: &str) -> String {
    normalize(texture).trim_start_matches("materials/").trim_end_matches(".vtf").to_string()
}

/// The name with every character a SurfsUp pack refuses, such as a mangled `ü`, turned into `_`.
pub fn pack_safe(name: &str) -> String {
    name.chars().map(|c| if c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | '/' | ' ') { c } else { '_' }).collect()
}

/// The stored or LZMA-compressed files of a zip archive, by lowercase path.
fn zip_entries(zip: &[u8]) -> HashMap<String, (u16, usize, usize, usize)> {
    let mut out = HashMap::new();
    let tail = zip.len().saturating_sub(22 + 65535);
    let Some(end) = (tail..zip.len().saturating_sub(21)).rev().find(|&at| zip.get(at..at + 4) == Some(b"PK\x05\x06")) else { return out };
    let (count, mut at) = (u16_at(zip, end + 10), u32_at(zip, end + 16) as usize);
    for _ in 0..count {
        if zip.get(at..at + 4) != Some(b"PK\x01\x02") {
            break;
        }
        let (method, packed, size) = (u16_at(zip, at + 10), u32_at(zip, at + 20) as usize, u32_at(zip, at + 24) as usize);
        let (name, extra, comment) = (usize::from(u16_at(zip, at + 28)), usize::from(u16_at(zip, at + 30)), usize::from(u16_at(zip, at + 32)));
        let local = u32_at(zip, at + 42) as usize;
        if let Some(name) = zip.get(at + 46..at + 46 + name) {
            out.insert(normalize(&String::from_utf8_lossy(name)), (method, local, packed, size));
        }
        at += 46 + name + extra + comment;
    }
    out
}

/// The entry's bytes; an LZMA-compressed entry stops after `limit` bytes.
fn zip_read<'a>(zip: &'a [u8], &(method, local, packed, size): &(u16, usize, usize, usize), limit: usize) -> Option<Cow<'a, [u8]>> {
    if zip.get(local..local.checked_add(4)?) != Some(b"PK\x03\x04") {
        return None;
    }
    let start = local + 30 + usize::from(u16_at(zip, local + 26)) + usize::from(u16_at(zip, local + 28));
    let data = zip.get(start..start.checked_add(packed)?)?;
    match method {
        0 => Some(Cow::Borrowed(data)),
        // Zip's LZMA: a 2-byte version, a 2-byte property size, the properties, then the stream.
        14 => lzma(data.get(4..9)?, data.get(9..)?, size, limit).ok().map(Cow::Owned),
        _ => None,
    }
}

struct VpkEntry {
    preload: (usize, usize),
    archive: u16,
    offset: u32,
    length: u32,
}

/// A VPK directory: the materials, textures and models it holds and the archives holding their bytes.
struct Vpk {
    name: &'static str,
    dir: Vec<u8>,
    data_start: usize,
    entries: HashMap<String, VpkEntry>,
}

fn c_str(b: &[u8], at: &mut usize) -> Option<String> {
    let rest = b.get(*at..)?;
    let len = rest.iter().position(|&c| c == 0)?;
    *at += len + 1;
    Some(pack_safe(&String::from_utf8_lossy(rest.get(..len)?).to_ascii_lowercase()))
}

impl Vpk {
    fn open(name: &'static str, dir: Vec<u8>) -> Option<Self> {
        if u32_at(&dir, 0) != 0x55aa_1234 {
            return None;
        }
        let header = match u32_at(&dir, 4) {
            1 => 12,
            2 => 28,
            _ => return None,
        };
        let data_start = header + u32_at(&dir, 8) as usize;
        let mut entries = HashMap::new();
        let mut at = header;
        while let Some(ext) = c_str(&dir, &mut at).filter(|s| !s.is_empty()) {
            while let Some(path) = c_str(&dir, &mut at).filter(|s| !s.is_empty()) {
                while let Some(file) = c_str(&dir, &mut at).filter(|s| !s.is_empty()) {
                    let e = dir.get(at..at + 18)?;
                    let preload = usize::from(u16_at(e, 4));
                    let entry = VpkEntry { preload: (at + 18, preload), archive: u16_at(e, 6), offset: u32_at(e, 8), length: u32_at(e, 12) };
                    at += 18 + preload;
                    if ["vmt", "vtf", "mdl", "vvd", "vtx"].contains(&ext.as_str()) {
                        let full = if path == " " { format!("{file}.{ext}") } else { format!("{path}/{file}.{ext}") };
                        entries.insert(full, entry);
                    }
                }
            }
        }
        Some(Vpk { name, dir, data_start, entries })
    }

    /// The entry's bytes, stopping after `limit` of them.
    fn read(&self, path: &str, files: &dyn Files, limit: usize) -> Option<Vec<u8>> {
        let e = self.entries.get(path)?;
        let mut out = self.dir.get(e.preload.0..e.preload.0 + e.preload.1)?.to_vec();
        let length = (e.length as usize).min(limit.saturating_sub(out.len()));
        if length > 0 {
            let rest = if e.archive == 0x7fff {
                let at = self.data_start.checked_add(e.offset as usize)?;
                self.dir.get(at..at.checked_add(length)?)?.to_vec()
            } else {
                let archive = self.name.strip_suffix("dir.vpk")?;
                files.read_range(&format!("{archive}{:03}.vpk", e.archive), u64::from(e.offset), length as u64)?
            };
            out.extend(rest);
        }
        Some(out)
    }
}

/// Every place a material or texture can come from, searched in the engine's order.
pub struct Library<'a> {
    pak: &'a [u8],
    pak_entries: HashMap<String, (u16, usize, usize, usize)>,
    vpks: Vec<Vpk>,
    files: &'a dyn Files,
    /// Decoded textures by path, since VBSP's patched copies of a material share one.
    decoded: RefCell<HashMap<String, Option<Found>>>,
    /// Decoded cubemaps by path, since a sky's six faces share one.
    cubes: RefCell<HashMap<String, Option<Cube>>>,
}

impl<'a> Library<'a> {
    pub fn new(pak: &'a [u8], files: &'a dyn Files) -> Self {
        let vpks = PACKAGES.iter().filter_map(|name| Vpk::open(name, files.read(name)?)).collect();
        Library { pak, pak_entries: zip_entries(pak), vpks, files, decoded: RefCell::default(), cubes: RefCell::default() }
    }

    pub fn has_game_files(&self) -> bool {
        !self.vpks.is_empty()
    }

    /// The materials in the game's packages, such as `concrete/concretefloor001a`.
    pub fn materials(&self) -> BTreeSet<&str> {
        self.vpks.iter().flat_map(|v| v.entries.keys()).filter_map(|p| p.strip_prefix("materials/")?.strip_suffix(".vmt")).collect()
    }

    /// The models in the game's packages, such as `models/props/de_dust/du_crate_64x64.mdl`.
    pub fn models(&self) -> BTreeSet<&str> {
        self.vpks.iter().flat_map(|v| v.entries.keys()).map(String::as_str).filter(|p| p.starts_with("models/") && p.ends_with(".mdl")).collect()
    }

    /// Whether one of the game's packages holds the file, without reading it.
    pub fn has_packed(&self, path: &str) -> bool {
        let path = normalize(path);
        self.vpks.iter().any(|v| v.entries.contains_key(&path))
    }

    /// A game file's bytes from the map's pakfile, the game's packages or its folders.
    pub fn read(&self, path: &str) -> Option<Vec<u8>> {
        self.find(&normalize(path), usize::MAX).map(|(data, _)| data.into_owned())
    }

    /// Whether the game has the file, reading as little of it as it can.
    pub fn has(&self, path: &str) -> bool {
        self.find(&normalize(path), 1).is_some()
    }

    /// Lets go of the pictures [`Self::picture`] decoded, for a library kept between calls.
    pub fn forget_pictures(&self) {
        self.decoded.borrow_mut().clear();
        self.cubes.borrow_mut().clear();
    }

    /// The file's bytes, at least its first `limit` of them, and where it was found.
    fn find(&self, path: &str, limit: usize) -> Option<(Cow<'a, [u8]>, Origin)> {
        if let Some(data) = self.pak_entries.get(path).and_then(|e| zip_read(self.pak, e, limit)) {
            return Some((data, Origin::Map));
        }
        let packed = self.vpks.iter().find_map(|v| v.read(path, self.files, limit));
        packed.or_else(|| self.files.read(path)).or_else(|| self.files.read(&format!("download/{path}"))).map(|d| (Cow::Owned(d), Origin::Game))
    }

    /// The material as the game draws it: its shader, parameters and proxies after patches and the DX9 block.
    pub fn material(&self, name: &str) -> Option<vmt::Material> {
        vmt::load(name, &|path| self.find(&normalize(path), usize::MAX).map(|(text, _)| String::from_utf8_lossy(&text).into_owned()))
    }

    /// A texture's full width and height, from its header.
    pub fn texture_size(&self, texture: &str) -> Option<(u32, u32)> {
        let (head, _) = self.find(&format!("materials/{}.vtf", texture_name(texture)), HEADER)?;
        head.starts_with(b"VTF\0").then(|| vtf::full_size(&head))
    }

    /// The full size of the texture [`Self::picture`] shows a material by.
    pub fn picture_size(&self, material: &str) -> Option<(u32, u32)> {
        self.textures(material).iter().find_map(|t| self.texture_size(t))
    }

    /// The size a material's texture coordinates count texels of, as SourceGD's `material_info`: `$mappingwidth` by `$mappingheight`, else the first texture it names, else 32.
    pub fn mapping_size(&self, material: &vmt::Material) -> (f64, f64) {
        let (w, h) = (material.number("$mappingwidth"), material.number("$mappingheight"));
        if w > 0.0 && h > 0.0 {
            return (w, h);
        }
        let texture = MAPPING_TEXTURES.iter().find(|k| material.has(k)).and_then(|k| self.texture_size(material.param(k)));
        texture.map_or((32.0, 32.0), |(w, h)| (f64::from(w), f64::from(h)))
    }

    /// How many frames a texture has and how many columns [`Self::frames`] lays them in.
    pub fn frame_grid(&self, texture: &str) -> Option<(usize, usize)> {
        let (head, _) = self.find(&format!("materials/{}.vtf", texture_name(texture)), HEADER)?;
        let frames = head.starts_with(b"VTF\0").then(|| vtf::frames(&head))?;
        Some((frames, (frames as f64).sqrt().ceil() as usize))
    }

    /// Every frame of a texture in one picture no wider or taller than `max`, with the texture's own alpha: a grid read left to right, then down, as SourceGD's `_frame_atlas`.
    pub fn frames(&self, texture: &str, max: usize) -> Option<Found> {
        let (frames, columns) = self.frame_grid(texture)?;
        let (data, origin) = self.find(&format!("materials/{}.vtf", texture_name(texture)), usize::MAX)?;
        let rows = frames.div_ceil(columns);
        let (mut w, mut h) = vtf::full_size(&data);
        if w == 0 || h == 0 {
            return None;
        }
        while (w as usize).saturating_mul(columns) > max || (h as usize).saturating_mul(rows) > max {
            if w.max(h) <= 1 {
                return None;
            }
            (w, h) = ((w / 2).max(1), (h / 2).max(1));
        }
        let (w, h) = (w as usize, h as usize);
        let mut atlas = vec![0u8; w * columns * h * rows * 4];
        for frame in 0..frames {
            let (frame_w, frame_h, rgba) = vtf::decode_frame(&data, w.max(h), frame).ok()?;
            let (left, top) = (frame % columns * w, frame / columns * h);
            for (y, row) in rgba.chunks_exact((frame_w as usize * 4).max(1)).take(h.min(frame_h as usize)).enumerate() {
                let row = row.get(..w.min(frame_w as usize) * 4)?;
                let at = ((top + y) * w * columns + left) * 4;
                atlas.get_mut(at..at + row.len())?.copy_from_slice(row);
            }
        }
        let size = ((w * columns) as u32, (h * rows) as u32);
        Some(((size.0, size.1, atlas), origin, size))
    }

    /// The cubemap SourceGD reflects for an `$envmap`, by name: the map's default for `env_cubemap`, the HDR file when it holds light, else the LDR one.
    fn cubemap_file(&self, envmap: &str) -> Option<(String, Cow<'a, [u8]>, Origin)> {
        let name = if envmap.trim().eq_ignore_ascii_case("env_cubemap") {
            self.pak_entries.keys().filter(|p| p.ends_with("/cubemapdefault.vtf")).min().map(|p| texture_name(p))?
        } else {
            texture_name(envmap.trim().trim_end_matches(".vmt"))
        };
        [".hdr.vtf", ".vtf"]
            .iter()
            .find_map(|suffix| {
                let (data, origin) = self.find(&format!("materials/{name}{suffix}"), usize::MAX)?;
                let whole = (0..SKY_FACES.len()).all(|f| vtf::needed(&data, usize::MAX, f).is_some_and(|n| n <= data.len()));
                let light = (0..SKY_FACES.len()).map(|f| vtf::light(&data, f)).sum::<Option<f32>>();
                (whole && light.is_some_and(|l| l > 0.0)).then_some((data, origin))
            })
            .map(|(data, origin)| (name, data, origin))
    }

    /// The name of the cubemap an `$envmap` reflects, when the game has one for it.
    pub fn cubemap(&self, envmap: &str) -> Option<String> {
        self.cubemap_file(envmap).map(|c| c.0)
    }

    /// A cubemap unrolled into a panorama four faces wide, as SourceGD's `SourceVTF::panorama`, in sRGB bytes.
    pub fn panorama(&self, envmap: &str) -> Option<Found> {
        let (_, data, origin) = self.cubemap_file(envmap)?;
        let cube = (0..SKY_FACES.len()).map(|f| vtf::decode_face(&data, PANORAMA_FACE, f).ok()).collect::<Option<Vec<_>>>()?;
        let side = cube.first().map_or(1, |f| f.0).max(1);
        let (w, h) = (side * 4, side * 2);
        let mut rgba = Vec::with_capacity(w as usize * h as usize * 4);
        for y in 0..h {
            let latitude = (0.5 - (y as f32 + 0.5) / h as f32) * std::f32::consts::PI;
            for x in 0..w {
                let longitude = (x as f32 + 0.5) / w as f32 * std::f32::consts::TAU;
                // The shader's Godot direction (x, y, z) is Source's (x, -z, y).
                let direction = [latitude.cos() * longitude.sin(), latitude.cos() * longitude.cos(), latitude.sin()];
                rgba.extend_from_slice(&cube_blend(&cube, direction));
            }
        }
        Some(((w, h, rgba), origin, (w, h)))
    }

    /// The textures that picture the material, Hammer's `%tooltexture` last, following `include` through patch materials.
    fn textures(&self, material: &str) -> Vec<String> {
        let mut name = material.to_string();
        for depth in 0..MAX_INCLUDES {
            let Some((vmt, _)) = self.find(&format!("materials/{name}.vmt"), usize::MAX) else {
                // A bare texture, such as a blend's second one, pictures itself.
                return if depth == 0 { vec![normalize(material)] } else { Vec::new() };
            };
            let text = String::from_utf8_lossy(&vmt);
            let tokens = tokens(&text);
            let found: Vec<String> = ["$basetexture", "%tooltexture"]
                .iter()
                .filter_map(|key| value(&tokens, key))
                .map(|t| normalize(t).trim_start_matches("materials/").trim_end_matches(".vtf").to_string())
                .collect();
            match value(&tokens, "include") {
                Some(include) if found.is_empty() => name = normalize(include).trim_start_matches("materials/").trim_end_matches(".vmt").to_string(),
                _ => return found,
            }
        }
        Vec::new()
    }

    /// The second texture a WorldVertexTransition material mixes in by vertex alpha.
    pub fn second_texture(&self, material: &str) -> Option<String> {
        let mut name = material.to_string();
        for _ in 0..MAX_INCLUDES {
            let (vmt, _) = self.find(&format!("materials/{name}.vmt"), usize::MAX)?;
            let text = String::from_utf8_lossy(&vmt);
            let tokens = tokens(&text);
            match (tokens.first(), value(&tokens, "include")) {
                (Some(Token::Text(s)), Some(include)) if s.eq_ignore_ascii_case("patch") => {
                    name = normalize(include).trim_start_matches("materials/").trim_end_matches(".vmt").to_string();
                }
                (Some(Token::Text(s)), _) if s.eq_ignore_ascii_case("worldvertextransition") => {
                    return value(&tokens, "$basetexture2").map(|t| normalize(t).trim_start_matches("materials/").trim_end_matches(".vtf").to_string());
                }
                _ => return None,
            }
        }
        None
    }

    /// Whether the material mixes two textures by vertex alpha itself, as a WorldVertexTransition does.
    pub fn blends(&self, material: &str) -> bool {
        let mut name = material.to_string();
        for _ in 0..MAX_INCLUDES {
            let Some((vmt, _)) = self.find(&format!("materials/{name}.vmt"), usize::MAX) else { return false };
            let text = String::from_utf8_lossy(&vmt);
            let tokens = tokens(&text);
            match (tokens.first(), value(&tokens, "include")) {
                (Some(Token::Text(s)), Some(include)) if s.eq_ignore_ascii_case("patch") => {
                    name = normalize(include).trim_start_matches("materials/").trim_end_matches(".vmt").to_string();
                }
                (Some(Token::Text(s)), _) => return s.eq_ignore_ascii_case("worldvertextransition"),
                _ => return false,
            }
        }
        false
    }

    /// The material's picture, no wider or taller than `max`, where its texture was found, and
    /// the texture's full size.
    pub fn picture(&self, material: &str, max: usize) -> Option<Found> {
        let mut found = self.tinted_picture(material, max).or_else(|| self.envmap_face(material, max))?;
        let alpha = found.0.2.iter_mut().skip(3).step_by(4);
        match self.alpha_test(material) {
            Some(reference) => alpha.for_each(|a| *a = if f64::from(*a) >= reference * 255.0 { 255 } else { 0 }),
            None if !self.see_through(material) => alpha.for_each(|a| *a = 255),
            None => {}
        }
        Some(found)
    }

    /// The material's texture times its `$color` and `$color2`, as SourceGD's `_albedo_tint`.
    fn tinted_picture(&self, material: &str, max: usize) -> Option<Found> {
        let mut found = self.texture_picture(material, max)?;
        let Some(m) = self.material(material) else { return Some(found) };
        // Source multiplies lightmapped surfaces in linear light and everything else in sRGB.
        let power = if matches!(m.shader.as_str(), "lightmappedgeneric" | "worldvertextransition") { 1.0 / 2.2 } else { 1.0 };
        let (a, b) = (m.color("$color"), m.color("$color2"));
        let tint: [f64; 3] = std::array::from_fn(|i| (a[i] * b[i]).max(0.0).powf(power));
        if tint != [1.0; 3] {
            for pixel in found.0.2.as_chunks_mut::<4>().0 {
                for (c, t) in pixel.iter_mut().zip(tint) {
                    *c = (f64::from(*c) * t).round() as u8;
                }
            }
        }
        Some(found)
    }

    /// The alpha a pixel must reach to draw when Source alpha tests the material, which `$additive` turns off, as SourceGD's `_transparency` reads it.
    fn alpha_test(&self, material: &str) -> Option<f64> {
        let m = self.material(material).filter(|m| m.flag("$alphatest") && !m.flag("$additive"))?;
        let reference = m.number("$alphatestreference");
        Some(if reference > 0.0 { reference } else { DEFAULT_ALPHA_TEST_REFERENCE })
    }

    /// Whether Source draws the material's alpha as see-through; otherwise alpha masks shine.
    pub fn see_through(&self, material: &str) -> bool {
        self.any_vmt(material, &|t| on(t, "$translucent") || on(t, "$alphatest") || faint(t))
    }

    /// Whether SourceGD lights a prop's material by VRAD's vertex colors: not an unlit, glowing, additive or fogless one, a cutout only when it draws both sides and a blended one only when it does not.
    pub fn takes_vertex_light(&self, material: &str) -> bool {
        let set = |key: &str| self.any_vmt(material, &|t| on(t, key));
        if self.shading(material) != Shading::Lit || set("$additive") || set("$nofog") {
            return false;
        }
        if set("$alphatest") { set("$nocull") } else { !((set("$translucent") || self.any_vmt(material, &faint)) && set("$nocull")) }
    }

    /// How SourceGD's material for a prop is lit: an `UnlitGeneric` one not at all, a `$selfillum` one with its texture glowing on top.
    pub fn shading(&self, material: &str) -> Shading {
        let unlit = self.any_vmt(material, &|t| matches!(t.first(), Some(Token::Text(s)) if s.eq_ignore_ascii_case("unlitgeneric")));
        if unlit {
            Shading::Unlit
        } else if self.any_vmt(material, &|t| on(t, "$selfillum")) {
            Shading::Glow
        } else {
            Shading::Lit
        }
    }

    /// Whether a `.vmt` of the material passes `test`: its own, or one a patch includes.
    fn any_vmt(&self, material: &str, test: &dyn Fn(&[Token]) -> bool) -> bool {
        let mut name = material.to_string();
        for _ in 0..MAX_INCLUDES {
            let Some((vmt, _)) = self.find(&format!("materials/{name}.vmt"), usize::MAX) else { return false };
            let text = String::from_utf8_lossy(&vmt);
            let tokens = tokens(&text);
            if test(&tokens) {
                return true;
            }
            match (tokens.first(), value(&tokens, "include")) {
                (Some(Token::Text(s)), Some(include)) if s.eq_ignore_ascii_case("patch") => {
                    name = normalize(include).trim_start_matches("materials/").trim_end_matches(".vmt").to_string();
                }
                _ => return false,
            }
        }
        false
    }

    fn texture_picture(&self, material: &str, max: usize) -> Option<Found> {
        self.textures(material).iter().find_map(|texture| {
            let path = format!("materials/{texture}.vtf");
            if let Some(known) = self.decoded.borrow().get(&path) {
                return known.clone();
            }
            // Mips run smallest first, so a compressed texture is only unpacked up to the one wanted.
            let picture = self.find(&path, HEADER).and_then(|(head, origin)| {
                let need = vtf::needed(&head, max, 0)?;
                let data = if need <= head.len() { head } else { self.find(&path, need)?.0 };
                vtf::decode(&data, max).ok().map(|p| (p, origin, vtf::full_size(&data)))
            });
            self.decoded.borrow_mut().insert(path, picture.clone());
            picture
        })
    }
}

impl Library<'_> {
    /// A sky picture whose material draws only its `$envmap`, as a WindowImposter does: the cubemap in that face's direction.
    fn envmap_face(&self, material: &str, max: usize) -> Option<Found> {
        let face = SKY_FACES.iter().position(|f| material.strip_prefix("skybox/").is_some_and(|n| n.ends_with(f)))?;
        let (vmt, _) = self.find(&format!("materials/{material}.vmt"), usize::MAX)?;
        let text = String::from_utf8_lossy(&vmt);
        let envmap = value(&tokens(&text), "$envmap")?;
        let path = format!("materials/{}.vtf", normalize(envmap).trim_start_matches("materials/").trim_end_matches(".vtf"));
        let cube = self.cubes.borrow().get(&path).cloned();
        let cube = cube.unwrap_or_else(|| {
            let decoded = self.find(&path, HEADER).and_then(|(head, origin)| {
                let need = (0..SKY_FACES.len()).map(|f| vtf::needed(&head, max, f)).collect::<Option<Vec<_>>>()?.into_iter().max()?;
                let data = if need <= head.len() { head } else { self.find(&path, need)?.0 };
                let faces = (0..SKY_FACES.len()).map(|f| vtf::decode_face(&data, max, f).ok()).collect::<Option<Vec<_>>>()?;
                Some((faces, origin, vtf::full_size(&data)))
            });
            self.cubes.borrow_mut().insert(path, decoded.clone());
            decoded
        })?;
        Some((sky_face(&cube.0, face), cube.1, cube.2))
    }
}

/// Sky picture `face` (in [`SKY_FACES`] order) of a cubemap, laid out as MapCraft's sky shader reads the six pictures.
fn sky_face(cube: &[vtf::Picture], face: usize) -> vtf::Picture {
    let side = cube.iter().map(|p| p.0).max().unwrap_or(1).max(1);
    let mut rgba = Vec::with_capacity(side as usize * side as usize * 4);
    for y in 0..side {
        for x in 0..side {
            let s = 2.0 * (x as f32 + 0.5) / side as f32 - 1.0;
            let t = 1.0 - 2.0 * (y as f32 + 0.5) / side as f32;
            let direction = match face {
                0 => [1.0, -s, t],
                1 => [-1.0, s, t],
                2 => [s, 1.0, t],
                3 => [-s, -1.0, t],
                4 => [-t, -s, 1.0],
                _ => [t, -s, -1.0],
            };
            rgba.extend_from_slice(&cube_texel(cube, direction));
        }
    }
    (side, side, rgba)
}

/// The face a direction looks at and where on it, from -1 to 1 each way: Source shaders look a cubemap up by the world direction itself, by Direct3D's face rules.
fn cube_face([x, y, z]: [f32; 3]) -> (usize, f32, f32) {
    let (ax, ay, az) = (x.abs(), y.abs(), z.abs());
    let (face, s, t, major) = if ax >= ay && ax >= az {
        if x > 0.0 { (0, -z, -y, ax) } else { (1, z, -y, ax) }
    } else if ay >= az {
        if y > 0.0 { (2, x, z, ay) } else { (3, x, -z, ay) }
    } else if z > 0.0 {
        (4, x, -y, az)
    } else {
        (5, -x, -y, az)
    };
    (face, s / major, t / major)
}

fn cube_texel(cube: &[vtf::Picture], direction: [f32; 3]) -> [u8; 4] {
    let (face, s, t) = cube_face(direction);
    let Some((w, h, pixels)) = cube.get(face) else { return [0, 0, 0, 255] };
    let at = |c: f32, n: u32| (((c + 1.0) * 0.5 * n as f32) as u32).min(n.saturating_sub(1)) as usize;
    let i = (at(t, *h) * *w as usize + at(s, *w)) * 4;
    pixels.get(i..i + 4).and_then(|p| p.try_into().ok()).unwrap_or([0, 0, 0, 255])
}

/// [`cube_texel`] blended between the four texels around the direction, as SourceGD's `sample_cube`.
fn cube_blend(cube: &[vtf::Picture], direction: [f32; 3]) -> [u8; 4] {
    let (face, s, t) = cube_face(direction);
    let Some((w, h, pixels)) = cube.get(face).filter(|f| f.0 > 0 && f.1 > 0) else { return [0, 0, 0, 255] };
    let (w, h) = (*w as usize, *h as usize);
    let (x, y) = ((s + 1.0) * 0.5 * w as f32 - 0.5, (t + 1.0) * 0.5 * h as f32 - 0.5);
    let first = |c: f32, n: usize| (c.floor().max(0.0) as usize).min(n - 1);
    let (x0, y0) = (first(x, w), first(y, h));
    let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
    let (tx, ty) = (x - x.floor(), y - y.floor());
    let texel = |x: usize, y: usize, c: usize| f32::from(pixels.get((y * w + x) * 4 + c).copied().unwrap_or(0));
    std::array::from_fn(|c| {
        let top = texel(x0, y0, c) * (1.0 - tx) + texel(x1, y0, c) * tx;
        let bottom = texel(x0, y1, c) * (1.0 - tx) + texel(x1, y1, c) * tx;
        (top * (1.0 - ty) + bottom * ty).round() as u8
    })
}

/// A cubemap's six faces, where it was found, and its full face size.
type Cube = (Vec<vtf::Picture>, Origin, (u32, u32));

/// A material's picture, where its texture was found, and the texture's full size.
pub type Found = (vtf::Picture, Origin, (u32, u32));

/// Whether a `.vmt` sets a flag to other than 0.
fn on(tokens: &[Token], key: &str) -> bool {
    value(tokens, key).is_some_and(|v| v.trim().parse::<f64>().is_ok_and(|n| n != 0.0))
}

/// Whether a `.vmt` fades the whole material with an `$alpha` under 1.
fn faint(tokens: &[Token]) -> bool {
    value(tokens, "$alpha").and_then(|v| v.trim().parse::<f64>().ok()).is_some_and(|a| a < 1.0)
}

/// A KeyValues token; a quoted brace is text.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Token<'a> {
    Text(&'a str),
    Open,
    Close,
}

/// KeyValues tokens: quoted or bare strings and braces, without `//` comments.
pub fn tokens(text: &str) -> Vec<Token<'_>> {
    let mut out = Vec::new();
    let mut rest = text;
    loop {
        rest = rest.trim_start();
        if rest.is_empty() {
            return out;
        }
        if rest.starts_with("//") {
            rest = rest.split_once('\n').map_or("", |(_, r)| r);
        } else if let Some(after) = rest.strip_prefix('{') {
            out.push(Token::Open);
            rest = after;
        } else if let Some(after) = rest.strip_prefix('}') {
            out.push(Token::Close);
            rest = after;
        } else if let Some(quoted) = rest.strip_prefix('"') {
            let (token, after) = quoted.split_once('"').unwrap_or((quoted, ""));
            out.push(Token::Text(token));
            rest = after;
        } else {
            let end = rest.find(|c: char| c.is_whitespace() || c == '"' || c == '{' || c == '}').unwrap_or(rest.len());
            let (token, after) = rest.split_at_checked(end).unwrap_or((rest, ""));
            out.push(Token::Text(token));
            rest = after;
        }
    }
}

/// The first value of `key` at any depth; a string followed by a brace names a block instead.
pub fn value<'t>(tokens: &[Token<'t>], key: &str) -> Option<&'t str> {
    let mut i = 0;
    while let (Some(k), Some(v)) = (tokens.get(i), tokens.get(i + 1)) {
        match (k, v) {
            (Token::Text(k), Token::Text(v)) if k.eq_ignore_ascii_case(key) => return Some(v),
            (Token::Text(_), Token::Text(_)) => i += 2,
            _ => i += 1,
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_vmt_values() {
        let text = "\"LightmappedGeneric\"\n{\n// \"$basetexture\" \"no\"\n\t$basetexture \"Concrete\\Floor01\"\n\t\"%keywords\" \"a b\"\n\t\"Proxies\" { \"x\" { } }\n}";
        let t = tokens(text);
        assert_eq!(value(&t, "$BaseTexture"), Some("Concrete\\Floor01"));
        assert_eq!(value(&t, "%keywords"), Some("a b"));
        assert_eq!(value(&t, "proxies"), None);
        let patch = tokens("patch { include \"materials/a/b.vmt\" insert { \"$envmap\" \"c\" } }");
        assert_eq!(value(&patch, "include"), Some("materials/a/b.vmt"));
        assert_eq!(value(&patch, "$basetexture"), None);
        assert_eq!(tokens("{\"unterminated"), [Token::Open, Token::Text("unterminated")]);
        assert_eq!(tokens("k \"{\" a}"), [Token::Text("k"), Token::Text("{"), Token::Text("a"), Token::Close]);
    }

    struct Loose(HashMap<String, Vec<u8>>);

    impl Files for Loose {
        fn read(&self, path: &str) -> Option<Vec<u8>> {
            self.0.get(path).cloned()
        }

        fn read_range(&self, _path: &str, _offset: u64, _length: u64) -> Option<Vec<u8>> {
            None
        }
    }

    #[test]
    fn knows_materials_that_blend_themselves() {
        let files = Loose(HashMap::from([
            ("materials/nature/blend.vmt".to_string(), b"\"WorldVertexTransition\" { \"$basetexture\" \"a\" \"$basetexture2\" \"b\" }".to_vec()),
            ("materials/nature/patched.vmt".to_string(), b"patch { include \"materials/nature/blend.vmt\" insert { } }".to_vec()),
            ("materials/brick/wall.vmt".to_string(), b"LightmappedGeneric { $basetexture brick/wall }".to_vec()),
        ]));
        let library = Library::new(&[], &files);
        assert!(library.blends("nature/blend") && library.blends("nature/patched"));
        assert!(!library.blends("brick/wall") && !library.blends("missing"));
        assert_eq!(library.second_texture("nature/patched").as_deref(), Some("b"));
        assert_eq!(library.second_texture("brick/wall"), None);
    }

    /// A 2x2 RGBA8888 cubemap whose faces are `faces`, texels left to right, top to bottom.
    fn cubemap(faces: [[[u8; 4]; 4]; 6]) -> Vec<u8> {
        let mut v = vec![0u8; 80];
        v[..4].copy_from_slice(b"VTF\0");
        v[4..8].copy_from_slice(&7u32.to_le_bytes());
        v[8..12].copy_from_slice(&2u32.to_le_bytes());
        v[12..16].copy_from_slice(&80u32.to_le_bytes());
        v[16..20].copy_from_slice(&[2, 0, 2, 0]);
        v[20..24].copy_from_slice(&0x4000u32.to_le_bytes());
        v[24..28].copy_from_slice(&[1, 0, 0xff, 0xff]);
        v[56] = 1;
        v[57..61].copy_from_slice(&u32::MAX.to_le_bytes());
        v.extend(faces.iter().flatten().flatten());
        v
    }

    #[test]
    fn a_window_imposter_sky_pictures_its_cubemap() {
        let solid = |c: u8| [[c, c, c, 255]; 4];
        let (a, b, c, d) = ([1, 0, 0, 255], [2, 0, 0, 255], [3, 0, 0, 255], [4, 0, 0, 255]);
        let back = [[9, 0, 0, 255], [0, 0, 9, 255], [9, 0, 0, 255], [0, 0, 9, 255]];
        let cube = cubemap([solid(10), solid(20), back, solid(40), [a, b, c, d], solid(60)]);
        let mut files: HashMap<String, Vec<u8>> =
            SKY_FACES.iter().map(|f| (format!("materials/skybox/red{f}.vmt"), b"WindowImposter { $envmap cubemaps/red.hdr $nofog 1 }".to_vec())).collect();
        files.insert("materials/cubemaps/red.hdr.vtf".into(), cube);
        let files = Loose(files);
        let library = Library::new(&[], &files);
        let texels = |face: &str| library.picture(&format!("skybox/red{face}"), 64).map(|((_, _, rgba), ..)| rgba);
        assert_eq!(texels("rt"), Some([10, 10, 10, 255].repeat(4)), "right is the cube's +X face");
        assert_eq!(texels("dn"), Some([60, 60, 60, 255].repeat(4)));
        assert_eq!(texels("bk"), Some([back[0], back[1], back[2], back[3]].concat()), "back reads +Y with Source's x to the right");
        assert_eq!(texels("up"), Some([a, c, b, d].concat()), "up turns the cube's +Z face as the sky shader looks up");
        assert_eq!(library.picture("cubemaps/red", 64), None, "only a sky's faces picture an envmap");
    }

    /// A 1x1 RGBA8888 texture with a frame for each color.
    fn animated(frames: &[[u8; 4]]) -> Vec<u8> {
        let mut v = cubemap([[[0; 4]; 4]; 6]);
        v.truncate(80);
        v[16..28].copy_from_slice(&[1, 0, 1, 0, 0, 0, 0, 0, frames.len() as u8, 0, 0, 0]);
        v.extend(frames.iter().flatten());
        v
    }

    #[test]
    fn water_textures_come_laid_out_as_sourcegd_lays_them() {
        let (a, b, c) = ([1, 2, 3, 4], [5, 6, 7, 8], [9, 10, 11, 12]);
        let solid = |c: u8| [[c, c, c, 255]; 4];
        let mut unbuilt = cubemap([[[0; 4]; 4]; 6]);
        unbuilt[52..56].copy_from_slice(&24u32.to_le_bytes());
        unbuilt.extend([0u8; 96]);
        let files = Loose(HashMap::from([
            ("materials/dev/ripple.vtf".to_string(), animated(&[a, b, c])),
            ("materials/maps/m/c1_2_3.vtf".to_string(), cubemap([solid(10), solid(20), solid(30), solid(40), solid(50), solid(60)])),
            ("materials/maps/m/c1_2_3.hdr.vtf".to_string(), unbuilt),
            ("materials/nature/water.vmt".to_string(), b"Water { %tooltexture dev/ripple $normalmap dev/ripple }".to_vec()),
        ]));
        let library = Library::new(&[], &files);
        assert_eq!(library.frame_grid("Dev\\Ripple.vtf"), Some((3, 2)));
        let ((w, h, rgba), ..) = library.frames("dev/ripple", 4096).unwrap();
        assert_eq!((w, h, rgba), (2, 2, [a, b, c, [0; 4]].concat()), "frames read left to right, then down, with their alpha");
        assert_eq!(library.frames("dev/missing", 4096), None);
        let water = library.material("nature/water").unwrap();
        assert_eq!((water.shader.as_str(), library.mapping_size(&water), library.picture_size("nature/water")), ("water", (1.0, 1.0), Some((1, 1))));
        assert_eq!(library.mapping_size(&vmt::Material::default()), (32.0, 32.0));
        assert_eq!(library.cubemap("env_cubemap"), None, "this map has no default cubemap");
        assert_eq!(library.cubemap("maps/m/c1_2_3.vtf"), Some("maps/m/c1_2_3".to_string()));
        let ((w, h, rgba), ..) = library.panorama("maps/m/c1_2_3").unwrap();
        let at = |x: usize, y: usize| rgba[(y * 8 + x) * 4];
        assert_eq!((w, h), (8, 4));
        assert_eq!([at(0, 0), at(0, 3)], [50, 60], "the top row looks up and the bottom row down");
        assert_eq!([at(0, 1), at(2, 1), at(4, 1), at(6, 1)], [30, 10, 40, 20], "a row turns from Source's +Y through +X, an unbuilt HDR copy passed over");
    }

    #[test]
    fn the_game_texture_pictures_a_material_before_hammers() {
        let files = Loose(HashMap::from([
            ("materials/nature/sand.vmt".to_string(), b"WorldVertexTransition { $basetexture nature/sand %tooltexture nature/sand_tooltexture }".to_vec()),
            ("materials/nature/water.vmt".to_string(), b"Water { %tooltexture dev/water_tool }".to_vec()),
        ]));
        let library = Library::new(&[], &files);
        assert_eq!(library.textures("nature/sand"), ["nature/sand", "nature/sand_tooltexture"]);
        assert_eq!(library.textures("nature/water"), ["dev/water_tool"]);
    }

    #[test]
    fn props_take_vertex_light_as_sourcegd_gives_it() {
        let files = Loose(HashMap::from([
            ("materials/models/crate.vmt".to_string(), b"VertexLitGeneric { $basetexture models/crate }".to_vec()),
            ("materials/models/squirrel.vmt".to_string(), b"VertexLitGeneric { $basetexture models/squirrel $alphatest 1 }".to_vec()),
            ("materials/models/leaf.vmt".to_string(), b"VertexLitGeneric { $basetexture models/leaf $alphatest 1 $nocull 1 }".to_vec()),
            ("materials/models/glass.vmt".to_string(), b"VertexLitGeneric { $basetexture models/glass $translucent 1 $nocull 1 }".to_vec()),
            ("materials/models/neon.vmt".to_string(), b"unlitgeneric { $basetexture models/neon }".to_vec()),
            ("materials/models/lamp.vmt".to_string(), b"patch { include materials/models/crate.vmt insert { $selfillum 1 } }".to_vec()),
        ]));
        let library = Library::new(&[], &files);
        let lit = |m: &str| library.takes_vertex_light(m);
        assert!(lit("models/crate") && lit("models/leaf") && lit("models/missing"));
        assert!(!lit("models/squirrel") && !lit("models/glass") && !lit("models/neon") && !lit("models/lamp"));
        let shading = ["models/crate", "models/missing", "models/neon", "models/lamp"].map(|m| library.shading(m));
        assert_eq!(shading, [Shading::Lit, Shading::Lit, Shading::Unlit, Shading::Glow]);
    }

    #[test]
    fn alpha_tested_pictures_cut_out_at_their_reference() {
        let mut soft = animated(&[[9, 9, 9, 0], [9, 9, 9, 100], [9, 9, 9, 179], [9, 9, 9, 255]]);
        soft[16..26].copy_from_slice(&[4, 0, 1, 0, 0, 0, 0, 0, 1, 0]);
        let vmt = |body: &str| format!("LightmappedGeneric {{ $basetexture nature/pad {body} }}").into_bytes();
        let files = Loose(HashMap::from([
            ("materials/nature/pad.vtf".to_string(), soft),
            ("materials/nature/pad.vmt".to_string(), vmt("$alphatest 1")),
            ("materials/nature/thin.vmt".to_string(), vmt("$alphatest 1 $alphatestreference .3")),
            ("materials/nature/patched.vmt".to_string(), b"patch { include materials/nature/wall.vmt insert { $alphatest 1 $alphatestreference 0 } }".to_vec()),
            ("materials/nature/glow.vmt".to_string(), vmt("$alphatest 1 $additive 1")),
            ("materials/nature/glass.vmt".to_string(), vmt("$translucent 1")),
            ("materials/nature/wall.vmt".to_string(), vmt("")),
        ]));
        let library = Library::new(&[], &files);
        let alpha = |material: &str| library.picture(material, 64).map(|((_, _, rgba), ..)| rgba.chunks(4).map(|p| p[3]).collect::<Vec<_>>());
        assert_eq!(alpha("nature/pad"), Some(vec![0, 0, 255, 255]), "0.7 of full alpha when no reference is set");
        assert_eq!(alpha("nature/thin"), Some(vec![0, 255, 255, 255]));
        assert_eq!(alpha("nature/patched"), Some(vec![0, 0, 255, 255]), "a patch turns the test on, and a zero reference is the default one");
        assert_eq!(alpha("nature/glow"), Some(vec![0, 100, 179, 255]), "an additive material is not alpha tested");
        assert_eq!(alpha("nature/glass"), Some(vec![0, 100, 179, 255]), "a translucent one keeps its soft edge");
        assert_eq!(alpha("nature/wall"), Some(vec![255; 4]), "any other draws solid whatever alpha its texture carries");
    }

    #[test]
    fn pictures_carry_their_materials_color() {
        let vmt = |shader: &str, body: &str| format!("{shader} {{ $basetexture dev/grid {body} }}").into_bytes();
        let files = Loose(HashMap::from([
            ("materials/dev/grid.vtf".to_string(), animated(&[[200, 200, 200, 255]])),
            ("materials/dev/grid.vmt".to_string(), vmt("LightmappedGeneric", "")),
            ("materials/dev/orange.vmt".to_string(), b"patch { include materials/dev/grid.vmt insert { \"$color2\" \"[1 0.5 0]\" } }".to_vec()),
            ("materials/dev/prop.vmt".to_string(), vmt("VertexLitGeneric", "\"$color\" \"{255 51 0}\" \"$color2\" \".5\"")),
            ("materials/dev/bright.vmt".to_string(), vmt("UnlitGeneric", "\"$color\" \"[2 -1 1]\"")),
            ("materials/dev/broken.vmt".to_string(), vmt("UnlitGeneric", "\"$color\" \"[\"")),
        ]));
        let library = Library::new(&[], &files);
        let pixel = |material: &str| library.picture(material, 64).and_then(|((_, _, rgba), ..)| rgba.get(..4).map(<[u8]>::to_vec));
        assert_eq!(pixel("dev/orange"), Some(vec![200, 146, 0, 255]), "a brush multiplies in linear light");
        assert_eq!(pixel("dev/grid"), Some(vec![200, 200, 200, 255]), "materials sharing a texture keep their own color");
        assert_eq!(pixel("dev/prop"), Some(vec![100, 20, 0, 255]), "a prop multiplies in sRGB, by both colors");
        assert_eq!(pixel("dev/bright"), Some(vec![255, 0, 200, 255]), "colors past the range clamp");
        assert_eq!(pixel("dev/broken"), Some(vec![200, 200, 200, 255]));
    }

    #[test]
    fn only_translucent_materials_see_through() {
        let files = Loose(HashMap::from([
            ("materials/glass/pane.vmt".to_string(), b"LightmappedGeneric { $basetexture glass/pane $translucent 1 }".to_vec()),
            ("materials/glass/patched.vmt".to_string(), b"patch { include \"materials/brick/wall.vmt\" insert { $alphatest 1 } }".to_vec()),
            ("materials/glass/faded.vmt".to_string(), b"UnlitGeneric { $alpha 0.5 }".to_vec()),
            ("materials/brick/wall.vmt".to_string(), b"LightmappedGeneric { $basetexture brick/wall $translucent 0 }".to_vec()),
        ]));
        let library = Library::new(&[], &files);
        assert!(["glass/pane", "glass/patched", "glass/faded"].iter().all(|m| library.see_through(m)));
        assert!(!library.see_through("brick/wall") && !library.see_through("missing"));
    }

    #[test]
    fn reads_stored_zip_entries() {
        // A one-file zip as bspzip writes it: stored, no compression.
        let (name, body) = (b"Materials/A.vmt", b"x{}");
        let mut zip = b"PK\x03\x04".to_vec();
        zip.extend([0u8; 22]);
        zip.extend((name.len() as u16).to_le_bytes());
        zip.extend([0, 0]);
        zip.extend(name);
        zip.extend(body);
        let central = zip.len();
        zip.extend(b"PK\x01\x02");
        zip.extend([0u8; 16]);
        zip.extend((body.len() as u32).to_le_bytes());
        zip.extend((body.len() as u32).to_le_bytes());
        zip.extend((name.len() as u16).to_le_bytes());
        zip.extend([0u8; 12]);
        zip.extend(0u32.to_le_bytes());
        zip.extend(name);
        let size = zip.len() - central;
        zip.extend(b"PK\x05\x06");
        zip.extend([0u8; 6]);
        zip.extend(1u16.to_le_bytes());
        zip.extend((size as u32).to_le_bytes());
        zip.extend((central as u32).to_le_bytes());
        zip.extend([0, 0]);
        let entries = zip_entries(&zip);
        let entry = entries.get("materials/a.vmt").unwrap();
        assert_eq!(zip_read(&zip, entry, usize::MAX).as_deref(), Some(&body[..]));
        assert!(zip_entries(&zip[..zip.len() - 3]).is_empty());
    }
}
