//! Decodes one picture from a Valve texture (VTF): one frame, one face, the largest mip that fits; and encodes a picture as one.

const RGBA8888: u32 = 0;
const ABGR8888: u32 = 1;
const RGB888: u32 = 2;
const BGR888: u32 = 3;
const I8: u32 = 5;
const IA88: u32 = 6;
const ARGB8888: u32 = 11;
const BGRA8888: u32 = 12;
const DXT1: u32 = 13;
const DXT3: u32 = 14;
const DXT5: u32 = 15;
const BGRX8888: u32 = 16;
const DXT1_ONEBITALPHA: u32 = 20;
const RGBA16161616F: u32 = 24;
const ENVMAP: u32 = 0x4000;

/// Width, height and RGBA8 pixels, rows top to bottom.
pub type Picture = (u32, u32, Vec<u8>);

fn u8_at(b: &[u8], at: usize) -> usize {
    usize::from(b.get(at).copied().unwrap_or(0))
}

fn u16_at(b: &[u8], at: usize) -> usize {
    u8_at(b, at) | u8_at(b, at + 1) << 8
}

fn u32_at(b: &[u8], at: usize) -> u32 {
    (u16_at(b, at) | u16_at(b, at + 2) << 16) as u32
}

/// Bytes of one `w` by `h` image, or `None` for a format this reader doesn't know.
fn image_size(format: u32, w: usize, h: usize) -> Option<usize> {
    let blocks = w.div_ceil(4).max(1).checked_mul(h.div_ceil(4).max(1))?;
    let bytes = match format {
        DXT1 | DXT1_ONEBITALPHA => return blocks.checked_mul(8),
        DXT3 | DXT5 => return blocks.checked_mul(16),
        I8 | 7 | 8 => 1,
        4 | IA88 | 17 | 18 | 19 | 21 | 22 => 2,
        RGB888 | BGR888 | 9 | 10 => 3,
        RGBA8888 | ABGR8888 | ARGB8888 | BGRA8888 | BGRX8888 | 23 | 26 => 4,
        24 | 25 => 8,
        _ => return None,
    };
    w.checked_mul(h)?.checked_mul(bytes)
}

fn rgb565(c: usize) -> [u8; 3] {
    let (r, g, b) = ((c >> 11) & 31, (c >> 5) & 63, c & 31);
    [(r << 3 | r >> 2) as u8, (g << 2 | g >> 4) as u8, (b << 3 | b >> 2) as u8]
}

/// The 16 pixels of a DXT color block; `alpha_mode` allows DXT1's transparent fourth color.
fn color_block(block: &[u8], alpha_mode: bool) -> [[u8; 4]; 16] {
    let (c0, c1) = (u16_at(block, 0), u16_at(block, 2));
    let (a, b) = (rgb565(c0).map(u32::from), rgb565(c1).map(u32::from));
    let mix = |wa: u32, wb: u32| {
        let [r, g, bl] = [0, 1, 2].map(|i| ((a[i] * wa + b[i] * wb) / (wa + wb)) as u8);
        [r, g, bl, 255]
    };
    let palette = if c0 > c1 || !alpha_mode { [mix(1, 0), mix(0, 1), mix(2, 1), mix(1, 2)] } else { [mix(1, 0), mix(0, 1), mix(1, 1), [0, 0, 0, 0]] };
    let bits = u32_at(block, 4);
    std::array::from_fn(|i| palette[((bits >> (2 * i)) & 3) as usize])
}

fn dxt5_alpha(block: &[u8]) -> [u8; 16] {
    let (a0, a1) = (u8_at(block, 0), u8_at(block, 1));
    let mut table = [a0, a1, 0, 0, 0, 0, 0, 255];
    if a0 > a1 {
        for (k, slot) in table.iter_mut().enumerate().skip(2) {
            *slot = ((8 - k) * a0 + (k - 1) * a1) / 7;
        }
    } else {
        for (k, slot) in table.iter_mut().enumerate().take(6).skip(2) {
            *slot = ((6 - k) * a0 + (k - 1) * a1) / 5;
        }
    }
    let bits = (2..8).rev().fold(0u64, |acc, i| acc << 8 | u8_at(block, i) as u64);
    std::array::from_fn(|i| table[((bits >> (3 * i)) & 7) as usize] as u8)
}

