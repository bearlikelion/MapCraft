//! Quake's BSP files, version 29, BSP2 and 2PSB, with every offset, count and index checked once on load.

use std::borrow::Cow;
use std::collections::HashMap;

use glam::DVec3;
use valve::{u16_at, u32_at};

use crate::byte_reader::{c_str, f32_at, i32_at, index, vec_at};

pub(crate) const EMPTY: i32 = -1;
pub(crate) const SOLID: i32 = -2;
pub(crate) const LAVA: i32 = -5;
pub(crate) const SKY: i32 = -6;
/// What BSPX brush lists call a player clip brush.
pub(crate) const CLIP: i32 = -8;

const LUMPS: [&str; 15] = [
    "entities",
    "planes",
    "textures",
    "vertexes",
    "visibility",
    "nodes",
    "texinfo",
    "faces",
    "lighting",
    "clipnodes",
    "leafs",
    "marksurfaces",
    "edges",
    "surfedges",
    "models",
];
const HEADER: usize = 4 + LUMPS.len() * 8;
/// Coordinates past this are not a map, and brushes are cut from squares not much larger.
const FARTHEST: f64 = 32768.0;

/// A node of either tree: its plane and the front and back children, negative for contents or leafs.
pub(crate) struct Node {
    pub(crate) plane: usize,
    pub(crate) children: [i32; 2],
}

pub(crate) struct Texinfo {
    /// Texels per unit and the offset in texels, for u and v.
    pub(crate) axes: [(DVec3, f64); 2],
    pub(crate) texture: usize,
}

pub(crate) struct Face {
    pub(crate) normal: DVec3,
    pub(crate) dist: f64,
    /// The same for every face and node side on one plane facing one way; the lowest bit turns it around.
    pub(crate) key: usize,
    pub(crate) points: Vec<DVec3>,
    pub(crate) texinfo: usize,
    /// How many lightmaps lie on each other.
    pub(crate) layers: usize,
    /// Byte offset into the lighting lump, negative for none.
    pub(crate) light: i32,
}

pub(crate) struct Model {
    pub(crate) mins: DVec3,
    pub(crate) maxs: DVec3,
    /// Roots of the drawn tree and of the player's collision tree.
    pub(crate) heads: [i32; 2],
    pub(crate) faces: std::ops::Range<usize>,
}

pub(crate) struct Bsp<'a> {
    pub(crate) format: &'static str,
    pub(crate) entities: Cow<'a, str>,
    /// Normal, distance and key of each plane.
    pub(crate) planes: Vec<(DVec3, f64, usize)>,
    pub(crate) nodes: Vec<Node>,
    /// The nodes of the player's collision tree, whose negative children are contents.
    pub(crate) clipnodes: Vec<Node>,
    /// Contents of each leaf.
    pub(crate) leafs: Vec<i32>,
    pub(crate) texinfos: Vec<Texinfo>,
    pub(crate) faces: Vec<Face>,
    pub(crate) models: Vec<Model>,
    textures: &'a [u8],
    pub(crate) lighting: &'a [u8],
    /// The same lightmaps in color, three bytes a luxel, from a BSPX lump.
    pub(crate) colored: Option<&'a [u8]>,
    /// The mapper's own brushes, from a BSPX lump.
    pub(crate) brushes: Vec<ListedBrush>,
}

pub(crate) struct ListedBrush {
    pub(crate) model: usize,
    pub(crate) contents: i32,
    pub(crate) planes: Vec<(DVec3, f64)>,
}

/// Whether the file starts like a Quake BSP.
pub(crate) fn is_quake(file: &[u8]) -> bool {
    matches!(file.get(..4), Some(b"\x1d\0\0\0" | b"BSP2" | b"2PSB" | b"\x1e\0\0\0"))
}

fn records<'a, const N: usize>(lump: &'a [u8], name: &str) -> Result<&'a [[u8; N]], String> {
    let (all, rest) = lump.as_chunks::<N>();
    if rest.is_empty() { Ok(all) } else { Err(format!("the {name} lump is cut short")) }
}

