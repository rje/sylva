//! Lines, and surfaces made from them.

use super::*;
use crate::bark_mesh::compute_rmf_frames;
use crate::parts::uncross;
use rayon::prelude::*;
use std::f32::consts::{FRAC_PI_2, TAU};
use sylva_core::formula::{A, BAND, I, K, N, Op, P, PANEL, Q, R, SIDE, T, U, V};

/// How far along each point is.
pub(super) fn run_of(at: &[Vec3]) -> Vec<f32> {
    let mut out = vec![0.0];
    for w in at.windows(2) {
        out.push(out[out.len() - 1] + w[0].distance(w[1]));
    }
    out
}

/// The place `v` metres along, as a point's number and the share of the way to the next.
fn find(run: &[f32], v: f32) -> (usize, f32) {
    let i = run.partition_point(|r| *r < v).clamp(1, run.len() - 1) - 1;
    (i, ((v - run[i]) / (run[i + 1] - run[i]).max(1e-9)).clamp(0.0, 1.0))
}

impl Line {
    /// Place, direction, upper side and thickness at a share `t` of its length.
    pub(super) fn at(&self, run: &[f32], t: f32) -> (Vec3, Vec3, Vec3, f32) {
        let (i, f) = find(run, t * run[run.len() - 1]);
        let way = (self.at[i + 1] - self.at[i]).normalize_or(Vec3::Y);
        let up = self.up[i].lerp(self.up[i + 1], f);
        (self.at[i].lerp(self.at[i + 1], f), way, (up - way * up.dot(way)).normalize_or(way.any_orthonormal_vector()), self.thick[i] + (self.thick[i + 1] - self.thick[i]) * f)
    }
}

impl Skin {
    /// Where the surface is at a share along and round of it, with its outward and its onward direction. On the faces as drawn.
    pub(super) fn find(&self, t: f32, a: f32, side: f32) -> Option<(Vec3, Vec3, Vec3, Place)> {
        for g in &self.grid {
            let rows = g.rows.windows(2).filter(|w| w[0].0 == side && w[1].0 == side);
            let near = |w: &&[(f32, f32, u32)]| if (w[0].1.min(w[1].1)..=w[0].1.max(w[1].1)).contains(&t) { 0.0 } else { (w[0].1 - t).abs().min((w[1].1 - t).abs()) };
            let Some(w) = rows.min_by(|a, b| near(a).total_cmp(&near(b))) else { continue };
            let f = ((t - w[0].1) / if w[1].1 == w[0].1 { 1.0 } else { w[1].1 - w[0].1 }).clamp(0.0, 1.0);
            let s = a.rem_euclid(1.0) * (g.across * g.panels) as f32;
            let (k, q) = ((s as usize).min(g.across * g.panels - 1), s.fract());
            let col = (k / g.across * (g.across + 1) + k % g.across) as u32;
            let ids = [w[0].2 + col, w[0].2 + col + 1, w[1].2 + col, w[1].2 + col + 1].map(|i| i as usize);
            let mix = |v: [Vec3; 4]| v[0].lerp(v[1], q).lerp(v[2].lerp(v[3], q), f);
            let p = ids.map(|i| self.m.positions[i]);
            let on = (p[2].lerp(p[3], q) - p[0].lerp(p[1], q)) * if w[1].1 < w[0].1 { -1.0 } else { 1.0 };
            let mut place = self.place[ids[if f > 0.5 { 2 } else { 0 } + usize::from(q > 0.5)]];
            (place.of[T], place.of[A]) = (t, a);
            place.of[V] = t * place.chart[1];
            return Some((mix(p), mix(ids.map(|i| self.m.normals[i])).normalize_or(Vec3::Y), on.normalize_or(Vec3::Y), place));
        }
        None
    }
}

/// Number `i` of the lines that a block makes.
fn place_of(i: usize, count: usize) -> Place {
    Place { element: i as u64, ..Default::default() }.with(I, i as f32).with(N, count as f32)
}

/// Lines with their thickness; those of a single point are left out.
fn lines(b: &Block, all: Vec<Line>) -> Res<Thing> {
    let thick = b.formula("thick", 0.0)?;
    let mut lines: Vec<Line> = all.into_iter().filter(|l| l.at.len() > 1).collect();
    for (i, l) in lines.iter_mut().enumerate() {
        l.id = splitmix64(b.seed ^ (i as u64 + 1) << 20);
        let n = l.at.len() - 1;
        l.thick = (0..=n).map(|k| thick.num(&l.place.with(T, k as f32 / n as f32).at(l.at[k]))).collect();
    }
    Ok(Thing { lines, ..Default::default() })
}

fn counts(b: &Block) -> Res<(usize, usize)> {
    Ok(((b.number("steps", 16.0)? as usize).clamp(1, 4000), b.number("count", 1.0)?.round().max(0.0) as usize))
}

/// Walks: a start, a length, and how it turns on the way.
pub(super) fn line(b: &Block) -> Res<Thing> {
    let (steps, count) = counts(b)?;
    let (rise, veer, length, start, shift) = (b.formula("rise", 0.0)?, b.formula("veer", 0.0)?, b.formula("length", 1.0)?, b.formula("start", 0.0)?, b.formula("shift", 0.0)?);
    let (low, twist) = (b.has("low").then(|| b.formula("low", 0.0)).transpose()?, b.has("twist").then(|| b.formula("twist", 0.0)).transpose()?);
    let (toward, pull) = (b.formula("toward", 0.0)?, b.has("pull").then(|| b.formula("pull", 0.0)).transpose()?);
    let ahead = b.has("way").then(|| b.formula("way", 0.0)).transpose()?;
    let from = b.has("from").then(|| b.thing("from")).transpose()?;
    // So many from every point, or from the start.
    let places: Vec<(Place, Vec3, Option<(u64, f32)>)> = match &from {
        None => (0..count).map(|i| (place_of(i, count).with(K, i as f32), Vec3::ZERO, None)).collect(),
        Some(f) => f.points.iter().enumerate().flat_map(|(j, p)| (0..count).map(move |k| {
            let n = f.points.len() * count;
            let place = Place { element: splitmix64(p.place.element ^ (k as u64) << 48), ..p.place };
            (place.with(I, (j * count + k) as f32).with(N, n as f32).with(K, (j * count + k) as f32).with(P, p.place.of[T]), p.at, p.seat)
        })).collect(),
    };
    let mut all = Vec::new();
    for (place, foot, on) in places {
        let t = |k: usize| place.with(T, k as f32 / steps as f32);
        let mut l = Line { place, on, ..Default::default() };
        let (mut p, long) = (foot + start.at(&place), length.num(&place));
        // What the pull has turned it by so far.
        let mut pulled = Quat::IDENTITY;
        for k in 0..=steps {
            l.at.push(p + if b.has("shift") { shift.at(&t(k)) } else { Vec3::ZERO });
            let half = place.with(T, (k as f32 + 0.5) / steps as f32);
            let (r, v) = (rise.num(&half).to_radians(), veer.num(&half).to_radians());
            let (mut way, mut up) = (Vec3::new(r.cos() * v.sin(), r.sin(), r.cos() * v.cos()), Vec3::new(-r.sin() * v.sin(), r.cos(), -r.sin() * v.cos()));
            if let Some(ahead) = &ahead {
                // A longer vector makes a longer step.
                way = ahead.at(&half);
                up = (Vec3::Y * way.length_squared() - way * way.y).try_normalize().unwrap_or_else(|| way.normalize_or(Vec3::Y).any_orthonormal_vector());
            }
            if let Some(pull) = &pull {
                let pace = way.length();
                let now = pulled * way.normalize_or(Vec3::Y);
                let to = (now + toward.at(&half).normalize_or_zero() * (pull.num(&half) / steps as f32)).normalize_or(now);
                pulled = (Quat::from_rotation_arc(now, to) * pulled).normalize();
                (way, up) = (pulled * way.normalize_or(Vec3::Y) * pace, pulled * up);
            }
            // The upper side of a line that has turned over looks down.
            l.up.push(up);
            p += way * (long / steps as f32);
        }
        if b.has("wide") {
            let widest = l.at.iter().map(|p| p.z).fold(1e-9, f32::max);
            let k = b.number("wide", 1.0)? / widest;
            l.at.iter_mut().for_each(|p| *p *= k);
        }
        if b.has("high") {
            let first = l.at[0];
            let top = l.at.iter().map(|p| p.y - first.y).fold(0.02 * long, f32::max);
            let k = b.formula("high", 1.0)?.num(&place) / top.max(1e-6);
            l.at.iter_mut().for_each(|p| *p = first + (*p - first) * k);
        }
        if b.has("until") {
            // Longer or shorter, so that its end comes to this height. The formula sees the end's place in the plant.
            let here = &b.scope.stand;
            let (foot, tip) = (here.point(l.at[0]), here.point(l.at[steps]));
            let goal = b.formula("until", 0.0)?.num(&place.at(tip).with(R, Vec2::new(tip.x, tip.z).length()));
            let k = ((goal - foot.y) / (tip.y - foot.y).max(0.05 * long * here.size)).clamp(0.25, 4.0);
            let first = l.at[0];
            l.at.iter_mut().for_each(|p| *p = first + (*p - first) * k);
        }
        if let Some(low) = &low {
            // From a foot that lies deeper it climbs there gently.
            let foot = l.at[0].y;
            l.at.iter_mut().enumerate().for_each(|(k, p)| p.y = p.y.max(low.num(&t(k)).min(foot + 0.25 * long * k as f32 / steps as f32)));
        }
        if b.has("stop") {
            let stop = b.formula("stop", 0.0)?;
            if let Some(k) = (2..=steps).find(|&k| stop.num(&t(k).at(l.at[k])) > 0.0) {
                l.at.truncate(k + 1);
                l.up.truncate(k + 1);
            }
        }
        if let Some(twist) = &twist {
            let steps = l.at.len() - 1;
            for k in 0..=steps {
                let way = (l.at[(k + 1).min(steps)] - l.at[k.saturating_sub(1)]).normalize_or(Vec3::Y);
                l.up[k] = Quat::from_axis_angle(way, twist.num(&t(k)).to_radians()) * l.up[k];
            }
        }
        all.push(l);
    }
    lines(b, all)
}

