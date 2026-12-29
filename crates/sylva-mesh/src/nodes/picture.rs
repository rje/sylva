//! Pictures painted from formulas: a tile that repeats, or one of its own for a surface.

use super::*;
use rayon::prelude::*;
use sylva_core::ImageBuf;
use sylva_core::formula::{U, V};

/// What is painted at one spot: colour, roughness, and the relief's slope to the right and up.
fn spot(f: &[Formula; 3], p: &Place, right: Vec3, up: Vec3, flat: bool, coarse: f32) -> (Vec3, f32, Vec2, f32) {
    let step = p.cell;
    let moved = |d: Vec3, x: f32, y: f32| {
        let q = Vec3::new(p.of[4], p.of[5], p.of[6]) + d;
        if flat { p.with(U, p.of[U] + x).with(V, p.of[V] + y) } else { p.at(q) }
    };
    // The mesh has the coarse part of the relief already.
    let relief = |q: Place| f[2].num(&q) - if coarse > 0.0 { f[2].num(&Place { cell: coarse, ..q }) } else { 0.0 };
    let here = relief(*p);
    let slope = Vec2::new(relief(moved(right * step, step, 0.0)) - here, relief(moved(up * step, 0.0, step)) - here) / step;
    (f[0].at(p).clamp(Vec3::ZERO, Vec3::ONE), f[1].num(p).clamp(0.05, 1.0), slope, here)
}

fn put(set: &mut [ImageBuf; 4], i: usize, (colour, rough, slope, relief): (Vec3, f32, Vec2, f32), deep: f32) {
    let n = Vec3::new(-slope.x, -slope.y, 1.0).normalize() * 0.5 + 0.5;
    let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
    let i = i * 4;
    set[0].data[i..i + 4].copy_from_slice(&[crate::raster::linear_to_srgb_u8(colour.x), crate::raster::linear_to_srgb_u8(colour.y), crate::raster::linear_to_srgb_u8(colour.z), 255]);
    set[1].data[i..i + 4].copy_from_slice(&[byte(n.x), byte(n.y), byte(n.z), 255]);
    // Hollows see less of the sky.
    let open = 1.0 - 0.6 * sylva_core::formula::smooth(-relief / deep);
    set[2].data[i..i + 4].copy_from_slice(&[byte(open), byte(rough), 0, 255]);
    let h = byte(0.5 + 0.5 * relief / deep);
    set[3].data[i..i + 4].copy_from_slice(&[h, h, h, 255]);
}

/// The block that paints a picture, if there is one. One for each graph: engines get one bark.
fn painter<'a>(group: &'a NodeGraph, path: &mut Vec<&'a str>) -> Option<&'a NodeGraph> {
    for (name, node) in group {
        path.push(name);
        match op_of(node) {
            Some(("paint", t)) if t.contains_key("picture") || t.contains_key("tile") => return Some(t),
            None if let NodeInput::Table(t) = node && let Some(hit) = painter(t, path) => return Some(hit),
            _ => {}
        }
        path.pop();
    }
    None
}

