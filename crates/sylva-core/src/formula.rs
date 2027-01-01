//! Formulas: numbers of a node graph that differ from place to place. See `docs/plans/nodes.md`, section 3.
//!
//! Every value has three parts, so that colours need nothing of their own; a plain number has three equal ones.

use crate::splitmix64;
use glam::{IVec3, Vec3};
use crate::quick::HashMap;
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

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum Op {
    Add, Sub, Mul, Div, Pow, Neg, Less, More, And, Or,
    Min, Max, Clamp, Mix, Smooth, Abs, Sin, Cos, Wave, Floor, Fract, Round, Sqrt, Exp, Atan2, Length, Rgb, Part(u8),
}

/// What makes two steps the same.
#[derive(Eq, Hash, PartialEq)]
enum Alike {
    Is([u32; 3]),
    Var(usize),
    Op(Op, [u32; 3], u8),
    Pattern(Pattern, u32, [u32; 4], u8),
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum Pattern {
    /// Lumps of several sizes, 0 to 1.
    Noise,
    /// Sharp crests between round hollows, 0 to 1.
    Ridged,
    /// `noise` that meets itself after a turn: `ring(a, along, lumps a turn)`.
    Ring,
    /// Cells: distance to the middle of the nearest, to the border, and a number that only this cell has. With `x` and `y` alone they are flat. For flat ones a fourth value says how many
    /// times higher than wide they really are; the border is then as far off as it is on the thing, in widths.
    Cells,
    /// Inside a stone with `n` flat faces, 1 across: 0 on its skin, more within.
    Hull,
    /// One number for each whole number.
    Hash,
    /// Ragged flakes that lap over one another, one to a unit of `x` and `y`: how high the topmost stands, how near its rim is, 0 to 1,
    /// and a number that only this flake has.
    Flakes,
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
    /// A picture, read at `x` and `y`.
    Seen(Arc<dyn Picture>, Box<Formula>),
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

/// A picture that repeats, 1 wide and 1 high, its foot at 0. Each place comes with the distance to the next one; what is finer is left out.
pub trait Picture: std::fmt::Debug + Send + Sync {
    /// At many places: `x` and `y` of each, and its `wide`.
    fn row(&self, at: &[(Vec3, f32)], out: &mut [(Vec3, f32)]);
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
            Op(o, a) => {
                let a = all(a)?;
                // What is known of the parts has been worked out already.
                let known: Vec<Known> = a.iter().map_while(|f| if let Is(v) = f { Some((*v, 0.0)) } else { None }).collect();
                return Ok(if known.len() == a.len() { Is(op(*o, &known).0) } else { Op(*o, a) });
            }
            Pattern(p, site, a) => Pattern(*p, (splitmix64(mix(*site)) >> 32) as u32, all(a)?),
            Rand(site, a) => return Ok(Rand((splitmix64(mix(*site)) >> 32) as u32, two(a)?)),
            Draw(site, a) => {
                let a = two(a)?;
                let f = unit(mix(*site));
                Op(Op::Mix, vec![a[0].clone(), a[1].clone(), num(f)])
            }
            Keys(at, keys, join) => Keys(Box::new(at.bind(names)?), Arc::new(keys.iter().map(|(t, f)| Ok((*t, f.bind(names)?))).collect::<Result<_, String>>()?), *join),
            Rows(a) => Rows(Box::new([a[0].bind(names)?, a[1].bind(names)?, a[2].bind(names)?])),
            Seen(p, at) => Seen(p.clone(), Box::new(at.bind(names)?)),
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
            Seen(_, f) => f.names(out),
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
            Seen(_, f) => f.fixed(),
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
            Seen(p, f) => Seen(p.clone(), Box::new(f.without_k())),
            other => other.clone(),
        }
    }
}

/// A bound formula, laid out as a list of steps in which nothing is worked out twice.
#[derive(Clone, Debug, Default)]
pub struct Field {
    steps: Vec<Step>,
    /// How far each step moves on along `u` and `v`, by the metre, apart from what comes back after each tile. Not a number where that
    /// cannot be told from the formula.
    runs: Vec<glam::Vec2>,
    /// Which steps give a plain number, the same in all three parts.
    plain: Vec<bool>,
    /// Whose width a pattern asks for, directly or not.
    wide: Vec<bool>,
    out: Vec<u32>,
    /// What it gives everywhere, if that is one known value. Then it has no steps.
    only: Option<Vec3>,
}

#[derive(Clone, Debug)]
enum Step {
    Is(Vec3),
    Var(usize),
    Op(Op, [u32; 3], u8),
    /// `min` and `max` of more than three.
    Many(Op, Vec<u32>),
    /// Last, how far each coordinate runs by the metre.
    Pattern(Pattern, u32, [u32; 4], u8, [f32; 4]),
    Rand(u32, [u32; 2]),
    Keys(u32, Vec<(f32, u32)>, Join),
    Rows(u32, u32, Box<Field>),
    Edge([u32; 2], Arc<Vec<glam::Vec2>>),
    Ask(Arc<dyn Probe>),
    Seen(Arc<dyn Picture>, u32),
}

/// A value and how much it changes from one sample to the next, at most.
type Known = (Vec3, f32);

/// What a step gives at the places of a row: the three parts, or the first alone if it is a plain number, and the width if anything asks for it.
#[derive(Clone, Copy)]
struct Lanes([Row; 4]);

impl Lanes {
    #[inline(always)]
    fn known(&self, plain: bool, i: usize) -> Known {
        let l = &self.0;
        (if plain { Vec3::splat(l[0][i]) } else { Vec3::new(l[0][i], l[1][i], l[2][i]) }, l[3][i])
    }

    #[inline(always)]
    fn put(&mut self, i: usize, (v, w): Known) {
        (self.0[0][i], self.0[1][i], self.0[2][i], self.0[3][i]) = (v.x, v.y, v.z, w);
    }
}

thread_local! {
    static ROOM: std::cell::RefCell<Vec<Vec<Known>>> = const { std::cell::RefCell::new(Vec::new()) };
    static MAPS: std::cell::RefCell<Vec<(HashMap<*const Formula, u32>, HashMap<Alike, u32>)>> = const { std::cell::RefCell::new(Vec::new()) };
    static ROWS: std::cell::RefCell<Vec<Vec<Lanes>>> = const { std::cell::RefCell::new(Vec::new()) };
}

