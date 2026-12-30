//! What a value can ask a thing: how far away it is, and how hollow it is here.

use super::solid::Solid;
use super::*;
use glam::IVec3;
use sylva_core::formula::{NX, Probe, X};

/// `distance` in metres to the thing `to`, below 0 inside a solid. `inside`: how many of its closed surfaces lie round the place. `hollow`: from 0 on open ground to 1 in a crack narrower than `within`.
pub(super) fn ask(b: &Block, what: &str) -> Res<Formula> {
    if matches!(what, "colour" | "slope" | "height") {
        let name = b.word("of").ok_or("`of` is missing: the name of a picture")?;
        let picture = crate::surfaces::image(name, what).ok_or_else(|| format!("of: there is no {what} of a picture called `{name}`"))?;
        return Ok(Formula::Seen(picture, Box::new(num(0.0))));
    }
    let to = b.thing("to")?;
    let probe: Arc<dyn Probe> = match (what, &to.solid) {
        ("hollow", Some(s)) => Arc::new(Hollow(s.clone(), b.number("within", 0.1)?.max(1e-4))),
        ("hollow", None) => return Err("to: only a solid knows its hollows".into()),
        ("inside", _) => Arc::new(Inside::new(&to)),
        (_, Some(s)) => Arc::new(Depth(s.clone())),
        _ => Arc::new(Near::new(&to).ok_or("to: there is nothing to be near to")?),
    };
    Ok(Formula::Ask(probe))
}

fn place(p: &Place) -> Vec3 {
    Vec3::from_slice(&p.of[X..X + 3])
}

struct Depth(Arc<Solid>);
struct Hollow(Arc<Solid>, f32);

impl std::fmt::Debug for Depth {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Depth")
    }
}

impl std::fmt::Debug for Hollow {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Hollow")
    }
}

impl Probe for Depth {
    fn at(&self, p: &Place) -> f32 {
        -self.0.deep_at(place(p))
    }
}

impl Probe for Hollow {
    fn at(&self, p: &Place) -> f32 {
        // Over open ground the air is as deep as one goes out; in a hollow the other side comes near.
        let out = Vec3::from_slice(&p.of[NX..NX + 3]).normalize_or(Vec3::Y);
        let air = -self.0.deep_at(place(p) + out * self.1);
        (1.0 - air / self.1).clamp(0.0, 1.0)
    }
}

/// The points, lines and corners of a thing, sorted into cubes.
#[derive(Debug)]
struct Near {
    cubes: HashMap<IVec3, Vec<Vec3>>,
    wide: f32,
    low: IVec3,
    high: IVec3,
}

impl Near {
    fn new(t: &Thing) -> Option<Self> {
        let mut all: Vec<Vec3> = t.points.iter().map(|p| p.at).chain(t.lines.iter().flat_map(|l| l.at.iter().copied())).chain(t.skin.m.positions.iter().copied()).collect();
        if all.is_empty() {
            all = t.copies.iter().map(|c| c.at).collect();
        }
        let (lo, hi) = all.iter().fold((*all.first()?, *all.first()?), |(a, b), p| (a.min(*p), b.max(*p)));
        let wide = ((hi - lo).max_element() / (all.len() as f32).cbrt()).max(1e-4);
        let cube = |p: Vec3| (p / wide).floor().as_ivec3();
        let mut cubes: HashMap<IVec3, Vec<Vec3>> = HashMap::new();
        all.iter().for_each(|p| cubes.entry(cube(*p)).or_default().push(*p));
        Some(Self { cubes, wide, low: cube(lo), high: cube(hi) })
    }
}

impl Probe for Near {
    fn at(&self, p: &Place) -> f32 {
        let p = place(p);
        let c = (p / self.wide).floor().as_ivec3();
        let mut best = f32::INFINITY;
        // Shells of cubes from the nearest that can hold anything, until no farther one can hold a nearer point.
        let first = (self.low - c).max(c - self.high).max_element().max(0);
        for r in first.. {
            if (r - 1) as f32 * self.wide > best || r > (c - self.low).abs().max((c - self.high).abs()).max_element() {
                break;
            }
            let (from, to) = ((c - r).max(self.low), (c + r).min(self.high));
            for x in from.x..=to.x {
                for y in from.y..=to.y {
                    let step = if (x - c.x).abs() == r || (y - c.y).abs() == r { 1 } else { (2 * r).max(1) };
                    let mut z = c.z - r;
                    while z <= c.z + r {
                        if let Some(l) = self.cubes.get(&IVec3::new(x, y, z)) {
                            best = l.iter().map(|q| q.distance(p)).fold(best, f32::min);
                        }
                        z += step;
                    }
                }
            }
        }
        best
    }
}

/// Triangles by where they stand on a grid that is seen along a slanting ray.
#[derive(Debug)]
pub(super) struct Inside {
    /// Corners as places on the grid, and how far along the ray.
    tris: Vec<[Vec3; 3]>,
    cells: HashMap<glam::IVec2, Vec<u32>>,
    wide: f32,
}

impl Inside {
    /// No edge of anything built by numbers lies along it.
    fn seen(p: Vec3) -> Vec3 {
        Vec3::new(p.x - 0.013_71 * p.y, p.z + 0.031_13 * p.y, p.y)
    }

    pub(super) fn new(t: &Thing) -> Self {
        let s = t.whole();
        let tris: Vec<[Vec3; 3]> = s.m.indices.as_chunks::<3>().0.iter().map(|t| t.map(|i| Self::seen(s.m.positions[i as usize]))).collect();
        let size = tris.iter().map(|[a, b, c]| (a.max(*b).max(*c) - a.min(*b).min(*c)).truncate().max_element()).sum::<f32>() / tris.len().max(1) as f32;
        let wide = size.max(1e-5);
        let mut cells: HashMap<glam::IVec2, Vec<u32>> = HashMap::new();
        for (i, [a, b, c]) in tris.iter().enumerate() {
            let [lo, hi] = [a.min(*b).min(*c), a.max(*b).max(*c)].map(|p| (p.truncate() / wide).floor().as_ivec2());
            for x in lo.x..=hi.x {
                for y in lo.y..=hi.y {
                    cells.entry(glam::IVec2::new(x, y)).or_default().push(i as u32);
                }
            }
        }
        Self { tris, cells, wide }
    }
}

impl Probe for Inside {
    fn at(&self, p: &Place) -> f32 {
        self.count(place(p)) as f32
    }
}

impl Inside {
    /// How many closed surfaces lie round a place.
    pub(super) fn count(&self, p: Vec3) -> i32 {
        let p = Self::seen(p);
        let q = p.truncate();
        let mut sum = 0i32;
        for &i in self.cells.get(&(q / self.wide).floor().as_ivec2()).map_or(&[][..], |l| l) {
            let [a, b, c] = self.tris[i as usize];
            let side = |a: Vec3, b: Vec3| (b.truncate() - a.truncate()).perp_dot(q - a.truncate());
            let (u, v, w) = (side(b, c), side(c, a), side(a, b));
            let area = u + v + w;
            if area == 0.0 || (u < 0.0) != (area < 0.0) || (v < 0.0) != (area < 0.0) || (w < 0.0) != (area < 0.0) {
                continue;
            }
            // Out through a face above it: one more surface lies round it.
            if (a.z * u + b.z * v + c.z * w) / area > p.z {
                sum += if area < 0.0 { 1 } else { -1 };
            }
        }
        sum
    }
}