/// RGBA8 pixels of DXT1, DXT3 or DXT5 blocks (`kind` 1, 3 or 5), as DDS files hold them; `None` for another kind.
pub fn dxt(data: &[u8], kind: u8, w: usize, h: usize) -> Option<Vec<u8>> {
    let format = match kind {
        1 => DXT1,
        3 => DXT3,
        5 => DXT5,
        _ => return None,
    };
    Some(decode_dxt(data, format, w, h))
}

fn decode_dxt(data: &[u8], format: u32, w: usize, h: usize) -> Vec<u8> {
    let stride = if matches!(format, DXT3 | DXT5) { 16 } else { 8 };
    let mut out = vec![0u8; w * h * 4];
    for (n, block) in data.chunks_exact(stride).take(w.div_ceil(4) * h.div_ceil(4)).enumerate() {
        let (bx, by) = (n % w.div_ceil(4) * 4, n / w.div_ceil(4) * 4);
        let mut pixels = color_block(&block[stride - 8..], !matches!(format, DXT3 | DXT5));
        if format == DXT3 {
            for (i, p) in pixels.iter_mut().enumerate() {
                p[3] = ((u8_at(block, i / 2) >> (4 * (i % 2))) & 15) as u8 * 17;
            }
        } else if format == DXT5 {
            for (p, a) in pixels.iter_mut().zip(dxt5_alpha(block)) {
                p[3] = a;
            }
        }
        for (i, p) in pixels.iter().enumerate() {
            let (x, y) = (bx + i % 4, by + i / 4);
            if x < w && y < h {
                let at = (y * w + x) * 4;
                if let Some(dst) = out.get_mut(at..at + 4) {
                    dst.copy_from_slice(p);
                }
            }
        }
    }
    out
}

type Swizzle = fn(&[u8]) -> [u8; 4];

fn decode_plain(data: &[u8], format: u32, w: usize, h: usize) -> Option<Vec<u8>> {
    let (bytes, order): (usize, Swizzle) = match format {
        RGBA8888 => (4, |p| [p[0], p[1], p[2], p[3]]),
        ABGR8888 => (4, |p| [p[3], p[2], p[1], p[0]]),
        ARGB8888 => (4, |p| [p[1], p[2], p[3], p[0]]),
        BGRA8888 => (4, |p| [p[2], p[1], p[0], p[3]]),
        BGRX8888 => (4, |p| [p[2], p[1], p[0], 255]),
        RGB888 => (3, |p| [p[0], p[1], p[2], 255]),
        BGR888 => (3, |p| [p[2], p[1], p[0], 255]),
        I8 => (1, |p| [p[0], p[0], p[0], 255]),
        IA88 => (2, |p| [p[0], p[0], p[0], p[1]]),
        RGBA16161616F => return Some(data.as_chunks::<8>().0.iter().take(w * h).flat_map(|p| linear_half(p)).collect()),
        _ => return None,
    };
    Some(data.chunks_exact(bytes).take(w * h).flat_map(order).collect())
}

fn half(bits: u16) -> f32 {
    let exponent = i32::from(bits >> 10 & 0x1f);
    let mantissa = f32::from(bits & 0x3ff);
    let magnitude = match exponent {
        0 => mantissa * 2f32.powi(-24),
        31 if mantissa == 0.0 => f32::INFINITY,
        31 => f32::NAN,
        _ => (1.0 + mantissa / 1024.0) * 2f32.powi(exponent - 15),
    };
    if bits & 0x8000 != 0 { -magnitude } else { magnitude }
}

/// A linear half float RGBA texel as sRGB bytes, clamped as SourceGD's sky clamps HDR faces.
fn linear_half(p: &[u8]) -> [u8; 4] {
    let at = |i: usize| half(u16::from_le_bytes([p.get(i).copied().unwrap_or(0), p.get(i + 1).copied().unwrap_or(0)])).clamp(0.0, 1.0);
    let srgb = |c: f32| (if c <= 0.003_130_8 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 } * 255.0).round() as u8;
    [srgb(at(0)), srgb(at(2)), srgb(at(4)), (at(6) * 255.0).round() as u8]
}

/// Every `step`th pixel of every `step`th row.
fn shrink((w, h, rgba): Picture, step: usize) -> Picture {
    let (w, h) = (w as usize, h as usize);
    let (nw, nh) = ((w / step).max(1), (h / step).max(1));
    let mut out = Vec::with_capacity(nw * nh * 4);
    for y in 0..nh {
        for x in 0..nw {
            let at = (y * step * w + x * step) * 4;
            out.extend_from_slice(rgba.get(at..at + 4).unwrap_or(&[0; 4]));
        }
    }
    (nw as u32, nh as u32, out)
}

