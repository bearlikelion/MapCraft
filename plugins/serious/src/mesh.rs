//! Model meshes: a `CModelConfiguration`'s render meshes (`CRenderMesh`) read into triangles, with each surface's
//! color texture from its shader preset. Vertex data sits planar in `GFXHANDLE` byte buffers.

use crate::meta::{Meta, Value};

/// Element codes of the streams a surface reads.
const INDEX: i64 = 135;
const FLOAT3: i64 = 133;
const FLOAT2: i64 = 132;
/// Vertices and triangles one surface may have.
const MAX_ELEMENTS: usize = 1 << 21;
/// Mesh files a model may point to through others.
const MAX_FILES: usize = 8;

/// A surface's triangles in the engine's own space: meters, Y up, counter-clockwise fronts.
pub struct Surface {
    pub positions: Vec<[f32; 3]>,
    pub uvs: Vec<[f32; 2]>,
    pub triangles: Vec<[u32; 3]>,
    /// The color texture's path, such as `Content/SeriousSamHD/Textures/Levels/Karnak/Wall_04g_CM.tex`.
    pub texture: Option<String>,
}

/// Reads files of the game by path.
pub type Read<'r> = &'r dyn Fn(&str) -> Option<Vec<u8>>;

/// The first object of `class` in a file of the game.
fn first_of<'a>(meta: &Meta<'a>, class: &str) -> Option<u32> {
    meta.of_class(class).into_iter().next()
}

/// The model's surfaces: every mesh instance's most detailed level.
pub fn model_surfaces(meta: &Meta, config: u32, read: Read) -> Vec<Surface> {
    let Some(cfg) = meta.object(config) else { return Vec::new() };
    let mut out = Vec::new();
    for instance in cfg.get("CModelConfiguration.3").map(Value::list).unwrap_or_default() {
        let Some(mesh) = instance.get("CMeshInstance.1").and_then(Value::id) else { continue };
        if let Some(file) = meta.file_of(mesh) {
            let Some(data) = read(file) else { continue };
            let Ok(other) = Meta::parse(&data) else { continue };
            if let Some(m) = first_of(&other, "CMesh") {
                out.extend(mesh_surfaces(&other, m, read, 1));
            }
        } else {
            out.extend(mesh_surfaces(meta, mesh, read, 1));
        }
    }
    out
}

/// A model file's surfaces.
pub fn file_surfaces(data: &[u8], read: Read) -> Result<Vec<Surface>, String> {
    let meta = Meta::parse(data)?;
    if let Some(cfg) = first_of(&meta, "CModelConfiguration") {
        return Ok(model_surfaces(&meta, cfg, read));
    }
    let mesh = first_of(&meta, "CMesh").ok_or("holds no model or mesh")?;
    Ok(mesh_surfaces(&meta, mesh, read, 1))
}