/// Lines and points stretched outward and upward from the origin, so that the farthest is `wide` from the upright and the highest `high` up.
/// `squeeze` is the least and most they are stretched outward: below the least only the far ends come in, and the shape near the middle stays.
pub(super) fn fit(b: &Block) -> Res<Thing> {
    let mut out = b.own("what")?;
    if !out.skin.m.positions.is_empty() || !out.copies.is_empty() || out.solid.is_some() {
        return Err("what: only lines and points can be fitted".into());
    }
    let all = || out.lines.iter().flat_map(|l| l.at.iter().copied()).chain(out.points.iter().map(|p| p.at));
    let (far, top) = all().fold((0.0f32, 0.0f32), |(r, h), p| (r.max(p.with_y(0.0).length()), h.max(p.y)));
    let (least, most) = (b.item("squeeze", 0, 0.0)?.num(&Place::default()), b.item("squeeze", 1, f32::MAX)?.num(&Place::default()));
    let edge = b.number("wide", far)?;
    let asked = if far > 1e-6 { edge / far } else { 1.0 };
    let (k, up) = (asked.clamp(least.min(most), most), if b.has("high") && top > 1e-6 { b.number("high", top)? / top } else { 1.0 });
    let free = 0.6 * edge;
    let go = |p: Vec3| {
        let r = p.with_y(0.0).length() * k;
        let pull = if asked >= least || r <= free { k } else { k * (free + (edge - free) * (1.0 - (-(r - free) / (edge - free).max(1e-6)).exp())) / r };
        Vec3::new(p.x * pull, p.y * up, p.z * pull)
    };
    let low = b.has("low").then(|| b.formula("low", 0.0)).transpose()?;
    let stop = b.has("stop").then(|| b.formula("stop", 0.0)).transpose()?;
    for l in &mut out.lines {
        let n = l.at.len() - 1;
        let seen = |k: usize, p: Vec3, thick: f32| l.place.with(T, k as f32 / n as f32).with(R, thick).at(p);
        l.at.iter_mut().for_each(|p| *p = go(*p));
        if let Some(stop) = &stop
            && let Some(k) = (2..=n).find(|&k| stop.num(&seen(k, l.at[k], l.thick[k])) > 0.0)
        {
            l.at.truncate(k + 1);
            l.up.truncate(k + 1);
            l.thick.truncate(k + 1);
        }
        if let Some(low) = &low {
            // What comes out of the ground is held only once it has risen.
            let mut risen = l.at[0].y >= 0.0;
            for k in 0..l.at.len() {
                let (p, low) = (l.at[k], low.num(&seen(k, l.at[k], l.thick[k])));
                risen |= p.y > low;
                if risen && k > 0 {
                    l.at[k].y = p.y.max(low);
                }
            }
        }
    }
    for p in &mut out.points {
        p.at = go(p.at);
        p.place = p.place.at(p.at);
    }
    Ok(out)
}

/// A line through given places.
pub(super) fn curve(b: &Block) -> Res<Thing> {
    let Some(NodeInput::List(l)) = b.inputs.get("through") else { return Err("`through` must be a list of places".into()) };
    let at = l.iter().enumerate().map(|(k, n)| Ok(b.bind(&format!("through.{k}"), n)?.at(&Place::default()))).collect::<Res<Vec<_>>>()?;
    let at = if b.has("steps") { rounded(&at, (b.number("steps", 32.0)? as usize).clamp(2, 4000)) } else { at };
    lines(b, vec![Line { place: place_of(0, 1), up: vec![Vec3::Y; at.len()], at, ..Default::default() }])
}

/// A smooth line through the places, in even steps. Sharp corners stay, with a step on each.
fn rounded(at: &[Vec3], steps: usize) -> Vec<Vec3> {
    let run = run_of(at);
    let total = run[run.len() - 1].max(1e-9);
    let keys: [Vec<[f32; 2]>; 3] = std::array::from_fn(|k| at.iter().zip(&run).map(|(p, r)| [r / total, p[k]]).collect());
    let mut ts: Vec<f32> = (0..=steps).map(|i| i as f32 / steps as f32).collect();
    // Where each stretch between two corners begins, and at which place.
    let mut fixed = vec![(0usize, 0.0f32)];
    for i in 1..at.len().max(2) - 1 {
        let u = run[i] / total;
        if (at[i] - at[i - 1]).normalize_or_zero().dot((at[i + 1] - at[i]).normalize_or_zero()) < 0.82 {
            let near = ((u * steps as f32).round() as usize).max(fixed[fixed.len() - 1].0 + 1);
            if near < steps {
                fixed.push((near, u));
            }
        }
    }
    fixed.push((steps, 1.0));
    for w in fixed.windows(2) {
        for k in w[0].0..=w[1].0 {
            ts[k] = w[0].1 + (w[1].1 - w[0].1) * (k - w[0].0) as f32 / (w[1].0 - w[0].0) as f32;
        }
    }
    ts.iter().map(|t| Vec3::from_array(std::array::from_fn(|k| curve_at(&keys[k], *t)))).collect()
}

/// A smooth curve through `points` that never swings past them.
fn curve_at(points: &[[f32; 2]], t: f32) -> f32 {
    let Some(i) = points.windows(2).position(|w| t <= w[1][0]) else {
        return points.last().map_or(1.0, |p| p[1]);
    };
    let slope = |j: usize| (points[j + 1][1] - points[j][1]) / (points[j + 1][0] - points[j][0]).max(1e-6);
    let steep = |j: usize| {
        let (a, b) = (slope(j.max(1) - 1), slope(j.min(points.len() - 2)));
        if a * b <= 0.0 { 0.0 } else { 2.0 * a * b / (a + b) }
    };
    let ([x0, y0], [x1, y1]) = (points[i], points[i + 1]);
    let h = (x1 - x0).max(1e-6);
    let u = ((t - x0) / h).clamp(0.0, 1.0);
    let (u2, u3) = (u * u, u * u * u);
    (2.0 * u3 - 3.0 * u2 + 1.0) * y0 + (u3 - 2.0 * u2 + u) * h * steep(i) + (3.0 * u2 - 2.0 * u3) * y1 + (u3 - u2) * h * steep(i + 1)
}