impl Field {
    pub fn new(f: &Formula) -> Self {
        Self::several(std::slice::from_ref(f))
    }

    /// Several formulas that share what they have in common.
    pub fn several(all: &[Formula]) -> Self {
        if let [Is(v)] = all {
            return Self { only: Some(*v), ..Default::default() };
        }
        let mut field = Self::default();
        let (mut shared, mut same) = MAPS.with_borrow_mut(|m| m.pop()).unwrap_or_default();
        field.out = all.iter().map(|f| field.lay(f, &mut shared, &mut same)).collect();
        shared.clear();
        same.clear();
        MAPS.with_borrow_mut(|m| m.push((shared, same)));
        if let [Step::Is(v)] = field.steps[..] {
            return Self { only: Some(v), ..Default::default() };
        }
        field.wide = vec![false; field.steps.len()];
        for k in (0..field.steps.len()).rev() {
            let asks = matches!(field.steps[k], Step::Pattern(..) | Step::Seen(..));
            if asks || field.wide[k] {
                field.steps[k].from().into_iter().for_each(|j| field.wide[j as usize] = true);
            }
        }
        field
    }

    fn lay(&mut self, f: &Formula, shared: &mut HashMap<*const Formula, u32>, same: &mut HashMap<Alike, u32>) -> u32 {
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
                let far = std::array::from_fn(|k| ids.get(k).map_or(0.0, |k| self.runs[*k as usize].abs().max_element()));
                Step::Pattern(*p, *seed, std::array::from_fn(|k| ids.get(k).copied().unwrap_or(0)), ids.len().min(4) as u8, far)
            }
            Rand(site, a) | Draw(site, a) => Step::Rand(*site, [self.lay(&a[0], shared, same), self.lay(&a[1], shared, same)]),
            Keys(at, keys, join) => Step::Keys(self.lay(at, shared, same), keys.iter().map(|k| (k.0, self.lay(&k.1, shared, same))).collect(), *join),
            Rows(a) => Step::Rows(self.lay(&a[0], shared, same), self.lay(&a[1], shared, same), Box::new(Field::new(&a[2]))),
            Edge(a, l) => Step::Edge([self.lay(&a[0], shared, same), self.lay(&a[1], shared, same)], l.clone()),
            Ask(p) => Step::Ask(p.clone()),
            Seen(p, at) => Step::Seen(p.clone(), self.lay(at, shared, same)),
        };
        // What does not depend on the place is worked out now.
        let step = match step {
            Step::Op(o, ids, n) if ids[..n as usize].iter().all(|k| matches!(self.steps[*k as usize], Step::Is(_))) => {
                let known = ids.map(|k| (if let Some(Step::Is(v)) = self.steps.get(k as usize) { *v } else { Vec3::ZERO }, 0.0));
                Step::Is(op(o, &known[..n as usize]).0)
            }
            step => step,
        };
        // The same again needs no second step.
        let key = match &step {
            Step::Is(v) => Some(Alike::Is(v.to_array().map(f32::to_bits))),
            Step::Var(i) => Some(Alike::Var(*i)),
            Step::Op(o, ids, n) => Some(Alike::Op(*o, *ids, *n)),
            Step::Pattern(p, seed, ids, n, _) => Some(Alike::Pattern(*p, *seed, *ids, *n)),
            _ => None,
        };
        if let Some(&k) = key.as_ref().and_then(|k| same.get(k)) {
            return k;
        }
        self.runs.push(self.run_of(&step));
        self.plain.push(self.is_plain(&step));
        self.steps.push(step);
        let k = self.steps.len() as u32 - 1;
        if let Some(key) = key {
            same.insert(key, k);
        }
        k
    }

    fn is_plain(&self, step: &Step) -> bool {
        match step {
            Step::Is(v) => v.x == v.y && v.y == v.z,
            Step::Op(Op::Rgb, ..) | Step::Seen(..) | Step::Pattern(Pattern::Cells | Pattern::Flakes, ..) => false,
            Step::Op(Op::Less | Op::More | Op::And | Op::Or | Op::Smooth | Op::Sin | Op::Cos | Op::Wave | Op::Sqrt | Op::Exp | Op::Atan2 | Op::Length | Op::Part(_), ..) => true,
            Step::Var(_) | Step::Pattern(..) | Step::Rows(..) | Step::Edge(..) | Step::Ask(_) => true,
            Step::Op(Op::Mix | Op::Pow, ids, _) if !self.plain[ids[0] as usize] => false,
            Step::Op(Op::Pow, ..) => true,
            Step::Op(Op::Mix, ids, _) => self.plain[ids[1] as usize],
            Step::Keys(_, keys, _) => keys.iter().all(|k| self.plain[k.1 as usize]),
            Step::Op(..) | Step::Many(..) | Step::Rand(..) => step.from().into_iter().all(|k| self.plain[k as usize]),
        }
    }

    /// How far a step moves on along `u` and `v` by the metre.
    fn run_of(&self, step: &Step) -> glam::Vec2 {
        use glam::Vec2;
        let of = |k: u32| self.runs[k as usize];
        let is = |k: u32| if let Step::Is(v) = self.steps[k as usize] { Some(v.x) } else { None };
        match step {
            Step::Var(U) => Vec2::X,
            Step::Var(V) => Vec2::Y,
            // Patterns come back after each tile, and so do waves that fit.
            Step::Is(_) | Step::Var(_) | Step::Pattern(..) | Step::Seen(..) | Step::Op(Op::Wave | Op::Sin | Op::Cos | Op::Fract, ..) => Vec2::ZERO,
            Step::Op(Op::Add, [a, b, _], _) => of(*a) + of(*b),
            Step::Op(Op::Sub, [a, b, _], _) => of(*a) - of(*b),
            Step::Op(Op::Neg, [a, ..], _) => -of(*a),
            Step::Op(Op::Mul, [a, b, _], _) if is(*a).is_some() => of(*b) * is(*a).unwrap(),
            Step::Op(Op::Mul, [a, b, _], _) if is(*b).is_some() => of(*a) * is(*b).unwrap(),
            Step::Op(Op::Div, [a, b, _], _) if is(*b).is_some_and(|b| b != 0.0) => of(*a) / is(*b).unwrap(),
            Step::Op(_, ids, n) if ids[..*n as usize].iter().all(|k| of(*k) == Vec2::ZERO) => Vec2::ZERO,
            Step::Many(_, ids) if ids.iter().all(|k| of(*k) == Vec2::ZERO) => Vec2::ZERO,
            _ => Vec2::NAN,
        }
    }

    /// Whether it depends on this variable.
    pub fn asks(&self, var: usize) -> bool {
        self.steps.iter().any(|s| match s {
            Step::Var(v) => *v == var,
            Step::Rows(_, _, f) => f.asks(var),
            _ => false,
        })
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
        if let Some(v) = self.only {
            return [v; N];
        }
        let mut room = ROOM.with_borrow_mut(|r| r.pop()).unwrap_or_default();
        room.clear();
        for s in &self.steps {
            let v = s.run(&|k| room[k as usize], p);
            room.push(v);
        }
        let out = std::array::from_fn(|k| room[self.out[k] as usize].0);
        ROOM.with_borrow_mut(|r| r.push(room));
        out
    }
}

