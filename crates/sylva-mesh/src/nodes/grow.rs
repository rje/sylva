//! Lines that grow step by step toward goals in space and fork on the way (space colonisation, Runions et al. 2007).

use super::*;
use rayon::prelude::*;
use std::collections::VecDeque;
use sylva_core::LineageRng;
use sylva_core::formula::{I, K, LEVEL, N, P, T};

/// The most rounds of growth.
const ROUNDS: usize = 220;
/// The most lines that go on from one point.
const FORKS: usize = 3;

struct Node {
    at: Vec3,
    dir: Vec3,
    parent: usize,
    kids: Vec<usize>,
    /// Ends that are fed through this point.
    ends: f32,
    /// New lines may leave here.
    open: bool,
    /// The next point of a line that stays whole, whatever leaves it.
    next: Option<usize>,
}

struct Net(Vec<Node>);

impl Net {
    fn add(&mut self, parent: usize, at: Vec3, open: bool) -> usize {
        let dir = (at - self.0[parent].at).normalize_or(self.0[parent].dir);
        let new = self.0.len();
        self.0[parent].kids.push(new);
        self.0.push(Node { at, dir, parent, kids: vec![], ends: 0.0, open, next: None });
        new
    }

    /// The way on from a point that feeds the most ends.
    fn on(&self, i: usize) -> Option<usize> {
        self.0[i].next.or_else(|| self.0[i].kids.iter().copied().max_by(|a, b| self.0[*a].ends.total_cmp(&self.0[*b].ends)))
    }

    /// Thick wood cannot turn as sharply as thin: moves points inward until each bend is wider than the line.
    fn straighten(&mut self, radius: &[f32]) {
        let next: Vec<Option<usize>> = (0..self.0.len()).map(|i| self.on(i)).collect();
        for _ in 0..24 {
            let mut moved = false;
            for i in 1..self.0.len() {
                let Some(k) = next[i] else { continue };
                let (a, b) = (self.0[i].at - self.0[self.0[i].parent].at, self.0[k].at - self.0[i].at);
                let turn = a.normalize_or(Vec3::Y).distance(b.normalize_or(Vec3::Y));
                if turn * radius[i] * 2.4 > a.length().min(b.length()) {
                    self.0[i].at += (b - a) * 0.2;
                    moved = true;
                }
            }
            if !moved {
                break;
            }
        }
    }
}

/// For each line, the share of its length and the number of each of its points in the net.
type Planted = HashMap<u64, Vec<(f32, usize)>>;

/// The lines that are there already, as one net. What leaves another line starts at a point of it.
fn plant(b: &Block, from: &[Arc<Thing>]) -> Res<(Net, Planted)> {
    let open = b.formula("sprout", 1.0)?;
    let mut net = Net(Vec::new());
    let mut known = Planted::new();
    for l in from.iter().flat_map(|t| &t.lines) {
        let run = shape::run_of(&l.at);
        let total = run[run.len() - 1].max(1e-9);
        let free = |k: usize| open.num(&l.place.with(T, run[k] / total).at(l.at[k])) > 0.0;
        let start = match l.on.and_then(|(id, t)| known.get(&id).map(|k| (id, t, k))) {
            Some((id, t, points)) => {
                let k = points.partition_point(|p| p.0 < t).clamp(1, points.len() - 1);
                let ((ta, a), (tb, c)) = (points[k - 1], points[k]);
                let f = (t - ta) / (tb - ta).max(1e-9);
                if f < 0.2 {
                    a
                } else if f > 0.8 {
                    c
                } else {
                    // Between two points: a new one, in its place on the line.
                    let at = net.0[a].at.lerp(net.0[c].at, f);
                    let new = net.0.len();
                    let (dir, open) = (net.0[c].dir, net.0[c].open);
                    net.0.push(Node { at, dir, parent: a, kids: vec![c], ends: 0.0, open, next: None });
                    *net.0[a].kids.iter_mut().find(|k| **k == c).unwrap() = new;
                    net.0[c].parent = new;
                    known.get_mut(&id).unwrap().insert(k, (t, new));
                    new
                }
            }
            None if net.0.is_empty() => {
                let dir = (l.at[1] - l.at[0]).normalize_or(Vec3::Y);
                net.0.push(Node { at: l.at[0], dir, parent: 0, kids: vec![], ends: 0.0, open: free(0), next: None });
                0
            }
            None => return Err("from: all lines but the first must start on another one; let them come `from` points on it".into()),
        };
        let mut own = vec![(0.0, start)];
        let mut last = start;
        for k in 1..l.at.len() {
            last = net.add(last, l.at[k], free(k));
            own.push((run[k] / total, last));
        }
        known.insert(l.id, own);
    }
    if b.number("keep", 0.0)? > 0.0 {
        for points in known.values() {
            // The first point of a line that leaves another belongs to that one.
            let own = usize::from(points[0].1 != 0);
            points[own..].windows(2).for_each(|w| net.0[w[0].1].next = Some(w[1].1));
        }
    }
    Ok((net, known))
}

