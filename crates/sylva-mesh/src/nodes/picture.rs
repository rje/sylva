//! Pictures painted from formulas: a tile that repeats, or one of its own for a surface.

use super::*;
use rayon::prelude::*;
use sylva_core::ImageBuf;
use sylva_core::formula::{ROW, U, V};

/// What is painted at one spot: colour, roughness, how far the relief stands out, and how wide the spot is.
#[derive(Clone, Copy, Default)]
struct Spot {
    colour: Vec3,
    rough: f32,
    relief: f32,
    cell: f32,
    /// How much light passes.
    through: f32,
    /// Which way it faces, if not as its relief says.
    slope: Vec3,
    /// How much of the sky it sees. Below 0: as its relief suggests.
    open: f32,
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
        let way = if s.slope == Vec3::ZERO { Vec3::new(-slope(beside(1, 0), beside(-1, 0)), -slope(beside(0, -1), beside(0, 1)), 1.0) } else { s.slope };
        let way = way.normalize() * 0.5 + 0.5;
        let c = s.colour.clamp(Vec3::ZERO, Vec3::ONE).to_array().map(crate::raster::linear_to_srgb_u8);
        // Hollows see less of the sky.
        let open = if s.open < 0.0 { 1.0 - 0.6 * sylva_core::formula::smooth(-s.relief / deep) } else { s.open };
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

/// What a picture is for. Engines get one of each.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Sort {
    Wood,
    Leaf,
    /// Petals, fruit, spines and flesh.
    Flesh,
}

/// The block that paints a picture of this sort, and the groups it is in.
fn painter<'a>(group: &'a NodeGraph, sort: Sort, path: &mut Vec<&'a str>) -> Option<&'a NodeGraph> {
    for (name, node) in group {
        path.push(name);
        match op_of(node) {
            Some(("paint", t)) if (t.contains_key("picture") || t.contains_key("tile")) && sort == match t.get("to") { Some(NodeInput::Text(to)) if to == "leaf" => Sort::Leaf, Some(NodeInput::Text(to)) if to == "flesh" => Sort::Flesh, _ => Sort::Wood } => return Some(t),
            None if let NodeInput::Table(t) = node && let Some(hit) = painter(t, sort, path) => return Some(hit),
            _ => {}
        }
        path.pop();
    }
    None
}

/// The wood's picture of its own, laid out over the mesh.
pub(super) fn bake(recipe: &SpeciesRecipe, group: &NodeGraph, seed: u64, season: Season, res: u32, set: &mut TextureSet, m: &mut MeshData, made: Made) -> Res<()> {
    if let Some([albedo, normal, orm, height, _]) = picture(recipe, group, Sort::Wood, seed, season, res, Some(m), made)? {
        (set.bark_albedo, set.bark_normal, set.bark_orm, set.bark_height) = (albedo, normal, orm, height);
    }
    Ok(())
}

