//! Gate 1: break a plant on purpose and see whether the check notices.
//!
//! Each case damages a real plant just past the limit, which has to be caught, and just inside it,
//! which has to be let through. Counts are compared with the undamaged plant, so a plant that already
//! has defects can still be used.

use crate::geometry::{GeometryLimits, GeometryReport, check};
use crate::traits::{self, Trait, TraitLimits};
use crate::{Limits, LodGate, Status, generate, gltf, lods, repeat};
use anyhow::{Context, Result};
use glam::{Quat, Vec3};
use sylva_core::{GeneratedAsset, MeshData};
use sylva_mesh::MeshOptions;
use sylva_render::lodcheck::{Match, switch_jump};
use sylva_render::{Camera, RenderSceneSettings, SylvaRenderer};

const SPECIES: [&str; 4] = ["japanese_maple", "sword_fern", "saguaro_cactus", "amanita_mushroom"];

/// The published ranges, also when run as a test from the crate's own folder.
fn references() -> std::path::PathBuf {
    let here = std::path::PathBuf::from("quality/references");
    if here.exists() { here } else { concat!(env!("CARGO_MANIFEST_DIR"), "/../../quality/references").into() }
}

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

/// A branch whose foot reaches right through the one it grows from.
fn foot(a: &mut GeneratedAsset, bad: bool, lim: GeometryLimits) {
    const BOX: [[u32; 3]; 12] = [
        [0, 1, 3], [0, 3, 2], [4, 5, 7], [4, 7, 6], [0, 1, 5], [0, 5, 4], [2, 3, 7], [2, 7, 6], [0, 2, 6], [0, 6, 4], [1, 3, 7], [1, 7, 5],
    ];
    let corners = |lo: Vec3, hi: Vec3| -> Vec<Vec3> {
        (0..8).map(|k| Vec3::new(if k & 1 == 0 { lo.x } else { hi.x }, if k & 2 == 0 { lo.y } else { hi.y }, if k & 4 == 0 { lo.z } else { hi.z })).collect()
    };
    let (base, r) = (Vec3::new(50.0, 0.0, 0.0), 0.1);
    let past = r + lim.contact_gap_m * if bad { 1.2 } else { 0.8 };
    add(&mut a.skeleton_mesh, &corners(base - Vec3::new(r, 0.0, r), base + Vec3::new(r, 2.0, r)), &BOX);
    add(&mut a.skeleton_mesh, &corners(base + Vec3::new(-past, 0.96, -0.04), base + Vec3::new(1.0, 1.04, 0.04)), &BOX);
    let mut push = |parent, points: [Vec3; 2], r| {
        let up = [Vec3::Z; 2];
        a.graph.branches.push_branch(sylva_core::LineageId(0), parent, 0.5, 0, sylva_core::BranchRole::Branch, 1.0, 1.0, 1.0, &points, &[r; 2], &up)
    };
    let limb = push(None, [base, base + Vec3::Y * 2.0], r);
    push(Some(limb), [base + Vec3::Y, base + Vec3::new(1.0, 1.0, 0.0)], 0.04);
}

/// A limb with a quarter turn in it, a little tighter or wider than the limb is thick.
fn kink(a: &mut GeneratedAsset, bad: bool, _: GeometryLimits) {
    let (r, base) = (0.1, Vec3::new(50.0, 0.0, 0.0));
    let bend = r * if bad { 0.85 } else { 1.25 };
    let mut points = vec![base, base + Vec3::Y * 0.5, base + Vec3::Y * (1.0 - bend * 0.5)];
    points.extend((0..=8).map(|k| (k as f32 / 8.0 * 1.4 * std::f32::consts::FRAC_PI_2).sin_cos()).map(|(s, c)| base + Vec3::new(bend * (1.0 - c), 1.0 + bend * s, 0.0)));
    let (end, d) = (points[points.len() - 1], (points[points.len() - 1] - points[points.len() - 2]).normalize());
    points.extend([end + d * 0.3, end + d * 0.6]);
    let n = points.len();
    a.graph.branches.push_branch(sylva_core::LineageId(0), None, 0.0, 0, sylva_core::BranchRole::Branch, 1.0, 1.0, 1.0, &points, &vec![r; n], &vec![Vec3::Z; n]);
}

