//! A number for the shape of every plant in a folder of recipes, to see which of them a change of the code touches: prints folder.
use rayon::prelude::*;
use sylva_core::SpeciesRecipe;

fn main() -> anyhow::Result<()> {
    let mut names: Vec<_> = std::fs::read_dir(std::env::args().nth(1).unwrap_or("recipes".into()))?.filter_map(|f| Some(f.ok()?.path())).filter(|n| n.extension().is_some_and(|e| e == "toml")).collect();
    names.sort();
    let out: Vec<String> = names.par_iter().map(|n| {
        let r = SpeciesRecipe::from_toml(&std::fs::read_to_string(n).unwrap()).unwrap();
        let g = sylva_verify::generate_as(&r, r.default_seed, r.season, sylva_mesh::MeshOptions::hero_with_tex(64).without_lods());
        let mut sum = 0u64;
        let mut faces = 0;
        for m in std::iter::once(&g.skeleton_mesh).chain(g.prototypes.iter().flat_map(|p| [&p.foliage, &p.wood, &p.accent])) {
            faces += m.indices.len() / 3;
            m.positions.iter().for_each(|p| p.to_array().iter().for_each(|x| sum = sylva_core::splitmix64(sum ^ u64::from(x.to_bits()))));
        }
        format!("{} {sum:016x} {} models {faces} faces", r.id, g.prototypes.len())
    }).collect();
    out.iter().for_each(|o| println!("{o}"));
    Ok(())
}
