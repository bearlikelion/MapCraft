//! Quake 3's files: pk3 archives (zip files) and loose files in `baseq3`, found the way the game finds them.

use std::collections::{BTreeMap, HashMap};

use crate::wad::Files;

/// Bigger entries are not textures, shaders or models a map uses.
const MAX_ENTRY: u64 = 64 << 20;
const MAX_CENTRAL: u64 = 64 << 20;
/// The end record is 22 bytes after up to 64 KiB of comment.
const END_SEARCH: u64 = 22 + 0xffff;
const END_MAGIC: [u8; 4] = *b"PK\x05\x06";
const CENTRAL_MAGIC: [u8; 4] = *b"PK\x01\x02";
const LOCAL_MAGIC: [u8; 4] = *b"PK\x03\x04";
/// The game's own folder; other game folders hold mods q3map2 does not read.
pub const BASE: &str = "baseq3/";

fn u16_at(b: &[u8], at: usize) -> u16 {
    b.get(at..at.saturating_add(2)).and_then(|s| s.try_into().ok()).map_or(0, u16::from_le_bytes)
}

fn u32_at(b: &[u8], at: usize) -> u32 {
    b.get(at..at.saturating_add(4)).and_then(|s| s.try_into().ok()).map_or(0, u32::from_le_bytes)
}

/// A file's length, found by reading single bytes, since the host only reads ranges.
fn file_size(files: &dyn Files, path: &str) -> Option<u64> {
    let exists = |at: u64| files.read_range(path, at, 1).is_some_and(|b| !b.is_empty());
    if !exists(0) {
        return None;
    }
    let mut high = 1u64;
    while exists(high) {
        high = high.checked_mul(2)?;
    }
    let mut low = high / 2;
    while high - low > 1 {
        let mid = low + (high - low) / 2;
        if exists(mid) { low = mid } else { high = mid }
    }
    Some(high)
}

struct Entry {
    header: u64,
    packed: u64,
    size: u64,
    deflated: bool,
}

/// One pk3's directory, by lowercase path.
pub struct Pk3 {
    pub path: String,
    entries: HashMap<String, Entry>,
}

impl Pk3 {
    pub fn open(files: &dyn Files, path: &str) -> Result<Self, String> {
        let size = file_size(files, path).ok_or("cannot be read")?;
        let start = size.saturating_sub(END_SEARCH);
        let tail = files.read_range(path, start, size - start).ok_or("cannot be read")?;
        let end = tail.windows(4).rposition(|w| w == END_MAGIC).ok_or("is not a zip file")?;
        let (count, length, offset) = (u16_at(&tail, end + 10), u64::from(u32_at(&tail, end + 12)), u64::from(u32_at(&tail, end + 16)));
        let dir = files.read_range(path, offset, length.min(MAX_CENTRAL)).filter(|d| d.len() as u64 == length).ok_or("has a truncated directory")?;
        let mut entries = HashMap::with_capacity(usize::from(count));
        let mut at = 0usize;
        while dir.get(at..at + 4) == Some(&CENTRAL_MAGIC[..]) {
            let (method, packed, unpacked) = (u16_at(&dir, at + 10), u32_at(&dir, at + 20), u32_at(&dir, at + 24));
            let (name_len, extra, comment) = (usize::from(u16_at(&dir, at + 28)), usize::from(u16_at(&dir, at + 30)), usize::from(u16_at(&dir, at + 32)));
            let name = dir.get(at + 46..at + 46 + name_len).ok_or("has a truncated directory")?;
            let name = String::from_utf8_lossy(name).replace('\\', "/").to_ascii_lowercase();
            if !name.ends_with('/') && matches!(method, 0 | 8) {
                let entry = Entry { header: u64::from(u32_at(&dir, at + 42)), packed: u64::from(packed), size: u64::from(unpacked), deflated: method == 8 };
                entries.entry(name).or_insert(entry);
            }
            at += 46 + name_len + extra + comment;
        }
        Ok(Pk3 { path: path.into(), entries })
    }

    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.entries.keys().map(String::as_str)
    }

    /// The entry at a lowercase path, unpacked.
    pub fn read(&self, files: &dyn Files, name: &str) -> Option<Vec<u8>> {
        let e = self.entries.get(name).filter(|e| e.size <= MAX_ENTRY && e.packed <= MAX_ENTRY)?;
        let local = files.read_range(&self.path, e.header, 30)?;
        if local.get(..4) != Some(&LOCAL_MAGIC[..]) {
            return None;
        }
        let data_at = e.header + 30 + u64::from(u16_at(&local, 26)) + u64::from(u16_at(&local, 28));
        let packed = files.read_range(&self.path, data_at, e.packed)?;
        if !e.deflated {
            return Some(packed);
        }
        miniz_oxide::inflate::decompress_to_vec_with_limit(&packed, e.size as usize).ok()
    }
}

