//! Wind: which limb carries each point of a plant, and where the wind takes it. The plan is `docs/plans/wind.md`.
//!
//! The motion has a twin in WGSL. [`hash`] to [`move_far`] follow it line for line, so change both or neither.

use crate::{BranchId, BranchRole, BranchTable, Hold, PlantGraph, PrototypeMesh, curve_at};
use glam::{DMat3, DVec3, Quat, Vec2, Vec3, Vec4};
use std::f32::consts::{PI, TAU};

/// Multiplies the compliance that follows from the wood. Taste, one number for all plants.
pub const GAIN: f32 = 6.0;
/// Largest turn of a tip, in radians.
pub const TRUNK_LIMIT: f32 = 0.12;
pub const LIMB_LIMIT: f32 = 0.30;
/// Largest turn of a twig's tip about its foot.
pub const TWIG_TURN: f32 = 0.06;
/// How far a leaf's tip moves along its normal, as a share of its length.
pub const LEAF_STROKE: f32 = 0.10;
/// Values of [`Row::parent`] that are not rows.
pub const TRUNK: i32 = -1;
pub const STEM: i32 = -2;

const ELASTICITY: f32 = 9.5e9;
const DENSITY: f32 = 800.0;
const AIR: f32 = 1.2;
const LEAF_DRAG: f32 = 0.25;
const WOOD_DRAG: f32 = 1.0;
/// Fresh leaves, kg per square metre of one side.
const LEAF_MASS: f32 = 0.25;
/// Side branches shorter than this get no row of their own.
const LONG: f32 = 0.8;
/// Stretch that a row may cause at its limit. The gate allows 5%.
const STRETCH: f32 = 0.04;
/// The middle of Beaufort 5: where softness is capped, and where a plant must be seen to move.
const FRESH: f32 = 9.0;
const HERTZ: [f32; 2] = [0.2, 5.0];
const STATIONS: usize = 65;

/// What the wind has to know of a prototype, in the prototype's own space and size.
#[derive(Clone, Debug, Default)]
pub struct Part {
    /// One side of all leaves, m².
    pub leaves: f32,
    /// Outline of the wood, m².
    pub wood: f32,
    pub mass: f32,
    /// Farthest point from the origin.
    pub reach: f32,
    /// Where the wind takes hold of it.
    pub middle: Vec3,
    /// Length of the longest leaf that flutters.
    pub leaf: f32,
    /// Set for fronds, blades and whole small plants, which bend along a line instead of turning about their foot.
    pub stem: Option<Stem>,
}

#[derive(Clone, Debug, Default)]
pub struct Stem {
    pub line: Vec<Vec3>,
    pub radius: Vec<f32>,
    /// How the leaves share out over the points of `line`; empty if evenly.
    pub leaves: Vec<f32>,
    /// Several blades that fan out from the foot, or one very wide one. Bent along one line, what is far from it would stretch, so the part
    /// rocks about its foot instead, a little more at the top: see [`Stem::rocks`].
    pub fan: bool,
}

impl Stem {
    /// The `g` of a point of a fan: how much of the row's turn it takes. The span between foot and top is what may stretch.
    pub fn rocks(&self, p: Vec3) -> f32 {
        let tip = self.line[self.line.len() - 1];
        0.4 + 0.2 * (p.dot(tip) / tip.length_squared()).clamp(0.0, 1.0)
    }
}

impl Part {
    pub fn of(mesh: &PrototypeMesh, leaf: f32) -> Self {
        let mut p = Part { leaf, stem: mesh.stem.clone(), ..Default::default() };
        let (mut skin, mut volume, mut sum) = (0.0, 0.0, 0.0);
        for (m, wood) in [(&mesh.wood, true), (&mesh.foliage, false), (&mesh.accent, false)] {
            p.reach = m.positions.iter().fold(p.reach, |r, v| r.max(v.length()));
            for t in m.indices.as_chunks::<3>().0 {
                let [a, b, c] = t.map(|i| m.positions[i as usize]);
                let area = 0.5 * (b - a).cross(c - a).length();
                if wood {
                    skin += area;
                    volume += a.dot(b.cross(c)) / 6.0;
                } else {
                    p.leaves += area;
                }
                p.middle += (a + b + c) * (area / 3.0);
                sum += area;
            }
        }
        p.middle /= sum.max(1e-12);
        p.wood = skin / PI;
        p.mass = p.leaves * LEAF_MASS + volume.abs() * DENSITY;
        p
    }
}

/// One limb of the table: a cubic centre line that bends in an even arc.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Row {
    pub foot: Vec3,
    /// Turn of the tip in radians per unit of [`force`], before [`GAIN`].
    pub compliance: f32,
    pub q: [Vec3; 3],
    pub frequency: f32,
    /// The row that carries this one, or [`TRUNK`] or [`STEM`].
    pub parent: i32,
    pub on_parent: f32,
    /// Length, and the farthest the cubic strays from the real centre line. Not exported.
    pub length: f32,
    pub misfit: f32,
}

impl Row {
    /// The centre line at `g`.
    pub fn at(&self, g: f32) -> Vec3 {
        self.foot + g * (2.0 * self.q[0] + g * (3.0 * self.q[1] + g * 4.0 * self.q[2]))
    }

    /// From the foot to the tip in a straight line.
    fn reach(&self) -> f32 {
        (2.0 * self.q[0] + 3.0 * self.q[1] + 4.0 * self.q[2]).length()
    }

    pub fn limit(&self) -> f32 {
        if self.parent == TRUNK { TRUNK_LIMIT } else { LIMB_LIMIT }
    }

    /// How far the tip moves at most in a steady wind, without what carries the row.
    pub fn shift(&self, speed: f32) -> f32 {
        let v = GAIN * self.compliance * force(speed);
        0.5 * self.length * v / (1.0 + (v / self.limit()).powi(2)).sqrt()
    }
}

/// What a vertex stores: the row that carries it, where on it, and how much of the twig's and the leaf's motion it takes.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Address {
    pub row: u32,
    pub g: f32,
    /// 0 at the foot of a twig, 1 at its tip. A leaf takes the value at its own foot.
    pub twig: f32,
    /// The way the leaf flutters: across its blade, the same for all its vertices, so that a folded leaf stays whole. Upwards, or
    /// zero for what is no leaf.
    pub across: Vec3,
    /// Share of the plant's longest leaf stroke, 0 at the leaf's foot. See [`WindTable::stroke_share`].
    pub stroke: f32,
}

impl Address {
    /// Never moves: the first row has no parent, and nothing moves at a foot.
    pub const STILL: Self = Self { row: 0, g: 0.0, twig: 0.0, across: Vec3::ZERO, stroke: 0.0 };

    pub fn new(row: u32, g: f32, twig: f32) -> Self {
        Self { row, g: snap(g), twig: twig.clamp(0.0, 1.0), ..Self::STILL }
    }

    pub fn with_leaf(self, across: Vec3, stroke: f32) -> Self {
        Self { across: if across.y < 0.0 { -across } else { across }, stroke: stroke.clamp(0.0, 1.0), ..self }
    }

    /// `TEXCOORD_2` (row, g) and `TEXCOORD_3` (twig share, leaf), as normalised 16-bit numbers.
    pub fn pack(&self) -> [[u16; 2]; 2] {
        let leaf = match (self.stroke * 1023.0).round() as u16 {
            0 => 0,
            stroke => across_bits(self.across) << 10 | stroke,
        };
        [[self.row as u16, unorm(self.g)], [unorm(self.twig), leaf]]
    }

    pub fn unpack([carry, fine]: [[u16; 2]; 2]) -> Self {
        let share = |v: u16| f32::from(v) / 65535.0;
        Self {
            row: carry[0].into(),
            g: share(carry[1]),
            twig: share(fine[0]),
            across: across(u32::from(fine[1] >> 10)),
            stroke: f32::from(fine[1] & 1023) / 1023.0,
        }
    }

    /// The two attributes as a shader sees them.
    pub fn attributes(&self) -> [Vec2; 2] {
        self.pack().map(|p| Vec2::new(f32::from(p[0]), f32::from(p[1])) / 65535.0)
    }
}

/// An upward direction in six bits: the upper half of an octahedron, eight steps each way.
fn across_bits(d: Vec3) -> u16 {
    let p = Vec2::new(d.x, d.z) / d.abs().element_sum().max(1e-9);
    let step = |v: f32| ((v * 0.5 + 0.5) * 7.0).round().clamp(0.0, 7.0) as u16;
    step(p.x + p.y) << 3 | step(p.x - p.y)
}

pub fn across(bits: u32) -> Vec3 {
    let q = Vec2::new((bits >> 3 & 7) as f32, (bits & 7) as f32) * (2.0 / 7.0) - 1.0;
    let p = Vec2::new(q.x + q.y, q.x - q.y) * 0.5;
    Vec3::new(p.x, 1.0 - p.x.abs() - p.y.abs(), p.y).normalize_or(Vec3::Y)
}

fn unorm(v: f32) -> u16 {
    (v.clamp(0.0, 1.0) * 65535.0).round() as u16
}

/// The nearest `g` that 16 bits hold, so a placed part and its baked copy agree. The shader finds a twig's phase from
/// `floor(g * 4095)`: values on the edge between two phases move one step, or rounding would pick a different one.
fn snap(g: f32) -> f32 {
    let mut k = u32::from(unorm(g));
    while k > 0 && k < 65535 && (k * 4095 + 60) % 65535 <= 120 {
        k += 1;
    }
    k as f32 / 65535.0
}

/// How a placed part is carried: the four numbers of `_WIND`, and the part's scale.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Placed {
    pub row: u32,
    pub g: f32,
    /// Twig share at the part's foot, and what its farthest point adds.
    pub foot: f32,
    pub gain: f32,
    pub scale: f32,
    pub turn: Quat,
}

impl Placed {
    /// The address of a vertex that has `own` in the prototype. `own.g` is 0 except on parts that bend along a line, and
    /// strokes are lengths, so they grow with the part.
    pub fn vertex(&self, own: Address) -> Address {
        Address::new(self.row, self.g + own.g, self.foot + self.gain * own.twig).with_leaf(self.turn * own.across, own.stroke * self.scale)
    }

    pub fn to_vec4(&self) -> Vec4 {
        Vec4::new(self.row as f32, self.g, self.foot, self.gain)
    }
}

/// Share of the length of the curve through `line` at the position `t`, which counts points as `BranchTable::sample` does.
/// This is the `g` that a prototype with a [`Stem`] stores.
pub fn arc_share(line: &[Vec3], t: f32) -> f32 {
    ArcShare::of(line).at(t)
}

/// [`arc_share`] for many positions on one line.
pub struct ArcShare(Line);

