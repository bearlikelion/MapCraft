//! Serious Sam HD's `.gro` archives (zip files), searched as the game does: the newest patch, the one with the
//! highest number in its name such as `All_582898.gro`, before older ones.

use std::collections::HashMap;

/// Bigger entries are not worlds, models or textures a level uses.
const MAX_ENTRY: u64 = 256 << 20;
const MAX_CENTRAL: u64 = 64 << 20;
/// The end record is 22 bytes after up to 64 KiB of comment.
const END_SEARCH: u64 = 22 + 0xffff;
const END_MAGIC: [u8; 4] = *b"PK\x05\x06";
const CENTRAL_MAGIC: [u8; 4] = *b"PK\x01\x02";
const LOCAL_MAGIC: [u8; 4] = *b"PK\x03\x04";

pub trait Files {
    fn read_range(&self, path: &str, offset: u64, length: u64) -> Option<Vec<u8>>;
    /// Files with one of the extensions, as `/`-separated relative paths.
    fn list(&self, extensions: &[&str]) -> Vec<String>;
}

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

/// One archive's directory, by lowercase path.
struct Gro {
    path: String,
    entries: HashMap<String, Entry>,
}

impl Gro {
    fn open(files: &dyn Files, path: &str) -> Result<Self, String> {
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
        Ok(Gro { path: path.into(), entries })
    }

    fn read(&self, files: &dyn Files, name: &str) -> Option<Vec<u8>> {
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

/// The patch number in an archive's name: 582898 for `All_582898.gro`, 0 for `All.gro`.
fn patch(path: &str) -> u64 {
    let stem = path.rsplit('/').next().unwrap_or(path);
    let stem = stem.rsplit_once('.').map_or(stem, |(s, _)| s);
    stem.rsplit_once('_').and_then(|(_, n)| n.parse().ok()).unwrap_or(0)
}

/// The game's archives, newest first, plus loose files under `Content/`.
pub struct Game {
    archives: Vec<Gro>,
    loose: HashMap<String, String>,
    pub problems: Vec<String>,
}

impl Game {
    pub fn open(files: &dyn Files) -> Self {
        let mut paths: Vec<String> = files.list(&["gro"]).into_iter().filter(|p| !p.to_ascii_lowercase().contains("cachedshaders")).collect();
        paths.sort_by_key(|p| std::cmp::Reverse(patch(p)));
        let mut problems = Vec::new();
        let archives = paths.iter().filter_map(|p| Gro::open(files, p).map_err(|e| problems.push(format!("{p} {e}"))).ok()).collect();
        let loose = files
            .list(&["wld", "mdl", "tex", "mtr", "bmf"])
            .into_iter()
            .filter_map(|p| {
                let lower = p.to_ascii_lowercase();
                let at = lower.find("content/")?;
                Some((lower.get(at..)?.to_string(), p))
            })
            .collect();
        Game { archives, loose, problems }
    }

    pub fn is_empty(&self) -> bool {
        self.archives.is_empty() && self.loose.is_empty()
    }

    /// A file by its path in the game, such as `Content/SeriousSamHD/Models/Items/Ammo/Shells_Item.mdl`, ignoring case.
    pub fn read(&self, files: &dyn Files, path: &str) -> Option<Vec<u8>> {
        let path = path.trim().replace('\\', "/").to_ascii_lowercase();
        if let Some(real) = self.loose.get(&path) {
            return files.read_range(real, 0, MAX_ENTRY);
        }
        self.archives.iter().find_map(|a| a.read(files, &path))
    }

    /// Every path in the archives ending in `extension`, lowercase.
    pub fn list(&self, extension: &str) -> Vec<String> {
        let mut out: Vec<String> = self.archives.iter().flat_map(|a| a.entries.keys()).filter(|n| n.ends_with(extension)).cloned().collect();
        out.sort_unstable();
        out.dedup();
        out
    }
}
