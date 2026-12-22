//! Lists where inverted triangles and non-manifold bark edges are.
use glam::Vec3;
use std::collections::HashMap;
use sylva_mesh::MeshOptions;
fn main() -> anyhow::Result<()> {
    for id in std::env::args().skip(1) {
        let a = sylva_verify::generate(&sylva_species::load_builtin(&id)?, MeshOptions::hero_with_tex(128).without_lods());
        println!("== {id} trunk radius {:.2}", a.graph.branches.sample(sylva_core::BranchId(0), 0.0).2);
        let mut parts = vec![("bark".to_owned(), &a.skeleton_mesh)];
        for p in &a.prototypes {
            parts.extend([(format!("{} wood", p.name), &p.wood), (format!("{} leaf", p.name), &p.foliage), (format!("{} accent", p.name), &p.accent)]);
        }
        for (name, m) in &parts {
            for t in m.indices.as_chunks::<3>().0 {
                let p = t.map(|i| m.positions[i as usize]);
                let n: Vec3 = t.iter().map(|&i| m.normals[i as usize]).sum();
                let f = (p[1] - p[0]).cross(p[2] - p[0]);
                if f.normalize_or_zero().dot(n / 3.0) < -0.2 {
                    println!("  inverted in {name} at {:.3} area {:.2e} longest {:.4} dot {:.2}", p[0], f.length() / 2.0, (p[1] - p[0]).length().max((p[2] - p[1]).length()).max((p[0] - p[2]).length()), f.normalize().dot(n / 3.0));
                }
            }
        }
        let m = &a.skeleton_mesh;
        let id = sylva_verify::geometry::weld(&m.positions);
        let mut e: HashMap<(u32, u32), Vec<usize>> = HashMap::new();
        for (ti, t) in m.indices.as_chunks::<3>().0.iter().enumerate() {
            let v = t.map(|i| id[i as usize]);
            for k in 0..3 {
                let (x, y) = (v[k], v[(k + 1) % 3]);
                if x != y { e.entry((x.min(y), x.max(y))).or_default().push(ti); }
            }
        }
        let mut turned = 0;
        for ((x, y), t) in e.iter().filter(|e| e.1.len() == 2) {
            let along = |ti: usize| (0..3).any(|k| id[m.indices[ti * 3 + k] as usize] == *x && id[m.indices[ti * 3 + (k + 1) % 3] as usize] == *y);
            if along(t[0]) == along(t[1]) {
                turned += 1;
                if turned <= 6 { println!("  sides disagree at {:.3} length {:.4}", m.positions[*x as usize], m.positions[*x as usize].distance(m.positions[*y as usize])); }
            }
        }
        println!("  {turned} edges disagree");
        for ((x, y), t) in e.iter().filter(|e| e.1.len() > 2) {
            println!("  edge with {} triangles at {:.3} length {:.4}", t.len(), m.positions[*x as usize], m.positions[*x as usize].distance(m.positions[*y as usize]));
        }
    }
    Ok(())
}
