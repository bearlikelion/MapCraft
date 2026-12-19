//! Quake 3's pictures: TGA and JPEG files decoded to RGBA, optionally shrunk for previews.

use crate::wad::Picture;

const MAX_SIDE: u32 = 8192;

/// A JPEG or TGA file's picture, no wider or taller than `fit` when given.
pub fn decode(data: &[u8], fit: Option<u32>) -> Result<Picture, String> {
    let picture = if data.starts_with(&[0xff, 0xd8]) { jpeg(data, fit)? } else { tga(data)? };
    Ok(match fit {
        Some(side) => shrink(picture, side),
        None => picture,
    })
}

fn jpeg(data: &[u8], fit: Option<u32>) -> Result<Picture, String> {
    use jpeg_decoder::PixelFormat;
    let mut decoder = jpeg_decoder::Decoder::new(data);
    decoder.set_max_decoding_buffer_size(MAX_SIDE as usize * MAX_SIDE as usize * 4);
    decoder.read_info().map_err(|e| format!("is not a readable JPEG: {e}"))?;
    let info = decoder.info().ok_or("is not a readable JPEG")?;
    let full = (u32::from(info.width), u32::from(info.height));
    let (w, h) = match fit {
        Some(side) => {
            decoder.scale(side.min(u32::from(u16::MAX)) as u16, side.min(u32::from(u16::MAX)) as u16).map_err(|e| format!("is not a readable JPEG: {e}"))?
        }
        None => (info.width, info.height),
    };
    let pixels = decoder.decode().map_err(|e| format!("is not a readable JPEG: {e}"))?;
    let rgba: Vec<u8> = match info.pixel_format {
        PixelFormat::RGB24 => pixels.as_chunks::<3>().0.iter().flat_map(|&[r, g, b]| [r, g, b, 255]).collect(),
        PixelFormat::L8 => pixels.iter().flat_map(|&l| [l, l, l, 255]).collect(),
        PixelFormat::L16 => pixels.as_chunks::<2>().0.iter().flat_map(|&[hi, _]| [hi, hi, hi, 255]).collect(),
        PixelFormat::CMYK32 => pixels
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|&[c, m, y, k]| [c, m, y].map(|v| (u16::from(255 - v) * u16::from(255 - k) / 255) as u8).into_iter().chain([255]))
            .collect(),
    };
    if rgba.len() != usize::from(w) * usize::from(h) * 4 {
        return Err("is a JPEG of an unexpected size".into());
    }
    Ok(Picture { width: u32::from(w), height: u32::from(h), rgba, full })
}

/// Truecolor and grayscale TGAs, plain or run-length encoded, with rows either way up.
fn tga(b: &[u8]) -> Result<Picture, String> {
    let header = b.get(..18).ok_or("is not a TGA or JPEG file")?;
    let (kind, depth, descriptor) = (header[2], header[16], header[17]);
    let (width, height) = (u32::from(u16::from_le_bytes([header[12], header[13]])), u32::from(u16::from_le_bytes([header[14], header[15]])));
    let bytes = usize::from(depth / 8);
    let valid = match kind & !8 {
        2 => matches!(depth, 24 | 32),
        3 => depth == 8,
        _ => false,
    };
    if !valid || width == 0 || height == 0 || width > MAX_SIDE || height > MAX_SIDE {
        return Err(format!("is a TGA this cannot read (type {kind}, {depth} bits, {width} by {height})"));
    }
    let map_len = if header[1] == 1 { usize::from(u16::from_le_bytes([header[5], header[6]])) * usize::from(header[7]).div_ceil(8) } else { 0 };
    let mut at = 18 + usize::from(header[0]) + map_len;
    let count = width as usize * height as usize;
    let mut pixels: Vec<[u8; 4]> = Vec::with_capacity(count);
    let read = |at: usize| -> Option<[u8; 4]> {
        let p = b.get(at..at + bytes)?;
        Some(match bytes {
            1 => [p[0], p[0], p[0], 255],
            3 => [p[2], p[1], p[0], 255],
            _ => [p[2], p[1], p[0], p[3]],
        })
    };
    while pixels.len() < count {
        let (run, repeat) = if kind & 8 != 0 {
            let packet = *b.get(at).ok_or("is truncated")?;
            at += 1;
            (usize::from(packet & 0x7f) + 1, packet & 0x80 != 0)
        } else {
            (count, false)
        };
        let run = run.min(count - pixels.len());
        if repeat {
            let p = read(at).ok_or("is truncated")?;
            at += bytes;
            pixels.extend(std::iter::repeat_n(p, run));
        } else {
            for _ in 0..run {
                pixels.push(read(at).ok_or("is truncated")?);
                at += bytes;
            }
        }
    }
    let mut rgba = Vec::with_capacity(count * 4);
    let rows: Vec<&[[u8; 4]]> = pixels.chunks_exact(width as usize).collect();
    let top_down = descriptor & 0x20 != 0;
    for y in 0..height as usize {
        let row = rows.get(if top_down { y } else { height as usize - 1 - y }).ok_or("is truncated")?;
        rgba.extend(row.iter().flatten());
    }
    Ok(Picture { width, height, rgba, full: (width, height) })
}

