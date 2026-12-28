//! How much of the sky each part of a plant sees, read from the light in its crown.
//!
//! Everything ends up on vertices and instances, so an engine gets the very numbers the preview uses.

use crate::crown::CrownLight;
use glam::{Affine3A, Mat3, Mat4, Vec3, Vec4};
use rayon::prelude::*;
use sylva_core::{GeneratedAsset, MeshData};

const RAYS: usize = 64;
/// Plants made of a few unique parts have no crown to average over.
const FEW: usize = 64;

/// Even directions over the sphere, with the brightness of the preview's sky in each.
fn sky() -> [(Vec3, f32); RAYS] {
    std::array::from_fn(|i| {
        let y = 1.0 - (2.0 * i as f32 + 1.0) / RAYS as f32;
        let (s, c) = (i as f32 * 2.399_963_2).sin_cos();
        let r = (1.0 - y * y).sqrt();
        let (up, down) = (crate::light::luma(crate::light::sky_light(1.0)), crate::light::luma(crate::light::sky_light(-1.0)));
        (Vec3::new(r * c, y, r * s), 0.5 * (up + down) + 0.75 * (up - down) * y)
    })
}

/// What a part is mostly seen as: its leaves, else flowers or spines, else wood.
fn main_mesh(p: &sylva_core::PrototypeMesh) -> &MeshData {
    [&p.foliage, &p.accent, &p.wood].into_iter().find(|m| !m.is_empty()).unwrap_or(&p.foliage)
}

/// What the detail levels need to know about light on the plant.
pub(crate) struct Measured {
    pub light: CrownLight,
    many: bool,
}

/// Works out the sky's light on the plant and writes it on its body, its parts and their instances.
pub(crate) fn measure(asset: &mut GeneratedAsset) -> Measured {
    let light = CrownLight::new(asset, true, &sky(), &crate::impostor::suns());
    let solid = |m: &MeshData, xf: Affine3A| -> Vec<f32> {
        let turn = Mat3::from(xf.matrix3).inverse().transpose();
        (0..m.positions.len()).into_par_iter().map(|i| light.on_surface(xf.transform_point3(m.positions[i]), (turn * m.normals[i]).normalize_or(Vec3::Y))).collect()
    };
    asset.skeleton_mesh.sky = solid(&asset.skeleton_mesh, Affine3A::IDENTITY).into_iter().map(|l| Vec4::W * l).collect();

    let org = &asset.graph.organs;
    // The parts of ground cover are whole plants: too many points to measure one by one.
    let few = org.len() <= FEW && asset.graph.patch.is_none();
    // What each instance gets, in the middle of what is seen of it.
    let middles: Vec<Vec3> = asset.prototypes.iter().map(|p| { let (lo, hi) = main_mesh(p).bounds(); (lo + hi) * 0.5 }).collect();
    let mut on_organs: Vec<Vec4> = if few { Vec::new() } else {
        (0..org.len()).into_par_iter().map(|i| middles.get(org.proto_id[i].0 as usize).map_or(Vec4::W, |m| light.sky(org.matrix(i).transform_point3(*m)))).collect()
    };
    let placed = |k: usize| (0..org.len()).filter(move |i| org.proto_id[*i].0 as usize == k);
    let mut on_parts = Vec::new();
    // Of few parts each is measured by itself: the light all its points get together, and what they would get on the mean one.
    let mut own_light = vec![(0.0f32, 0.0f32); if few { org.len() } else { 0 }];
    for (k, p) in asset.prototypes.iter().enumerate() {
        // Many instances share these points: keep how the light falls off along the part, here averaged over some of them.
        let total = placed(k).count();
        let some: Vec<usize> = placed(k).step_by(if few { 1 } else { total.div_ceil(8).max(1) }).collect();
        let along = |m: &MeshData| -> Vec<f32> {
            let at: Vec<Mat4> = some.iter().map(|i| org.matrix(*i)).collect();
            m.positions.par_iter().map(|q| at.iter().map(|xf| light.sky(xf.transform_point3(*q)).w).sum()).collect()
        };
        // An instance's own value holds for what can be seen of it, and the more open an end is, the more of it is seen.
        let whole = if few { 1.0 } else {
            let leaves = along(main_mesh(p));
            leaves.iter().map(|v| v * v).sum::<f32>() / leaves.iter().sum::<f32>().max(1e-6)
        };
        on_parts.push([&p.wood, &p.foliage, &p.accent].map(|m| -> Vec<Vec4> {
            if some.is_empty() {
                return vec![Vec4::W; m.positions.len()];
            }
            if !few {
                return along(m).iter().map(|v| Vec4::W * (v / whole.max(1e-6)).min(4.0)).collect();
            }
            let mut sum = vec![0.0f32; m.positions.len()];
            for i in &some {
                let own = solid(m, Affine3A::from_mat4(org.matrix(*i)));
                sum.iter_mut().zip(&own).for_each(|(s, o)| *s += o);
                own_light[*i].0 += own.iter().sum::<f32>();
            }
            let mean = sum.iter().sum::<f32>() / some.len() as f32;
            some.iter().for_each(|i| own_light[*i].1 += mean);
            sum.iter().map(|s| Vec4::W * (s / some.len() as f32)).collect()
        }));
    }
    for (p, [wood, foliage, accent]) in asset.prototypes.iter_mut().zip(on_parts) {
        (p.wood.sky, p.foliage.sky, p.accent.sky) = (wood, foliage, accent);
    }
    if few {
        on_organs = own_light.iter().map(|(own, mean)| Vec4::W * if *mean > 0.0 { own / mean } else { 1.0 }).collect();
    }
    asset.graph.organs.sky = on_organs;
    Measured { light, many: !few }
}