/// As many places at a time as [`Field::row`] works out.
pub const ROW: usize = 64;

impl Field {
    /// The first of its formulas at each of any number of places.
    pub fn many(&self, places: &[Place]) -> Vec<Vec3> {
        self.many_of::<1>(places).into_iter().map(|[v]| v).collect()
    }

    /// The first `N` of its formulas at each of any number of places.
    pub fn many_of<const N: usize>(&self, places: &[Place]) -> Vec<[Vec3; N]> {
        use rayon::prelude::*;
        match self.only {
            Some(v) => vec![[v; N]; places.len()],
            _ if places.len() < 4 => places.iter().map(|p| self.all(p)).collect(),
            _ if places.len() < 8 * ROW => places.chunks(ROW).flat_map(|p| self.row(p)).collect(),
            _ => places.par_chunks(ROW).flat_map_iter(|p| self.row(p)).collect(),
        }
    }

    /// The first `N` of its formulas at each of up to [`ROW`] places. Much faster than one place after the other.
    pub fn row<const N: usize>(&self, places: &[Place]) -> Vec<[Vec3; N]> {
        let n = places.len();
        assert!(n <= ROW);
        if n == 0 {
            return Vec::new();
        }
        if let Some(v) = self.only {
            return vec![[v; N]; n];
        }
        let mut room = ROWS.with_borrow_mut(|r| r.pop()).unwrap_or_default();
        if room.len() < self.steps.len() {
            room.resize(self.steps.len(), Lanes([[0.0; ROW]; 4]));
        }
        let mut level = vec![false; self.steps.len()];
        for (k, s) in self.steps.iter().enumerate() {
            let (done, now) = room.split_at_mut(k);
            level[k] = s.level(&level, places);
            if level[k] {
                let (v, w) = s.run(&|j| done[j as usize].known(self.plain[j as usize], 0), &places[0]);
                let parts = if self.plain[k] { 1 } else { 3 };
                now[0].0[..parts].iter_mut().zip(v.to_array()).for_each(|(o, v)| o.fill(v));
                now[0].0[3].fill(w);
            } else {
                s.run_row(self, k, done, places, &mut now[0]);
            }
        }
        let out = (0..n).map(|i| std::array::from_fn(|k| room[self.out[k] as usize].known(self.plain[self.out[k] as usize], i).0)).collect();
        ROWS.with_borrow_mut(|r| r.push(room));
        out
    }
}

impl Step {
    /// The steps it works with.
    fn from(&self) -> Vec<u32> {
        match self {
            Step::Is(_) | Step::Var(_) | Step::Ask(_) => vec![],
            Step::Op(_, ids, n) => ids[..*n as usize].to_vec(),
            Step::Many(_, ids) => ids.clone(),
            Step::Pattern(_, _, ids, n, _) => ids[..*n as usize].to_vec(),
            Step::Rand(_, ids) | Step::Edge(ids, _) => ids.to_vec(),
            Step::Keys(at, keys, _) => std::iter::once(*at).chain(keys.iter().map(|k| k.1)).collect(),
            Step::Rows(s, n, _) => vec![*s, *n],
            Step::Seen(_, at) => vec![*at],
        }
    }

    /// Whether it gives the same at all these places, going by which of the steps before it do.
    fn level(&self, level: &[bool], places: &[Place]) -> bool {
        let first = &places[0];
        let grid = || places.iter().all(|p| p.cell == first.cell && p.wrap == first.wrap && p.chart == first.chart);
        match self {
            Step::Is(_) => true,
            Step::Var(i) => places.iter().all(|p| p.of[*i] == first.of[*i]) && grid(),
            Step::Op(_, ids, n) => ids[..*n as usize].iter().all(|k| level[*k as usize]),
            Step::Many(_, ids) => ids.iter().all(|k| level[*k as usize]),
            Step::Pattern(_, _, ids, n, _) => ids[..*n as usize].iter().all(|k| level[*k as usize]) && grid(),
            Step::Keys(at, keys, _) => level[*at as usize] && keys.iter().all(|k| level[k.1 as usize]),
            Step::Seen(_, at) => level[*at as usize],
            Step::Rand(..) | Step::Rows(..) | Step::Edge(..) | Step::Ask(_) => false,
        }
    }