/// Colour, slopes, occlusion with roughness, height, and how much light passes. With a mesh only a picture of its own, without one only a tile.
pub(super) fn picture(recipe: &SpeciesRecipe, group: &NodeGraph, sort: Sort, seed: u64, season: Season, res: u32, m: Option<&mut MeshData>, made: Made) -> Res<Option<[ImageBuf; 5]>> {
    let mut path = Vec::new();
    let Some(inputs) = painter(group, sort, &mut path) else { return Ok(None) };
    let world = World { recipe, draft: false, needs: Mutex::default(), users: Mutex::default() };
    let mut given = root(recipe, recipe.age, season);
    // Inside a group, values that callers hand in do not exist here; the picture is the same for all of them.
    let scope = Scope { world: &world, group, given: std::mem::take(&mut given), outline: None, seed: splitmix64(seed), deep: 0, stand: Stand::HOME, above: None, made: Mutex::new(made.0), pieces: Mutex::default(), known: Mutex::default() };
    let name = path.pop().unwrap_or("paint");
    let own = path.iter().try_fold(group, |g, n| match g.get(*n) { Some(NodeInput::Table(t)) => Ok(t), _ => Err("lost") })?;
    let inner = Scope { world: &world, group: own, given: HashMap::new(), outline: None, seed: scope.seed, deep: 0, stand: Stand::HOME, above: Some(&scope), made: Mutex::default(), pieces: Mutex::default(), known: Mutex::default() };
    let b = Block { scope: if path.is_empty() { &scope } else { &inner }, inputs, seed: splitmix64(scope.seed ^ hash_str(name)), once: false };
    let rough = match sort { Sort::Wood => recipe.bark.roughness, Sort::Leaf => recipe.foliage.roughness, Sort::Flesh => recipe.accent_roughness };
    let n = res as usize;
    let tile = b.number("tile", 0.0)?;
    if (tile > 0.0) == m.is_some() {
        return if sort != Sort::Wood && tile <= 0.0 { Err("a picture for leaves or flesh is a tile, which all of them share: give `tile`".into()) } else { Ok(None) };
    }
    let place = |i: usize| {
        let (cell, x, y) = (tile / n as f32, (i % n) as f32 + 0.5, (n - 1 - i / n) as f32 + 0.5);
        Place { cell, chart: [tile, tile], wrap: tile, ..Default::default() }.with(U, x * cell).with(V, y * cell)
    };
    let all = b.several(&[("colour", 0.5), ("rough", rough), ("through", 0.75), ("open", -1.0), ("relief", 0.0), ("slope", 0.0)])?;
    let spot = |[colour, rough, through, open, relief, slope]: [Vec3; 6], cell: f32, less: f32| Spot { colour, rough: rough.x.clamp(0.05, 1.0), relief: relief.x - less, cell, through: through.x, open: open.x, slope };
    let mut spots: Vec<Spot> = if tile > 0.0 {
        let row = |k: usize| {
            let places: Vec<Place> = (k * ROW..((k + 1) * ROW).min(n * n)).map(place).collect();
            all.row::<6>(&places).into_iter().map(|v| spot(v, tile / n as f32, 0.0)).collect::<Vec<_>>()
        };
        (0..(n * n).div_ceil(ROW)).into_par_iter().flat_map_iter(row).collect()
    } else if let Some(m) = m {
        // In a small picture the gaps between patches may not fit; closer ones are better than none.
        let Some((mesh, tris)) = (0..4).find_map(|k| crate::skin::lay_out(m, n << k)) else { return Err("this surface is in too many pieces for a picture of its own".into()) };
        // The mesh has the coarse part of the relief already: what its corners would show of it.
        let (coarse, relief) = (mean_edge(&mesh), b.formula("relief", 0.0)?);
        let there: Vec<f32> = (0..mesh.positions.len()).into_par_iter().map(|i| relief.num(&Place { cell: coarse, ..Default::default() }.at(mesh.positions[i]).facing(mesh.normals[i]))).collect();
        // Many spots at a time, which takes a fraction of the time of one after the other. Most faces have only a few.
        let some = |tris: &[([u32; 3], bool)]| {
            let (mut out, mut wait, mut places) = (Vec::new(), Vec::with_capacity(ROW), Vec::with_capacity(ROW));
            let mut work = |wait: &mut Vec<(usize, bool, f32, f32)>, places: &mut Vec<Place>| {
                out.extend(wait.drain(..).zip(all.row::<6>(places)).map(|((i, within, cell, less), v)| (i, within, spot(v, cell, less))));
                places.clear();
            };
            for (t, border) in tris {
                let ids = t.map(|i| i as usize);
                let px = ids.map(|i| Vec2::new(mesh.uvs[i].x, 1.0 - mesh.uvs[i].y) * n as f32 - 0.5);
                let area = (px[1] - px[0]).perp_dot(px[2] - px[0]);
                if area.abs() < 1e-9 {
                    continue;
                }
                let cell = ((mesh.positions[ids[1]] - mesh.positions[ids[0]]).cross(mesh.positions[ids[2]] - mesh.positions[ids[0]]).length() / area.abs()).sqrt();
                let (lo, hi) = (px[0].min(px[1]).min(px[2]) - 1.0, px[0].max(px[1]).max(px[2]) + 1.0);
                // A little past the edges, so that no gap shows between patches.
                let edge: [f32; 3] = std::array::from_fn(|k| px[(k + 1) % 3].distance(px[(k + 2) % 3]) / area.abs());
                for y in lo.y.max(0.0) as usize..=(hi.y as usize).min(n - 1) {
                    for x in lo.x.max(0.0) as usize..=(hi.x as usize).min(n - 1) {
                        let q = Vec2::new(x as f32, y as f32);
                        let w: [f32; 3] = std::array::from_fn(|k| (px[(k + 1) % 3] - q).perp_dot(px[(k + 2) % 3] - q) / area);
                        let within = w.iter().all(|w| *w >= 0.0);
                        if within || (*border && w.iter().zip(edge).all(|(w, e)| *w > -1.5 * e)) {
                            let mix = |v: &[Vec3]| (0..3).map(|k| v[ids[k]] * w[k]).sum::<Vec3>();
                            places.push(Place { cell, ..Default::default() }.at(mix(&mesh.positions)).facing(mix(&mesh.normals).normalize_or(Vec3::Y)));
                            wait.push((y * n + x, within, cell, (0..3).map(|k| there[ids[k]] * w[k]).sum()));
                            if places.len() == ROW {
                                work(&mut wait, &mut places);
                            }
                        }
                    }
                }
            }
            work(&mut wait, &mut places);
            out
        };
        let found: Vec<Vec<(usize, bool, Spot)>> = tris.par_chunks(256).map(some).collect();
        let mut spots = vec![Spot::default(); n * n];
        found.iter().flatten().filter(|s| !s.1).for_each(|s| spots[s.0] = s.2);
        found.iter().flatten().filter(|s| s.1).for_each(|s| spots[s.0] = s.2);
        *m = mesh;
        spots
    } else {
        Vec::new()
    };
    // A picture that brings its own slopes was laid out by hand, and its places matter.
    let from = if tile > 0.0 && sort == Sort::Wood && !b.has("slope") { usual_strip(&spots, n) } else { 0 };
    spots.chunks_mut(n).for_each(|row| row.rotate_left(from));
    Ok(Some(develop(&spots, n, tile > 0.0)))
}

