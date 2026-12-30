//! Formulas: numbers of a node graph that differ from place to place. See `docs/plans/nodes.md`, section 3.
//!
//! Every value has three parts, so that colours need nothing of their own; a plain number has three equal ones.

use crate::splitmix64;
use glam::{IVec3, Vec3};
use std::collections::HashMap;
use std::f32::consts::TAU;
use std::sync::Arc;

/// What a formula can ask about the place it is worked out for. `VARS` holds their names. The last three are the parts of `way`.
pub const VARS: [&str; 23] = ["t", "a", "u", "v", "x", "y", "z", "nx", "ny", "nz", "i", "n", "k", "panel", "q", "band", "p", "side", "level", "r", "wayx", "wayy", "wayz"];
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
pub const WAY: usize = 20;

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

    /// On a line or surface that runs on in this direction.
    pub fn going(mut self, way: Vec3) -> Self {
        self.of[WAY..WAY + 3].copy_from_slice(&way.to_array());
        self
    }

    /// How much a variable changes from one sample to the next.
    fn change(&self, var: usize) -> f32 {
        match var {
            _ if self.cell <= 0.0 => 0.0,
            U | V => self.cell,
            A => self.cell / self.chart[0].max(1e-6),
            T => self.cell / self.chart[1].max(1e-6),
            _ if (X..X + 3).contains(&var) => self.cell,
            _ => 0.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Op {
    Add, Sub, Mul, Div, Pow, Neg, Less, More, And, Or,
    Min, Max, Clamp, Mix, Smooth, Abs, Sin, Cos, Wave, Floor, Fract, Round, Sqrt, Exp, Atan2, Length, Rgb, Part(u8),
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
    /// Values at places, and how they are joined.
    Keys(Box<Formula>, Arc<Vec<(f32, Formula)>>, Join),
    /// `rows(s, n, width)`: how far `s` of `n` lies along a row whose members, `k`, have these widths; the row is 1 long.
    Rows(Box<[Formula; 3]>),
    /// A value that several formulas name. Worked out once for each place.
    Shared(Arc<Formula>),
    /// How deep inside the handed outline a point lies.
    Edge(Box<[Formula; 2]>, Arc<Vec<glam::Vec2>>),
    /// What only a thing can answer: how far it is, or how hollow it is here.
    Ask(Arc<dyn Probe>),
}

/// How the values of a ramp are joined.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Join {
    /// Level at every value.
    Eased,
    /// One smooth curve through all, that never swings beyond a value.
    Curve,
    Straight,
}

pub trait Probe: std::fmt::Debug + Send + Sync {
    fn at(&self, p: &Place) -> f32;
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
            Is(_) | Var(_) | Shared(_) | Ask(_) => return Ok(self.clone()),
            Name(n) => return names.named(n),
            Op(o, a) => Op(*o, all(a)?),
            Pattern(p, site, a) => Pattern(*p, (splitmix64(mix(*site)) >> 32) as u32, all(a)?),
            Rand(site, a) => return Ok(Rand((splitmix64(mix(*site)) >> 32) as u32, two(a)?)),
            Draw(site, a) => {
                let a = two(a)?;
                let f = unit(mix(*site));
                Op(Op::Mix, vec![a[0].clone(), a[1].clone(), num(f)])
            }
            Keys(at, keys, join) => Keys(Box::new(at.bind(names)?), Arc::new(keys.iter().map(|(t, f)| Ok((*t, f.bind(names)?))).collect::<Result<_, String>>()?), *join),
            Rows(a) => Rows(Box::new([a[0].bind(names)?, a[1].bind(names)?, a[2].bind(names)?])),
            Edge(a, _) => Edge(two(a)?, names.outline().ok_or("`edge` needs an outline, and nothing hands one in")?),
        };
        // What depends on no place is worked out once.
        Ok(if out.fixed() { Is(Field::new(&out).at(&Place::default())) } else { out })
    }

    /// The names it uses, which binding looks up.
    pub fn names<'a>(&'a self, out: &mut Vec<&'a str>) {
        match self {
            Is(_) | Var(_) | Ask(_) => {}
            Name(n) => out.push(n),
            Shared(f) => f.names(out),
            Op(_, a) | Pattern(_, _, a) => a.iter().for_each(|f| f.names(out)),
            Rand(_, a) | Draw(_, a) | Edge(a, _) => a.iter().for_each(|f| f.names(out)),
            Rows(a) => a.iter().for_each(|f| f.names(out)),
            Keys(at, k, _) => {
                at.names(out);
                k.iter().for_each(|k| k.1.names(out));
            }
        }
    }

    fn fixed(&self) -> bool {
        match self {
            Is(_) => true,
            Shared(f) => f.fixed(),
            Var(_) | Name(_) | Rand(..) | Edge(..) | Ask(_) => false,
            Draw(_, a) => a.iter().all(Self::fixed),
            Op(_, a) | Pattern(_, _, a) => a.iter().all(Self::fixed),
            Keys(a, k, _) => a.fixed() && k.iter().all(|k| k.1.fixed()),
            // `k` belongs to the row itself.
            Rows(a) => a.iter().all(|f| f.without_k().fixed()),
        }
    }

    fn without_k(&self) -> Self {
        match self {
            Var(K) => num(0.0),
            Op(o, a) => Op(*o, a.iter().map(Self::without_k).collect()),
            Pattern(p, s, a) => Pattern(*p, *s, a.iter().map(Self::without_k).collect()),
            Shared(f) => f.without_k(),
            other => other.clone(),
        }
    }
}

