//! Explains why twigs miss the bark: which branch each hangs on and how that branch is drawn.
use sylva_mesh::MeshOptions;
fn main() -> anyhow::Result<()> {
    for id in std::env::args().skip(1) {
        let a = sylva_verify::generate(&sylva_species::load_builtin(&id)?, MeshOptions::hero_with_tex(128).without_lods());
        let g = &a.graph;
        println!("== {id}");
        for (p, d) in sylva_verify::geometry::detached_organs(&a, 0.001).into_iter().take(12) {
            let i = g.organs.position.iter().position(|q| *q == p).unwrap();
            let b = g.organs.host_branch[i];
            let k = b.0 as usize;
            let (_, _, r) = g.branches.sample(b, g.organs.host_t[i]);
            let pts = g.branches.points(b);
            let seg: Vec<String> = pts.windows(2).map(|w| format!("{:.0}", w[0].distance(w[1]) * 1000.0)).collect();
            println!("{:?} order {} t={:.2} radius {:.1} mm, off by {:.1} mm, parent {:?}, segments {} mm", g.branches.role[k],
                g.branches.order[k], g.organs.host_t[i], r * 1000.0, d * 1000.0, g.branches.parent[k].map(|p| p.0), seg.join(" "));
        }
        for (n, at) in sylva_verify::geometry::floating(&a.skeleton_mesh, 0.001, sylva_verify::geometry::on_ground(0.001)) {
            println!("loose bark: {n} triangles around {at:.2}");
            for b in 1..g.branches.len() {
                let id = sylva_core::BranchId(b as u32);
                let q = g.branches.points(id)[0];
                if g.branches.points(id).iter().any(|p| p.distance(at) < 0.4) && g.branches.order[b] <= 1 {
                    let pid = g.branches.parent[b].unwrap();
                    println!("   branch {b} {:?} starts {q:.3} r {:.3}, parent {} t {:.3} r {:.3} at {:.3}, parent points {}", g.branches.role[b],
                        g.branches.radii(id)[0], pid.0, g.branches.parent_t[b], g.branches.sample(pid, g.branches.parent_t[b]).2,
                        g.branches.sample(pid, g.branches.parent_t[b]).0, g.branches.points(pid).len());
                }
            }
        }
    }
    Ok(())
}
