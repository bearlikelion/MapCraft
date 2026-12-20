use std::collections::HashMap;

use crate::gro::Files;
use crate::meta::{Meta, Value};

/// A CTSEMETA file with one `CThing { "1": FLOAT, "2": CString, "3": CStaticArray<UBYTE>, "4": Ptr<CThing> }`.
fn sample() -> Vec<u8> {
    let mut b = Vec::new();
    let u = |b: &mut Vec<u8>, v: u32| b.extend(v.to_le_bytes());
    let s = |b: &mut Vec<u8>, t: &str| {
        b.extend((t.len() as u32).to_le_bytes());
        b.extend(t.as_bytes());
    };
    b.extend(b"CTSEMETA");
    u(&mut b, 0x1234_abcd);
    u(&mut b, 10);
    s(&mut b, "$Version: test$");
    b.extend(b"MSGS");
    u(&mut b, 0);
    b.extend(b"INFO");
    for v in [0, 1, 1, 5, 1] {
        u(&mut b, v);
    }
    b.extend(b"RFIL");
    u(&mut b, 1);
    u(&mut b, 0);
    u(&mut b, 0);
    s(&mut b, "Content/Test/Other.mdl");
    b.extend(b"IDNT");
    u(&mut b, 1);
    u(&mut b, 0);
    s(&mut b, "");
    b.extend(b"EXTY");
    u(&mut b, 0);
    b.extend(b"INTY");
    u(&mut b, 6);
    let prim = |b: &mut Vec<u8>, id: u32, name: &str, size: u32| {
        b.extend(b"DTTY");
        b.extend(id.to_le_bytes());
        b.extend((name.len() as u32).to_le_bytes());
        b.extend(name.as_bytes());
        for v in [1, 0, size, size] {
            b.extend(v.to_le_bytes());
        }
    };
    prim(&mut b, 0, "FLOAT", 4);
    prim(&mut b, 1, "CString", 4);
    prim(&mut b, 2, "UBYTE", 1);
    for (id, name, words) in [(3u32, "CStaticArray<UBYTE>", [0u32, 6, 2]), (4, "Ptr<CThing>", [0, 11, 5])] {
        b.extend(b"DTTY");
        u(&mut b, id);
        s(&mut b, name);
        for v in words {
            u(&mut b, v);
        }
    }
    b.extend(b"ADIM");
    u(&mut b, 0);
    b.extend(b"DTTY");
    u(&mut b, 5);
    s(&mut b, "CThing");
    u(&mut b, 1);
    u(&mut b, 5);
    u(&mut b, u32::MAX);
    b.extend(b"STMB");
    u(&mut b, 4);
    for (m, t) in [("1", 0), ("2", 1), ("3", 3), ("4", 4)] {
        s(&mut b, m);
        u(&mut b, t);
    }
    b.extend(b"EXOB");
    u(&mut b, 1);
    for v in [9, 0, 0, 1, 5] {
        u(&mut b, v);
    }
    b.extend(b"OBTY");
    u(&mut b, 1);
    u(&mut b, 7);
    u(&mut b, 5);
    b.extend(b"EDTY");
    u(&mut b, 0);
    b.extend(b"OBJS");
    u(&mut b, 1);
    u(&mut b, 7);
    u(&mut b, 5);
    b.extend(2.5f32.to_le_bytes());
    s(&mut b, "hello");
    b.extend(b"STAR");
    u(&mut b, 3);
    b.extend([1, 2, 3]);
    u(&mut b, 9);
    b.extend(b"EDOB");
    u(&mut b, 0);
    b.extend(b"METAEND ");
    b
}