/// Each goal draws the nearest point of the lines, until one comes close to it.
pub(super) fn grow(b: &Block) -> Res<Thing> {
    let from: Vec<Arc<Thing>> = b.names("from")?.into_iter().map(|n| b.scope.thing(n)).collect::<Res<_>>()?;
    let (mut net, planted) = plant(b, &from)?;
    if net.0.is_empty() {
        return Ok(Thing::default());
    }
    let goals: Vec<Vec3> = b.thing("to")?.points.iter().map(|p| p.at).collect();
    let step = b.number("step", 0.3)?.max(1e-4);
    let (see, near) = (b.number("see", 10.0 * step)?, b.number("near", 1.7 * step)?);
    let (toward, flat, crook, keep) = (b.formula("toward", 0.0)?, b.formula("flat", 0.0)?, b.formula("crook", 0.2)?, b.formula("where", 1.0)?);
    let place = |i: usize, p: Vec3| Place { element: splitmix64(b.seed ^ i as u64), ..Default::default() }.with(I, i as f32).at(p);
    let mut rng = LineageRng::new(b.seed);

    // Each goal remembers the nearest point; only new ones can change that.
    let first = |p: &Vec3| net.0.iter().enumerate().map(|(i, n)| (i, n.at.distance_squared(*p))).min_by(|a, b| a.1.total_cmp(&b.1)).unwrap();
    let mut alive: Vec<(Vec3, usize, f32)> = goals.par_iter().map(|p| (*p, first(p))).map(|(p, (i, d))| (p, i, d)).filter(|g| g.2 > near * near).collect();
    for round in 0..ROUNDS {
        // They see further when nothing close is left, so that no part stays empty.
        let far = see * (1.0 + round as f32 * 0.02);
        let mut pull: HashMap<usize, Vec3> = HashMap::new();
        let mut order = Vec::new();
        for (p, n, d) in &alive {
            if net.0[*n].open && *d < far * far {
                *pull.entry(*n).or_insert_with(|| { order.push(*n); Vec3::ZERO }) += (*p - net.0[*n].at).normalize_or_zero();
            }
        }
        let before = net.0.len();
        for n in order {
            let (at, dir) = (net.0[n].at, net.0[n].dir);
            let here = place(n, at).going(dir);
            let want = pull[&n].normalize_or(dir);
            let d = (want + dir * 0.45 + toward.at(&here) + rng.unit_vec3() * crook.num(&here)).normalize_or(want);
            let d = d.with_y(d.y * (1.0 - flat.num(&here).clamp(0.0, 1.0))).normalize_or(d);
            // Nothing doubles back on itself: the sharpest turn is square.
            let back = d.dot(dir);
            let d = if back < 0.0 { (d - dir * back).normalize_or(dir) } else { d };
            let new = at + d * (step * rng.range(0.8, 1.2));
            // A point drawn both ways at once would grow the same shoot again and again.
            let free = net.0[n].kids.len() < FORKS && net.0[n].kids.iter().all(|&k| net.0[k].at.distance(new) > step * 0.55);
            if free && keep.num(&place(net.0.len(), new).going(d)) > 0.0 {
                net.add(n, new, true);
            }
        }
        if net.0.len() == before {
            break;
        }
        alive.par_iter_mut().for_each(|g| {
            for (k, n) in net.0.iter().enumerate().skip(before) {
                let d = n.at.distance_squared(g.0);
                if d < g.2 {
                    (g.1, g.2) = (k, d);
                }
            }
        });
        alive.retain(|g| g.2 > near * near);
    }
    finish(b, net, &planted)
}

