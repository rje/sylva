//! Applies a look (`sylva_core::looks`) to a plant: first its shapes, while the wind is still to be worked out, then its colours.

use crate::cards::{cluster, eigen_sym, leaf_components, outer};
use glam::{Mat3, Quat, Vec2, Vec3};
use rayon::prelude::*;
use sylva_core::looks::{ACCENT, BARK, LEAF, Painter, Sizes, Spot};
use sylva_core::quick::HashMap;
use sylva_core::{GeneratedAsset, Hold, ImageBuf, LineageId, LookFile, MeshData, PlantGraph, ProtoId, PrototypeMesh, PrototypeSpec, SpeciesRecipe, srgb_eotf, srgb_oetf};

/// Where a colour counts that belongs to no place on the plant.
const MIDDLE: (f32, f32) = (0.5, 0.7);

const LUMP: &str = "Lump_";

/// Whether a part is a gathering of leaves that a look made. It has few triangles and is simplified as it is, without cards.
pub(crate) fn is_lump(p: &PrototypeMesh) -> bool {
    p.name.starts_with(LUMP)
}

fn chance(of: u64, salt: u64) -> f32 {
    (sylva_core::splitmix64(of ^ salt) >> 40) as f32 / (1u64 << 24) as f32
}

/// One leaf, petal or fruit of a placed part.
struct Piece {
    corners: Vec<u32>,
    tris: Vec<u32>,
    mid: Vec3,
    area: f32,
    long: f32,
}

fn pieces(m: &MeshData) -> Vec<Piece> {
    leaf_components(m)
        .into_iter()
        .map(|(tris, mid, area)| {
            let mut corners: Vec<u32> = tris.iter().flat_map(|t| m.indices[*t as usize * 3..][..3].iter().copied()).collect();
            corners.sort_unstable();
            corners.dedup();
            let long = 2.0 * corners.iter().map(|i| m.positions[*i as usize].distance(mid)).fold(0.0, f32::max);
            Piece { corners, tris, mid, area, long }
        })
        .collect()
}

/// The length of the usual leaf: half the leaf area is in longer ones. `each`: how often and how large a part is placed.
fn usual_leaf(all: &[Vec<Piece>], graph: &PlantGraph) -> f32 {
    let org = &graph.organs;
    let mut lengths: Vec<(f32, f32)> = (0..org.len())
        .flat_map(|i| {
            let size = org.scale[i].element_product().abs().cbrt();
            all.get(org.proto_id[i].0 as usize).into_iter().flatten().map(move |p| (p.long * size, p.area * size * size))
        })
        .collect();
    lengths.sort_by(|a, b| a.0.total_cmp(&b.0));
    let half = lengths.iter().map(|l| l.1).sum::<f32>() * 0.5;
    let mut sum = 0.0;
    lengths.iter().find(|l| { sum += l.1; sum >= half }).map_or(0.0, |l| l.0)
}

/// How tall the usual leafy part is, as a share of the plant. The fronds of a fern are the plant.
fn usual_part(prototypes: &[PrototypeMesh], graph: &PlantGraph) -> f32 {
    let parts: Vec<(f32, f32)> = prototypes.iter().map(|p| if p.foliage.is_empty() { (0.0, 0.0) } else { let (lo, hi) = p.foliage.bounds(); ((hi - lo).length(), p.foliage.triangle_count() as f32) }).collect();
    let org = &graph.organs;
    let (sum, weight) = org.proto_id.iter().zip(&org.scale).fold((0.0, 0.0), |(s, w), (k, size)| {
        let (long, n) = parts[k.0 as usize];
        (s + long * size.element_product().abs().cbrt() * n, w + n)
    });
    sum / weight.max(1.0) / graph.height().max(0.01)
}

/// Makes leaves larger and fewer, gathers them into lumps, gives everything flat faces.
pub(crate) fn shape(graph: &mut PlantGraph, prototypes: &mut Vec<PrototypeMesh>, recipe: &SpeciesRecipe) {
    let Some(look) = recipe.look() else { return };
    if prototypes.is_empty() || graph.organs.is_empty() {
        return;
    }
    let leaves: Vec<Vec<Piece>> = prototypes.par_iter().map(|p| pieces(&p.foliage)).collect();
    let long = usual_leaf(&leaves, graph);
    let mut sizes = look.sizes(graph.height().max(0.01), long.max(1e-4));
    // A slim crown stays slim: no leaf grows beyond a third of its half width.
    let half = (graph.bounds_max - graph.bounds_min) * 0.5;
    let most = (half.x.min(half.z) / 3.0 / long.max(1e-4)).max(1.0);
    if sizes.leaf_size > most {
        sizes.leaf_share = (sizes.leaf_share * (sizes.leaf_size / most).powi(2)).min(1.0);
        sizes.leaf_size = most;
    }
    if sizes.lump > 0.0 && usual_part(prototypes, graph) > 0.5 {
        sizes.lump = 0.0;
    }
    if long > 0.0 && sizes.lump > 0.0 {
        lumps(graph, prototypes, &leaves, look, sizes, long);
    } else if long > 0.0 {
        fewer(graph, prototypes, &leaves, sizes, long);
        fruit(graph, prototypes, look, &[]);
        if look.shape.soft > 0.0 {
            prototypes.par_iter_mut().for_each(|p| soften(p, look.shape.soft));
        }
    }
    if sizes.facet > 0.0 {
        prototypes.par_iter_mut().for_each(|p| {
            // A lump has a radius of 1 and few enough faces.
            let size = if is_lump(p) { 0.0 } else { sizes.facet };
            for m in [&mut p.wood, &mut p.foliage, &mut p.accent] {
                *m = faceted(m, size);
            }
        });
    }
}