impl ArcShare {
    pub fn of(line: &[Vec3]) -> Self {
        Self(Line::through(line, &[]))
    }

    pub fn at(&self, t: f32) -> f32 {
        self.0.arc_at(t) / self.0.total().max(1e-9)
    }
}

/// A limb whose tip turns by `turn` strays by turn · length · share² / 8 from a straight line over that share of it.
pub fn arc_span(turn_length: f32, metres: f32) -> f32 {
    (8.0 * metres / turn_length.max(1e-9)).sqrt()
}

/// The limbs of one plant, and who carries what.
#[derive(Clone, Debug, Default)]
pub struct WindTable {
    /// Empty for a plant that stands still.
    pub rows: Vec<Row>,
    pub height: f32,
    /// Longest leaf stroke in metres.
    pub stroke: f32,
    /// Where on the trunk the foliage hangs, averaged at 8 heights from the ground up.
    pub profile: [f32; 8],
    limbs: Vec<Limb>,
    placed: Vec<Placed>,
}

/// How one branch is carried.
#[derive(Clone, Debug, Default)]
struct Limb {
    line: Line,
    parent: Option<usize>,
    /// Where it leaves the bark or the soil that it starts in.
    out: f32,
    /// Where it begins to swing by itself: past `out`, if bark fills the crotch.
    from: f32,
    /// The place on its parent beside `from`. A shoot that runs along its parent comes out well past where it starts.
    beside: f32,
    row: Option<u32>,
    /// Where it is held: a row and the place on it.
    on: (u32, f32),
    /// Without a row: distance to the holding point at `from`, and whether it grows along the branch.
    way: f32,
    slope: f32,
    /// The branch whose foot everything on this twig turns about. None: it turns with its row alone.
    twig: Option<usize>,
    /// Rows from here down to the ground.
    depth: u8,
    tune: Option<(f32, f32)>,
}

impl Limb {
    fn length(&self) -> f32 {
        self.line.total() - self.from
    }

    /// Row, place on it, and distance from the holding point.
    fn hold(&self, s: f32) -> (u32, f32, f32) {
        let d = (s - self.from).max(0.0);
        match self.row {
            Some(r) if d > 0.0 => (r, (d / self.length()).min(1.0), 0.0),
            _ => (self.on.0, self.on.1, self.way + self.slope * d),
        }
    }
}

/// Row, place on it and distance from the holding point, for the point `x` that belongs to limb `i` at arc length `s`. Before the limb
/// swings by itself it is one piece with its parent, so `x` goes where the parent's bark beside it goes.
fn held(limbs: &[Limb], i: usize, s: f32, x: Vec3) -> (u32, f32, f32) {
    let l = &limbs[i];
    let Some(p) = l.parent.filter(|_| s < l.from) else { return l.hold(s) };
    let far = l.from - s + 2.0 * l.line.at(l.from).1;
    let on = limbs[p].line.near(x).filter(|n| (n.0 - l.beside).abs() <= far).min_by(|a, b| a.1.total_cmp(&b.1));
    // From the parent's bark to the place where the limb takes over, its own bark changes to going along with that one place.
    let w = ((s - l.out) / (l.from - l.out).max(1e-6)).clamp(0.0, 1.0);
    held(limbs, p, on.map_or(l.beside, |n| n.0 + (l.beside - n.0) * w), x)
}

/// A dense centre line.
#[derive(Clone, Debug, Default)]
struct Line {
    pts: Vec<Vec3>,
    rad: Vec<f32>,
    arc: Vec<f32>,
}

impl Line {
    fn through(pts: &[Vec3], rad: &[f32]) -> Self {
        const FINE: usize = 4;
        let mut out = Self::default();
        let r = |i: usize| rad.get(i).copied().unwrap_or(0.0);
        for i in 0..pts.len().saturating_sub(1) {
            for k in 0..FINE {
                let t = k as f32 / FINE as f32;
                out.pts.push(curve_at(pts, i, t).0);
                out.rad.push(r(i) + (r(i + 1) - r(i)) * t);
            }
        }
        out.pts.push(pts.last().copied().unwrap_or_default());
        out.rad.push(r(pts.len().saturating_sub(1)));
        let mut s = 0.0;
        out.arc = (0..out.pts.len())
            .map(|i| {
                s += if i > 0 { out.pts[i].distance(out.pts[i - 1]) } else { 0.0 };
                s
            })
            .collect();
        out
    }

    fn total(&self) -> f32 {
        self.arc.last().copied().unwrap_or(0.0)
    }

    fn arc_at(&self, t: f32) -> f32 {
        let u = t.clamp(0.0, 1.0) * (self.arc.len() - 1) as f32;
        let i = (u as usize).min(self.arc.len().saturating_sub(2));
        let next = self.arc[(i + 1).min(self.arc.len() - 1)];
        self.arc[i] + (next - self.arc[i]) * (u - i as f32)
    }

    fn at(&self, s: f32) -> (Vec3, f32) {
        let i = self.arc.partition_point(|a| *a <= s).clamp(1, self.arc.len().max(2) - 1);
        if self.pts.len() < 2 {
            return (self.pts[0], self.rad[0]);
        }
        let f = ((s - self.arc[i - 1]) / (self.arc[i] - self.arc[i - 1]).max(1e-9)).clamp(0.0, 1.0);
        (self.pts[i - 1].lerp(self.pts[i], f), self.rad[i - 1] + (self.rad[i] - self.rad[i - 1]) * f)
    }

    /// For each piece: arc length at the point nearest to `p`, its distance, and the radius there.
    fn near(&self, p: Vec3) -> impl Iterator<Item = (f32, f32, f32)> + '_ {
        (0..self.pts.len().max(2) - 1).map(move |i| {
            let j = (i + 1).min(self.pts.len() - 1);
            let d = self.pts[j] - self.pts[i];
            let f = ((p - self.pts[i]).dot(d) / d.length_squared().max(1e-12)).clamp(0.0, 1.0);
            (self.arc[i] + (self.arc[j] - self.arc[i]) * f, p.distance(self.pts[i] + d * f), self.rad[i] + (self.rad[j] - self.rad[i]) * f)
        })
    }

    fn nearest(&self, p: Vec3) -> f32 {
        self.near(p).min_by(|a, b| a.1.total_cmp(&b.1)).map_or(0.0, |n| n.0)
    }

    /// First place where `out` is positive.
    fn first(&self, out: impl Fn(Vec3) -> f32) -> f32 {
        let mut last = out(self.pts[0]);
        for i in 1..self.pts.len() {
            if last >= 0.0 {
                return self.arc[i - 1];
            }
            let d = out(self.pts[i]);
            if d > 0.0 {
                return self.arc[i - 1] + (self.arc[i] - self.arc[i - 1]) * last / (last - d);
            }
            last = d;
        }
        self.total()
    }

    fn above_bark(&self, p: Vec3) -> f32 {
        self.near(p).map(|n| n.1 - n.2).fold(f32::INFINITY, f32::min)
    }
}

/// Something that hangs on a limb at arc length `s`.
#[derive(Clone, Copy, Default)]
struct Load {
    s: f32,
    leaves: f32,
    wood: f32,
    mass: f32,
}

/// Compliance and frequency of a limb that starts at `from`: the even arc with the tip deflection that the loads cause.
fn bend(line: &Line, from: f32, loads: &[Load]) -> (f32, f32) {
    let last = STATIONS - 1;
    let len = line.total() - from;
    let ds = len / last as f32;
    let mut at = [Load::default(); STATIONS];
    let r: Vec<f32> = (0..STATIONS).map(|k| line.at(from + ds * k as f32).1.max(0.0005)).collect();
    let part = |k: usize| if k == 0 || k == last { 0.5 * ds } else { ds };
    for l in loads {
        let u = ((l.s - from) / ds).clamp(0.0, last as f32);
        let i = (u as usize).min(last - 1);
        for (k, f) in [(i, 1.0 - (u - i as f32)), (i + 1, u - i as f32)] {
            at[k].leaves += l.leaves * f;
            at[k].wood += l.wood * f;
            at[k].mass += l.mass * f;
        }
    }
    for k in 0..STATIONS {
        at[k].wood += 2.0 * r[k] * part(k);
        at[k].mass += DENSITY * PI * r[k] * r[k] * part(k);
    }
    // Leaves shelter the wood among them, so whichever catches more counts; a bare tree still feels the wind.
    let (leaves, wood) = at.iter().fold((0.0, 0.0), |s, l| (s.0 + LEAF_DRAG * l.leaves, s.1 + WOOD_DRAG * l.wood));
    let push = |k: usize| 0.5 * AIR * if leaves >= wood { LEAF_DRAG * at[k].leaves } else { WOOD_DRAG * at[k].wood };
    let (mut moment, mut shear, mut tip, mut work, mut inertia) = (0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32);
    for k in (0..STATIONS).rev() {
        let s = ds * k as f32;
        moment += shear * ds;
        shear += push(k);
        tip += moment * (len - s) / (ELASTICITY * PI * r[k].powi(4) / 4.0) * part(k);
        let arc = s * s / (2.0 * len);
        work += push(k) * arc;
        inertia += at[k].mass * arc * arc;
    }
    let compliance = 2.0 * tip / len;
    (compliance, (work / (compliance * inertia).max(1e-30)).sqrt() / TAU)
}

/// The cubic nearest to the centre line from `from` on, and how far it strays.
fn fit(line: &Line, from: f32) -> (Vec3, [Vec3; 3], f32) {
    let len = line.total() - from;
    let pts: Vec<(f64, DVec3)> =
        (0..STATIONS).map(|k| k as f32 / (STATIONS - 1) as f32).map(|g| (f64::from(g), line.at(from + g * len).0.as_dvec3())).collect();
    let (mut a, mut b) = (DMat3::ZERO, [DVec3::ZERO; 3]);
    for (g, p) in &pts {
        let w = DVec3::new(2.0 * g, 3.0 * g * g, 4.0 * g * g * g);
        a += DMat3::from_cols(w * w.x, w * w.y, w * w.z);
        for i in 0..3 {
            b[i] += w[i] * (*p - pts[0].1);
        }
    }
    let inv = a.inverse();
    let row = Row {
        foot: pts[0].1.as_vec3(),
        q: [0, 1, 2].map(|i| (0..3).map(|j| inv.col(j)[i] * b[j]).sum::<DVec3>().as_vec3()),
        ..Default::default()
    };
    let misfit = pts.iter().map(|(g, p)| row.at(*g as f32).distance(p.as_vec3())).fold(0.0, f32::max);
    (row.foot, row.q, misfit)
}