/// Lines drawn on a surface.
pub(super) fn project(b: &Block) -> Res<Thing> {
    let (steps, count) = counts(b)?;
    let on = b.thing("on")?;
    let (along, round, side) = (b.formula("along", 0.0)?, b.formula("round", 0.0)?, b.formula("side", 0.0)?);
    let skin = on.meshed();
    let all = (0..count).map(|i| {
        let place = place_of(i, count);
        let mut l = Line { place, ..Default::default() };
        for k in 0..=steps {
            let p = place.with(T, k as f32 / steps as f32);
            if let Some((at, out, _, _)) = skin.find(along.num(&p), round.num(&p), side.num(&p)) {
                l.at.push(at);
                l.up.push(out);
            }
        }
        l
    });
    lines(b, all.collect())
}

/// One row of a swept surface before it is carried round.
struct Row {
    at: Vec3,
    frame: [Vec3; 2],
    /// For a profile: distance from the axis, in place of the radius.
    out: Option<f32>,
    /// What a dome leaves of the radius.
    share: f32,
    v: f32,
    t: f32,
    band: (f32, f32),
    side: f32,
}

/// Carries a cross-section along a line.
pub(super) fn sweep(b: &Block) -> Res<Thing> {
    skin_of(b, false)
}

/// Turns an outline round the upright axis.
pub(super) fn revolve(b: &Block) -> Res<Thing> {
    skin_of(b, true)
}

fn skin_of(b: &Block, turned: bool) -> Res<Thing> {
    let source = b.thing("line")?;
    if source.lines.is_empty() {
        return Ok(Thing::default());
    }
    let radius = b.formula("radius", if turned { 1.0 } else { 0.01 })?;
    if b.number("join", 0.0)? > 0.0 {
        // One skin for all of them, made once the whole plant is known.
        let wood = source.lines.clone();
        // It shapes the trunk. Limbs are as thick as their lines.
        let wide = b.inputs.get("radius").map(|n| b.bound("radius", n)).transpose()?;
        let one = |input: &str, k: usize| match b.inputs.get(input) {
            Some(NodeInput::List(l)) => l.get(k).map(|n| b.bound(&format!("{input}.{k}"), n)).transpose(),
            Some(n) if k == 0 => b.bound(input, n).map(Some),
            _ => Ok(None),
        };
        let bark = Bark { wide, soft: one("soft", 0)?, high: [one("high", 0)?, one("high", 1)?], sides: b.number("sides", 0.0)? as usize, ..Default::default() };
        return Ok(Thing { lines: wood.clone(), wood, bark, ..Default::default() });
    }
    let angle = b.formula("angle", 0.0)?;
    let section = b.has("section").then(|| Ok::<_, String>([b.item("section", 0, 0.0)?, b.item("section", 1, 0.0)?])).transpose()?;
    let given = b.has("radius");
    let panels = b.item("panels", 0, 1.0)?.num(&Place::default()).round().max(1.0) as usize;
    let long = b.item("panels", 1, 0.0)?.num(&Place::default());
    let sides = b.formula("sides", 12.0)?;
    let mut skin = Skin::default();
    let (mut spans, mut welds) = (Vec::with_capacity(source.lines.len()), 0u32);
    // How thick the first one is along its line, for the wind.
    let mut firm: Vec<(f32, f32)> = vec![];
    for l in &source.lines {
        spans.push((skin.m.positions.len() as u32, skin.m.positions.len() as u32));
        // A thin line needs fewer than a thick one.
        let sides = sides.num(&l.place.with(R, l.thick.first().copied().unwrap_or(0.0))).max(3.0);
        let sides = if b.scope.world.draft { (sides * 0.45).max(3.0) } else { sides };
        let across = ((sides / panels as f32).round() as usize).max(if panels > 1 { 2 } else { 3 });
        let around = across * panels;
        let run = run_of(&l.at);
        let total = run[run.len() - 1].max(1e-6);
        let rows = if turned { profile(b, l, &run)? } else { along(b, l, &run, long)? };
        if rows.len() < 2 {
            continue;
        }
        // Round the widest row, for metres round it.
        let place = |row: &Row, s: usize| {
            let a = s as f32 / around as f32;
            let mut p = l.place.with(T, row.t).with(A, a).with(V, row.v).with(BAND, row.band.0).with(P, row.band.1).with(SIDE, row.side).with(PANEL, (s / across) as f32).with(K, (s / across) as f32).with(Q, (s % across) as f32 / across as f32);
            p.element = l.place.element.wrapping_mul(0x1_0001) ^ (s % around) as u64 ^ ((row.v * 1e5) as u64) << 12;
            p
        };
        let lie: Vec<_> = rows.iter().map(|row| l.at(&run, row.t)).collect();
        let spots = |f: &dyn Fn(usize, Place) -> Place| -> Vec<Place> { rows.iter().enumerate().flat_map(|(i, row)| (0..around).map(move |s| f(i, place(row, s)))).collect() };
        let mut loops: Vec<Vec3> = if let Some([x, y]) = &section {
            let at = spots(&|i, p| p.at(rows[i].at).with(R, lie[i].3));
            x.many(&at).into_iter().zip(y.many(&at)).enumerate().map(|(k, (x, y))| {
                let (_, way, up, _) = lie[k / around];
                rows[k / around].at + up.cross(way) * x.x + up * y.x
            }).collect()
        } else {
            // A share of what the line says, or a radius of its own.
            let size: Vec<f32> = if given || rows.iter().any(|r| r.out.is_some()) {
                let at = spots(&|i, p| {
                    let p = p.at(rows[i].at);
                    match rows[i].out { Some(z) => p.with(R, z), None if turned => p, None => p.with(R, lie[i].3) }
                });
                radius.many(&at).into_iter().enumerate().map(|(k, v)| match rows[k / around].out { Some(z) => z * v.x, None if given => v.x, None => lie[k / around].3 }).collect()
            } else {
                (0..rows.len() * around).map(|k| lie[k / around].3).collect()
            };
            let turn: Vec<f32> = if b.has("angle") { angle.many(&spots(&|_, p| p)).into_iter().map(|a| a.x).collect() } else { (0..rows.len() * around).map(|k| (k % around) as f32 / around as f32).collect() };
            turn.into_iter().zip(size).enumerate().map(|(k, (a, size))| {
                let (row, a) = (&rows[k / around], a * TAU);
                row.at + (row.frame[0] * a.cos() + row.frame[1] * a.sin()) * (size * row.share)
            }).collect()
        };
        if !turned && section.is_none() {
            uncross(&mut loops, &rows.iter().map(|r| r.at).collect::<Vec<_>>());
        }
        let girth = rows.iter().enumerate().map(|(i, r)| (0..around).map(|s| loops[i * around + s].distance(r.at)).sum::<f32>() / around as f32).fold(0.0, f32::max) * TAU;
        if firm.is_empty() {
            firm = rows.iter().zip(loops.chunks(around)).map(|(r, ring)| {
                let flat: Vec<Vec2> = ring.iter().map(|p| Vec2::new((*p - r.at).dot(r.frame[0]), (*p - r.at).dot(r.frame[1]))).collect();
                (r.t, firmness(&flat))
            }).collect();
        }
        let (first, weld) = (skin.m.positions.len(), welds);
        welds += (rows.len() * around + 2) as u32;
        let mut grid = Grid { rows: vec![], across, panels };
        // Bands meet in two rows at one place, and a row without a radius is a single one.
        let mut ring = 0;
        let twin = |i: usize| i > 0 && !turned && rows[i].v == rows[i - 1].v;
        for (i, row) in rows.iter().enumerate() {
            ring = if twin(i) { ring } else { i };
            grid.rows.push((row.side, row.t, skin.m.positions.len() as u32));
            for panel in 0..panels {
                for s in 0..=across {
                    let k = panel * across + s;
                    let mut p = place(row, k.min(around - 1)).with(PANEL, panel as f32).with(K, panel as f32).with(Q, s as f32 / across as f32).with(A, k as f32 / around as f32);
                    p.of[U] = p.of[A] * girth;
                    p.of[R] = loops[i * around + k % around].distance(row.at);
                    p.chart = [girth, total];
                    let id = weld + (ring * around + if p.of[R] < 1e-7 { 0 } else { k % around }) as u32;
                    skin.corner(loops[i * around + k % around], Vec2::new(p.of[A], row.v / girth.max(1e-6)), 0, p, id);
                }
            }
        }
        // Faces between rows, then the two ends.
        let wide = panels * (across + 1);
        let mut faces: Vec<[u32; 3]> = Vec::with_capacity(rows.len() * around * 2);
        for i in 0..rows.len() - 1 {
            if twin(i + 1) {
                continue;
            }
            for k in 0..around {
                let c = (first + i * wide + k / across * (across + 1) + k % across) as u32;
                let d = c + wide as u32;
                // The two sides of a flat section are split alike, or they would cross where it is bent.
                let back = section.is_some() && k / across % 2 == 1;
                faces.extend(if back { [[c, c + 1, d], [c + 1, d + 1, d]] } else { [[c, c + 1, d + 1], [c, d + 1, d]] });
            }
        }
        if b.number("open", 0.0)? <= 0.0 {
            for (row, up) in [(0, false), (rows.len() - 1, true)] {
                let (r, base) = (&rows[row], first + row * wide);
                if section.is_some() && panels == 2 {
                    // A sheet with two sides: they are stitched together, for its end may be torn.
                    let side = |k: usize, j: usize| (base + k * (across + 1) + if k == 0 { j } else { across - j }) as u32;
                    for j in 0..across {
                        let [a, b, c, d] = [side(0, j), side(0, j + 1), side(1, j + 1), side(1, j)];
                        let all = [(j + 1 < across).then_some([a, b, c]), (j > 0).then_some([a, c, d])];
                        faces.extend(all.into_iter().flatten().map(|[a, b, c]| if up { [a, b, c] } else { [b, a, c] }));
                    }
                    continue;
                }
                let place = skin.place[base + across / 2];
                let uv = skin.m.uvs[base + across / 2];
                let tip = skin.corner(r.at, uv, 0, place, weld + (rows.len() * around) as u32 + u32::from(up));
                for k in 0..around {
                    let c = (base + k / across * (across + 1) + k % across) as u32;
                    faces.push(if up { [c, c + 1, tip] } else { [c + 1, c, tip] });
                }
            }
        }
        let at = |i: u32| skin.m.positions[i as usize] - rows[0].at;
        let volume: f32 = faces.iter().map(|t| at(t[0]).dot(at(t[1]).cross(at(t[2])))).sum();
        for t in faces {
            skin.face(if volume < 0.0 { [t[0], t[2], t[1]] } else { t });
        }
        skin.grid.push(grid);
        spans.last_mut().unwrap().1 = skin.m.positions.len() as u32;
    }
    skin.smooth();
    let l = &source.lines[0];
    // What was made of a line says how firm it is: a flat leaf bends easily, however wide. A thinner line is so on purpose.
    let thin = l.thick.iter().all(|r| *r < 1e-4);
    let run = run_of(&l.at);
    let thick = |k: usize| firm.iter().min_by(|a, b| (a.0 - run[k] / run[run.len() - 1].max(1e-6)).abs().total_cmp(&(b.0 - run[k] / run[run.len() - 1].max(1e-6)).abs())).map_or(0.0, |f| f.1);
    let sways = (!turned).then(|| Stem { line: l.at.clone(), radius: l.thick.iter().enumerate().map(|(k, r)| if thin { thick(k) } else { r.min(thick(k)) }.max(1e-4)).collect(), ..Default::default() });
    Ok(Thing { skin, lines: source.lines.clone(), sways, spans, ..Default::default() })
}