/// Every leaf grows from where it is attached, and some go.
fn fewer(graph: &mut PlantGraph, prototypes: &mut [PrototypeMesh], leaves: &[Vec<Piece>], sizes: Sizes, long: f32) {
    if sizes.leaf_size == 1.0 && sizes.leaf_share >= 1.0 {
        return;
    }
    // Of a part with few leaves some parts go as a whole, so that the share comes out right.
    let mut parts = vec![1.0f32; prototypes.len()];
    let mut placed = vec![(0.0f32, 0.0f32); prototypes.len()];
    for (k, s) in graph.organs.proto_id.iter().zip(&graph.organs.scale) {
        let to = &mut placed[k.0 as usize];
        *to = (to.0 + s.element_product().abs().cbrt(), to.1 + 1.0);
    }
    for (((p, own), parts), placed) in prototypes.iter_mut().zip(leaves).zip(&mut parts).zip(placed) {
        let scale = placed.0 / placed.1.max(1.0);
        if own.is_empty() {
            continue;
        }
        let want = own.len() as f32 * sizes.leaf_share;
        let keep = (want.round() as usize).max(1);
        if p.accent.is_empty() {
            *parts = (want / keep as f32).min(1.0);
        }
        let mut order: Vec<usize> = (0..own.len()).collect();
        // Large leaves stay before small ones, which are often only scales and stubs.
        order.sort_by(|a, b| (own[*b].area * (0.6 + 0.8 * chance(*b as u64, 7))).total_cmp(&(own[*a].area * (0.6 + 0.8 * chance(*a as u64, 7)))));
        order.truncate(keep);
        order.sort_unstable();
        let foot = feet(&p.foliage, &p.wood, own);
        for &k in &order {
            // Longer pieces than the usual leaf grow less, up to the same length.
            let size = if sizes.leaf_size > 1.0 { (sizes.leaf_size * long / (own[k].long * scale).max(1e-6)).clamp(1.0, sizes.leaf_size) } else { sizes.leaf_size };
            for &i in &own[k].corners {
                let at = &mut p.foliage.positions[i as usize];
                *at = foot[k] + (*at - foot[k]) * size;
            }
        }
        p.foliage = only(&p.foliage, order.iter().map(|k| &own[*k]));
    }
    let organs = &graph.organs;
    let held = |i: usize| graph.limbs.as_ref().is_some_and(|l| l.organs[i].2 != Hold::Twig);
    let keep: Vec<usize> = (0..organs.len()).filter(|&i| held(i) || chance(organs.lineage[i].0, 0x5AE) < parts.get(organs.proto_id[i].0 as usize).copied().unwrap_or(1.0)).collect();
    keep_organs(graph, &keep);
}

/// Pieces that touch or nearly do, such as the petals of a flower, as one.
fn bunches(m: &MeshData) -> Vec<Piece> {
    let mut out: Vec<Piece> = Vec::new();
    let mut all = pieces(m);
    all.sort_by(|a, b| b.long.total_cmp(&a.long));
    for p in all {
        match out.iter_mut().find(|o| o.mid.distance(p.mid) < 0.45 * (o.long + p.long)) {
            Some(o) => {
                o.mid = (o.mid * o.area + p.mid * p.area) / (o.area + p.area).max(1e-12);
                o.area += p.area;
                o.long = o.long.max(2.0 * o.mid.distance(p.mid) + p.long);
                o.corners.extend(p.corners);
                o.tris.extend(p.tris);
            }
            None => out.push(p),
        }
    }
    out
}

/// Flowers and fruit of the look's size and number. Those in a crown of `lumps` (middle and size) come out to where they can be seen.
fn fruit(graph: &mut PlantGraph, prototypes: &mut [PrototypeMesh], look: &LookFile, lumps: &[(Vec3, Vec3)]) {
    if look.shape.fruit_size.is_none() && look.shape.fruit_share.is_none() {
        return;
    }
    let all: Vec<Vec<Piece>> = prototypes.par_iter().map(|p| bunches(&p.accent)).collect();
    let long = usual_leaf(&all, graph);
    if long <= 0.0 {
        return;
    }
    let (size, share) = look.fruit(graph.height().max(0.01), long);
    if size == 1.0 && share >= 1.0 {
        return;
    }
    let mut parts = vec![1.0f32; prototypes.len()];
    for ((p, own), parts) in prototypes.iter_mut().zip(&all).zip(&mut parts).filter(|p| !p.0.1.is_empty()) {
        let want = own.len() as f32 * share;
        let keep = (want.round() as usize).max(1);
        *parts = (want / keep as f32).min(1.0);
        let foot = feet(&p.accent, &p.wood, own);
        for k in 0..keep {
            for &i in &own[k].corners {
                let at = &mut p.accent.positions[i as usize];
                *at = foot[k] + (*at - foot[k]) * size;
            }
        }
        p.accent = only(&p.accent, own[..keep].iter());
        // Large and few, they need no more than their outline.
        const EACH: usize = 90;
        if size > 1.0 && p.accent.triangle_count() > EACH * keep {
            p.accent = crate::simplify::simplify_chain(&p.accent, &[EACH * keep]).remove(0);
        }
    }
    let organs = &mut graph.organs;
    // Only a part that holds nothing else can go for its fruit.
    let bare: Vec<bool> = prototypes.iter().map(|p| !p.accent.is_empty() && p.foliage.is_empty() && (p.wood.is_empty() || !lumps.is_empty())).collect();
    let keep: Vec<usize> = (0..organs.len())
        .filter(|&i| {
            let k = organs.proto_id[i].0 as usize;
            let held = graph.limbs.as_ref().is_some_and(|l| l.organs[i].2 != Hold::Twig);
            held || !bare[k] || chance(organs.lineage[i].0, 0xF1) < parts[k]
        })
        .collect();
    for &i in &keep {
        let at = organs.position[i];
        let near = lumps.iter().filter(|_| bare[organs.proto_id[i].0 as usize]).min_by(|a, b| at.distance_squared(a.0).total_cmp(&at.distance_squared(b.0)));
        if let Some((mid, wide)) = near {
            let way = ((at - *mid) / *wide).normalize_or(Vec3::Y);
            organs.position[i] = *mid + way * *wide * 0.95;
        }
    }
    keep_organs(graph, &keep);
}

/// Where each leaf is attached: its corner nearest to the wood, or without wood to the foot of the part.
fn feet(m: &MeshData, wood: &MeshData, own: &[Piece]) -> Vec<Vec3> {
    let step = wood.positions.len() / 400 + 1;
    let wood: Vec<Vec3> = wood.positions.iter().step_by(step).copied().collect();
    let near = |p: Vec3| if wood.is_empty() { p.length_squared() } else { wood.iter().map(|w| w.distance_squared(p)).fold(f32::INFINITY, f32::min) };
    own.par_iter()
        .map(|leaf| {
            let some = leaf.corners.iter().step_by(leaf.corners.len() / 24 + 1).map(|i| m.positions[*i as usize]);
            some.map(|p| (near(p), p)).min_by(|a, b| a.0.total_cmp(&b.0)).map_or(leaf.mid, |b| b.1)
        })
        .collect()
}

