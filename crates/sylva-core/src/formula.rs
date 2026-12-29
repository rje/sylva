//! Formulas: numbers of a node graph that differ from place to place. See `docs/plans/nodes.md`, section 3.
//!
//! Every value has three parts, so that colours need nothing of their own; a plain number has three equal ones.

use crate::splitmix64;
use glam::{IVec3, Vec3};
use std::f32::consts::TAU;
use std::sync::Arc;

/// What a formula can ask about the place it is worked out for. `VARS` holds their names.
pub const VARS: [&str; 20] = ["t", "a", "u", "v", "x", "y", "z", "nx", "ny", "nz", "i", "n", "k", "panel", "q", "band", "p", "side", "level", "r"];
pub const T: usize = 0;
pub const A: usize = 1;
pub const U: usize = 2;
pub const V: usize = 3;
pub const X: usize = 4;
pub const NX: usize = 7;
pub const I: usize = 10;
pub const N: usize = 11;
pub const K: usize = 12;
pub const PANEL: usize = 13;
pub const Q: usize = 14;
pub const BAND: usize = 15;
pub const P: usize = 16;
pub const SIDE: usize = 17;
pub const LEVEL: usize = 18;
pub const R: usize = 19;

/// A place, or a thing at it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Place {
    pub of: [f32; VARS.len()],
    /// Which element this is, for `rand`.
    pub element: u64,
    /// Distance between samples. Patterns leave out what is finer than two of them; 0 keeps everything.
    pub cell: f32,
    /// Metres round and along, where the place lies on a surface with a chart.
    pub chart: [f32; 2],
    /// For a picture that repeats: after how many metres of `u` and `v`.
    pub wrap: f32,
}

impl Place {
    pub fn with(mut self, var: usize, v: f32) -> Self {
        self.of[var] = v;
        self
    }

    pub fn at(mut self, p: Vec3) -> Self {
        self.of[X..X + 3].copy_from_slice(&p.to_array());
        self
    }

    pub fn facing(mut self, n: Vec3) -> Self {
        self.of[NX..NX + 3].copy_from_slice(&n.to_array());
        self
    }