/// The radius of a round rod that bends as easily as one with this section does over its weak side. Corners stand on the round
/// skin that they are meant to draw, so a ring of five counts as much as one of thirty.
fn firmness(ring: &[Vec2]) -> f32 {
    let n = ring.len();
    let (mut area, mut mid, mut xx, mut yy, mut xy) = (0.0f32, Vec2::ZERO, 0.0, 0.0, 0.0);
    // Counted from a corner in units of the section's size, so that a thin leaf does not drown in rounding.
    let size = ring.iter().map(|p| p.distance(ring[0])).fold(0.0, f32::max).max(1e-9);
    for k in 0..n {
        let (a, b) = ((ring[k] - ring[0]) / size, (ring[(k + 1) % n] - ring[0]) / size);
        let c = a.perp_dot(b);
        area += c / 2.0;
        mid += (a + b) * c / 6.0;
        xx += c * (a.x * a.x + a.x * b.x + b.x * b.x) / 12.0;
        yy += c * (a.y * a.y + a.y * b.y + b.y * b.y) / 12.0;
        xy += c * (a.x * b.y + 2.0 * a.x * a.y + 2.0 * b.x * b.y + b.x * a.y) / 24.0;
    }
    if area.abs() < 1e-9 {
        return 0.0;
    }
    mid /= area;
    let sign = area.signum();
    let (xx, yy, xy) = (sign * (xx - area * mid.x * mid.x), sign * (yy - area * mid.y * mid.y), sign * (xy - area * mid.x * mid.y));
    let weak = (0.5 * (xx + yy) - (0.25 * (xx - yy).powi(2) + xy * xy).sqrt()).max(0.0);
    let turn = TAU / n as f32;
    let round = n as f32 / 24.0 * turn.sin() * (2.0 + turn.cos());
    size * (weak / round.max(1e-6)).powf(0.25)
}

/// Rows of a cross-section carried along a line, where the bands of its chart begin and end among them.
fn along(b: &Block, l: &Line, run: &[f32], long: f32) -> Res<Vec<Row>> {
    let total = run[run.len() - 1].max(1e-9);
    let dome = b.number("dome", 0.0)?.min(total * 0.9);
    let body = total - dome;
    let slow = if b.scope.world.draft { 2.5 } else { 1.0 };
    let mut vs: Vec<(f32, f32, f32, f32)> = Vec::new();
    if b.has("step") || long > 0.0 {
        let step = b.number("step", long.max(0.01) * 0.25)?.max(1e-5) * slow;
        let bands = if long > 0.0 { (body / long).ceil().max(1.0) as usize } else { 1 };
        for k in 0..bands {
            let (from, to) = if long > 0.0 { (k as f32 * long, ((k + 1) as f32 * long).min(body)) } else { (0.0, body) };
            let n = ((to - from) / step).ceil().max(1.0) as usize;
            for i in 0..=n {
                let v = from + (to - from) * i as f32 / n as f32;
                vs.push((v, 1.0, k as f32, if long > 0.0 { (v - from) / long } else { v / body }));
            }
        }
        vs.dedup_by(|a, b| a.2 == b.2 && a.0 == b.0);
    } else if b.has("rings") {
        let n = (b.number("rings", 8.0)? / slow).max(2.0) as usize;
        let pace = b.has("pace").then(|| b.formula("pace", 0.0)).transpose()?;
        vs.extend((0..n).map(|i| {
            let t = i as f32 / (n - 1) as f32;
            let t = pace.as_ref().map_or(t, |f| f.num(&l.place.with(T, t)).clamp(0.0, 1.0));
            (body * t, 1.0, 0.0, t)
        }));
    } else {
        vs.extend(run.iter().filter(|v| **v <= body).map(|v| (*v, 1.0, 0.0, v / total)));
    }
    if dome > 0.0 {
        let (_, _, band, p) = vs[vs.len() - 1];
        for k in 1..=10 {
            let a = k as f32 / 10.0 * FRAC_PI_2 * 0.96;
            let up = dome * a.sin();
            vs.push((body + up, a.cos(), band, p + if long > 0.0 { up / long } else { 0.0 }));
        }
    }
    let at: Vec<Vec3> = vs.iter().map(|v| l.at(run, v.0 / total).0).collect();
    // Two rows at one place would leave the frame between them without a direction.
    let mut own: Vec<Vec3> = at.clone();
    own.dedup();
    let frames = compute_rmf_frames(&own, Vec3::Z);
    let mut k = 0;
    Ok(vs
        .iter()
        .zip(&at)
        .map(|(v, at)| {
            if k + 1 < own.len() && own[k] != *at {
                k += 1;
            }
            Row { at: *at, frame: [frames[k].1, frames[k].2], out: None, share: v.1, v: v.0, t: v.0 / total, band: (v.2, v.3), side: 0.0 }
        })
        .collect())
}

