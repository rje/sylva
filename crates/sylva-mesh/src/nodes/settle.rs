//! Lets things fall and come to rest.

use super::*;
use glam::{IVec2, Vec3Swizzles};
use rayon::prelude::*;

/// Points all over a surface, no further apart than about `gap`.
fn cover(m: &MeshData, size: Vec3, gap: f32) -> Vec<Vec3> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    let mut put = |p: Vec3| {
        if seen.insert((p * size / (0.5 * gap)).round().as_ivec3()) {
            out.push(p);
        }
    };
    for t in m.indices.as_chunks::<3>().0 {
        let [a, b, c] = t.map(|i| m.positions[i as usize]);
        let long = [(a, b), (b, c), (c, a)].iter().map(|(a, b)| ((*a - *b) * size).length()).fold(0.0, f32::max);
        let n = ((long / gap).ceil() as usize).clamp(1, 200);
        for i in 0..=n {
            for j in 0..=n - i {
                let (u, v) = (i as f32 / n as f32, j as f32 / n as f32);
                put(a * (1.0 - u - v) + b * u + c * v);
            }
        }
    }
    out
}

/// A thing on its way down.
#[derive(Clone, Copy)]
struct Pose {
    at: Vec3,
    turn: Quat,
}

/// The copies of `what` fall one after the other, the lowest first, onto the ground, onto `on` and onto each other. Each tips and slides to where it lies lower, until there is no such place near by.
pub(super) fn settle(b: &Block) -> Res<Thing> {
    let mut out = Arc::unwrap_or_clone(b.thing("what")?);
    if out.copies.is_empty() {
        return Err("what: only copies can fall; put the thing somewhere with `copy` first".into());
    }
    let (tip, grip, sink) = (b.number("tip", 1.0)? > 0.0, b.number("grip", 0.6)?.max(0.0), b.formula("sink", 0.0)?);
    let mut known: HashMap<*const Thing, Arc<Skin>> = HashMap::new();
    let skins: Vec<Arc<Skin>> = out.copies.iter().map(|c| known.entry(Arc::as_ptr(&c.piece)).or_insert_with(|| Arc::new(c.piece.whole().into_owned())).clone()).collect();
    // How wide each is, and how low it starts.
    let start: Vec<Option<(f32, f32)>> = out.copies.iter().zip(&skins).map(|(c, s)| {
        let all = s.m.positions.iter().map(|p| c.at + c.turn * (*p * c.size));
        all.map(|p| (p, p)).reduce(|a, b| (a.0.min(b.0), a.1.max(b.1))).map(|(lo, hi)| ((hi - lo).max_element(), lo.y))
    }).collect();
    let mut order: Vec<usize> = (0..start.len()).filter(|i| start[*i].is_some_and(|s| s.0 > 0.0)).collect();
    order.sort_by(|a, b| start[*a].unwrap().1.total_cmp(&start[*b].unwrap().1).then(a.cmp(b)));
    if order.is_empty() {
        return Ok(out);
    }
    let usual = order.iter().map(|i| start[*i].unwrap().0).sum::<f32>() / order.len() as f32 / 16.0;
    let cell = b.number("cell", usual)?.max(1e-4);
    let on = |p: Vec3| (p.xz() / cell).round().as_ivec2();
    // How high whatever lies there reaches. Where there is nothing, the ground is at 0.
    let mut high: sylva_core::quick::HashMap<IVec2, f32> = Default::default();
    if b.has("on") {
        for p in cover(&b.thing("on")?.whole().m, Vec3::ONE, 0.7 * cell) {
            high.entry(on(p)).and_modify(|h| *h = h.max(p.y)).or_insert(p.y);
        }
    }
    for i in order {
        let (c, m, wide) = (&mut out.copies[i], &skins[i].m, start[i].unwrap().0);
        let size = c.size;
        let points: Vec<Vec3> = cover(m, size, cell).into_iter().map(|p| p * size).collect();
        // The middle of what it encloses, or of its surface if it encloses nothing.
        let (sum, volume) = m.indices.as_chunks::<3>().0.iter().fold((Vec3::ZERO, 0.0), |(s, v), t| {
            let [a, b, c] = t.map(|i| m.positions[i as usize] * size);
            let six = a.dot(b.cross(c));
            (s + (a + b + c) * 0.25 * six, v + six)
        });
        let heavy = if volume.abs() > 1e-4 * wide.powi(3) { sum / volume } else { points.iter().sum::<Vec3>() / points.len() as f32 };
        // Straight down until it touches; and how high its middle is then.
        let fall = |p: Pose| {
            let gap = points.iter().map(|q| p.at + p.turn * *q).map(|q| q.y - high.get(&on(q)).copied().unwrap_or(0.0)).fold(f32::INFINITY, f32::min);
            let p = Pose { at: p.at - Vec3::Y * gap, ..p };
            (p, (p.at + p.turn * heavy).y)
        };
        let mut now = fall(Pose { at: c.at, turn: c.turn });
        let mut step = if tip { 0.4f32 } else { 0.0 };
        for _ in 0..80 {
            if step < 0.03 {
                break;
            }
            let middle = now.0.at + now.0.turn * heavy;
            let tries: Vec<(Pose, f32)> = (0..16).into_par_iter().map(|k| {
                let (s, c) = (k as f32 * std::f32::consts::FRAC_PI_4).sin_cos();
                if k < 8 {
                    // It tips over about its middle, which moves on as if it rolled.
                    let turn = Quat::from_axis_angle(Vec3::new(s, 0.0, -c), step);
                    let on = Vec3::new(c, 0.0, s) * step * (now.1 - (middle.y - 0.3 * wide).max(0.0)).min(0.5 * wide);
                    let next = fall(Pose { at: middle + on + turn * (now.0.at - middle), turn: (turn * now.0.turn).normalize() });
                    (next.0, next.1 + 0.1 * grip * on.length())
                } else {
                    // Sliding takes a slope that is steeper than its grip.
                    let on = Vec3::new(c, 0.0, s) * step * 0.4 * wide;
                    let next = fall(Pose { at: now.0.at + on, ..now.0 });
                    (next.0, next.1 + grip * on.length())
                }
            }).collect();
            let best = tries.into_iter().min_by(|a, b| a.1.total_cmp(&b.1)).unwrap();
            if best.1 < now.1 - 0.002 * wide {
                now = fall(best.0);
            } else {
                step *= 0.6;
            }
        }
        (c.at, c.turn) = (now.0.at, now.0.turn);
        let place = Place { element: splitmix64(b.seed ^ i as u64), ..Default::default() }.at(c.at).with(sylva_core::formula::I, i as f32);
        c.at.y -= sink.num(&place);
        for q in &points {
            let q = c.at + c.turn * *q;
            high.entry(on(q)).and_modify(|h| *h = h.max(q.y)).or_insert(q.y);
        }
    }
    for (p, c) in out.points.iter_mut().zip(&out.copies) {
        (p.at, p.place) = (c.at, p.place.at(c.at));
    }
    Ok(out)
}
