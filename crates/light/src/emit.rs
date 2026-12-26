//! Faces that give off light, sampled directly: rays sent out at random find a thin lamp too rarely to light a room evenly.

use mapcraft_geom::DVec3;

use crate::charts::Chart;

/// How many glowing faces each chart samples; the gather rays find the rest.
const NEAR: usize = 64;

/// A flat face giving off light.
pub struct Emitter {
    pub chart: u32,
    pub normal: DVec3,
    pub light: DVec3,
    /// How bright `light` is, for sharing the rays out.
    pub power: f64,
    corners: Vec<DVec3>,
    area: f64,
}

/// What an emitter shines on a point when nothing is in the way, over pi: Lambert's formula over its part above the horizon.
fn reaching(corners: &[DVec3], p: DVec3, n: DVec3) -> f64 {
    let mut seen: Vec<DVec3> = Vec::with_capacity(corners.len() + 2);
    for (a, b) in corners.iter().zip(corners.iter().cycle().skip(1)) {
        let (a, b) = (*a - p, *b - p);
        let (h0, h1) = (a.dot(n), b.dot(n));
        if h0 >= 0.0 {
            seen.push(a.normalize_or_zero());
        }
        if (h0 >= 0.0) != (h1 >= 0.0) {
            seen.push(a.lerp(b, h0 / (h0 - h1)).normalize_or_zero());
        }
    }
    let edge = |(a, b): (&DVec3, &DVec3)| a.cross(*b).normalize_or_zero().dot(n) * a.dot(*b).clamp(-1.0, 1.0).acos();
    let sum: f64 = seen.iter().zip(seen.iter().cycle().skip(1)).map(edge).sum();
    (sum / std::f64::consts::TAU).abs()
}

impl Emitter {
    pub fn new(index: usize, c: &Chart, light: DVec3) -> Option<Self> {
        let corners: Vec<DVec3> = c.polygon.iter().map(|p| c.to_world(*p)).collect();
        let area = c.polygon.iter().zip(c.polygon.iter().cycle().skip(1)).map(|(a, b)| a.perp_dot(*b)).sum::<f64>().abs() * 0.5 * c.scale * c.scale;
        let power = light.element_sum() / 3.0;
        (power > 0.0 && area > 0.0 && c.bumps.is_none()).then_some(Self { chart: index as u32, normal: c.normal, light, power, corners, area })
    }

    /// The light over pi this shines on a face at `p` facing `n` with nothing in the way, as a share of its own.
    pub fn share(&self, p: DVec3, n: DVec3) -> f64 {
        let front = self.corners.first().is_some_and(|c| (p - *c).dot(self.normal) > 1e-6);
        if front { reaching(&self.corners, p, n) } else { 0.0 }
    }

    /// The point `u` of the unit square lands on, spread evenly over the face.
    pub fn point(&self, u: f64, v: f64) -> DVec3 {
        let Some((o, rest)) = self.corners.split_first() else { return DVec3::ZERO };
        let mut left = u * self.area;
        let mut at = *o;
        for w in rest.windows(2) {
            let (a, b) = (w[0] - *o, w[1] - *o);
            let size = a.cross(b).length() * 0.5;
            let r = (left / size.max(1e-12)).clamp(0.0, 1.0).sqrt();
            at = *o + a * (r * (1.0 - v)) + b * (r * v);
            if left <= size {
                break;
            }
            left -= size;
        }
        at
    }

    /// How much a sample toward `dir`, `d` long, counts against the others on this face.
    pub fn weight(&self, dir: DVec3, d: f64, n: DVec3) -> f64 {
        n.dot(dir).max(0.0) * (-self.normal.dot(dir)).max(0.0) * self.area / (std::f64::consts::PI * d * d).max(1e-9)
    }
}

/// The emitters that can light chart `c` most, in order of their charts.
pub fn near<'a>(all: &'a [Emitter], c: &Chart) -> Vec<&'a Emitter> {
    let corners: Vec<DVec3> = c.polygon.iter().map(|p| c.to_world(*p)).collect();
    let reach = c.bumps.as_ref().map_or(0.0, |b| b.reach);
    // ponytail: measures every glowing face against every chart; put them in a tree when maps glow with tens of thousands.
    let mut found: Vec<(f64, &Emitter)> = all
        .iter()
        .filter(|e| {
            let Some(from) = e.corners.first() else { return false };
            corners.iter().any(|p| (*p - *from).dot(e.normal) + reach > 1e-6) && e.corners.iter().any(|p| (*p - c.origin).dot(c.normal) + reach > 1e-6)
        })
        .map(|e| {
            let d2 = e.corners.iter().map(|p| crate::bake::chart_distance(c, *p).powi(2)).fold(f64::MAX, f64::min);
            (e.power * e.area / (d2 + e.area), e)
        })
        .collect();
    if found.len() > NEAR {
        found.select_nth_unstable_by(NEAR, |a, b| b.0.total_cmp(&a.0));
        found.truncate(NEAR);
    }
    found.sort_by_key(|(_, e)| e.chart);
    found.into_iter().map(|(_, e)| e).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_disc_overhead_shines_as_the_formula_says() {
        let ring = |r: f64, h: f64| {
            (0..256).map(|i| (f64::from(i) * std::f64::consts::TAU / 256.0).sin_cos()).map(|(s, c)| DVec3::new(c * r, s * r, h)).collect::<Vec<_>>()
        };
        for (r, h) in [(1.0, 1.0), (5.0, 1.0), (0.1, 4.0)] {
            let want = r * r / (r * r + h * h);
            let got = reaching(&ring(r, h), DVec3::ZERO, DVec3::Z);
            assert!((got - want).abs() < want * 0.002, "radius {r} at {h}: {got} vs {want}");
        }
        // A square standing on the floor's edge has half of itself below a point at its middle height, looking up.
        let wall = [DVec3::new(1.0, -1.0, -1.0), DVec3::new(1.0, 1.0, -1.0), DVec3::new(1.0, 1.0, 1.0), DVec3::new(1.0, -1.0, 1.0)];
        let upper = [DVec3::new(1.0, -1.0, 0.0), DVec3::new(1.0, 1.0, 0.0), DVec3::new(1.0, 1.0, 1.0), DVec3::new(1.0, -1.0, 1.0)];
        assert!((reaching(&wall, DVec3::ZERO, DVec3::Z) - reaching(&upper, DVec3::ZERO, DVec3::Z)).abs() < 1e-9, "only what is above the horizon counts");
        assert_eq!(reaching(&wall, DVec3::ZERO, -DVec3::X), 0.0);
    }
}