/// Quake 3's search path: loose files in `baseq3` first, then the pk3s there (or at the top of a readable
/// folder), later names before earlier ones, as the game reads `pak8.pk3` over `pak0.pk3`.
pub struct Game {
    pub pk3s: Vec<Pk3>,
    /// Loose files under `baseq3`, by lowercase path inside it, with their real paths.
    loose: BTreeMap<String, String>,
    pub problems: Vec<String>,
}

/// A path inside the game folder: `baseq3/x` or a file at the top of a readable folder.
fn in_game(path: &str) -> Option<&str> {
    let lower = path.get(..BASE.len()).filter(|p| p.eq_ignore_ascii_case(BASE));
    match lower {
        Some(_) => path.get(BASE.len()..),
        None => (!path.contains('/')).then_some(path),
    }
}

impl Game {
    /// The game's pk3s, and its loose files with one of the extensions.
    pub fn open(files: &dyn Files, loose_extensions: &[&str]) -> Self {
        let mut paths: Vec<String> = files.list(&["pk3"]).into_iter().filter(|p| in_game(p).is_some_and(|n| !n.contains('/'))).collect();
        paths.sort_by_key(|p| std::cmp::Reverse(p.rsplit('/').next().unwrap_or(p).to_ascii_lowercase()));
        let mut problems = Vec::new();
        let pk3s = paths.iter().filter_map(|p| Pk3::open(files, p).map_err(|e| problems.push(format!("{p} {e}"))).ok()).collect();
        let loose = files
            .list(loose_extensions)
            .into_iter()
            .filter_map(|p| Some((p.get(..BASE.len()).filter(|b| b.eq_ignore_ascii_case(BASE))?.len(), p)))
            .filter_map(|(at, p)| Some((p.get(at..)?.to_ascii_lowercase(), p)))
            .collect();
        Game { pk3s, loose, problems }
    }

    pub fn is_empty(&self) -> bool {
        self.pk3s.is_empty() && self.loose.is_empty()
    }

    /// A file by its path in the game, such as `scripts/base.shader`, ignoring case.
    pub fn read(&self, files: &dyn Files, path: &str) -> Option<Vec<u8>> {
        let path = path.trim().replace('\\', "/").to_ascii_lowercase();
        if let Some(real) = self.loose.get(&path) {
            return files.read_range(real, 0, MAX_ENTRY);
        }
        self.pk3s.iter().find_map(|p| p.read(files, &path))
    }

