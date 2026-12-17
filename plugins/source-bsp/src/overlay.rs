//! Overlays and static infodecals as `decal` entities, laid out as SourceGD's `build_overlays` and `build_decals` lay them.

use std::borrow::Cow;

use glam::{DMat3, DQuat, DVec3, EulerRot};
use valve::{Library, tokens, u16_at, value};

use crate::bsp::{Bsp, DISP_VERTS, DISPINFO, EDGES, FACES, MODELS, SURFEDGES, TEXINFO, Texinfo, VERTEXES, raw_material_name, unpatch};
use crate::byte_reader::{f32_at, i16_at, i32_at, index, vec_at};
use crate::key_values::{key, number, vector};
use crate::mapcraft::plugin::types::Entity;
use crate::world::{Bounds, area, chop};

pub(crate) const CLASS: &str = "decal";
const OVERLAYS: usize = 45;
const OVERLAY_SIZE: usize = 352;
/// Face slots in each overlay record, used or not.
const OVERLAY_FACES: usize = 64;
const FACE_SIZE: usize = 56;
const DISPINFO_SIZE: usize = 176;
const DISP_VERT_SIZE: usize = 20;
/// Surface flags of faces that take no decal: 2D and 3D sky, nodraw and nodecals.
const NO_DECALS: i32 = 0x2 | 0x4 | 0x80 | 0x2000;
/// Source stamps a static decal on every face this near its origin.
const DECAL_DISTANCE: f64 = 4.0;
/// How far past the faces it lies on an overlay's decal reaches, so rounding never drops one.
const SLACK: f64 = 1.0;
const MAX_DEPTH: f64 = 4096.0;
/// The largest decal MapCraft keeps; a `$decalscale` that asks for more is not believed.
const MAX_SIZE: f64 = 65536.0;

/// The BSP's faces: outlines, planes and surface flags.
pub(crate) struct Faces<'a> {
    planes: &'a [(DVec3, f64)],
    faces: Cow<'a, [u8]>,
    vertexes: Vec<DVec3>,
    edges: Vec<[usize; 2]>,
    surfedges: Vec<i32>,
    flags: Vec<i32>,
    dispinfo: Cow<'a, [u8]>,
    disp_verts: Cow<'a, [u8]>,
    /// First face and face count of the world model.
    world: (usize, usize),
}

impl<'a> Faces<'a> {
    pub(crate) fn read(bsp: &Bsp<'a>, planes: &'a [(DVec3, f64)]) -> Result<Self, String> {
        let models = bsp.lump(MODELS)?;
        Ok(Self {
            planes,
            faces: bsp.lump(FACES)?,
            vertexes: bsp.lump(VERTEXES)?.as_chunks::<12>().0.iter().map(|r| vec_at(r, 0)).collect(),
            edges: bsp.lump(EDGES)?.as_chunks::<4>().0.iter().map(|r| [usize::from(u16_at(r, 0)), usize::from(u16_at(r, 2))]).collect(),
            surfedges: bsp.lump(SURFEDGES)?.as_chunks::<4>().0.iter().map(|r| i32_at(r, 0)).collect(),
            flags: bsp.lump(TEXINFO)?.as_chunks::<72>().0.iter().map(|r| i32_at(r, 64)).collect(),
            dispinfo: bsp.lump(DISPINFO)?,
            disp_verts: bsp.lump(DISP_VERTS)?,
            world: (index(i32_at(&models, 40)), index(i32_at(&models, 44))),
        })
    }

    fn face(&self, i: usize) -> Option<&[u8; FACE_SIZE]> {
        self.faces.as_chunks::<FACE_SIZE>().0.get(i)
    }

    fn plane(&self, face: &[u8]) -> Option<(DVec3, f64)> {
        self.planes.get(usize::from(u16_at(face, 0))).copied().filter(|p| p.0.is_finite() && p.1.is_finite())
    }

    /// The face's outline; empty when an edge or vertex is missing.
    fn outline(&self, face: &[u8]) -> Vec<DVec3> {
        let (first, count) = (index(i32_at(face, 4)), usize::try_from(i16_at(face, 8)).unwrap_or(0));
        let point = |k: usize| {
            let edge = *self.surfedges.get(first.checked_add(k)?)?;
            let [a, b] = *self.edges.get(index(edge.checked_abs()?))?;
            self.vertexes.get(if edge >= 0 { a } else { b }).copied().filter(|p| p.is_finite())
        };
        (0..count).map(point).collect::<Option<Vec<DVec3>>>().unwrap_or_default()
    }

