//! SurfTimer `.zon` zones: the boxes a Counter-Strike: Source surf server's timer keeps outside the map.

use std::collections::BTreeMap;

use glam::DVec3;

use crate::import::{TRIGGER, box_corners};
use crate::mapcraft::plugin::types::{Brush, Entity, Hull, Vec3};

const WORLD: f64 = 131_072.0;

enum Token<'a> {
    Open,
    Close,
    Text(&'a str),
}

fn tokens(text: &str) -> impl Iterator<Item = Token<'_>> {
    let mut rest = text;
    std::iter::from_fn(move || {
        let tail = rest.get(rest.find(['"', '{', '}'])?..)?;
        if let Some(after) = tail.strip_prefix('{') {
            rest = after;
            return Some(Token::Open);
        }
        if let Some(after) = tail.strip_prefix('}') {
            rest = after;
            return Some(Token::Close);
        }
        let (text, after) = tail.strip_prefix('"')?.split_once('"')?;
        rest = after;
        Some(Token::Text(text))
    })
}

fn vector(text: &str) -> Option<DVec3> {
    let mut n = text.split_whitespace().map(|v| v.parse::<f64>().ok().filter(|v| v.is_finite()));
    Some(DVec3::new(n.next()??, n.next()??, n.next()??).clamp(DVec3::splat(-WORLD), DVec3::splat(WORLD)))
}

/// Each zone's lowercase name and box, leaving out the ones that enclose nothing.
fn boxes(text: &str) -> Vec<(String, DVec3, DVec3)> {
    let mut zones: Vec<(String, [Option<DVec3>; 2])> = Vec::new();
    let (mut depth, mut last, mut key) = (0usize, "", None::<&str>);
    for token in tokens(text) {
        match token {
            Token::Open => {
                depth = depth.saturating_add(1);
                key = None;
                if depth == 2 {
                    zones.push((last.to_ascii_lowercase(), [None; 2]));
                }
            }
            Token::Close => {
                depth = depth.saturating_sub(1);
                key = None;
            }
            Token::Text(text) => {
                last = text;
                // A zone's effects block has flags named start and end too, a level deeper.
                if depth != 2 {
                    continue;
                }
                match (key.take(), zones.last_mut()) {
                    (Some(k), Some(zone)) => {
                        if let Some(corner) = ["start", "end"].iter().position(|c| k.eq_ignore_ascii_case(c)) {
                            zone.1[corner] = vector(text);
                        }
                    }
                    _ => key = Some(text),
                }
            }
        }
    }
    zones.into_iter().filter_map(|(name, [a, b])| Some((name, a?.min(b?), a?.max(b?)))).filter(|(_, lo, hi)| (*hi - *lo).min_element() > 0.0).collect()
}

/// The course of a start or finish zone, 0 for the main one, and whether it is a finish.
fn course_zone(name: &str) -> Option<(u32, bool)> {
    let (course, part) = name.split_once('_')?;
    let course = match course.strip_prefix("bonus") {
        Some(n) => n.parse().ok().filter(|n| *n > 0)?,
        None => (course == "main0").then_some(0)?,
    };
    match part.strip_prefix("end") {
        Some(n) => n.bytes().all(|b| b.is_ascii_digit()).then_some((course, true)),
        None => (part == "start").then_some((course, false)),
    }
}

/// The number of a stage or checkpoint zone, and whether it is a stage.
fn mark(name: &str) -> Option<(u32, bool)> {
    let stage = name.strip_prefix("stage");
    let index = stage.or_else(|| name.strip_prefix("checkpoint"))?.parse().ok()?;
    Some((index, stage.is_some()))
}

fn zone(class: &str, keys: Vec<(String, String)>, lo: DVec3, hi: DVec3) -> Entity {
    let points = box_corners(lo, hi).iter().map(|p| Vec3 { x: p.x, y: p.y, z: p.z }).collect();
    let brush = Brush::Hull(Hull { points, material: TRIGGER.into(), surfaces: Vec::new() });
    Entity { classname: class.into(), properties: keys, connections: Vec::new(), brushes: vec![brush] }
}

/// The zones as SurfsUp entities: each course's start and finishes, main course first, then its stages and checkpoints as splits in order.
pub fn import(text: &str) -> Result<Vec<Entity>, String> {
    let mut courses = Vec::new();
    let mut marks: BTreeMap<u32, (DVec3, DVec3)> = BTreeMap::new();
    for (name, lo, hi) in boxes(text) {
        if let Some((course, finish)) = course_zone(&name) {
            let keys = if course == 0 { Vec::new() } else { vec![("course_id".to_string(), course.to_string())] };
            courses.push(((course, finish), zone(if finish { "zone_finish" } else { "zone_start" }, keys, lo, hi)));
        } else if let Some((index, stage)) = mark(&name) {
            // A stage and a checkpoint with one number are the same place; the timer numbers both from 2.
            if index >= 2 && (stage || !marks.contains_key(&index)) {
                marks.insert(index, (lo, hi));
            }
        }
    }
    let splits = marks.into_values().enumerate().map(|(i, (lo, hi))| zone("zone_split", vec![("split_index".to_string(), i.to_string())], lo, hi));
    courses.sort_by_key(|(order, _)| *order);
    let out: Vec<Entity> = courses.into_iter().map(|(_, zone)| zone).chain(splits).collect();
    if out.is_empty() { Err("the file holds no timer zones".into()) } else { Ok(out) }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ZONES: &str = r#""zones"
{
	"bonus1_end2" { "type" "Box" "start" "8 8 8" "end" "0 0 0" }
	"checkpoint3" { "start" "0 0 0" "end" "3 3 3" }
	"stage3" { "start" "0 0 0" "end" "4 4 4" }
	"checkpoint2" { "start" "0 0 0" "end" "2 2 2" }
	"main0_start"
	{
		"start"		"64 -32 16"
		"end"		"0 32 0"
		"effects" { "timer" { "start" "1" "end" "0" } }
	}
	"main0_end" { "start" "0 0 0" "end" "0 0 0" }
	"teletostart1" { "start" "0 0 0" "end" "9 9 9" }
	"broken" { "start" "nan 0 0" "end"
"#;

    #[test]
    fn reads_courses_and_splits() {
        let zones = import(ZONES).unwrap();
        let seen: Vec<(&str, &[(String, String)])> = zones.iter().map(|z| (z.classname.as_str(), z.properties.as_slice())).collect();
        let key = |k: &str, v: &str| vec![(k.to_string(), v.to_string())];
        assert_eq!(
            seen,
            [
                ("zone_start", &[][..]),
                ("zone_finish", &key("course_id", "1")[..]),
                ("zone_split", &key("split_index", "0")[..]),
                ("zone_split", &key("split_index", "1")[..])
            ]
        );
        let corners = |z: &Entity| match z.brushes.as_slice() {
            [Brush::Hull(h)] => (
                h.points.iter().map(|p| DVec3::new(p.x, p.y, p.z)).fold(DVec3::MAX, DVec3::min),
                h.points.iter().map(|p| DVec3::new(p.x, p.y, p.z)).fold(DVec3::MIN, DVec3::max),
            ),
            _ => panic!("a zone is one box"),
        };
        assert_eq!(corners(&zones[0]), (DVec3::new(0.0, -32.0, 0.0), DVec3::new(64.0, 32.0, 16.0)));
        assert_eq!(corners(&zones[3]).1, DVec3::splat(4.0), "a stage stands in for the checkpoint with its number");
        assert!(import("\"zones\" { \"main0_start\" { \"start\" \"1e400 0 0\" } } } }").is_err());
    }
}