/// Where the picture's bytes are and what they hold.
struct Layout {
    at: usize,
    len: usize,
    w: usize,
    h: usize,
    format: u32,
}

/// `face` of `frame` in the largest mip no wider or taller than `max`, else in the smallest mip.
fn layout(vtf: &[u8], max: usize, frame: usize, face: usize) -> Result<Layout, String> {
    if !vtf.starts_with(b"VTF\0") {
        return Err("not a VTF file".into());
    }
    let minor = u32_at(vtf, 8);
    let (width, height, flags) = (u16_at(vtf, 16), u16_at(vtf, 18), u32_at(vtf, 20));
    let (frames, first_frame) = (u16_at(vtf, 24).max(1), u16_at(vtf, 26));
    let (format, mips) = (u32_at(vtf, 52), u8_at(vtf, 56).clamp(1, 16));
    let depth = if minor >= 2 { u16_at(vtf, 63).max(1) } else { 1 };
    let faces = match (flags & ENVMAP != 0, minor < 5 && first_frame != 0xffff) {
        (false, _) => 1,
        (true, true) => 7,
        (true, false) => 6,
    };
    let start = if minor >= 3 {
        let count = (u32_at(vtf, 68) as usize).min(32);
        (0..count).map(|i| 80 + i * 8).find(|&at| vtf.get(at..at + 3) == Some(&[0x30, 0, 0])).map(|at| u32_at(vtf, at + 4) as usize)
    } else {
        let low = u32_at(vtf, 57);
        let low_size = if low == u32::MAX { Some(0) } else { image_size(low, u8_at(vtf, 61), u8_at(vtf, 62)) };
        low_size.and_then(|s| (u32_at(vtf, 12) as usize).checked_add(s))
    }
    .ok_or("the VTF has no image data")?;
    let mip = (0..mips).find(|&m| (width >> m).max(1) <= max && (height >> m).max(1) <= max).unwrap_or(mips - 1);
    let (w, h) = ((width >> mip).max(1), (height >> mip).max(1));
    if w.saturating_mul(h) > 4096 * 4096 {
        return Err(format!("{w}x{h} is too large"));
    }
    let size = |m: usize| image_size(format, (width >> m).max(1), (height >> m).max(1));
    let len = size(mip).ok_or_else(|| format!("VTF image format {format} is not supported"))?;
    if face >= faces || frame >= frames {
        return Err(format!("the VTF has no face {face} of frame {frame}"));
    }
    let copies = frames.checked_mul(faces * depth).ok_or("bad VTF frame count")?;
    let skip = (mip + 1..mips).try_fold(0usize, |sum, m| size(m)?.checked_mul(copies)?.checked_add(sum)).ok_or("bad VTF mip sizes")?;
    let before = frame.checked_mul(faces).and_then(|f| f.checked_add(face)?.checked_mul(depth)).ok_or("bad VTF frame count")?;
    let at = len.checked_mul(before).and_then(|f| start.checked_add(skip)?.checked_add(f)).ok_or("bad VTF offset")?;
    Ok(Layout { at, len, w, h, format })
}

/// The full width and height a VTF header gives, whatever mip is decoded.
pub fn full_size(header: &[u8]) -> (u32, u32) {
    (u16_at(header, 16) as u32, u16_at(header, 18) as u32)
}

/// How many frames an animated texture's header gives; 1 for a still one.
pub fn frames(header: &[u8]) -> usize {
    u16_at(header, 24).max(1)
}

/// How many leading bytes of the file `decode_face` reads for `face`, worked out from its header.
pub fn needed(header: &[u8], max: usize, face: usize) -> Option<usize> {
    layout(header, max, 0, face).ok().map(|l| l.at.saturating_add(l.len))
}

/// Frame 0, face 0 of the largest mip no wider or taller than `max`, shrunk to fit when every mip is larger.
pub fn decode(vtf: &[u8], max: usize) -> Result<Picture, String> {
    decode_face(vtf, max, 0)
}

/// Frame 0, `face` of an environment map (right, left, back, front, up, down), as [`decode`] reads face 0.
pub fn decode_face(vtf: &[u8], max: usize, face: usize) -> Result<Picture, String> {
    decode_at(vtf, max, 0, face)
}

