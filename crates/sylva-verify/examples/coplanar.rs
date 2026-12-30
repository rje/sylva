//! Faces of a plant's body that lie in each other at the same depth, which flicker: share of the body's surface, worst first.
//! coplanar [species or recipe.toml ...]; without any, all that are built in.
use glam::{Vec2, Vec3};
use rayon::prelude::*;
use std::collections::HashMap;

fn inside(t: &[Vec2; 3], p: Vec2) -> bool {
    let s = [0, 1, 2].map(|k| (t[(k + 1) % 3] - t[k]).perp_dot(p - t[k]));
    s.iter().all(|v| *v > 1e-7) || s.iter().all(|v| *v < -1e-7)
}

fn main() -> anyhow::Result<()> {
    let wanted: Vec<String> = std::env::args().skip(1).collect();
    let mut all = sylva_species::load_all_builtin()?;
    let files = wanted.iter().filter(|w| w.ends_with(".toml")).map(|w| Ok(sylva_core::SpeciesRecipe::from_toml(&std::fs::read_to_string(w)?)?)).collect::<anyhow::Result<Vec<_>>>()?;
    if !files.is_empty() {
        all = files;
    }
    let mut found: Vec<(f32, usize, String)> = all
        .par_iter()
        .filter(|r| wanted.is_empty() || wanted.contains(&r.id) || wanted[0].ends_with(".toml"))
        .map(|r| {
            let a = sylva_verify::generate_as(r, r.default_seed, r.season, sylva_mesh::MeshOptions::hero_with_tex(64).without_lods());
            let m = &a.skeleton_mesh;
            let tris: Vec<[Vec3; 3]> = m.indices.as_chunks::<3>().0.iter().map(|t| t.map(|i| m.positions[i as usize])).collect();
            let mut planes: HashMap<[i32; 4], Vec<usize>> = HashMap::new();
            let (mut whole, mut bad, mut n) = (0.0, 0.0, 0);
            for (i, [a, b, c]) in tris.iter().enumerate() {
                let x = (*b - *a).cross(*c - *a);
                whole += 0.5 * x.length();
                if x.length() > 1e-7 {
                    let u = x.normalize();
                    planes.entry([(u.x * 500.0).round() as i32, (u.y * 500.0).round() as i32, (u.z * 500.0).round() as i32, (u.dot(*a) * 5000.0).round() as i32]).or_default().push(i);
                }
            }
            for list in planes.values().filter(|l| l.len() > 1 && l.len() < 3000) {
                let [a, b, c] = tris[list[0]];
                let u = (b - a).cross(c - a).normalize();
                let (x, y) = u.any_orthonormal_pair();
                let flat: Vec<[Vec2; 3]> = list.iter().map(|&i| tris[i].map(|p| Vec2::new(p.dot(x), p.dot(y)))).collect();
                for (k, t) in flat.iter().enumerate() {
                    let mid = (t[0] + t[1] + t[2]) / 3.0;
                    let tests = [mid, mid.lerp(t[0], 0.7), mid.lerp(t[1], 0.7), mid.lerp(t[2], 0.7)];
                    if flat.iter().enumerate().any(|(j, o)| j != k && tests.iter().any(|p| inside(o, *p))) {
                        bad += 0.5 * (t[1] - t[0]).perp_dot(t[2] - t[0]).abs();
                        n += 1;
                        if wanted.len() == 1 && n < 12 {
                            println!("  {:?}", tris[list[k]].map(|p| (p * 1000.0).round().to_array()));
                        }
                    }
                }
            }
            (bad / whole.max(1e-9), n, r.id.clone())
        })
        .collect();
    found.sort_by(|a, b| b.0.total_cmp(&a.0));
    for (share, n, id) in found.iter().filter(|f| f.1 > 0) {
        println!("{:7.3}% {n:>6} {id}", share * 100.0);
    }
    Ok(())
}