/// One face of a closed shape turned inside out, normals and all.
fn turn_face(a: &mut GeneratedAsset, bad: bool, _: GeometryLimits) {
    let p = tetra(Vec3::new(50.0, 0.0, 0.0), 0.1);
    add(&mut a.skeleton_mesh, &p, &TETRA[1..]);
    let [x, y, z] = if bad { [0, 2, 1] } else { [0, 1, 2] }.map(|i| p[i]);
    add(&mut a.skeleton_mesh, &[x, y, z], &[[0, 1, 2]]);
}

/// Reports that hold just as many defects as the gate forgives, and one more.
fn counted(gate: &crate::GeometryGate) -> Vec<(bool, String)> {
    let triangles = 100_000;
    let clean = crate::geometry::GeometryReport { triangles, ..Default::default() };
    let share = (gate.inverted_share_max * triangles as f32).round() as usize;
    let sides = |what: &str, most: usize, with: fn(usize) -> crate::geometry::GeometryReport| {
        let judged = [most, most + 1].map(|n| gate.accepts(&crate::geometry::GeometryReport { triangles, ..with(n) }));
        (judged == [true, false], format!("{what}: {most} are forgiven and one more is not, judged {judged:?}"))
    };
    vec![
        (gate.accepts(&clean), "a clean plant".into()),
        sides("inverted triangles", share, |inverted| crate::geometry::GeometryReport { inverted, ..Default::default() }),
        sides("loose pieces", gate.floating_max, |floating| crate::geometry::GeometryReport { floating, ..Default::default() }),
        sides("open edges", gate.open_edges_max, |open_edges| crate::geometry::GeometryReport { open_edges, ..Default::default() }),
        sides("feet", gate.exposed_feet_max, |exposed_feet| crate::geometry::GeometryReport { exposed_feet, ..Default::default() }),
    ]
}

const CASES: [(&str, Damage, Count); 10] = [
    ("normals turned away from the face", turn_normals, |r| r.inverted),
    ("face turned inside out with its normals", turn_face, |r| r.inverted),
    ("triangle squashed flat", squash_triangle, |r| r.degenerate),
    ("third triangle on a bark edge", third_face, |r| r.non_manifold),
    ("triangle missing from closed bark", hole, |r| r.open_edges),
    ("part lifted off the ground", lift_off_ground, |r| r.floating),
    ("part beside a shape instead of buried in it", bury, |r| r.floating),
    ("part lifted off its neighbour", lift_off_part, |r| r.floating),
    ("foot of a branch sticking out behind its parent", foot, |r| r.exposed_feet),
    ("limb bent tighter than it is thick", kink, |r| r.kinks),
];