/// Adds up what every point feeds, and cuts the net into lines: each follows the way that feeds the most.
fn finish(b: &Block, mut net: Net, planted: &Planted) -> Res<Thing> {
    // From the ends down. A point put between two others has a higher number than the one after it.
    let mut order = vec![0usize];
    let mut k = 0;
    while k < order.len() {
        order.extend(&net.0[order[k]].kids);
        k += 1;
    }
    for &i in order[1..].iter().rev() {
        if net.0[i].kids.is_empty() {
            net.0[i].ends = 1.0;
        }
        let (p, e) = (net.0[i].parent, net.0[i].ends);
        net.0[p].ends += e;
    }
    let most = net.0[0].ends.max(2.0).ln();
    let (thick, ease, shoulder) = (b.formula("thick", 0.01)?, b.formula("ease", 0.0)?, b.formula("shoulder", 0.0)?);
    let load = |p: Place, ends: f32| p.with(N, ends).with(P, ends.max(1.0).ln() / most);
    let radius = |p: Place, n: &Node| thick.num(&load(p, n.ends).at(n.at)).max(1e-5);
    let rough: Vec<f32> = net.0.iter().map(|n| radius(Place::default().with(LEVEL, 1.0).with(T, 0.5), n)).collect();
    net.straighten(&rough);

    let mut was: HashMap<usize, Vec<(u64, f32)>> = HashMap::new();
    for (id, points) in planted {
        points.iter().for_each(|&(t, i)| was.entry(i).or_default().push((*id, t)));
    }
    let mut lines: Vec<Line> = Vec::new();
    let mut queue: VecDeque<(usize, usize, Option<(usize, f32)>, u32)> = net.on(0).map(|first| (0, first, None, 0)).into_iter().collect();
    // Other ways on from the very foot are lines of their own.
    let feet: Vec<usize> = net.0[0].kids.iter().copied().filter(|k| queue.front().is_none_or(|f| f.1 != *k)).collect();
    while let Some((from, first, on, level)) = queue.pop_front() {
        let mut path = vec![from, first];
        while let Some(next) = net.on(path[path.len() - 1]) {
            path.push(next);
        }
        let last = path.len() - 1;
        let id = lines.len();
        let place = Place { element: splitmix64(b.seed ^ (id as u64) << 32), ..Default::default() }.with(I, id as f32).with(K, id as f32).with(LEVEL, level as f32);
        let mut at: Vec<Vec3> = path.iter().map(|&i| net.0[i].at).collect();
        // A line that leaves another is as thick at its foot as it goes on.
        let mut wide: Vec<f32> = (0..=last).map(|k| radius(place.with(T, k as f32 / last as f32), &net.0[if k == 0 && on.is_some() { first } else { path[k] }])).collect();
        let slope = ease.num(&place);
        if let Some((host, t)) = on {
            let run = shape::run_of(&lines[host].at);
            wide[0] = wide[0].max((shoulder.num(&place) * lines[host].at(&run, t).3).min(2.0 * wide[0]));
        }
        if slope > 0.0 {
            for k in 1..=last {
                wide[k] = wide[k].max(wide[k - 1] - slope * at[k].distance(at[k - 1]));
            }
        }
        wide[last] *= 0.7;
        let mut load: Vec<f32> = path.iter().map(|&i| net.0[i].ends).collect();
        // Where along it the others start, as a share of its length.
        let run = shape::run_of(&at);
        for (k, &i) in path.iter().enumerate().skip(1) {
            for &kid in net.0[i].kids.iter().filter(|n| path.get(k + 1) != Some(n)) {
                queue.push_back((i, kid, Some((id, run[k] / run[last].max(1e-9))), level + 1));
            }
        }
        if id == 0 {
            queue.extend(feet.iter().map(|&k| (0, k, Some((0, 0.0)), 1)));
        }
        // The point that it shares with the line it leaves belongs to that one.
        let kept = path.iter().enumerate().skip(usize::from(on.is_some())).flat_map(|(k, i)| was.get(i).into_iter().flatten().map(move |&(id, t)| (id, t, k)));
        let was = kept.map(|(id, t, k)| (id, t, run[k] / run[last].max(1e-9))).collect();
        if at.len() == 2 {
            at.insert(1, at[0].lerp(at[1], 0.5));
            wide.insert(1, (wide[0] + wide[1]) * 0.5);
            load.insert(1, load[1]);
        }
        lines.push(Line { id: splitmix64(b.seed ^ (id as u64 + 1) << 20), up: vec![Vec3::Y; at.len()], at, thick: wide, on: on.map(|(host, t)| (lines[host].id, t)), called: None, load, was, place });
    }
    Ok(Thing { lines, ..Default::default() })
}