/// Twigs wear only a strip at the left edge of the bark, a fiftieth of its width and the lowest quarter of its height. Where in a row the
/// picture should start, so that this strip is about as bright as the rest and not all furrow. It repeats, so nothing else changes.
fn usual_strip(spots: &[Spot], n: usize) -> usize {
    let light = |rows: std::ops::Range<usize>, x: usize| rows.clone().map(|y| spots[y * n + x % n].colour.element_sum()).sum::<f32>() / rows.len() as f32;
    let whole = (0..n).map(|x| light(0..n, x)).sum::<f32>() / n as f32;
    let low: Vec<f32> = (0..n).map(|x| light(n - n / 4..n, x)).collect();
    let wide = (n / 50).max(1);
    let off = |from: usize| ((0..wide).map(|k| low[(from + k) % n]).sum::<f32>() / wide as f32 - whole).abs();
    (0..32).map(|k| k * n / 32).min_by(|a, b| off(*a).total_cmp(&off(*b))).unwrap_or(0)
}

fn mean_edge(m: &MeshData) -> f32 {
    let sum: f32 = m.indices.as_chunks::<3>().0.iter().map(|t| m.positions[t[0] as usize].distance(m.positions[t[1] as usize])).sum();
    sum * 3.0 / m.indices.len().max(1) as f32
}
