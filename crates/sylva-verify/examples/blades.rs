//! How many leaf blades, organs, branches and triangles each plant has: `-- species…`
use rayon::prelude::*;
fn blades(m: &sylva_core::MeshData) -> usize {
    let mut up: Vec<u32> = (0..m.positions.len() as u32).collect();
    fn find(p: &mut [u32], mut x: u32) -> u32 {
        while p[x as usize] != x {
            p[x as usize] = p[p[x as usize] as usize];
            x = p[x as usize];
        }
        x
    }
    for t in m.indices.as_chunks::<3>().0 {
        for k in 1..3 {
            let (a, b) = (find(&mut up, t[0]), find(&mut up, t[k]));
            up[b as usize] = a;
        }
    }
    let mut roots: Vec<u32> = m.indices.iter().map(|&i| find(&mut up, i)).collect();
    roots.sort_unstable();
    roots.dedup();
    roots.len()
}
fn main() {
    let ids: Vec<String> = std::env::args().skip(1).collect();
    ids.par_chunks(1).for_each(|id| {
        let r = sylva_species::load_builtin(&id[0]).unwrap();
        let a = sylva_verify::generate(&r, sylva_mesh::MeshOptions::hero_with_tex(128).without_lods());
        let each: Vec<[usize; 2]> = a.prototypes.iter().map(|p| [blades(&p.foliage) + blades(&p.accent), p.wood.triangle_count() + p.foliage.triangle_count() + p.accent.triangle_count()]).collect();
        let sum = |k: usize| a.graph.organs.proto_id.iter().filter_map(|i| each.get(i.0 as usize)).map(|e| e[k]).sum::<usize>();
        println!("{} organs {} blades {} branches {} tris {}", id[0], a.graph.organs.len(), sum(0), a.graph.branches.len(), sum(1) + a.skeleton_mesh.triangle_count());
    });
}