#[test]
fn reads_objects_members_and_references() {
    let data = sample();
    let meta = Meta::parse(&data).map_err(|e| e.to_string()).unwrap();
    assert_eq!(meta.of_class("CThing"), vec![7]);
    let thing = meta.object(7).unwrap();
    assert_eq!(thing.get("CThing.1"), Some(&Value::Float(2.5)));
    assert_eq!(thing.get("CThing.2").and_then(Value::text), Some("hello"));
    assert_eq!(thing.get("CThing.3"), Some(&Value::Bytes(&[1, 2, 3])));
    let other = thing.get("CThing.4").and_then(Value::id).unwrap();
    assert_eq!(meta.file_of(other), Some("Content/Test/Other.mdl"));
    assert_eq!(meta.class_of(other), "CThing");
}

#[test]
fn damaged_files_fail_without_panicking() {
    let good = sample();
    for n in 0..good.len() {
        let _ = Meta::parse(&good[..n]).map(|m| m.object(7));
    }
    for i in 0..good.len() {
        let mut bad = good.clone();
        bad[i] ^= 0xff;
        if let Ok(m) = Meta::parse(&bad) {
            let _ = m.object(7);
        }
        let _ = crate::tex::decode(&bad, 64);
        let _ = crate::mesh::file_surfaces(&bad, &|_| None);
    }
}

#[test]
fn class_names_drop_prefixes_and_keys_follow_the_original_game() {
    assert_eq!(crate::names::class("CSS1TriggerEntity"), "Trigger");
    assert_eq!(crate::names::class("SShellsItemEntity"), "ShellsItem");
    assert_eq!(crate::names::class("SCameraEntity"), "SCamera");
    assert_eq!(crate::names::key("CSS1TriggerProperties", "1"), "target01");
    assert_eq!(crate::names::key("CSS1TriggerProperties", "99"), "m99");
    assert_eq!(crate::names::key("SPuppetProperties", "ep_pppPuppetParams"), "pppPuppetParams");
}

/// The game's folder on the developer's machine; tests that need it pass quietly without it.
const GAME: &str = "/mnt/SSD/SteamLibrary/steamapps/common/Serious Sam HD The First Encounter/Content/SeriousSamHD";

struct Disk(String);

impl Files for Disk {
    fn read_range(&self, path: &str, offset: u64, length: u64) -> Option<Vec<u8>> {
        use std::io::{Read, Seek, SeekFrom};
        let mut f = std::fs::File::open(format!("{}/{path}", self.0)).ok()?;
        f.seek(SeekFrom::Start(offset)).ok()?;
        let mut out = Vec::new();
        f.take(length).read_to_end(&mut out).ok()?;
        Some(out)
    }

    fn list(&self, extensions: &[&str]) -> Vec<String> {
        std::fs::read_dir(&self.0)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| e.file_name().into_string().ok())
            .filter(|n| extensions.iter().any(|x| n.to_ascii_lowercase().ends_with(&format!(".{x}"))))
            .collect()
    }
}

#[test]
fn imports_a_real_level() {
    let level = std::env::var("SERIOUS_LEVEL").unwrap_or_else(|_| "Z5_Other/DesertTemple.wld".into());
    if !std::path::Path::new(GAME).exists() {
        return;
    }
    let files = Disk(GAME.into());
    let game = crate::gro::Game::open(&files);
    let data = game.read(&files, &format!("content/serioussamhd/levels/{level}")).unwrap();
    let t = std::time::Instant::now();
    let imported = crate::world::import(&level, &data, &files).unwrap();
    for line in &imported.log {
        eprintln!("{line}");
    }
    let mut counts: HashMap<&str, usize> = HashMap::new();
    for g in &imported.output.groups {
        eprintln!("{}: {} brushes, {} entities", g.name, g.brushes.len(), g.entities.len());
        for e in &g.entities {
            *counts.entry(e.classname.as_str()).or_default() += 1;
        }
    }
    eprintln!("{:?} in {:?}", counts, t.elapsed());
    assert!(imported.output.groups.iter().any(|g| g.name == "Architecture" && !g.brushes.is_empty()));
    let spawners = imported.output.groups.iter().flat_map(|g| &g.entities).filter(|e| e.classname == "MultiSpawner");
    for e in spawners.take(3) {
        eprintln!("{:?}", e.properties);
    }
}