/// Rows of an outline carried round the upright axis: `z` is its distance from it. With `thick`, back again on the inside.
fn profile(b: &Block, l: &Line, run: &[f32]) -> Res<Vec<Row>> {
    let (total, thick) = (run[run.len() - 1], b.formula("thick", 0.0)?);
    let n = l.at.len();
    let row = |p: Vec3, v: f32, side: f32| Row { at: Vec3::Y * p.y, frame: [Vec3::Z, Vec3::X], out: Some(p.z.max(0.0)), share: 1.0, v, t: v / total, band: (0.0, v / total), side };
    let mut rows: Vec<Row> = (0..n).map(|i| row(l.at[i], run[i], 0.0)).collect();
    if b.has("thick") {
        let way = |i: usize| (l.at[(i + 1).min(n - 1)] - l.at[i.saturating_sub(1)]).with_x(0.0).normalize_or(Vec3::Z);
        // Inward is to the right of the way out.
        let inner = |i: usize| Vec3::new(0.0, -way(i).z, way(i).y);
        let deep = |i: usize| thick.num(&l.place.with(T, run[i] / total).with(R, l.at[i].z));
        let (end, d, t) = (l.at[n - 1], way(n - 1), deep(n - 1));
        rows.push(row(end + d * (t * 0.24) + inner(n - 1) * (t * 0.38), total, 0.0));
        rows.push(row(end + d * (t * 0.05) + inner(n - 1) * (t * 0.85), total, 1.0));
        rows.extend((0..n).rev().map(|i| row(l.at[i] + inner(i) * deep(i), run[i], 1.0)).filter(|r| r.out > Some(0.0)));
    }
    Ok(rows)
}

/// The whole width of a sheet in its middle.
fn left_right(b: &Block, p: &Place) -> Res<f32> {
    Ok(b.formula("left", 0.02)?.num(p) + b.formula("right", 0.02)?.num(p))
}

/// A sheet with several columns on either side of its line: it can hang, wave, and reach ahead at its edges.
fn broad(b: &Block, source: &Thing) -> Res<Thing> {
    let (width, form) = (b.several(&[("left", 0.0), ("right", 0.0)])?, b.several(&[("ahead", 0.0), ("fold", 0.0), ("lift", 0.0)])?);
    let few = if b.scope.world.draft { 0.5 } else { 1.0 };
    let pace = b.has("pace").then(|| b.formula("pace", 0.0)).transpose()?;
    // Where the columns stand between the line (0) and the edge (1).
    let across: Vec<f32> = match b.inputs.get("columns") {
        Some(NodeInput::List(l)) if b.scope.world.draft => (0..2).map(|k| b.item("columns", k * (l.len() - 1), 0.0).map(|f| f.num(&Place::default()))).collect::<Res<_>>()?,
        Some(NodeInput::List(l)) => (0..l.len()).map(|k| b.item("columns", k, 0.0).map(|f| f.num(&Place::default()))).collect::<Res<_>>()?,
        _ => {
            let side = (b.number("columns", 4.0)? * few).round().clamp(1.0, 64.0) as usize;
            if b.has("cuts") {
                return split(b, source, side.max(2));
            }
            (0..=side).map(|j| (j as f32 / side as f32).powf(0.85)).collect()
        }
    };
    let side = across.len().max(2) - 1;
    let (mut skin, mut sheets) = (Skin::default(), vec![]);
    // The lower side meets the upper one at its edges and lies so far below it in the middle.
    let back = if b.scope.world.draft { 0.0 } else { b.number("back", 0.0)? };
    for (l, under) in source.lines.iter().flat_map(|l| (0..if back > 0.0 { 2u8 } else { 1 }).map(move |u| (l, f32::from(u)))) {
        let run = run_of(&l.at);
        let total = run[run.len() - 1].max(1e-9);
        let rings = if b.has("rings") { (b.number("rings", 12.0)? * few).round().clamp(2.0, 2000.0) as usize } else { l.at.len() - 1 };
        let (first, weld) = (skin.m.positions.len() as u32, skin.weld.last().map_or(0, |w| w + 1));
        let all = 2 * side + 1;
        let mut grid = Grid { rows: vec![], across: all - 1, panels: 1 };
        let mut ts: Vec<f32> = (0..=rings).map(|i| i as f32 / rings as f32).collect();
        if let Some(f) = &pace {
            ts = f.many(&ts.iter().map(|t| l.place.with(T, *t)).collect::<Vec<_>>()).into_iter().map(|t| t.x.clamp(0.0, 1.0)).collect();
        }
        let rows: Vec<Place> = ts.iter().enumerate().map(|(i, t)| Place { element: splitmix64(l.place.element ^ (i as u64) << 20), ..l.place }.with(T, *t).with(V, t * total).with(SIDE, under)).collect();
        let wides: Vec<[f32; 2]> = width.many_of::<2>(&rows).into_iter().map(|w| w.map(|v| v.x.max(0.0))).collect();
        let over = |j: usize| across[j.abs_diff(side)] * if j < side { -1.0 } else { 1.0 };
        let spots: Vec<Place> = rows.iter().zip(&wides).flat_map(|(p, wide)| (0..all).map(move |j| (p, wide, over(j)))).map(|(p, wide, s)| p.with(U, s * wide[usize::from(s > 0.0)]).with(Q, 0.5 + 0.5 * s)).collect();
        let forms = form.many_of::<3>(&spots);
        for (i, (t, wide)) in ts.into_iter().zip(wides).enumerate() {
            grid.rows.push((0.0, t, skin.m.positions.len() as u32));
            for j in 0..all {
                let (s, q) = (over(j), spots[i * all + j]);
                let (x, [ahead, fold, lift]) = (q.of[U], forms[i * all + j].map(|v| v.x));
                // Beyond an end the line goes on straight.
                let far = t * total + ahead;
                let (at, way, up, _) = l.at(&run, (far / total).clamp(0.0, 1.0));
                let at = at + way * (far - far.clamp(0.0, total));
                let a = fold.to_radians();
                let at = at + up.cross(way) * (x * a.cos()) + up * (x.abs() * a.sin() + lift - under * back * (1.0 - s.abs()));
                skin.corner(at, Vec2::new(0.5 + 0.5 * s, t), 1, Place { chart: [2.0 * wide[0].max(wide[1]), total], ..q }.at(at), weld + (i * all + j) as u32);
            }
        }
        for i in 0..rings {
            for j in 0..all - 1 {
                let (a, d) = (first + (i * all + j) as u32, first + ((i + 1) * all + j) as u32);
                for t in [[a, a + 1, d + 1], [a, d + 1, d]] {
                    skin.face(if under > 0.0 { [t[0], t[2], t[1]] } else { t });
                }
            }
        }
        skin.grid.push(grid);
        sheets.push((first, rings, under, total));
    }
    // Shaded as finely as it was laid out. Only its edge needs that many corners.
    skin.smooth();
    skin.m.indices.clear();
    for (first, rings, under, total) in sheets {
        let kept: Vec<Vec<u32>> = (0..=2 * side).map(|j| inner_rows(&skin.m.positions[first as usize..], j, side, rings, 0.004 * total)).collect();
        for (j, two) in kept.windows(2).enumerate() {
            let [l, r] = [0, 1].map(|k| move |i: u32| first + i * (2 * side + 1) as u32 + (j + k) as u32);
            // Up between the two columns, always from the one that lags behind.
            let (mut a, mut d) = (0, 0);
            while a + 1 < two[0].len() || d + 1 < two[1].len() {
                let half = |rows: &[u32], i: usize| rows.get(i + 1).map_or(u32::MAX, |next| rows[i] + next);
                let t = if half(&two[1], d) <= half(&two[0], a) {
                    d += 1;
                    [l(two[0][a]), r(two[1][d - 1]), r(two[1][d])]
                } else {
                    a += 1;
                    [l(two[0][a - 1]), r(two[1][d]), l(two[0][a])]
                };
                skin.face(if under > 0.0 { [t[0], t[2], t[1]] } else { t });
            }
        }
    }
    let l = &source.lines;
    let sways = l.first().map(|l| Stem { line: l.at.clone(), radius: l.thick.iter().map(|r| r.max(1e-4)).collect(), ..Default::default() });
    Ok(Thing { skin, lines: l.clone(), sways, ..Default::default() })
}