fn only<'a>(m: &MeshData, leaves: impl Iterator<Item = &'a Piece>) -> MeshData {
    let mut out = MeshData::default();
    for leaf in leaves {
        let first = out.positions.len() as u32;
        let to: HashMap<u32, u32> = leaf.corners.iter().zip(first..).map(|(a, b)| (*a, b)).collect();
        for i in leaf.corners.iter().map(|i| *i as usize) {
            copy_corner(&mut out, m, i);
        }
        out.indices.extend(leaf.tris.iter().flat_map(|t| m.indices[*t as usize * 3..][..3].iter().map(|i| to[i])));
    }
    out
}

/// A corner of `m`, with its place in the wind and its light if those are known by now.
fn copy_corner(out: &mut MeshData, m: &MeshData, i: usize) {
    out.positions.push(m.positions[i]);
    out.normals.push(m.normals[i]);
    out.uvs.push(m.uvs.get(i).copied().unwrap_or_default());
    out.colors.push(m.colors.get(i).copied().unwrap_or(Vec3::ONE));
    out.wind_weights.push(m.wind_weights.get(i).copied().unwrap_or(1.0));
    out.mat_ids.push(m.mat_ids.get(i).copied().unwrap_or(LEAF));
    out.wind.extend(m.wind.get(i));
    out.sky.extend(m.sky.get(i));
}

fn keep_organs(graph: &mut PlantGraph, keep: &[usize]) {
    if keep.len() == graph.organs.len() {
        return;
    }
    graph.organs.keep(keep);
    if let Some(l) = &mut graph.limbs {
        l.organs = keep.iter().map(|&i| l.organs[i]).collect();
    }
}

/// Leaves of a part are lit as the ball that they fill.
fn soften(p: &mut PrototypeMesh, soft: f32) {
    let n = p.foliage.positions.len();
    if n == 0 {
        return;
    }
    let mid = p.foliage.positions.iter().sum::<Vec3>() / n as f32;
    // From a little behind the middle, so that the part as a whole faces the way it grows.
    let from = mid * 0.6;
    for (at, nrm) in p.foliage.positions.iter().zip(&mut p.foliage.normals) {
        let round = (*at - from).normalize_or(*nrm);
        // A leaf has two sides; the one that looks outward counts.
        let own = if nrm.dot(round) < 0.0 { -*nrm } else { *nrm };
        *nrm = own.lerp(round, soft).normalize_or(round);
    }
}

