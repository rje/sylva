//! Explains why twigs miss the bark: which branch each hangs on, and whether that branch was drawn at all.
use sylva_mesh::MeshOptions;
fn main() -> anyhow::Result<()> {
    for id in std::env::args().skip(1) {
        let a = sylva_verify::generate(&sylva_species::load_builtin(&id)?, MeshOptions::hero_with_tex(128).without_lods());
        let g = &a.graph;
        println!("== {id}");
        let mut kinds = std::collections::BTreeMap::<String, (usize, f32)>::new();
        for (p, d) in sylva_verify::geometry::detached_organs(&a, 0.001) {
            let i = g.organs.position.iter().position(|q| *q == p).unwrap();
            let b = g.organs.host_branch[i];
            let (_, _, r) = g.branches.sample(b, g.organs.host_t[i]);
            let t = g.organs.host_t[i];
            let k = format!("{:?} order {} {} t={}", g.branches.role[b.0 as usize], g.branches.order[b.0 as usize],
                if d > 3.0 * r { "far (over 3 radii)" } else if d > r { "1-3 radii" } else { "under a radius" }, if t > 0.95 { "tip" } else { "along" });
            let e = kinds.entry(k).or_default();
            e.0 += 1;
            e.1 = e.1.max(d);
        }
        for (k, (n, d)) in kinds {
            println!("{n:>5}  {k}  worst {:.1} mm", d * 1000.0);
        }
    }
    Ok(())
}
