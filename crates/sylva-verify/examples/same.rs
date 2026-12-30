//! Whether two folders of recipes grow the same plants: same old-folder new-folder [species ...]. Prints what differs.
use rayon::prelude::*;
use sylva_core::SpeciesRecipe;
use glam::Vec3;

fn main() -> anyhow::Result<()> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let mut names: Vec<String> = std::fs::read_dir(&a[1])?.filter_map(|f| f.ok()?.file_name().into_string().ok()).filter(|n| n.ends_with(".toml")).collect();
    names.retain(|n| a.len() < 3 || a[2..].iter().any(|w| *w == n[..n.len() - 5]));
    names.sort();
    let out: Vec<(bool, String)> = names.par_iter().map(|n| {
        let read = |k: usize| SpeciesRecipe::from_toml(&std::fs::read_to_string(format!("{}/{n}", a[k])).unwrap()).unwrap_or_else(|e| panic!("{}/{n}: {e}", a[k]));
        let (x, y) = (read(0), read(1));
        if x.to_toml().unwrap() == y.to_toml().unwrap() {
            return (true, String::new());
        }
        let grow = |r: &SpeciesRecipe| sylva_verify::generate_as(r, r.default_seed, r.season, sylva_mesh::MeshOptions::hero_with_tex(256).without_lods());
        let (p, q) = (grow(&x), grow(&y));
        let mut said = vec![];
        // How far the farthest point lies from where it was, in millimetres.
        let mut far = |what: &str, a: &[Vec3], b: &[Vec3]| {
            let d = if a.len() == b.len() { a.iter().zip(b).map(|(a, b)| a.distance(*b)).fold(0.0, f32::max) * 1e3 } else { f32::INFINITY };
            if d > 0.05 { said.push(format!("{what} by {d:.2} mm")); }
        };
        far("body", &p.skeleton_mesh.positions, &q.skeleton_mesh.positions);
        far("places", &p.graph.organs.position, &q.graph.organs.position);
        for (a, b) in p.prototypes.iter().zip(&q.prototypes) {
            far("leaves", &a.foliage.positions, &b.foliage.positions);
            far("wood", &a.wood.positions, &b.wood.positions);
            far("flowers", &a.accent.positions, &b.accent.positions);
        }
        let hue = |a: &[Vec3], b: &[Vec3]| a.iter().zip(b).map(|(a, b)| (*a - *b).abs().max_element()).fold(0.0, f32::max);
        let c = p.prototypes.iter().zip(&q.prototypes).map(|(a, b)| hue(&a.foliage.colors, &b.foliage.colors).max(hue(&a.accent.colors, &b.accent.colors))).fold(hue(&p.skeleton_mesh.colors, &q.skeleton_mesh.colors), f32::max);
        if c > 0.004 { said.push(format!("colours by {c:.3}")); }
        let maps = |g: &sylva_core::mesh::GeneratedAsset| {
            let t = &g.textures;
            [&t.bark_albedo, &t.bark_normal, &t.bark_orm, &t.bark_height, &t.leaf_albedo, &t.leaf_normal, &t.leaf_orm, &t.leaf_sss, &t.accent_albedo, &t.accent_normal, &t.accent_orm].map(|i| i.data.clone())
        };
        // The largest step between two pixels, out of 255.
        let step = maps(&p).iter().zip(&maps(&q)).map(|(a, b)| if a.len() == b.len() { a.iter().zip(b).map(|(a, b)| a.abs_diff(*b)).max().unwrap_or(0) } else { 255 }).max().unwrap_or(0);
        if step > 1 { said.push(format!("pictures by {step}")); }
        (said.is_empty(), format!("{n}: {}", said.join(", ")))
    }).collect();
    let differ: Vec<_> = out.iter().filter(|o| !o.0).collect();
    differ.iter().for_each(|d| println!("{}", d.1));
    println!("{} recipes, {} written alike, {} grow the same, {} differ", out.len(), out.iter().filter(|o| o.1.is_empty()).count(), out.iter().filter(|o| o.0 && !o.1.is_empty()).count(), differ.len());
    Ok(())
}