/// The leaves of the whole plant, gathered into balls.
fn lumps(graph: &mut PlantGraph, prototypes: &mut Vec<PrototypeMesh>, leaves: &[Vec<Piece>], look: &LookFile, sizes: Sizes, long: f32) {
    let flowers: Vec<Vec<Piece>> = prototypes.par_iter().map(|p| pieces(&p.accent)).collect();
    let mean = |m: &MeshData, all: &[Piece]| {
        let (sum, area) = all.iter().fold((Vec3::ZERO, 0.0), |(s, a), p| (s + p.corners.iter().map(|i| m.colors[*i as usize]).sum::<Vec3>() * (p.area / p.corners.len() as f32), a + p.area));
        (sum / area.max(1e-12), area)
    };
    let org = &graph.organs;
    // A few points of every part stand for its leaves: where, how much, of which material, which colour.
    struct Mark { at: Vec3, area: f32, mat: u8, colour: Vec3, organ: usize }
    let stand: Vec<Vec<(Vec3, f32, u8, Vec3)>> = prototypes
        .iter()
        .enumerate()
        .map(|(k, p)| {
            let mut out = Vec::new();
            for (m, all, mat) in [(&p.foliage, &leaves[k], LEAF), (&p.accent, &flowers[k], ACCENT)] {
                let (colour, area) = mean(m, all);
                let step = all.len() / 6 + 1;
                let some: Vec<&Piece> = all.iter().step_by(step).collect();
                out.extend(some.iter().map(|s| (s.mid, area / some.len() as f32, mat, colour)));
            }
            out
        })
        .collect();
    let mut marks: Vec<Mark> = Vec::new();
    for i in 0..org.len() {
        let (at, size, tint) = (org.matrix(i), org.scale[i].element_product().abs().cbrt(), org.colour(i));
        marks.extend(stand[org.proto_id[i].0 as usize].iter().map(|(p, area, mat, colour)| Mark { at: at.transform_point3(*p), area: area * size * size, mat: *mat, colour: *colour * tint, organ: i }));
    }
    if marks.is_empty() {
        return;
    }
    let total = |mat: u8| marks.iter().filter(|m| m.mat == mat).map(|m| m.area).sum::<f32>();
    // Fruit among the leaves stays fruit; a crown in flower becomes lumps of flowers.
    let bloom = total(ACCENT) > 0.35 * (total(LEAF) + total(ACCENT));
    if !bloom {
        marks.retain(|m| m.mat == LEAF);
    }
    // How the crown narrows from its lower third to its upper one. Its lumps do the same, so that a spruce stays a spruce.
    let (low, high) = marks.iter().fold((f32::MAX, f32::MIN), |(l, h), m| (l.min(m.at.y), h.max(m.at.y)));
    let spread = |from: f32, to: f32| {
        let of: Vec<&Mark> = marks.iter().filter(|m| (from..=to).contains(&((m.at.y - low) / (high - low).max(1e-6)))).collect();
        let area = of.iter().map(|m| m.area).sum::<f32>().max(1e-12);
        let mid = of.iter().map(|m| m.at * m.area).sum::<Vec3>() / area;
        (of.iter().map(|m| (m.at - mid).with_y(0.0).length_squared() * m.area).sum::<f32>() / area).sqrt()
    };
    let taper = ((0.8 - spread(0.67, 1.0) / spread(0.0, 0.33).max(1e-6)) / 0.4).clamp(0.0, 1.0) * f32::from(high - low > 1.5 * spread(0.0, 1.0));
    // Half the width of a slim crown: no lump is thicker.
    let slim = 1.4 * spread(0.0, 1.0);

    // A crown that narrows is made of tiers: flatter and smaller lumps, a few round the stem at each height.
    let r = sizes.lump.min(sizes.lump + (0.45 * slim - sizes.lump) * taper);
    let flat = Vec3::new(1.0, 1.0 + 1.2 * taper, 1.0);
    let few: Vec<(Vec3, f32)> = marks.iter().step_by(marks.len() / 5000 + 1).map(|m| (m.at * flat, m.area)).collect();
    let mut cells: Vec<[i32; 3]> = few.iter().map(|m| (m.0 / (1.5 * r)).floor().as_ivec3().to_array()).collect();
    cells.sort_unstable();
    cells.dedup();
    let (mids, _) = cluster(&few, cells.len().clamp(1, 500));
    let nearest: Vec<usize> = marks.par_iter().map(|m| (0..mids.len()).min_by(|a, b| mids[*a].distance_squared(m.at * flat).total_cmp(&mids[*b].distance_squared(m.at * flat))).unwrap_or(0)).collect();
    let mut groups: Vec<Vec<usize>> = vec![Vec::new(); mids.len()];
    nearest.iter().enumerate().for_each(|(i, g)| groups[*g].push(i));

    const KINDS: usize = 3;
    let mats: &[u8] = if bloom { &[LEAF, ACCENT] } else { &[LEAF] };
    let leaf = sizes.leaf_size * long / r;
    let whole = |mat: u8| {
        let of: Vec<&Mark> = marks.iter().filter(|m| m.mat == mat).collect();
        of.iter().map(|m| m.colour * m.area).sum::<Vec3>() / of.iter().map(|m| m.area).sum::<f32>().max(1e-12)
    };
    let colours = [LEAF, ACCENT].map(whole);
    let first = prototypes.len();
    let made: Vec<MeshData> = mats
        .iter()
        .flat_map(|&mat| {
            let from = prototypes.iter().zip(if mat == LEAF { leaves } else { &flowers }).max_by(|a, b| a.1.iter().map(|p| p.area).fold(0.0, f32::max).total_cmp(&b.1.iter().map(|p| p.area).fold(0.0, f32::max)));
            let kinds = from.map_or(Vec::new(), |(p, all)| patterns(if mat == LEAF { &p.foliage } else { &p.accent }, &p.wood, all, look.shape.leaf_wide));
            (0..KINDS).map(move |k| (mat, k, kinds.clone())).collect::<Vec<_>>()
        })
        .map(|(mat, k, kinds)| lump(k as u64, mat, colours[usize::from(mat == ACCENT)], look, &kinds, leaf))
        .map(|m| narrowed(m, 0.7 * taper))
        .collect();

    // Twigs inside a lump would only poke out of it. Limbs with leaves of their own keep their wood.
    let limb = |i: usize| graph.limbs.as_ref().is_some_and(|l| l.organs[i].2 != Hold::Twig);
    let mut bears = vec![false; prototypes.len()];
    (0..org.len()).filter(|i| limb(*i)).for_each(|i| bears[org.proto_id[i].0 as usize] = true);
    for (k, p) in prototypes.iter_mut().enumerate() {
        if !p.foliage.is_empty() && !bears[k] {
            p.wood = MeshData::default();
        }
        p.foliage = MeshData::default();
        if bloom {
            p.accent = MeshData::default();
        }
    }
    // What is left on the twigs is fruit.
    let mut balls: Vec<(Vec3, Vec3)> = Vec::new();
    let mut rows: Vec<(usize, usize, Vec3, Vec3, Quat, Vec3)> = Vec::new();
    for (g, own) in groups.iter().enumerate().filter(|g| !g.1.is_empty()) {
        let area: f32 = own.iter().map(|i| marks[*i].area).sum();
        let mid = own.iter().map(|i| marks[*i].at * marks[*i].area).sum::<Vec3>() / area.max(1e-12);
        let wide = (own.iter().map(|i| (marks[*i].at - mid).powf(2.0) * marks[*i].area).sum::<Vec3>() / area.max(1e-12)).powf(0.5);
        let size = (wide * 1.9 + long * 0.5).clamp(Vec3::new((0.6 * r).min(1.4 * slim), (0.75 - 0.35 * taper) * r, (0.6 * r).min(1.4 * slim)), Vec3::splat(1.35 * r)) * (0.85 + 0.35 * chance(g as u64, 5));
        let shows = |mat: u8| own.iter().filter(|i| marks[**i].mat == mat).map(|i| marks[*i].area).sum::<f32>();
        let mat = if shows(ACCENT) > shows(LEAF) { ACCENT } else { LEAF };
        let of = own.iter().map(|i| &marks[*i]).filter(|m| m.mat == mat);
        let (sum, weight) = of.fold((Vec3::ZERO, 0.0), |(s, w), m| (s + m.colour * m.area, w + m.area));
        let tint = (sum / weight.max(1e-12)) / colours[usize::from(mat == ACCENT)].max(Vec3::splat(1e-4));
        let host = own.iter().map(|i| &marks[*i]).min_by(|a, b| a.at.distance_squared(mid).total_cmp(&b.at.distance_squared(mid))).map_or(0, |m| m.organ);
        let kind = first + if mat == ACCENT { KINDS } else { 0 } + g % KINDS;
        // Turned by quarters only: its three sizes belong to the plant's axes, and a quarter turn swaps two of them.
        let quarter = (chance(g as u64, 3) * 4.0) as u32;
        let size = if quarter % 2 == 1 { Vec3::new(size.z, size.y, size.x) } else { size };
        balls.push((mid, size));
        rows.push((kind, host, mid, size, Quat::from_rotation_y(quarter as f32 * std::f32::consts::FRAC_PI_2), tint));
    }
    if graph.prototypes.len() == first {
        graph.prototypes.extend((0..made.len()).map(|k| PrototypeSpec { id: ProtoId((first + k) as u16), name: format!("{LUMP}{k}"), light_exposure: 1.0, vigor: 1.0, droop: 0.0, seed: k as u64 }));
    }
    prototypes.extend(made.into_iter().enumerate().map(|(k, m)| {
        let (foliage, accent) = if k < KINDS { (m, MeshData::default()) } else { (MeshData::default(), m) };
        PrototypeMesh { name: format!("{LUMP}{k}"), wood: MeshData::default(), foliage, accent, stem: None }
    }));
    let organs = &mut graph.organs;
    let old = organs.len();
    organs.tint = vec![Vec3::ONE; old];
    for (g, (kind, host, mid, size, turn, tint)) in rows.into_iter().enumerate() {
        let (branch, t, phase, bone) = (organs.host_branch[host], organs.host_t[host], organs.wind_phase[host], organs.bone_id[host]);
        organs.push(LineageId::root(graph.species_seed).child(g as u32, 0x10), ProtoId(kind as u16), branch, t, mid, turn, size, 1.0, 0.5, phase, 1.0, bone);
        organs.tint.push(tint);
        if let Some(l) = &mut graph.limbs {
            let on = l.organs[host];
            l.organs.push((on.0, on.1, Hold::Twig));
        }
        graph.bounds_min = graph.bounds_min.min(mid - size);
        graph.bounds_max = graph.bounds_max.max(mid + size);
    }
    if !bloom {
        fruit(graph, prototypes, look, &balls);
    }
    let full: Vec<bool> = prototypes.iter().map(|p| p.triangle_count() > 0).collect();
    let keep: Vec<usize> = (0..graph.organs.len()).filter(|&i| full[graph.organs.proto_id[i].0 as usize]).collect();
    keep_organs(graph, &keep);
    drop_empty(graph, prototypes);
}

