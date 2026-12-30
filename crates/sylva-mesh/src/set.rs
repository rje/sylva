//! Sets things into finished bark: curls of paper, burrs, cushions of moss. The graph makes them on plain limbs, before there is any
//! bark; here each moves out to where the bark is, takes over how it bends in the wind, and goes on with its picture.

use glam::{IVec3, Vec2, Vec3};
use rayon::prelude::*;
use sylva_core::quick::HashMap;
use sylva_core::{GeneratedAsset, SpeciesRecipe};

/// Where a piece found the bark: how far out, and between which corners.
#[derive(Clone, Copy)]
struct Hit {
    off: f32,
    far: f32,
    tri: [u32; 3],
}

pub(crate) fn add(asset: &mut GeneratedAsset, recipe: &SpeciesRecipe) {
    let pieces = std::mem::take(&mut asset.graph.set);
    if pieces.is_empty() || asset.skeleton_mesh.is_empty() {
        return;
    }
    let look = crate::look::Look::of(&asset.graph, recipe);
    // The bark is looked for from halfway to where it should be, to half as far again.
    let wide: Vec<f32> = pieces.iter().map(|p| if p.level == 0 { look.wide(p.mid.y, p.radius, p.out.z.atan2(p.out.x)) } else { p.radius }).collect();
    let span = |i: usize| (0.5 * wide[i], 1.5 * wide[i] + 0.02);
    let size = {
        let mut all = wide.clone();
        all.sort_by(f32::total_cmp);
        all[all.len() / 2].clamp(0.03, 0.4)
    };
    let cube = |p: Vec3| (p / size).floor().as_ivec3();
    let mut near: HashMap<IVec3, Vec<u32>> = HashMap::default();
    for (i, p) in pieces.iter().enumerate() {
        let (from, to) = span(i);
        let steps = ((to - from) / (0.25 * size)).ceil().max(1.0) as usize;
        for k in 0..=steps {
            let list = near.entry(cube(p.mid + p.out * (from + (to - from) * k as f32 / steps as f32))).or_default();
            if list.last() != Some(&(i as u32)) {
                list.push(i as u32);
            }
        }
    }
    let m = &mut asset.skeleton_mesh;
    let better = |a: Hit, b: Hit| if (b.off, b.tri) < (a.off, a.tri) { b } else { a };
    let found: HashMap<u32, Hit> = m.indices.as_chunks::<3>().0.par_chunks(4096).map(|tris| {
        let mut found: HashMap<u32, Hit> = HashMap::default();
        for tri in tris {
            let [a, b, c] = tri.map(|i| m.positions[i as usize]);
            let (lo, hi) = (cube(a.min(b).min(c)), cube(a.max(b).max(c)));
            for x in lo.x..=hi.x {
                for y in lo.y..=hi.y {
                    for z in lo.z..=hi.z {
                        for &i in near.get(&IVec3::new(x, y, z)).into_iter().flatten() {
                            let (p, (from, to)) = (&pieces[i as usize], span(i as usize));
                            let Some(far) = pierce(p.mid, p.out, [a, b, c]).filter(|d| (from..=to).contains(d)) else { continue };
                            let hit = Hit { off: (far - wide[i as usize]).abs(), far, tri: *tri };
                            found.entry(i).and_modify(|h| *h = better(*h, hit)).or_insert(hit);
                        }
                    }
                }
            }
        }
        found
    }).reduce(HashMap::default, |mut a, b| {
        b.into_iter().for_each(|(i, hit)| _ = a.entry(i).and_modify(|h| *h = better(*h, hit)).or_insert(hit));
        a
    });
    let (skinned, addressed) = (!m.bone_ids.is_empty(), !m.wind.is_empty());
    for (i, p) in pieces.iter().enumerate() {
        let Some(hit) = found.get(&(i as u32)) else { continue };
        let [a, b, c] = hit.tri.map(|v| m.positions[v as usize]);
        let [x, y, z] = hit.tri.map(|v| m.uvs[v as usize]);
        // How much of the picture a metre of bark shows here.
        let grain = ((y - x).perp_dot(z - x).abs() / (b - a).cross(c - a).length().max(1e-9)).sqrt().clamp(0.05, 4.0);
        let (foot, at, first) = (hit.tri[0] as usize, p.mid + p.out * hit.far, m.positions.len() as u32);
        let n = p.mesh.positions.len();
        m.positions.extend(p.mesh.positions.iter().map(|q| at + *q));
        m.normals.extend(&p.mesh.normals);
        m.uvs.extend(p.mesh.uvs.iter().map(|uv: &Vec2| x + *uv * grain));
        m.colors.extend(&p.mesh.colors);
        m.mat_ids.extend(&p.mesh.mat_ids);
        m.indices.extend(p.mesh.indices.iter().map(|k| k + first));
        let to = m.positions.len();
        m.wind_weights.resize(to, m.wind_weights[foot]);
        if addressed {
            m.wind.resize(to, m.wind[foot]);
        }
        if skinned {
            m.bone_ids.resize(to, m.bone_ids[foot]);
            m.bone_ids2.resize(to, m.bone_ids2[foot]);
            m.bone_weights2.resize(to, m.bone_weights2[foot]);
        }
        debug_assert_eq!(first as usize + n, to);
    }
}

/// How far along a ray a triangle that looks outward is met.
fn pierce(from: Vec3, way: Vec3, [a, b, c]: [Vec3; 3]) -> Option<f32> {
    let (ab, ac) = (b - a, c - a);
    let h = way.cross(ac);
    let det = ab.dot(h);
    if det.abs() < 1e-12 || ab.cross(ac).dot(way) <= 0.0 {
        return None;
    }
    let s = from - a;
    let u = s.dot(h) / det;
    let q = s.cross(ab);
    let v = way.dot(q) / det;
    (u >= 0.0 && v >= 0.0 && u + v <= 1.0).then(|| ac.dot(q) / det)
}
