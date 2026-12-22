//! Lists the lowest twigs of a tree and the branches that lead to them.
use sylva_core::{BranchId, Season};
fn main() -> anyhow::Result<()> {
    for id in std::env::args().skip(1) {
        let r = sylva_species::load_builtin(&id)?;
        let g = sylva_growth::grow_plant(&r, r.default_seed, 1.0, Season::Summer);
        let mut low: Vec<usize> = (0..g.organs.len()).collect();
        low.sort_by(|a, b| g.organs.position[*a].y.total_cmp(&g.organs.position[*b].y));
        for &o in low.iter().take(6) {
            println!("{id}: twig at {:.2}", g.organs.position[o]);
            let mut b = Some(g.organs.host_branch[o]);
            while let Some(BranchId(i)) = b {
                let p = g.branches.points(BranchId(i));
                println!("    {:?} order {} from {:.2} to {:.2}, {} points", g.branches.role[i as usize], g.branches.order[i as usize], p[0], p[p.len() - 1], p.len());
                b = g.branches.parent[i as usize];
            }
        }
    }
    Ok(())
}