/// The row of a limb, with its frequency as the wood gives it. None if it is too short and thick to bend by its limit.
fn row(line: &Line, from: f32, loads: &[Load], parent: i32, on_parent: f32) -> Option<Row> {
    let length = line.total() - from;
    if length < 1e-3 {
        return None;
    }
    let (foot, q, misfit) = fit(line, from);
    let mut row = Row { foot, q, misfit, length, parent, on_parent, ..Default::default() };
    let thick = line.rad.iter().zip(&line.arc).filter(|(_, s)| **s > from).fold(line.at(from).1, |m, (r, _)| m.max(*r));
    if row.limit() * (thick + misfit) > STRETCH * length {
        return None;
    }
    let (compliance, frequency) = bend(line, from, loads);
    // Softer stems fold and shed the load. Without a cap they would lie at their limit in any breeze and not move.
    row.compliance = compliance.min(row.limit() / (GAIN * force(FRESH)));
    row.frequency = frequency.clamp(HERTZ[0], HERTZ[1]);
    Some(row)
}

/// Twig share per metre. A twig turns about the cubic, not about its real foot; where the two are far apart it turns less.
fn per_metre(reach: f32, stray: f32) -> f32 {
    1.0 / reach.max(4.0 * stray).max(1e-6)
}

impl WindTable {
    /// Rows for the plant's trunk, limbs, long side branches and [`Stem`]s. `parts` has one entry per prototype.
    pub fn new(graph: &PlantGraph, parts: &[Part]) -> Self {
        // A plant built from parts says itself what its limbs are. Neighbours on such a limb are held at one place each, so none is a twig.
        let built = graph.limbs.as_ref();
        let (b, o) = (built.map_or(&graph.branches, |l| &l.branches), &graph.organs);
        let n = b.len();
        let mut out = Self { height: graph.height(), limbs: limbs(b), ..Default::default() };
        let alive = |i: usize| !b.severed[i] && b.role[i] != BranchRole::Root;
        let parent = |i: usize| b.parent[i].map(|p| p.0 as usize).filter(|&p| p < i);
        let none = Part::default();
        let part = |k: usize| parts.get(o.proto_id[k].0 as usize).unwrap_or(&none);
        let scale = |k: usize| o.scale[k].max_element();
        let on_limb = |k: usize| built.map_or((Some(o.host_branch[k]), o.host_t[k], Hold::Twig), |l| l.organs[k]);
        let host = |k: usize| on_limb(k).0.map(|h| h.0 as usize).filter(|&h| h < n && alive(h));
        // Where a part sits, and where its load does. Some parts name no place on their host, only one in space.
        let seat = |l: &Limb, k: usize| {
            let s = l.line.arc_at(on_limb(k).1);
            let s = if built.is_some() || l.line.at(s).0.distance(o.position[k]) < 0.01 { s } else { l.line.nearest(o.position[k]) };
            (s, l.line.nearest(o.matrix(k).transform_point3(part(k).middle)))
        };
        let seats: Vec<_> = (0..o.len()).map(|k| host(k).map(|h| (h, seat(&out.limbs[h], k)))).collect();
        let on_ground = |k: usize| {
            part(k).stem.is_some() && on_limb(k).2 == Hold::Twig && seats[k].is_none_or(|(h, (s, _))| parent(h).is_none() && s < 0.1 * out.limbs[h].line.total())
        };
        let ground: Vec<bool> = (0..o.len()).map(on_ground).collect();

        let mut loads: Vec<Vec<Load>> = vec![Vec::new(); n];
        for k in (0..o.len()).filter(|&k| !ground[k]) {
            if let Some((h, (_, s))) = seats[k] {
                let (p, a) = (part(k), scale(k).powi(2));
                loads[h].push(Load { s, leaves: p.leaves * a, wood: p.wood * a, mass: p.mass * a * scale(k) });
            }
        }
        for i in (0..n).rev().filter(|&i| alive(i)) {
            let (Some(p), l) = (parent(i), &out.limbs[i]) else { continue };
            let mut sum = Load { s: l.beside, ..Default::default() };
            for x in &loads[i] {
                sum = Load { s: sum.s, leaves: sum.leaves + x.leaves, wood: sum.wood + x.wood, mass: sum.mass + x.mass };
            }
            for w in 1..l.line.pts.len() {
                let (r, ds) = (0.5 * (l.line.rad[w] + l.line.rad[w - 1]), l.line.arc[w] - l.line.arc[w - 1]);
                sum.wood += 2.0 * r * ds;
                sum.mass += DENSITY * PI * r * r * ds;
            }
            loads[p].push(sum);
        }

        // The axis of a fern or a tussock is not wood; its fronds and blades stand in the ground themselves.
        let axis_only = built.is_none() && !ground.is_empty() && ground.iter().all(|g| *g) && (0..n).filter(|&i| alive(i)).count() == 1;
        let mut reach = vec![0.0f32; n];
        for i in (0..n).filter(|&i| alive(i) && !axis_only) {
            let l = &out.limbs[i];
            let len = l.length();
            let base = parent(i).map(|p| &out.limbs[p]);
            let (on, g, way) = parent(i).map_or((0, 0.0, 0.0), |p| held(&out.limbs, p, l.beside, l.line.at(l.from).0));
            let (depth, twig, tune) = base.map_or((0, None, None), |p| (p.depth, p.twig, p.tune));
            let long = len >= LONG;
            // A part that bends is a row of its own on top of these, and a shader follows four.
            let wanted = match depth {
                _ if built.is_some() => depth < 3,
                0 => true,
                1 => long || (b.order[i] <= 1 && !b.dead[i]),
                2 => long,
                // A fork far out can be as long as the limb it leaves. Held stiffly by one point of it, it would sweep through its neighbours.
                3 => long && (b.role[i] == BranchRole::Whip || len > 0.1 * out.height),
                _ => false,
            };
            let trunk = base.is_none() && b.role[i] == BranchRole::Trunk;
            let under = if trunk {
                TRUNK
            } else if depth == 0 {
                STEM
            } else {
                on as i32
            };
            let made = if wanted && twig.is_none() && out.rows.len() < 65535 { row(&l.line, l.from, &loads[i], under, g) } else { None };
            let thick = built.is_some() || b.dead[i] || l.line.at(l.from).1 * 10.0 > len;
            let l = &mut out.limbs[i];
            (l.on, l.way, l.twig, l.depth, l.tune) = ((on, g), way, twig, depth, tune);
            if let Some(mut r) = made {
                if trunk {
                    let line = conifer_line(2.0 * l.line.at(l.from.max(1.3f32.min(0.25 * len))).1, out.height);
                    l.tune = Some((line / r.frequency, line));
                    r.frequency = line;
                } else if let Some((k, line)) = tune {
                    r.frequency = (r.frequency * k).clamp(line, (2.0 * line).min(HERTZ[1]));
                }
                let id = out.rows.len() as u32;
                (l.row, l.depth) = (Some(id), depth + 1);
                if depth == 0 {
                    l.on = (id, 0.0);
                }
                out.rows.push(r);
            } else if depth > 0 {
                l.slope = if thick { 0.0 } else { 1.0 };
                l.twig = twig.or((!thick).then_some(i));
                if let Some(t) = l.twig {
                    reach[t] = reach[t].max(l.way + l.slope * len);
                }
            }
        }
        for k in 0..o.len() {
            let (scale, r) = (scale(k), part(k).reach * scale(k));
            out.stroke = out.stroke.max(LEAF_STROKE * part(k).leaf * scale.max(1.0));
            let still = Placed { scale, turn: o.orientation[k], ..Default::default() };
            let l = seats[k].filter(|_| !axis_only).map(|(h, (s, _))| (&out.limbs[h], held(&out.limbs, h, s, o.position[k])));
            if on_limb(k).2 != Hold::Twig {
                let own = seats[k].filter(|_| on_limb(k).2 == Hold::Limb).and_then(|(h, _)| out.limbs[h].row);
                let (row, g) = own.map_or_else(|| l.filter(|(l, _)| l.depth > 0).map_or((0, 0.0), |(_, h)| (h.0, h.1)), |row| (row, 0.0));
                out.placed.push(Placed { row, g: snap(g), ..still });
                continue;
            }
            if let Some(stem) = &part(k).stem {
                let m = o.matrix(k);
                let pts: Vec<Vec3> = stem.line.iter().map(|p| m.transform_point3(*p)).collect();
                let rad: Vec<f32> = stem.radius.iter().map(|r| r * scale).collect();
                let line = Line::through(&pts, &rad);
                let all = stem.leaves.iter().sum::<f32>().max(1e-9);
                let even = 1.0 / STATIONS as f32;
                let share = |i: usize| {
                    if stem.leaves.is_empty() {
                        (i as f32 / (STATIONS - 1) as f32, even)
                    } else {
                        (i as f32 / (stem.leaves.len() - 1).max(1) as f32, stem.leaves[i] / all)
                    }
                };
                let count = if stem.leaves.is_empty() { STATIONS } else { stem.leaves.len() };
                let area = part(k).leaves * scale * scale;
                let load: Vec<Load> = (0..count)
                    .map(share)
                    .map(|(t, f)| Load { s: line.arc_at(t), leaves: area * f, wood: 0.0, mass: area * LEAF_MASS * f })
                    .collect();
                let (under, g, tune) = match l {
                    Some((l, (row, g, _))) if !ground[k] && l.depth > 0 && l.depth < 4 && l.twig.is_none() => (row as i32, g, l.tune),
                    _ => (STEM, 0.0, None),
                };
                // A stem too thick to bend stands stiff: its vertices already count on a row of their own.
                let stiff =
                    || Row { foot: line.pts[0], parent: under, on_parent: g, length: line.total(), frequency: 1.0, ..Default::default() };
                let mut r = row(&line, 0.0, &load, under, g).unwrap_or_else(stiff);
                if stem.fan {
                    // Every point turns about the foot.
                    (r.q, r.misfit) = ([Vec3::ZERO; 3], 0.0);
                }
                if let Some((k, line)) = tune {
                    r.frequency = (r.frequency * k).clamp(line, (2.0 * line).min(HERTZ[1]));
                }
                out.placed.push(Placed { row: out.rows.len() as u32, ..still });
                out.rows.push(r);
                continue;
            }
            out.placed.push(match l {
                Some((l, (row, g, way))) if l.depth > 0 => {
                    let (foot, gain) = match l.twig {
                        Some(t) => {
                            reach[t] = reach[t].max(way + r);
                            (way, r)
                        }
                        // What stands on the ground itself does not rock.
                        None if g == 0.0 && out.rows[row as usize].parent < 0 => (0.0, 0.0),
                        None => (0.0, r * per_metre(r, o.position[k].distance(out.rows[row as usize].at(g)))),
                    };
                    Placed { row, g: snap(g), foot, gain, ..still }
                }
                _ => still,
            });
        }
        // Distances become shares now that each twig's farthest point is known.
        let share: Vec<f32> = (0..n)
            .map(|i| match &out.limbs[i] {
                l if l.twig == Some(i) => per_metre(reach[i], l.line.at(l.from).0.distance(out.rows[l.on.0 as usize].at(l.on.1))),
                _ => 0.0,
            })
            .collect();
        for l in &mut out.limbs {
            let k = l.twig.map_or(0.0, |t| share[t]);
            (l.way, l.slope) = (l.way * k, l.slope * k);
        }
        for (k, seat) in seats.iter().enumerate() {
            if let Some(t) = seat.and_then(|(h, _)| out.limbs[h].twig).filter(|_| part(k).stem.is_none() && on_limb(k).2 == Hold::Twig) {
                out.placed[k].foot *= share[t];
                out.placed[k].gain *= share[t];
            }
        }
        // A plant that would not move by a pixel at full size stands still, so nobody pays for it. The long leaves of a stout one
        // built from parts flutter all the same.
        let seen = |metres: f32| metres * 1080.0 >= out.height;
        let flutters = built.is_some() && seen(out.stroke);
        if flutters && out.rows.is_empty() {
            out.rows.push(Row { parent: STEM, frequency: 1.0, ..Default::default() });
        }
        if !flutters && !out.rows.iter().any(|r| seen(r.shift(FRESH))) {
            return out.stilled();
        }
        let weight = |k: usize| (o.matrix(k).transform_point3(part(k).middle).y, part(k).leaves.max(1e-9) * scale(k).powi(2));
        out.profile = profile(&out, weight);
        out
    }