fn drop_empty(graph: &mut PlantGraph, prototypes: &mut Vec<PrototypeMesh>) {
    let mut used = vec![false; prototypes.len()];
    graph.organs.proto_id.iter().for_each(|k| used[k.0 as usize] = true);
    let mut next = 0u16;
    let new: Vec<u16> = used.iter().map(|u| (next, next += u16::from(*u)).0).collect();
    graph.organs.proto_id.iter_mut().for_each(|k| k.0 = new[k.0 as usize]);
    if graph.prototypes.len() == prototypes.len() {
        let mut i = 0;
        graph.prototypes.retain(|_| (used[i], i += 1).0);
        graph.prototypes.iter_mut().zip(0..).for_each(|(p, i)| p.id.0 = i);
    }
    let mut i = 0;
    prototypes.retain(|_| (used[i], i += 1).0);
}

/// A few of a part's largest leaves, each 1 long, from its foot at the origin up along Y, facing Z.
fn patterns(m: &MeshData, wood: &MeshData, all: &[Piece], wide: f32) -> Vec<MeshData> {
    let mut order: Vec<&Piece> = all.iter().collect();
    order.sort_by(|a, b| b.area.total_cmp(&a.area));
    order.truncate(4);
    order
        .into_iter()
        .map(|leaf| {
            let mut out = only(m, std::iter::once(leaf));
            let foot = feet(m, wood, std::slice::from_ref(leaf))[0];
            let cov = out.positions.iter().map(|p| outer(*p - leaf.mid, 1.0)).fold(Mat3::ZERO, |a, b| a + b);
            // Longest first or last: sort by how far the leaf reaches along each.
            let mut axes = eigen_sym(cov);
            let reach = |a: &Vec3| out.positions.iter().map(|p| (*p - leaf.mid).dot(*a).abs()).fold(0.0, f32::max);
            axes.sort_by(|a, b| reach(b).total_cmp(&reach(a)));
            let y = if axes[0].dot(leaf.mid - foot) < 0.0 { -axes[0] } else { axes[0] };
            let x = axes[1];
            let back = Mat3::from_cols(x, y, x.cross(y)).transpose();
            let low = out.positions.iter().map(|p| (*p - foot).dot(y)).fold(f32::INFINITY, f32::min);
            for (p, n) in out.positions.iter_mut().zip(&mut out.normals) {
                *p = (back * (*p - foot) - Vec3::Y * low) / leaf.long.max(1e-6);
                *n = back * *n;
            }
            let (from, to) = out.positions.iter().fold((0.0f32, 0.0f32), |(a, b), p| (a.min(p.x), b.max(p.x)));
            let broad = (wide / (to - from).max(1e-4)).max(1.0);
            out.positions.iter_mut().for_each(|p| p.x *= broad);
            // Hundreds of them make a lump.
            const ENOUGH: usize = 14;
            if out.triangle_count() > ENOUGH { crate::simplify::simplify_chain(&out, &[ENOUGH]).remove(0) } else { out }
        })
        .collect()
}

/// The parts for a detail level of so many triangles: lumps have fewer and larger leaves there, on a core that fills what they leave open.
pub(crate) fn coarser(asset: &GeneratedAsset, triangles: usize) -> Vec<PrototypeMesh> {
    let placed = asset.graph.organs.proto_id.iter().filter(|k| is_lump(&asset.prototypes[k.0 as usize])).count().max(1);
    let each = triangles * 7 / 10 / placed;
    asset
        .prototypes
        .par_iter()
        .map(|p| {
            let mut out = p.clone();
            if !is_lump(p) {
                return out;
            }
            let m = if p.foliage.is_empty() { &mut out.accent } else { &mut out.foliage };
            let all = pieces(m);
            // The core comes first, and a solid lump is nothing else.
            const LEAF_TRIS: usize = 3;
            let Some((core, leaves)) = all.split_first() else { return out };
            // Whole lumps would go if their cores did not fit.
            let fit = |body: MeshData, most: usize| if body.triangle_count() > most { crate::simplify::simplify_chain(&body, &[most]).remove(0) } else { body };
            // Flat faces share no corners, so each counts as a piece.
            if leaves.is_empty() || core.tris.len() <= 1 {
                *m = fit(std::mem::take(m), each.max(20));
                return out;
            }
            let round = core.tris.len().min((each * 6 / 10).max(20));
            let keep = (each.saturating_sub(round) / LEAF_TRIS).clamp(8.min(leaves.len()), leaves.len());
            if keep == leaves.len() && round == core.tris.len() {
                return out;
            }
            let share = keep as f32 / leaves.len() as f32;
            let grown = share.powf(-0.5).min(1.8);
            let chosen: Vec<&Piece> = (0..keep).map(|i| &leaves[i * leaves.len() / keep]).collect();
            for leaf in &chosen {
                for &i in &leaf.corners {
                    let at = &mut m.positions[i as usize];
                    *at = leaf.mid + (*at - leaf.mid) * grown;
                }
            }
            for &i in &core.corners {
                m.positions[i as usize] *= 1.0 + 0.5 * (1.0 - share).powi(2);
            }
            let few = only(m, chosen.into_iter());
            let mut body = fit(only(m, std::iter::once(core)), round);
            body.append(&crate::simplify::simplify_chain(&few, &[keep * LEAF_TRIS]).remove(0));
            *m = body;
            out
        })
        .collect()
}

/// `m` wider at its foot and narrower at its top.
fn narrowed(mut m: MeshData, by: f32) -> MeshData {
    if by > 0.0 {
        for (p, n) in m.positions.iter_mut().zip(&mut m.normals) {
            let s = (1.0 - by * p.y.clamp(-1.0, 1.0)).max(0.1);
            *n = Vec3::new(n.x / s, n.y + by / s * (p.x * n.x + p.z * n.z), n.z / s).normalize_or(Vec3::Y);
            *p *= Vec3::new(s, 1.0, s);
        }
    }
    m
}

