//! Lists loose parts and open bark edges of an assembled small plant.
use std::collections::HashMap;
use sylva_mesh::MeshOptions;
use sylva_verify::geometry as geo;
fn main() -> anyhow::Result<()> {
    for id in std::env::args().skip(1) {
        let a = sylva_verify::generate(&sylva_species::load_builtin(&id)?, MeshOptions::hero_with_tex(128).without_lods());
        println!("== {id}: {} prototypes, {} placed, bark {} triangles", a.prototypes.len(), a.graph.organs.len(), a.skeleton_mesh.triangle_count());
        let mut all = a.skeleton_mesh.clone();
        for i in 0..a.graph.organs.len() {
            if let Some(p) = a.prototypes.get(a.graph.organs.proto_id[i].0 as usize) {
                all.append(&geo::placed(&geo::whole_prototype(p), a.graph.organs.matrix(i)));
            }
        }
        for (n, at) in geo::floating(&all, 0.001, geo::on_ground(0.001)).into_iter().take(12) {
            println!("  loose: {n} triangles around {at:.4}");
        }
        let m = a.skeleton_mesh.split_by_material(0);
        let id = geo::weld(&m.positions);
        let mut e: HashMap<(u32, u32), u32> = HashMap::new();
        for t in m.indices.as_chunks::<3>().0 {
            let v = t.map(|i| id[i as usize]);
            for k in 0..3 {
                *e.entry((v[k].min(v[(k + 1) % 3]), v[k].max(v[(k + 1) % 3]))).or_default() += 1;
            }
        }
        let mut open: Vec<_> = e.iter().filter(|x| *x.1 == 1 && x.0.0 != x.0.1).map(|x| m.positions[x.0.0 as usize]).collect();
        open.sort_by(|p, q| p.y.total_cmp(&q.y));
        println!("  open edges: {}, at {:.3?}", open.len(), open.iter().step_by((open.len() / 8).max(1)).collect::<Vec<_>>());
    }
    Ok(())
}
