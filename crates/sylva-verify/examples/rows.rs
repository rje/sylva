//! What moves in the wind, and why: rows recipe-id... prints the widest rows of each plant and how its parts are held.
fn main() -> anyhow::Result<()> {
    for id in std::env::args().skip(1) {
        let r = sylva_species::load_from_path_or_id(&id)?;
        let a = sylva_verify::generate_as(&r, r.default_seed, r.season, sylva_mesh::MeshOptions::hero_with_tex(64).without_lods());
        let w = &a.wind;
        let h = a.graph.height();
        println!("== {id}: {h:.2} m, {} rows, {} limbs, flutter {:.4}", w.rows.len(), a.graph.limbs.as_ref().map_or(a.graph.branches.len(), |l| l.branches.len()), w.stroke / h);
        let mut n = std::collections::BTreeMap::<&str, (usize, bool, u32, f32, f32)>::new();
        for k in 0..a.graph.organs.len() {
            let (p, on) = (&a.prototypes[a.graph.organs.proto_id[k].0 as usize], w.organ(k));
            let e = n.entry(&p.name).or_insert((0, p.stem.is_some(), 0, 0.0, f32::MAX));
            e.0 += 1;
            if let Some(r) = w.rows.get(on.row as usize) {
                let g = if p.stem.is_some() { 1.0 } else { on.g };
                e.3 = e.3.max(r.shift(14.0) * g * g / h);
                e.4 = e.4.min(r.shift(14.0) * g * g / h);
            }
            e.2 = e.2.max(on.row);
        }
        for (name, (count, stem, _, far, least)) in n { println!("  part {name:24} x{count:<6} {} moves {least:.4} to {far:.4}", if stem { "bends" } else { "rigid" }); }
        let mut by: Vec<usize> = (0..w.rows.len()).collect();
        by.sort_by(|a, b| w.rows[*b].shift(14.0).total_cmp(&w.rows[*a].shift(14.0)));
        for i in by.into_iter().take(4) {
            let r = &w.rows[i];
            println!("  row {i}: moves {:.4}, long {:.3} m, foot y {:.2}, on {} at {:.2}, {:.2} Hz, turn {:.4}", r.shift(14.0) / h, r.length, r.foot.y, r.parent, r.on_parent, r.frequency, r.compliance);
        }
    }
    Ok(())
}