/// A ball of about radius 1: solid, or a dark core with leaves on it.
fn lump(k: u64, mat: u8, colour: Vec3, look: &LookFile, kinds: &[MeshData], leaf: f32) -> MeshData {
    let count = look.shape.lump_leaves;
    let solid = count == 0 || kinds.is_empty();
    let mut out = ball(if solid { 1.0 } else { 0.55 }, 0.16, k, mat, colour * if solid { 1.0 } else { 0.8 });
    if solid {
        return out;
    }
    let mut rng = LineageId::root(k ^ 0x1EAF).rng(1);
    for i in 0..count {
        // Evenly round the ball, as seeds in a sunflower.
        let y = 1.0 - 2.0 * (i as f32 + 0.5) / count as f32;
        let a = i as f32 * 2.399_963 + rng.range(-0.3, 0.3);
        let way = Vec3::new(a.cos() * (1.0 - y * y).sqrt(), y, a.sin() * (1.0 - y * y).sqrt());
        let side = way.any_orthonormal_vector();
        // Leaves lie like tiles that stand off a little, and most hang.
        let along = (Quat::from_axis_angle(way, rng.range(0.0, std::f32::consts::TAU)) * side + Vec3::NEG_Y * 0.7).reject_from(way).normalize_or(side);
        let up = (along + way * rng.range(0.1, 1.1)).normalize();
        let x = up.cross(way).normalize_or(side);
        let turn = Mat3::from_cols(x, up, x.cross(up));
        let from = &kinds[i as usize % kinds.len()];
        let size = leaf * rng.range(0.7, 1.25);
        let foot = way * rng.range(0.50, 0.90) * dent(way, k) - up * (0.35 * size);
        let first = out.positions.len() as u32;
        let shade = rng.range(0.92, 1.08);
        for v in 0..from.positions.len() {
            let at = foot + turn * (from.positions[v] * size);
            let own = turn * from.normals[v];
            let own = if own.dot(way) < 0.0 { -own } else { own };
            out.positions.push(at);
            out.normals.push(own.lerp(at.normalize_or(way), look.shape.soft).normalize_or(way));
            out.uvs.push(from.uvs[v]);
            out.colors.push(colour * shade);
            out.wind_weights.push(1.0);
            out.mat_ids.push(mat);
        }
        out.indices.extend(from.indices.iter().map(|t| t + first));
    }
    out
}

/// How far out a clump of leaves reaches in a direction: no two sides are alike.
fn dent(way: Vec3, k: u64) -> f32 {
    let wave = |s: u64, f: f32| (way.dot(Vec3::new(chance(k, s) - 0.5, chance(k, s + 1) - 0.5, chance(k, s + 2) - 0.5).normalize_or(Vec3::X)) * f + 6.3 * chance(k, s + 3)).sin();
    1.0 + 0.14 * wave(11, 3.0) + 0.10 * wave(21, 5.0)
}

/// A ball of 80 triangles with dents.
fn ball(size: f32, rough: f32, k: u64, mat: u8, colour: Vec3) -> MeshData {
    let g = 0.5 * (1.0 + 5f32.sqrt());
    let mut at: Vec<Vec3> = [(-1.0, g, 0.0), (1.0, g, 0.0), (-1.0, -g, 0.0), (1.0, -g, 0.0), (0.0, -1.0, g), (0.0, 1.0, g), (0.0, -1.0, -g), (0.0, 1.0, -g), (g, 0.0, -1.0), (g, 0.0, 1.0), (-g, 0.0, -1.0), (-g, 0.0, 1.0)]
        .map(|(x, y, z)| Vec3::new(x, y, z).normalize())
        .to_vec();
    let faces: [[u32; 3]; 20] = [
        [0, 11, 5], [0, 5, 1], [0, 1, 7], [0, 7, 10], [0, 10, 11], [1, 5, 9], [5, 11, 4], [11, 10, 2], [10, 7, 6], [7, 1, 8],
        [3, 9, 4], [3, 4, 2], [3, 2, 6], [3, 6, 8], [3, 8, 9], [4, 9, 5], [2, 4, 11], [6, 2, 10], [8, 6, 7], [9, 8, 1],
    ];
    let mut half: HashMap<(u32, u32), u32> = HashMap::default();
    let mut indices = Vec::new();
    for [a, b, c] in faces {
        let [ab, bc, ca] = [(a, b), (b, c), (c, a)].map(|(p, q)| {
            *half.entry((p.min(q), p.max(q))).or_insert_with(|| {
                at.push((at[p as usize] + at[q as usize]).normalize());
                at.len() as u32 - 1
            })
        });
        indices.extend([a, ab, ca, b, bc, ab, c, ca, bc, ab, bc, ca]);
    }
    let turn = Quat::from_euler(glam::EulerRot::YXZ, k as f32 * 1.7, k as f32 * 0.9, 0.3);
    let n = at.len();
    let dents = |i: usize| 1.0 + rough * (2.0 * chance(i as u64, 0xBA11 ^ k) - 1.0);
    let positions: Vec<Vec3> = at.iter().enumerate().map(|(i, p)| turn * *p * size * dents(i)).collect();
    let mut out = MeshData {
        normals: positions.iter().map(|p| p.normalize()).collect(),
        uvs: positions.iter().map(|p| Vec2::splat(0.5) + 0.06 * Vec2::new(p.x, p.y + p.z)).collect(),
        colors: vec![colour; n],
        wind_weights: vec![1.0; n],
        mat_ids: vec![mat; n],
        positions,
        indices,
        ..Default::default()
    };
    // Outward, whichever way the table above goes round.
    for t in out.indices.as_chunks_mut::<3>().0 {
        let [a, b, c] = t.map(|i| out.positions[i as usize]);
        if (b - a).cross(c - a).dot(a + b + c) < 0.0 {
            t.swap(1, 2);
        }
    }
    out
}

/// A leaf's length for surfaces without leaves of their own: a stone has none at all.
fn leafy(recipe: &SpeciesRecipe) -> f32 {
    if recipe.solver == sylva_core::GrowthSolver::Prop { 0.0 } else { 0.05 }
}