    /// How far a displaced face's surface leaves its plane at most; `None` for a flat face.
    fn rise(&self, face: &[u8]) -> Option<f64> {
        let info = self.dispinfo.get(usize::try_from(i16_at(face, 12)).ok()?.checked_mul(DISPINFO_SIZE)?..)?.get(..DISPINFO_SIZE)?;
        let side = (1usize << u32::try_from(i32_at(info, 20)).ok().filter(|p| (2..=4).contains(p))?) + 1;
        let verts = self.disp_verts.get(index(i32_at(info, 12)).checked_mul(DISP_VERT_SIZE)?..)?.get(..side * side * DISP_VERT_SIZE)?;
        Some(verts.as_chunks::<DISP_VERT_SIZE>().0.iter().map(|v| f32_at(v, 12).abs()).filter(|d| d.is_finite()).fold(0.0, f64::max))
    }
}

/// A rectangle on a surface: its middle, the way it faces, the picture's right, and its width and height.
struct Rect {
    center: DVec3,
    normal: DVec3,
    right: DVec3,
    size: (f64, f64),
}

impl Rect {
    fn up(&self) -> DVec3 {
        self.normal.cross(self.right)
    }

    /// The part of `outline` inside the rectangle, seen along its normal.
    fn cut(&self, outline: &[DVec3]) -> Vec<DVec3> {
        let up = self.up();
        let sides = [(self.right, self.size.0), (-self.right, self.size.0), (up, self.size.1), (-up, self.size.1)];
        sides.into_iter().fold(outline.to_vec(), |w, (axis, size)| chop(&w, axis, axis.dot(self.center) + size / 2.0))
    }

    fn entity(&self, material: &str, depth: f64, uv: [f64; 4], order: u16) -> (Entity, Bounds) {
        let (yaw, pitch, roll) = DQuat::from_mat3(&DMat3::from_cols(self.normal, self.right, self.up())).to_euler(EulerRot::ZYX);
        let list = |v: &[f64]| v.iter().map(|n| number(*n)).collect::<Vec<_>>().join(" ");
        let properties = [
            ("origin", list(&self.center.to_array())),
            ("angles", list(&[pitch.to_degrees(), yaw.to_degrees().rem_euclid(360.0), roll.to_degrees()])),
            ("material", material.to_string()),
            ("width", number(self.size.0)),
            ("height", number(self.size.1)),
            ("depth", number(depth.clamp(SLACK, MAX_DEPTH))),
            ("uv", list(&uv)),
            ("order", order.to_string()),
        ];
        let reach = (self.right * self.size.0 + self.up() * self.size.1).abs() / 2.0;
        let entity = Entity {
            classname: CLASS.into(),
            properties: properties.into_iter().map(|(k, v)| (k.to_string(), v)).collect(),
            connections: Vec::new(),
            brushes: Vec::new(),
        };
        (entity, (self.center - reach, self.center + reach))
    }
}

/// Each overlay as a decal with its bounds, and how many were not rectangles and came in as the nearest one.
pub(crate) fn overlays(bsp: &Bsp, texinfos: &[Texinfo], faces: &Faces) -> Result<(Vec<(Entity, Bounds)>, usize), String> {
    let lump = bsp.lump(OVERLAYS)?;
    let mut out = Vec::new();
    let mut skewed = 0;
    for r in lump.as_chunks::<OVERLAY_SIZE>().0 {
        let Some(texinfo) = usize::try_from(i16_at(r, 4)).ok().and_then(|t| texinfos.get(t)) else { continue };
        let packed = u16_at(r, 6);
        let at = 8 + OVERLAY_FACES * 4;
        let (u, v) = ([f32_at(r, at), f32_at(r, at + 4)], [f32_at(r, at + 8), f32_at(r, at + 12)]);
        let points = [0, 1, 2, 3].map(|c| vec_at(r, at + 16 + c * 12));
        let (origin, normal) = (vec_at(r, at + 64), vec_at(r, at + 76).normalize_or_zero());
        let basis_u = DVec3::new(points[0].z, points[1].z, points[2].z);
        let basis_v = if points[3].z == 1.0 { -normal.cross(basis_u) } else { normal.cross(basis_u) };
        // The corners at (u0, v0), (u0, v1), (u1, v1) and (u1, v0), as SourceGD's `build_overlays` places them.
        let corners = points.map(|p| origin + basis_u * p.x + basis_v * p.y);
        let flat = |d: DVec3| d - normal * d.dot(normal);
        let across = flat(corners[3] - corners[0] + corners[2] - corners[1]) / 2.0;
        let down = flat(corners[1] - corners[0] + corners[2] - corners[3]) / 2.0;
        let (width, height) = (across.length(), down.length());
        let numbers = corners.iter().all(|c| c.is_finite()) && u.iter().chain(&v).all(|n| n.is_finite());
        if !numbers || normal == DVec3::ZERO || !(width > 1e-3 && height > 1e-3) {
            continue;
        }
        let (center, side) = (corners.iter().sum::<DVec3>() / 4.0, normal.cross(across / width));
        let flipped = down.dot(side) > 0.0;
        let (half_across, half_down) = (across / 2.0, side * if flipped { height / 2.0 } else { -height / 2.0 });
        let fitted = [-half_across - half_down, -half_across + half_down, half_across + half_down, half_across - half_down];
        let off = corners.iter().zip(fitted).map(|(c, f)| c.distance(center + f)).fold(0.0, f64::max);
        skewed += usize::from(off > (width.max(height) * 0.02).max(1.0));
        let uv = if flipped { [u[0], v[1], u[1], v[0]] } else { [u[0], v[0], u[1], v[1]] };
        // A picture that would hang upside down is the same picture turned half way round, which keeps `uv` near "0 0 1 1".
        let (right, uv) = if uv[1] > uv[3] { (-across / width, [uv[2], uv[3], uv[0], uv[1]]) } else { (across / width, uv) };
        let rect = Rect { center, normal, right, size: (width, height) };
        let mut reach: f64 = 0.0;
        for k in 0..usize::from(packed & 0x3FFF).min(OVERLAY_FACES) {
            let Some(face) = usize::try_from(i32_at(r, 8 + k * 4)).ok().and_then(|f| faces.face(f)) else { continue };
            let rise = faces.rise(face).unwrap_or(0.0);
            reach = rect.cut(&faces.outline(face)).iter().map(|p| normal.dot(*p - rect.center).abs() + rise).fold(reach, f64::max);
        }
        out.push(rect.entity(&texinfo.material, reach + SLACK, uv, packed >> 14));
    }
    Ok((out, skewed))
}