/// The rows at which column `j` of a sheet needs a corner: all of them at the edge, and further in only those without which the
/// surface would move, by `far` or by a quarter of the way to the next column.
fn inner_rows(at: &[Vec3], j: usize, side: usize, rings: usize, far: f32) -> Vec<u32> {
    if j == 0 || j == 2 * side {
        return (0..=rings as u32).collect();
    }
    let p = |i: usize, j: usize| at[i * (2 * side + 1) + j];
    let out = if j < side { j - 1 } else { j + 1 };
    let near = |i: usize| (0.25 * p(i, j).distance(p(i, out))).min(far);
    let (mut rows, mut last) = (vec![0], 0);
    while last < rings {
        let straight = |end: &usize| (last + 1..*end).all(|i| p(i, j).distance(p(last, j).lerp(p(*end, j), (i - last) as f32 / (*end - last) as f32)) <= near(i));
        last = (last + 2..=(last + 4).min(rings)).take_while(straight).last().unwrap_or(last + 1);
        rows.push(last as u32);
    }
    rows
}

/// A sheet that is split from its edges toward the line: `cuts` strips on either side, `cut` deep. `gap` opens them, `tips` rounds
/// them, and by `droop` they hang.
fn split(b: &Block, source: &Thing, side: usize) -> Res<Thing> {
    let all = [("left", 0.0), ("right", 0.0), ("fold", 0.0), ("ahead", 0.0), ("lift", 0.0), ("cut", 0.5), ("droop", 0.0)];
    let field = b.several(&all)?;
    let (cuts, gap, tips) = (b.number("cuts", 5.0)?.round().max(1.0) as usize, b.number("gap", 0.1)?, b.number("tips", 0.0)?);
    let rings = b.number("rings", 40.0)? * if b.scope.world.draft { 0.5 } else { 1.0 };
    let mut rng = sylva_core::LineageRng::new(b.seed);
    let mut skin = Skin::default();
    for l in &source.lines {
        let run = run_of(&l.at);
        let total = run[run.len() - 1].max(1e-9);
        for sign in [-1.0f32, 1.0] {
            // Where it is split and how deep.
            let mut ends = vec![(0.0f32, 0.0f32)];
            for i in 1..cuts {
                let t = ((i as f32 + rng.signed() * 0.3) / cuts as f32).clamp(0.01, 0.99);
                let p = Place { element: rng.next_u64(), ..l.place }.with(T, t).with(SIDE, sign);
                ends.push((t, field.all::<7>(&p)[5].x.clamp(0.0, 0.97)));
            }
            ends.push((1.0, 0.0));
            for w in ends.windows(2) {
                let (from, to) = (w[0], w[1]);
                let columns = (((to.0 - from.0) * rings).ceil() as usize).max(if tips > 0.0 { 4 } else { 2 });
                let cut = from.1.max(to.1) > 0.01;
                let (hang, short, twist) = if cut { (rng.next_f32().powi(2), 1.0 - 0.12 * rng.next_f32(), rng.signed()) } else { (0.0, 1.0, 0.0) };
                let (first, weld) = (skin.m.positions.len() as u32, skin.weld.last().map_or(0, |w| w + 1));
                let own = rng.next_u64();
                for k in 0..=columns {
                    let q = k as f32 / columns as f32;
                    let mix = |a: f32, b: f32, t: f32| a + (b - a) * t;
                    let (t, depth) = (mix(from.0, to.0, q), mix(from.1, to.1, q));
                    let (mut x, mut y, mut s0) = (0.0f32, 0.0f32, 0.0f32);
                    for j in 0..=side {
                        let s = (j as f32 / side as f32).powf(0.85);
                        let open = if depth > 0.0 { sylva_core::formula::smooth((s - 1.0 + depth) / depth.max(0.05) * 1.3) } else { 0.0 };
                        // Toward its end a strip narrows.
                        let narrow = if cut { gap * open + tips * (1.0 - gap) * ((s - 0.6) / 0.4).clamp(0.0, 1.0).powi(3) } else { 0.0 };
                        let tt = mix(t, 0.5 * (from.0 + to.0), narrow.min(0.96));
                        let p = Place { element: own, ..l.place }.with(T, t).with(V, t * total).with(Q, 0.5 + 0.5 * sign * s).with(SIDE, sign);
                        let [left, right, fold, _, lift, _, droop] = field.all::<7>(&p).map(|v| v.x);
                        let half = if sign < 0.0 { left } else { right }.max(0.0) * short;
                        let ahead = field.all::<7>(&p.with(T, tt).with(V, tt * total))[3].x;
                        let angle = (fold - if cut { droop * (0.25 + hang) * open * s } else { 0.0 }).to_radians();
                        x += half * (s - s0) * angle.cos();
                        y += half * (s - s0) * angle.sin();
                        s0 = s;
                        let far = tt * total + ahead;
                        let (at, way, up, _) = l.at(&run, (far / total).clamp(0.0, 1.0));
                        let at = at + way * (far - far.clamp(0.0, total)) + up.cross(way) * (sign * x) + up * (y + lift + twist * 0.1 * open * half * (q - 0.5));
                        let chart = [2.0 * half, total];
                        skin.corner(at, Vec2::new(0.5 + 0.5 * sign * s, tt), 1, Place { chart, ..p.with(U, sign * x) }.at(at), weld + (k * (side + 1) + j) as u32);
                    }
                }
                let row = side + 1;
                for k in 0..columns {
                    for j in 0..side {
                        let [a, b, c, d] = [k * row + j, k * row + j + 1, (k + 1) * row + j + 1, (k + 1) * row + j].map(|i| first + i as u32);
                        for t in if sign > 0.0 { [[a, b, c], [a, c, d]] } else { [[a, c, b], [a, d, c]] } {
                            skin.face(t);
                        }
                    }
                }
            }
        }
    }
    skin.smooth();
    let l = &source.lines;
    let sways = l.first().map(|l| Stem { line: l.at.clone(), radius: l.thick.iter().map(|r| r.max(1e-4)).collect(), ..Default::default() });
    Ok(Thing { skin, lines: l.clone(), sways, ..Default::default() })
}

