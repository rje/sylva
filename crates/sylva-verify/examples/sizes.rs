use rayon::prelude::*;
use sylva_verify::traits;
fn main() {
    let n: u64 = std::env::var("N").ok().and_then(|v| v.parse().ok()).unwrap_or(9);
    for id in std::env::args().skip(1) {
        let r = sylva_species::load_from_path_or_id(&id).unwrap();
        let dir = |d: &str| std::path::PathBuf::from(format!("quality/{d}"));
        let Some(t) = traits::ranges(&dir("references"), &r.id).unwrap().or_else(|| traits::ranges(&dir("species"), &r.id).unwrap()) else { println!("{id}: no ranges"); continue };
        let plants: Vec<Vec<Option<f32>>> = (0..n).into_par_iter().map(|k| {
            let seed = r.default_seed + k * 7919;
            let one = r.individual(seed);
            let a = sylva_verify::generate_as(&r, seed, r.season, sylva_mesh::MeshOptions::hero_with_tex(128).without_lods());
            t.iter().map(|t| if t.name == "plant_height_at_first_arms" { None } else { traits::measure(&t.name, &a, &one, seed) }).collect()
        }).collect();
        println!("{id}");
        for (i, t) in t.iter().enumerate() {
            let mut v: Vec<f32> = plants.iter().filter_map(|p| p[i]).collect();
            if v.is_empty() { println!("    {:<24} not measured, published {} to {}", t.name, t.min, t.max); continue }
            v.sort_by(f32::total_cmp);
            let out = v.iter().filter(|v| !t.contains(**v)).count();
            println!("    {:<24} {:.4} {:.4} {:.4}  published {} to {}  {}", t.name, v[0], v[v.len() / 2], v[v.len() - 1], t.min, t.max, if out > 0 { format!("OUT {out}/{}", v.len()) } else { "ok".into() });
        }
    }
}
