//! Stems that carry other things: the wind moves them, and what sits on them goes along.

use super::*;
use std::collections::BTreeMap;
use crate::parts::along_line;
use sylva_core::{BranchId, BranchRole, Hold, Limbs};

/// The most copies that bend each in its own way, the longest kinds first. More of them, such as the leaves of a tree, go with their limb.
const BENDING: usize = 500;

/// What is shorter than this share of the plant is not seen to bend.
pub(super) const SHORT: f32 = 0.05;

/// A copy where it stands, and the one that carries it.
struct Item {
    copy: Copied,
    on: Option<usize>,
}

fn list(copies: &[Copied], by: Option<(usize, Copied)>, out: &mut Vec<Item>, taken: &mut Taken) {
    for c in copies {
        let copy = by.as_ref().map_or_else(|| c.clone(), |(_, b)| b.carry(c));
        if !taken.fits(&copy, by.as_ref().map(|b| &b.1)) {
            continue;
        }
        out.push(Item { copy: copy.clone(), on: by.as_ref().map(|b| b.0) });
        let me = out.len() - 1;
        list(&copy.piece.copies, Some((me, copy.clone())), out, taken);
    }
}

/// A stub that others stand on, reaching at least seven times as far as it is long, is no trunk. It would tip over in the wind and
/// take them along. Nor is one that lies wholly in the ground.
pub(super) fn stub(t: &Thing) -> bool {
    let buried = t.sways.as_ref().is_some_and(|s| s.line[0].y < -1e-3 && s.line.iter().all(|p| p.y <= 0.0));
    let long = t.sways.as_ref().map_or(0.0, |s| s.line.windows(2).map(|w| w[0].distance(w[1])).sum::<f32>());
    t.copies.iter().any(|c| !c.still && (buried || c.size.y * reach(&c.piece) > 7.0 * long))
}

/// How far a thing reaches from where it stands, with all that it carries.
fn reach(t: &Thing) -> f32 {
    let own = t.skin.m.positions.iter().map(|p| p.length()).fold(0.0, f32::max);
    t.copies.iter().map(|c| c.at.length() + c.size.max_element() * reach(&c.piece)).fold(own, f32::max)
}

/// The line a piece bends along, with the radius of a wooden rod as stiff as it is there. Green pieces, those without bark, bend about
/// ten times as easily as wood, which is what half the radius does.
pub(super) fn rod(s: &Stem, wood: &MeshData) -> Stem {
    let mut s = s.clone();
    if !s.fan && wood.indices.is_empty() {
        // The skin closes to a point at its ends, but what sits there has more to hold on to.
        let least = 0.3 * s.radius.iter().copied().fold(0.0, f32::max);
        s.radius.iter_mut().for_each(|r| *r = r.max(least) * 0.55);
    }
    s
}

/// A tuft that bends as a fan is no rod that others could hang on.
fn bears(t: &Thing) -> bool {
    t.sways.as_ref().is_some_and(|s| !s.fan) && !t.still && !t.copies.is_empty() && !t.skin.m.indices.is_empty() && !stub(t)
}

/// Whether anything that sways carries something.
pub(super) fn has(out: &Thing) -> bool {
    bears(out) || out.copies.iter().any(|c| !c.still && has(&c.piece))
}

/// The kinds whose copies bend each along its own line: long enough for it to show, and not too many.
fn bending(items: &[Item], carries: &[bool]) -> std::collections::HashSet<String> {
    let tip = |c: &Copied, s: &Stem| c.at + c.turn * (s.line[s.line.len() - 1] * c.size);
    let tall = items.iter().filter_map(|i| i.copy.piece.sways.as_ref().map(|s| tip(&i.copy, s).y.max(i.copy.at.y))).fold(0.0, f32::max);
    let mut kinds: BTreeMap<&str, (f32, usize, bool)> = BTreeMap::new();
    for (i, item) in items.iter().enumerate() {
        let c = &item.copy;
        let kind = kinds.entry(&c.name).or_insert((0.0, 0, true));
        kind.1 += 1;
        match c.piece.sways.as_ref().filter(|_| !c.still && !c.piece.still && !carries[i]) {
            Some(s) => kind.0 = kind.0.max(tip(c, s).distance(c.at)),
            None => kind.2 = false,
        }
    }
    let mut kinds: Vec<_> = kinds.into_iter().filter(|(_, (reach, _, all))| *all && *reach > SHORT * tall).collect();
    kinds.sort_by(|a, b| b.1.0.total_cmp(&a.1.0).then(a.0.cmp(b.0)));
    let mut room = BENDING;
    kinds.retain(|(_, (_, n, _))| *n <= room && { room -= n; true });
    kinds.into_iter().map(|(k, _)| k.to_string()).collect()
}

/// The same for copies that nothing sways under.
pub(super) fn bend(all: &[Copied]) -> std::collections::HashSet<String> {
    let items: Vec<Item> = all.iter().map(|c| Item { copy: c.clone(), on: None }).collect();
    bending(&items, &vec![false; items.len()])
}