/// Face 0 of `frame` of an animated texture, as [`decode`] reads frame 0.
pub fn decode_frame(vtf: &[u8], max: usize, frame: usize) -> Result<Picture, String> {
    decode_at(vtf, max, frame, 0)
}

/// The light in `face` of a half float texture, its colors summed; `None` when one is infinite or NaN, as an unbuilt HDR cubemap's are. Other formats count as 1.
pub fn light(vtf: &[u8], face: usize) -> Option<f32> {
    let Ok(Layout { at, len, format: RGBA16161616F, .. }) = layout(vtf, usize::MAX, 0, face) else { return Some(1.0) };
    let texels = vtf.get(at..at.saturating_add(len)).unwrap_or_default().as_chunks::<8>().0;
    let colors = texels.iter().flat_map(|p| [[p[0], p[1]], [p[2], p[3]], [p[4], p[5]]].map(|c| half(u16::from_le_bytes(c))));
    colors.map(|c| c.is_finite().then_some(c)).sum()
}

fn decode_at(vtf: &[u8], max: usize, frame: usize, face: usize) -> Result<Picture, String> {
    let Layout { at, len, w, h, format } = layout(vtf, max, frame, face)?;
    let data = vtf.get(at..at.saturating_add(len)).ok_or("the VTF is truncated")?;
    let rgba = match format {
        DXT1 | DXT1_ONEBITALPHA | DXT3 | DXT5 => decode_dxt(data, format, w, h),
        _ => decode_plain(data, format, w, h).ok_or_else(|| format!("VTF image format {format} is not supported"))?,
    };
    Ok(shrink((w as u32, h as u32, rgba), w.max(h).div_ceil(max.max(1)).next_power_of_two()))
}

/// The largest side `encode` writes; Source's own limit.
const MAX_SIDE: u32 = 4096;
const EIGHTBITALPHA: u32 = 0x2000;

/// `(w, h, rgba)` resampled to power-of-two sides no larger than [`MAX_SIDE`], bilinearly, as Source needs.
fn power_of_two((w, h, rgba): Picture) -> Picture {
    let side = |s: u32| {
        let p = s.max(1).next_power_of_two().min(MAX_SIDE);
        if p > s && p / 2 >= 1 && s - p / 2 < p - s { p / 2 } else { p }
    };
    let (nw, nh) = (side(w), side(h));
    if (nw, nh) == (w, h) || w == 0 || h == 0 {
        return (w, h, rgba);
    }
    let px = |x: u32, y: u32, c: usize| f64::from(rgba.get(((y.min(h - 1) * w + x.min(w - 1)) * 4) as usize + c).copied().unwrap_or(0));
    let mut out = Vec::with_capacity((nw * nh * 4) as usize);
    for y in 0..nh {
        let fy = ((f64::from(y) + 0.5) * f64::from(h) / f64::from(nh) - 0.5).max(0.0);
        let (y0, ty) = (fy.floor() as u32, fy.fract());
        for x in 0..nw {
            let fx = ((f64::from(x) + 0.5) * f64::from(w) / f64::from(nw) - 0.5).max(0.0);
            let (x0, tx) = (fx.floor() as u32, fx.fract());
            for c in 0..4 {
                let top = px(x0, y0, c) * (1.0 - tx) + px(x0 + 1, y0, c) * tx;
                let bottom = px(x0, y0 + 1, c) * (1.0 - tx) + px(x0 + 1, y0 + 1, c) * tx;
                out.push((top * (1.0 - ty) + bottom * ty).round() as u8);
            }
        }
    }
    (nw, nh, out)
}

/// Half the size, each texel the average of the four it covers.
fn halve((w, h, rgba): &Picture) -> Picture {
    let (nw, nh) = ((w / 2).max(1), (h / 2).max(1));
    let px = |x: u32, y: u32, c: usize| u32::from(rgba.get(((y.min(h - 1) * w + x.min(w - 1)) * 4) as usize + c).copied().unwrap_or(0));
    let mut out = Vec::with_capacity((nw * nh * 4) as usize);
    for y in 0..nh {
        for x in 0..nw {
            for c in 0..4 {
                let (sx, sy) = (x * 2, y * 2);
                out.push(((px(sx, sy, c) + px(sx + 1, sy, c) + px(sx, sy + 1, c) + px(sx + 1, sy + 1, c) + 2) / 4) as u8);
            }
        }
    }
    (nw, nh, out)
}