    /// The same plant, never moved by the wind.
    pub fn stilled(&self) -> Self {
        Self {
            height: self.height,
            placed: self.placed.iter().map(|p| Placed { scale: p.scale, turn: p.turn, ..Default::default() }).collect(),
            ..Default::default()
        }
    }

    pub fn is_still(&self) -> bool {
        self.rows.is_empty()
    }

    /// Where something is held once the plant is drawn at `size`: limbs that rest by then hand it on to what carries them.
    pub fn holder(&self, mut row: u32, mut g: f32, size: f32) -> (u32, f32) {
        while let Some(r) = self.rows.get(row as usize).filter(|r| r.parent >= 0 && own_share(size, r.reach() / self.height) == 0.0) {
            (row, g) = (r.parent as u32, r.on_parent);
        }
        (row, g)
    }

    /// The longest share of a row that may move as one piece, or in a straight line, and stay within `metres` of the real arc.
    pub fn span(&self, row: u32, metres: f32) -> f32 {
        self.rows.get(row as usize).map_or(1.0, |r| arc_span(r.limit() * r.length, metres))
    }

    /// Bark of a branch at the position `t` of `BranchTable::sample`. Inside its parent's bark a branch has the parent's address.
    pub fn wood(&self, branch: BranchId, t: f32) -> Address {
        let Some(l) = self.limbs.get(branch.0 as usize) else { return Address::STILL };
        let s = l.line.arc_at(t);
        let (row, g, twig) = held(&self.limbs, branch.0 as usize, s, l.line.at(s).0);
        Address::new(row, g, twig)
    }

    /// The centre line of a limb from where it leaves what bears it, evenly spaced, if it has a row of its own.
    pub fn line(&self, branch: BranchId) -> Option<Vec<Vec3>> {
        const POINTS: usize = 33;
        let l = self.limbs.get(branch.0 as usize).filter(|l| l.row.is_some())?;
        Some((0..POINTS).map(|i| l.line.at(l.from + l.length() * i as f32 / (POINTS - 1) as f32).0).collect())
    }

    /// A body that is not swept along its branch, such as a cactus: held where the branch comes nearest.
    /// Only for straight branches; on a crooked one neighbours may be held far apart.
    pub fn body(&self, branch: BranchId, p: Vec3) -> Address {
        let Some(l) = self.limbs.get(branch.0 as usize) else { return Address::STILL };
        let (row, g, twig) = held(&self.limbs, branch.0 as usize, l.line.nearest(p), p);
        Address::new(row, g, twig)
    }

    pub fn organ(&self, instance: usize) -> Placed {
        self.placed.get(instance).copied().unwrap_or_default()
    }

    /// What a leaf vertex stores that moves by `metres` at most.
    pub fn stroke_share(&self, metres: f32) -> f32 {
        if self.stroke > 0.0 { (metres / self.stroke).min(1.0) } else { 0.0 }
    }

    /// The block a shader reads: three vec4 of header, then four a row. A still plant has one row that never moves, so
    /// shaders need no special case.
    pub fn block(&self) -> Vec<Vec4> {
        let twig = if self.is_still() { 0.0 } else { TWIG_TURN };
        let still = [Row { parent: STEM, ..Default::default() }];
        let rows = if self.is_still() { &still[..] } else { &self.rows };
        let p = &self.profile;
        let mut out =
            vec![Vec4::new(self.height, self.stroke, twig, rows.len() as f32), Vec4::from_slice(&p[..4]), Vec4::from_slice(&p[4..])];
        for r in rows {
            out.extend([
                r.foot.extend(r.compliance),
                r.q[0].extend(r.frequency),
                r.q[1].extend(r.parent as f32),
                r.q[2].extend(r.on_parent),
            ]);
        }
        out
    }

    /// The same as a list of numbers, for the manifest and the scene files.
    pub fn flat(&self) -> Vec<f32> {
        self.block().iter().flat_map(|v| v.to_array()).collect()
    }
}

/// Centre lines, and where each leaves its parent's bark.
fn limbs(b: &BranchTable) -> Vec<Limb> {
    let mut out: Vec<Limb> = Vec::with_capacity(b.len());
    for i in 0..b.len() {
        let id = BranchId(i as u32);
        let line = Line::through(b.points(id), b.radii(id));
        let parent = b.parent[i].map(|p| p.0 as usize).filter(|&p| p < i);
        let (out_at, from, beside) = match parent {
            Some(p) => {
                let (on, s) = (&out[p].line, out[p].line.arc_at(b.parent_t[i]));
                let bare = line.first(|x| on.above_bark(x));
                // In the crotch, bark fills the gap between the two. A limb swings from where it is clear of that too.
                let r = line.at(bare).1;
                let sculpted = b.role[p] == BranchRole::Trunk && b.role[i] == BranchRole::Bough;
                let web = if sculpted { 0.5 * (1.75 * r + 0.13 * on.at(s).1).clamp(0.09, 0.24) } else { 0.2 * r };
                let from = line.first(|x| on.above_bark(x) - r - web).clamp(bare, bare.max(0.3 * line.total()));
                let (x, r) = line.at(from);
                let near = on.near(x).filter(|n| (n.0 - s).abs() <= from + 2.0 * r).min_by(|a, b| a.1.total_cmp(&b.1));
                (bare, from, near.map_or(s, |n| n.0))
            }
            // A trunk stands still up to where its buttresses leave it, because they do.
            None => {
                let roots = (0..b.len()).filter(|&r| b.role[r] == BranchRole::Root && b.parent[r] == Some(id));
                let top = roots.filter_map(|r| b.points(BranchId(r as u32)).first()).map(|p| p.y).fold(0.0, f32::max);
                {
                    let from = line.first(|x| x.y - top).min(0.25 * line.total());
                    (from, from, 0.0)
                }
            }
        };
        out.push(Limb { line, parent, out: out_at, from, beside, ..Default::default() });
    }
    out
}

/// Sway frequency of a tree from its diameter and height in metres (Moore & Maguire 2004, coefficients quoted second-hand).
fn conifer_line(diameter: f32, height: f32) -> f32 {
    (0.0948 + 3.4317 * diameter * 100.0 / (height * height).max(1e-6)).clamp(HERTZ[0], HERTZ[1])
}

fn profile(t: &WindTable, weight: impl Fn(usize) -> (f32, f32)) -> [f32; 8] {
    let mut band = [Vec2::ZERO; 8];
    for (k, p) in t.placed.iter().enumerate() {
        let (mut row, mut g) = (p.row as i32, p.g);
        while row >= 0 && t.rows[row as usize].parent >= 0 {
            (g, row) = (t.rows[row as usize].on_parent, t.rows[row as usize].parent);
        }
        if row >= 0 && t.rows[row as usize].parent == TRUNK {
            let (y, w) = weight(k);
            band[((y / t.height * 8.0).max(0.0) as usize).min(7)] += Vec2::new(g * w, w);
        }
    }
    // Heights without foliage lie between their neighbours.
    let known: Vec<(usize, f32)> = (0..8).filter(|&k| band[k].y > 0.0).map(|k| (k, band[k].x / band[k].y)).collect();
    std::array::from_fn(|k| {
        let above = known.iter().find(|b| b.0 >= k);
        match (known.iter().rev().find(|b| b.0 <= k), above) {
            (Some(a), Some(b)) if a.0 < b.0 => a.1 + (b.1 - a.1) * (k - a.0) as f32 / (b.0 - a.0) as f32,
            (Some(a), _) | (None, Some(a)) => a.1,
            // A bare trunk: its own height.
            (None, None) if t.rows.first().is_some_and(|r| r.parent == TRUNK) => (k as f32 + 0.5) / 8.0,
            _ => 0.0,
        }
    })
}

/// The wind at one plant. Everything is in the plant's own space.
#[derive(Clone, Copy, Debug)]
pub struct Wind {
    /// Horizontal unit vector.
    pub dir: Vec3,
    /// Metres per second, averaged over some minutes.
    pub speed: f32,
    /// Seconds until the gust reaches this plant.
    pub delay: f32,
    /// Seconds, wrapped at 1024.
    pub time: f32,
    /// The plant's height as a share of the screen's.
    pub size: f32,
    pub gain: f32,
    pub seed: u32,
}

impl Default for Wind {
    fn default() -> Self {
        Self { dir: Vec3::X, speed: FRESH, delay: 0.0, time: 0.0, size: 1.0, gain: GAIN, seed: 1 }
    }
}

/// How hard the wind pushes: with the square of its speed at first, in line with it in a storm.
pub fn force(speed: f32) -> f32 {
    speed * speed / (1.0 + speed / 5.0)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    pub pos: Vec3,
    pub nrm: Vec3,
    pub tan: Vec3,
}

/// One moment: the plant's block, the wind, and how far each row's tip has turned.
#[derive(Clone, Debug)]
pub struct Pose<'a> {
    pub rows: &'a [Vec4],
    pub wind: Wind,
    pub tips: Vec<Vec3>,
}