/// The lump of that name in the BSPX directory, which follows the last lump.
fn bspx<'a>(file: &'a [u8], end: usize, name: &str) -> Option<&'a [u8]> {
    let at = end.checked_next_multiple_of(4)?;
    let head = file.get(at..at.checked_add(8)?).filter(|h| h.starts_with(b"BSPX"))?;
    let count = u32_at(head, 4).min(256) as usize;
    let entry = file.get(at + 8..)?.as_chunks::<32>().0.iter().take(count).find(|e| c_str(&e[..24]) == name)?;
    let start = u32_at(entry, 24) as usize;
    file.get(start..start.checked_add(u32_at(entry, 28) as usize)?)
}

fn brush_list(lump: &[u8]) -> Option<Vec<ListedBrush>> {
    let mut out = Vec::new();
    let mut at = 0;
    while at < lump.len() {
        let head = lump.get(at..at.checked_add(16)?)?;
        let (version, model, count) = (u32_at(head, 0), u32_at(head, 4) as usize, u32_at(head, 8));
        if version != 1 {
            return None;
        }
        at += 16;
        for _ in 0..count {
            let head = lump.get(at..at.checked_add(28)?)?;
            let (lo, hi) = (vec_at(head, 0), vec_at(head, 12));
            let contents = i32::from(u16_at(head, 24) as i16);
            let sides = usize::from(u16_at(head, 26));
            at += 28;
            let extra = lump.get(at..at.checked_add(sides * 16)?)?;
            at += sides * 16;
            let mut planes = vec![(DVec3::X, hi.x), (DVec3::NEG_X, -lo.x), (DVec3::Y, hi.y), (DVec3::NEG_Y, -lo.y), (DVec3::Z, hi.z), (DVec3::NEG_Z, -lo.z)];
            planes.extend(extra.as_chunks::<16>().0.iter().map(|p| (vec_at(p, 0), f32_at(p, 12))));
            if planes.iter().any(|(n, d)| !n.is_finite() || !d.is_finite()) || planes.len() > crate::world::MAX_SIDES {
                return None;
            }
            out.push(ListedBrush { model, contents, planes });
        }
    }
    Some(out)
}

/// The key of each plane, equal for planes that lie together whichever way they face, but for the lowest bit.
fn keys(planes: &[(DVec3, f64)]) -> Vec<usize> {
    let mut seen: HashMap<[u64; 4], usize> = HashMap::new();
    planes
        .iter()
        .map(|&(n, d)| {
            let flip = n.to_array().into_iter().find(|v| *v != 0.0).is_some_and(|v| v < 0.0);
            let s = if flip { -1.0 } else { 1.0 };
            let count = seen.len();
            // Adding zero turns a negative zero positive.
            let id = *seen.entry([n.x, n.y, n.z, d].map(|v| (v * s + 0.0).to_bits())).or_insert(count);
            id * 2 + usize::from(flip)
        })
        .collect()
}