/// Renders a plant and changes the picture by known amounts. Returns what was judged wrongly.
fn damage_pictures(renderer: &SylvaRenderer, plant: &GeneratedAsset, lim: &LodGate) -> Result<Vec<(bool, String)>> {
    let (lo, hi) = (plant.graph.bounds_min, plant.graph.bounds_max);
    let target = (lo + hi) * 0.5;
    let cam = Camera { eye: target + Vec3::new(0.7, 0.2, 0.7) * (hi - lo).length() * 1.4, target, fov_y_deg: 45.0 };
    let settings = RenderSceneSettings { show_mannequin: false, isolate: true, ..Default::default() };
    let image = renderer.render_supersampled(&renderer.upload_asset(plant), &cam, 320, 320, 2, &settings)?;
    let edit = |f: &dyn Fn([f32; 4]) -> [f32; 4]| {
        let mut out = image.clone();
        out.pixels_mut().for_each(|p| p.0 = f(p.0.map(f32::from)).map(|v| v.round().clamp(0.0, 255.0) as u8));
        out
    };
    let (mut out, mut jumps) = (Vec::new(), Vec::new());
    let mut judge = |what: &str, fault: &str, bad: bool, truth: &image::RgbaImage, test: &image::RgbaImage| {
        let mut m = Match::default();
        m.add(truth, test);
        // One change can break two limits; each case answers for its own.
        let found = lods::broken(&m, lim).iter().any(|f| f.starts_with(fault));
        out.push((found == bad, format!("{what}, bad = {bad}")));
    };
    for (bad, slip) in [(true, 0.02), (false, -0.02)] {
        // Limits below 1 are tested by dimming or thinning the copy, limits above 1 by doing so to the original.
        let [low, high] = [lim.brightness[0] - slip, 1.0 / (lim.brightness[1] + slip)];
        judge("copy too dark", "brightness", bad, &image, &edit(&|p| [p[0] * low, p[1] * low, p[2] * low, p[3]]));
        judge("copy too bright", "brightness", bad, &edit(&|p| [p[0] * high, p[1] * high, p[2] * high, p[3]]), &image);
        let [low, high] = [lim.coverage[0] - slip, 1.0 / (lim.coverage[1] + slip)];
        judge("copy too thin", "coverage", bad, &image, &edit(&|p| p.map(|v| v * low)));
        judge("copy too full", "coverage", bad, &edit(&|p| p.map(|v| v * high)), &image);
        // More red and less green, balanced so that brightness stays the same.
        let red = lim.color_max * (1.0 + slip * 5.0) / 0.6023;
        judge("copy off colour", "colour", bad, &image, &edit(&|p| {
            let a = p[3] / 255.0;
            [p[0] + red * a, p[1] - red * a * 0.2126 / 0.7152, p[2], p[3]]
        }));
        let mut changes = vec![3.0; 24];
        changes[12] = 3.0 * f64::from(lim.switch_jump_max + slip);
        jumps.push(((switch_jump(&changes) > lim.switch_jump_max) == bad, format!("jump during a switch, bad = {bad}")));
    }
    out.extend(jumps);
    // Views of a level: as many as the accepted version had, or the share a new plant gets, and one more.
    for (id, most) in lim.accepted.iter().map(|(id, a)| (id.as_str(), a[4])).chain([("a new plant", (lim.bad_share_max * 85.0) as usize)]) {
        out.push((lods::allowed(lim, id, 4, 85) == most, format!("{id}: {most} of 85 views allowed")));
    }
    Ok(out)
}

/// Resizes a plant until one trait lies just outside or just inside its published range.
fn damage_sizes(plant: &GeneratedAsset, recipe: &sylva_core::SpeciesRecipe, ranges: &[Trait]) -> Vec<(bool, String)> {
    let mut out = Vec::new();
    for t in ranges {
        let read = |a: &GeneratedAsset| traits::measure(&t.name, a, recipe, recipe.default_seed);
        let Some(now) = read(plant) else {
            out.push((false, format!("{} could not be measured", t.name)));
            continue;
        };
        let mut case = |a: &GeneratedAsset, what: &str, bad: bool| {
            let found = !read(a).is_some_and(|v| t.contains(v));
            out.push((found == bad, format!("{} {what}, bad = {bad}, measured {:?}", t.name, read(a))));
        };
        if t.name == "fronds_per_clump" {
            for (bad, n) in [(true, t.min as usize - 1), (false, t.min as usize)] {
                let mut a = plant.clone();
                a.graph.organs.lineage.truncate(n);
                case(&a, "with fronds pulled out", bad);
            }
        }
        // Counts do not change with size, and arms are looked for on younger plants.
        if t.min >= 1.0 && (t.name.contains("count") || t.name.contains("per") || t.name.contains("rings") || t.name.contains("first")) {
            continue;
        }
        // Trunks are measured at a fixed height, so they only get thicker.
        let up = if t.name == "trunk_diameter" || t.name == "stem_diameter" { 0.0 } else { 1.0 };
        for (bad, limit) in [(true, t.min * 0.97), (false, t.min * 1.03), (false, t.max * 0.97), (true, t.max * 1.03)] {
            let k = limit / now;
            let size = Vec3::new(k, 1.0 + (k - 1.0) * up, k);
            let mut a = plant.clone();
            a.skeleton_mesh.positions.iter_mut().for_each(|p| *p *= size);
            a.graph.organs.position.iter_mut().for_each(|p| *p *= size);
            a.graph.organs.scale.iter_mut().for_each(|p| *p *= k);
            case(&a, "resized", bad);
        }
    }
    out
}

