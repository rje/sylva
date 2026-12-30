//! Plants that hardly move in the wind: the farthest any part of it goes in a fresh wind, as a share of the plant's height.
//! With `all`, every plant, to compare two versions.
use rayon::prelude::*;
fn main() -> anyhow::Result<()> {
    let all = sylva_species::load_all_builtin()?;
    let mut found: Vec<(f32, usize, String)> = all
        .par_iter()
        .map(|r| {
            let a = sylva_verify::generate_as(r, r.default_seed, r.season, sylva_mesh::MeshOptions::hero_with_tex(64).without_lods());
            // What is drawn counts: a limb in the table may carry nothing, or everything by its foot.
            let go = |row: u32, g: f32| a.wind.rows.get(row as usize).map_or(0.0, |r| r.shift(14.0) * g * g);
            let body = a.skeleton_mesh.wind.iter().map(|w| go(w.row, w.g));
            let parts = (0..a.graph.organs.len()).map(|k| {
                let on = a.wind.organ(k);
                go(on.row, if a.prototypes[a.graph.organs.proto_id[k].0 as usize].stem.is_some() { 1.0 } else { on.g })
            });
            // Leaves flutter on top of that.
            let far = body.chain(parts).fold(0.0, f32::max) + if a.wind.is_still() { 0.0 } else { a.wind.stroke };
            (far / a.graph.height().max(0.01), a.wind.rows.len(), format!("{} ({})", r.id, r.family))
        })
        .collect();
    found.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.2.cmp(&b.2)));
    let all = std::env::args().any(|a| a == "all");
    for (far, rows, id) in found.iter().filter(|f| all || f.0 < 0.01) {
        println!("{far:.4} {rows:>4} {id}");
    }
    Ok(())
}