/// A bound formula, laid out as a list of steps in which nothing is worked out twice.
#[derive(Clone, Debug)]
pub struct Field {
    steps: Vec<Step>,
    out: Vec<u32>,
}

#[derive(Clone, Debug)]
enum Step {
    Is(Vec3),
    Var(usize),
    Op(Op, [u32; 3], u8),
    /// `min` and `max` of more than three.
    Many(Op, Vec<u32>),
    Pattern(Pattern, u32, [u32; 4], u8),
    Rand(u32, [u32; 2]),
    Keys(u32, Vec<(f32, u32)>, Join),
    Rows(u32, u32, Box<Field>),
    Edge([u32; 2], Arc<Vec<glam::Vec2>>),
    Ask(Arc<dyn Probe>),
}

/// A value and how much it changes from one sample to the next, at most.
type Known = (Vec3, f32);

thread_local! {
    static ROOM: std::cell::RefCell<Vec<Vec<Known>>> = const { std::cell::RefCell::new(Vec::new()) };
}

impl Field {
    pub fn new(f: &Formula) -> Self {
        Self::several(std::slice::from_ref(f))
    }

    /// Several formulas that share what they have in common.
    pub fn several(all: &[Formula]) -> Self {
        let mut field = Self { steps: vec![], out: vec![] };
        let (mut shared, mut same) = (HashMap::new(), HashMap::new());
        field.out = all.iter().map(|f| field.lay(f, &mut shared, &mut same)).collect();
        field
    }

    fn lay(&mut self, f: &Formula, shared: &mut HashMap<*const Formula, u32>, same: &mut HashMap<String, u32>) -> u32 {
        let step = match f {
            Shared(g) => {
                if let Some(&k) = shared.get(&Arc::as_ptr(g)) {
                    return k;
                }
                let k = self.lay(g, shared, same);
                shared.insert(Arc::as_ptr(g), k);
                return k;
            }
            Is(v) => Step::Is(*v),
            Var(i) => Step::Var(*i),
            Name(_) => Step::Is(Vec3::ZERO),
            Op(o, a) => {
                let ids: Vec<u32> = a.iter().map(|f| self.lay(f, shared, same)).collect();
                if ids.len() > 3 { Step::Many(*o, ids) } else { Step::Op(*o, std::array::from_fn(|k| ids.get(k).copied().unwrap_or(0)), ids.len() as u8) }
            }
            Pattern(p, seed, a) => {
                let ids: Vec<u32> = a.iter().map(|f| self.lay(f, shared, same)).collect();
                Step::Pattern(*p, *seed, std::array::from_fn(|k| ids.get(k).copied().unwrap_or(0)), ids.len().min(4) as u8)
            }
            Rand(site, a) | Draw(site, a) => Step::Rand(*site, [self.lay(&a[0], shared, same), self.lay(&a[1], shared, same)]),
            Keys(at, keys, join) => Step::Keys(self.lay(at, shared, same), keys.iter().map(|k| (k.0, self.lay(&k.1, shared, same))).collect(), *join),
            Rows(a) => Step::Rows(self.lay(&a[0], shared, same), self.lay(&a[1], shared, same), Box::new(Field::new(&a[2]))),
            Edge(a, l) => Step::Edge([self.lay(&a[0], shared, same), self.lay(&a[1], shared, same)], l.clone()),
            Ask(p) => Step::Ask(p.clone()),
        };
        // The same variable or number again needs no second step.
        let key = match &step {
            Step::Is(v) => Some(format!("{:?}", v.to_array().map(f32::to_bits))),
            Step::Var(i) => Some(format!("v{i}")),
            _ => None,
        };
        if let Some(&k) = key.as_ref().and_then(|k| same.get(k)) {
            return k;
        }
        self.steps.push(step);
        let k = self.steps.len() as u32 - 1;
        if let Some(key) = key {
            same.insert(key, k);
        }
        k
    }

