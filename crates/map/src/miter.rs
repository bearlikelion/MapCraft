//! Moves neighboring faces out together, so the new sides between them meet halfway through each bend.

use std::collections::BTreeSet;

use mapcraft_geom::{Aabb, DVec3, EPSILON, JOIN, segment_gap};

use crate::brush::share_edge_within;

/// Normals closer than this are the same but for rounding, and would send a shared corner off at random.
const FLAT: f64 = 1e-4;
/// How far, as a share of the distance, a corner may miss the planes of four or more faces that have no point in common.
const UNEVEN: f64 = 0.02;

/// A face to move: its polygon, its unit normal and how far it goes along it.
pub type MovingFace = (Vec<DVec3>, DVec3, f64);

#[derive(Clone, Copy, Debug, PartialEq, thiserror::Error)]
pub enum MiterError {
    #[error("the inside of the bend closes up {0:.0} units out; stop before that")]
    TooTight(f64),
    #[error("the faces around one corner turn too many ways to move out together; pick fewer")]
    Uneven,
}

/// The shortest move that takes a corner each plane's distance along its normal.
fn corner_move(planes: &[(DVec3, f64)]) -> Result<DVec3, MiterError> {
    let (mut v, mut span) = (DVec3::ZERO, Vec::<DVec3>::new());
    for (n, d) in planes {
        let rest = span.iter().fold(*n, |r, s| r - *s * r.dot(*s));
        if rest.length() > FLAT && span.len() < 3 {
            v += rest * ((d - v.dot(*n)) / rest.length_squared());
            span.push(rest.normalize());
        }
    }
    if planes.iter().all(|(n, d)| (v.dot(*n) - d).abs() <= UNEVEN * d.abs() + EPSILON) { Ok(v) } else { Err(MiterError::Uneven) }
}

/// Where the corners of each face go so that every face moves its distance and neighbors stay joined along their shared edges, and which faces are neighbors.
pub fn mitered(faces: &[MovingFace]) -> Result<(Vec<Vec<DVec3>>, Vec<Vec<usize>>), MiterError> {
    let boxes: Vec<Option<Aabb>> = faces.iter().map(|f| Aabb::from_points(f.0.iter().copied()).map(|b| b.expanded(JOIN))).collect();
    let mut beside: Vec<Vec<usize>> = vec![Vec::new(); faces.len()];
    for (i, (a, n, _)) in faces.iter().enumerate() {
        for (j, (b, m, _)) in faces.iter().enumerate().skip(i + 1) {
            // Faces back to back across a seam go their own ways.
            if boxes[i].zip(boxes[j]).is_some_and(|(p, q)| p.intersects(&q)) && n.dot(*m) > -0.99 && share_edge_within(a, b, JOIN) {
                beside[i].push(j);
                beside[j].push(i);
            }
        }
    }
    let mut out = Vec::with_capacity(faces.len());
    let (mut reach, mut folded) = (f64::INFINITY, false);
    for (i, (poly, normal, distance)) in faces.iter().enumerate() {
        let mut moved = Vec::with_capacity(poly.len());
        for p in poly {
            let (mut around, mut next) = (BTreeSet::from([i]), vec![i]);
            while let Some(k) = next.pop() {
                for &j in &beside[k] {
                    let w = &faces[j].0;
                    if w.iter().zip(w.iter().cycle().skip(1)).any(|(a, b)| segment_gap(*p, *a, *b) < JOIN) && around.insert(j) {
                        next.push(j);
                    }
                }
            }
            let planes: Vec<(DVec3, f64)> = around.iter().map(|k| (faces[*k].1, faces[*k].2)).collect();
            moved.push(*p + corner_move(&planes)?);
        }
        let n = poly.len();
        for k in 0..n {
            let l = (k + 1) % n;
            let (before, after) = (poly[l] - poly[k], moved[l] - moved[k]);
            let (full, left) = (before.length_squared(), before.dot(after));
            if left <= EPSILON * full {
                reach = reach.min(distance.abs() * full / (full - left));
            }
            folded |= after.cross(moved[(l + 1) % n] - moved[l]).dot(*normal) < -EPSILON * full;
        }
        out.push(moved);
    }
    match (reach.is_finite(), folded) {
        (true, _) => Err(MiterError::TooTight(reach.floor())),
        (false, true) => Err(MiterError::Uneven),
        (false, false) => Ok((out, beside)),
    }
}