/// Samples of plants with too few inside a range, or too alike.
fn damage_samples(lim: &TraitLimits) -> Vec<(bool, String)> {
    let t = [Trait { name: "size".into(), min: 1.0, max: 2.0 }];
    let n = lim.seeds as usize;
    let judged = |v: Vec<f32>| {
        let (rows, inside) = traits::judge(&t, &v.into_iter().map(|v| vec![Some(v)]).collect::<Vec<_>>());
        traits::passes(&rows, inside, lim)
    };
    let mut out = Vec::new();
    for (bad, short) in [(true, 1), (false, 0)] {
        let inside = lim.inside_min as usize - short;
        let v = (0..n).map(|i| if i < inside { 1.01 + 0.98 * i as f32 / inside as f32 } else { 2.1 }).collect();
        out.push((judged(v) != bad, format!("{inside} plants inside the range, bad = {bad}")));
    }
    for (bad, k) in [(true, 0.95), (false, 1.05)] {
        let wide = lim.spread_min * k / 0.9;
        let v = (0..n).map(|i| 1.2 + wide * i as f32 / (n - 1) as f32).collect();
        out.push((judged(v) != bad, format!("plants too alike, bad = {bad}")));
    }
    out
}

pub fn run(limits: &Limits) -> Result<(Status, String, Vec<String>)> {
    judge(limits, true)
}

