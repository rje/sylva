//! Pictures painted from formulas: a tile that repeats, or one of its own for a surface.

use super::*;
use rayon::prelude::*;
use sylva_core::ImageBuf;
use sylva_core::formula::{U, V};

/// What is painted at one spot: colour, roughness, how far the relief stands out, and how wide the spot is.
#[derive(Clone, Copy, Default)]
struct Spot {
    colour: Vec3,
    rough: f32,
    relief: f32,
    cell: f32,
    /// How much light passes.
    through: f32,
}

/// Turns spots into pictures. Slopes come from the spots beside, those without width lie outside; `wraps` joins the edges.
fn develop(spots: &[Spot], n: usize, wraps: bool) -> [ImageBuf; 5] {
    let painted = spots.iter().filter(|s| s.cell > 0.0);
    let (sum, count) = painted.fold((0.0f64, 0.0f64), |(s, c), p| (s + f64::from(p.relief.abs()), c + 1.0));
    let deep = (3.0 * sum / count.max(1.0)).max(1e-5) as f32;
    let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
    let texel = |i: usize| -> [[u8; 4]; 5] {
        let (s, x, y) = (&spots[i], i % n, i / n);
        if s.cell <= 0.0 {
            return [[128, 128, 128, 255], [128, 128, 255, 255], [255, 200, 0, 255], [128, 128, 128, 255], [0, 0, 0, 255]];
        }
        let beside = |dx: isize, dy: isize| {
            let (x, y) = (x as isize + dx, y as isize + dy);
            let size = n as isize;
            let (x, y) = if wraps { (x.rem_euclid(size), y.rem_euclid(size)) } else { (x.clamp(0, size - 1), y.clamp(0, size - 1)) };
            Some(&spots[(y * size + x) as usize]).filter(|q| q.cell > 0.0)
        };
        let slope = |ahead: Option<&Spot>, behind: Option<&Spot>| {
            let steps = f32::from(u8::from(ahead.is_some())) + f32::from(u8::from(behind.is_some()));
            (ahead.map_or(s.relief, |q| q.relief) - behind.map_or(s.relief, |q| q.relief)) / (steps.max(1.0) * s.cell)
        };
        // Rows run down the picture and `v` up.
        let way = Vec3::new(-slope(beside(1, 0), beside(-1, 0)), -slope(beside(0, -1), beside(0, 1)), 1.0).normalize() * 0.5 + 0.5;
        let c = s.colour.clamp(Vec3::ZERO, Vec3::ONE).to_array().map(crate::raster::linear_to_srgb_u8);
        // Hollows see less of the sky.
        let open = 1.0 - 0.6 * sylva_core::formula::smooth(-s.relief / deep);
        let h = byte(0.5 + 0.5 * s.relief / deep);
        let l = byte(s.through);
        [[c[0], c[1], c[2], 255], [byte(way.x), byte(way.y), byte(way.z), 255], [byte(open), byte(s.rough), 0, 255], [h, h, h, 255], [l, l, l, 255]]
    };
    let all: Vec<_> = (0..n * n).into_par_iter().map(texel).collect();
    std::array::from_fn(|k| {
        let mut b = ImageBuf::new(n as u32, n as u32);
        b.data.as_chunks_mut::<4>().0.iter_mut().zip(&all).for_each(|(o, t)| *o = t[k]);
        b
    })
}

/// The block that paints a picture for the leaves, or for the wood, and the groups it is in. One for each: engines get one bark and one leaf.
fn painter<'a>(group: &'a NodeGraph, leaves: bool, path: &mut Vec<&'a str>) -> Option<&'a NodeGraph> {
    for (name, node) in group {
        path.push(name);
        match op_of(node) {
            Some(("paint", t)) if (t.contains_key("picture") || t.contains_key("tile")) && matches!(t.get("to"), Some(NodeInput::Text(to)) if to == "leaf") == leaves => return Some(t),
            None if let NodeInput::Table(t) = node && let Some(hit) = painter(t, leaves, path) => return Some(hit),
            _ => {}
        }
        path.pop();
    }
    None
}

pub(super) fn bake(recipe: &SpeciesRecipe, group: &NodeGraph, seed: u64, season: Season, res: u32, set: &mut TextureSet, m: &mut MeshData) -> Res<()> {
    if let Some([albedo, normal, orm, height, _]) = picture(recipe, group, false, seed, season, res, m)? {
        (set.bark_albedo, set.bark_normal, set.bark_orm, set.bark_height) = (albedo, normal, orm, height);
    }
    if let Some([albedo, normal, orm, _, through]) = picture(recipe, group, true, seed, season, res.min(2048), m)? {
        (set.leaf_albedo, set.leaf_normal, set.leaf_orm, set.leaf_sss) = (albedo, normal, orm, through);
    }
    Ok(())
}