    /// The five neighbours one sample away: round, along, and in the three directions of space.
    fn beside(&self, way: usize) -> Self {
        let (mut p, c) = (*self, self.cell);
        match way {
            0 => (p.of[U], p.of[A]) = (p.of[U] + c, p.of[A] + c / self.chart[0].max(1e-6)),
            1 => (p.of[V], p.of[T]) = (p.of[V] + c, p.of[T] + c / self.chart[1].max(1e-6)),
            k => p.of[X + k - 2] += c,
        }
        p
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Op {
    Add, Sub, Mul, Div, Pow, Neg, Less, More, And, Or,
    Min, Max, Clamp, Mix, Smooth, Abs, Sin, Cos, Wave, Floor, Fract, Round, Sqrt, Exp, Length, Rgb, Part(u8),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pattern {
    /// Lumps of several sizes, 0 to 1.
    Noise,
    /// Sharp crests between round hollows, 0 to 1.
    Ridged,
    /// `noise` that meets itself after a turn: `ring(a, along, lumps a turn)`.
    Ring,
    /// Cells: distance to the middle of the nearest, to the border, and a number that only this cell has.
    Cells,
    /// Inside a stone with `n` flat faces, 1 across: 0 on its skin, more within.
    Hull,
    /// One number for each whole number.
    Hash,
}

#[derive(Clone, Debug)]
pub enum Formula {
    Is(Vec3),
    Var(usize),
    /// A value handed in or named elsewhere. Gone once the formula is bound.
    Name(String),
    Op(Op, Vec<Formula>),
    Pattern(Pattern, u32, Vec<Formula>),
    /// Another number for every element (`rand`), or for every run of the block (`draw`).
    Rand(u32, Box<[Formula; 2]>),
    Draw(u32, Box<[Formula; 2]>),
    /// Values at places, joined smoothly.
    Keys(Box<Formula>, Arc<Vec<(f32, Formula)>>),
    /// `rows(s, n, width)`: how far `s` of `n` lies along a row whose members, `k`, have these widths; the row is 1 long.
    Rows(Box<[Formula; 3]>),
    /// How deep inside the handed outline a point lies.
    Edge(Box<[Formula; 2]>, Arc<Vec<glam::Vec2>>),
}

use Formula::*;

pub fn num(v: f32) -> Formula {
    Is(Vec3::splat(v))
}

/// Gives names a meaning, and the seeds of one run.
pub trait Names {
    /// What `name` stands for, already bound.
    fn named(&self, name: &str) -> Result<Formula, String>;
    fn seed(&self) -> u64;
    fn outline(&self) -> Option<Arc<Vec<glam::Vec2>>>;
}

fn unit(h: u64) -> f32 {
    (splitmix64(h) >> 40) as f32 / (1u64 << 24) as f32
}

impl Formula {
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut p = Parser { text, at: 0, sites: 0 };
        let f = p.either()?;
        p.space();
        if p.at < text.len() { Err(format!("`{}` is left over in \"{text}\"", &text[p.at..])) } else { Ok(f) }
    }

    /// Puts in all that is known before any place is: handed values, other blocks' values, this run's draws.
    pub fn bind(&self, names: &dyn Names) -> Result<Self, String> {
        let all = |a: &[Formula]| a.iter().map(|f| f.bind(names)).collect::<Result<Vec<_>, _>>();
        let mix = |site: u32| names.seed() ^ u64::from(site).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        let two = |a: &[Formula; 2]| Ok::<_, String>(Box::new([a[0].bind(names)?, a[1].bind(names)?]));
        let out = match self {
            Is(_) | Var(_) => return Ok(self.clone()),
            Name(n) => return names.named(n),
            Op(o, a) => Op(*o, all(a)?),
            Pattern(p, site, a) => Pattern(*p, (splitmix64(mix(*site)) >> 32) as u32, all(a)?),
            Rand(site, a) => return Ok(Rand((splitmix64(mix(*site)) >> 32) as u32, two(a)?)),
            Draw(site, a) => {
                let a = two(a)?;
                let f = unit(mix(*site));
                Op(Op::Mix, vec![a[0].clone(), a[1].clone(), num(f)])
            }
            Keys(at, keys) => Keys(Box::new(at.bind(names)?), Arc::new(keys.iter().map(|(t, f)| Ok((*t, f.bind(names)?))).collect::<Result<_, String>>()?)),
            Rows(a) => Rows(Box::new([a[0].bind(names)?, a[1].bind(names)?, a[2].bind(names)?])),
            Edge(a, _) => Edge(two(a)?, names.outline().ok_or("`edge` needs an outline, and nothing hands one in")?),
        };
        // What depends on no place is worked out once.
        Ok(if out.fixed() { Is(out.at(&Place::default())) } else { out })
    }

    fn fixed(&self) -> bool {
        match self {
            Is(_) => true,
            Var(_) | Name(_) | Rand(..) | Edge(..) => false,
            Draw(_, a) => a.iter().all(Self::fixed),
            Op(_, a) | Pattern(_, _, a) => a.iter().all(Self::fixed),
            Keys(a, k) => a.fixed() && k.iter().all(|k| k.1.fixed()),
            // `k` belongs to the row itself.
            Rows(a) => a.iter().all(|f| f.without_k().fixed()),
        }
    }

    fn without_k(&self) -> Self {
        match self {
            Var(K) => num(0.0),
            Op(o, a) => Op(*o, a.iter().map(Self::without_k).collect()),
            Pattern(p, s, a) => Pattern(*p, *s, a.iter().map(Self::without_k).collect()),
            other => other.clone(),
        }
    }

    /// The number at a place.
    pub fn num(&self, p: &Place) -> f32 {
        self.at(p).x
    }

    pub fn at(&self, p: &Place) -> Vec3 {
        match self {
            Is(v) => *v,
            Var(i) => Vec3::splat(p.of[*i]),
            Name(_) => Vec3::ZERO,
            Op(o, a) => op(*o, a, p),
            Pattern(k, seed, a) => pattern(*k, *seed, a, p),
            Rand(site, a) | Draw(site, a) => {
                let f = unit(splitmix64(p.element ^ 0x5EED) ^ (u64::from(*site) << 20));
                a[0].at(p).lerp(a[1].at(p), f)
            }
            Keys(at, keys) => {
                let t = at.num(p);
                let k = keys.partition_point(|k| k.0 < t);
                if k == 0 {
                    return keys[0].1.at(p);
                }
                if k == keys.len() {
                    return keys[k - 1].1.at(p);
                }
                let (a, b) = (&keys[k - 1], &keys[k]);
                a.1.at(p).lerp(b.1.at(p), smooth((t - a.0) / (b.0 - a.0).max(1e-6)))
            }
            Rows(a) => {
                let (s, n) = (a[0].num(p), a[1].num(p).round().max(1.0));
                let (mut before, mut all) = (0.0, 0.0);
                for k in 0..n as usize {
                    let w = a[2].num(&p.with(K, k as f32)).max(0.0);
                    before += w * (s - k as f32).clamp(0.0, 1.0);
                    all += w;
                }
                Vec3::splat(before / all.max(1e-9))
            }
            Edge(a, line) => Vec3::splat(inside(line, glam::Vec2::new(a[0].num(p), a[1].num(p)))),
        }
    }
}

/// Distance to the outline, positive within. It runs against the clock.
fn inside(line: &[glam::Vec2], p: glam::Vec2) -> f32 {
    let mut d = f32::INFINITY;
    for (k, a) in line.iter().enumerate() {
        let way = (line[(k + 1) % line.len()] - *a).normalize_or_zero();
        d = d.min(way.perp_dot(p - *a));
    }
    d
}

pub fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn op(o: Op, a: &[Formula], p: &Place) -> Vec3 {
    let v = |k: usize| a[k].at(p);
    let yes = |b: bool| Vec3::splat(f32::from(u8::from(b)));
    match o {
        Op::Add => v(0) + v(1),
        Op::Sub => v(0) - v(1),
        Op::Mul => v(0) * v(1),
        Op::Div => {
            let d = v(1);
            v(0) / Vec3::select(d.cmpeq(Vec3::ZERO), Vec3::splat(1e-9), d)
        }
        Op::Pow => {
            let (b, e) = (v(0).max(Vec3::ZERO), v(1).x);
            Vec3::new(b.x.powf(e), b.y.powf(e), b.z.powf(e))
        }
        Op::Neg => -v(0),
        Op::Less => yes(v(0).x < v(1).x),
        Op::More => yes(v(0).x > v(1).x),
        Op::And => yes(v(0).x > 0.0 && v(1).x > 0.0),
        Op::Or => yes(v(0).x > 0.0 || v(1).x > 0.0),
        Op::Min => (1..a.len()).fold(v(0), |m, k| m.min(v(k))),
        Op::Max => (1..a.len()).fold(v(0), |m, k| m.max(v(k))),
        Op::Clamp => if a.len() == 1 { v(0).clamp(Vec3::ZERO, Vec3::ONE) } else { v(0).max(v(1)).min(v(2)) },
        Op::Mix => v(0).lerp(v(1), v(2).x),
        // With one part, from 0 to 1; with three, `smooth(from, to, x)`.
        Op::Smooth => Vec3::splat(if a.len() == 1 { smooth(v(0).x) } else {
            let (lo, hi) = (v(0).x, v(1).x);
            smooth((v(2).x - lo) / if hi == lo { 1e-9 } else { hi - lo })
        }),
        Op::Abs => v(0).abs(),
        Op::Sin => Vec3::splat(v(0).x.sin()),
        Op::Cos => Vec3::splat(v(0).x.cos()),
        Op::Wave => Vec3::splat((v(0).x * TAU).sin()),
        Op::Floor => v(0).floor(),
        Op::Fract => v(0) - v(0).floor(),
        Op::Round => v(0).round(),
        Op::Sqrt => Vec3::splat(v(0).x.max(0.0).sqrt()),
        Op::Exp => Vec3::splat(v(0).x.exp()),
        Op::Length => Vec3::splat(a.iter().map(|f| f.num(p).powi(2)).sum::<f32>().sqrt()),
        Op::Rgb => Vec3::new(v(0).x, v(1).x, v(2).x),
        Op::Part(k) => Vec3::splat(v(0)[k as usize]),
    }
}

fn hash(x: i32, y: i32, z: i32, seed: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(374_761_393) ^ (y as u32).wrapping_mul(668_265_263) ^ (z as u32).wrapping_mul(2_147_483_647) ^ seed.wrapping_mul(1_597_334_677);
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    h ^= h >> 16;
    (h & 0x00FF_FFFF) as f32 / 16_777_215.0
}

/// `i`, starting over after `turn` steps in each direction where that is not 0.
fn wrapped(i: IVec3, turn: IVec3) -> IVec3 {
    let one = |i: i32, t: i32| if t > 0 { i.rem_euclid(t) } else { i };
    IVec3::new(one(i.x, turn.x), one(i.y, turn.y), one(i.z, turn.z))
}

/// One size of lumps, -1 to 1, from random slopes at whole numbers. `turn` is after how many lumps each direction repeats.
fn lumps(p: Vec3, turn: IVec3, seed: u32) -> f32 {
    let f = p.floor();
    let (i, d) = (f.as_ivec3(), p - f);
    let s = d * d * d * (d * (d * 6.0 - 15.0) + 10.0);
    let corner = |x: i32, y: i32, z: i32| {
        let c = wrapped(i + IVec3::new(x, y, z), turn);
        let h = (hash(c.x, c.y, c.z, seed) * 11.999) as u32;
        let q = d - Vec3::new(x as f32, y as f32, z as f32);
        // Toward the middles of the twelve edges of a cube.
        let (a, b) = match h / 4 { 0 => (q.x, q.y), 1 => (q.x, q.z), _ => (q.y, q.z) };
        (if h & 1 == 0 { a } else { -a }) + (if h & 2 == 0 { b } else { -b })
    };
    let mix = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let face = |z: i32| mix(mix(corner(0, 0, z), corner(1, 0, z), s.x), mix(corner(0, 1, z), corner(1, 1, z), s.x), s.y);
    mix(face(0), face(1), s.z)
}

fn pattern(kind: Pattern, seed: u32, a: &[Formula], p: &Place) -> Vec3 {
    let coords = |p: &Place| {
        let c = |k: usize| a.get(k).map_or(0.0, |f| f.num(p));
        Vec3::new(c(0), c(1), c(2))
    };
    // How far the pattern's own coordinates move from one sample to the next.
    let wide = |used: usize| {
        if p.cell <= 0.0 {
            return 0.0;
        }
        let here = coords(p);
        let far = |way| (coords(&p.beside(way)) - here).to_array()[..used].iter().fold(0.0f32, |m, d| m.max(d.abs()));
        (0..5).map(far).filter(|d| d.is_finite()).fold(0.0, f32::max)
    };
    // In a picture that repeats, a pattern does so after as many whole cells as fit; its scale gives way a little.
    let (mut scale, mut turns) = (Vec3::ONE, IVec3::ZERO);
    if p.wrap > 0.0 {
        let here = coords(p);
        let far = (coords(&p.with(U, p.of[U] + p.wrap)) - here).abs().max((coords(&p.with(V, p.of[V] + p.wrap)) - here).abs());
        for k in 0..3 {
            if far[k] > 0.01 {
                turns[k] = far[k].round().max(1.0) as i32;
                scale[k] = turns[k] as f32 / far[k];
            }
        }
    }
    let coords = |p: &Place| coords(p) * scale;
    // Lumps of `size` fade out between four and two samples each.
    let seen = |wide: f32, fine: f32| 1.0 - smooth((wide * fine - 0.25) / 0.25);
    match kind {
        Pattern::Noise | Pattern::Ring => {
            let (mut c, turn) = (coords(p), if kind == Pattern::Ring { a.get(2).map_or(1.0, |f| f.num(p)).round().max(1.0) } else { 0.0 });
            let w = wide(if turn > 0.0 { 2 } else { 3 }) * turn.max(1.0);
            if turn > 0.0 {
                c = Vec3::new(c.x.rem_euclid(1.0) * turn, c.y, 0.5);
            }
            let (mut sum, mut fine) = (0.0, 1.0);
            for o in 0..5u32 {
                let s = seen(w, fine);
                if s <= 0.0 {
                    break;
                }
                sum += s * lumps(c * fine + o as f32 * if turn > 0.0 { Vec3::Y } else { Vec3::ONE } * 0.37, if turn > 0.0 { IVec3::X * (turn * fine) as i32 } else { turns * fine as i32 }, seed.wrapping_add(o * 97)) / fine;
                fine *= 2.0;
            }
            Vec3::splat((0.5 + 0.42 * sum).clamp(0.0, 1.0))
        }
        Pattern::Ridged => {
            let (c, w) = (coords(p), wide(3));
            let (mut sum, mut fine, mut all, mut weight) = (0.0, 1.0, 0.0, 1.0);
            for o in 0..5u32 {
                let r = 1.0 - (1.6 * lumps(c * fine + o as f32 * 0.37, turns * fine as i32, seed.wrapping_add(o * 131))).abs().min(1.0);
                let s = seen(w, fine);
                // A size too fine to see counts with its average.
                sum += (s * r * r + (1.0 - s) * 0.45) * weight / fine;
                all += 1.0 / fine;
                weight = if s > 0.0 { (r * 1.6).clamp(0.2, 1.0) } else { weight };
                fine *= 2.0;
            }
            Vec3::splat(sum / all)
        }
        Pattern::Cells => {
            let c = coords(p);
            let (f, mut best, mut next) = (c.floor(), (f32::INFINITY, 0.0, Vec3::ZERO), f32::INFINITY);
            let mut near = [(Vec3::ZERO, 0.0f32); 27];
            for (k, n) in near.iter_mut().enumerate() {
                let o = Vec3::new((k % 3) as f32 - 1.0, (k / 3 % 3) as f32 - 1.0, (k / 9) as f32 - 1.0);
                let i = wrapped((f + o).as_ivec3(), turns);
                let q = f + o + Vec3::new(hash(i.x, i.y, i.z, seed), hash(i.x, i.y, i.z, seed ^ 0x5A17), hash(i.x, i.y, i.z, seed ^ 0x9C3D)) * 0.9 + 0.05;
                *n = (q, hash(i.x, i.y, i.z, seed ^ 0x71F1));
                let d = q.distance(c);
                if d < best.0 {
                    best = (d, n.1, q);
                }
            }
            for (q, _) in near.iter().filter(|n| n.0 != best.2) {
                // To the wall halfway between the two.
                next = next.min(((*q + best.2) * 0.5 - c).dot((*q - best.2).normalize_or_zero()));
            }
            Vec3::new(best.0, next, best.1)
        }
        Pattern::Hull => {
            let (c, n) = (coords(p), a.get(3).map_or(12.0, |f| f.num(p)).max(4.0) as usize);
            let mut d = f32::INFINITY;
            for k in 0..n {
                // Even over the ball, each a little off, and at its own distance.
                let h = |s: u32| hash(k as i32, 0, 0, seed ^ s);
                let y = 1.0 - 2.0 * (k as f32 + 0.5 + 0.6 * (h(1) - 0.5)) / n as f32;
                let round = k as f32 * 2.399_963 + h(2) * 0.9;
                let r = (1.0 - y * y).max(0.0).sqrt();
                d = d.min(0.5 * (0.72 + 0.28 * h(3)) - c.dot(Vec3::new(r * round.cos(), y, r * round.sin())));
            }
            Vec3::splat(d)
        }
        Pattern::Hash => {
            let c = coords(p);
            Vec3::splat(hash(c.x.round() as i32, c.y.round() as i32, c.z.round() as i32, seed))
        }
    }
}

struct Parser<'a> {
    text: &'a str,
    at: usize,
    sites: u32,
}

impl Parser<'_> {
    fn space(&mut self) {
        self.at += self.text[self.at..].len() - self.text[self.at..].trim_start().len();
    }