pub(super) fn bake(recipe: &SpeciesRecipe, group: &NodeGraph, seed: u64, season: Season, res: u32, set: &mut TextureSet, m: &mut MeshData) -> Res<()> {
    let mut path = Vec::new();
    let Some(inputs) = painter(group, &mut path) else { return Ok(()) };
    let world = World { recipe, draft: false };
    let mut given = root(recipe, recipe.age, season);
    // Inside a group, values that callers hand in do not exist here; the picture is the same for all of them.
    let scope = Scope { world: &world, group, given: std::mem::take(&mut given), outline: None, seed: splitmix64(seed), above: None, made: Mutex::default() };
    let name = path.pop().unwrap_or("paint");
    let own = path.iter().try_fold(group, |g, n| match g.get(*n) { Some(NodeInput::Table(t)) => Ok(t), _ => Err("lost") })?;
    let inner = Scope { world: &world, group: own, given: HashMap::new(), outline: None, seed: scope.seed, above: Some(&scope), made: Mutex::default() };
    let b = Block { scope: if path.is_empty() { &scope } else { &inner }, inputs, seed: splitmix64(scope.seed ^ hash_str(name)) };
    let f = [b.formula("colour", 0.5)?, b.formula("rough", recipe.bark.roughness)?, b.formula("relief", 0.0)?];
    let n = res as usize;
    let mut out = [0; 4].map(|_| ImageBuf::new(res, res));
    let tile = b.number("tile", 0.0)?;
    if tile > 0.0 {
        let cell = tile / n as f32;
        let spots: Vec<_> = (0..n * n)
            .into_par_iter()
            .map(|i| {
                let (x, y) = ((i % n) as f32 + 0.5, (n - 1 - i / n) as f32 + 0.5);
                let p = Place { cell, chart: [tile, tile], wrap: tile, element: 0, ..Default::default() }.with(U, x * cell).with(V, y * cell);
                spot(&f, &p, Vec3::ZERO, Vec3::ZERO, true, 0.0)
            })
            .collect();
        let deep = depth(&spots);
        spots.into_iter().enumerate().for_each(|(i, s)| put(&mut out, i, s, deep));
    } else {
        let Some(charts) = crate::skin::lay_out(m, n) else { return Err("this surface is in too many pieces for a picture of its own".into()) };
        let (mesh, tris) = charts;
        let coarse = mean_edge(&mesh);
        let mut done = vec![false; n * n];
        let spots: Vec<Vec<(usize, _)>> = tris
            .par_iter()
            .map(|&(t, right, up)| {
                let ids = t.map(|i| i as usize);
                let px = ids.map(|i| Vec2::new(mesh.uvs[i].x, 1.0 - mesh.uvs[i].y) * n as f32 - 0.5);
                let area = (px[1] - px[0]).perp_dot(px[2] - px[0]);
                if area.abs() < 1e-9 {
                    return vec![];
                }
                let cell = ((mesh.positions[ids[1]] - mesh.positions[ids[0]]).cross(mesh.positions[ids[2]] - mesh.positions[ids[0]]).length() / area.abs()).sqrt();
                let (lo, hi) = (px[0].min(px[1]).min(px[2]) - 1.0, px[0].max(px[1]).max(px[2]) + 1.0);
                let mut out = Vec::new();
                for y in lo.y.max(0.0) as usize..=(hi.y as usize).min(n - 1) {
                    for x in lo.x.max(0.0) as usize..=(hi.x as usize).min(n - 1) {
                        let q = Vec2::new(x as f32, y as f32);
                        let w: [f32; 3] = std::array::from_fn(|k| (px[(k + 1) % 3] - q).perp_dot(px[(k + 2) % 3] - q) / area);
                        // A little past the edge, so that no gap shows between patches.
                        if w.iter().all(|w| *w > -1.0 / area.abs().sqrt().max(1.0)) {
                            let mix = |v: &[Vec3]| (0..3).map(|k| v[ids[k]] * w[k]).sum::<Vec3>();
                            let normal = mix(&mesh.normals).normalize_or(Vec3::Y);
                            let p = Place { cell, ..Default::default() }.at(mix(&mesh.positions)).facing(normal);
                            let own = |d: Vec3| (d - normal * d.dot(normal)).normalize_or(d);
                            let within = w.iter().all(|w| *w >= 0.0);
                            out.push((y * n + x, (within, spot(&f, &p, own(right), own(up), false, coarse))));
                        }
                    }
                }
                out
            })
            .collect();
        let flat: Vec<_> = spots.iter().flatten().map(|s| s.1.1).collect();
        let deep = depth(&flat);
        for (i, (within, s)) in spots.into_iter().flatten() {
            if within || !done[i] {
                put(&mut out, i, s, deep);
                done[i] = true;
            }
        }
        *m = mesh;
    }
    let [albedo, normal, orm, height] = out;
    (set.bark_albedo, set.bark_normal, set.bark_orm, set.bark_height) = (albedo, normal, orm, height);
    Ok(())
}

/// How deep the relief usually goes.
fn depth(spots: &[(Vec3, f32, Vec2, f32)]) -> f32 {
    (3.0 * spots.iter().map(|s| s.3.abs()).sum::<f32>() / spots.len().max(1) as f32).max(1e-5)
}

fn mean_edge(m: &MeshData) -> f32 {
    let sum: f32 = m.indices.as_chunks::<3>().0.iter().map(|t| m.positions[t[0] as usize].distance(m.positions[t[1] as usize])).sum();
    sum * 3.0 / m.indices.len().max(1) as f32
}