fn picture(recipe: &SpeciesRecipe, group: &NodeGraph, leaves: bool, seed: u64, season: Season, res: u32, m: &mut MeshData) -> Res<Option<[ImageBuf; 5]>> {
    let mut path = Vec::new();
    let Some(inputs) = painter(group, leaves, &mut path) else { return Ok(None) };
    let world = World { recipe, draft: false, needs: Mutex::default() };
    let mut given = root(recipe, recipe.age, season);
    // Inside a group, values that callers hand in do not exist here; the picture is the same for all of them.
    let scope = Scope { world: &world, group, given: std::mem::take(&mut given), outline: None, seed: splitmix64(seed), deep: 0, stand: Stand::HOME, above: None, made: Mutex::default(), pieces: Mutex::default(), known: Mutex::default() };
    let name = path.pop().unwrap_or("paint");
    let own = path.iter().try_fold(group, |g, n| match g.get(*n) { Some(NodeInput::Table(t)) => Ok(t), _ => Err("lost") })?;
    let inner = Scope { world: &world, group: own, given: HashMap::new(), outline: None, seed: scope.seed, deep: 0, stand: Stand::HOME, above: Some(&scope), made: Mutex::default(), pieces: Mutex::default(), known: Mutex::default() };
    let b = Block { scope: if path.is_empty() { &scope } else { &inner }, inputs, seed: splitmix64(scope.seed ^ hash_str(name)) };
    let rough = if leaves { recipe.foliage.roughness } else { recipe.bark.roughness };
    let f = b.several(&[("colour", 0.5), ("rough", rough), ("relief", 0.0), ("through", 0.75)])?;
    let n = res as usize;
    let tile = b.number("tile", 0.0)?;
    let paint = |p: &Place, relief_there: f32| {
        let [colour, rough, relief, through] = f.all::<4>(p);
        Spot { colour, rough: rough.x.clamp(0.05, 1.0), relief: relief.x - relief_there, cell: p.cell, through: through.x }
    };
    let spots = if tile > 0.0 {
        let cell = tile / n as f32;
        (0..n * n)
            .into_par_iter()
            .map(|i| {
                let (x, y) = ((i % n) as f32 + 0.5, (n - 1 - i / n) as f32 + 0.5);
                paint(&Place { cell, chart: [tile, tile], wrap: tile, ..Default::default() }.with(U, x * cell).with(V, y * cell), 0.0)
            })
            .collect()
    } else if leaves {
        return Err("a picture for leaves is a tile, which all of them share: give `tile`".into());
    } else {
        // In a small picture the gaps between patches may not fit; closer ones are better than none.
        let Some((mesh, tris)) = (0..4).find_map(|k| crate::skin::lay_out(m, n << k)) else { return Err("this surface is in too many pieces for a picture of its own".into()) };
        // The mesh has the coarse part of the relief already: what its corners would show of it.
        let (coarse, relief) = (mean_edge(&mesh), b.formula("relief", 0.0)?);
        let there: Vec<f32> = (0..mesh.positions.len()).into_par_iter().map(|i| relief.num(&Place { cell: coarse, ..Default::default() }.at(mesh.positions[i]).facing(mesh.normals[i]))).collect();
        let found: Vec<Vec<(usize, bool, Spot)>> = tris
            .par_iter()
            .map(|(t, border)| {
                let ids = t.map(|i| i as usize);
                let px = ids.map(|i| Vec2::new(mesh.uvs[i].x, 1.0 - mesh.uvs[i].y) * n as f32 - 0.5);
                let area = (px[1] - px[0]).perp_dot(px[2] - px[0]);
                if area.abs() < 1e-9 {
                    return vec![];
                }
                let cell = ((mesh.positions[ids[1]] - mesh.positions[ids[0]]).cross(mesh.positions[ids[2]] - mesh.positions[ids[0]]).length() / area.abs()).sqrt();
                let (lo, hi) = (px[0].min(px[1]).min(px[2]) - 1.0, px[0].max(px[1]).max(px[2]) + 1.0);
                // A little past the edges, so that no gap shows between patches.
                let edge: [f32; 3] = std::array::from_fn(|k| px[(k + 1) % 3].distance(px[(k + 2) % 3]) / area.abs());
                let mut out = Vec::new();
                for y in lo.y.max(0.0) as usize..=(hi.y as usize).min(n - 1) {
                    for x in lo.x.max(0.0) as usize..=(hi.x as usize).min(n - 1) {
                        let q = Vec2::new(x as f32, y as f32);
                        let w: [f32; 3] = std::array::from_fn(|k| (px[(k + 1) % 3] - q).perp_dot(px[(k + 2) % 3] - q) / area);
                        let within = w.iter().all(|w| *w >= 0.0);
                        if within || (*border && w.iter().zip(edge).all(|(w, e)| *w > -1.5 * e)) {
                            let mix = |v: &[Vec3]| (0..3).map(|k| v[ids[k]] * w[k]).sum::<Vec3>();
                            let p = Place { cell, ..Default::default() }.at(mix(&mesh.positions)).facing(mix(&mesh.normals).normalize_or(Vec3::Y));
                            out.push((y * n + x, within, paint(&p, (0..3).map(|k| there[ids[k]] * w[k]).sum())));
                        }
                    }
                }
                out
            })
            .collect();
        let mut spots = vec![Spot::default(); n * n];
        found.iter().flatten().filter(|s| !s.1).for_each(|s| spots[s.0] = s.2);
        found.iter().flatten().filter(|s| s.1).for_each(|s| spots[s.0] = s.2);
        *m = mesh;
        spots
    };
    Ok(Some(develop(&spots, n, tile > 0.0)))
}

fn mean_edge(m: &MeshData) -> f32 {
    let sum: f32 = m.indices.as_chunks::<3>().0.iter().map(|t| m.positions[t[0] as usize].distance(m.positions[t[1] as usize])).sum();
    sum * 3.0 / m.indices.len().max(1) as f32
}
