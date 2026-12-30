//! Lines that run from feet to goals and fork on the way, as wood does from its roots to its shoots.

use super::*;
use std::f32::consts::{PI, TAU};
use sylva_core::LineageRng;
use sylva_core::formula::{I, K, LEVEL, N, P, R};

struct Goal {
    at: Vec3,
    way: Vec3,
}

struct Wood<'a> {
    lines: Vec<Line>,
    rng: LineageRng,
    thick: Field,
    low: Option<Field>,
    /// How early lines fork, how crooked they are, and the shortest step between two of their points.
    split: f32,
    crook: f32,
    step: f32,
    /// The logarithm of the most goals that any foot feeds.
    most: f32,
    block: &'a Block<'a>,
}

/// A line that still grows: its points with the thickness at each, and what formulas may ask of it.
#[derive(Clone)]
struct Limb {
    path: Vec<(Vec3, f32)>,
    /// Goals that it feeds at its foot.
    goals: usize,
    level: u32,
    foot: usize,
}

/// Each goal belongs to the nearest foot. A line runs toward the middle of its goals, and where they part it splits in two.
pub(super) fn reach(b: &Block) -> Res<Thing> {
    let (feet, to) = (b.thing("from")?, b.thing("to")?);
    let mut groups: Vec<Vec<Goal>> = feet.points.iter().map(|_| Vec::new()).collect();
    for g in &to.points {
        let near = |k: &usize| feet.points[*k].at.distance_squared(g.at);
        if let Some(k) = (0..groups.len()).min_by(|a, c| near(a).total_cmp(&near(c))) {
            groups[k].push(Goal { at: g.at, way: g.out });
        }
    }
    let most = groups.iter().map(Vec::len).max().unwrap_or(0).max(2) as f32;
    let mut wood = Wood {
        lines: Vec::new(),
        rng: LineageRng::new(b.seed),
        thick: b.formula("thick", 0.005)?,
        low: b.has("low").then(|| b.formula("low", 0.0)).transpose()?,
        split: b.number("split", 0.35)?.clamp(0.0, 1.0),
        crook: b.number("crook", 0.3)?.max(0.0),
        step: b.number("step", 0.035)?.max(1e-4),
        most: most.ln(),
        block: b,
    };
    for (k, mut goals) in groups.into_iter().enumerate().filter(|g| !g.1.is_empty()) {
        let foot = &feet.points[k];
        let mut limb = Limb { path: vec![], goals: goals.len(), level: 0, foot: k };
        limb.path.push((foot.at, wood.radius(&limb, goals.len(), foot.at)));
        wood.grow(limb, foot.out, &mut goals);
    }
    Ok(Thing { lines: wood.lines, ..Default::default() })
}

fn middle(goals: &[Goal]) -> Vec3 {
    goals.iter().map(|s| s.at).sum::<Vec3>() / goals.len().max(1) as f32
}

/// `dir`, or where it turns away from `ahead` the nearest direction that still makes `least` headway: setting out or arriving
/// against its own way, a line would make a hook.
fn onward(dir: Vec3, ahead: Vec3, least: f32) -> Vec3 {
    if dir.dot(ahead) >= least {
        return dir;
    }
    let side = (dir - ahead * dir.dot(ahead)).normalize_or(ahead.any_orthonormal_vector());
    ahead * least + side * (1.0 - least * least).sqrt()
}