/// R_DecalComputeBasis as SourceGD's `decal_basis` has it: the picture's right on a surface facing `normal`.
fn decal_right(normal: DVec3) -> DVec3 {
    if normal.z.abs() > std::f64::consts::FRAC_1_SQRT_2 { normal.cross(DVec3::X.cross(normal)) } else { normal.cross(DVec3::NEG_Z) }.normalize_or_zero()
}

/// A material's size as a decal: its texture's size times its `$decalscale`.
pub(crate) fn decal_size(material: &str, library: &Library) -> Option<(f64, f64)> {
    let (w, h) = library.picture(material, 64)?.2;
    let vmt = library.read(&format!("materials/{material}.vmt")).unwrap_or_default();
    let text = String::from_utf8_lossy(&vmt);
    let scale = value(&tokens(&text), "$decalscale").and_then(|s| s.trim().parse::<f64>().ok()).filter(|s| s.is_finite() && *s > 0.0).unwrap_or(1.0);
    Some((f64::from(w) * scale, f64::from(h) * scale)).filter(|s| s.0.min(s.1) > 0.0 && s.0.max(s.1) <= MAX_SIZE)
}

/// One decal for each way the world's faces around a static `infodecal` look; none when it is named, so stamped later, or touches nothing.
pub(crate) fn infodecal(keys: &[(String, String)], faces: &Faces, size_of: &mut dyn FnMut(&str) -> Option<(f64, f64)>) -> Vec<(Entity, Bounds)> {
    if key(keys, "targetname").is_some_and(|n| !n.trim().is_empty()) {
        return Vec::new();
    }
    let material = unpatch(&raw_material_name(key(keys, "texture").unwrap_or_default())).to_string();
    let Some(size) = size_of(&material) else { return Vec::new() };
    let origin = vector(key(keys, "origin"));
    let mut found: Vec<(Rect, f64)> = Vec::new();
    for i in faces.world.0..faces.world.0.saturating_add(faces.world.1) {
        let Some(face) = faces.face(i) else { break };
        let (Some((normal, dist)), Some(flags)) = (faces.plane(face), usize::try_from(i16_at(face, 10)).ok().and_then(|t| faces.flags.get(t))) else {
            continue;
        };
        // ponytail: a displaced face takes the decal by its flat outline and greatest rise, not triangle by triangle as R_DecalLeaf does.
        let depth = faces.rise(face).map_or(DECAL_DISTANCE, |rise| size.0.max(size.1) / 2.0 + rise);
        if flags & NO_DECALS != 0 || (normal.dot(origin) - dist).abs() >= depth || found.iter().any(|(r, d)| r.normal.dot(normal) > 0.999 && *d >= depth) {
            continue;
        }
        let rect = Rect { center: origin, normal, right: decal_right(normal), size };
        if rect.right != DVec3::ZERO && area(&rect.cut(&faces.outline(face))) > 1e-3 {
            found.retain(|(r, _)| r.normal.dot(normal) <= 0.999);
            found.push((rect, depth));
        }
    }
    found.iter().map(|(rect, depth)| rect.entity(&material, *depth, [0.0, 0.0, 1.0, 1.0], 0)).collect()
}