/// The same surface out of flat faces of about this size.
fn faceted(m: &MeshData, size: f32) -> MeshData {
    if m.is_empty() {
        return MeshData::default();
    }
    let area: f32 = m.indices.as_chunks::<3>().0.iter().map(|t| { let [a, b, c] = t.map(|i| m.positions[i as usize]); (b - a).cross(c - a).length() * 0.5 }).sum();
    // Two triangles are a leaf. What is thin, such as a stalk, needs more to stay in one piece.
    let runs = leaf_components(m);
    let thin = |tris: &[u32], area: f32| {
        let (lo, hi) = tris.iter().flat_map(|t| &m.indices[*t as usize * 3..][..3]).fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(l, h), i| (l.min(m.positions[*i as usize]), h.max(m.positions[*i as usize])));
        let long = (hi - lo).length();
        // A trunk has faces about as long as it is thick.
        let trunk = if long > 5.0 * size { (7.0 * 3.14 * long * long / area.max(1e-9)).min(500.0) } else { 0.0 };
        if size > 0.0 && area < 0.25 * long * long { 2 + (6.0 * (long / size).min(8.0)).max(trunk) as usize } else { 2 }
    };
    let least: usize = runs.iter().map(|r| thin(&r.0, r.2)).sum();
    let want = ((area / (0.43 * size * size).max(1e-12)) as usize).max(least).max(8);
    let few = if want < m.triangle_count() { crate::simplify::simplify_chain(m, &[want]).remove(0) } else { m.clone() };
    let mut out = MeshData::default();
    let all = |v: usize| v == few.positions.len();
    for t in few.indices.as_chunks::<3>().0 {
        let [a, b, c] = t.map(|i| few.positions[i as usize]);
        let flat = (b - a).cross(c - a).normalize_or_zero();
        if flat == Vec3::ZERO {
            continue;
        }
        let toward = t.iter().map(|i| few.normals[*i as usize]).sum::<Vec3>();
        let flat = if flat.dot(toward) < 0.0 { -flat } else { flat };
        let colour = t.iter().map(|i| few.colors[*i as usize]).sum::<Vec3>() / 3.0;
        for i in t.map(|i| i as usize) {
            out.indices.push(out.positions.len() as u32);
            out.positions.push(few.positions[i]);
            out.normals.push(flat);
            out.uvs.push(few.uvs[i]);
            out.colors.push(colour);
            out.mat_ids.push(few.mat_ids[i]);
            macro_rules! too { ($($f:ident)*) => { $(if all(few.$f.len()) { out.$f.push(few.$f[i]); })* }; }
            too!(wind_weights wind bone_ids bone_ids2 bone_weights2 sky);
        }
    }
    out
}

/// The plant's box, to say how high and how far out a point is.
#[derive(Clone, Copy)]
struct Room(Vec3, Vec3);

impl Room {
    fn of(&self, p: Vec3) -> (f32, f32) {
        let (mid, half) = ((self.0 + self.1) * 0.5, ((self.1 - self.0) * 0.5).max(Vec3::splat(1e-4)));
        ((p.y - self.0.y) / (2.0 * half.y), ((p - mid) / half).length())
    }

    fn spot(&self, own: Vec3, p: Vec3, element: u64) -> Spot {
        let (high, out) = self.of(p);
        (own, high.clamp(0.0, 1.0), out.clamp(0.0, 1.0), element)
    }
}

fn repaint(m: &mut MeshData, paint: &[Painter; 3], how: impl Fn(Vec3, Vec3) -> Spot + Sync) {
    for mat in [BARK, LEAF, ACCENT] {
        let p = &paint[mat as usize];
        let own: Vec<usize> = (0..m.positions.len()).filter(|i| m.mat_ids[*i] == mat).collect();
        if p.is_plain() || own.is_empty() {
            continue;
        }
        let spots: Vec<Spot> = own.iter().map(|&i| how(m.colors[i], m.positions[i])).collect();
        own.iter().zip(p.many(&spots)).for_each(|(i, c)| m.colors[*i] = c);
    }
}

/// Bark that was drawn anew for a detail level.
pub(crate) fn bark(mut m: MeshData, graph: &PlantGraph, recipe: &SpeciesRecipe) -> MeshData {
    let Some(look) = recipe.look() else { return m };
    let room = Room(graph.bounds_min, graph.bounds_max);
    repaint(&mut m, &[BARK, LEAF, ACCENT].map(|k| look.painter(k)), |c, p| room.spot(c, p, 0));
    let facet = look.sizes(graph.height().max(0.01), leafy(recipe)).facet;
    if facet > 0.0 { faceted(&m, facet) } else { m }
}