fn mesh_surfaces<'a>(meta: &Meta<'a>, mesh: u32, read: Read, depth: usize) -> Vec<Surface> {
    if depth > MAX_FILES {
        return Vec::new();
    }
    let Some(render) = meta.object(mesh).and_then(|m| m.get("CMesh.1").and_then(Value::id)).and_then(|r| meta.object(r)) else { return Vec::new() };
    let buffers = |member: &str| -> Vec<Option<&'a [u8]>> {
        render
            .get(member)
            .map(Value::list)
            .unwrap_or_default()
            .iter()
            .map(|h| match meta.object(h.get("VBufferHolder.1").and_then(Value::id)?)?.get("GFXHANDLE.2")? {
                Value::Bytes(b) => Some(*b),
                _ => None,
            })
            .collect()
    };
    let (index_buffers, vertex_buffers) = (buffers("CRenderMesh.12"), buffers("CRenderMesh.13"));
    let buffer = |list: &[Option<&'a [u8]>], n: i64| usize::try_from(n).ok().and_then(|i| list.get(i).copied().flatten());
    let Some(lod) = render.get("CRenderMesh.5").and_then(|l| l.list().first()) else { return Vec::new() };
    let surfaces = lod.get("CRenderMeshLOD.9").or_else(|| lod.get("CRenderMeshLOD.5")).map(Value::list).unwrap_or_default();
    let mut out = Vec::new();
    for s in surfaces {
        let count = |m: &str| s.get(m).and_then(Value::int).and_then(|v| usize::try_from(v).ok()).filter(|v| *v <= MAX_ELEMENTS);
        let (Some(tris), Some(verts)) = (count("CRenderMeshSurface.2"), count("CRenderMeshSurface.3")) else { continue };
        let path = |p: &Value| -> Option<(i64, i64, usize)> {
            let code = p.get("CRenderMeshElementPath.1")?.int()?;
            let buffer = p.get("CRenderMeshElementPath.2")?.int()?;
            let at = usize::try_from(p.get("CRenderMeshElementPath.3")?.int()?).ok()?;
            (code != 0 && buffer != 255).then_some((code, buffer, at))
        };
        let Some((INDEX, ibuf, iat)) = s.get("CRenderMeshSurface.6").and_then(path) else { continue };
        let Some((FLOAT3, pbuf, pat)) = s.get("CRenderMeshSurface.7").and_then(path) else { continue };
        let Some(index_bytes) = buffer(&index_buffers, ibuf).and_then(|b| b.get(iat..iat + tris * 6)) else { continue };
        let Some(pos_bytes) = buffer(&vertex_buffers, pbuf).and_then(|b| b.get(pat..pat + verts * 12)) else { continue };
        let positions: Vec<[f32; 3]> = pos_bytes.as_chunks::<12>().0.iter().map(|c| floats::<3>(c)).collect();
        let triangles: Vec<[u32; 3]> = index_bytes
            .as_chunks::<6>()
            .0
            .iter()
            .map(|c| [0, 2, 4].map(|k| u32::from(u16::from_le_bytes([c[k], c[k + 1]]))))
            .filter(|t| t.iter().all(|&i| (i as usize) < verts))
            .collect();
        let (texture, uv_map) = s.get("CRenderMeshSurface.16").and_then(Value::id).map(|p| preset_texture(meta, p, read)).unwrap_or_default();
        let ids: Vec<i64> = s.get("CRenderMeshSurface.12").map(Value::list).unwrap_or_default().iter().filter_map(Value::int).collect();
        let streams: Vec<Option<(i64, i64, usize)>> = s.get("CRenderMeshSurface.14").map(Value::list).unwrap_or_default().iter().map(path).collect();
        let slot = uv_map.and_then(|m| ids.iter().position(|&id| id == m)).unwrap_or(0);
        let uvs = streams
            .get(slot)
            .copied()
            .flatten()
            .filter(|(code, _, _)| *code == FLOAT2)
            .and_then(|(_, b, at)| buffer(&vertex_buffers, b)?.get(at..at + verts * 8))
            .map(|u| u.as_chunks::<8>().0.iter().map(|c| floats::<2>(c)).collect())
            .unwrap_or_else(|| vec![[0.0; 2]; verts]);
        out.push(Surface { positions, uvs, triangles, texture });
    }
    out
}

fn floats<const N: usize>(b: &[u8]) -> [f32; N] {
    std::array::from_fn(|i| b.get(i * 4..i * 4 + 4).and_then(|s| s.try_into().ok()).map_or(0.0, f32::from_le_bytes))
}

/// A preset's color texture and the UV map it reads, from the preset in this file or in its `.mtr`.
fn preset_texture(meta: &Meta, preset: u32, read: Read) -> (Option<String>, Option<i64>) {
    if let Some(file) = meta.file_of(preset) {
        let Some(data) = read(file) else { return (None, None) };
        let Ok(other) = Meta::parse(&data) else { return (None, None) };
        return first_of(&other, "CShaderPreset").map(|p| local_preset(&other, p)).unwrap_or_default();
    }
    local_preset(meta, preset)
}

/// Texture arguments that are not the color picture: normal, specular, height and mask maps.
fn is_color(path: &str) -> bool {
    let stem = path.rsplit_once('.').map_or(path, |(s, _)| s).to_ascii_lowercase();
    !["_nm", "_sm", "_hm", "_dm", "_gm", "_mask", "_spec", "_normal", "_bump", "_em"].iter().any(|s| stem.ends_with(s))
}

fn local_preset(meta: &Meta, preset: u32) -> (Option<String>, Option<i64>) {
    let Some(p) = meta.object(preset) else { return (None, None) };
    for config in p.get("CShaderPreset.1").map(Value::list).unwrap_or_default() {
        let Some(args) = config.get("CShaderConfig.2").and_then(Value::id).and_then(|a| meta.object(a)) else { continue };
        let members = args.members();
        for (i, (_, v)) in members.iter().enumerate() {
            let Some(tex) = v.get("CShaderArgValTexture.1").and_then(Value::id) else { continue };
            let Some(path) = meta.file_of(tex).filter(|f| f.to_ascii_lowercase().ends_with(".tex") && is_color(f)) else { continue };
            let uv = members.get(i + 1).and_then(|(_, n)| n.get("CShaderArgValUVMap.1")).and_then(Value::int);
            return (Some(path.to_string()), uv);
        }
    }
    (None, None)
}
