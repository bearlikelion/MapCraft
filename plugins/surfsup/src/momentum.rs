//! Momentum Mod zone files: the JSON a map's timer zones are kept in, each zone a list of regions swept up from an outline.

use serde_json::Value;

use crate::import::TRIGGER;
use crate::mapcraft::plugin::types::{Brush, Entity, Hull, Vec3};

const WORLD: f64 = 131_072.0;
/// More than any zone file holds, so a damaged one cannot fill the map.
const MAX_ZONES: usize = 4096;
const MAX_POINTS: usize = 256;

fn number(value: &Value) -> Option<f64> {
    value.as_f64().filter(|n| n.is_finite()).map(|n| n.clamp(-WORLD, WORLD))
}

fn list(value: Option<&Value>) -> impl Iterator<Item = &Value> {
    value.and_then(Value::as_array).into_iter().flatten()
}

/// A region as a brush, and whether its outline bends inward; none when it encloses nothing.
fn region(value: &Value) -> Option<(Brush, bool)> {
    let (bottom, height) = (number(value.get("bottom")?)?, number(value.get("height")?)?);
    let outline: Vec<(f64, f64)> = list(value.get("points")).take(MAX_POINTS).filter_map(|p| Some((number(p.get(0)?)?, number(p.get(1)?)?))).collect();
    let turns: Vec<f64> = (0..outline.len())
        .filter_map(|i| {
            let at = |k: usize| outline.get((i + k) % outline.len()).copied();
            let (a, b, c) = (at(0)?, at(1)?, at(2)?);
            Some((b.0 - a.0) * (c.1 - b.1) - (b.1 - a.1) * (c.0 - b.0))
        })
        .collect();
    let area: f64 = turns.iter().sum();
    if outline.len() < 3 || height <= 0.0 || area == 0.0 {
        return None;
    }
    let points = outline.iter().flat_map(|&(x, y)| [bottom, bottom + height].map(|z| Vec3 { x, y, z })).collect();
    // ponytail: a concave outline comes in as the hull around it; split it into convex brushes if zone files turn up with them.
    let bent = turns.iter().any(|t| t * area < 0.0);
    Some((Brush::Hull(Hull { points, material: TRIGGER.into(), surfaces: Vec::new() }), bent))
}

