//! `.tex` textures: a `CStaticTexture` holding raw pixels with a full mip chain, largest level first.

use crate::meta::{Meta, Value};

const MAX_SIDE: u32 = 4096;

/// Width, height and RGBA8 pixels, rows top to bottom, and the size of the texture's largest level.
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    pub full: (u32, u32),
}

impl Picture {
    pub fn average(&self) -> (u8, u8, u8) {
        let n = (self.rgba.len() / 4).max(1) as u64;
        let sum = self.rgba.as_chunks::<4>().0.iter().fold([0u64; 3], |s, p| [s[0] + u64::from(p[0]), s[1] + u64::from(p[1]), s[2] + u64::from(p[2])]);
        let [r, g, b] = sum.map(|c| (c / n) as u8);
        (r, g, b)
    }
}

#[derive(Clone, Copy)]
enum Layout {
    Dxt(u8),
    Bgr,
    Bgra,
    Gray,
}

impl Layout {
    fn of(format: i64) -> Option<Self> {
        Some(match format {
            9 => Layout::Dxt(1),
            10 => Layout::Dxt(5),
            11 => Layout::Dxt(3),
            2 | 4 => Layout::Bgr,
            3 | 5 | 12 => Layout::Bgra,
            7 | 8 => Layout::Gray,
            _ => return None,
        })
    }

    fn level_bytes(self, w: u32, h: u32) -> usize {
        let (w, h) = (w as usize, h as usize);
        match self {
            Layout::Dxt(1) => w.div_ceil(4) * h.div_ceil(4) * 8,
            Layout::Dxt(_) => w.div_ceil(4) * h.div_ceil(4) * 16,
            Layout::Bgr => w * h * 3,
            Layout::Bgra => w * h * 4,
            Layout::Gray => w * h,
        }
    }
}

fn texture<'a>(meta: &Meta<'a>) -> Option<Value<'a>> {
    ["CStaticTexture", "CLightmapTexture"].iter().flat_map(|c| meta.of_class(c)).find_map(|id| meta.object(id))
}

/// Decodes the largest mip level no bigger than `max` on a side.
pub fn decode(data: &[u8], max: u32) -> Result<Picture, String> {
    let meta = Meta::parse(data)?;
    let tex = texture(&meta).ok_or("holds no texture")?;
    let side = |m: &str| tex.get(m).and_then(Value::int).and_then(|v| u32::try_from(v).ok()).filter(|v| (1..=MAX_SIDE).contains(v)).ok_or("has a bad size");
    let (w, h) = (side("CBaseTexture.1")?, side("CBaseTexture.2")?);
    let format = tex.get("CBaseTexture.6").and_then(Value::int).unwrap_or(-1);
    let layout = Layout::of(format).ok_or_else(|| format!("texture format {format} is not supported"))?;
    let Some(Value::Bytes(blob)) = tex.get("CBaseTexture.18") else { return Err("has no pixels".into()) };
    let inflated;
    let blob: &[u8] = if blob.starts_with(&[0x78, 0x9c]) {
        inflated = miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(blob, 64 << 20).map_err(|_| "has damaged pixels")?;
        &inflated
    } else {
        blob
    };
    let (mut lw, mut lh, mut at) = (w, h, 0usize);
    while lw.max(lh) > max.max(1) && blob.len() >= at + layout.level_bytes(lw, lh) + layout.level_bytes((lw / 2).max(1), (lh / 2).max(1)) {
        at += layout.level_bytes(lw, lh);
        lw = (lw / 2).max(1);
        lh = (lh / 2).max(1);
    }
    let level = blob.get(at..at + layout.level_bytes(lw, lh)).ok_or("has too few pixels")?;
    let (uw, uh) = (lw as usize, lh as usize);
    let rgba = match layout {
        Layout::Dxt(kind) => valve::vtf::dxt(level, kind, uw, uh).ok_or("has bad compressed pixels")?,
        Layout::Bgr => level.as_chunks::<3>().0.iter().flat_map(|p| [p[2], p[1], p[0], 255]).collect(),
        Layout::Bgra => level.as_chunks::<4>().0.iter().flat_map(|p| [p[2], p[1], p[0], p[3]]).collect(),
        Layout::Gray => level.iter().flat_map(|&v| [v, v, v, 255]).collect(),
    };
    Ok(Picture { width: lw, height: lh, rgba, full: (w, h) })
}