/// A version 7.2 VTF holding the picture as uncompressed RGBA8888 with every mip, resized to power-of-two sides.
pub fn encode(picture: Picture) -> Vec<u8> {
    let first = power_of_two(picture);
    let mut mips = vec![first];
    while let Some(last) = mips.last().filter(|m| m.0 > 1 || m.1 > 1) {
        let next = halve(last);
        mips.push(next);
    }
    let (w, h, top) = &mips[0];
    let alpha = top.as_chunks::<4>().0.iter().any(|p| p[3] < 255);
    let pixels = (top.len() / 4).max(1) as f32;
    let reflectivity = [0, 1, 2].map(|c| top.as_chunks::<4>().0.iter().map(|p| (f32::from(p[c]) / 255.0).powf(2.2)).sum::<f32>() / pixels);
    let mut v = vec![0u8; 80];
    v[..4].copy_from_slice(b"VTF\0");
    v[4..8].copy_from_slice(&7u32.to_le_bytes());
    v[8..12].copy_from_slice(&2u32.to_le_bytes());
    v[12..16].copy_from_slice(&80u32.to_le_bytes());
    v[16..18].copy_from_slice(&(*w as u16).to_le_bytes());
    v[18..20].copy_from_slice(&(*h as u16).to_le_bytes());
    v[20..24].copy_from_slice(&(if alpha { EIGHTBITALPHA } else { 0 }).to_le_bytes());
    v[24..26].copy_from_slice(&1u16.to_le_bytes());
    for (i, r) in reflectivity.iter().enumerate() {
        v[32 + i * 4..36 + i * 4].copy_from_slice(&r.to_le_bytes());
    }
    v[48..52].copy_from_slice(&1f32.to_le_bytes());
    v[52..56].copy_from_slice(&RGBA8888.to_le_bytes());
    v[56] = mips.len() as u8;
    v[57..61].copy_from_slice(&u32::MAX.to_le_bytes());
    v[63..65].copy_from_slice(&1u16.to_le_bytes());
    for (_, _, data) in mips.iter().rev() {
        v.extend_from_slice(data);
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vtf(minor: u32, width: u16, height: u16, mips: u8, format: u32, data: &[u8]) -> Vec<u8> {
        let mut v = vec![0u8; 80];
        v[..4].copy_from_slice(b"VTF\0");
        v[4..8].copy_from_slice(&7u32.to_le_bytes());
        v[8..12].copy_from_slice(&minor.to_le_bytes());
        v[12..16].copy_from_slice(&80u32.to_le_bytes());
        v[16..18].copy_from_slice(&width.to_le_bytes());
        v[18..20].copy_from_slice(&height.to_le_bytes());
        v[24..26].copy_from_slice(&1u16.to_le_bytes());
        v[52..56].copy_from_slice(&format.to_le_bytes());
        v[56] = mips;
        v[57..61].copy_from_slice(&u32::MAX.to_le_bytes());
        v[63..65].copy_from_slice(&1u16.to_le_bytes());
        v.extend_from_slice(data);
        v
    }

    #[test]
    fn picks_the_largest_mip_that_fits() {
        // A 4x2 BGRA texture: the 2x1 mip, then the 4x2 one.
        let mut data = vec![1, 2, 3, 4, 5, 6, 7, 8];
        data.extend((0..32).map(|i| i as u8));
        let file = vtf(2, 4, 2, 2, BGRA8888, &data);
        assert_eq!(decode(&file, 2).unwrap(), (2, 1, vec![3, 2, 1, 4, 7, 6, 5, 8]));
        let (w, h, rgba) = decode(&file, 1024).unwrap();
        assert_eq!((w, h, &rgba[..4]), (4, 2, &[2, 1, 0, 3][..]));
        assert_eq!(decode(&file, 1).unwrap(), (1, 1, vec![3, 2, 1, 4]));
        assert_eq!((needed(&file[..80], 2, 0), needed(&file[..80], 1024, 0)), (Some(88), Some(120)));
        assert!(decode(&file[..90], 1024).is_err());
        assert!(decode(&vtf(2, 4, 4, 1, 4242, &[]), 1024).is_err());
    }

    #[test]
    fn decodes_the_faces_of_a_half_float_cube() {
        // 1x1 faces: right is linear 1.0 red, back is linear 0.5 green, the rest black.
        let texel = |r: u16, g: u16| [r.to_le_bytes(), g.to_le_bytes(), 0u16.to_le_bytes(), 0x3c00u16.to_le_bytes()].concat();
        let mut data = texel(0x3c00, 0);
        data.extend(texel(0, 0));
        data.extend(texel(0, 0x3800));
        data.extend([texel(0, 0), texel(0, 0), texel(0, 0)].concat());
        let mut file = vtf(2, 1, 1, 1, RGBA16161616F, &data);
        file[20..24].copy_from_slice(&ENVMAP.to_le_bytes());
        file[26..28].copy_from_slice(&0xffffu16.to_le_bytes());
        assert_eq!(decode_face(&file, 64, 0).unwrap(), (1, 1, vec![255, 0, 0, 255]));
        assert_eq!(decode_face(&file, 64, 2).unwrap(), (1, 1, vec![0, 188, 0, 255]), "linear 0.5 is sRGB 188");
        assert_eq!(needed(&file[..80], 64, 5), Some(80 + 6 * 8));
        assert!(decode_face(&file, 64, 6).is_err(), "a cube has six faces");
        assert_eq!([0, 1, 2].map(|f| light(&file, f)), [Some(1.0), Some(0.0), Some(0.5)]);
        file[80 + 8..80 + 10].copy_from_slice(&0x7e00u16.to_le_bytes());
        assert_eq!(light(&file, 1), None, "a NaN is no light");
        assert_eq!(decode_face(&file, 64, 1).unwrap().2[0], 0, "and reads as black");
    }

    #[test]
    fn decodes_each_frame_of_an_animated_texture() {
        // Three 2x1 BGRA frames with a 1x1 mip: the three small frames come first.
        let mut data: Vec<u8> = (0..12).collect();
        data.extend((0..24).map(|i| 100 + i as u8));
        let mut file = vtf(2, 2, 1, 2, BGRA8888, &data);
        file[24..26].copy_from_slice(&3u16.to_le_bytes());
        assert_eq!(frames(&file), 3);
        assert_eq!(decode_frame(&file, 64, 0).unwrap(), (2, 1, vec![102, 101, 100, 103, 106, 105, 104, 107]));
        assert_eq!(decode_frame(&file, 64, 2).unwrap(), (2, 1, vec![118, 117, 116, 119, 122, 121, 120, 123]));
        assert_eq!(decode_frame(&file, 1, 1).unwrap(), (1, 1, vec![6, 5, 4, 7]));
        assert!(decode_frame(&file, 64, 3).is_err(), "there are three frames");
        assert_eq!(light(&file, 0), Some(1.0), "only half floats are measured");
    }

    #[test]
    fn encodes_what_it_decodes() {
        let rgba: Vec<u8> = (0..4 * 4 * 4).map(|i| (i * 13 % 256) as u8).collect();
        let file = encode((4, 4, rgba.clone()));
        assert_eq!(decode(&file, 1024).unwrap(), (4, 4, rgba), "the top mip is the picture as given");
        assert_eq!(file[56], 3, "4x4, 2x2 and 1x1 mips");
        assert_ne!(u32_at(&file, 20) & EIGHTBITALPHA, 0, "a picture with see-through texels says so");
        let (w, h, _) = decode(&encode((3, 5, vec![200; 3 * 5 * 4])), 1024).unwrap();
        assert_eq!((w, h), (4, 4), "sides become powers of two");
        assert_eq!(u32_at(&encode((2, 2, vec![255; 16])), 20) & EIGHTBITALPHA, 0);
    }

    #[test]
    fn decodes_dxt_blocks() {
        // Pure red and pure blue endpoints; the first row walks the four palette entries.
        let mut block = vec![0x00, 0xf8, 0x1f, 0x00];
        block.extend([0b1110_0100, 0, 0, 0]);
        let (_, _, rgba) = decode(&vtf(2, 4, 4, 1, DXT1, &block), 1024).unwrap();
        assert_eq!(&rgba[..16], &[255, 0, 0, 255, 0, 0, 255, 255, 170, 0, 85, 255, 85, 0, 170, 255]);
        let mut dxt5 = vec![255, 0, 0b0000_1000, 0, 0, 0, 0, 0];
        dxt5.extend(&block);
        let (_, _, rgba) = decode(&vtf(2, 4, 4, 1, DXT5, &dxt5), 1024).unwrap();
        assert_eq!((rgba[3], rgba[7]), (255, 0));
    }
}