/// `exports`: also break glTF files. A test cannot, since only the `sylva` program can write them.
fn judge(limits: &Limits, exports: bool) -> Result<(Status, String, Vec<String>)> {
    let (mut right, mut total, mut details) = (0, 0, Vec::new());
    let mut tally = |ok: bool, what: String| {
        total += 1;
        right += usize::from(ok);
        if !ok {
            details.push(what);
        }
    };
    for (ok, what) in counted(&limits.geometry) {
        tally(ok, what);
    }
    for (ok, what) in damage_samples(&limits.traits) {
        tally(ok, what);
    }
    let renderer = SylvaRenderer::new_headless()?;
    for id in SPECIES {
        let recipe = sylva_species::load_builtin(id)?;
        let whole = generate(&recipe, MeshOptions::hero_with_tex(128).without_lods());
        let lim = limits.geometry.measures(whole.graph.height());
        let before = check(&whole, lim);
        for (ok, what) in damage_pictures(&renderer, &whole, &limits.lod)? {
            tally(ok, format!("{id}: {what}"));
        }
        if let Some(ranges) = traits::ranges(&references(), id)? {
            for (ok, what) in damage_sizes(&whole, &recipe.individual(recipe.default_seed), &ranges) {
                tally(ok, format!("{id}: {what}"));
            }
        }
        for (name, damage, count) in CASES {
            for bad in [true, false] {
                let mut a = whole.clone();
                damage(&mut a, bad, lim);
                let found = count(&check(&a, lim)) > count(&before);
                let side = if bad { "past the limit was missed" } else { "inside the limit was reported" };
                tally(found == bad, format!("{id}: {name}, {side}"));
            }
        }
        let files = std::collections::BTreeMap::from([(id.into(), recipe.to_toml()?.into_bytes())]);
        let mut changed = files.clone();
        changed.values_mut().next().unwrap()[0] ^= 1;
        tally(repeat::differences(&files, &files).is_empty(), format!("{id}: identical exports were reported"));
        tally(repeat::differences(&files, &changed).len() == 1, format!("{id}: a changed byte was missed"));
        tally(repeat::differences(&files, &Default::default()).len() == 1, format!("{id}: a missing file was missed"));
        // Parts that are models of their own are looked at together with the bark, as pieces of one body.
        let Some(twig) = crate::geometry::own_parts(&whole).iter().position(|own| !own) else { continue };
        let far = Vec3::new(50.0, 0.0, 0.0);
        // A twig moved away from its branch, on plants big enough to be checked twig by twig.
        if whole.effective_triangles() > 400_000 {
            // At the top of the plant, and where nothing else is near.
            for (alone, bad, k) in [(false, true, 1.2), (false, false, 0.8), (true, true, 1.2), (true, false, 0.8)] {
                let mut a = whole.clone();
                if !alone && whole.graph.branches.len() < 2 {
                    // The fronds of a fern all start in one place, and one that lifts by a millimetre still leans on the next.
                    continue;
                }
                if alone {
                    add(&mut a.skeleton_mesh, &tetra(far, 1.0), &TETRA);
                }
                let top = a.skeleton_mesh.positions.iter().copied().filter(|p| !alone || p.x > 25.0).max_by(|p, q| p.y.total_cmp(&q.y)).context("no bark")?;
                let organs = &mut a.graph.organs;
                organs.position[twig] = top;
                let start = check(&a, lim).floating;
                a.graph.organs.position[twig] = top + Vec3::Y * lim.contact_gap_m * k;
                tally((check(&a, lim).floating > start) == bad, format!("{id}: twig moved off its branch, alone = {alone}, bad = {bad}"));
            }
        }
        // A twig rooted deep in a branch, right where a smaller branch starts inside it, is attached.
        for (bad, at) in [(false, Vec3::new(-0.2, 0.7, 0.0)), (true, Vec3::new(0.6, 0.1, 0.0))] {
            let mut a = whole.clone();
            add(&mut a.skeleton_mesh, &tetra(far, 1.0), &TETRA);
            add(&mut a.skeleton_mesh, &tetra(far + Vec3::new(-0.2, 0.71, 0.0), 0.1), &TETRA);
            a.graph.organs.position[twig] = far + at;
            let found = crate::geometry::detached_organs(&a, lim.contact_gap_m).iter().any(|(p, _)| *p == far + at);
            tally(found == bad, format!("{id}: twig rooted beside a branch start, bad = {bad}"));
        }
    }
    let mut lacking = String::new();
    if exports {
        match gltf::Tool::open("quality".as_ref(), "target/inputs".as_ref()) {
            Ok(tool) => {
                // Three are enough here: every case needs its own copy on disk.
                for id in &SPECIES[1..] {
                    for (ok, what) in gltf::planted(&tool, id)? {
                        tally(ok, format!("{id}: glTF, {what}"));
                    }
                }
            }
            Err(why) => lacking = format!("; faults in glTF files not planted: {why}"),
        }
    }
    // The checks that exist are proven here; gates without a check still fail on their own line.
    let status = if right == total && !lacking.is_empty() { Status::Missing } else { Status::of(right == total) };
    Ok((status, format!("{right} of {total} planted cases judged correctly{lacking}"), details))
}

#[cfg(test)]
mod tests {
    #[test]
    fn checks_catch_planted_defects() {
        let limits = crate::Limits::load(concat!(env!("CARGO_MANIFEST_DIR"), "/../../quality/gates.toml").as_ref()).unwrap();
        let (status, measured, details) = super::judge(&limits, false).unwrap();
        assert_eq!(status, crate::Status::Pass, "{measured}\n{}", details.join("\n"));
    }
}