pub(super) fn sheet(b: &Block) -> Res<Thing> {
    let source = b.thing("line")?;
    let (left, right, fold, ear, back) = (b.formula("left", 0.0)?, b.formula("right", 0.0)?, b.formula("fold", 0.0)?, b.formula("ear", 0.0)?, b.number("back", 0.0)?);
    let across = b.has("across").then(|| b.formula("across", 0.0)).transpose()?;
    if let Some(name) = b.word("scan").filter(|n| crate::surfaces::strips(n).is_none()) {
        // A whole leaf that was traced, laid along the line's length.
        let (Some(l), mut rng) = (source.lines.first(), sylva_core::LineageRng::new(b.seed)) else { return Ok(Thing::default()) };
        let total = run_of(&l.at).last().copied().unwrap_or(0.0);
        let p = l.place.with(T, 0.5);
        let usual = rng.range(2.5, 4.5);
        // `cuts` says about how many lobes there are to a side.
        let lobes = b.number("cuts", usual)?;
        let m = crate::surfaces::leaf(name, &mut rng, total, left_right(b, &p)?, lobes, 0.06, Vec3::ONE).ok_or(format!("no scan is called `{name}`"))?;
        let mut skin = Skin::default();
        for (i, v) in m.positions.iter().enumerate() {
            skin.corner(Vec3::new(v.x, v.z, -v.y), m.uvs[i], 1, Place { chart: [total, total], ..p.with(T, m.uvs[i].y) }, i as u32);
        }
        m.indices.as_chunks::<3>().0.iter().for_each(|t| skin.face(*t));
        skin.smooth();
        return Ok(Thing { skin, lines: source.lines.clone(), ..Default::default() });
    }
    let scan = b.word("scan").map(|s| crate::surfaces::strips(s).ok_or(format!("no scan is called `{s}`"))).transpose()?;
    if b.has("columns") || b.has("cuts") {
        return broad(b, &source);
    }
    let one = !b.has("left");
    // The picture's near side, with its ear, is on the right unless mirrored.
    let mirror = b.number("mirror", 0.0)? > 0.0;
    let mut skin = Skin::default();
    for (which, l) in source.lines.iter().enumerate() {
        let run = run_of(&l.at);
        let total = run[run.len() - 1].max(1e-9);
        let n = l.at.len();
        let seed = splitmix64(b.seed ^ which as u64);
        for under in 0..if back > 0.0 && !b.scope.world.draft { 2 } else { 1 } {
            let strip = scan.map(|s| {
                let of: Vec<_> = s.iter().filter(|s| s.under == (under == 1)).collect();
                of[(seed >> 8) as usize % of.len()]
            });
            let first = skin.m.positions.len() as u32;
            let weld = skin.weld.last().map_or(0, |w| w + 1);
            let places: Vec<Place> = (0..n).map(|i| l.place.with(T, run[i] / total).with(V, run[i]).with(SIDE, under as f32)).collect();
            let widest = places.iter().map(|p| left.num(p).max(right.num(p))).fold(1e-9, f32::max);
            for i in 0..n {
                let t = run[i] / total;
                let (_, way, up, _) = l.at(&run, t);
                let at = l.at[i];
                let mut p = places[i];
                p.element = splitmix64(l.place.element ^ (i as u64) << 20);
                let (mut lo, mut hi, mut uv, mut bow) = (left.num(&p).max(0.0), right.num(&p).max(0.0), [Vec2::new(0.0, t), Vec2::new(0.5, t), Vec2::new(1.0, t)], 0.0);
                if let Some(s) = strip {
                    let ([near, far], out) = s.half(t);
                    (lo, hi) = (lo * far, hi * near + ear.num(&p) * out);
                    // A narrower leaf shows only the middle of the picture, or that would be drawn out.
                    let share = (widest / total / s.slim()).min(1.0);
                    let c = s.at(t);
                    bow = c.bow * total * 0.6;
                    uv = [1, 0, -1].map(|k| c.uv(0).lerp(c.uv(k), share));
                    if mirror {
                        (lo, hi, bow) = (hi, lo, -bow);
                        uv.swap(0, 2);
                    }
                }
                let side = across.as_ref().map_or(up.cross(way), |a| a.at(&p)).normalize_or(Vec3::X);
                let face = if under == 1 { -up } else { up };
                // Both sides start from one point: they are one leaf, and the wind moves them as one.
                let at = at + side * bow - up * (back * under as f32 * f32::from(u8::from(i > 0)));
                let corners: &[(usize, f32)] = if one { &[(1, 0.0), (2, hi)] } else { &[(0, -lo), (1, 0.0), (2, hi)] };
                for &(k, x) in corners {
                    let q = p.with(U, x).with(Q, k as f32 * 0.5);
                    skin.corner(at + side * x + up * (x.abs() * fold.num(&q).to_radians().tan()), uv[k], 1, Place { chart: [widest, total], ..q }, weld + (i * 3 + k) as u32);
                }
                let c = corners.len() as u32;
                if i > 0 {
                    let (a, d) = (first + (i as u32 - 1) * c, first + i as u32 * c);
                    for k in 0..c - 1 {
                        for t in [[a + k, a + k + 1, d + k + 1], [a + k, d + k + 1, d + k]] {
                            let [x, y, z] = t.map(|i| skin.m.positions[i as usize]);
                            let flip = across.is_none() && (y - x).cross(z - x).dot(face) < 0.0;
                            skin.face(if flip { [t[0], t[2], t[1]] } else { t });
                        }
                    }
                }
            }
        }
    }
    skin.smooth();
    Ok(Thing { skin, lines: source.lines.clone(), ..Default::default() })
}

/// Lays a thing that stands upright along a line. What lies beyond an end goes on straight.
pub(super) fn bend(b: &Block) -> Res<Thing> {
    let mut out = b.own("what")?;
    let along = b.thing("along")?;
    let Some(l) = along.lines.first() else { return Ok(out) };
    if out.solid.is_some() && out.skin.m.positions.is_empty() {
        out.skin = out.meshed().into_owned();
    }
    out.solid = None;
    let run = run_of(&l.at);
    let total = run[run.len() - 1].max(1e-9);
    // Its foot there, and what the turn is.
    let at = |y: f32| {
        let (p, way, up, _) = l.at(&run, (y / total).clamp(0.0, 1.0));
        (p + way * (y - y.clamp(0.0, total)), Quat::from_mat3(&glam::Mat3::from_cols(up.cross(way), way, -up)))
    };
    let go = |p: Vec3| {
        let (foot, q) = at(p.y);
        (foot + q * p.with_y(0.0), q)
    };
    out.skin.m.positions.par_iter_mut().for_each(|p| *p = go(*p).0);
    out.skin.smooth();
    for p in &mut out.points {
        let (to, q) = go(p.at);
        (p.at, p.out, p.up) = (to, q * p.out, q * p.up);
        p.place = p.place.at(to).facing(p.out);
    }
    for m in &mut out.lines {
        m.up = m.at.iter().zip(&m.up).map(|(p, up)| go(*p).1 * *up).collect();
        m.at.iter_mut().for_each(|p| *p = go(*p).0);
    }
    for c in &mut out.copies {
        let (to, q) = go(c.at);
        (c.at, c.turn) = (to, (q * c.turn).normalize());
    }
    if let Some(s) = &mut out.sways {
        s.line.iter_mut().for_each(|p| *p = go(*p).0);
    }
    Ok(out)
}

pub(super) fn displace(b: &Block) -> Res<Thing> {
    let mut out = b.own("what")?;
    if !out.wood.is_empty() {
        // The skin of a tree is made last, so it takes the formula along.
        if b.has("lift") || b.has("along") {
            return Err("the bark of a tree goes only in or out: use `by` alone".into());
        }
        if let Some(by) = b.inputs.get("by").map(|n| b.bound("by", n)).transpose()? {
            out.bark.relief = Some(match out.bark.relief.take() { Some(f) => Formula::Op(Op::Add, vec![f, by]), None => by });
        }
        return Ok(out);
    }
    if out.skin.m.positions.is_empty() {
        out.skin = out.meshed().into_owned();
        out.solid = None;
    }
    let (by, lift, along) = (b.formula("by", 0.0)?, b.formula("lift", 0.0)?, b.has("along").then(|| b.formula("along", 0.0)).transpose()?);
    let s = &mut out.skin;
    let ways = along.map_or_else(|| s.m.normals.clone(), |a| a.many(&s.place));
    let mut moved: Vec<Vec3> = ways.into_iter().zip(by.many(&s.place)).zip(lift.many(&s.place)).map(|((way, by), lift)| way * by.x + Vec3::Y * lift.x).collect();
    // Corners at one place, such as those of a seam or in the middle of a lid, go the same way.
    let mut sum = vec![(Vec3::ZERO, 0.0f32); s.welds as usize];
    for (w, by) in s.weld.iter().zip(&moved) {
        let s = &mut sum[*w as usize];
        *s = (s.0 + *by, s.1 + 1.0);
    }
    moved.iter_mut().zip(&s.weld).for_each(|(by, w)| *by = sum[*w as usize].0 / sum[*w as usize].1);
    s.m.positions.iter_mut().zip(&moved).for_each(|(p, by)| *p += *by);
    s.smooth();
    Ok(out)
}