impl Wood<'_> {
    fn place(&self, limb: &Limb, goals: usize, at: Vec3) -> Place {
        let element = splitmix64(self.block.seed ^ (limb.foot as u64) << 40 ^ self.lines.len() as u64);
        Place { element, ..Default::default() }.with(I, self.lines.len() as f32).with(N, goals as f32).with(P, (goals as f32).ln() / self.most).with(LEVEL, limb.level as f32).with(K, self.lines.len() as f32).at(at)
    }

    /// The thickness where this many goals are still to be fed.
    fn radius(&self, limb: &Limb, goals: usize, at: Vec3) -> f32 {
        self.thick.num(&self.place(limb, goals, at)).max(1e-6)
    }

    fn end(&mut self, limb: Limb) {
        if limb.path.len() < 2 {
            return;
        }
        let place = self.place(&limb, limb.goals, limb.path[0].0).with(R, limb.path[0].1);
        let (at, thick): (Vec<Vec3>, Vec<f32>) = limb.path.into_iter().unzip();
        self.lines.push(Line { id: splitmix64(self.block.seed ^ (self.lines.len() as u64 + 1) << 20), up: vec![Vec3::Y; at.len()], at, thick, place, ..Default::default() });
    }

    /// Carries the limb on to where its goals part, then splits them in two: the larger half stays with it.
    fn grow(&mut self, mut limb: Limb, mut dir: Vec3, goals: &mut [Goal]) {
        if let [only] = goals {
            let r = self.radius(&limb, 1, only.at);
            self.extend(&mut limb, dir, only.at, only.way, r);
            self.end(limb);
            return;
        }
        let far = |from: Vec3| goals.iter().map(|s| s.at).max_by(|a, b| a.distance_squared(from).total_cmp(&b.distance_squared(from))).unwrap_or(from);
        let centre = middle(goals);
        let end = far(centre);
        let other = far(end);
        let (axis, spread) = ((end - other).normalize_or(Vec3::X), end.distance(other));
        let from = limb.path[limb.path.len() - 1].0;
        let way = centre - from;
        let ahead = way.normalize_or(Vec3::Y);
        // It parts before it has passed any of them, or that one's line would have to double back.
        let clear = |s: &Goal| {
            let to = s.at - from;
            to.dot(ahead) - (to - ahead * to.dot(ahead)).length() * 0.4
        };
        let run = (way.length() - (way.length() * 0.72).min(spread * self.split)).min(goals.iter().map(clear).fold(f32::INFINITY, f32::min));
        let r = self.radius(&limb, goals.len(), from + ahead * run.max(0.0));
        if run > r * 4.0 {
            dir = self.extend(&mut limb, dir, from + ahead * run, (ahead + Vec3::Y * 0.25).normalize_or(Vec3::Y), r);
        }
        goals.sort_by(|a, b| a.at.dot(axis).total_cmp(&b.at.dot(axis)));
        let n = goals.len();
        let half = ((n as f32 * self.rng.range(0.34, 0.66)).round() as usize).clamp(1, n - 1);
        let (a, b) = goals.split_at_mut(half);
        let (main, side) = if a.len() >= b.len() { (a, b) } else { (b, a) };
        let start = limb.path[limb.path.len() - 1].0;
        let fork = |wood: &Self, goals: usize| {
            let mut l = Limb { path: vec![], goals, level: limb.level + 1, foot: limb.foot };
            l.path.push((start, wood.radius(&l, goals, start)));
            l
        };
        let branch = fork(self, side.len());
        self.grow(branch, dir, side);
        // Where the larger half turns back too, the limb ends in a fork.
        if limb.path.len() > 1 && (middle(main) - start).normalize_or(dir).dot(dir) < 0.15 {
            let next = fork(self, main.len());
            self.end(std::mem::replace(&mut limb, next));
        }
        self.grow(limb, dir, main);
    }

    /// Adds a crooked stretch that ends at `goal` heading `into`. Returns its last direction.
    fn extend(&mut self, limb: &mut Limb, dir: Vec3, goal: Vec3, into: Vec3, r: f32) -> Vec3 {
        let (from, r0) = limb.path[limb.path.len() - 1];
        let gone: f32 = limb.path.windows(2).map(|w| w[0].0.distance(w[1].0)).sum();
        let len = from.distance(goal);
        if len < 0.05 * self.step {
            return dir;
        }
        let ahead = (goal - from) / len;
        let steps = ((len / (r * 5.0).max(self.step)) as usize).clamp(2, 9);
        // A short thick piece has no room to turn.
        let least = (1.0 - len / (r.max(r0) * 12.0)).max(0.3);
        let pull = len * 0.35;
        let a = from + onward((dir * 0.55 + ahead * 0.45).normalize_or(ahead), ahead, least) * pull;
        let b = goal - onward(into.normalize_or(ahead), ahead, least) * pull;
        let sway = self.crook * len * 0.11;
        let (s1, s2) = (self.rng.unit_vec3() * sway, self.rng.unit_vec3() * (sway * 0.7));
        for i in 1..=steps {
            let t = i as f32 / steps as f32;
            let s = 1.0 - t;
            let mut p = from * (s * s * s) + a * (3.0 * s * s * t) + b * (3.0 * s * t * t) + goal * (t * t * t);
            let thick = r0 + (r - r0) * (t * 2.5).min(1.0);
            // The last point is where the goal is.
            if i < steps {
                let off = s1 * (PI * t).sin() + s2 * (TAU * t).sin();
                p += off - ahead * off.dot(ahead);
                if let Some(low) = &self.low {
                    // From a foot that lies deeper it climbs there gently.
                    let climb = limb.path[0].0.y + 0.5 * (gone + t * len);
                    p.y = p.y.max(low.num(&self.place(limb, limb.goals, p).with(R, thick)).min(climb));
                }
            }
            limb.path.push((p, thick));
        }
        let n = limb.path.len();
        (limb.path[n - 1].0 - limb.path[n - 2].0).normalize_or(ahead)
    }
}