    /// At every place of a row. It is step `k` of `field`.
    fn run_row(&self, field: &Field, k: usize, done: &[Lanes], places: &[Place], out: &mut Lanes) {
        let n = places.len();
        let known = |k: u32, i: usize| done[k as usize].known(field.plain[k as usize], i);
        match self {
            Step::Op(o, ids, count) => {
                let of = ids.map(|k| (&done[k as usize].0, field.plain[k as usize]));
                op_row(*o, &of[..*count as usize], field.plain[k], field.wide[k], n, &mut out.0);
            }
            Step::Pattern(kind, seed, ids, count, far) => {
                let of = |k: usize| (k < *count as usize).then(|| &done[ids[k] as usize].0);
                if *count == 2 && matches!(kind, Pattern::Noise | Pattern::Ridged) && flat_row(*kind, *seed, of(0).unwrap(), of(1).unwrap(), far, places, out) {
                    return;
                }
                if matches!(kind, Pattern::Noise | Pattern::Ridged | Pattern::Ring) && solid_row(*kind, *seed, std::array::from_fn(of), places, out) {
                    return;
                }
                let mut held = Held::none();
                for (i, p) in places.iter().enumerate() {
                    out.put(i, pattern(*kind, *seed, &ids.map(|k| known(k, i))[..*count as usize], far, p, &mut held));
                }
            }
            Step::Seen(q, at) => {
                let (from, mut to): ([Known; ROW], _) = (std::array::from_fn(|i| known(*at, i)), [(Vec3::ZERO, 0.0); ROW]);
                q.row(&from[..n], &mut to[..n]);
                to[..n].iter().enumerate().for_each(|(i, v)| out.put(i, *v));
            }
            Step::Rows(s, count, width) => {
                // Neighbours mostly stand before the same row.
                let asked: Vec<usize> = (0..VARS.len()).filter(|v| *v != K && width.asks(*v)).collect();
                let (mut wide, mut last): (Vec<f32>, usize) = (vec![], 0);
                for (i, p) in places.iter().enumerate() {
                    let (s, count) = (known(*s, i).0.x, known(*count, i).0.x.round().max(1.0) as usize);
                    let q = &places[last];
                    if wide.len() != count || p.element != q.element || p.cell != q.cell || p.wrap != q.wrap || p.chart != q.chart || asked.iter().any(|v| p.of[*v] != q.of[*v]) {
                        let row: Vec<Place> = (0..count).map(|k| p.with(K, k as f32)).collect();
                        wide = row.chunks(ROW).flat_map(|r| width.row::<1>(r)).map(|[v]| v.x.max(0.0)).collect();
                        last = i;
                    }
                    let (before, all) = wide.iter().enumerate().fold((0.0, 0.0), |(b, a), (k, w)| (b + w * (s - k as f32).clamp(0.0, 1.0), a + w));
                    out.put(i, (Vec3::splat(before / f32::max(all, 1e-9)), 0.0));
                }
            }
            Step::Var(v) => places.iter().enumerate().for_each(|(i, p)| (out.0[0][i], out.0[3][i]) = (p.of[*v], p.change(*v))),
            _ => places.iter().enumerate().for_each(|(i, p)| out.put(i, self.run(&|k| known(k, i), p))),
        }
    }

