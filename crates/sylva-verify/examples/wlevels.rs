//! What each detail level is made of, and how its parts are held: wlevels recipe.toml [seed-step]
use sylva_core::SpeciesRecipe;
use sylva_mesh::MeshOptions;
use std::collections::BTreeMap;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let r = SpeciesRecipe::from_toml(&std::fs::read_to_string(&a[1]).unwrap()).unwrap();
    let k = a.get(2).map_or(0, |k| k.parse::<u64>().unwrap());
    let g = sylva_verify::generate_as(&r, r.default_seed + k * 7919, r.season, MeshOptions::hero_with_tex(256));
    println!("{} rows, {} branches, {} organs, {:.2} m, sizes {:?}", g.wind.rows.len(), g.graph.branches.len(), g.graph.organs.len(), g.graph.height(), g.graph.lod_sizes());
    for (i, l) in g.lods.as_ref().unwrap().levels.iter().enumerate() {
        let m = &l.mesh;
        let mut by: BTreeMap<u32, (usize, f32, f32)> = BTreeMap::new();
        for t in m.indices.as_chunks::<3>().0 {
            let e = by.entry(m.mat_ids[t[0] as usize] as u32).or_insert((0, f32::MAX, f32::MIN));
            e.0 += 1;
            for v in t { let y = m.positions[*v as usize].y; e.1 = e.1.min(y); e.2 = e.2.max(y); }
        }
        println!("LOD{i} budget {}: {}", l.target_tris, by.iter().map(|(k, v)| format!("mat {k}: {} tris, y {:.2}..{:.2}", v.0, v.1, v.2)).collect::<Vec<_>>().join("; "));
    }
}