    fn eat(&mut self, what: &str) -> bool {
        self.space();
        let rest = &self.text[self.at..];
        // Words end where a letter does not follow.
        let word = what.chars().all(char::is_alphabetic) && rest[what.len().min(rest.len())..].starts_with(|c: char| c.is_alphanumeric() || c == '_');
        let hit = rest.starts_with(what) && !word;
        self.at += if hit { what.len() } else { 0 };
        hit
    }

    fn binary(&mut self, signs: &[(&str, Op)], next: fn(&mut Self) -> Result<Formula, String>) -> Result<Formula, String> {
        let mut left = next(self)?;
        'more: loop {
            for (sign, o) in signs {
                if self.eat(sign) {
                    left = Op(*o, vec![left, next(self)?]);
                    continue 'more;
                }
            }
            return Ok(left);
        }
    }

    fn either(&mut self) -> Result<Formula, String> {
        self.binary(&[("or", Op::Or)], |p| p.binary(&[("and", Op::And)], |p| p.binary(&[("<", Op::Less), (">", Op::More)], Self::sum)))
    }

    fn sum(&mut self) -> Result<Formula, String> {
        self.binary(&[("+", Op::Add), ("-", Op::Sub)], |p| p.binary(&[("*", Op::Mul), ("/", Op::Div)], Self::sign))
    }

    fn sign(&mut self) -> Result<Formula, String> {
        if self.eat("-") {
            return Ok(Op(Op::Neg, vec![self.sign()?]));
        }
        let base = self.one()?;
        Ok(if self.eat("^") { Op(Op::Pow, vec![base, self.sign()?]) } else { base })
    }

    fn one(&mut self) -> Result<Formula, String> {
        self.space();
        let wrong = |p: &Self| format!("\"{}\" breaks off or goes wrong at character {}", p.text, p.at + 1);
        if self.eat("(") {
            let f = self.either()?;
            return if self.eat(")") { self.part(f) } else { Err(wrong(self)) };
        }
        let rest = &self.text[self.at..];
        let len = rest.find(|c: char| !(c.is_ascii_digit() || c == '.')).unwrap_or(rest.len());
        if len > 0 {
            self.at += len;
            return rest[..len].parse().map(num).map_err(|_| wrong(self));
        }
        let named = rest.starts_with('@');
        let from = usize::from(named);
        let len = rest[from..].find(|c: char| !(c.is_alphanumeric() || c == '_')).unwrap_or(rest.len() - from);
        if len == 0 {
            return Err(wrong(self));
        }
        let word = &rest[from..from + len];
        self.at += from + len;
        let f = if !named && self.eat("(") {
            let mut a = vec![self.either()?];
            while self.eat(",") {
                a.push(self.either()?);
            }
            if !self.eat(")") {
                return Err(wrong(self));
            }
            self.call(word, a)?
        } else if let Some(i) = VARS.iter().position(|v| *v == word).filter(|_| !named) {
            Var(i)
        } else {
            Name(word.into())
        };
        self.part(f)
    }

    fn part(&mut self, f: Formula) -> Result<Formula, String> {
        for (k, name) in [".x", ".y", ".z"].into_iter().enumerate() {
            if self.text[self.at..].starts_with(name) {
                self.at += 2;
                return Ok(Op(Op::Part(k as u8), vec![f]));
            }
        }
        Ok(f)
    }

    fn call(&mut self, word: &str, a: Vec<Formula>) -> Result<Formula, String> {
        self.sites += 1;
        let site = self.sites;
        let two = |a: Vec<Formula>| <[Formula; 2]>::try_from(a).map(Box::new).map_err(|_| format!("`{word}` takes two values"));
        let (o, least, most) = match word {
            "rand" => return Ok(Rand(site, two(a)?)),
            "draw" => return Ok(Draw(site, two(a)?)),
            "edge" => return Ok(Edge(two(a)?, Arc::default())),
            "rows" => return Ok(Rows(Box::new(<[Formula; 3]>::try_from(a).map_err(|_| "`rows` takes a place, a number and a width")?))),
            "noise" => return Ok(Pattern(Pattern::Noise, site, a)),
            "ridged" => return Ok(Pattern(Pattern::Ridged, site, a)),
            "ring" => return Ok(Pattern(Pattern::Ring, site, a)),
            "cells" => return Ok(Pattern(Pattern::Cells, site, a)),
            "hull" => return Ok(Pattern(Pattern::Hull, site, a)),
            "hash" => return Ok(Pattern(Pattern::Hash, site, a)),
            "min" => (Op::Min, 2, 9),
            "max" => (Op::Max, 2, 9),
            "clamp" => (Op::Clamp, 1, 3),
            "mix" => (Op::Mix, 3, 3),
            "smooth" => (Op::Smooth, 1, 3),
            "abs" => (Op::Abs, 1, 1),
            "sin" => (Op::Sin, 1, 1),
            "cos" => (Op::Cos, 1, 1),
            "wave" => (Op::Wave, 1, 1),
            "floor" => (Op::Floor, 1, 1),
            "fract" => (Op::Fract, 1, 1),
            "round" => (Op::Round, 1, 1),
            "sqrt" => (Op::Sqrt, 1, 1),
            "exp" => (Op::Exp, 1, 1),
            "length" => (Op::Length, 1, 3),
            "rgb" => (Op::Rgb, 3, 3),
            _ => return Err(format!("no formula is called `{word}`")),
        };
        if a.len() < least || a.len() > most || (least == 1 && most == 3 && a.len() == 2 && o != Op::Length) {
            return Err(format!("`{word}` takes {least}{} values, not {}", if most > least { " or more" } else { "" }, a.len()));
        }
        Ok(Op(o, a))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct None;
    impl Names for None {
        fn named(&self, n: &str) -> Result<Formula, String> {
            if n == "wide" { Ok(num(2.0)) } else { Err(format!("nothing is called {n}")) }
        }
        fn seed(&self) -> u64 {
            7
        }
        fn outline(&self) -> Option<Arc<Vec<glam::Vec2>>> {
            Option::None
        }
    }

    fn at(text: &str, p: &Place) -> f32 {
        Formula::parse(text).unwrap().bind(&None).unwrap().num(p)
    }

    #[test]
    fn sums_come_out_right() {
        let p = Place::default().with(T, 0.5);
        for (text, want) in [("1 + 2 * 3", 7.0), ("-2 ^ 2", -4.0), ("(1 - t) * wide", 1.0), ("t > 0.2 and t < 0.4", 0.0), ("rgb(1, 2, 3).y", 2.0), ("8 / 2 / 2", 2.0), ("smooth(0, 1, t)", 0.5), ("rows(1, 2, 1 + 2 * k)", 0.25)] {
            assert!((at(text, &p) - want).abs() < 1e-6, "{text} gave {}", at(text, &p));
        }
        for text in ["1 +", "foo(2)", "2 3", "(1", "min(1)", ""] {
            assert!(Formula::parse(text).is_err(), "{text} was taken");
        }
    }

    #[test]
    fn patterns_leave_out_what_no_sample_can_hold() {
        // Along a line, a coarse look at fine noise is flat, and a coarse look at broad noise is the noise itself.
        let spread = |text: &str, cell: f32| {
            let v: Vec<f32> = (0..200).map(|k| at(text, &Place { cell, ..Default::default() }.at(Vec3::X * k as f32 * 0.137))).collect();
            v.iter().fold(f32::MIN, |a, b| a.max(*b)) - v.iter().fold(f32::MAX, |a, b| a.min(*b))
        };
        assert!(spread("noise(x * 10)", 0.0) > 0.3);
        assert!(spread("noise(x * 10)", 0.2) < 1e-6);
        assert!(spread("noise(x)", 0.05) > 0.3);
    }

    #[test]
    fn a_ring_closes() {
        let p = Place::default();
        for y in [0.1, 3.7] {
            let (a, b) = (at("ring(a, v, 7)", &p.with(A, 1e-6).with(V, y)), at("ring(a, v, 7)", &p.with(A, 1.0 - 1e-6).with(V, y)));
            assert!((a - b).abs() < 1e-3);
        }
    }

    #[test]
    fn draws_hold_for_a_run_and_rand_for_an_element() {
        let f = |e: u64, text: &str| at(text, &Place { element: e, ..Default::default() });
        assert_eq!(f(1, "draw(0, 1)"), f(2, "draw(0, 1)"));
        assert_ne!(f(1, "rand(0, 1)"), f(2, "rand(0, 1)"));
        assert_ne!(f(1, "rand(0, 1) - rand(0, 1)"), 0.0);
    }
}
