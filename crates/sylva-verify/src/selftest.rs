//! Gate 1: break a plant on purpose and see whether the check notices.
//!
//! Each case damages a real plant just past the limit, which has to be caught, and just inside it,
//! which has to be let through. Counts are compared with the undamaged plant, so a plant that already
//! has defects can still be used.

use crate::geometry::{GeometryLimits, GeometryReport, check};
use crate::{Limits, Status, generate, repeat};
use anyhow::{Context, Result};
use glam::{Quat, Vec3};
use sylva_core::{GeneratedAsset, MeshData};
use sylva_mesh::MeshOptions;

const SPECIES: [&str; 3] = ["japanese_maple", "sword_fern", "saguaro_cactus"];

type Damage = fn(&mut GeneratedAsset, bool, GeometryLimits);
type Count = fn(&GeometryReport) -> usize;

/// Appends a small upright triangle, or a closed tetrahedron, that belongs to no other part.
fn add(m: &mut MeshData, points: &[Vec3], tris: &[[u32; 3]]) {
    let base = m.positions.len() as u32;
    let centre = points.iter().sum::<Vec3>() / points.len() as f32;
    let flat = (points[1] - points[0]).cross(points[2] - points[0]).normalize_or(Vec3::Y);
    for &p in points {
        m.positions.push(p);
        m.normals.push(if points.len() > 3 { (p - centre).normalize_or(Vec3::Y) } else { flat });
        m.uvs.push(glam::Vec2::ZERO);
        m.colors.push(Vec3::ONE);
        m.wind_weights.push(0.0);
        m.mat_ids.push(0);
        if !m.bone_ids.is_empty() {
            m.bone_ids.push(0);
        }
        if !m.bone_ids2.is_empty() {
            m.bone_ids2.push(0);
            m.bone_weights2.push(1.0);
        }
    }
    for t in tris {
        let [a, b, c] = t.map(|i| points[i as usize]);
        let out = (b - a).cross(c - a).dot((a + b + c) / 3.0 - centre) >= 0.0;
        let t = if out || points.len() == 3 { *t } else { [t[0], t[2], t[1]] };
        m.indices.extend(t.map(|i| i + base));
    }
}

const TETRA: [[u32; 3]; 4] = [[0, 1, 2], [0, 1, 3], [1, 2, 3], [2, 0, 3]];

fn tetra(at: Vec3, r: f32) -> [Vec3; 4] {
    [Vec3::new(0.0, 0.0, 0.0), Vec3::new(r, r, 0.0), Vec3::new(-r, r, r), Vec3::new(-r, r, -r)].map(|p| p + at)
}

fn turn_normals(a: &mut GeneratedAsset, bad: bool, _: GeometryLimits) {
    let m = &mut a.skeleton_mesh;
    let far = Vec3::new(50.0, 0.0, 0.0);
    add(m, &[far, far + Vec3::X * 0.1, far + Vec3::Z * 0.1], &[[0, 1, 2]]);
    // The limit is 101.5 degrees away from the face, where the dot product reaches -0.2.
    let turn = Quat::from_rotation_x(if bad { 105f32 } else { 98.0 }.to_radians());
    for n in m.normals.iter_mut().rev().take(3) {
        *n = turn * *n;
    }
}

fn squash_triangle(a: &mut GeneratedAsset, bad: bool, lim: GeometryLimits) {
    let far = Vec3::new(50.0, 0.0, 0.0);
    let h = lim.min_triangle_aspect * if bad { 0.8 } else { 1.25 };
    add(&mut a.skeleton_mesh, &[far, far + Vec3::X, far + Vec3::new(0.5, 0.0, h)], &[[0, 1, 2]]);
}

fn third_face(a: &mut GeneratedAsset, bad: bool, _: GeometryLimits) {
    let p = tetra(Vec3::new(50.0, 0.0, 0.0), 0.1);
    let mut tris = TETRA.to_vec();
    let mut points = p.to_vec();
    if bad {
        points.push(p[0] - Vec3::Y * 0.1);
        tris.push([0, 1, 4]);
    }
    add(&mut a.skeleton_mesh, &points, &tris);
}

fn hole(a: &mut GeneratedAsset, bad: bool, _: GeometryLimits) {
    let p = tetra(Vec3::new(50.0, 0.0, 0.0), 0.1);
    add(&mut a.skeleton_mesh, &p, if bad { &TETRA[..3] } else { &TETRA });
}

fn lift_off_ground(a: &mut GeneratedAsset, bad: bool, lim: GeometryLimits) {
    let y = lim.contact_gap_m * if bad { 1.2 } else { 0.8 };
    add(&mut a.skeleton_mesh, &tetra(Vec3::new(50.0, y, 0.0), 0.1), &TETRA);
}

/// A chain of two parts: one stands on the ground, the other nearly touches it.
fn lift_off_part(a: &mut GeneratedAsset, bad: bool, lim: GeometryLimits) {
    let base = Vec3::new(50.0, 0.0, 0.0);
    add(&mut a.skeleton_mesh, &tetra(base, 0.1), &TETRA);
    let gap = lim.contact_gap_m * if bad { 1.2 } else { 0.8 };
    // Three of the tetrahedron's points lie in the plane y = 0.1.
    add(&mut a.skeleton_mesh, &tetra(base + Vec3::Y * (0.1 + gap), 0.05), &TETRA);
}

