//! Where a plant's triangles go, and how much of it can ever be seen from outside.
use glam::Vec3;
use std::collections::HashSet;
use sylva_mesh::MeshOptions;

fn main() -> anyhow::Result<()> {
    for id in std::env::args().skip(1) {
        let a = sylva_verify::generate(&sylva_species::load_builtin(&id)?, MeshOptions::hero_with_tex(128).without_lods());
        let org = &a.graph.organs;
        println!("== {id}: {} parts from {} prototypes", org.len(), a.prototypes.len());
        let (mut wood, mut leaf, mut acc) = (0usize, 0usize, 0usize);
        let mut uses = vec![0usize; a.prototypes.len()];
        for p in &org.proto_id {
            uses[p.0 as usize] += 1;
            let q = &a.prototypes[p.0 as usize];
            wood += q.wood.triangle_count();
            leaf += q.foliage.triangle_count();
            acc += q.accent.triangle_count();
        }
        let m = 1e6;
        println!("   bark {:.2}M, twig wood {:.1}M, foliage {:.1}M, accent {:.1}M", a.skeleton_mesh.triangle_count() as f64 / m, wood as f64 / m, leaf as f64 / m, acc as f64 / m);
        for (i, p) in a.prototypes.iter().enumerate() {
            println!("   {:8} light {:.2}: {:5} uses x {:6} wood + {:6} foliage, verts/tris {:.2}", p.name, a.graph.prototypes[i].light_exposure, uses[i], p.wood.triangle_count(), p.foliage.triangle_count(), p.foliage.positions.len() as f32 / p.foliage.triangle_count().max(1) as f32);
        }
        // Splat every foliage triangle's middle into depth maps from 26 directions; a part is seen if any of its points
        // lies within a few centimetres of the front.
        let pts: Vec<(usize, Vec3)> = (0..org.len())
            .flat_map(|i| {
                let x = org.matrix(i);
                let f = &a.prototypes[org.proto_id[i].0 as usize].foliage;
                let n = f.triangle_count();
                (0..n).step_by((n / 160).max(1)).map(move |t| (i, x.transform_point3(f.positions[f.indices[t * 3] as usize]))).collect::<Vec<_>>()
            })
            .collect();
        let (mut seen, mut hits) = (HashSet::new(), vec![0u32; org.len()]);
        let cell = a.graph.height() / 700.0;
        for k in 0..26 {
            let y = -0.25 + 1.2 * (k as f32 + 0.5) / 26.0;
            let ang = k as f32 * 2.399_963;
            let d = Vec3::new(ang.cos() * (1.0 - y * y).max(0.0).sqrt(), y, ang.sin() * (1.0 - y * y).max(0.0).sqrt()).normalize();
            let r = d.any_orthonormal_vector();
            let u = d.cross(r);
            let key = |p: Vec3| ((p.dot(r) / cell).floor() as i32, (p.dot(u) / cell).floor() as i32);
            let mut front = std::collections::HashMap::new();
            for (_, p) in &pts {
                let z = front.entry(key(*p)).or_insert(f32::MIN);
                *z = f32::max(*z, p.dot(d));
            }
            for (i, p) in &pts {
                if p.dot(d) > front[&key(*p)] - 0.03 {
                    seen.insert(*i);
                    hits[*i] += 1;
                }
            }
        }
        let mut h = hits.clone();
        h.sort_unstable();
        let total: u64 = h.iter().map(|x| u64::from(*x)).sum();
        let mut acc = 0u64;
        let hidden = h.iter().take_while(|x| { acc += u64::from(**x); acc * 50 < total }).count();
        println!("   seen from outside: {} of {} parts; the least visible {} together make 2% of what is seen", seen.len(), org.len(), hidden);
    }
    Ok(())
}