    /// Every path in the game under `prefix` ending in one of the extensions, lowercase.
    pub fn list(&self, prefix: &str, extensions: &[&str]) -> Vec<String> {
        let wanted = |n: &str| n.starts_with(prefix) && n.rsplit_once('.').is_some_and(|(_, e)| extensions.contains(&e));
        let mut out: Vec<String> =
            self.loose.keys().map(String::as_str).chain(self.pk3s.iter().flat_map(Pk3::names)).filter(|n| wanted(n)).map(str::to_string).collect();
        out.sort_unstable();
        out.dedup();
        out
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::collections::HashMap;

    use super::*;
    use crate::wad::tests::Mem;

    /// A zip holding the files, deflated where `deflate` says.
    pub fn zip(files: &[(&str, &[u8], bool)]) -> Vec<u8> {
        let (mut out, mut dir) = (Vec::new(), Vec::new());
        for (name, data, deflate) in files {
            let packed = if *deflate { miniz_oxide::deflate::compress_to_vec(data, 6) } else { data.to_vec() };
            let header = out.len() as u32;
            let method: u16 = if *deflate { 8 } else { 0 };
            out.extend(LOCAL_MAGIC);
            out.extend([20, 0, 0, 0]);
            out.extend(method.to_le_bytes());
            out.extend([0; 8]);
            out.extend((packed.len() as u32).to_le_bytes());
            out.extend((data.len() as u32).to_le_bytes());
            out.extend((name.len() as u16).to_le_bytes());
            out.extend(3u16.to_le_bytes());
            out.extend(name.as_bytes());
            out.extend([1, 2, 3]);
            out.extend(&packed);
            dir.extend(CENTRAL_MAGIC);
            dir.extend([20, 0, 20, 0, 0, 0]);
            dir.extend(method.to_le_bytes());
            dir.extend([0; 8]);
            dir.extend((packed.len() as u32).to_le_bytes());
            dir.extend((data.len() as u32).to_le_bytes());
            dir.extend((name.len() as u16).to_le_bytes());
            dir.extend([0; 12]);
            dir.extend(header.to_le_bytes());
            dir.extend(name.as_bytes());
        }
        let at = out.len() as u32;
        out.extend(&dir);
        out.extend(END_MAGIC);
        out.extend([0; 4]);
        out.extend((files.len() as u16).to_le_bytes());
        out.extend((files.len() as u16).to_le_bytes());
        out.extend((dir.len() as u32).to_le_bytes());
        out.extend(at.to_le_bytes());
        out.extend(2u16.to_le_bytes());
        out.extend(b"hi");
        out
    }

    #[test]
    fn reads_stored_and_deflated_entries() {
        let big = b"shader text ".repeat(500);
        let files = Mem(HashMap::from([("baseq3/pak0.pk3".to_string(), zip(&[("Scripts/A.shader", &big, true), ("textures/x.tga", b"raw", false)]))]));
        let pk3 = Pk3::open(&files, "baseq3/pak0.pk3").unwrap();
        assert_eq!(pk3.read(&files, "scripts/a.shader"), Some(big));
        assert_eq!(pk3.read(&files, "textures/x.tga").as_deref(), Some(&b"raw"[..]));
        assert_eq!(pk3.read(&files, "missing"), None);
        assert_eq!(file_size(&files, "baseq3/pak0.pk3"), Some(files.0["baseq3/pak0.pk3"].len() as u64));
    }

    #[test]
    fn later_pk3s_and_loose_files_win() {
        let files = Mem(HashMap::from([
            ("baseq3/pak0.pk3".to_string(), zip(&[("a.txt", b"pak0", true), ("b.txt", b"pak0", false)])),
            ("baseq3/pak8.pk3".to_string(), zip(&[("a.txt", b"pak8", true)])),
            ("mod/pak9.pk3".to_string(), zip(&[("a.txt", b"mod", true)])),
            ("baseq3/b.txt".to_string(), b"loose".to_vec()),
            ("baseq3/Textures/Wall.TGA".to_string(), b"wall".to_vec()),
        ]));
        let game = Game::open(&files, &["txt", "tga"]);
        assert_eq!(game.read(&files, "A.txt").as_deref(), Some(&b"pak8"[..]));
        assert_eq!(game.read(&files, "b.txt").as_deref(), Some(&b"loose"[..]));
        assert_eq!(game.read(&files, "textures/wall.tga").as_deref(), Some(&b"wall"[..]));
        assert_eq!(game.list("", &["txt"]), ["a.txt", "b.txt"]);
        assert_eq!(game.list("textures/", &["tga"]), ["textures/wall.tga"]);
    }

    #[test]
    fn rejects_damaged_archives_without_panicking() {
        let good = zip(&[("a.txt", b"hello hello hello", true)]);
        for n in 0..good.len() {
            let files = Mem(HashMap::from([("x.pk3".to_string(), good[..n].to_vec())]));
            if let Ok(pk3) = Pk3::open(&files, "x.pk3") {
                let _ = pk3.read(&files, "a.txt");
            }
        }
        let mut bad = good.clone();
        let len = bad.len();
        bad[len - 8..len - 4].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(Pk3::open(&Mem(HashMap::from([("x.pk3".to_string(), bad)])), "x.pk3").is_err());
    }
}