    /// The number at a place.
    pub fn num(&self, p: &Place) -> f32 {
        self.at(p).x
    }

    pub fn at(&self, p: &Place) -> Vec3 {
        self.all::<1>(p)[0]
    }

    /// The first `N` of its formulas at a place.
    pub fn all<const N: usize>(&self, p: &Place) -> [Vec3; N] {
        if let [Step::Is(v)] = self.steps[..] {
            return [v; N];
        }
        let mut room = ROOM.with_borrow_mut(|r| r.pop()).unwrap_or_default();
        room.clear();
        for s in &self.steps {
            let v = s.run(&room, p);
            room.push(v);
        }
        let out = std::array::from_fn(|k| room[self.out[k] as usize].0);
        ROOM.with_borrow_mut(|r| r.push(room));
        out
    }
}

impl Step {
    fn run(&self, done: &[Known], p: &Place) -> Known {
        let v = |k: u32| done[k as usize];
        match self {
            Step::Is(v) => (*v, 0.0),
            Step::Var(i) => (Vec3::splat(p.of[*i]), p.change(*i)),
            Step::Op(o, a, n) => op(*o, &a.map(v)[..*n as usize]),
            Step::Many(o, a) => op(*o, &a.iter().map(|k| v(*k)).collect::<Vec<_>>()),
            Step::Pattern(k, seed, a, n) => pattern(*k, *seed, &a.map(v)[..*n as usize], p),
            Step::Rand(site, a) => {
                let f = unit(splitmix64(p.element ^ 0x5EED) ^ (u64::from(*site) << 20));
                (v(a[0]).0.lerp(v(a[1]).0, f), 0.0)
            }
            Step::Keys(at, keys, join) => {
                let (t, w) = (v(*at).0.x, v(*at).1);
                let k = keys.partition_point(|k| k.0 < t);
                if k == 0 {
                    return v(keys[0].1);
                }
                if k == keys.len() {
                    return v(keys[k - 1].1);
                }
                let (a, b) = (keys[k - 1], keys[k]);
                let (long, from, to) = ((b.0 - a.0).max(1e-6), v(a.1).0, v(b.1).0);
                let far = (t - a.0) / long;
                let now = match join {
                    Join::Eased => from.lerp(to, smooth(far)),
                    Join::Straight => from.lerp(to, far),
                    Join::Curve => {
                        let slope = |j: usize| (v(keys[j + 1].1).0 - v(keys[j].1).0) / (keys[j + 1].0 - keys[j].0).max(1e-6);
                        let steep = |j: usize| {
                            let (a, b) = (slope(j.max(1) - 1), slope(j.min(keys.len() - 2)));
                            Vec3::from_array(std::array::from_fn(|k| if a[k] * b[k] <= 0.0 { 0.0 } else { 2.0 * a[k] * b[k] / (a[k] + b[k]) }))
                        };
                        let (u2, u3) = (far * far, far * far * far);
                        (2.0 * u3 - 3.0 * u2 + 1.0) * from + (u3 - 2.0 * u2 + far) * long * steep(k - 1) + (3.0 * u2 - 2.0 * u3) * to + (u3 - u2) * long * steep(k)
                    }
                };
                (now, 1.5 * w / long * (to - from).abs().max_element())
            }
            Step::Rows(s, n, width) => {
                let (s, n) = (v(*s).0.x, v(*n).0.x.round().max(1.0));
                let (mut before, mut all) = (0.0, 0.0);
                for k in 0..n as usize {
                    let w = width.num(&p.with(K, k as f32)).max(0.0);
                    before += w * (s - k as f32).clamp(0.0, 1.0);
                    all += w;
                }
                (Vec3::splat(before / all.max(1e-9)), 0.0)
            }
            Step::Edge(a, line) => (Vec3::splat(inside(line, glam::Vec2::new(v(a[0]).0.x, v(a[1]).0.x))), v(a[0]).1.max(v(a[1]).1)),
            Step::Ask(q) => (Vec3::splat(q.at(p)), p.cell),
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

fn op(o: Op, a: &[Known]) -> Known {
    let v = |k: usize| a[k].0;
    let w = |k: usize| a[k].1;
    let all = |f: f32| Vec3::splat(f);
    let yes = |b: bool| (Vec3::splat(f32::from(u8::from(b))), 0.0);
    let size = |k: usize| a[k].0.abs().max_element();
    let widest = a.iter().map(|a| a.1).fold(0.0, f32::max);
    match o {
        Op::Add => (v(0) + v(1), w(0) + w(1)),
        Op::Sub => (v(0) - v(1), w(0) + w(1)),
        Op::Mul => (v(0) * v(1), size(0) * w(1) + size(1) * w(0)),
        Op::Div => {
            let d = Vec3::select(v(1).cmpeq(Vec3::ZERO), all(1e-9), v(1));
            let least = d.abs().min_element();
            (v(0) / d, w(0) / least + size(0) * w(1) / (least * least))
        }
        Op::Pow => {
            // Only whole powers of something below zero exist.
            let (whole, e) = (v(1).x.fract() == 0.0 && v(1).x.abs() < 100.0, v(1).x);
            let b = if whole { v(0) } else { v(0).max(Vec3::ZERO) };
            let pow = |b: f32| if whole { b.powi(e as i32) } else { b.powf(e) };
            (Vec3::new(pow(b.x), pow(b.y), pow(b.z)), (e * b.abs().max_element().max(1e-6).powf(e - 1.0)).abs().min(1e6) * w(0))
        }
        Op::Neg => (-v(0), w(0)),
        Op::Less => yes(v(0).x < v(1).x),
        Op::More => yes(v(0).x > v(1).x),
        Op::And => yes(v(0).x > 0.0 && v(1).x > 0.0),
        Op::Or => yes(v(0).x > 0.0 || v(1).x > 0.0),
        Op::Min => ((1..a.len()).fold(v(0), |m, k| m.min(v(k))), widest),
        Op::Max => ((1..a.len()).fold(v(0), |m, k| m.max(v(k))), widest),
        Op::Clamp => (if a.len() == 1 { v(0).clamp(Vec3::ZERO, Vec3::ONE) } else { v(0).max(v(1)).min(v(2)) }, w(0)),
        Op::Mix => (v(0).lerp(v(1), v(2).x), w(0).max(w(1)) + (v(1) - v(0)).abs().max_element() * w(2)),
        // With one part, from 0 to 1; with three, `smooth(from, to, x)`.
        Op::Smooth => {
            if a.len() == 1 {
                return (all(smooth(v(0).x)), 1.5 * w(0));
            }
            let (lo, hi) = (v(0).x, v(1).x);
            let long = if hi == lo { 1e-9 } else { hi - lo };
            (all(smooth((v(2).x - lo) / long)), 1.5 * w(2) / long.abs())
        }
        Op::Abs => (v(0).abs(), w(0)),
        Op::Sin => (all(v(0).x.sin()), w(0)),
        Op::Cos => (all(v(0).x.cos()), w(0)),
        Op::Wave => (all((v(0).x * TAU).sin()), w(0) * TAU),
        Op::Floor => (v(0).floor(), 0.0),
        Op::Fract => (v(0) - v(0).floor(), w(0)),
        Op::Round => (v(0).round(), 0.0),
        Op::Sqrt => (all(v(0).x.max(0.0).sqrt()), 0.5 * w(0) / v(0).x.max(1e-4).sqrt()),
        Op::Exp => (all(v(0).x.exp()), w(0) * v(0).x.exp()),
        // The angle in radians whose sine and cosine stand to each other like the two numbers.
        Op::Atan2 => (all(v(0).x.atan2(v(1).x)), widest / v(0).x.hypot(v(1).x).max(1e-4)),
        // Of one place or direction, or of the numbers given.
        Op::Length if a.len() == 1 => (all(v(0).length()), widest),
        Op::Length => (all(a.iter().map(|k| k.0.x * k.0.x).sum::<f32>().sqrt()), widest),
        Op::Rgb => (Vec3::new(v(0).x, v(1).x, v(2).x), widest),
        Op::Part(k) => (all(v(0)[k as usize]), w(0)),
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

fn pattern(kind: Pattern, seed: u32, a: &[Known], p: &Place) -> Known {
    let c = |k: usize| a.get(k).map_or(0.0, |v| v.0.x);
    let part = |k: usize| a.get(k).map_or(0.0, |v| v.1);
    // How far the pattern's own coordinates move from one sample to the next.
    let wide = |used: usize| (0..used).map(part).fold(0.0, f32::max);
    // In a picture that repeats, a pattern does so after as many whole cells as fit; its scale gives way a little.
    let (mut at, mut turns) = (Vec3::new(c(0), c(1), c(2)), IVec3::ZERO);
    if p.wrap > 0.0 && p.cell > 0.0 {
        for k in 0..3 {
            let far = part(k) / p.cell * p.wrap;
            if far > 0.01 {
                turns[k] = far.round().max(1.0) as i32;
                at[k] *= turns[k] as f32 / far;
            }
        }
    }
    // Lumps of one size fade out between four and two samples each.
    let seen = |wide: f32, fine: f32| 1.0 - smooth((wide * fine - 0.25) / 0.25);
    let known = |v: f32, w: f32| (Vec3::splat(v), w.min(1.0));
    match kind {
        Pattern::Noise | Pattern::Ring => {
            let (mut c, turn) = (at, if kind == Pattern::Ring { c(2).round().max(1.0) } else { 0.0 });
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
            known((0.5 + 0.42 * sum).clamp(0.0, 1.0), w)
        }
        Pattern::Ridged => {
            let (c, w) = (at, wide(3));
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
            known(sum / all, w)
        }
        Pattern::Cells => {
            let c = at;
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
            (Vec3::new(best.0, next, best.1), wide(3))
        }
        Pattern::Hull => {
            let (c, n) = (at, if a.len() > 3 { c(3) } else { 12.0 }.max(4.0) as usize);
            let mut d = f32::INFINITY;
            for k in 0..n {
                // Even over the ball, each a little off, and at its own distance.
                let h = |s: u32| hash(k as i32, 0, 0, seed ^ s);
                let y = 1.0 - 2.0 * (k as f32 + 0.5 + 0.6 * (h(1) - 0.5)) / n as f32;
                let round = k as f32 * 2.399_963 + h(2) * 0.9;
                let r = (1.0 - y * y).max(0.0).sqrt();
                d = d.min(0.5 * (0.72 + 0.28 * h(3)) - c.dot(Vec3::new(r * round.cos(), y, r * round.sin())));
            }
            (Vec3::splat(d), wide(3))
        }
        Pattern::Hash => {
            (Vec3::splat(hash(at.x.round() as i32, at.y.round() as i32, at.z.round() as i32, seed)), 0.0)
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
        } else if word == "way" && !named {
            Op(Op::Rgb, (WAY..WAY + 3).map(Var).collect())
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
            "atan2" => (Op::Atan2, 2, 2),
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
        Field::new(&Formula::parse(text).unwrap().bind(&None).unwrap()).num(p)
    }

    #[test]
    fn sums_come_out_right() {
        let p = Place::default().with(T, 0.5);
        for (text, want) in [("1 + 2 * 3", 7.0), ("-2 ^ 2", -4.0), ("(1 - 3) ^ 2", 4.0), ("(1 - 3) ^ 3", -8.0), ("(1 - 3) ^ 0.5", 0.0), ("(1 - t) * wide", 1.0), ("t > 0.2 and t < 0.4", 0.0), ("rgb(1, 2, 3).y", 2.0), ("8 / 2 / 2", 2.0), ("smooth(0, 1, t)", 0.5), ("rows(1, 2, 1 + 2 * k)", 0.25), ("length(3, 4)", 5.0), ("length(rgb(2, 3, 6))", 7.0)] {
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
