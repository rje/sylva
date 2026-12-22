//! How far twigs sit from the point on the growth line they were given, and that point from the bark.
use sylva_mesh::MeshOptions;
fn main() -> anyhow::Result<()> {
    for id in std::env::args().skip(1) {
        let a = sylva_verify::generate(&sylva_species::load_builtin(&id)?, MeshOptions::hero_with_tex(128).without_lods());
        let g = &a.graph;
        let drift = (0..g.organs.len()).map(|i| g.branches.sample(g.organs.host_branch[i], g.organs.host_t[i]).0.distance(g.organs.position[i])).fold(0.0f32, f32::max);
        println!("{id}: largest drift from the growth line {:.2} mm", drift * 1000.0);
        let Some(&(p, _)) = sylva_verify::geometry::detached_organs(&a, 0.001).first() else { continue };
        let i = g.organs.position.iter().position(|q| *q == p).unwrap();
        let b = g.organs.host_branch[i];
        println!("  growth points {:.3?}", g.branches.points(b));
        let mut near: Vec<_> = a.skeleton_mesh.positions.iter().filter(|q| q.distance(p) < 0.35).collect();
        near.sort_by(|x, y| x.distance(p).total_cmp(&y.distance(p)));
        println!("  twig {p:.3}, nearest bark {:.3?}", &near[..near.len().min(8)]);
    }
    Ok(())
}