    #[inline(always)]
    fn run(&self, v: &impl Fn(u32) -> Known, p: &Place) -> Known {
        match self {
            Step::Is(v) => (*v, 0.0),
            Step::Var(i) => (Vec3::splat(p.of[*i]), p.change(*i)),
            Step::Op(o, a, n) => op(*o, &a.map(v)[..*n as usize]),
            Step::Many(o, a) => op(*o, &a.iter().map(|k| v(*k)).collect::<Vec<_>>()),
            Step::Pattern(k, seed, a, n, far) => pattern(*k, *seed, &a.map(v)[..*n as usize], far, p, &mut Held::none()),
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
            Step::Seen(q, at) => {
                let mut out = [(Vec3::ZERO, 0.0)];
                q.row(&[v(*at)], &mut out);
                out[0]
            }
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

#[inline(always)]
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
            let out = if b.x == b.y && b.y == b.z { all(pow(b.x)) } else { Vec3::new(pow(b.x), pow(b.y), pow(b.z)) };
            let size = b.abs().max_element();
            let steep = if w(0) == 0.0 { 0.0 } else if size > 1e-6 { (e * out.abs().max_element() / size).abs() } else { (e * 1e-6f32.powf(e - 1.0)).abs() };
            (out, steep.min(1e6) * w(0))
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

/// [`op`] at `n` places, part by part, which the machine does several at a time. Of each value given: its lanes, and whether it is a plain number.
/// `plain` says that of the result, and `wide` whether its width matters.
fn op_row(o: Op, a: &[(&[Row; 4], bool)], plain: bool, wide: bool, n: usize, out: &mut [Row; 4]) {
    // Whole groups of eight, which is what the machine works on at once.
    let m = n.next_multiple_of(8).min(ROW);
    let known = |i: usize| -> [Known; 3] {
        std::array::from_fn(|k| a.get(k).map_or((Vec3::ZERO, 0.0), |(l, plain)| (if *plain { Vec3::splat(l[0][i]) } else { Vec3::new(l[0][i], l[1][i], l[2][i]) }, l[3][i])))
    };
    let lane = |k: usize, part: usize| &a[k].0[if a[k].1 { 0 } else { part }];
    let parts = if plain { 1 } else { 3 };
    macro_rules! each {
        (|$($x:ident),+| $to:expr) => {
            for part in 0..parts {
                each!(@ part, [0, 1, 2], [$($x)+], $to)
            }
        };
        (@ $part:ident, [0, 1, 2], [$x:ident], $to:expr) => {{ let (x, o) = (lane(0, $part), &mut out[$part]); for i in 0..m { let $x = x[i]; o[i] = $to; } }};
        (@ $part:ident, [0, 1, 2], [$x:ident $y:ident], $to:expr) => {{ let (x, y, o) = (lane(0, $part), lane(1, $part), &mut out[$part]); for i in 0..m { let ($x, $y) = (x[i], y[i]); o[i] = $to; } }};
        (@ $part:ident, [0, 1, 2], [$x:ident $y:ident $z:ident], $to:expr) => {{ let (x, y, z, o) = (lane(0, $part), lane(1, $part), lane(2, $part), &mut out[$part]); for i in 0..m { let ($x, $y, $z) = (x[i], y[i], z[i]); o[i] = $to; } }};
    }
    let bit = |b: bool| f32::from(u8::from(b));
    match o {
        Op::Add => each!(|x, y| x + y),
        Op::Sub => each!(|x, y| x - y),
        Op::Mul => each!(|x, y| x * y),
        Op::Div => each!(|x, y| x / if y == 0.0 { 1e-9 } else { y }),
        Op::Neg => each!(|x| -x),
        Op::Abs => each!(|x| x.abs()),
        Op::Floor => each!(|x| x.floor()),
        Op::Fract => each!(|x| x - x.floor()),
        Op::Less => each!(|x, y| bit(x < y)),
        Op::More => each!(|x, y| bit(x > y)),
        Op::And => each!(|x, y| bit(x > 0.0 && y > 0.0)),
        Op::Or => each!(|x, y| bit(x > 0.0 || y > 0.0)),
        Op::Min if a.len() == 2 => each!(|x, y| x.min(y)),
        Op::Max if a.len() == 2 => each!(|x, y| x.max(y)),
        Op::Clamp if a.len() == 1 => each!(|x| x.clamp(0.0, 1.0)),
        Op::Clamp => each!(|x, lo, hi| x.max(lo).min(hi)),
        Op::Mix => {
            let by = lane(2, 0);
            for part in 0..parts {
                let (x, y, o) = (lane(0, part), lane(1, part), &mut out[part]);
                for i in 0..m {
                    o[i] = x[i] * (1.0 - by[i]) + y[i] * by[i];
                }
            }
        }
        Op::Smooth if a.len() == 1 => each!(|x| smooth(x)),
        Op::Smooth => each!(|lo, hi, x| smooth((x - lo) / if hi == lo { 1e-9 } else { hi - lo })),
        Op::Part(k) => out[0][..m].copy_from_slice(&lane(0, k as usize)[..m]),
        Op::Rgb => (0..3).for_each(|k| out[k][..m].copy_from_slice(&lane(k, 0)[..m])),
        _ => {
            for i in 0..n {
                let (v, w) = op(o, &known(i)[..a.len()]);
                (out[0][i], out[1][i], out[2][i], out[3][i]) = (v.x, v.y, v.z, w);
            }
            return;
        }
    }
    if !wide {
        return;
    }
    let (w, plain) = (&mut out[3], a.iter().all(|a| a.1));
    match o {
        Op::Add | Op::Sub => (0..m).for_each(|i| w[i] = a[0].0[3][i] + a[1].0[3][i]),
        Op::Mul if plain => (0..m).for_each(|i| w[i] = a[0].0[0][i].abs() * a[1].0[3][i] + a[1].0[0][i].abs() * a[0].0[3][i]),
        Op::Neg | Op::Abs | Op::Fract | Op::Clamp => w[..m].copy_from_slice(&a[0].0[3][..m]),
        _ => (0..n).for_each(|i| w[i] = op(o, &known(i)[..a.len()]).1),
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

/// What a pattern looked up for the last place. In a row of a picture the next one mostly lies in the same square.
struct Held {
    /// For each size of lumps: the square, after how many the pattern repeats, and the slopes at its corners.
    lumps: [(Vec3, IVec3, [glam::Vec2; 4]); 5],
    /// The square, the repeat, and what random numbers the nine squares in and round it have.
    cells: (Vec3, IVec3, [[f32; 6]; 9]),
}

impl Held {
    #[inline(always)]
    fn none() -> Self {
        Self { lumps: [(Vec3::NAN, IVec3::ZERO, [glam::Vec2::ZERO; 4]); 5], cells: (Vec3::NAN, IVec3::ZERO, [[0.0; 6]; 9]) }
    }

    fn nine(&mut self, square: Vec3, turn: IVec3, numbers: impl Fn(i32, i32) -> [f32; 6]) -> &[[f32; 6]; 9] {
        if self.cells.0 != square || self.cells.1 != turn {
            let of = |k: i32| wrapped(square.as_ivec3() + IVec3::new(k % 3 - 1, k / 3 - 1, 0), turn);
            self.cells = (square, turn, std::array::from_fn(|k| numbers(of(k as i32).x, of(k as i32).y)));
        }
        &self.cells.2
    }
}

/// The same on a plane, for pictures: `x` and `y` only.
#[inline(always)]
fn flat_lumps(p: Vec3, turn: IVec3, seed: u32, held: &mut (Vec3, IVec3, [glam::Vec2; 4])) -> f32 {
    let f = Vec3::new(p.x, p.y, 0.0).floor();
    if held.0 != f || held.1 != turn {
        *held = (f, turn, slopes(f, turn, seed));
    }
    let (x, y, w) = (p.x - f.x, p.y - f.y, &held.2);
    let ease = |d: f32| d * d * d * (d * (d * 6.0 - 15.0) + 10.0);
    let mix = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let corner = |k: usize, x: f32, y: f32| w[k].x * x + w[k].y * y;
    let s = ease(x);
    mix(mix(corner(0, x, y), corner(1, x - 1.0, y), s), mix(corner(2, x, y - 1.0), corner(3, x - 1.0, y - 1.0), s), ease(y))
}

fn slopes(square: Vec3, turn: IVec3, seed: u32) -> [glam::Vec2; 4] {
    static WAYS: std::sync::LazyLock<[glam::Vec2; 16]> = std::sync::LazyLock::new(|| std::array::from_fn(|k| glam::Vec2::from_angle(k as f32 * TAU / 16.0) * 1.45));
    std::array::from_fn(|k| {
        let c = wrapped(square.as_ivec3() + IVec3::new(k as i32 % 2, k as i32 / 2, 0), turn);
        WAYS[(hash(c.x, c.y, 0, seed) * 15.999) as usize]
    })
}

/// In a picture that repeats, a pattern does so after as many whole cells as fit; its scale gives way a little. This is how many, and by
/// how much, for a coordinate that runs `run` cells by the metre, or if that is not known changes by `wide` from one sample to the next.
fn fitted(run: f32, wide: f32, p: &Place) -> (i32, f32) {
    let far = if p.wrap <= 0.0 || p.cell <= 0.0 { 0.0 } else if run.is_nan() { wide / p.cell * p.wrap } else { run * p.wrap };
    if far > 0.01 { (far.round().max(1.0) as i32, far.round().max(1.0) / far) } else { (0, 1.0) }
}

/// Lumps of one size fade out between four and two samples each.
fn seen(wide: f32, fine: f32) -> f32 {
    1.0 - smooth((wide * fine - 0.25) / 0.25)
}

/// The same as [`pattern`] for flat noise in a row of a picture, many places at a time. Not where the scale changes along the row.
fn flat_row(kind: Pattern, seed: u32, x: &[Row; 4], y: &[Row; 4], far: &[f32; 4], places: &[Place], out: &mut Lanes) -> bool {
    let (n, p, across, up) = (places.len(), &places[0], x[3][0], y[3][0]);
    if p.wrap <= 0.0 || x[3][..n].iter().any(|w| *w != across) || y[3][..n].iter().any(|w| *w != up) {
        return false;
    }
    let ((tx, sx), (ty, sy)) = (fitted(far[0], across, p), fitted(far[1], up, p));
    let (turns, w) = (IVec3::new(tx, ty, 0), across.max(up));
    let ridged = kind == Pattern::Ridged;
    let (mut sum, mut weight, mut all, mut fine) = ([0.0f32; ROW], [1.0f32; ROW], 0.0, 1.0);
    for o in 0..5u32 {
        let s = seen(w, fine);
        if s <= 0.0 && !ridged {
            break;
        }
        let (mut px, mut py, mut fx, mut fy, mut lump) = ([0.0f32; ROW], [0.0f32; ROW], [0.0f32; ROW], [0.0f32; ROW], [0.0f32; ROW]);
        if s > 0.0 {
            for i in 0..n {
                px[i] = x[0][i] * sx * fine + o as f32 * 0.37;
                py[i] = y[0][i] * sy * fine + o as f32 * 0.37;
            }
            for i in 0..ROW {
                (fx[i], fy[i]) = (px[i].floor(), py[i].floor());
            }
            let mut ways = [[0.0f32; ROW]; 8];
            let mut known = [glam::Vec2::ZERO; 4];
            for i in 0..n {
                if i == 0 || fx[i] != fx[i - 1] || fy[i] != fy[i - 1] {
                    known = slopes(Vec3::new(fx[i], fy[i], 0.0), turns * fine as i32, seed.wrapping_add(o * if ridged { 131 } else { 97 }));
                }
                for k in 0..4 {
                    (ways[2 * k][i], ways[2 * k + 1][i]) = (known[k].x, known[k].y);
                }
            }
            let ease = |d: f32| d * d * d * (d * (d * 6.0 - 15.0) + 10.0);
            for i in 0..ROW {
                let (x, y) = (px[i] - fx[i], py[i] - fy[i]);
                let corner = |k: usize, x: f32, y: f32| ways[2 * k][i] * x + ways[2 * k + 1][i] * y;
                let (a, b, c, d) = (corner(0, x, y), corner(1, x - 1.0, y), corner(2, x, y - 1.0), corner(3, x - 1.0, y - 1.0));
                let (low, high) = (a + (b - a) * ease(x), c + (d - c) * ease(x));
                lump[i] = low + (high - low) * ease(y);
            }
        }
        for i in 0..ROW {
            if ridged {
                let r = 1.0 - (1.6 * lump[i]).abs().min(1.0);
                sum[i] += (s * r * r + (1.0 - s) * 0.45) * weight[i] / fine;
                weight[i] = if s > 0.0 { (r * 1.6).clamp(0.2, 1.0) } else { weight[i] };
            } else {
                sum[i] += s * lump[i] / fine;
            }
        }
        all += 1.0 / fine;
        fine *= 2.0;
    }
    out.0[0] = sum.map(|sum| if ridged { sum / all } else { (0.5 + 0.42 * sum).clamp(0.0, 1.0) });
    out.0[3].fill(w.min(1.0));
    true
}

type Row = [f32; ROW];

/// [`lumps`] at many places at once. `turn` is after how many lumps each direction repeats, 0 for never.
fn lumps_row(at: &[Row; 3], turn: &[Row; 3], seed: u32, n: usize, out: &mut Row) {
    // Whole groups of eight, which is what the machine works on at once.
    let n = n.next_multiple_of(8).min(ROW);
    let (mut f, mut d, mut s, mut c) = ([[0.0f32; ROW]; 3], [[0.0f32; ROW]; 3], [[0.0f32; ROW]; 3], [[[0i32; ROW]; 2]; 3]);
    for k in 0..3 {
        for i in 0..n {
            f[k][i] = at[k][i].floor();
            let x = at[k][i] - f[k][i];
            d[k][i] = x;
            s[k][i] = x * x * x * (x * (x * 6.0 - 15.0) + 10.0);
        }
        for e in 0..2 {
            for i in 0..n {
                c[k][e][i] = f[k][i] as i32 + e as i32;
            }
            if turn[k].iter().any(|t| *t > 0.0) {
                for i in 0..n {
                    if turn[k][i] > 0.0 {
                        c[k][e][i] = c[k][e][i].rem_euclid(turn[k][i] as i32);
                    }
                }
            }
        }
    }
    let mut corner = [[0.0f32; ROW]; 8];
    for (e, corner) in corner.iter_mut().enumerate() {
        let (ex, ey, ez) = (e & 1, e >> 1 & 1, e >> 2);
        let (cx, cy, cz) = (&c[0][ex], &c[1][ey], &c[2][ez]);
        for i in 0..n {
            let h = (hash(cx[i], cy[i], cz[i], seed) * 11.999) as i32;
            let (x, y, z) = (d[0][i] - ex as f32, d[1][i] - ey as f32, d[2][i] - ez as f32);
            let (a, b) = (if h < 8 { x } else { y }, if h < 4 { y } else { z });
            corner[i] = (if h & 1 == 0 { a } else { -a }) + (if h & 2 == 0 { b } else { -b });
        }
    }
    let mix = |a: f32, b: f32, t: f32| a + (b - a) * t;
    for i in 0..n {
        let face = |z: usize| mix(mix(corner[z][i], corner[z + 1][i], s[0][i]), mix(corner[z + 2][i], corner[z + 3][i], s[0][i]), s[1][i]);
        out[i] = mix(face(0), face(4), s[2][i]);
    }
}

/// The same as [`pattern`] for noise in space, many places at a time.
fn solid_row(kind: Pattern, seed: u32, a: [Option<&[Row; 4]>; 4], places: &[Place], out: &mut Lanes) -> bool {
    let n = places.len();
    if places.iter().any(|p| p.wrap > 0.0) {
        return false;
    }
    let (ring, ridged) = (kind == Pattern::Ring, kind == Pattern::Ridged);
    let (mut c, mut w, mut turn) = ([[0.0f32; ROW]; 3], [0.0f32; ROW], [0.0f32; ROW]);
    for (k, from) in a.iter().take(3).enumerate() {
        let Some(from) = from else { continue };
        c[k][..n].copy_from_slice(&from[0][..n]);
        if !(ring && k == 2) {
            (0..n).for_each(|i| w[i] = w[i].max(from[3][i]));
        }
    }
    if ring {
        for i in 0..n {
            turn[i] = c[2][i].round().max(1.0);
            w[i] *= turn[i];
            c[0][i] = c[0][i].rem_euclid(1.0) * turn[i];
            c[2][i] = 0.5;
        }
    }
    let (mut sum, mut weight, mut all, mut fine) = ([0.0f32; ROW], [1.0f32; ROW], 0.0, 1.0);
    for o in 0..5u32 {
        let mut s = [0.0f32; ROW];
        for i in 0..n {
            s[i] = seen(w[i], fine);
        }
        let some = s.iter().any(|s| *s > 0.0);
        if !some && !ridged {
            break;
        }
        let mut lump = [0.0f32; ROW];
        if some {
            let mut at = [[0.0f32; ROW]; 3];
            for k in 0..3 {
                let off = o as f32 * if ring && k != 1 { 0.0 } else { 1.0 } * 0.37;
                for i in 0..n {
                    at[k][i] = c[k][i] * fine + off;
                }
            }
            let turns = [turn.map(|t| t * fine), [0.0; ROW], [0.0; ROW]];
            lumps_row(&at, &turns, seed.wrapping_add(o * if ridged { 131 } else { 97 }), n, &mut lump);
        }
        for i in 0..n {
            if ridged {
                let r = 1.0 - (1.6 * lump[i]).abs().min(1.0);
                sum[i] += (s[i] * r * r + (1.0 - s[i]) * 0.45) * weight[i] / fine;
                weight[i] = if s[i] > 0.0 { (r * 1.6).clamp(0.2, 1.0) } else { weight[i] };
            } else {
                sum[i] += s[i] * lump[i] / fine;
            }
        }
        all += 1.0 / fine;
        fine *= 2.0;
    }
    for i in 0..n {
        (out.0[0][i], out.0[3][i]) = (if ridged { sum[i] / all } else { (0.5 + 0.42 * sum[i]).clamp(0.0, 1.0) }, w[i].min(1.0));
    }
    true
}

fn pattern(kind: Pattern, seed: u32, a: &[Known], far: &[f32; 4], p: &Place, held: &mut Held) -> Known {
    let c = |k: usize| a.get(k).map_or(0.0, |v| v.0.x);
    let part = |k: usize| a.get(k).map_or(0.0, |v| v.1);
    // How far the pattern's own coordinates move from one sample to the next.
    let wide = |used: usize| (0..used).map(part).fold(0.0, f32::max);
    let (mut at, mut turns) = (Vec3::new(c(0), c(1), c(2)), IVec3::ZERO);
    if p.wrap > 0.0 && p.cell > 0.0 {
        for k in 0..3 {
            let (turn, scale) = fitted(far[k], part(k), p);
            turns[k] = turn;
            at[k] *= scale;
        }
    }
    let flat = p.wrap > 0.0 && a.len() == 2;
    let mut lumps = |p: Vec3, turn: IVec3, seed: u32, size: u32| if flat { flat_lumps(p, turn, seed, &mut held.lumps[size as usize]) } else { lumps(p, turn, seed) };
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
                sum += s * lumps(c * fine + o as f32 * if turn > 0.0 { Vec3::Y } else { Vec3::ONE } * 0.37, if turn > 0.0 { IVec3::X * (turn * fine) as i32 } else { turns * fine as i32 }, seed.wrapping_add(o * 97), o) / fine;
                fine *= 2.0;
            }
            known((0.5 + 0.42 * sum).clamp(0.0, 1.0), w)
        }
        Pattern::Ridged => {
            let (c, w) = (at, wide(3));
            let (mut sum, mut fine, mut all, mut weight) = (0.0, 1.0, 0.0, 1.0);
            for o in 0..5u32 {
                let r = 1.0 - (1.6 * lumps(c * fine + o as f32 * 0.37, turns * fine as i32, seed.wrapping_add(o * 131), o)).abs().min(1.0);
                let s = seen(w, fine);
                // A size too fine to see counts with its average.
                sum += (s * r * r + (1.0 - s) * 0.45) * weight / fine;
                all += 1.0 / fine;
                weight = if s > 0.0 { (r * 1.6).clamp(0.2, 1.0) } else { weight };
                fine *= 2.0;
            }
            known(sum / all, w)
        }
        Pattern::Cells if a.len() != 3 => {
            // Without a third coordinate the cells are flat.
            let tall = if a.len() > 3 { c(3).max(1e-3) } else { 1.0 };
            let f = Vec3::new(at.x, at.y, 0.0).floor();
            // Round a limb they start over after a turn.
            let turns = if a.len() > 3 && turns.x == 0 { turns.with_x(c(2).round().max(0.0) as i32) } else { turns };
            let own = held.nine(f, turns, |i, j| [hash(i, j, 0, seed), hash(i, j, 0, seed ^ 0x5A17), hash(i, j, 0, seed ^ 0x71F1), 0.0, 0.0, 0.0]);
            let near: [glam::Vec2; 9] = std::array::from_fn(|k| glam::Vec2::new(f.x + (k % 3) as f32 - 0.95 + 0.9 * own[k][0] - at.x, f.y + (k / 3) as f32 - 0.95 + 0.9 * own[k][1] - at.y));
            let number = |k: usize| own[k][2];
            let (mut best, mut far) = (0, f32::INFINITY);
            for (k, q) in near.iter().enumerate() {
                let d = q.length_squared();
                if d < far {
                    (best, far) = (k, d);
                }
            }
            let middle = near[best];
            let mut next = f32::INFINITY;
            for (k, q) in near.iter().enumerate() {
                if k != best {
                    // To the wall halfway between the two, square to it as it lies on the thing.
                    let d = *q - middle;
                    next = next.min((q.length_squared() - far) * 0.5 / glam::Vec2::new(d.x, d.y / tall).length().max(1e-6));
                }
            }
            (Vec3::new(far.sqrt(), next, number(best)), wide(2))
        }
        Pattern::Cells => {
            let c = at;
            let (mut best, mut next) = ((f32::INFINITY, 0.0, Vec3::ZERO), f32::INFINITY);
            let f = c.floor();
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
        Pattern::Flakes => {
            let (w, floor) = (wide(2), at.floor());
            let ragged = 0.32 * (flat_lumps(at * 2.0, turns * 2, seed ^ 5, &mut held.lumps[0]) + 0.5 * flat_lumps(at * 4.0, turns * 4, seed ^ 6, &mut held.lumps[1]));
            let (mut best, mut top) = (Vec3::new(0.0, 1.0, 0.5), -1.0);
            let nine = held.nine(Vec3::new(floor.x, floor.y, 0.0), turns, |i, j| std::array::from_fn(|z| hash(i, j, z as i32 + 1, seed)));
            for (k, own) in nine.iter().enumerate() {
                let g = floor + Vec3::new((k % 3) as f32 - 1.0, (k / 3) as f32 - 1.0, 0.0);
                let order = own[0];
                if order <= top {
                    continue;
                }
                let dx = (at.x - g.x - 0.5 - (own[1] - 0.5) * 0.6) / (0.58 + 0.30 * own[2]);
                let dy = (at.y - g.y - 0.5 - (own[3] - 0.5) * 0.6) / (0.58 + 0.30 * own[4]);
                if dx.abs().max(dy.abs()) + ragged >= 1.0 {
                    continue;
                }
                // Between an ellipse and a box, so that flakes have corners without being bricks.
                let d = (dx.abs().powf(2.6) + dy.abs().powf(2.6)).powf(1.0 / 2.6) + ragged;
                if d < 1.0 {
                    top = order;
                    // Lifted along the lower edge.
                    let high = 0.16 + 0.58 * order + 0.24 * (0.5 - 0.5 * dy.clamp(-1.0, 1.0));
                    best = Vec3::new(high * (1.0 - 0.25 * smooth((d - 0.86) / 0.14)), smooth((d - 0.80) / 0.20), own[5]);
                }
            }
            (best, w)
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
            "flakes" => return Ok(Pattern(Pattern::Flakes, site, a)),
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
    fn a_row_gives_what_single_places_give() {
        let texts = ["noise(9 * u, 4 * v) ^ 0.7", "mix(rgb(1, 2, 3), flakes(6 * u, 5 * v), u > 0.4)", "cells(5 * u, 3 * v, 0, 2.5).y + cells(4 * u, 4 * v).z", "max(ridged(8 * u, 2 * v), abs(sin(9 * u))) / (1 + v)",
            "noise(9 * u, 4 * v, 3 * u) + exp(-v)", "ridged(20 * u - 7, 4 * v, 0.3)", "ring(u, 5 * v, 7) * ring(2 * u, 9 * u, 40)", "min(u, v, 0.2, 1 - u) + v",
            // Every operation, with colours and with numbers, and the widths that patterns ask for.
            "clamp(rgb(u, 2 * u, 0.3) * 3 - 1) / (0.1 + rgb(v, u, 1)) - (-u)", "mix(rgb(u, 1, 2), 0.4, fract(7 * u)) ^ 2 + floor(5 * u) - round(9 * u)", "clamp(9 * u, 2, 3 + v) + smooth(u) * smooth(0.6, 0.2, u) * sqrt(u)",
            "(u > 0.3 or v < 0.2) * cos(4 * u) + (u < 0.8 and u > 0.1) * wave(u) + atan2(u, v - 0.3) + length(u, v, 2) + length(rgb(u, v, 2))", "noise(3 * u * (1 + v), abs(-4 * u) + fract(u)) + noise(sqrt(u), exp(u) / (1 + u), max(u, 2 * v))",
            "noise((rgb(u, 3 * u, v) * rgb(2, u, 1)).y, mix(u, v, u)) + noise(clamp(8 * u, 1, 4), u ^ 3)"];
        for (wrap, cell) in [(1.0, 0.001), (0.0, 0.0), (0.0, 0.02)] {
            for n in [1, 13, ROW] {
                let places: Vec<Place> = (0..n).map(|k| Place { wrap, cell, chart: [1.0; 2], ..Default::default() }.with(U, k as f32 / ROW as f32).with(V, 0.31)).collect();
                for text in texts {
                    let f = Field::new(&Formula::parse(text).unwrap().bind(&None).unwrap());
                    for (p, [got]) in places.iter().zip(f.row::<1>(&places)) {
                        assert!(got.distance(f.at(p)) < 2e-6, "{text}: {got} is not {}", f.at(p));
                    }
                }
            }
        }
    }

    #[test]
    fn flat_patterns_repeat_with_the_picture() {
        for text in ["noise(7 * u, 3 * v)", "ridged(7 * u, 3 * v)", "cells(7 * u, 3 * v).y", "cells(7 * u, 3 * v, 0, 2.33).y", "cells(7 * u, 3 * v).z", "flakes(7 * u, 3 * v).x",
            // Bent by another pattern, even far more finely, it still comes back after the same way.
            "cells(3 * (u + 0.2 * noise(2 * u, v)), 2 * (v + 0.4 * (noise(19 * u, 2 * v) - 0.5))).y", "ridged(9 * (u + 0.1 * noise(5 * u, 5 * v)), 2 * v)"] {
            let look = |u: f32, v: f32| at(text, &Place { wrap: 1.0, cell: 0.001, ..Default::default() }.with(U, u).with(V, v));
            let seen: Vec<f32> = (0..50).map(|k| look(0.013 + k as f32 * 0.019, 0.37)).collect();
            assert!(seen.iter().any(|v| (v - seen[0]).abs() > 0.05), "{text} is flat");
            for k in 0..50 {
                let (u, v) = (0.013 + k as f32 * 0.019, 0.007 + k as f32 * 0.0191);
                assert!((look(u, v) - look(u + 1.0, v + 1.0)).abs() < 1e-3, "{text} does not repeat at {u}, {v}");
            }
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