/// Puts a thing into the plant whose surface holds many stems. Each copy goes with the stem that it stands on.
pub(super) fn stems(plant: &mut Plant, out: &Thing) {
    plant.body = out.skin.m.clone();
    for l in &out.limbs {
        plant.cane(l.line.iter().copied().zip(l.thick.iter().copied()), l.span.0 as usize..l.span.1 as usize);
    }
    let all = spread(&out.copies);
    let mut parts: HashMap<*const Thing, sylva_core::ProtoId> = HashMap::new();
    for c in &all {
        let id = *parts.entry(Arc::as_ptr(&c.piece)).or_insert_with(|| {
            let skin = c.piece.meshed();
            let [wood, leaf, flesh] = [0, 1, 2].map(|k| only(&skin.m, k));
            plant.part(&c.name, wood, leaf, flesh)
        });
        plant.place(id, c.at, c.turn, c.size.x, c.tint, c.at.x * 7.0 + c.at.z * 5.0);
        if c.still || c.piece.still {
            plant.borne(None);
        }
    }
}

/// Puts the whole thing into the plant, limb by limb.
pub(super) fn put(plant: &mut Plant, out: &Thing, age: f32) {
    let whole = Copied { piece: Arc::new(out.clone()), name: "Body".into(), at: Vec3::ZERO, turn: Quat::IDENTITY, size: Vec3::ONE, tint: 0.0, still: false, plumb: false, seat: None, room: None };
    let mut items = Vec::new();
    list(std::slice::from_ref(&whole), None, &mut items, &mut Taken::default());
    let mut used: HashMap<*const Thing, usize> = HashMap::new();
    items.iter().for_each(|i| *used.entry(Arc::as_ptr(&i.copy.piece)).or_default() += 1);
    let mut carries = vec![false; items.len()];
    items.iter().filter_map(|i| i.on).for_each(|j| carries[j] = true);

    let bending = bending(&items, &carries);
    let mut held = Limbs::default();
    let (mut limb, mut seat): (Vec<Option<BranchId>>, Vec<Option<(BranchId, f32)>>) = (vec![None; items.len()], vec![None; items.len()]);
    let mut parts: HashMap<*const Thing, (sylva_core::ProtoId, bool)> = HashMap::new();
    for (i, item) in items.iter().enumerate() {
        let c = &item.copy;
        seat[i] = item.on.and_then(|j| limb[j].map_or(seat[j], |l| Some((l, along_line(held.branches.points(l), c.at).0))));
        let key = Arc::as_ptr(&c.piece);
        let skin = c.piece.meshed();
        // Bare wood that is there only once is a limb as well.
        let bare = !skin.m.indices.is_empty() && !c.piece.still && !stub(&c.piece) && skin.m.mat_ids.iter().all(|k| *k == 0);
        if let Some(s) = c.piece.sways.as_ref().filter(|_| used[&key] == 1 && (bare || bears(&c.piece)) && !c.still) {
            let last = s.line.len() - 1;
            let count = last.min(24);
            let pick = |k: usize| (k * last + count / 2) / count;
            let pts: Vec<Vec3> = (0..=count).map(|k| c.at + c.turn * (s.line[pick(k)] * c.size)).collect();
            let radii: Vec<f32> = (0..=count).map(|k| s.radius[pick(k)] * c.size.x).collect();
            // What reaches down to the ground is held at both ends.
            let (foot, tip) = (pts[0], pts[count]);
            let role = if tip.y < 0.02 && foot.y - tip.y > 0.2 * foot.distance(tip) { BranchRole::Root } else { BranchRole::Bough };
            let order = seat[i].map_or(0, |(l, _)| held.branches.order[l.0 as usize].saturating_add(1));
            let lineage = plant.lineage.child(i as u32, 0x11B);
            let on = seat[i];
            limb[i] = Some(held.branches.push_branch(lineage, on.map(|s| s.0), on.map_or(0.0, |s| s.1), order, role, age, 1.0, 1.0, &pts, &radii, &vec![Vec3::Z; count + 1]));
        }
        if skin.m.indices.is_empty() {
            continue;
        }
        let split = || [0, 1, 2].map(|k| only(&skin.m, k));
        if limb[i].is_some() || item.on.is_none() {
            // Its wood is the plant's own skin; the rest is a part that moves exactly as the limb does.
            let [mut wood, leaf, flesh] = split();
            wood.positions.iter_mut().for_each(|p| *p = c.at + c.turn * (*p * c.size));
            wood.normals.iter_mut().for_each(|n| *n = c.turn * *n);
            held.body.extend(wood.positions.iter().map(|p| limb[i].map(|l| (l, along_line(held.branches.points(l), *p).0))));
            plant.body.append(&wood);
            if !leaf.indices.is_empty() || !flesh.indices.is_empty() {
                let id = plant.part(&c.name, MeshData::default(), leaf, flesh);
                plant.place(id, c.at, c.turn, c.size.x, 0.0, 0.0);
                held.organs.push((limb[i], 0.0, if limb[i].is_some() { Hold::Limb } else { Hold::Firm }));
            }
            continue;
        }
        let (id, bends) = *parts.entry(key).or_insert_with(|| {
            let [wood, leaf, flesh] = split();
            match &c.piece.sways {
                Some(s) if bending.contains(&c.name) => (plant.stem(&c.name, rod(s, &wood), wood, leaf, flesh), true),
                _ => (plant.part(&c.name, wood, leaf, flesh), false),
            }
        });
        plant.place(id, c.at, c.turn, c.size.x, c.tint, c.at.x * 7.0 + c.at.z * 5.0);
        let hold = if !bends && (carries[i] || c.still || c.piece.still) { Hold::Firm } else { Hold::Twig };
        held.organs.push((seat[i].map(|s| s.0), seat[i].map_or(0.0, |s| s.1), hold));
    }
    plant.graph.limbs = Some(held);
}
