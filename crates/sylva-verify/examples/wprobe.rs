//! Bark edges whose two ends are held farther apart than they are: wprobe recipe.toml seed-step...
use sylva_core::{BranchId, SpeciesRecipe};
use sylva_mesh::MeshOptions;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let r = SpeciesRecipe::from_toml(&std::fs::read_to_string(&a[1]).unwrap()).unwrap();
    for k in a[2..].iter().map(|k| k.parse::<u64>().unwrap()) {
        let g = sylva_verify::generate_as(&r, r.default_seed + k * 7919, r.season, MeshOptions::hero_with_tex(128).without_lods());
        let (m, b, w) = (&g.skeleton_mesh, &g.graph.branches, &g.wind);
        let mut out: Vec<(f32, u32, u32)> = Vec::new();
        for t in m.indices.as_chunks::<3>().0 {
            for (i, j) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                let (p, q) = (m.wind[i as usize], m.wind[j as usize]);
                let len = m.positions[i as usize].distance(m.positions[j as usize]);
                let gap = if p.row == q.row { (p.g - q.g).abs() * w.rows[p.row as usize].length } else {
                    let (u, v) = if w.rows[p.row as usize].parent == q.row as i32 { (p, q) } else if w.rows[q.row as usize].parent == p.row as i32 { (q, p) } else { continue };
                    let row = w.rows[u.row as usize];
                    u.g * row.length + (row.on_parent - v.g).abs() * w.rows[v.row as usize].length
                };
                if gap > len * 1.8 + 0.004 { out.push((gap - len, i, j)); }
            }
        }
        out.sort_by(|a, b| b.0.total_cmp(&a.0));
        println!("== seed+{k}: {} of {} edges", out.len(), m.indices.len());
        for (gap, i, j) in out.iter().take(14) {
            let (p, q) = (m.positions[*i as usize], m.positions[*j as usize]);
            let (u, v) = (m.wind[*i as usize], m.wind[*j as usize]);
            let near = (0..b.len()).filter(|&n| b.points(BranchId(n as u32)).len() > 1).min_by(|&x, &y| {
                let d = |n: usize| (0..=60).map(|s| b.sample(BranchId(n as u32), s as f32 / 60.0)).map(|s| (s.0.distance(p) - s.2).abs()).fold(f32::MAX, f32::min);
                d(x).total_cmp(&d(y))
            }).unwrap();
            println!(" {:.0} mm more than its {:.0} mm at {p:.3}: row {} g {:.3} L {:.2} parent {} on {:.3} | row {} g {:.3} L {:.2} parent {} on {:.3} | near #{near} {:?} bone {} {}", gap * 1e3, p.distance(q) * 1e3, u.row, u.g, w.rows[u.row as usize].length, w.rows[u.row as usize].parent, w.rows[u.row as usize].on_parent, v.row, v.g, w.rows[v.row as usize].length, w.rows[v.row as usize].parent, w.rows[v.row as usize].on_parent, b.role[near], m.bone_ids.get(*i as usize).copied().unwrap_or(0), m.bone_ids.get(*j as usize).copied().unwrap_or(0));
        }
    }
}
