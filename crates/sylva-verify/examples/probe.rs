//! Prints bark near a point of a branch: probe <species> <branch> <t>
use sylva_mesh::MeshOptions;
fn main() -> anyhow::Result<()> {
    let a: Vec<String> = std::env::args().collect();
    let plant = sylva_verify::generate(&sylva_species::load_builtin(&a[1])?, MeshOptions::hero_with_tex(128).without_lods());
    let (g, m) = (&plant.graph, &plant.skeleton_mesh);
    let bid = sylva_core::BranchId(a[2].parse()?);
    println!("points {:.3?}\nradii {:.3?}", g.branches.points(bid), g.branches.radii(bid));
    let (p, d, r) = g.branches.sample(bid, a[3].parse()?);
    println!("at {p:.3} heading {d:.2} r {r:.3}");
    // Vertices by distance along the branch direction, with their distance from its axis.
    let mut rows: Vec<(f32, f32)> = m.positions.iter().map(|&q| ((q - p).dot(d), (q - p - d * (q - p).dot(d)).length())).filter(|x| x.0.abs() < 0.35 && x.1 < r * 1.6).collect();
    rows.sort_by(|x, y| x.0.total_cmp(&y.0));
    for w in rows.chunk_by(|x, y| y.0 - x.0 < 0.004) {
        let (lo, hi) = w.iter().fold((f32::MAX, 0.0f32), |s, x| (s.0.min(x.1), s.1.max(x.1)));
        println!("  along {:+.3}: {} vertices, {lo:.3} to {hi:.3} from the axis", w[0].0, w.len());
    }
    println!("in build order:");
    let near: Vec<usize> = (0..m.positions.len()).filter(|&i| m.positions[i].distance(p) < 0.45).collect();
    for run in near.chunk_by(|a, b| b - a == 1).filter(|r| r.len() >= 10) {
        for ring in run.chunks(15) {
            let c = ring.iter().map(|&i| m.positions[i]).sum::<glam::Vec3>() / ring.len() as f32;
            let r = ring.iter().map(|&i| m.positions[i].distance(c)).sum::<f32>() / ring.len() as f32;
            println!("  {} {} vertices around {c:.3}, radius {r:.3}, along {:+.3}", ring[0], ring.len(), (c - p).dot(d));
        }
    }
    Ok(())
}