impl<'a> Pose<'a> {
    pub fn new(rows: &'a [Vec4], wind: Wind) -> Self {
        Self { rows, wind, tips: (0..rows[0].w as u32).map(|r| sway(rows, r, &wind)).collect() }
    }

    /// Every row that can move at its limit, some with `wind.dir` and some against it.
    pub fn at_limit(rows: &'a [Vec4], wind: Wind) -> Self {
        let tip = |r: u32| {
            let at = 3 + 4 * r as usize;
            let mut way = if hash(wind.seed, r + 1) < 0.5 { -1.0 } else { 1.0 };
            if rows[at + 2].w < -1.5 {
                way = 1.0 + (way - 1.0) * own_time(wind.size);
            }
            let most = if rows[at + 2].w == TRUNK as f32 { TRUNK_LIMIT } else { LIMB_LIMIT };
            let most = most * way.abs().min(1.0) * share(rows, at, wind.size);
            if rows[at].w > 0.0 { axis(rows, at).cross(wind.dir * way).try_normalize().unwrap_or_default() * most } else { Vec3::ZERO }
        };
        Self { rows, wind, tips: (0..rows[0].w as u32).map(tip).collect() }
    }
}

pub fn hash(a: u32, b: u32) -> f32 {
    let s = a.wrapping_mul(1664525).wrapping_add(b).wrapping_mul(747796405).wrapping_add(2891336453);
    let w = ((s >> ((s >> 28) + 4)) ^ s).wrapping_mul(277803737);
    (((w >> 22) ^ w) >> 8) as f32 / 16777216.0
}

/// A sine whose rate is a whole number of turns per 1024 s, so wrapping the clock does not show.
pub fn osc(rate: f32, t: f32, phase: f32) -> f32 {
    let turns = (rate * 1024.0).round_ties_even() / 1024.0 * t;
    (TAU * (turns - turns.floor() + phase)).sin()
}

/// Rotates `v` by the rotation vector `w`. Exact rotation for any `w`; the angle is right to third order.
pub fn turn(v: Vec3, w: Vec3) -> Vec3 {
    let h = 0.5 * w * (1.0 + w.dot(w) / 12.0);
    let c = h.cross(v);
    v + 2.0 / (1.0 + h.dot(h)) * (c + h.cross(c))
}