/// A small part inside a closed shape. Buried is fine; the same part beside the shape is loose.
fn bury(a: &mut GeneratedAsset, bad: bool, _: GeometryLimits) {
    let base = Vec3::new(50.0, 0.0, 0.0);
    add(&mut a.skeleton_mesh, &tetra(base, 1.0), &TETRA);
    let at = if bad { base + Vec3::new(0.6, 0.1, 0.0) } else { base + Vec3::new(-0.2, 0.7, 0.0) };
    add(&mut a.skeleton_mesh, &tetra(at, 0.02), &TETRA);
}

const CASES: [(&str, Damage, Count); 7] = [
    ("normals turned away from the face", turn_normals, |r| r.inverted),
    ("triangle squashed flat", squash_triangle, |r| r.degenerate),
    ("third triangle on a bark edge", third_face, |r| r.non_manifold),
    ("triangle missing from closed bark", hole, |r| r.open_edges),
    ("part lifted off the ground", lift_off_ground, |r| r.floating),
    ("part beside a shape instead of buried in it", bury, |r| r.floating),
    ("part lifted off its neighbour", lift_off_part, |r| r.floating),
];

pub fn run(limits: &Limits) -> Result<(Status, String, Vec<String>)> {
    let lim = limits.geometry.measures();
    let (mut right, mut total, mut details) = (0, 0, Vec::new());
    let mut tally = |ok: bool, what: String| {
        total += 1;
        right += usize::from(ok);
        if !ok {
            details.push(what);
        }
    };
    for id in SPECIES {
        let recipe = sylva_species::load_builtin(id)?;
        let whole = generate(&recipe, MeshOptions::hero_with_tex(128).without_lods());
        let before = check(&whole, lim);
        for (name, damage, count) in CASES {
            for bad in [true, false] {
                let mut a = whole.clone();
                damage(&mut a, bad, lim);
                let found = count(&check(&a, lim)) > count(&before);
                let side = if bad { "past the limit was missed" } else { "inside the limit was reported" };
                tally(found == bad, format!("{id}: {name}, {side}"));
            }
        }
        // A twig moved away from its branch, on plants big enough to be checked twig by twig.
        if whole.effective_triangles() > 400_000 {
            for (bad, k) in [(true, 1.2), (false, 0.8)] {
                let mut a = whole.clone();
                let top = a.skeleton_mesh.positions.iter().copied().max_by(|p, q| p.y.total_cmp(&q.y)).context("no bark")?;
                let organs = &mut a.graph.organs;
                organs.position[0] = top;
                let start = check(&a, lim).floating;
                a.graph.organs.position[0] = top + Vec3::Y * lim.contact_gap_m * k;
                tally((check(&a, lim).floating > start) == bad, format!("{id}: twig moved off its branch, bad = {bad}"));
            }
        }
        // A twig rooted deep in a branch, right where a smaller branch starts inside it, is attached.
        let far = Vec3::new(50.0, 0.0, 0.0);
        for (bad, at) in [(false, Vec3::new(-0.2, 0.7, 0.0)), (true, Vec3::new(0.6, 0.1, 0.0))] {
            let mut a = whole.clone();
            add(&mut a.skeleton_mesh, &tetra(far, 1.0), &TETRA);
            add(&mut a.skeleton_mesh, &tetra(far + Vec3::new(-0.2, 0.71, 0.0), 0.1), &TETRA);
            a.graph.organs.position = vec![far + at];
            let found = !crate::geometry::detached_organs(&a, lim.contact_gap_m).is_empty();
            tally(found == bad, format!("{id}: twig rooted beside a branch start, bad = {bad}"));
        }
        let files = std::collections::BTreeMap::from([(id.into(), recipe.to_toml()?.into_bytes())]);
        let mut changed = files.clone();
        changed.values_mut().next().unwrap()[0] ^= 1;
        tally(repeat::differences(&files, &files).is_empty(), format!("{id}: identical exports were reported"));
        tally(repeat::differences(&files, &changed).len() == 1, format!("{id}: a changed byte was missed"));
        tally(repeat::differences(&files, &Default::default()).len() == 1, format!("{id}: a missing file was missed"));
    }
    // The checks that exist are proven here; gates without a check still fail on their own line.
    Ok((Status::of(right == total), format!("{right} of {total} planted cases judged correctly"), details))
}

#[cfg(test)]
mod tests {
    #[test]
    fn checks_catch_planted_defects() {
        let limits = crate::Limits::load(concat!(env!("CARGO_MANIFEST_DIR"), "/../../quality/gates.toml").as_ref()).unwrap();
        let (status, measured, details) = super::run(&limits).unwrap();
        assert_eq!(status, crate::Status::Pass, "{measured}\n{}", details.join("\n"));
    }
}