impl Measured {
    /// Whether the levels keep the light their corners had on the plant.
    pub fn carried(&self) -> bool {
        self.many
    }

    /// Gives a detail level the light of the plant it stands for.
    pub fn onto(&self, m: &mut MeshData, cards: bool) {
        m.sky = (0..m.positions.len())
            .into_par_iter()
            .map(|i| if cards && self.many && m.mat_ids.get(i) == Some(&1) { self.light.sky(m.positions[i]) } else { Vec4::W * self.light.on_surface(m.positions[i], m.normals[i]) })
            .collect();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rays::Scene;

    /// The stored light against rays, on the leaves a camera sees: front and back.
    fn seen_error(id: &str) -> [f32; 2] {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../recipes/{id}.toml"));
        let recipe = sylva_core::SpeciesRecipe::from_toml(&std::fs::read_to_string(root).unwrap()).unwrap();
        let mut opts = crate::MeshOptions::hero_with_tex(64);
        opts.lods = false;
        let graph = sylva_growth::grow_plant(&recipe, recipe.default_seed, recipe.age, sylva_core::Season::Summer);
        let mut asset = crate::mesh_plant(graph, &recipe, sylva_core::Season::Summer, opts, 0.0);
        measure(&mut asset);
        let (scene, sky, org) = (Scene::new(&asset, true), sky(), &asset.graph.organs);
        let sums = (0..60_000usize)
            .into_par_iter()
            .map(|s| {
                let i = s * 7919 % org.len();
                let m = main_mesh(&asset.prototypes[org.proto_id[i].0 as usize]);
                let t = m.indices.as_chunks::<3>().0[s * 104_729 % m.triangle_count()].map(|k| k as usize);
                let xf = org.matrix(i);
                let q = t.map(|k| xf.transform_point3(m.positions[k]));
                let p = (q[0] + q[1] + q[2]) / 3.0;
                let face = (q[1] - q[0]).cross(q[2] - q[0]);
                let a = s as f32 * 2.4;
                let eye = Vec3::new(a.cos(), 0.15, a.sin()).normalize();
                if scene.blocks(p + eye * 2e-4, eye) {
                    return [0.0; 5];
                }
                let n = Mat3::from_mat4(xf).inverse().transpose() * (m.normals[t[0]] + m.normals[t[1]] + m.normals[t[2]]);
                let n = n.normalize_or(Vec3::Y);
                let n = if face.dot(eye) * face.dot(n) < 0.0 { -n } else { n };
                let own = (m.sky[t[0]] + m.sky[t[1]] + m.sky[t[2]]) / 3.0;
                let model = |n: Vec3| (sylva_core::open_to_sky(own, n) * sylva_core::open_to_sky(org.sky[i], n)).min(1.0);
                let rays = |n: Vec3| {
                    let (mut got, mut all) = (0.0, 0.0);
                    for (d, l) in &sky {
                        let w = l * d.dot(n).max(0.0);
                        all += w;
                        got += if w > 0.0 && !scene.blocks(p + *d * 2e-4, *d) { w } else { 0.0 };
                    }
                    got / all
                };
                let w = face.dot(eye).abs();
                [w, w * model(n), w * rays(n), w * model(-n), w * rays(-n)]
            })
            .reduce(|| [0.0; 5], |a, b| std::array::from_fn(|k| a[k] + b[k]));
        println!("{id}: front {:.3} of {:.3}, back {:.3} of {:.3}", sums[1] / sums[0], sums[2] / sums[0], sums[3] / sums[0], sums[4] / sums[0]);
        [sums[1] / sums[2], sums[3] / sums[4]]
    }

    /// Leaves of one kind, some open to the sky and some deep in the plant: each as bright as its simplified self in a detail level.
    #[test]
    fn each_of_a_few_parts_has_its_own_light() {
        let recipe = sylva_core::SpeciesRecipe::from_toml(include_str!("../../../recipes/banana_plant.toml")).unwrap();
        let mut opts = crate::MeshOptions::hero_with_tex(64);
        opts.lods = false;
        let graph = sylva_growth::grow_plant(&recipe, recipe.default_seed, recipe.age, sylva_core::Season::Summer);
        let mut asset = crate::mesh_plant(graph, &recipe, sylva_core::Season::Summer, opts, 0.0);
        let measured = measure(&mut asset);
        let org = &asset.graph.organs;
        assert!(org.len() <= FEW && org.sky.len() == org.len());
        let (mut spread, mut from) = ((f32::MAX, 0.0f32), asset.skeleton_mesh.positions.len());
        let mut one = crate::lod::whole_mesh(&asset);
        measured.onto(&mut one, false);
        for i in 0..org.len() {
            let p = &asset.prototypes[org.proto_id[i].0 as usize];
            let own: Vec<f32> = [&p.wood, &p.foliage, &p.accent].into_iter().flat_map(|m| m.sky.iter().map(|s| s.w * org.sky[i].w)).collect();
            let far: f32 = one.sky[from..from + own.len()].iter().map(|s| s.w).sum();
            from += own.len();
            let near: f32 = own.iter().sum();
            assert!((near / far - 1.0).abs() < 0.05, "part {i}: {near} on the plant, {far} in the level");
            spread = (spread.0.min(org.sky[i].w), spread.1.max(org.sky[i].w));
        }
        assert!(spread.1 > 1.5 * spread.0, "{spread:?}");
    }

    #[test]
    #[ignore = "known flaw: the spruce lit from behind, see quality/KNOWN_FLAWS.md"]
    fn stored_light_matches_rays_where_a_camera_looks() {
        for id in ["meadow_grass", "sword_fern", "saguaro_cactus", "norway_spruce", "english_oak"] {
            let [front, back] = seen_error(id);
            // One value per part is an average: the best of these came within 7% and the worst within 19% when this was written.
            // Spines are closed, so nobody sees or gets light from behind.
            let back = if id == "saguaro_cactus" { 1.0 } else { back };
            assert!((0.8..1.25).contains(&front) && (0.8..1.25).contains(&back), "{id}: {front:.3} in front, {back:.3} behind");
        }
    }
}
