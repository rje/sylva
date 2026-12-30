//! What a tree's graph says about its bark, asked place by place: how far it stands out from the plain limb, and its colour.
//! The fine picture that repeats all over the bark comes on top of this and is made in `textures`.

use glam::Vec3;
use std::f32::consts::TAU;
use sylva_core::formula::{A, LEVEL, NX, Place, Q, R, ROW, T, U, V, X};
use sylva_core::{PlantGraph, SpeciesRecipe, WoodLook};

/// A place on a limb.
#[derive(Clone, Copy)]
pub struct Spot {
    /// Where it is, on the plain limb.
    pub at: Vec3,
    pub out: Vec3,
    /// Round the limb, in radians, and metres along it from where its bark starts.
    pub turn: f32,
    pub along: f32,
    /// As a share of the limb's length.
    pub t: f32,
    pub radius: f32,
    /// 0 on the trunk.
    pub level: u8,
    /// How near the foot of another limb is, 0 to 1.
    pub fork: f32,
    /// Metres to the next place. Patterns leave out what is finer.
    pub cell: f32,
}

pub struct Look<'a> {
    says: Option<&'a WoodLook>,
    plain: Vec3,
    /// Whether it asks how near a fork is, which takes long to find out.
    pub forks: bool,
}

impl<'a> Look<'a> {
    pub fn of(graph: &'a PlantGraph, recipe: &SpeciesRecipe) -> Self {
        let says = graph.wood.as_deref();
        Self { says, plain: Vec3::from_array(recipe.bark.base_color), forks: says.is_some_and(|l| l.says.asks(Q)) }
    }

    /// How far relief goes, in metres.
    pub fn deep(&self) -> f32 {
        self.says.map_or(0.0, |l| l.deep)
    }

    /// How wide the trunk is where its line, `r` thick, passes the height `y`, on the side toward `turn` radians from X.
    pub fn wide(&self, y: f32, r: f32, turn: f32) -> f32 {
        self.wides(&[(y, r, turn)])[0]
    }

    /// The same at many places.
    pub fn wides(&self, at: &[(f32, f32, f32)]) -> Vec<f32> {
        let Some(f) = self.says.and_then(|l| l.wide.as_ref()) else { return at.iter().map(|a| a.1).collect() };
        let place = |&(y, r, turn): &(f32, f32, f32)| {
            let out = Vec3::new(turn.cos(), 0.0, turn.sin());
            let a = (turn / TAU).rem_euclid(1.0);
            Place::default().at((out * r).with_y(y)).facing(out).with(A, a).with(U, a * TAU * r).with(V, y).with(R, r)
        };
        at.chunks(ROW).flat_map(|at| f.row::<1>(&at.iter().map(place).collect::<Vec<_>>())).map(|[w]| w.x.max(0.002)).collect()
    }

    /// The same as a mean of all sides.
    pub fn round(&self, y: f32, r: f32) -> f32 {
        const N: usize = 48;
        if !self.uneven() {
            return self.wide(y, r, 0.0);
        }
        self.wides(&std::array::from_fn::<_, N, _>(|k| (y, r, k as f32 * TAU / N as f32))).iter().sum::<f32>() / N as f32
    }

    /// Whether some sides of the trunk are wider than others.
    pub fn uneven(&self) -> bool {
        self.says.and_then(|l| l.wide.as_ref()).is_some_and(|f| [A, U, NX, NX + 2, X, X + 2].iter().any(|v| f.asks(*v)))
    }

    /// How wide the seam at the foot of a limb is, in metres, if the graph says so. At 0 the limb is not sculpted into what carries it.
    pub fn soft(&self, y: f32, r: f32, level: u8) -> Option<f32> {
        let f = self.says?.soft.as_ref()?;
        Some(f.num(&Place::default().at(Vec3::Y * y).with(R, r).with(LEVEL, f32::from(level))).max(0.0))
    }

    /// How far up the trunk, `r` thick at the ground and with its lowest limb at `y`, is one solid (0), or a second solid above it (1).
    pub fn high(&self, which: usize, y: f32, r: f32) -> Option<f32> {
        let f = self.says?.high[which].as_ref()?;
        Some(f.num(&Place::default().at(Vec3::Y * y).with(R, r)))
    }

    /// How many sides the trunk is to have at least.
    pub fn sides(&self) -> usize {
        self.says.map_or(0, |l| l.sides)
    }

    /// Relief in metres and colour at each place. Many places at once are much quicker than one by one.
    pub fn at(&self, spots: &[Spot]) -> Vec<(f32, Vec3)> {
        let Some(l) = self.says else { return vec![(0.0, self.plain); spots.len()] };
        let place = |s: &Spot| {
            let a = (s.turn / TAU).rem_euclid(1.0);
            let place = Place { cell: s.cell, chart: [TAU * s.radius, TAU * s.radius], ..Default::default() }.at(s.at).facing(s.out);
            place.with(A, a).with(U, a * TAU * s.radius).with(V, s.along).with(T, s.t).with(R, s.radius).with(LEVEL, f32::from(s.level)).with(Q, s.fork)
        };
        let rows = spots.chunks(ROW).flat_map(|s| l.says.row::<2>(&s.iter().map(place).collect::<Vec<_>>()));
        rows.map(|[relief, colour]| (relief.x, colour.clamp(Vec3::ZERO, Vec3::ONE))).collect()
    }

    /// The colour from afar: the mean of a patch round each place, as wide as the sides of a coarse mesh and `tall` metres high.
    pub fn about(&self, spots: &[Spot], sides: usize, tall: f32) -> Vec<Vec3> {
        const N: usize = 12;
        let around = |k: usize| (k % 4) as f32 / 4.0 - 0.375 + (k / 4) as f32 / 12.0 - 1.0 / 12.0;
        let patch: Vec<Spot> = spots.iter().flat_map(|s| {
            let side = s.out.cross(Vec3::Y).normalize_or(Vec3::X);
            let cell = TAU * s.radius / (4 * sides.max(3)) as f32;
            (0..N).map(move |k| {
                let (turn, up) = (around(k) * TAU / sides.max(3) as f32, ((k * 5 % N) as f32 / N as f32 - 0.46) * tall);
                let out = (s.out * turn.cos() - side * turn.sin()).normalize_or(s.out);
                Spot { at: s.at + (out - s.out) * s.radius + Vec3::Y * up, out, turn: s.turn + turn, along: s.along + up, cell, ..*s }
            })
        }).collect();
        self.at(&patch).chunks(N).map(|p| p.iter().map(|p| p.1).sum::<Vec3>() / N as f32).collect()
    }
}