impl<'a> Bsp<'a> {
    pub(crate) fn open(file: &'a [u8]) -> Result<Self, String> {
        let (format, wide, wide_bounds) = match file.get(..4) {
            Some(b"\x1d\0\0\0") => ("Quake BSP version 29", false, false),
            Some(b"BSP2") => ("Quake BSP2", true, true),
            Some(b"2PSB") => ("Quake 2PSB", true, false),
            Some(b"\x1e\0\0\0") => return Err("this is a Half-Life map (BSP version 30), which is not supported; Quake's version 29, BSP2 and 2PSB are".into()),
            _ => return Err("not a Quake BSP file".into()),
        };
        let mut lumps = [&[][..]; LUMPS.len()];
        let mut end = HEADER;
        for (i, (slot, name)) in lumps.iter_mut().zip(LUMPS).enumerate() {
            let at = 4 + i * 8;
            let (start, len) = (index(i32_at(file, at)), index(i32_at(file, at + 4)));
            let stop = start.checked_add(len);
            *slot = stop.and_then(|stop| file.get(start..stop)).ok_or_else(|| format!("the {name} lump lies outside the file"))?;
            end = end.max(start + len);
        }
        let [entities, planes, textures, vertexes, _, nodes, texinfos, faces, lighting, clipnodes, leafs, _, edges, surfedges, models] = lumps;

        let planes: Vec<(DVec3, f64)> = records::<20>(planes, "planes")?.iter().map(|r| (vec_at(r, 0), f32_at(r, 12))).collect();
        if planes.iter().any(|(n, d)| !d.is_finite() || !(0.5..2.0).contains(&n.length())) {
            return Err("a plane has no direction".into());
        }
        let keys = keys(&planes);
        let planes: Vec<(DVec3, f64, usize)> = planes.into_iter().zip(keys).map(|((n, d), k)| (n, d, k)).collect();

        let leafs: Vec<i32> = match (wide, wide_bounds) {
            (false, _) => records::<28>(leafs, "leafs")?.iter().map(|r| i32_at(r, 0)).collect(),
            (true, false) => records::<32>(leafs, "leafs")?.iter().map(|r| i32_at(r, 0)).collect(),
            (true, true) => records::<44>(leafs, "leafs")?.iter().map(|r| i32_at(r, 0)).collect(),
        };
        // Version 29 numbers its nodes from 0 up and its leafs from 65535 down, past what a signed 16 bit number holds.
        let child = |v: u16, count: usize| if usize::from(v) < count { i32::from(v) } else { i32::from(v) - 65536 };
        let wide_node = |r: &[u8]| Node { plane: index(i32_at(r, 0)), children: [i32_at(r, 4), i32_at(r, 8)] };
        let narrow_node = |r: &[u8], count: usize| Node { plane: index(i32_at(r, 0)), children: [child(u16_at(r, 4), count), child(u16_at(r, 6), count)] };
        let nodes: Vec<Node> = match (wide, wide_bounds) {
            (false, _) => {
                let all = records::<24>(nodes, "nodes")?;
                all.iter().map(|r| narrow_node(r, all.len())).collect()
            }
            (true, false) => records::<32>(nodes, "nodes")?.iter().map(|r| wide_node(r)).collect(),
            (true, true) => records::<44>(nodes, "nodes")?.iter().map(|r| wide_node(r)).collect(),
        };
        let clipnodes: Vec<Node> = if wide {
            records::<12>(clipnodes, "clipnodes")?.iter().map(|r| wide_node(r)).collect()
        } else {
            let all = records::<8>(clipnodes, "clipnodes")?;
            all.iter().map(|r| narrow_node(r, all.len())).collect()
        };
        for (list, name, leafs) in [(&nodes, "nodes", leafs.len()), (&clipnodes, "clipnodes", usize::MAX)] {
            let good = |c: i32| if c < 0 { index(-(c + 1)) < leafs } else { index(c) < list.len() };
            if list.iter().any(|n| n.plane >= planes.len() || !n.children.iter().all(|&c| good(c))) {
                return Err(format!("the {name} lump points outside the file"));
            }
        }

        let vertexes: Vec<DVec3> = records::<12>(vertexes, "vertexes")?.iter().map(|r| vec_at(r, 0)).collect();
        if vertexes.iter().any(|v| !v.is_finite() || v.abs().max_element() > FARTHEST) {
            return Err(format!("a corner lies farther than {FARTHEST} units from the middle of the map"));
        }
        let edges: Vec<[u32; 2]> = if wide {
            records::<8>(edges, "edges")?.iter().map(|r| [u32_at(r, 0), u32_at(r, 4)]).collect()
        } else {
            records::<4>(edges, "edges")?.iter().map(|r| [u32::from(u16_at(r, 0)), u32::from(u16_at(r, 2))]).collect()
        };
        let surfedges = records::<4>(surfedges, "surfedges")?;
        let texinfos: Vec<Texinfo> = records::<40>(texinfos, "texinfo")?
            .iter()
            .map(|r| Texinfo { axes: [(vec_at(r, 0), f32_at(r, 12)), (vec_at(r, 16), f32_at(r, 28))], texture: index(i32_at(r, 32)) })
            .collect();
        if texinfos.iter().flat_map(|t| &t.axes).any(|(v, w)| !v.is_finite() || !w.is_finite()) {
            return Err("a texture axis is not a number".into());
        }

        let mut corners = 0usize;
        let mut face = |[plane, side, first, count, texinfo]: [usize; 5], tail: &[u8]| -> Option<Face> {
            // Faces own their edges, so more corners than edges means they point at the same ones to blow the file up.
            corners = corners.checked_add(count).filter(|c| *c <= surfedges.len())?;
            let &(normal, dist, key) = planes.get(plane)?;
            texinfos.get(texinfo)?;
            let points: Option<Vec<DVec3>> = surfedges
                .get(first..first.checked_add(count)?)?
                .iter()
                .map(|e| {
                    let e = i32_at(e, 0);
                    let [a, b] = *edges.get(e.unsigned_abs() as usize)?;
                    vertexes.get(if e >= 0 { a } else { b } as usize).copied()
                })
                .collect();
            let (normal, dist, key) = if side == 0 { (normal, dist, key) } else { (-normal, -dist, key ^ 1) };
            Some(Face { normal, dist, key, points: points?, texinfo, layers: tail.iter().take(4).take_while(|s| **s != 255).count(), light: i32_at(tail, 4) })
        };
        let faces: Option<Vec<Face>> = if wide {
            records::<28>(faces, "faces")?.iter().map(|r| face([0, 4, 8, 12, 16].map(|at| index(i32_at(r, at))), &r[20..])).collect()
        } else {
            let short = |r: &[u8], at: usize| usize::from(u16_at(r, at));
            records::<20>(faces, "faces")?.iter().map(|r| face([short(r, 0), short(r, 2), index(i32_at(r, 4)), short(r, 8), short(r, 10)], &r[12..])).collect()
        };
        let faces = faces.ok_or("the faces lump points outside the file")?;

        let models: Option<Vec<Model>> = records::<64>(models, "models")?
            .iter()
            .map(|r| {
                let heads = [i32_at(r, 36), i32_at(r, 40)];
                let first = index(i32_at(r, 56));
                let range = first..first.checked_add(index(i32_at(r, 60)))?;
                let (mins, maxs) = (vec_at(r, 0), vec_at(r, 12));
                let good = faces.get(range.clone()).is_some()
                    && (if heads[0] < 0 { index(-(heads[0] + 1)) < leafs.len() } else { index(heads[0]) < nodes.len() })
                    && mins.is_finite()
                    && maxs.is_finite();
                good.then_some(Model { mins, maxs, heads, faces: range })
            })
            .collect();
        let models = models.ok_or("the models lump points outside the file")?;
        if models.is_empty() {
            return Err("the file holds no world".into());
        }

        let colored = bspx(file, end, "RGBLIGHTING").filter(|l| l.len() / 3 >= lighting.len());
        let brushes = bspx(file, end, "BRUSHLIST").and_then(brush_list).unwrap_or_default();
        Ok(Bsp { format, entities: c_str(entities), planes, nodes, clipnodes, leafs, texinfos, faces, models, textures, lighting, colored, brushes })
    }

    /// The name and data of each embedded texture; `None` for the ones the compiler could not find.
    pub(crate) fn textures(&self) -> Vec<Option<(String, &'a [u8])>> {
        let count = index(i32_at(self.textures, 0)).min(self.textures.len() / 4);
        (0..count)
            .map(|i| {
                let lump = self.textures.get(index(i32_at(self.textures, 4 + i * 4))..).filter(|l| l.len() >= 40)?;
                Some((c_str(&lump[..16]).trim().to_ascii_lowercase(), lump))
            })
            .collect()
    }
}