pub fn smoothstep(lo: f32, hi: f32, x: f32) -> f32 {
    let t = ((x - lo) / (hi - lo)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

pub fn limb_share(size: f32) -> f32 {
    smoothstep(0.06, 0.12, size)
}

/// A limb that is `length` of the plant's height long. One that is only a few pixels long rests on what carries it, so that coarse
/// levels can draw it and its neighbours as one.
pub fn own_share(size: f32, length: f32) -> f32 {
    smoothstep(0.01, 0.02, size * length)
}

/// How much of its own motion a row keeps at this size.
fn share(rows: &[Vec4], at: usize, size: f32) -> f32 {
    let parent = rows[at + 2].w;
    let length = (2.0 * rows[at + 1].truncate() + 3.0 * rows[at + 2].truncate() + 4.0 * rows[at + 3].truncate()).length();
    if parent > -1.5 && parent < -0.5 {
        1.0
    } else if parent < 0.0 || length == 0.0 {
        limb_share(size)
    } else {
        limb_share(size) * own_share(size, length / rows[0].x)
    }
}

/// Fronds and shoots sway each in their own time, until the plant is so small that one card stands for several of them.
pub fn own_time(size: f32) -> f32 {
    smoothstep(0.25, 0.5, size)
}

/// Direction from a row's foot to its tip.
fn axis(rows: &[Vec4], at: usize) -> Vec3 {
    let (r1, r2, r3) = (rows[at + 1], rows[at + 2], rows[at + 3]);
    (2.0 * r1.truncate() + 3.0 * r2.truncate() + 4.0 * r3.truncate() + Vec3::new(0.0, 1e-6, 0.0)).normalize()
}

/// Rotation vector of a row's tip.
pub fn sway(rows: &[Vec4], row: u32, w: &Wind) -> Vec3 {
    let at = 3 + 4 * row as usize;
    let (r0, r1, r2) = (rows[at], rows[at + 1], rows[at + 2]);
    let trunk = r2.w > -1.5 && r2.w < -0.5;
    let share = share(rows, at, w.size);
    let axis = axis(rows, at);
    let lean = w.gain * r0.w * w.speed * w.speed / (1.0 + w.speed / 5.0);
    let t = w.time - w.delay;
    let own = hash(w.seed, 0);
    let gust = 0.5 + 0.3 * osc(0.084, t, own) + 0.2 * osc(0.202, t, 2.0 * own + 0.27);
    let beat = |rate: f32, ph: f32| {
        let along = 0.6 * osc(rate, w.time, ph) + 0.4 * osc(1.37 * rate, w.time, 2.1 * ph);
        Vec3::new(along, osc(0.91 * rate, w.time, 3.7 * ph), osc(1.13 * rate, w.time, 5.3 * ph))
    };
    let mut b = beat(r1.w, hash(w.seed, row.wrapping_add(1)));
    if r2.w < -1.5 {
        b = beat(rows[4].w, own).lerp(b, own_time(w.size));
    }
    let (along, across, bob) = (b.x, b.y, b.z);
    let side = Vec3::new(-w.dir.z, 0.0, w.dir.x);
    let push = w.dir * (0.4 + 0.6 * gust + 0.5 * gust * along) + side * (0.35 * gust * across) + Vec3::new(0.0, 0.35 * gust * bob, 0.0);
    let v = axis.cross(push) * lean;
    let most = if trunk { TRUNK_LIMIT } else { LIMB_LIMIT };
    v / (1.0 + v.dot(v) / (most * most)).sqrt() * share
}

pub fn carry(p: Point, row: u32, g: f32, pose: &Pose) -> Point {
    let at = 3 + 4 * row as usize;
    let r = &pose.rows[at..at + 4];
    let q = r[0].truncate() + g * (r[1].truncate() + g * (r[2].truncate() + g * r[3].truncate()));
    let w = g * pose.tips[row as usize];
    Point { pos: q + turn(p.pos - q, w), nrm: turn(p.nrm, w), tan: turn(p.tan, w) }
}

/// Moves a vertex. `[carry, fine]` are [`Address::attributes`].
pub fn move_point(p: Point, [at, fine]: [Vec2; 2], pose: &Pose) -> Point {
    let (rows, w) = (pose.rows, &pose.wind);
    let mut p = p;
    let head = rows[0];
    let height01 = p.pos.y / head.x;
    let mut row = (at.x * 65535.0).round_ties_even() as i32;
    let mut g = at.y;
    let gale = (w.speed / 9.0).clamp(0.0, 1.0);

    // Leaf: across its blade, so its outline hardly changes length. Never more than 0.4 px once the plant is small.
    let bits = (fine.y * 65535.0).round_ties_even() as u32;
    let id = (row as u32).wrapping_mul(4096).wrapping_add((g * 4095.0) as u32);
    let beat = hash(id, bits >> 10);
    let cap = 0.4 * head.x / (1080.0 * w.size.max(0.01));
    let full = (bits & 1023) as f32 / 1023.0 * head.y * gale;
    let low = full.min(cap);
    let stroke = low + (full - low) * smoothstep(0.5, 0.75, w.size);
    p.pos += across(bits >> 10) * (stroke * osc(3.0 + 3.0 * beat, w.time, beat + hash(w.seed, 77)));

    // Twig: turns about the point of the limb that carries it.
    let twig = fine.x * head.z * gale * smoothstep(0.5, 0.75, w.size);
    if twig > 0.0 {
        let r = &rows[3 + 4 * row as usize..];
        let c = r[0].truncate() + g * (2.0 * r[1].truncate() + g * (3.0 * r[2].truncate() + g * 4.0 * r[3].truncate()));
        let a = osc(1.6 + 0.8 * hash(id, 1), w.time, hash(id, w.seed));
        let b = osc(1.3 + 0.8 * hash(id, 2), w.time, hash(id, w.seed.wrapping_add(1)));
        let v = twig * 0.4 * Vec3::new(a * w.dir.z, 0.5 * (a + b), b - a * w.dir.x);
        p = Point { pos: c + turn(p.pos - c, v), nrm: turn(p.nrm, v), tan: turn(p.tan, v) };
    }
    // Limb, then what carries the limb, then the trunk. The smaller the plant, the more its trunk moves everything at one height alike,
    // as the impostor does.
    let near = limb_share(w.size);
    for _ in 0..4 {
        if row < 0 {
            break;
        }
        if near < 1.0 && rows[5 + 4 * row as usize].w == TRUNK as f32 {
            let far = far_share(rows, height01);
            g = far + (g - far) * near;
        }
        p = carry(p, row as u32, g, pose);
        let at = 3 + 4 * row as usize;
        g = rows[at + 3].w;
        row = rows[at + 2].w.round_ties_even() as i32;
    }
    p
}

/// Where on the trunk hangs what is seen at this height, on average.
fn far_share(rows: &[Vec4], height01: f32) -> f32 {
    let x = (height01 * 8.0 - 0.5).clamp(0.0, 7.0);
    let k = (x as usize).min(6);
    let lo = rows[1 + k / 4][k % 4];
    let hi = rows[1 + (k + 1) / 4][(k + 1) % 4];
    // Nothing at the foot moves, whatever the profile says there.
    (lo + (hi - lo) * (x - k as f32)) * smoothstep(0.0, 0.06, height01)
}

/// The impostor and any other far stand-in. `height01` is the height above the ground as a share of the plant's.
pub fn move_far(pos: Vec3, height01: f32, pose: &Pose) -> Vec3 {
    if pose.rows[5].w < -1.5 {
        return pos;
    }
    carry(Point { pos, nrm: Vec3::Y, tan: Vec3::X }, 0, far_share(pose.rows, height01), pose).pos
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{BoneId, LineageId, LineageRng, ProtoId};
    use glam::Quat;

    fn grow(g: &mut PlantGraph, on: Option<(BranchId, f32)>, order: u8, role: BranchRole, pts: &[Vec3], r: [f32; 2]) -> BranchId {
        let n = pts.len();
        let rad: Vec<f32> = (0..n).map(|i| r[0] + (r[1] - r[0]) * i as f32 / (n - 1) as f32).collect();
        g.branches.push_branch(
            LineageId(0),
            on.map(|o| o.0),
            on.map_or(0.0, |o| o.1),
            order,
            role,
            1.0,
            1.0,
            1.0,
            pts,
            &rad,
            &vec![Vec3::Y; n],
        )
    }

    fn hang(g: &mut PlantGraph, proto: u16, on: BranchId, t: f32, at: Vec3, turn: Quat, scale: f32) {
        g.organs.push(LineageId(0), ProtoId(proto), on, t, at, turn, Vec3::splat(scale), 1.0, 0.5, 0.0, 1.0, BoneId::INVALID);
    }

    fn crook(at: Vec3, dir: Vec3, len: f32, n: usize, amp: f32, up: f32, rng: &mut LineageRng) -> Vec<Vec3> {
        let (mut p, mut d) = (at, dir.normalize());
        let mut out = vec![p];
        for _ in 0..n {
            let wander = Vec3::new(rng.normal_approx(), rng.normal_approx(), rng.normal_approx()) * amp;
            d = (d + wander + Vec3::Y * up).normalize();
            p += d * (len / n as f32);
            out.push(p);
        }
        out
    }

    fn straight(from: Vec3, to: Vec3, n: usize) -> Vec<Vec3> {
        (0..=n).map(|i| from.lerp(to, i as f32 / n as f32)).collect()
    }

    /// The invented 12 m tree that section 4 of the plan was measured on: 14 limbs with 4 side branches each. Its random
    /// numbers were others, so its limbs are too. The plan's script put 60 m² of leaves on each of 8 stations, 480 in all.
    fn tree(seed: u64, leaves: f32) -> (PlantGraph, Vec<Part>) {
        let (mut g, mut rng) = (PlantGraph::default(), LineageRng::new(seed));
        let up = crook(Vec3::ZERO, Vec3::Y, 9.6, 10, 0.06, 0.15, &mut rng);
        let trunk = grow(&mut g, None, 0, BranchRole::Trunk, &up, [0.30, 0.07]);
        for i in 0..14 {
            let k = 0.25 + 0.72 * i as f32 / 13.0;
            let (at, _, r) = g.branches.sample(trunk, k);
            let a = i as f32 * 2.4;
            let len = 4.6 * (1.0 - k * 0.55) * rng.range(0.8, 1.15);
            let pts = crook(at, Vec3::new(a.cos(), 0.45, a.sin()), len, 9, 0.18, 0.03, &mut rng);
            let limb = grow(&mut g, Some((trunk, k)), 1, BranchRole::Bough, &pts, [r * 0.5, 0.012]);
            let dir = (pts[9] - pts[0]).normalize();
            for j in 0..4 {
                let u = 0.3 + 0.18 * j as f32;
                let (at, _, r) = g.branches.sample(limb, u);
                let wander = Vec3::new(rng.normal_approx(), rng.normal_approx(), rng.normal_approx()) * 0.7;
                let pts = crook(at, dir + wander, len * 0.4 * rng.range(0.7, 1.2), 7, 0.2, 0.05, &mut rng);
                let sub = grow(&mut g, Some((limb, u)), 2, BranchRole::Branch, &pts, [r * 0.55, 0.005]);
                for m in 0..8 {
                    let t = 0.2 + 0.1 * m as f32;
                    let (at, _, _) = g.branches.sample(sub, t);
                    hang(&mut g, 0, sub, t, at, Quat::from_rotation_arc(Vec3::Y, rng.unit_vec3()), rng.range(0.8, 1.2));
                }
            }
        }
        let root = straight(Vec3::new(0.2, 0.5, 0.0), Vec3::new(0.9, -0.3, 0.0), 4);
        grow(&mut g, Some((trunk, 0.0)), 1, BranchRole::Root, &root, [0.1, 0.05]);
        g.recompute_bounds();
        (g, vec![Part { leaves, mass: 0.8 * leaves, wood: 0.01, reach: 0.4, leaf: 0.12, middle: Vec3::Y * 0.2, stem: None }])
    }

    type Ring = Vec<(Vec3, Address)>;

    /// The bark of a branch as a plain tube.
    fn tube(g: &PlantGraph, w: &WindTable, b: BranchId, rings: usize) -> Vec<Ring> {
        let ring = |i: usize| {
            let t = i as f32 / (rings - 1) as f32;
            let (p, d, r) = g.branches.sample(b, t);
            let u = d.cross(Vec3::new(0.3, 0.2, 0.9)).normalize();
            let v = d.cross(u);
            (0..=8).map(|k| k as f32 * TAU / 8.0).map(|a| (p + (u * a.cos() + v * a.sin()) * r, w.wood(b, t))).collect()
        };
        (0..rings).map(ring).collect()
    }

    fn moved(p: Vec3, a: Address, pose: &Pose) -> Vec3 {
        move_point(Point { pos: p, nrm: Vec3::Y, tan: Vec3::X }, a.attributes(), pose).pos
    }

    fn stretch(skin: &[Ring], pose: &Pose) -> f32 {
        let now: Vec<Vec<Vec3>> = skin.iter().map(|r| r.iter().map(|v| moved(v.0, v.1, pose)).collect()).collect();
        let mut worst = 0.0f32;
        for i in 0..skin.len() {
            for k in 0..skin[i].len() {
                for (j, l) in [(i + 1, k), (i, k + 1), (i + 1, k + 1)] {
                    if j < skin.len() && l < skin[j].len() {
                        let rest = skin[i][k].0.distance(skin[j][l].0);
                        if rest > 1e-3 {
                            worst = worst.max((now[i][k].distance(now[j][l]) / rest - 1.0).abs());
                        }
                    }
                }
            }
        }
        worst
    }

    /// Gap that opens between a branch's foot, where it leaves its parent's bark, and that bark.
    fn gap(g: &PlantGraph, w: &WindTable, b: BranchId, pose: &Pose) -> f32 {
        let p = g.branches.parent[b.0 as usize].unwrap();
        let l = &w.limbs[b.0 as usize];
        let steps = (l.line.arc.len() - 1) as f32;
        let leaves = l.out;
        let out = (0..l.line.arc.len()).find(|&i| l.line.arc[i] > leaves).map_or(1.0, |i| i as f32 / steps);
        let (at, d, r) = g.branches.sample(b, out);
        let u = d.any_orthonormal_vector();
        (0..8).map(|k| k as f32 * TAU / 8.0).fold(0.0, |worst: f32, a| {
            let x = at + Quat::from_axis_angle(d, a) * u * r - d * (l.line.arc_at(out) - leaves);
            worst.max(moved(x, w.body(b, x), pose).distance(moved(x, w.body(p, x), pose)))
        })
    }

    fn moments(speed: f32) -> impl Iterator<Item = Wind> {
        (0..50).map(move |i| Wind { dir: Vec3::new(0.8, 0.0, 0.6), speed, time: i as f32 * 0.1, seed: 37, ..Default::default() })
    }

    fn storms() -> impl Iterator<Item = Wind> {
        (0..24).map(|i| Wind {
            dir: Quat::from_rotation_y(i as f32 * TAU / 24.0) * Vec3::X,
            seed: i,
            time: i as f32,
            speed: 19.0,
            ..Default::default()
        })
    }

    #[test]
    fn wind_numbers_of_the_plans_tree() {
        let (g, parts) = tree(3, 480.0 / 448.0);
        let w = WindTable::new(&g, &parts);
        let f = |lo: usize, hi: usize| w.rows[lo..hi].iter().fold((f32::MAX, 0.0f32), |a, r| (a.0.min(r.frequency), a.1.max(r.frequency)));
        let stray = w.rows.iter().map(|r| r.misfit / r.length).fold(0.0, f32::max);
        println!(
            "{} rows of {} branches, trunk {:.2} Hz, others {:?} Hz, misfit {:.1}%",
            w.rows.len(),
            g.branches.len(),
            w.rows[0].frequency,
            f(1, w.rows.len()),
            stray * 100.0
        );
        println!(
            "wood alone: trunk {:.2} Hz, profile {:.2?}",
            {
                let l = &w.limbs[0];
                w.rows[0].frequency / l.tune.unwrap().0
            },
            w.profile
        );
        let first: Vec<usize> = (0..w.rows.len()).filter(|&i| w.rows[i].parent == 0).collect();
        let block = w.block();
        let bark: Vec<_> = (0..g.branches.len() as u32 - 1).map(|b| tube(&g, &w, BranchId(b), 33)).collect();
        let kids: Vec<u32> = (1..g.branches.len() as u32 - 1).collect();
        let tip = |b: usize, pose: &Pose| {
            let v = bark[b][32][0];
            moved(v.0, v.1, pose).distance(v.0)
        };
        let check = |name: &str, poses: Vec<Pose>| {
            let mut m = [0.0f32; 7];
            for pose in &poses {
                m[0] = bark.iter().map(|s| stretch(s, pose)).fold(m[0], f32::max);
                m[1] = kids.iter().map(|&b| gap(&g, &w, BranchId(b), pose)).fold(m[1], f32::max);
                m[2] = m[2].max(tip(0, pose));
                m[3] = kids.iter().filter(|&&b| g.branches.order[b as usize] == 1).map(|&b| tip(b as usize, pose)).fold(m[3], f32::max);
                m[4] = m[4].max(pose.tips[0].length());
                m[5] = first.iter().map(|&r| pose.tips[r].length()).fold(m[5], f32::max);
                m[6] = pose.tips[1..].iter().map(|t| t.length()).fold(m[6], f32::max);
            }
            println!(
                "{name}: stretch {:.2}%, gap {:.3} mm, trunk tip {:.0} mm, limb tips {:.0} mm, turn trunk {:.3} limb {:.3} any {:.3}",
                m[0] * 100.0,
                m[1] * 1e3,
                m[2] * 1e3,
                m[3] * 1e3,
                m[4],
                m[5],
                m[6]
            );
            assert!(m[0] < 0.05 && m[1] < 1e-3, "{name}");
        };
        for speed in [2.5, 9.0, 19.0] {
            check(&format!("{speed} m/s"), moments(speed).map(|m| Pose::new(&block, m)).collect());
        }
        check("limit", storms().map(|m| Pose::at_limit(&block, m)).collect());
        assert!(w.rows.len() > 50 && w.rows[0].parent == TRUNK && w.rows[1..].iter().all(|r| r.parent >= 0));
        assert!((1.2..1.6).contains(&w.rows[0].frequency) && f(1, w.rows.len()).1 <= 2.0 * w.rows[0].frequency + 1e-4);
    }

    #[test]
    fn wind_stays_within_limits_on_other_trees() {
        for seed in 10..22 {
            let (g, parts) = tree(seed, 0.13);
            let w = WindTable::new(&g, &parts);
            let block = w.block();
            let bark: Vec<_> = (0..g.branches.len() as u32 - 1).map(|b| tube(&g, &w, BranchId(b), 25)).collect();
            let (mut s, mut j) = (0.0f32, 0.0f32);
            for m in storms().step_by(3) {
                let pose = Pose::at_limit(&block, m);
                s = bark.iter().map(|b| stretch(b, &pose)).fold(s, f32::max);
                j = (1..bark.len()).map(|b| gap(&g, &w, BranchId(b as u32), &pose)).fold(j, f32::max);
            }
            let bare = w.limbs.iter().zip(&g.branches.order).filter(|(l, o)| **o == 1 && l.row.is_none()).count() - 1;
            println!(
                "tree {seed}: {} rows, {bare} of 14 limbs without, at the limit {:.2}% and {:.3} mm",
                w.rows.len(),
                s * 100.0,
                j * 1e3
            );
            assert!(s < 0.05 && j < 1e-3, "tree {seed}: {s} {j}");
        }
    }

    #[test]
    fn wind_leaves_roots_still_and_a_flipped_g_does_not() {
        let (g, parts) = tree(5, 0.13);
        let w = WindTable::new(&g, &parts);
        let block = w.block();
        let root = BranchId(g.branches.len() as u32 - 1);
        let feet: Vec<(Vec3, Address)> =
            tube(&g, &w, root, 9).into_iter().chain(tube(&g, &w, BranchId(0), 65).into_iter().take(2)).flatten().collect();
        let shift = |flip: bool| {
            storms().map(|m| Pose::at_limit(&block, m)).chain(moments(19.0).map(|m| Pose::new(&block, m))).fold(0.0f32, |s, pose| {
                feet.iter()
                    .fold(s, |s, (p, a)| s.max(moved(*p, Address { g: if flip { 1.0 - a.g } else { a.g }, ..*a }, &pose).distance(*p)))
            })
        };
        println!("roots {:.4} mm, flipped {:.1} mm", shift(false) * 1e3, shift(true) * 1e3);
        assert!(shift(false) < 1e-6);
        assert!(shift(true) > 1e-3);
    }

    /// An upright trunk and one level limb.
    fn two() -> (PlantGraph, WindTable) {
        let mut g = PlantGraph::default();
        let trunk = grow(&mut g, None, 0, BranchRole::Trunk, &straight(Vec3::ZERO, Vec3::Y * 8.0, 8), [0.12, 0.05]);
        let limb =
            grow(&mut g, Some((trunk, 0.625)), 1, BranchRole::Bough, &straight(Vec3::Y * 5.0, Vec3::new(3.0, 5.6, 0.0), 6), [0.04, 0.01]);
        for t in [0.5, 0.75, 1.0] {
            let at = g.branches.sample(limb, t).0;
            hang(&mut g, 0, limb, t, at, Quat::IDENTITY, 1.0);
        }
        g.recompute_bounds();
        let w = WindTable::new(&g, &[Part { leaves: 3.0, mass: 1.0, reach: 0.5, leaf: 0.1, ..Default::default() }]);
        (g, w)
    }

    #[test]
    fn wind_opens_no_gap_and_the_parent_carries_the_child_whole() {
        let (g, w) = two();
        let block = w.block();
        assert_eq!((w.rows.len(), w.rows[1].parent), (2, 0));
        let worst = storms().map(|m| gap(&g, &w, BranchId(1), &Pose::at_limit(&block, m))).fold(0.0, f32::max);
        println!("two limbs at the limit: gap {:.3} mm", worst * 1e3);
        assert!(worst < 1e-3);
        for m in storms() {
            // With its own turn taken away the limb moves as one body, exactly as the wood it stands on.
            let mut pose = Pose::at_limit(&block, m);
            pose.tips[1] = Vec3::ZERO;
            let foot = Address::new(0, w.rows[1].on_parent, 0.0);
            for (p, a) in tube(&g, &w, BranchId(1), 9).into_iter().flatten().filter(|(_, a)| a.row == 1) {
                assert!(moved(p, a, &pose).distance(moved(p, foot, &pose)) < 5e-5);
            }
            assert!(
                pose.tips[0].length() < 0.1201
                    && moved(Vec3::new(3.0, 5.6, 0.0), w.wood(BranchId(1), 1.0), &pose).distance(Vec3::new(3.0, 5.6, 0.0)) > 0.05
            );
        }
    }

    #[test]
    fn wind_keeps_a_straight_rod_as_long_as_it_was() {
        let (g, w) = two();
        let block = w.block();
        let longer = |pose: &Pose| {
            let at = |t: f32| moved(g.branches.sample(BranchId(0), t).0, w.wood(BranchId(0), t), pose);
            ((0..200).map(|i| at(i as f32 / 200.0).distance(at((i + 1) as f32 / 200.0))).sum::<f32>() / 8.0 - 1.0).abs()
        };
        let most = |poses: &mut dyn Iterator<Item = Pose>| poses.fold(0.0f32, |m, p| m.max(longer(&p)));
        let (fresh, limit) =
            (most(&mut moments(9.0).map(|m| Pose::new(&block, m))), most(&mut storms().map(|m| Pose::at_limit(&block, m))));
        println!("rod: {:.4}% at 9 m/s, {:.3}% at the limit", fresh * 100.0, limit * 100.0);
        assert!(fresh < 1e-4 && limit < TRUNK_LIMIT * TRUNK_LIMIT / 10.0);
        let v = Vec3::new(0.3, -2.0, 1.1);
        for w in [Vec3::X * 0.3, Vec3::new(0.1, 0.2, -0.2), Vec3::Z * 1.5] {
            assert!((turn(v, w).length() - v.length()).abs() < 1e-5);
            assert!(turn(v, w).distance(Quat::from_scaled_axis(w) * v) < 0.03 * w.length().powi(5));
        }
    }

    #[test]
    fn wind_bends_twice_the_radius_a_sixteenth() {
        let bent = |r: f32, load: f32| {
            let line = Line::through(&straight(Vec3::ZERO, Vec3::X * 4.0, 5), &[r; 6]);
            bend(&line, 0.0, &[2.0, 3.0, 4.0].map(|s| Load { s, leaves: load, ..Default::default() }))
        };
        let (thin, thick) = (bent(0.03, 4.0), bent(0.06, 4.0));
        println!("radius x2: compliance / {:.3}, frequency x {:.2}", thin.0 / thick.0, thick.1 / thin.1);
        assert!((thin.0 / thick.0 - 16.0).abs() < 1e-2 && thick.1 > thin.1);
        // One load at the tip of a rod: deflection F L³ / 3EI.
        let line = Line::through(&straight(Vec3::ZERO, Vec3::X * 4.0, 5), &[0.03; 6]);
        let one = bend(&line, 0.0, &[Load { s: 4.0, leaves: 10.0, ..Default::default() }]).0;
        let book = 2.0 / 4.0 * (0.5 * AIR * LEAF_DRAG * 10.0) * 64.0 / (3.0 * ELASTICITY * PI * 0.03f32.powi(4) / 4.0);
        assert!((one / book - 1.0).abs() < 1e-3, "{one} {book}");
    }

    #[test]
    fn wind_is_the_same_every_time() {
        let all = || {
            let (g, parts) = tree(8, 0.13);
            let w = WindTable::new(&g, &parts);
            let block = w.block();
            let pose = Pose::new(&block, Wind { time: 3.3, ..Default::default() });
            let mut out = w.flat();
            for b in 0..g.branches.len() as u32 {
                out.extend(tube(&g, &w, BranchId(b), 5).into_iter().flatten().flat_map(|(p, a)| moved(p, a, &pose).to_array()));
            }
            out.extend((0..g.organs.len()).flat_map(|i| w.organ(i).to_vec4().to_array()));
            out.into_iter().map(f32::to_bits).collect::<Vec<_>>()
        };
        assert_eq!(all(), all());
        // The clock wraps without a jump.
        for rate in [0.084, 1.4, 5.0] {
            assert!((osc(rate, 1024.0, 0.3) - osc(rate, 0.0, 0.3)).abs() < 1e-3);
        }
    }

    #[test]
    fn wind_packs_and_unpacks() {
        for i in 0..5000u32 {
            let a = Address::new(i * 13 % 65535, hash(i, 1), hash(i, 2)).with_leaf(Vec3::new(hash(i, 3) - 0.5, hash(i, 5), hash(i, 6) - 0.5).normalize(), hash(i, 4));
            let b = Address::unpack(a.pack());
            assert_eq!((a.row, a.g.to_bits(), b.pack()), (b.row, b.g.to_bits(), a.pack()));
            assert!(
                (a.twig - b.twig).abs() <= 0.51 / 65535.0
                    && (b.stroke == 0.0 || a.across.dot(b.across) > 0.94)
                    && (a.stroke - b.stroke).abs() <= 0.51 / 1023.0
            );
            // One step of the last bit must not change which twig this is.
            let edge = a.g * 4095.0;
            assert!(a.g == 0.0 || a.g == 1.0 || (edge - edge.round()).abs() > 5e-4, "{edge}");
        }
        assert_eq!((Address::new(0, 0.0, 0.0).pack(), Address::new(240, 1.0, 1.0).pack()), ([[0; 2]; 2], [[240, 65535], [65535, 0]]));
        let (_, w) = two();
        let flat = w.flat();
        assert_eq!(flat.len(), 12 + 16 * 2);
        assert_eq!((flat[3], flat[12 + 11], flat[12 + 16 + 11], flat[12 + 16 + 15]), (2.0, -1.0, 0.0, w.rows[1].on_parent));
    }

    /// A plant as the builders of ferns, grasses, cacti and mushrooms leave it: parts placed around an axis.
    fn placed(radius: f32, height: f32, parts: &[Part], at: &[(u16, Vec3, Quat)]) -> (PlantGraph, WindTable) {
        let mut g = PlantGraph::default();
        let axis = [Vec3::ZERO, Vec3::Y * (height * 0.5), Vec3::Y * height];
        for (p, x, q) in at {
            hang(&mut g, *p, BranchId(0), 0.0, *x, *q, 1.0);
        }
        g.branches.push_branch(
            LineageId(0),
            None,
            0.0,
            0,
            BranchRole::Trunk,
            1.0,
            1.0,
            1.0,
            &axis,
            &[radius, radius * 0.6, radius * 0.3],
            &[Vec3::Z; 3],
        );
        (g.bounds_min, g.bounds_max) = (Vec3::new(-0.5, 0.0, -0.5), Vec3::new(0.5, height, 0.5));
        let w = WindTable::new(&g, parts);
        (g, w)
    }

    fn arching(len: f32, r: f32, leaves: f32) -> Part {
        let line: Vec<Vec3> =
            (0..=12).map(|i| i as f32 / 12.0).map(|t| Vec3::new(0.0, len * (0.8 * t - 0.35 * t * t), len * 0.7 * t)).collect();
        Part {
            leaves,
            reach: len,
            leaf: 0.05,
            stem: Some(Stem { radius: (0..=12).map(|i| r * (1.0 - 0.06 * i as f32)).collect(), line, ..Default::default() }),
            ..Default::default()
        }
    }

    #[test]
    fn wind_gives_every_kind_of_plant_a_table_or_none() {
        let around = |n: usize, p: u16, r: f32, y: f32| -> Vec<(u16, Vec3, Quat)> {
            (0..n).map(|i| Quat::from_rotation_y(i as f32 * 2.4)).map(|q| (p, q * Vec3::Z * r + Vec3::Y * y, q)).collect()
        };
        let show = |name: &str, w: &WindTable| {
            if w.is_still() {
                return println!("{name}: stands still");
            }
            let f = w.rows.iter().fold((f32::MAX, 0.0f32), |a, r| (a.0.min(r.frequency), a.1.max(r.frequency)));
            let c = w.rows.iter().fold((f32::MAX, 0.0f32), |a, r| (a.0.min(r.compliance), a.1.max(r.compliance)));
            println!(
                "{name}: {} rows, {f:.2?} Hz, compliance {c:.5?}, tip {:.0?} mm",
                w.rows.len(),
                [2.5, 9.0, 19.0].map(|u| w.rows.iter().map(|r| r.shift(u)).fold(0.0, f32::max) * 1e3)
            );
        };
        // Fern and grass: a row per frond or shoot, none for the axis, and the feet stand still.
        for (name, count, part, height) in
            [("fern", 90, arching(1.0, 0.0016, 0.06), 0.9), ("grass", 240, arching(0.35, 0.0009, 0.004), 0.3)]
        {
            let (_, w) = placed(0.05, height, std::slice::from_ref(&part), &around(count, 0, 0.04, 0.02));
            show(name, &w);
            assert!(w.rows.len() == count && w.rows.iter().all(|r| r.parent == STEM));
            assert_eq!(w.wood(BranchId(0), 1.0), Address::STILL);
            let (block, line) = (w.block(), &part.stem.as_ref().unwrap().line);
            let tips = |m: Wind| {
                let pose = Pose::new(&block, m);
                let q = Quat::from_rotation_y(7.0 * 2.4);
                let at = |i: usize| q * (Vec3::Z * 0.04 + line[i]) + Vec3::Y * 0.02;
                let own = |i: usize| w.organ(7).vertex(Address::new(0, arc_share(line, i as f32 / 12.0), 0.0));
                assert_eq!(moved(at(0), own(0), &pose), at(0));
                moved(at(12), own(12), &pose)
            };
            // It keeps moving in a gale instead of lying at its limit.
            let path: Vec<Vec3> = moments(19.0).map(tips).collect();
            let far = path.iter().map(|p| p.distance(path[0])).fold(0.0, f32::max);
            assert!(far > 0.01 * height, "{name} {far}");
            assert!(move_far(Vec3::Y, 1.0, &Pose::new(&block, Wind::default())) == Vec3::Y);
        }
        // Palm: fronds stand on the trunk.
        let (_, w) = placed(0.16, 9.0, &[arching(3.0, 0.03, 2.0)], &around(20, 0, 0.0, 8.9));
        show("palm", &w);
        assert!(w.rows.len() == 21 && w.rows[0].parent == TRUNK && w.rows[1..].iter().all(|r| r.parent == 0 && r.on_parent > 0.95));
        // Leafy herb: one mesh for all its leaves, in the plant's own space.
        let herb = Part { leaves: 0.4, reach: 1.5, middle: Vec3::Y * 0.8, leaf: 0.1, ..Default::default() };
        let (_, w) = placed(0.02, 1.5, &[herb], &[(0, Vec3::ZERO, Quat::IDENTITY)]);
        show("herb", &w);
        assert!(w.rows.len() == 1 && w.organ(0) == Placed { scale: 1.0, ..Default::default() });
        // Spines on a cactus, mushrooms, a log: too stiff or too squat, so they stand still by design.
        let spine = Part { reach: 0.03, ..Default::default() };
        for (name, radius, height) in [("cactus", 0.30, 11.0), ("mushroom", 0.012, 0.16), ("log", 0.25, 0.5), ("snag", 0.35, 7.0)] {
            let (_, w) = placed(radius, height, std::slice::from_ref(&spine), &around(30, 0, radius, height * 0.5));
            show(name, &w);
            assert!(w.is_still() && (0..30).all(|i| w.organ(i).gain == 0.0) && w.block().len() == 7);
            let pose = Pose::new(&w.block(), Wind { speed: 19.0, ..Default::default() }).tips;
            assert_eq!(pose, [Vec3::ZERO]);
        }
        assert!(WindTable::new(&PlantGraph::default(), &[]).is_still());
        // A tree without leaves still feels the wind.
        let (g, _) = tree(4, 0.0);
        let w = WindTable::new(&g, &[]);
        show("bare tree", &w);
        assert!(!w.is_still());
    }

    #[test]
    fn wind_leaves_twigs_on_their_branch() {
        let (mut g, parts) = tree(6, 0.13);
        // A side shoot too short for a row, with a twig of its own.
        let (host, t) = (BranchId(2), 0.62);
        let (at, d, r) = g.branches.sample(host, t);
        let out = d.any_orthonormal_vector();
        let shoot = grow(&mut g, Some((host, t)), 2, BranchRole::Twig, &straight(at, at + out * 0.5, 4), [r * 0.4, 0.004]);
        hang(&mut g, 0, shoot, 1.0, at + out * 0.5, Quat::from_rotation_arc(Vec3::Y, out), 1.0);
        let w = WindTable::new(&g, &parts);
        let block = w.block();
        let (tip, end) = (w.organ(g.organs.len() - 1), w.wood(shoot, 1.0));
        assert_eq!((w.wood(shoot, 0.0).twig, tip.row, tip.g), (0.0, end.row, end.g));
        assert!((tip.foot - end.twig).abs() < 1e-6 && end.twig > 0.3 && tip.foot + tip.gain <= 1.0001);
        let bark = tube(&g, &w, shoot, 17);
        let (mut s, mut j, mut leaf, mut foot) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
        for m in storms() {
            let pose = Pose::at_limit(&block, m);
            s = s.max(stretch(&bark, &pose));
            j = j.max(gap(&g, &w, shoot, &pose));
            for k in 0..g.organs.len() {
                let (own, b) = (w.organ(k), g.organs.host_branch[k]);
                let (x, t) = (g.organs.position[k], g.organs.host_t[k]);
                foot = foot.max(moved(x, own.vertex(Address::STILL), &pose).distance(moved(x, w.wood(b, t), &pose)));
                // The twig itself: a straight wire, 40 cm long.
                let wire: Vec<Vec3> = (0..=8)
                    .map(|i| i as f32 / 8.0)
                    .map(|u| {
                        let p = g.organs.matrix(k).transform_point3(Vec3::Y * 0.4 * u);
                        moved(p, own.vertex(Address::new(0, 0.0, u)), &pose)
                    })
                    .collect();
                let rest = 0.05 * own.scale;
                leaf = wire.windows(2).fold(leaf, |a, p| a.max((p[0].distance(p[1]) / rest - 1.0).abs()));
            }
        }
        println!("shoot: stretch {:.2}%, gap {:.3} mm; twigs: stretch {:.2}%, foot {:.4} mm", s * 100.0, j * 1e3, leaf * 100.0, foot * 1e3);
        assert!(s < 0.05 && j < 1e-3 && leaf < 0.05 && foot < 1e-3);
        // A leaf moves across its blade by its stroke, and by 0.4 px once the plant is small.
        let a = Address::STILL.with_leaf(Vec3::Y, w.stroke_share(0.012));
        let most = |size: f32| {
            (0..200)
                .map(|i| moved(Vec3::ZERO, a, &Pose::new(&block, Wind { time: i as f32 * 0.02, size, ..Default::default() })).length())
                .fold(0.0, f32::max)
        };
        assert!((most(1.0) - 0.012).abs() < 3e-4, "{}", most(1.0));
        assert!(most(0.5) <= 0.012 && most(0.5) <= 0.4 * w.height / 540.0 + 1e-6);
    }

    #[test]
    fn wind_fades_with_distance() {
        let (g, parts) = tree(7, 0.13);
        let w = WindTable::new(&g, &parts);
        let block = w.block();
        let at = |size: f32| Pose::new(&block, Wind { size, time: 2.0, ..Default::default() });
        assert!(at(0.06).tips[1..].iter().all(|t| *t == Vec3::ZERO) && at(0.06).tips[0] == at(1.0).tips[0]);
        assert!(at(0.09).tips[1].length() < at(0.12).tips[1].length() && at(0.12).tips[1] == at(1.0).tips[1]);
        // A side branch of a metre rests while its limb still moves, and what hangs on it is held by that limb.
        let short = (2..w.rows.len()).find(|&r| w.rows[r].parent > 0 && w.rows[r].reach() < 1.0).unwrap();
        assert!(at(0.12).tips[short] == Vec3::ZERO && at(0.5).tips[short] == at(1.0).tips[short]);
        assert_eq!(w.holder(short as u32, 0.7, 0.12), (w.rows[short].parent as u32, w.rows[short].on_parent));
        assert_eq!(w.holder(short as u32, 0.7, 0.5), (short as u32, 0.7));
        // Below 0.5 a twig's turn is gone.
        let own = w.organ(40);
        let x = g.organs.position[40] + Vec3::X * 0.3;
        assert_eq!(moved(x, own.vertex(Address::new(0, 0.0, 1.0)), &at(0.5)), moved(x, own.vertex(Address::STILL), &at(0.5)));
        assert_ne!(moved(x, own.vertex(Address::new(0, 0.0, 1.0)), &at(1.0)), moved(x, own.vertex(Address::STILL), &at(1.0)));
        // The impostor against the twigs it stands for, once only the trunk moves.
        let (mut far, mut own_height) = (0.0f32, 0.0f32);
        for m in storms() {
            let mut pose = Pose::at_limit(&block, m);
            pose.wind.size = 0.06;
            pose.tips[1..].fill(Vec3::ZERO);
            for (k, &x) in g.organs.position.iter().enumerate() {
                let is = moved(x, w.organ(k).vertex(Address::STILL), &pose);
                far = far.max(is.distance(move_far(x, x.y / w.height, &pose)));
                own_height = own_height.max(is.distance(moved(x, w.body(BranchId(0), Vec3::Y * x.y), &pose)));
            }
            assert_eq!(move_far(Vec3::X, 0.0, &pose), Vec3::X);
        }
        let px = w.height / (0.06 * 1080.0);
        println!("impostor: {:.0} mm, {:.2} px; by height alone {:.2} px", far * 1e3, far / px, own_height / px);
        assert!(far < 0.1 * px);
    }
}
