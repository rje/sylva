//! Finds stretches of branch whose centre line has no bark around it.
use sylva_mesh::MeshOptions;
use sylva_verify::bvh::Bvh;
fn main() -> anyhow::Result<()> {
    for id in std::env::args().skip(1) {
        let a = sylva_verify::generate(&sylva_species::load_builtin(&id)?, MeshOptions::hero_with_tex(128).without_lods());
        let (g, m) = (&a.graph, &a.skeleton_mesh);
        let tris: Vec<_> = m.indices.as_chunks::<3>().0.iter().map(|t| t.map(|i| m.positions[i as usize])).collect();
        let bvh = Bvh::new(&tris);
        println!("== {id}");
        for b in 0..g.branches.len() {
            let bid = sylva_core::BranchId(b as u32);
            let bare: Vec<f32> = (1..100).map(|k| k as f32 / 100.0).filter(|&t| {
                let (p, _, _) = g.branches.sample(bid, t);
                p.y > 0.05 && !bvh.inside(&tris, p, |_| true) && bvh.nearest(&tris, p).is_none_or(|n| n.2 > 0.001)
            }).collect();
            if !bare.is_empty() {
                let (p, _, r) = g.branches.sample(bid, bare[0]);
                println!("  branch {b} {:?} order {} dead {} severed {:?}: {} of 99 samples bare, t {:.2}..{:.2}, first at {p:.2} r {r:.3}, start {:.2}",
                    g.branches.role[b], g.branches.order[b], g.branches.dead[b], g.branches.severed.get(b), bare.len(), bare[0], bare[bare.len() - 1], g.branches.points(bid)[0]);
            }
        }
    }
    Ok(())
}