/// Repaints a finished plant and its pictures.
pub(crate) fn paint(asset: &mut GeneratedAsset, recipe: &SpeciesRecipe) {
    let Some(look) = recipe.look() else { return };
    let paint = [BARK, LEAF, ACCENT].map(|k| look.painter(k));
    let room = Room(asset.graph.bounds_min, asset.graph.bounds_max);
    let org = &mut asset.graph.organs;
    // The mean colour of what shows most of each part. What the place on the plant changes about that goes to the whole part.
    let mean: Vec<(u8, Vec3)> = asset
        .prototypes
        .iter()
        .map(|p| {
            let area = |m: &MeshData| m.indices.as_chunks::<3>().0.iter().map(|t| { let [a, b, c] = t.map(|i| m.positions[i as usize]); (b - a).cross(c - a).length() }).sum::<f32>();
            let (mat, m) = [(BARK, &p.wood), (LEAF, &p.foliage), (ACCENT, &p.accent)].into_iter().max_by(|a, b| area(a.1).total_cmp(&area(b.1))).expect("three");
            (mat, m.colors.iter().sum::<Vec3>() / m.colors.len().max(1) as f32)
        })
        .collect();
    let tint: Vec<Vec3> = (0..org.len())
        .into_par_iter()
        .map(|i| {
            let (mat, own) = mean[org.proto_id[i].0 as usize];
            let p = &paint[mat as usize];
            let to = p.at(room.spot(own * org.colour(i), org.position[i], org.lineage[i].0));
            (to / p.at((own, MIDDLE.0, MIDDLE.1, 0)).max(Vec3::splat(1e-4))).clamp(Vec3::splat(0.05), Vec3::splat(8.0))
        })
        .collect();
    org.tint = tint;
    org.seasonal_tint.fill(0.5);
    for p in &mut asset.prototypes {
        for m in [&mut p.wood, &mut p.foliage, &mut p.accent] {
            repaint(m, &paint, |c, _| (c, MIDDLE.0, MIDDLE.1, 0));
        }
    }
    for m in [&mut asset.skeleton_mesh, &mut asset.debris_mesh, &mut asset.proxy_mesh] {
        repaint(m, &paint, |c, p| room.spot(c, p, 0));
    }
    let facet = look.sizes(asset.graph.height().max(0.01), leafy(recipe)).facet;
    if facet > 0.0 {
        asset.skeleton_mesh = faceted(&asset.skeleton_mesh, facet);
    }
    let plain = |k: u8, c: Vec3| paint[k as usize].at((c, MIDDLE.0, MIDDLE.1, 0));
    asset.bark_tint = plain(BARK, asset.bark_tint);
    asset.bark_upper_tint = plain(BARK, asset.bark_upper_tint);
    asset.leaf_tint = plain(LEAF, asset.leaf_tint);
    asset.leaf_sss_tint = plain(LEAF, asset.leaf_sss_tint);
    asset.bark_roughness = look.bark.rough.unwrap_or(asset.bark_roughness);
    asset.leaf_roughness = look.leaf.rough.unwrap_or(asset.leaf_roughness);
    let t = &mut asset.textures;
    colours(&mut t.bark_albedo, look, BARK, &paint[0]);
    colours(&mut t.leaf_albedo, look, LEAF, &paint[1]);
    // The picture of flowers and fruit is grey, and the corners carry the hue.
    colours(&mut t.accent_albedo, look, ACCENT, &Painter::default());
    for (normal, orm, mat) in [(&mut t.bark_normal, &mut t.bark_orm, BARK), (&mut t.leaf_normal, &mut t.leaf_orm, LEAF), (&mut t.accent_normal, &mut t.accent_orm, ACCENT)] {
        let p = look.paint(mat);
        let toward = |v: u8, flat: f32| (flat + (v as f32 - flat) * p.relief).round().clamp(0.0, 255.0) as u8;
        if p.relief != 1.0 {
            normal.data.par_chunks_mut(4).for_each(|n| n[..3].iter_mut().zip([127.5, 127.5, 255.0]).for_each(|(v, flat)| *v = toward(*v, flat)));
            orm.data.par_chunks_mut(4).for_each(|o| o[0] = toward(o[0], 255.0));
        }
        if let Some(r) = p.rough {
            let r = (r * 255.0).round() as u8;
            orm.data.par_chunks_mut(4).for_each(|o| o[1] = r);
        }
    }
    if look.leaf.through != 1.0 {
        t.leaf_sss.data.par_chunks_mut(4).for_each(|s| s[..3].iter_mut().for_each(|v| *v = (*v as f32 * look.leaf.through).min(255.0) as u8));
    }
    asset.light = look.light;
}

/// The colour that a picture has round about a place, where that is clearly another than its `mean`: a scan may hold a red cap beside
/// a white stem. Elsewhere it is the mean.
fn regions<F: Fn(&[u8]) -> Vec3 + Sync>(img: &ImageBuf, read: &F, mean: Vec3) -> impl Fn(f32, f32) -> Vec3 + Sync + use<F> {
    const CELLS: usize = 32;
    let (wide, high) = (img.width as usize, img.height as usize);
    let cells: Vec<Vec3> = (0..CELLS * CELLS)
        .into_par_iter()
        .map(|c| {
            let span = |k: usize, n: usize| k * n / CELLS..((k + 1) * n / CELLS).max(k * n / CELLS + 1).min(n);
            let (mut sum, mut n) = (Vec3::ZERO, 0.0f32);
            for y in span(c / CELLS, high) {
                for x in span(c % CELLS, wide) {
                    let p = &img.data[4 * (y * wide + x)..][..4];
                    if p[3] > 127 {
                        (sum, n) = (sum + read(p), n + 1.0);
                    }
                }
            }
            if n == 0.0 {
                return mean;
            }
            let own = sum / n;
            let apart = ((own + 0.01) / (mean + 0.01)).map(|v| v.ln().abs()).max_element();
            mean.lerp(own, ((apart - 0.3) / 0.4).clamp(0.0, 1.0))
        })
        .collect();
    move |u, v| {
        let (x, y) = (u * CELLS as f32 - 0.5, v * CELLS as f32 - 0.5);
        let at = |i: f32, k: f32| cells[(k as i32).rem_euclid(CELLS as i32) as usize * CELLS + (i as i32).rem_euclid(CELLS as i32) as usize];
        let (i, k) = (x.floor(), y.floor());
        at(i, k).lerp(at(i + 1.0, k), x - i).lerp(at(i, k + 1.0).lerp(at(i + 1.0, k + 1.0), x - i), y - k)
    }
}

/// A picture in the colours of the look, with as much of its detail as that wants.
fn colours(img: &mut ImageBuf, look: &LookFile, mat: u8, paint: &Painter) {
    let detail = look.paint(mat).detail;
    let strokes = look.picture(mat, img.width);
    if paint.is_plain() && detail == 1.0 && strokes.is_none() {
        return;
    }
    let light: Vec<f32> = (0..256).map(|v| srgb_eotf(v as f32 / 255.0)).collect();
    let read = |p: &[u8]| Vec3::new(light[p[0] as usize], light[p[1] as usize], light[p[2] as usize]);
    let (sum, n) = img.data.par_chunks(4).filter(|p| p[3] > 127).map(|p| (read(p).as_dvec3(), 1u64)).reduce(|| (glam::DVec3::ZERO, 0), |a, b| (a.0 + b.0, a.1 + b.1));
    let mean = (sum / n.max(1) as f64).as_vec3();
    let wide = img.width as usize;
    let near = regions(img, &read, mean);
    img.data.par_chunks_mut(4 * wide).enumerate().for_each(|(y, row)| {
        let spots: Vec<Spot> = row
            .as_chunks::<4>()
            .0
            .iter()
            .enumerate()
            .map(|(x, p)| {
                let calm = near(x as f32 / wide as f32, y as f32 / wide as f32);
                ((calm + (read(p) - calm) * detail).max(Vec3::ZERO), MIDDLE.0, MIDDLE.1, 0)
            })
            .collect();
        for (x, (p, c)) in row.as_chunks_mut::<4>().0.iter_mut().zip(paint.many(&spots)).enumerate() {
            // Rows run down, `v` up.
            let c = strokes.as_ref().map_or(c, |s| c * s[(wide - 1 - y.min(wide - 1)) * wide + x]);
            p[..3].iter_mut().zip(c.to_array()).for_each(|(o, v)| *o = (srgb_oetf(v.clamp(0.0, 1.0)) * 255.0).round() as u8);
        }
    });
}