/// The zones as SurfsUp entities: each track's start and finish, main track first, each track's other checkpoints as its splits in order, then the areas that allow bunny hopping. The notes say what did not come over as the file has it.
pub fn import(text: &str) -> Result<(Vec<Entity>, Vec<String>), String> {
    let file: Value = serde_json::from_str(text).map_err(|e| format!("this is not a Momentum Mod zone file: {e}"))?;
    let tracks = file.get("tracks").filter(|t| t.is_object()).ok_or("this is not a Momentum Mod zone file: it has no tracks")?;
    let mut bent = 0usize;
    let mut zone = |class: &str, keys: Vec<(String, String)>, regions: &mut dyn Iterator<Item = &Value>| -> Option<Entity> {
        let brushes: Vec<Brush> = regions.take(MAX_ZONES).filter_map(region).inspect(|(_, b)| bent += usize::from(*b)).map(|(brush, _)| brush).collect();
        (!brushes.is_empty()).then(|| Entity { classname: class.into(), properties: keys, connections: Vec::new(), brushes })
    };
    let (mut out, mut splits, mut skipped) = (Vec::new(), Vec::new(), 0usize);
    let bonuses = list(tracks.get("bonuses")).enumerate().map(|(i, track)| (i + 1, track));
    for (course, track) in tracks.get("main").map(|track| (0, track)).into_iter().chain(bonuses).take(MAX_ZONES) {
        let zones = track.get("zones");
        let keys = || if course == 0 { Vec::new() } else { vec![("course_id".to_string(), course.to_string())] };
        let segments = || list(zones.and_then(|z| z.get("segments")));
        let mut checkpoints = segments().flat_map(|s| list(s.get("checkpoints"))).take(MAX_ZONES);
        out.extend(checkpoints.next().and_then(|z| zone("zone_start", keys(), &mut list(z.get("regions")))));
        out.extend(zones.and_then(|z| z.get("end")).and_then(|z| zone("zone_finish", keys(), &mut list(z.get("regions")))));
        for (index, mut split) in checkpoints.filter_map(|z| zone("zone_split", keys(), &mut list(z.get("regions")))).enumerate() {
            split.properties.push(("split_index".into(), index.to_string()));
            splits.push(split);
        }
        skipped += segments().flat_map(|s| list(s.get("cancel"))).take(MAX_ZONES).count();
    }
    out.extend(splits);
    for (kind, regions) in file.get("globalRegions").and_then(Value::as_object).into_iter().flatten() {
        if kind == "allowBhop" {
            out.extend(list(Some(regions)).take(MAX_ZONES).filter_map(|r| zone("bhop_zone", Vec::new(), &mut std::iter::once(r))));
        } else {
            skipped += list(Some(regions)).take(MAX_ZONES).count();
        }
    }
    if out.is_empty() {
        return Err("the file holds no timer zones".into());
    }
    let mut notes = Vec::new();
    if skipped > 0 {
        notes.push(format!("Left out {skipped} cancel zones and global regions SurfsUp has no zone for"));
    }
    if bent > 0 {
        notes.push(format!("{bent} zone outlines bend inward; each came in as the convex shape around it"));
    }
    Ok((out, notes))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ZONES: &str = r#"{
        "formatVersion": 1,
        "tracks": {
            "main": {
                "zones": {
                    "segments": [
                        { "checkpoints": [
                            { "regions": [{ "points": [[0, 0], [64, 0], [64, 32], [0, 32]], "bottom": 16, "height": 100, "teleDestTargetname": "start" }] },
                            { "regions": [{ "points": [[0, 0], [8, 0], [8, 8]], "bottom": 0, "height": 0 }] },
                            { "regions": [{ "points": [[0, 0], [8, 0], [8, 8]], "bottom": 0, "height": 8 }, { "points": "bad" }] }
                        ], "cancel": [{ "regions": [] }] },
                        { "checkpoints": [{ "regions": [{ "points": [[0, 0], [4, 0], [1, 1], [0, 4]], "bottom": 0, "height": 8 }] }] }
                    ],
                    "end": { "regions": [{ "points": [[0, 0], [1, 0], [1, 1]], "bottom": 0, "height": 1 }, { "points": [[2, 2], [3, 2], [3, 3]], "bottom": 0, "height": 1 }] }
                }
            },
            "bonuses": [{ "zones": {
                "segments": [{ "checkpoints": [{ "regions": [{ "points": [[0, 0], [1, 0], [1, 1]], "bottom": 0, "height": 1 }] }, { "regions": [] }, { "regions": [{ "points": [[0, 0], [1, 0], [1, 1]], "bottom": 0, "height": 1 }] }] }],
                "end": { "regions": [{ "points": [[0, 0], [1, 0], [1, 1]], "bottom": 1e300, "height": 1 }] }
            } }]
        },
        "globalRegions": { "allowBhop": [{ "points": [[0, 0], [1, 0], [1, 1]], "bottom": 0, "height": 1 }, 7], "other": [{}, {}] }
    }"#;

    #[test]
    fn reads_tracks_splits_and_bhop_areas() {
        let (zones, notes) = import(ZONES).unwrap();
        let seen: Vec<(&str, &[(String, String)], usize)> = zones.iter().map(|z| (z.classname.as_str(), z.properties.as_slice(), z.brushes.len())).collect();
        let key = |k: &str, v: &str| vec![(k.to_string(), v.to_string())];
        assert_eq!(
            seen,
            [
                ("zone_start", &[][..], 1),
                ("zone_finish", &[][..], 2),
                ("zone_start", &key("course_id", "1")[..], 1),
                ("zone_finish", &key("course_id", "1")[..], 1),
                ("zone_split", &key("split_index", "0")[..], 1),
                ("zone_split", &key("split_index", "1")[..], 1),
                ("zone_split", &[key("course_id", "1"), key("split_index", "0")].concat()[..], 1),
                ("bhop_zone", &[][..], 1)
            ],
            "a checkpoint that encloses nothing is no split, a stage's start is one, and each track counts its own"
        );
        let Some(Brush::Hull(start)) = zones[0].brushes.first() else { panic!("a region is one hull") };
        assert_eq!(start.points.len(), 8);
        assert!(start.points.iter().all(|p| p.z == 16.0 || p.z == 116.0) && start.points.iter().any(|p| p.x == 64.0 && p.y == 32.0));
        assert_eq!(notes.len(), 2, "{notes:?}");
        assert!(notes[0].starts_with("Left out 3 cancel zones") && notes[1].starts_with("1 zone outlines"), "{notes:?}");
        for bad in ["", "[]", "{}", r#"{"tracks": 3}"#, r#"{"tracks": {"main": {"zones": {"segments": 4, "end": []}}}}"#, &"[".repeat(100_000)] {
            assert!(import(bad).is_err(), "{}", &bad[..bad.len().min(40)]);
        }
    }
}