/// The picture halved until it fits a square of `side`, averaging each 2 by 2 block.
fn shrink(mut p: Picture, side: u32) -> Picture {
    while (p.width > side || p.height > side) && (p.width > 1 || p.height > 1) {
        let (w, h) = ((p.width / 2).max(1), (p.height / 2).max(1));
        let mut rgba = Vec::with_capacity(w as usize * h as usize * 4);
        let at =
            |x: u32, y: u32, c: usize| u32::from(p.rgba.get(((y.min(p.height - 1) * p.width + x.min(p.width - 1)) * 4) as usize + c).copied().unwrap_or(0));
        for y in 0..h {
            for x in 0..w {
                for c in 0..4 {
                    let sum = at(2 * x, 2 * y, c) + at(2 * x + 1, 2 * y, c) + at(2 * x, 2 * y + 1, c) + at(2 * x + 1, 2 * y + 1, c);
                    rgba.push((sum / 4) as u8);
                }
            }
        }
        p = Picture { width: w, height: h, rgba, full: p.full };
    }
    p
}

/// A flat picture for a shader whose picture is not in the game, such as the tool shaders whose
/// editor pictures only came with the level editor: tools get their own color, the rest a gray check.
pub fn stand_in(name: &str) -> Picture {
    let tool = name.strip_prefix("common/").map(|t| match t {
        "caulk" => [200, 90, 200],
        "clip" | "full_clip" | "weapclip" | "missileclip" => [140, 140, 255],
        "trigger" => [255, 150, 30],
        "hint" | "skip" => [230, 230, 120],
        "nodraw" | "nodrawnonsolid" => [120, 120, 120],
        "origin" => [90, 200, 220],
        "areaportal" | "clusterportal" => [220, 60, 60],
        _ => [160, 160, 200],
    });
    let side = 8u32;
    let rgba = (0..side * side)
        .flat_map(|i| {
            let check = ((i % side) / 4 + (i / side) / 4).is_multiple_of(2);
            let [r, g, b] = tool.unwrap_or(if check { [96, 96, 96] } else { [128, 128, 128] });
            [r, g, b, 255]
        })
        .collect();
    Picture { width: side, height: side, rgba, full: (64, 64) }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A TGA from rows of RGBA pixels, top row first.
    pub fn tga_file(width: u16, rows: &[Vec<[u8; 4]>], rle: bool, top_down: bool) -> Vec<u8> {
        let mut out = vec![0, 0, if rle { 10 } else { 2 }, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        out.extend(width.to_le_bytes());
        out.extend((rows.len() as u16).to_le_bytes());
        out.extend([32, if top_down { 0x28 } else { 0x08 }]);
        let ordered: Vec<&Vec<[u8; 4]>> = if top_down { rows.iter().collect() } else { rows.iter().rev().collect() };
        for row in ordered {
            for &[r, g, b, a] in row {
                if rle {
                    out.push(0x80);
                }
                out.extend([b, g, r, a]);
            }
        }
        out
    }

    #[test]
    fn reads_tgas_either_way_up_plain_or_packed() {
        let rows = vec![vec![[255, 0, 0, 255], [0, 255, 0, 128]], vec![[0, 0, 255, 255], [9, 9, 9, 0]]];
        for (rle, top_down) in [(false, false), (false, true), (true, false), (true, true)] {
            let p = decode(&tga_file(2, &rows, rle, top_down), None).unwrap();
            assert_eq!((p.width, p.height, p.full), (2, 2, (2, 2)));
            assert_eq!(p.rgba, rows.concat().concat(), "rle {rle}, top down {top_down}");
        }
        let mut gray = vec![0, 0, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 1, 0, 8, 0];
        gray.push(77);
        assert_eq!(decode(&gray, None).unwrap().rgba, [77, 77, 77, 255]);
    }

    #[test]
    fn shrinks_previews_and_keeps_the_full_size() {
        let rows: Vec<Vec<[u8; 4]>> = (0..8).map(|y| (0..16).map(|x| [x * 16, y * 32, 0, 255]).collect()).collect();
        let p = decode(&tga_file(16, &rows, false, true), Some(4)).unwrap();
        assert_eq!((p.width, p.height, p.full), (4, 2, (16, 8)));
        assert_eq!(&p.rgba[..4], &[24, 48, 0, 255]);
    }

    #[test]
    fn reads_a_jpeg() {
        // A 16 by 8 mid gray grayscale JPEG.
        let gray: [u8; 159] = [
            0xff, 0xd8, 0xff, 0xe0, 0x00, 0x10, 0x4a, 0x46, 0x49, 0x46, 0x00, 0x01, 0x01, 0x00, 0x00, 0x01, 0x00, 0x01, 0x00, 0x00, 0xff, 0xdb, 0x00, 0x43,
            0x00, 0x03, 0x02, 0x02, 0x03, 0x02, 0x02, 0x03, 0x03, 0x03, 0x03, 0x04, 0x03, 0x03, 0x04, 0x05, 0x08, 0x05, 0x05, 0x04, 0x04, 0x05, 0x0a, 0x07,
            0x07, 0x06, 0x08, 0x0c, 0x0a, 0x0c, 0x0c, 0x0b, 0x0a, 0x0b, 0x0b, 0x0d, 0x0e, 0x12, 0x10, 0x0d, 0x0e, 0x11, 0x0e, 0x0b, 0x0b, 0x10, 0x16, 0x10,
            0x11, 0x13, 0x14, 0x15, 0x15, 0x15, 0x0c, 0x0f, 0x17, 0x18, 0x16, 0x14, 0x18, 0x12, 0x14, 0x15, 0x14, 0xff, 0xc0, 0x00, 0x0b, 0x08, 0x00, 0x08,
            0x00, 0x10, 0x01, 0x01, 0x11, 0x00, 0xff, 0xc4, 0x00, 0x14, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
            0x00, 0x00, 0x00, 0x00, 0xff, 0xc4, 0x00, 0x14, 0x10, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
            0x00, 0x00, 0xff, 0xda, 0x00, 0x08, 0x01, 0x01, 0x00, 0x00, 0x3f, 0x00, 0x0f, 0xff, 0xd9,
        ];
        let p = decode(&gray, None).unwrap();
        assert_eq!((p.width, p.height), (16, 8));
        assert!(p.rgba.as_chunks::<4>().0.iter().all(|&[r, g, b, a]| r == g && g == b && (126..=130).contains(&r) && a == 255), "{:?}", &p.rgba[..8]);
        let preview = decode(&gray, Some(8)).unwrap();
        assert_eq!((preview.width, preview.height, preview.full), (8, 4, (16, 8)));
    }

    #[test]
    fn rejects_garbage_without_panicking() {
        let rows = vec![vec![[1, 2, 3, 4]; 3]; 3];
        let good = tga_file(3, &rows, true, false);
        for n in 0..good.len() {
            assert!(decode(&good[..n], None).is_err());
        }
        assert!(decode(&[0xff, 0xd8, 0xff, 0x00, 0x01], None).is_err());
        assert!(decode(&[0; 18], None).is_err());
    }
}
