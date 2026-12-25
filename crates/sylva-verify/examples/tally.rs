use rayon::prelude::*;
use sylva_core::SpeciesRecipe;
use sylva_mesh::MeshOptions;
use sylva_verify::geometry;
fn main() {
    let lim = sylva_verify::Limits::load(std::path::Path::new("quality/gates.toml")).unwrap().geometry;
    for id in std::env::args().skip(1) {
        let r = SpeciesRecipe::from_toml(&std::fs::read_to_string(if id.contains("/") { id.clone() } else { format!("recipes/{id}.toml") }).unwrap()).unwrap();
        let mut seeds: Vec<(u64, f32)> = (0..std::env::var("N").ok().and_then(|v| v.parse().ok()).unwrap_or(lim.seeds)).map(|k| (k, 1.0)).collect();
        seeds.extend(lim.young_ages.iter().flat_map(|&a| (0..std::env::var("Y").ok().and_then(|v| v.parse().ok()).unwrap_or(lim.young_seeds)).map(move |k| (k, a))));
        let mut all = Vec::new();
        for some in seeds.chunks(4) {
            all.par_extend(some.par_iter().map(|&(k, age)| {
                let aged = SpeciesRecipe { age: r.age * age, ..r.clone() };
                geometry::check(&sylva_verify::generate_as(&aged, r.default_seed + k * 7919, r.season, MeshOptions::hero_with_tex(128).without_lods()), lim.measures())
            }));
        }
        let t = |f: fn(&geometry::GeometryReport) -> usize| format!("{:>4}/{:<2}", all.iter().map(f).sum::<usize>(), all.iter().filter(|g| f(g) > 0).count());
        println!("{id:24} inv {} deg {} nm {} open {} float {} feet {} kink {}  bad {}", t(|g| g.inverted), t(|g| g.degenerate), t(|g| g.non_manifold), t(|g| g.open_edges), t(|g| g.floating), t(|g| g.exposed_feet), t(|g| g.kinks), all.iter().filter(|g| !lim.accepts(g)).count());
        if std::env::var_os("NOTES").is_some() { for ((k, a), g) in seeds.iter().zip(&all) { for n in &g.notes { println!("    seed+{k} age {a}: {n}"); } } }
    }
}