pub(super) fn paint(b: &Block) -> Res<Thing> {
    let mut out = b.own("what")?;
    if !out.wood.is_empty() {
        if let Some(colour) = b.inputs.get("colour").map(|n| b.bound("colour", n)).transpose()? {
            out.bark.colour = Some(colour);
        }
        return Ok(out);
    }
    if out.skin.m.positions.is_empty() {
        out.skin = out.meshed().into_owned();
        out.solid = None;
    }
    let mat = match b.word("to") {
        Some("wood") => Some(0),
        Some("leaf") => Some(1),
        Some("flesh") => Some(2),
        Some(other) => return Err(format!("to: `{other}` is not wood, leaf or flesh")),
        None => None,
    };
    let recipe = b.scope.world.recipe;
    // What the corners of an unshaded leaf or bark hold.
    let base = if mat == Some(1) { b.scope.handed("leaf").unwrap_or(Vec3::from_array(recipe.foliage.summer_color)) } else { Vec3::from_array(recipe.bark.base_color) };
    let painted = b.has("picture") || b.has("tile");
    let (colour, uv) = (b.formula("colour", 0.5)?, [b.item("uv", 0, 0.0)?, b.item("uv", 1, 0.0)?]);
    let tile = b.number("tile", 0.0)?;
    if mat == Some(2) && painted {
        return Err("only wood and leaf take a picture; flesh has its colour on the corners".into());
    }
    let s = &mut out.skin;
    if b.has("colour") {
        // A picture holds the colour already; the corners only shift it. Nothing reflects more light than it gets.
        let tint = b.formula("tint", 1.0)?;
        s.m.colors = if painted { tint.many(&s.place) } else { colour.many(&s.place) };
        s.m.colors.iter_mut().for_each(|c| *c = if painted { base * *c } else { c.clamp(Vec3::ZERO, Vec3::ONE) });
    }
    if b.has("uv") {
        s.m.uvs = uv[0].many(&s.place).into_iter().zip(uv[1].many(&s.place)).map(|(u, v)| Vec2::new(u.x, v.x)).collect();
    } else if tile > 0.0 {
        boxed(s, tile);
    }
    if let Some(mat) = mat {
        s.m.mat_ids.fill(mat);
    }
    if b.number("flat", 0.0)? > 0.0 {
        faceted(s);
    }
    Ok(out)
}

/// Plane faces with sharp edges: every face gets corners of its own.
fn faceted(s: &mut Skin) {
    let mut out = Skin::default();
    for t in s.m.indices.as_chunks::<3>().0 {
        let first = out.m.positions.len() as u32;
        for (k, i) in t.map(|i| i as usize).into_iter().enumerate() {
            out.corner(s.m.positions[i], s.m.uvs[i], s.m.mat_ids[i], s.place[i], first + k as u32);
            out.m.colors[first as usize + k] = s.m.colors[i];
        }
        out.face([first, first + 1, first + 2]);
    }
    out.smooth();
    *s = out;
}

/// A repeating picture seen from the side that each face looks to. Corners between two sides are doubled.
fn boxed(s: &mut Skin, tile: f32) {
    let mut out = Skin::default();
    let mut new: HashMap<(u32, u8), u32> = HashMap::new();
    for t in s.m.indices.as_chunks::<3>().0 {
        let way = t.iter().map(|&i| s.m.normals[i as usize]).sum::<Vec3>();
        let k = way.abs().max_position() as u8;
        let ids = t.map(|i| {
            *new.entry((i, k)).or_insert_with(|| {
                let (i, p) = (i as usize, s.m.positions[i as usize]);
                let uv = match k { 0 => Vec2::new(p.z, p.y), 1 => Vec2::new(p.x, p.z), _ => Vec2::new(p.x, p.y) } / tile;
                let id = out.corner(p, uv, s.m.mat_ids[i], s.place[i], s.weld[i]);
                out.m.colors[id as usize] = s.m.colors[i];
                id
            })
        });
        out.m.indices.extend(ids);
    }
    out.smooth();
    *s = out;
}

/// A layer on a surface: `deep` metres thick where `where` is 1, thinning out to where it is 0. Only the layer, closed on all sides.
pub(super) fn coat(b: &Block) -> Res<Thing> {
    let what = b.thing("what")?;
    let skin = what.whole();
    let (deep, keep) = (b.formula("deep", 0.05)?, b.has("where").then(|| b.formula("where", 1.0)).transpose()?);
    // What corners at one place share, so that the layer does not tear along seams and edges.
    let n = skin.welds as usize;
    let (mut way, mut thick) = (vec![Vec3::ZERO; n], vec![0.0f32; n]);
    for (i, w) in skin.weld.iter().enumerate() {
        way[*w as usize] += skin.m.normals[i];
        // Without a word on it, it lies on what faces up, like snow.
        let share = keep.as_ref().map_or_else(|| sylva_core::formula::smooth((skin.m.normals[i].y - 0.35) / 0.4), |k| k.num(&skin.place[i]).clamp(0.0, 1.0));
        thick[*w as usize] = thick[*w as usize].max(share * deep.num(&skin.place[i]).max(0.0));
    }
    let most = thick.iter().copied().fold(0.0, f32::max);
    let mut out = Thing { still: what.still, ..Default::default() };
    let mut new: HashMap<(u32, bool), u32> = HashMap::new();
    for t in skin.m.indices.as_chunks::<3>().0 {
        if t.iter().all(|i| thick[skin.weld[*i as usize] as usize] <= 1e-3 * most) {
            continue;
        }
        let mut side = |top: bool| t.map(|i| {
            *new.entry((i, top)).or_insert_with(|| {
                let w = skin.weld[i as usize] as usize;
                // Its rim and its underside are hidden just below the surface.
                let high = if top && thick[w] > 1e-3 * most { thick[w] } else { -0.15 * most };
                let i = i as usize;
                out.skin.corner(skin.m.positions[i] + way[w].normalize_or(Vec3::Y) * high, skin.m.uvs[i], skin.m.mat_ids[i], skin.place[i], 2 * w as u32 + u32::from(top && thick[w] > 1e-3 * most))
            })
        });
        let ([a, b, c], [d, e, f]) = (side(true), side(false));
        out.skin.face([a, b, c]);
        out.skin.face([d, f, e]);
    }
    out.skin.smooth();
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_flat_section_is_as_firm_as_its_weak_side() {
        let ring = |n: usize, a: f32, b: f32| (0..n).map(|k| Vec2::from_angle(k as f32 / n as f32 * TAU) * Vec2::new(a, b)).collect::<Vec<_>>();
        for n in [3, 5, 24] {
            assert!((firmness(&ring(n, 0.02, 0.02)) - 0.02).abs() < 1e-4, "a round stem of {n} sides");
        }
        // An ellipse resists as its width and the cube of its thickness, whichever way it lies.
        let want = (0.02f32 * 0.002f32.powi(3)).powf(0.25);
        for flat in [ring(24, 0.02, 0.002), ring(24, 0.002, 0.02)] {
            assert!((firmness(&flat) / want - 1.0).abs() < 0.01);
        }
    }
}
