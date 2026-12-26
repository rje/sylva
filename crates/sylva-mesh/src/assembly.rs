//! Plants put together from the parts that a recipe describes: grows parts on parts, and gives every part its shape.

use crate::families::add_tube;
use crate::noise::{bark_cyl_displacement, value3};
use crate::parts::{Plant, along_line, shell, smooth_normals, uncross, unfold};
use crate::rosette::curve;
use glam::{Mat3, Quat, Vec2, Vec3};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::f32::consts::{FRAC_PI_2, PI, TAU};
use sylva_core::wind::Stem;
use sylva_core::{
    Arrange, BranchId, BranchRole, BranchTable, GrowthForm, Hold, Limbs, LineageRng, MeshData, PartForm, PartMaterial, PartShape, PlantGraph, ProtoId,
    PrototypeMesh, Season, SpeciesRecipe,
};

pub fn build(recipe: &SpeciesRecipe, seed: u64, age: f32, season: Season, draft: bool) -> (PlantGraph, MeshData, Vec<PrototypeMesh>) {
    let mut plant = Plant::new(recipe, seed, age);
    let form = recipe.assembly.as_ref().expect("an assembly");
    let ripe = age.min(1.0);
    let small = if form.seedling > 0.0 { form.seedling } else { 0.2 };
    let grown = small + (1.0 - small) * ripe + 0.12 * (age - ripe);
    let mut b = Builder { recipe, parts: &form.part, age, season, draft, grown, seed, stretch: 1.0, models: HashMap::new(), beside: Vec::new(), planted: false };
    if form.part.is_empty() {
        return plant.finish(recipe.growth.trunk_radius);
    }
    let items = b.fitted();

    let on = limbs(&b, &items, &mut plant);
    let mut names: HashMap<(usize, usize), ProtoId> = HashMap::new();
    let mut own: BTreeMap<Option<(BranchId, u32)>, [MeshData; 2]> = BTreeMap::new();
    let mut rng = plant.lineage.rng(0x71E7);
    let mut held = Limbs { branches: on.branches, ..Default::default() };
    for (i, item) in items.iter().enumerate() {
        match &item.what {
            // A part that only says where others stand has no surface of its own.
            What::Shared(key) if b.models[key].mesh.iter().all(|m| m.is_empty()) => {}
            What::Shared(key) => {
                let bends = on.bends.contains(key);
                let id = *names.entry(*key).or_insert_with(|| {
                    let model = &b.models[key];
                    let [wood, foliage, accent] = model.mesh.clone();
                    let name = title(&form.part[key.0].name);
                    if bends { plant.stem(&name, model.spine.stem(), wood, foliage, accent) } else { plant.part(&name, wood, foliage, accent) }
                });
                plant.place(id, item.at.foot, item.at.turn, item.at.scale, rng.range(-0.4, 0.4), rng.range(0.0, TAU));
                let hold = if on.firm[i] && !bends { Hold::Firm } else { Hold::Twig };
                held.organs.push((on.seat[i].map(|s| s.0), on.seat[i].map_or(0.0, |s| s.1), hold));
            }
            What::Own(solid) => {
                let mut m = solid.mesh(&b);
                let along = |uv: Vec2| (uv.y / solid.stretched()).clamp(0.0, 1.0);
                let at: Vec<Option<(BranchId, f32)>> = m.uvs.iter().map(|uv| on.limb[i].map(|l| (l, along(*uv))).or(on.seat[i])).collect();
                carry_over(&mut m, &item.at);
                top_coat(&mut m, solid);
                match solid.form.material {
                    PartMaterial::Bark => {
                        plant.body.append(&m);
                        held.body.extend(at);
                    }
                    other => {
                        let k = usize::from(other == PartMaterial::Flesh);
                        if let Some(limb) = on.limb[i] {
                            let mut two = [MeshData::default(), MeshData::default()];
                            two[k] = m;
                            let [foliage, accent] = two;
                            let id = plant.part(&title(&solid.form.name), MeshData::default(), foliage, accent);
                            plant.place(id, Vec3::ZERO, Quat::IDENTITY, 1.0, 0.0, 0.0);
                            held.organs.push((Some(limb), 0.0, Hold::Limb));
                        } else {
                            own.entry(on.seat[i].map(|(l, t)| (l, t.to_bits()))).or_default()[k].append(&m);
                        }
                    }
                }
            }
        }
    }
    for (seat, [foliage, accent]) in own {
        let id = plant.part("Body", MeshData::default(), foliage, accent);
        plant.place(id, Vec3::ZERO, Quat::IDENTITY, 1.0, 0.0, 0.0);
        held.organs.push((seat.map(|s| s.0), seat.map_or(0.0, |s| f32::from_bits(s.1)), Hold::Firm));
    }
    if !held.branches.is_empty() || !on.bends.is_empty() {
        plant.graph.limbs = Some(held);
    }
    plant.finish(recipe.growth.trunk_radius * grown)
}

/// The most parts that bend each in its own way. More of them, such as the leaves of a tree, go with their limb.
const BENDING: usize = 500;

/// What carries what in the wind. Lists have one entry per item.
struct On {
    branches: BranchTable,
    /// The limb that an item is.
    limb: Vec<Option<BranchId>>,
    /// The limb it sits on, and where.
    seat: Vec<Option<(BranchId, f32)>>,
    /// It bears others, or lies on its bearer all along.
    firm: Vec<bool>,
    /// The shared parts that bend along their line.
    bends: HashSet<(usize, usize)>,
}

fn limbs(b: &Builder, items: &[Item], plant: &mut Plant) -> On {
    let n = items.len();
    let mut out = On { branches: BranchTable::default(), limb: vec![None; n], seat: vec![None; n], firm: vec![false; n], bends: HashSet::new() };
    let solid = |i: usize| match &items[i].what {
        What::Shared(key) => &b.models[key].solid,
        What::Own(s) => s,
    };
    for (i, item) in items.iter().enumerate() {
        let own = solid(i);
        out.seat[i] = item.on.and_then(|j| match out.limb[j] {
            Some(l) => Some((l, along_line(out.branches.points(l), item.at.foot).0)),
            None => out.seat[j],
        });
        if let Some(j) = item.on {
            out.firm[j] = true;
        }
        if matches!(item.what, What::Own(_)) && own.form.shape == PartShape::Stem {
            let line = own.spine().0;
            let count = (line.len() - 1).min(24);
            // The same share of the way counts as the same place on both.
            let at = |k: usize| {
                let x = (k * (line.len() - 1)) as f32 / count as f32;
                let (a, b) = (line[x as usize], line[(x.ceil() as usize).min(line.len() - 1)]);
                (item.at.point(a.0.lerp(b.0, x.fract())), mix(a.1[0], b.1[0], x.fract()) * item.at.scale)
            };
            let (pts, radii): (Vec<Vec3>, Vec<f32>) = (0..=count).map(at).unzip();
            let (foot, tip) = (pts[0], pts[count]);
            // What reaches down to the soil is held at both ends.
            let role = if tip.y < 0.02 * b.grown && foot.y - tip.y > 0.2 * foot.distance(tip) { BranchRole::Root } else { BranchRole::Bough };
            let order = out.seat[i].map_or(0, |(l, _)| out.branches.order[l.0 as usize] + 1);
            let ups = vec![Vec3::Z; count + 1];
            let lineage = plant.lineage.child(i as u32, 0x11B);
            let on = out.seat[i];
            out.limb[i] = Some(out.branches.push_branch(lineage, on.map(|s| s.0), on.map_or(0.0, |s| s.1), order, role, b.age, 1.0, 1.0, &pts, &radii, &ups));
        }
    }
    // Parts long enough for their bending to show, the longest first.
    let tall = b.recipe.growth.height * b.grown;
    let mut long: BTreeMap<usize, (f32, Vec<usize>)> = BTreeMap::new();
    let bears = out.firm.clone();
    for (i, item) in items.iter().enumerate() {
        let (What::Shared(key), Some(j)) = (&item.what, item.on) else { continue };
        let spine = &b.models[key].spine;
        let reach = spine.length() * item.at.scale;
        let tip = item.at.point(spine.0[spine.0.len() - 1].0);
        // A rib runs along its shelf, and a dry sheath along its trunk.
        out.firm[i] |= solid(j).off(items[j].at.inside(tip)) * items[j].at.scale < 0.2 * reach;
        if matches!(solid(i).form.shape, PartShape::Stem | PartShape::Blade | PartShape::Paddle) {
            let kind = long.entry(key.0).or_default();
            kind.0 = kind.0.max(reach);
            kind.1.push(i);
        }
    }
    let mut kinds: Vec<_> = long.into_iter().filter(|(_, (reach, _))| *reach > 0.05 * tall).collect();
    kinds.sort_by(|a, b| b.1.0.total_cmp(&a.1.0).then(a.0.cmp(&b.0)));
    let mut room = BENDING;
    for (part, (_, who)) in kinds {
        let lying = who.iter().filter(|&&i| out.firm[i]).count();
        if who.len() <= room && lying * 2 < who.len() && !who.iter().any(|&i| bears[i]) {
            room -= who.len();
            out.bends.extend(b.models.keys().filter(|k| k.0 == part));
        }
    }
    out
}

/// The line along which a part bends, with the radius of a round rod as stiff as it is there, and how wide it is to the wind.
#[derive(Clone)]
struct Spine(Vec<(Vec3, [f32; 2])>);

impl Spine {
    fn length(&self) -> f32 {
        self.0.windows(2).map(|w| w[0].0.distance(w[1].0)).sum()
    }

    /// Evenly spaced, as the wind wants it.
    fn stem(&self) -> Stem {
        const POINTS: usize = 13;
        let step = self.length() / (POINTS - 1) as f32;
        let mut even = vec![self.0[0]];
        let mut walked = 0.0;
        for w in self.0.windows(2) {
            let long = w[0].0.distance(w[1].0);
            while even.len() < POINTS - 1 && walked + long >= step * even.len() as f32 {
                let f = (step * even.len() as f32 - walked) / long.max(1e-9);
                even.push((w[0].0.lerp(w[1].0, f), [0, 1].map(|i| mix(w[0].1[i], w[1].1[i], f))));
            }
            walked += long;
        }
        even.push(self.0[self.0.len() - 1]);
        let wide = even.iter().fold(0.0f32, |w, e| w.max(e.1[1]));
        let fan = wide > 0.12 * self.length();
        Stem { line: even.iter().map(|e| e.0).collect(), radius: even.iter().map(|e| e.1[0]).collect(), leaves: even.iter().map(|e| e.1[1]).collect(), fan }
    }
}

fn title(name: &str) -> String {
    name.split('_').map(|w| w[..1].to_uppercase() + &w[1..]).collect()
}

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Where a part stands, which way it is turned, and its size.
#[derive(Clone, Copy)]
struct Place {
    foot: Vec3,
    turn: Quat,
    scale: f32,
}

impl Place {
    fn point(&self, p: Vec3) -> Vec3 {
        self.foot + self.turn * (p * self.scale)
    }

    fn inside(&self, p: Vec3) -> Vec3 {
        self.turn.inverse() * (p - self.foot) / self.scale
    }

    fn then(&self, inner: &Place) -> Place {
        Place { foot: self.point(inner.foot), turn: (self.turn * inner.turn).normalize(), scale: self.scale * inner.scale }
    }
}

fn carry_over(m: &mut MeshData, at: &Place) {
    m.positions.iter_mut().for_each(|p| *p = at.point(*p));
    m.normals.iter_mut().for_each(|n| *n = at.turn * *n);
}

/// Moss, dust or bleaching on what faces the sky.
fn top_coat(m: &mut MeshData, solid: &Solid) {
    let Some(c) = solid.form.top_color.map(Vec3::from_array) else { return };
    let full = 2.0 * solid.half;
    let mut thick = Vec::with_capacity(m.positions.len());
    for i in 0..m.positions.len() {
        let p = m.positions[i] / full.clamp(0.02, 0.6);
        let patch = 0.6 * value3(p.x * 1.7, p.y * 1.7, p.z * 1.7, solid.seed) + 0.4 * value3(p.x * 6.0, p.y * 6.0, p.z * 6.0, solid.seed + 5);
        let up = m.normals[i].y;
        let w = smooth((up * 0.6 + patch - 1.25 + mix(solid.form.top[0], solid.form.top[1], solid.old) * 1.1) / 0.22) * smooth((up + 0.1) / 0.4);
        m.colors[i] = m.colors[i].lerp(c * (0.7 + 0.6 * patch), w);
        // It has some thickness.
        thick.push(m.normals[i] * (w * (0.03 * solid.half).min(0.02)));
    }
    // But not where that would push the faces of a narrow furrow through one another.
    let key = |p: Vec3| p.to_array().map(f32::to_bits);
    for _ in 0..12 {
        let at = |i: u32| m.positions[i as usize] + thick[i as usize];
        let folded = m.indices.as_chunks::<3>().0.iter().filter(|t| {
            let way = (at(t[1]) - at(t[0])).cross(at(t[2]) - at(t[0])).normalize_or_zero();
            way.dot(t.iter().map(|&i| m.normals[i as usize]).sum()) < 0.0 && t.iter().any(|&i| thick[i as usize] != Vec3::ZERO)
        });
        // Points that lie in the same place, as along a seam, stay together.
        let low: HashSet<[u32; 3]> = folded.flatten().map(|&i| key(m.positions[i as usize])).collect();
        if low.is_empty() {
            break;
        }
        m.positions.iter().zip(&mut thick).filter(|(p, _)| low.contains(&key(**p))).for_each(|(_, t)| *t = Vec3::ZERO);
    }
    m.positions.iter_mut().zip(thick).for_each(|(p, t)| *p += t);
}

enum What<'a> {
    Shared((usize, usize)),
    Own(Box<Solid<'a>>),
}

struct Item<'a> {
    what: What<'a>,
    at: Place,
    /// The item it grows on.
    on: Option<usize>,
}

/// A part with everything baked into it.
struct Model<'a> {
    solid: Solid<'a>,
    /// Wood, foliage, flesh.
    mesh: [MeshData; 3],
    /// Its outermost points.
    hull: Vec<Vec3>,
    /// Its own line, and that of what carries on from its end, such as the blade on a leaf's stalk.
    spine: Spine,
}

/// A place at which something grows: the bearer's axis there, the way out from it, and 0 for the youngest to 1 for the oldest.
struct Seat {
    at: Vec3,
    axis: Vec3,
    out: Vec3,
    /// The bearer's upper side.
    face: Vec3,
    old: f32,
}

struct Builder<'a> {
    recipe: &'a SpeciesRecipe,
    parts: &'a [PartForm],
    age: f32,
    season: Season,
    draft: bool,
    grown: f32,
    seed: u64,
    stretch: f32,
    models: HashMap<(usize, usize), Model<'a>>,
    /// Where the neighbours of the part stand that is put down next, in its own space.
    beside: Vec<Vec2>,
    /// The next part to be put down is a stem that comes out of the ground.
    planted: bool,
}

/// What a layout has placed so far, to keep things apart.
#[derive(Default)]
struct Taken(HashMap<usize, Vec<(Vec3, f32)>>);

impl<'a> Builder<'a> {
    /// The layout whose highest point is the plant's height.
    fn fitted(&mut self) -> Vec<Item<'a>> {
        let goal = self.recipe.growth.height * self.grown;
        let mut items = self.layout();
        if !self.parts.iter().any(|p| p.stretch) {
            return items;
        }
        let mut tried: Vec<(f32, f32)> = Vec::new();
        for _ in 0..7 {
            let tall = self.top(&items);
            tried.push((self.stretch, tall));
            if (tall - goal).abs() < 0.01 * goal {
                break;
            }
            let n = tried.len();
            let slope = if n > 1 { (tried[n - 1].1 - tried[n - 2].1) / (tried[n - 1].0 - tried[n - 2].0) } else { 0.0 };
            let step = if slope > 0.1 * tall / self.stretch { (goal - tall) / slope } else { self.stretch * (goal / tall.max(1e-3) - 1.0) };
            self.stretch = (self.stretch + step).clamp(self.stretch * 0.4, self.stretch * 2.5).clamp(0.05, 12.0);
            items = self.layout();
        }
        let best = tried.iter().min_by(|a, b| (a.1 - goal).abs().total_cmp(&(b.1 - goal).abs())).map_or(1.0, |t| t.0);
        if (self.top(&items) - goal).abs() > 0.012 * goal {
            self.stretch = best;
            items = self.layout();
        }
        items
    }

    fn top(&self, items: &[Item<'a>]) -> f32 {
        let high = |item: &Item<'a>| match &item.what {
            What::Shared(key) => self.models[key].hull.iter().map(|p| item.at.point(*p).y).fold(0.0, f32::max),
            What::Own(s) => s.line.iter().map(|p| item.at.point(*p).y).fold(0.0, f32::max),
        };
        items.iter().map(high).fold(0.0, f32::max)
    }

    fn layout(&mut self) -> Vec<Item<'a>> {
        let mut items = Vec::new();
        let at = Place { foot: Vec3::ZERO, turn: Quat::from_rotation_x(-FRAC_PI_2), scale: self.grown };
        let mut taken = Taken::default();
        let mut made = vec![0u32; self.parts.len()];
        made[0] = 1;
        self.place(0, 0.0, at, None, &made, self.seed ^ 0xA55E, &mut taken, &mut items);
        items
    }

    fn rng(&self, seed: u64) -> LineageRng {
        LineageRng::new(sylva_core::splitmix64(seed))
    }

    fn find(&self, name: &str) -> Option<usize> {
        self.parts.iter().position(|p| p.name == name)
    }

    /// Puts one part down, then all that grows on it.
    #[allow(clippy::too_many_arguments)]
    fn place(&mut self, part: usize, old: f32, mut at: Place, on: Option<usize>, made: &[u32], seed: u64, taken: &mut Taken, items: &mut Vec<Item<'a>>) {
        if items.len() > 150_000 {
            return;
        }
        let form = &self.parts[part];
        let mut rng = self.rng(seed);
        let what = if form.variants > 0 {
            let n = form.variants as usize;
            let aged = form.curl[0] != form.curl[1] || form.hollow[0] != form.hollow[1] || form.old_color.is_some() || form.cuts.is_some_and(|c| c.depth[0] != c.depth[1]);
            let k = if aged { (old * n as f32) as usize } else { (rng.next_f32() * n as f32) as usize }.min(n - 1);
            if !self.models.contains_key(&(part, k)) {
                let x = if aged { (k as f32 + 0.5) / n as f32 } else { 0.5 };
                let mut r = self.rng(self.seed ^ ((part as u64 + 1) << 32) ^ (k as u64 + 77));
                let alone = vec![0u32; self.parts.len()];
                let model = self.model(part, x, &alone, &mut r, 0);
                self.models.insert((part, k), model);
            }
            What::Shared((part, k))
        } else {
            What::Own(Box::new(Solid::new(self, form, old, Some(&at), &mut rng)))
        };
        if std::mem::take(&mut self.planted) {
            // A stem that leans would show one side of its cut foot: it goes in until all of its rim is under the ground.
            let solid = match &what {
                What::Shared(key) => &self.models[key].solid,
                What::Own(s) => s,
            };
            let (way, foot) = (at.turn * solid.frames[0][0], at.point(solid.line[0]));
            let rim = solid.half * solid.wide.first().map_or(1.0, |w| w[1]) * (1.0 + form.lumps[0]) * at.scale;
            let high = foot.y + rim * way.x.hypot(way.z);
            if foot.y < rim && high > 0.0 && way.y > 0.5 {
                at.foot -= way * (high * 1.05 / way.y);
            }
        }
        let shared = matches!(what, What::Shared(_));
        let index = items.len();
        items.push(Item { what, at, on });
        let mut any = false;
        for (gi, g) in form.grows.iter().enumerate() {
            if (g.bake && shared) || (g.ends && any) {
                continue;
            }
            let Some(child) = self.find(&g.part) else { continue };
            let mut rng = self.rng(seed ^ ((gi as u64 + 1) * 0x9E37_79B9));
            let seats = {
                let solid = match &items[index].what {
                    What::Shared(key) => &self.models[key].solid,
                    What::Own(s) => s,
                };
                self.seats(solid, g, made[part].saturating_sub(1), Some(&at), &mut rng)
            };
            let n = seats.len();
            let spots: Vec<Vec3> = if self.parts[child].fit.is_some() { seats.iter().map(|s| at.point(s.at)).collect() } else { Vec::new() };
            for (i, s) in seats.into_iter().enumerate() {
                let tries = if g.clear > 0.0 { 10 } else { 1 };
                for _ in 0..tries {
                    let mut spot = self.stand(g, &s, i, n, Some(&at), &mut rng);
                    if !g.inherit {
                        spot.scale *= self.grown / at.scale;
                    }
                    if g.keep > 0.0 {
                        spot.scale *= self.grown.min(1.0).powf(-g.keep);
                    }
                    let spot = at.then(&spot);
                    let kid = &self.parts[child];
                    let reach = kid.length.max(kid.width) * spot.scale;
                    let middle = if kid.shape == PartShape::Point { spot.foot } else { spot.foot + spot.turn * Vec3::Z * (0.55 * kid.length * spot.scale) };
                    if g.clear > 0.0 {
                        let low = g.arrange != Arrange::Ground && middle.y < 0.3 * reach && (spot.turn * Vec3::Z).y < 0.2;
                        let near = taken.0.get(&child).is_some_and(|l| l.iter().any(|(p, r)| p.distance(middle) < g.clear * 0.5 * (r + reach) && p.distance(at.foot) > 1e-6 && *p != middle));
                        if low || near {
                            continue;
                        }
                    }
                    taken.0.entry(child).or_default().push((middle, reach));
                    let mut now = made.to_vec();
                    now[child] += 1;
                    any = true;
                    let local = |p: &Vec3| (spot.turn.inverse() * (*p - spot.foot) / spot.scale).truncate();
                    self.beside = spots.iter().map(local).filter(|p| p.length() > 0.2 * kid.width && p.length() < 2.5 * kid.width).collect();
                    self.planted = g.arrange == Arrange::Ground && kid.shape == PartShape::Stem;
                    self.place(child, s.old, spot, Some(index), &now, sylva_core::splitmix64(seed ^ ((gi as u64) << 40) ^ (i as u64 + 1)), taken, items);
                    break;
                }
            }
        }
    }

    /// A part that is shared, with what is baked into it.
    fn model(&self, part: usize, old: f32, made: &[u32], rng: &mut LineageRng, deep: u32) -> Model<'a> {
        let form = &self.parts[part];
        let solid = Solid::new(self, form, old, None, rng);
        let mut mesh = [MeshData::default(), MeshData::default(), MeshData::default()];
        mesh[form.material as usize] = solid.mesh(self);
        let mut any = false;
        let mut spine = solid.spine();
        let (end, mut further) = (spine.0[spine.0.len() - 1].0, None::<Spine>);
        let mut now = made.to_vec();
        now[part] += 1;
        for g in form.grows.iter().filter(|g| g.bake) {
            let Some(child) = self.find(&g.part) else { continue };
            if deep > 9 || (g.ends && any) {
                continue;
            }
            let seats = self.seats(&solid, g, now[part] - 1, None, rng);
            let n = seats.len();
            for (i, s) in seats.iter().enumerate() {
                any = true;
                let spot = self.stand(g, s, i, n, None, rng);
                let inner = self.model(child, s.old, &now, rng, deep + 1);
                if n == 1 && spot.foot.distance(end) < 0.1 * spine.length() && further.as_ref().is_none_or(|f| f.length() < inner.spine.length() * spot.scale) {
                    further = Some(Spine(inner.spine.0.iter().map(|(p, r)| (spot.point(*p), r.map(|r| r * spot.scale))).collect()));
                }
                for (m, mut add) in mesh.iter_mut().zip(inner.mesh) {
                    carry_over(&mut add, &spot);
                    m.append(&add);
                }
            }
        }
        spine.0.extend(further.into_iter().flat_map(|f| f.0));
        let all: Vec<Vec3> = mesh.iter().flat_map(|m| m.positions.iter().copied()).collect();
        let mut hull = Vec::new();
        for i in 0..64 {
            let y = 1.0 - (2 * i + 1) as f32 / 64.0;
            let (s, c) = (i as f32 * 2.399_963).sin_cos();
            let d = Vec3::new(c * (1.0 - y * y).sqrt(), y, s * (1.0 - y * y).sqrt());
            hull.extend(all.iter().copied().max_by(|a, b| a.dot(d).total_cmp(&b.dot(d))));
        }
        Model { solid, mesh, hull, spine }
    }

    /// The places at which `g` grows on `solid`, in its own space.
    fn seats(&self, solid: &Solid, g: &GrowthForm, generation: u32, world: Option<&Place>, rng: &mut LineageRng) -> Vec<Seat> {
        let sunk;
        let g = match g.young_from {
            Some(young) if self.age < 1.0 => {
                sunk = GrowthForm { from: mix(young, g.from, self.age), ..g.clone() };
                &sunk
            }
            _ => g,
        };
        // Young plants have fewer generations.
        let last = if g.generations[1] < 99 { ((g.generations[1] + 1) as f32 * (0.25 + 0.75 * self.age)).round().max(1.0) as u32 - 1 } else { 99 };
        let out_of_season = !g.seasons.is_empty() && !g.seasons.contains(&self.season);
        if self.age < g.age || out_of_season || !rng.chance(g.chance) || generation < g.generations[0] || generation > last {
            return Vec::new();
        }
        let range = g.count[(generation as usize).min(g.count.len() - 1)];
        let drawn = if generation == 0 { self.recipe.own(&format!("{}_count", g.part), rng.range(range[0] - 0.49, range[1] + 0.49)) } else { rng.range(range[0] - 0.49, range[1] + 0.49) };
        let fewer = if matches!(g.arrange, Arrange::Along | Arrange::Ground | Arrange::Surface) && drawn > 2.0 { 0.35 + 0.65 * self.age.min(1.3) } else { 1.0 };
        let count = (drawn * fewer).round().max(0.0) as usize;
        let form = solid.form;
        let mut seats = Vec::new();
        let level = g.flat && matches!(g.arrange, Arrange::Along | Arrange::Tip);
        let first = if level { 0.0 } else if matches!(g.arrange, Arrange::Along | Arrange::Tip) && [0.0, 180.0].contains(&g.turn) { FRAC_PI_2 } else { rng.range(0.0, TAU) };
        let turn = g.turn.to_radians();
        let stray = g.jitter;
        let ring = |t: f32, a: f32, old: f32| {
            let (c, dir, side, up) = solid.middle(t);
            let out = side * a.cos() + up * a.sin();
            // Between the skin and the middle, both as drawn.
            let at = match form.shape {
                PartShape::Stem => {
                    let p = solid.point(t, a);
                    p.lerp((p + solid.point(t, a + PI)) * 0.5, g.sink)
                }
                PartShape::Turned => {
                    // The rim may be wavy, so its height counts too.
                    let p = solid.point(solid.up_to(t), a);
                    p - out * ((p - c).dot(out).max(0.0) * g.sink)
                }
                _ => c,
            };
            Seat { at, axis: dir, out, face: up, old }
        };
        let count = if g.arrange == Arrange::Along && g.spacing > 0.0 { (solid.length * (g.to - g.from) / g.spacing).round() as usize + 1 } else { count };
        let share = |i: usize| if count > 1 { i as f32 / (count - 1) as f32 } else { 0.5 };
        // On a surface: the axis is the way out of it.
        let on_skin = |u: f32, a: f32, old: f32| {
            let (p, n, along) = solid.skin(u, a);
            Seat { at: p - n * (g.sink * solid.half), axis: n, out: -along, face: n.cross(along), old }
        };
        match g.arrange {
            Arrange::Along => {
                for i in 0..count {
                    let step = if count > 1 { (g.to - g.from) / (count - 1) as f32 } else { 0.0 };
                    let t = mix(g.from, g.to, share(i)) + rng.signed() * 0.4 * stray * step;
                    seats.push(ring(t.clamp(0.0, 1.0), first + i as f32 * turn + rng.signed() * if level { 0.0 } else { 0.3 * stray }, 1.0 - share(i)));
                }
            }
            Arrange::Tip => {
                for i in 0..count {
                    let (c, dir, side, up) = solid.middle(1.0);
                    let a = first + i as f32 * if count > 1 && g.turn > 130.0 && g.turn < 140.0 { TAU / count as f32 } else { turn } + rng.signed() * if level { 0.0 } else { 0.3 * stray };
                    // A single one goes on with the same side up.
                    let out = if count == 1 && !g.flat { -up } else { side * a.cos() + up * a.sin() };
                    seats.push(Seat { at: c - dir * (g.sink * solid.half), axis: dir, out, face: up, old: if count == 1 { solid.old } else { rng.next_f32() } });
                }
            }
            Arrange::Whorl => {
                let rows = g.rows.max(1);
                let (count, first) = if range[1] < 1.0 { (solid.lobes as usize, (0.5 * TAU - solid.phase[0]) / solid.lobes.max(1) as f32) } else { (count, first) };
                for r in 0..rows {
                    let q = if rows > 1 { r as f32 / (rows - 1) as f32 } else { 0.0 };
                    for i in 0..count {
                        let a = first + (i as f32 + 0.5 * (r % 2) as f32 + rng.signed() * 0.25 * stray) * TAU / count as f32;
                        seats.push(ring(mix(g.from, g.to, q), a, 1.0 - q));
                    }
                }
            }
            Arrange::Rim => {
                // Shares of the way from the tip (0) down either side to `from`.
                let n = count.max(if g.spacing > 0.0 { (2.4 * solid.length * (1.0 - g.from) / g.spacing) as usize } else { 0 });
                for i in 0..n {
                    let q = 2.0 * (i as f32 + 0.5 + rng.signed() * 0.4 * stray) / n as f32 - 1.0;
                    let u = solid.up_to(1.0 - q.abs() * (1.0 - g.from));
                    seats.push(on_skin(u.min(0.985), if q < 0.0 { PI } else { 0.0 }, rng.next_f32()));
                }
            }
            Arrange::Faces => {
                let step = g.spacing.max(1e-4);
                let rows = (solid.length * (g.to - g.from) / (step * 0.75)) as usize;
                for r in 0..=rows {
                    let z = g.from + (g.to - g.from) * r as f32 / rows.max(1) as f32;
                    let u = solid.up_to(z);
                    let half = solid.radius_at(z);
                    let n = (half * 0.9 / step) as i32;
                    for k in -n - 1..=n {
                        let x = (k as f32 + 0.5 * (r % 2) as f32 + rng.signed() * 0.12) * step / half.max(1e-5);
                        if x.abs() < 0.9 {
                            seats.push(on_skin(u, x.acos(), 1.0 - z));
                            seats.push(on_skin(u, -x.acos(), 1.0 - z));
                        }
                    }
                }
            }
            Arrange::Crests => {
                let (a0, a1) = (solid.up_to(g.from), solid.up_to(g.to));
                let way: f32 = (0..40).map(|i| solid.sweep(mix(a0, a1, i as f32 / 40.0), 0.0, true).0.distance(solid.sweep(mix(a0, a1, (i + 1) as f32 / 40.0), 0.0, true).0)).sum();
                let n = (way / g.spacing.max(1e-4)) as usize;
                for k in 0..solid.ribs {
                    let a = (k as f32 + 0.5) * TAU / solid.ribs as f32;
                    for i in 0..n {
                        let q = (i as f32 + 0.5 + rng.signed() * 0.15 * stray) / n as f32;
                        seats.push(on_skin(mix(a0, a1, q), a, 1.0 - q));
                    }
                }
            }
            Arrange::Margins => {
                let n = (solid.length * (g.to - g.from) / g.spacing.max(1e-4)) as usize;
                for i in 0..n {
                    let t = g.from + (g.to - g.from) * (i as f32 + 0.5 + rng.signed() * 0.3 * stray) / n as f32;
                    for a in [0.0, PI] {
                        let (_, dir, _, _) = solid.middle(t);
                        let p = solid.point(t, a);
                        let out = (p - solid.middle(t).0).normalize_or(Vec3::X);
                        let out = (out - dir * out.dot(dir)).normalize_or(Vec3::X);
                        seats.push(Seat { at: p - out * (g.sink * solid.half), axis: out, out: -dir, face: solid.middle(t).3, old: 1.0 - t });
                    }
                }
            }
            Arrange::Surface => {
                // Equal areas along the outline, and a spiral round it.
                const N: usize = 80;
                let mut area = vec![0.0f32];
                let place = |i: f32| mix(g.from, g.to, i / N as f32).clamp(0.002, 0.998);
                for i in 0..N {
                    let (r, z) = solid.profile(place(i as f32));
                    let (r1, z1) = solid.profile(place(i as f32 + 1.0));
                    let long = Vec2::new((r1 - r) * solid.half, (z1 - z) * solid.length).length();
                    area.push(area[i] + long * (r + r1) * 0.5 * solid.half * TAU * (0.5 + 0.5 * form.flat));
                }
                let n = if g.spacing > 0.0 { (area[N] / (g.spacing * g.spacing)) as usize } else { count }.min(60_000);
                for i in 0..n {
                    let want = (i as f32 + 0.5) / n as f32 * area[N];
                    let k = area.partition_point(|a| *a < want).clamp(1, N);
                    let f = (want - area[k - 1]) / (area[k] - area[k - 1]).max(1e-12);
                    let u = place((k - 1) as f32 + f);
                    let a = i as f32 * 2.399_963 + rng.signed() * stray * 0.5 * (n as f32).sqrt().recip() * 3.0;
                    let mut s = on_skin(u, a, rng.next_f32());
                    let up = world.map_or(s.axis.z, |w| (w.turn * s.axis).y);
                    if up < g.facing {
                        continue;
                    }
                    let round = Quat::from_axis_angle(s.axis, rng.range(0.0, TAU) * stray.min(1.0));
                    s.out = round * s.out;
                    seats.push(s);
                }
            }
            Arrange::Ground => {
                for i in 0..count {
                    let q = ((i as f32 + 0.5) / count as f32).sqrt();
                    let a = first + i as f32 * 2.399_963 + rng.signed() * 0.6 * stray;
                    let far = mix(g.reach[0], g.reach[1], (q + rng.signed() * 0.25 * stray / (count as f32).sqrt()).clamp(0.0, 1.0));
                    let out = Vec3::new(a.cos(), a.sin(), 0.0);
                    seats.push(Seat { at: out * far, axis: Vec3::Z, out, face: Vec3::Z, old: q });
                }
            }
        }
        if g.bare > 0.0 {
            let lost = mix(0.22, 0.78, g.bare);
            let s = self.seed as u32;
            seats.retain(|p| {
                let q = world.map_or(p.at, |w| w.point(p.at)) / g.patch.max(1e-4);
                0.7 * value3(q.x, q.y, q.z, s) + 0.3 * value3(q.x * 3.1, q.y * 3.1, q.z * 3.1, s + 9) > lost
            });
        }
        seats
    }

    /// How a part stands on its seat.
    fn stand(&self, g: &GrowthForm, s: &Seat, i: usize, n: usize, world: Option<&Place>, rng: &mut LineageRng) -> Place {
        let x = s.old.powf(g.ease);
        let lean = mix(g.lean[0], g.lean[1], x).to_radians() + rng.signed() * g.jitter * 0.22;
        let (mut way, mut up) = (s.axis * lean.cos() + s.out * lean.sin(), s.axis * lean.sin() - s.out * lean.cos());
        if g.flat {
            up = s.face;
        }
        let turn = world.map_or(Quat::from_rotation_x(-FRAC_PI_2), |w| w.turn);
        let sky = turn.inverse() * Vec3::Y;
        if let Some(rise) = g.rise {
            let from = turn * s.axis;
            let mut az = if g.arrange == Arrange::Tip && Vec2::new(from.x, from.z).length() > 0.3 {
                from.z.atan2(from.x) + (i as f32 - 0.5 * (n as f32 - 1.0)) * g.turn.to_radians()
            } else {
                let o = turn * s.out;
                o.z.atan2(o.x)
            };
            if g.compass > 0 {
                let step = TAU / g.compass as f32;
                // A pair often stands halfway between two bearings, and must not end up on the same one.
                az = (az / step - 0.01).round() * step;
            }
            let r = rng.range(rise[0], rise[1]).to_radians();
            let flat = Vec3::new(az.cos(), 0.0, az.sin());
            way = turn.inverse() * (flat * r.cos() + Vec3::Y * r.sin());
            up = turn.inverse() * (Vec3::Y * r.cos() - flat * r.sin());
        }
        if g.upright > 0.0 {
            let to = way.lerp(sky, g.upright).normalize_or(sky);
            let q = Quat::from_rotation_arc(way.normalize_or(sky), to);
            (way, up) = (q * way, q * up);
        }
        let way = way.normalize_or(Vec3::Z);
        let up = (up - way * up.dot(way)).normalize_or(way.any_orthonormal_vector());
        let roll = rng.range(g.roll[0], g.roll[1]).to_radians() * if rng.chance(0.5) { 1.0 } else { -1.0 };
        let turn = Quat::from_mat3(&Mat3::from_cols(up.cross(way), up, way)) * Quat::from_rotation_z(roll);
        let scale = mix(g.size[0], g.size[1], s.old) * g.shrink * (1.0 + rng.signed() * 0.18 * g.jitter);
        // In metres on a grown plant, and less on a young one, like every other length.
        let foot = s.at + s.axis * (rng.range(g.raise[0], g.raise[1]) * world.map_or(1.0, |w| self.grown / w.scale));
        Place { foot, turn: turn.normalize(), scale }
    }
}

/// One part's own shape, in its own space: foot at the origin, growing along +Z, upper side toward +Y.
struct Solid<'a> {
    form: &'a PartForm,
    recipe: &'a SpeciesRecipe,
    length: f32,
    half: f32,
    old: f32,
    line: Vec<Vec3>,
    /// Along, to the side, up.
    frames: Vec<[Vec3; 3]>,
    /// Way along the outline, and distance from the axis or height, as shares.
    wide: Vec<[f32; 2]>,
    tall: Vec<[f32; 2]>,
    /// Shares of the length at which a segment ends.
    joints: Vec<f32>,
    ribs: u32,
    lobes: u32,
    phase: [f32; 4],
    beside: Vec<Vec2>,
    seed: u32,
    /// Colour of the season against the summer's.
    turned: Vec3,
    /// The surface as it is drawn. Parts stand on this one.
    drawn: Option<Skin>,
}

/// Loops of points round a closed part, the loop `r` at `rows[r]` along the outline and its point `s` at `angles[s]` round it.
struct Skin {
    rows: Vec<f32>,
    angles: Vec<f32>,
    /// Loop after loop, with how deep in a valley each point lies.
    points: Vec<(Vec3, f32)>,
    ends: [Vec3; 2],
}

impl Skin {
    /// The place at `u` and `a` on the flat faces that `shell` makes of these points.
    fn at(&self, u: f32, a: f32) -> Vec3 {
        let (a, sides, last) = (a.rem_euclid(TAU), self.angles.len(), self.rows.len() - 1);
        let s = self.angles.partition_point(|x| *x <= a).max(1) - 1;
        let next = if s + 1 < sides { self.angles[s + 1] } else { TAU };
        let g = ((a - self.angles[s]) / (next - self.angles[s]).max(1e-6)).clamp(0.0, 1.0);
        let point = |r: usize, k: usize| self.points[r * sides + (s + k) % sides].0;
        if u <= self.rows[0] {
            return self.ends[0].lerp(point(0, 0).lerp(point(0, 1), g), (u / self.rows[0].max(1e-6)).clamp(0.0, 1.0));
        }
        if u >= self.rows[last] {
            return point(last, 0).lerp(point(last, 1), g).lerp(self.ends[1], ((u - self.rows[last]) / (1.0 - self.rows[last]).max(1e-6)).clamp(0.0, 1.0));
        }
        let r = self.rows.partition_point(|x| *x <= u).clamp(1, last) - 1;
        let f = (u - self.rows[r]) / (self.rows[r + 1] - self.rows[r]).max(1e-6);
        let [p, q, x, y] = [point(r, 0), point(r, 1), point(r + 1, 1), point(r + 1, 0)];
        if g >= f { p + (q - p) * g + (x - q) * f } else { p + (y - p) * f + (x - y) * g }
    }
}

impl<'a> Solid<'a> {
    fn new(b: &Builder<'a>, form: &'a PartForm, old: f32, world: Option<&Place>, rng: &mut LineageRng) -> Self {
        let own = |what: &str, usual: f32| b.recipe.own(&format!("{}_{what}", form.name), usual);
        let mut length = own("length", form.length) * (1.0 + 0.16 * form.uneven * rng.signed());
        if form.stretch {
            length *= b.stretch;
        }
        let half = 0.5 * own("width", form.width) * (1.0 + 0.10 * form.uneven * rng.signed());
        let mut phase: [f32; 4] = std::array::from_fn(|_| rng.range(0.0, TAU));
        let draw = |r: [f32; 2], rng: &mut LineageRng| rng.range(r[0] - 0.49, r[1] + 0.49).round().max(0.0) as u32;
        let ribs = form.ribs.map_or(0, |r| b.recipe.own("rib_count", draw(r.count, rng) as f32).round() as u32);
        let lobes = form.lobes.map_or(0, |l| draw(l.count, rng));
        // Gaps lie between the ribs; a single one is turned toward the bearer.
        let lobes = if let (Some(l), Some(r)) = (form.lobes, form.ribs) && l.count == r.count {
            phase[0] = 0.0;
            ribs
        } else {
            lobes
        };
        if lobes == 1 {
            phase[0] = -FRAC_PI_2;
        }
        let summer = Vec3::from_array(b.recipe.foliage.summer_color).max(Vec3::splat(0.02));
        let turned = if form.material == PartMaterial::Leaf { b.recipe.foliage.color_for_season(b.season).max(Vec3::splat(0.02)) / summer } else { Vec3::ONE };

        let (mut line, mut frames) = (vec![Vec3::ZERO], vec![[Vec3::Z, Vec3::X, Vec3::Y]]);
        if let Some(c) = form.coil {
            let turns = rng.range(c.turns[0], c.turns[1]);
            let steps = (turns * if b.draft { 9.0 } else { 20.0 }) as usize;
            let bound = 1.0 - c.free;
            let place = |t: f32| {
                let q = t.min(bound) / bound;
                let (a, r) = (q * turns * TAU + phase[0], 0.5 * mix(c.width[0], c.width[1], q) * smooth(q * 12.0));
                let out = Vec3::new(a.cos(), a.sin(), 0.0);
                let past = (t - bound).max(0.0) / c.free.max(1e-4);
                let on = Vec3::new(-a.sin(), a.cos(), 0.0) * (past * 0.9) + out * (past * past * 0.8) - Vec3::Z * (0.25 * past * past);
                (out * r + Vec3::Z * (length * q) + on * (0.5 * c.width[1]), out)
            };
            line.clear();
            frames.clear();
            for i in 0..=steps {
                let t = i as f32 / steps as f32;
                let (p, out) = place(t);
                let e = 0.2 / steps as f32;
                let dir = (place((t + e).min(1.0)).0 - place((t - e).max(0.0)).0).normalize_or(Vec3::Z);
                let up = (out - dir * out.dot(dir)).normalize_or(Vec3::Y);
                line.push(p);
                frames.push([dir, up.cross(dir), up]);
            }
        } else {
            let steps = form.rings.clamp(8, 160) as usize;
            let bend = (mix(form.curl[0], form.curl[1], old) * (1.0 + 0.3 * form.uneven * rng.signed())).to_radians();
            let span = (form.curl_at[1] - form.curl_at[0]).max(1e-3);
            let crook = form.wiggle.to_radians();
            let [mut dir, mut side, mut up] = frames[0];
            let mut p = Vec3::ZERO;
            for i in 0..steps {
                let (t0, t1) = (i as f32 / steps as f32, (i + 1) as f32 / steps as f32);
                let part = (t1.min(form.curl_at[1]) - t0.max(form.curl_at[0])).max(0.0) / span;
                let wave = |a: f32, b: f32| ((t0 * 1.3 * TAU + a).sin() + 0.7 * (t0 * 2.6 * TAU + b).sin()) * crook * 5.0 / steps as f32;
                let mut q = Quat::from_axis_angle(side, -bend * part + wave(phase[0], phase[1])) * Quat::from_axis_angle(up, wave(phase[2], phase[3]));
                if let Some(w) = world
                    && form.seek != 0.0
                {
                    let sky = w.turn.inverse() * Vec3::Y * form.seek.signum();
                    let to = (dir + sky * (3.0 * form.seek.abs() / steps as f32)).normalize_or(dir);
                    q = Quat::from_rotation_arc(dir, to) * q;
                }
                (dir, side, up) = ((q * dir).normalize(), (q * side).normalize(), (q * up).normalize());
                p += dir * (length / steps as f32);
                line.push(p);
                frames.push([dir, side, up]);
            }
            if let (Some(l), Some(w)) = (form.level, world) {
                let tip = w.point(p);
                let tall = b.recipe.growth.height * b.grown;
                let out = (Vec2::new(tip.x, tip.z).length() / (b.recipe.growth.crown_radius * b.grown).max(1e-3)).min(1.2);
                let goal = tall * mix(l[0], l[1], out * out) * (1.0 + 0.06 * form.uneven * rng.signed());
                let k = ((goal - w.foot.y) / (tip.y - w.foot.y).max(0.05 * length * w.scale)).clamp(0.25, 4.0);
                line.iter_mut().for_each(|p| *p *= k);
                length *= k;
            }
        }

        // The way along the outline.
        let (mut wide, mut tall) = (form.outline.clone(), Vec::new());
        if form.shape == PartShape::Turned && form.profile.len() > 1 {
            let mut run = vec![0.0f32];
            for w in form.profile.windows(2) {
                let d = Vec2::new((w[1][0] - w[0][0]) * half, (w[1][1] - w[0][1]) * length).length();
                run.push(run[run.len() - 1] + d.max(1e-6));
            }
            let all = run[run.len() - 1];
            wide = run.iter().zip(&form.profile).map(|(s, p)| [s / all, p[0]]).collect();
            tall = run.iter().zip(&form.profile).map(|(s, p)| [s / all, p[1]]).collect();
        }
        let mut joints = Vec::new();
        if let Some(j) = form.joints {
            let mut at = 0.0;
            while at < length && joints.len() < 400 {
                at += rng.range(j.every[0], j.every[1]);
                joints.push(at / length);
            }
        }
        let beside = if form.fit.is_some() { b.beside.clone() } else { Vec::new() };
        let mut solid = Self { form, recipe: b.recipe, length, half, old, line, frames, wide, tall, joints, ribs, lobes, phase, beside, seed: rng.next_u64() as u32 >> 4, turned, drawn: None };
        solid.drawn = matches!(form.shape, PartShape::Stem | PartShape::Turned | PartShape::Blade).then(|| solid.loops(b.draft));
        solid
    }

    /// Moves the rows of a turned part so that one lies on every corner of its outline. A corner between two rows would be cut
    /// off, and a thin rim would lose its edge altogether.
    fn meet_corners(&self, rows: &mut [f32]) {
        let last = rows.len() - 1;
        let at = |i: usize| Vec2::new(self.wide[i][1] * self.half, self.tall[i][1] * self.length);
        let corners = (1..self.tall.len().max(1) - 1).filter(|&i| {
            let (a, b) = ((at(i) - at(i - 1)).normalize_or_zero(), (at(i + 1) - at(i)).normalize_or_zero());
            a.dot(b) < 0.82
        });
        // Rows that stay in place, and where they come from.
        let mut fixed = vec![(0, rows[0])];
        for i in corners {
            let u = self.wide[i][0];
            let near = rows.partition_point(|r| *r < u).clamp(1, last);
            let near = if u - rows[near - 1] < rows[near] - u { near - 1 } else { near };
            let (k, before) = fixed[fixed.len() - 1];
            let near = near.max(k + 1);
            if near < last && u > before && u < rows[last] {
                fixed.push((near, u));
            }
        }
        fixed.push((last, rows[last]));
        let old = rows.to_vec();
        for w in fixed.windows(2) {
            let ((a, from), (b, to)) = (w[0], w[1]);
            for k in a..=b {
                rows[k] = mix(from, to, (old[k] - old[a]) / (old[b] - old[a]).max(1e-9));
            }
        }
    }

    /// The points between which the part is drawn.
    fn loops(&self, draft: bool) -> Skin {
        let form = self.form;
        let few = if draft { 0.5 } else { 1.0 };
        let mut sides = ((form.sides as f32 * few) as usize).max(3);
        if self.ribs > 0 {
            // Crests and valleys lie on edges of the mesh.
            let per = (sides / self.ribs as usize).max(if form.ribs.is_some_and(|r| r.sharp < 0.7) { 6 } else { 4 });
            sides = per * self.ribs as usize;
        }
        let (turned, blade) = (!self.tall.is_empty(), form.shape == PartShape::Blade);
        let mut rings = ((form.rings as f32 * few) as usize).max(if blade || turned { 6 } else { 2 });
        if form.coil.is_some() {
            rings = self.line.len();
        }
        rings = rings.max(self.joints.len() * 5);
        let row = |i: usize| {
            let q = i as f32 / (rings - 1) as f32;
            if blade {
                1.0 - (1.0 - q).powf(1.5)
            } else if turned {
                mix(0.35 / rings as f32, 1.0 - 0.35 / rings as f32, q)
            } else {
                q
            }
        };
        let angle = |s: usize| {
            let Some([open, _]) = form.notch else { return s as f32 * TAU / sides as f32 };
            let w = open.to_radians() * 0.5;
            if s == 0 { 0.0 } else { w + (TAU - 2.0 * w) * (s - 1) as f32 / (sides - 2) as f32 }
        };
        let (mut rows, angles): (Vec<f32>, Vec<f32>) = ((0..rings).map(row).collect(), (0..sides).map(angle).collect());
        self.meet_corners(&mut rows);
        let all = || rows.iter().flat_map(|&u| angles.iter().map(move |&a| (u, a)));
        let mut points: Vec<(Vec3, f32)> = all().map(|(u, a)| if blade { (self.leaf_point(u, a), 0.0) } else { self.sweep(u, a, true) }).collect();
        if form.shape == PartShape::Stem {
            // Where it bends more tightly than it is thick. The outline of a turned part may fold back on purpose.
            let middle: Vec<Vec3> = rows.iter().map(|&u| self.middle(u).0).collect();
            let mut only: Vec<Vec3> = points.iter().map(|p| p.0).collect();
            uncross(&mut only, &middle);
            points.iter_mut().zip(only).for_each(|(p, q)| p.0 = q);
        }
        let ends = if turned {
            [self.middle(self.profile(0.0).1).0, self.middle(self.profile(1.0).1).0]
        } else {
            let (a, b) = (self.middle(0.0), self.middle(1.0));
            let blunt = curve(&self.wide, 1.0) * self.half;
            [a.0, b.0 + b.1 * (blunt * 0.25)]
        };
        let rough = !blade && (self.ribs > 0 || form.lumps[0] != 0.0 || form.furrows[0] != 0.0 || form.ragged != 0.0);
        let plain: Vec<Vec3> = if rough { all().map(|(u, a)| self.sweep(u, a, false).0).collect() } else { Vec::new() };
        let mut skin = Skin { rows, angles, points, ends };
        if rough {
            let mut only: Vec<Vec3> = skin.points.iter().map(|p| p.0).collect();
            unfold(&mut only, &plain, skin.angles.len(), skin.ends, [0.6, 0.08]);
            skin.points.iter_mut().zip(only).for_each(|(p, q)| p.0 = q);
        }
        skin
    }

    /// Distance from the axis and height, as shares, at `u` of the way along the outline.
    fn profile(&self, u: f32) -> (f32, f32) {
        if self.tall.is_empty() { (curve(&self.wide, u), u) } else { (curve(&self.wide, u).max(0.0), curve(&self.tall, u)) }
    }

    /// The way along the outline at which its outside first reaches the height `z`.
    fn up_to(&self, z: f32) -> f32 {
        if self.tall.is_empty() {
            return z.clamp(0.0, 1.0);
        }
        let (mut best, mut far) = (0.0, f32::MAX);
        for i in 0..=200 {
            let u = i as f32 / 200.0;
            let d = (self.profile(u).1 - z).abs();
            if d < far - 1e-4 {
                (best, far) = (u, d);
            }
        }
        best
    }

    /// Distance from the axis at the height `z`.
    fn radius_at(&self, z: f32) -> f32 {
        self.profile(self.up_to(z)).0 * self.half
    }

    /// The axis at `t`: place, along, to the side, up. Goes on straight beyond the ends.
    fn middle(&self, t: f32) -> (Vec3, Vec3, Vec3, Vec3) {
        let n = self.line.len() - 1;
        let x = t.clamp(0.0, 1.0) * n as f32;
        let i = (x as usize).min(n - 1);
        let f = x - i as f32;
        let (a, b) = (self.frames[i], self.frames[i + 1]);
        let [d, s, _] = std::array::from_fn(|k| a[k].lerp(b[k], f).normalize_or(a[k]));
        let s = (s - d * s.dot(d)).normalize_or(d.any_orthonormal_vector());
        let past = (t - t.clamp(0.0, 1.0)) * self.length;
        (self.line[i].lerp(self.line[i + 1], f) + d * past, d, s, d.cross(s))
    }

    /// Radius at `t` of a round rod that bends as easily as this does the easier way, and half its width.
    fn build(&self, t: f32) -> [f32; 2] {
        if self.form.shape == PartShape::Paddle {
            // Its midrib carries it.
            return [(self.form.thickness[0][1] * self.half).max(0.001) * (1.0 - 0.85 * t), curve(&self.form.outline, t).max(0.0) * self.half];
        }
        let [a, b] = [0.0, FRAC_PI_2].map(|a| 0.5 * self.point(t, a).distance(self.point(t, a + PI)));
        [(a.max(b) * a.min(b).powi(3)).powf(0.25), a.max(b)]
    }

    fn spine(&self) -> Spine {
        let n = self.line.len() - 1;
        let mut out: Vec<_> = (0..=n).map(|i| (self.line[i], self.build(i as f32 / n as f32))).collect();
        // The skin closes to a point at its ends, but what sits there has more to hold on to.
        let least = 0.3 * out.iter().map(|p| p.1[0]).fold(0.0, f32::max);
        // Green parts bend about ten times as easily as the wood that the wind reckons with, which is what half the radius does.
        let soft = if self.form.material == PartMaterial::Bark { 1.0 } else { 0.55 };
        out.iter_mut().for_each(|p| p.1[0] = p.1[0].max(least) * soft);
        Spine(out)
    }

    /// How far a place is from the part's surface, about.
    fn off(&self, p: Vec3) -> f32 {
        match self.form.shape {
            PartShape::Turned => {
                let z = (p.z / self.length).clamp(0.0, 1.0);
                let r = self.wide.iter().map(|w| w[1]).fold(0.0, f32::max) * self.half;
                Vec2::new((p.truncate().length() - r).max(0.0), p.z - z * self.length).length()
            }
            PartShape::Point => p.length(),
            _ => {
                let (t, d) = along_line(&self.line, p);
                (d - self.build(t)[1]).max(0.0)
            }
        }
    }

    /// How often a texture repeats along the part.
    fn stretched(&self) -> f32 {
        match self.form.material {
            PartMaterial::Bark => self.length / self.form.tile,
            _ => 1.0,
        }
    }

    /// The surface as drawn at `u` along the outline and `a` round the axis: 0 is to the right, a quarter turn is up.
    fn point(&self, u: f32, a: f32) -> Vec3 {
        self.drawn.as_ref().map_or_else(|| self.round_point(u, a), |s| s.at(u, a))
    }

    /// The same on the round shape that the drawn one follows.
    fn round_point(&self, u: f32, a: f32) -> Vec3 {
        if self.form.shape == PartShape::Blade { self.leaf_point(u, a) } else { self.sweep(u, a, true).0 }
    }

    /// The same, the way out of it, and the way along it.
    fn skin(&self, u: f32, a: f32) -> (Vec3, Vec3, Vec3) {
        let (e, da) = (0.004, 0.02);
        let p = self.point(u, a);
        let along = (self.round_point((u + e).min(1.0), a) - self.round_point((u - e).max(0.0), a)).normalize_or(Vec3::Z);
        let round = (self.round_point(u, a + da) - self.round_point(u, a - da)).normalize_or(Vec3::X);
        (p, round.cross(along).normalize_or(Vec3::Y), along)
    }

    /// The surface of a stem or a turned part, and how deep in a valley it lies. Without `relief` it has no ribs, lumps,
    /// furrows or ragged end.
    fn sweep(&self, u: f32, a: f32, relief: bool) -> (Vec3, f32) {
        let form = self.form;
        let (r0, z) = self.profile(u);
        let turned = !self.tall.is_empty();
        // The way out of the outline, seen in the plane through the axis.
        let (nr, nz) = if turned {
            let ((r1, z1), (r2, z2)) = (self.profile((u - 0.01).max(0.0)), self.profile((u + 0.01).min(1.0)));
            let n = Vec2::new((z2 - z1) * self.length, -(r2 - r1) * self.half).normalize_or(Vec2::X);
            (n.x, n.y)
        } else {
            (1.0, 0.0)
        };
        let (mut r, mut lift, mut deep) = (r0 * self.half, 0.0f32, 0.0f32);
        let solid = if turned { (r0 * 2.0).min(1.0) } else { r0 };
        if let Some(j) = form.joints {
            let i = self.joints.partition_point(|x| *x < z);
            let before = if i == 0 { 0.0 } else { self.joints[i - 1] };
            let next = self.joints.get(i).copied().unwrap_or(1.5);
            let gap = (next - before).max(1e-4);
            let d = (if i == 0 { f32::MAX } else { z - before }).min(next - z) / (gap * j.wide * 0.5);
            let pinch = 1.0 - smooth(d);
            r *= 1.0 - j.depth * pinch;
            deep = deep.max(pinch * j.depth.signum() * 0.6);
        }
        let rim = smooth((r0 - 0.25) / 0.75);
        if let Some(gap) = form.fit {
            // Rounded corners: the walls of the cell count together where two of them are near.
            let way = Vec2::from_angle(a);
            let near: f32 = self.beside.iter().map(|n| (way.dot(*n) / (0.5 * n.length() * (n.length() - gap)).max(1e-6)).max(0.0).powi(14)).sum();
            let wall = (near + self.half.recip().powi(14)).powf(-1.0 / 14.0);
            r *= wall / self.half;
        }
        if let Some(l) = form.lobes
            && self.lobes > 0
        {
            let x = a * self.lobes as f32 / TAU + self.phase[0] / TAU;
            let k = (x.round() as i32).rem_euclid(self.lobes as i32);
            let off = (x - x.round()).abs() * 2.0;
            let cut = 1.0 - smooth(off / l.gap.max(1e-3));
            let own = 0.75 + 0.5 * value3(k as f32 * 1.7 + 0.3, 0.5, 0.5, self.seed);
            // A gap never reaches the axis, where the skin would have no width, and is nowhere wider than at its end, or the skin
            // would double back.
            let left = |rim: f32| (1.0 - l.depth * own * cut * rim).max(0.12);
            r = (r * left(rim)).min(self.half * left(1.0));
            lift += l.lift * 2.0 * self.half * rim * rim * smooth(off) * own;
        }
        if form.wave[1] != 0.0 {
            let n = form.wave[0].round();
            let w = (n * a + self.phase[1]).sin() + 0.5 * ((n * 1.6).round() * a + self.phase[2]).sin();
            lift += form.wave[1] * 2.0 * self.half * r0 * r0 * w;
        }
        if let Some([open, depth]) = form.notch {
            let off = ((a + PI).rem_euclid(TAU) - PI).abs();
            if off < open.to_radians() * 0.5 * 0.99 {
                r *= 1.0 - depth;
            }
        }
        if let Some(rib) = form.ribs
            && relief
            && self.ribs > 0
        {
            let q = (a * self.ribs as f32 / TAU).rem_euclid(1.0);
            let x = (2.0 * q - 1.0).abs();
            let mut high = (1.0 - x).max(0.0).powf(rib.sharp);
            if u > rib.fork - 0.08 {
                high *= 1.0 - 0.9 * smooth((u - rib.fork + 0.08) / 0.16) * (-((q - 0.5) / 0.09).powi(2)).exp();
            }
            let on = |d: f32| smooth(d / 0.05 + 0.02);
            let shown = if rib.from <= 0.0 { 1.0 } else { on(u - rib.from) } * if rib.to >= 1.0 { 1.0 } else { on(rib.to - u) };
            let d = rib.depth * shown * (1.0 - high);
            deep = deep.max(shown * (1.0 - high));
            if turned {
                // No deeper than the axis.
                let d = (d * self.half * solid).min(0.92 * r / nr.abs().max(0.05));
                r -= d * nr;
                lift -= d * nz;
            } else {
                r *= 1.0 - d;
            }
        }
        if relief && form.lumps[0] != 0.0 {
            let k = form.lumps[1] / TAU * 2.0;
            let h = z * self.length / self.half.max(1e-4) * k;
            let v = value3(a.cos() * k * r0 + 9.0, a.sin() * k * r0 + 9.0, h + 9.0, self.seed) * 2.0 - 1.0;
            let d = form.lumps[0] * 2.0 * self.half * solid * v;
            deep = deep.max(-v * 0.8);
            r += d * nr;
            lift += d * nz;
        }
        if relief && form.furrows[0] != 0.0 {
            let h = z * self.length;
            let b = &self.recipe.bark;
            let v = bark_cyl_displacement(a + form.furrows[1].to_radians() * h, h * 2.2, b.displacement_freq, b.style, self.seed % 997);
            r += form.furrows[0] * v * solid;
            deep = deep.max((-v * 0.6).clamp(0.0, 1.0));
        }
        if relief && form.ragged != 0.0 {
            let end = smooth((z - 0.93) / 0.07);
            let s = value3(a.cos() * 2.4 + 5.0, a.sin() * 2.4 + 5.0, 0.5, self.seed) * 0.6 + (value3(a.cos() * 9.0 + 20.0, a.sin() * 9.0 + 20.0, 0.5, self.seed + 3)).powi(2) * 0.8;
            lift += form.ragged * 2.0 * self.half * end * (s - 0.35);
        }
        let (c, dir, side, up) = self.middle(z);
        let r = r.max(1e-5);
        let flat = form.foot_flat.map_or(form.flat, |f| mix(f, form.flat, smooth(z / 0.22)));
        (c + side * (r * a.cos()) + up * (r * a.sin() * flat) + dir * lift, deep.clamp(0.0, 1.0))
    }

    /// A thick leaf whose cross-section closes like a gutter.
    fn leaf_point(&self, t: f32, a: f32) -> Vec3 {
        let (c, _, side, up) = self.middle(t);
        let wide = (curve(&self.form.outline, t) * 2.0 * self.half).max(1e-4);
        let thick = (curve(&self.form.thickness, t) * 2.0 * self.half).min(wide * 1.1);
        let span = mix(self.form.hollow[0], self.form.hollow[1], self.old);
        let span = self.form.foot_hollow.map_or(span, |f| mix(f, span, smooth(t / 0.4))).to_radians().max(0.02);
        let across = a.cos();
        let round = wide / span;
        let phi = across * 0.5 * span;
        let normal = up * phi.cos() - side * phi.sin();
        let body = a.sin().abs().powf(0.85);
        let off = if a.sin() > 0.0 { (0.34 * thick * body).min(0.8 * round) } else { -0.66 * thick * body };
        let wave = self.form.wave[1] * wide * across.abs().powi(3) * (self.form.wave[0] * t * TAU + self.phase[1] + if across > 0.0 { 1.4 } else { 0.0 }).sin();
        c + side * (round * phi.sin()) + up * (round * (1.0 - phi.cos()) + wave) + normal * off
    }

    /// `edge`: 1 at the margin. `under`: on the lower or inner side. `deep`: 1 in a valley.
    fn paint(&self, t: f32, edge: f32, under: f32, deep: f32, p: Vec3) -> Vec3 {
        let f = self.form;
        let v = Vec3::from_array;
        let mut c = f.old_color.map_or(v(f.color), |o| v(f.color).lerp(v(o), self.old));
        let q = p / (2.0 * self.half).max(1e-5);
        let grain = value3(q.x * 3.0 + 7.0, q.y * 3.0 + 7.0, q.z * 3.0 + 7.0, self.seed) - 0.5;
        if let Some(b) = f.bands {
            let shift = (value3(q.x * 2.3 + 3.0, q.y * 2.3 + 3.0, q.z * 0.9 + 3.0, self.seed + 1) - 0.5) * 1.6 * b.uneven;
            let x = (t * b.count + shift).rem_euclid(1.0);
            let on = smooth((b.wide * 0.5 - (x - 0.5).abs()) / 0.10 + 0.5);
            c = c.lerp(v(b.color), on * (1.0 - b.fade * smooth(self.old * 2.0 - 0.6)) * (1.0 - b.uneven * (0.35 + grain)).clamp(0.0, 1.0));
        }
        if let Some(u) = f.under_color {
            c = c.lerp(v(u), under);
        }
        if let Some(e) = f.edge_color {
            c = c.lerp(v(e), smooth((edge - 1.0 + f.edge) / f.edge.max(1e-3)));
        }
        if let Some(x) = f.foot_color {
            c = v(x).lerp(c, smooth(t / f.foot_to.max(1e-3)));
        }
        if let Some(x) = f.tip_color {
            c = c.lerp(v(x), smooth((t - f.tip_from) / (1.0 - f.tip_from).max(1e-3) * 1.4));
        }
        if let Some(x) = f.valley_color {
            c = c.lerp(v(x), smooth(deep * 1.3));
        }
        c * self.turned * (1.0 + f.mottle * 1.6 * grain)
    }

    fn mesh(&self, b: &Builder) -> MeshData {
        let mut m = MeshData::default();
        let form = self.form;
        let mat = form.material as u8;
        match form.shape {
            PartShape::Point => {}
            PartShape::Scan => {
                let mut rng = LineageRng::new(u64::from(self.seed));
                let tint = self.paint(0.5, 0.0, 0.0, 0.0, Vec3::ZERO);
                if let Some(leaf) = form_scan(self.recipe, &mut rng, self.length, 2.0 * self.half, tint) {
                    m = leaf;
                }
            }
            PartShape::Paddle => self.paddle(&mut m, b.draft),
            _ => {
                let Some(Skin { rows: us, angles, points: grid, ends }) = &self.drawn else { return m };
                let (rings, sides, turned) = (us.len(), angles.len(), !self.tall.is_empty());
                // Up to its widest place a turned part shows its lower or outer side.
                let rim = self.wide.iter().fold([0.0f32; 2], |m, p| if p[1] > m[1] { *p } else { m })[0];
                let blade = form.shape == PartShape::Blade;
                let color = |r: usize, s: usize| {
                    let (p, deep) = grid[r * sides + s];
                    let (u, a) = (us[r], angles[s]);
                    let (edge, under) = if blade {
                        (a.cos().abs(), f32::from(a.sin() < -0.05))
                    } else if turned {
                        (self.profile(u).0, f32::from(u < rim))
                    } else {
                        (0.0, smooth(-a.sin() * 5.0 + 0.5))
                    };
                    let t = if turned && form.bands.is_none() { self.profile(u).1 } else { u };
                    self.paint(t, edge, under, deep, p)
                };
                let (cu, cv) = match form.material {
                    PartMaterial::Bark => ((TAU * self.half / form.tile).round().max(1.0), self.stretched()),
                    _ if turned => (if form.notch.is_some() { 2.0 } else { 1.0 }, 1.0),
                    _ => (1.0, 1.0),
                };
                let uv = |r: usize, s: usize| match form.shape {
                    PartShape::Blade => Vec2::new(0.5 + 0.5 * angles[s % sides].cos(), us[r]),
                    _ => Vec2::new(if s == sides { cu } else { angles[s] / TAU * cu }, us[r] * cv),
                };
                shell(&mut m, rings, sides, *ends, mat, |r, s| grid[r * sides + s].0, color, uv, |r| 0.1 * us[r]);
                if form.facets {
                    m = faceted(&m);
                }
            }
        }
        m
    }

    /// A thin leaf: a midrib and, on either side, strips between side veins, which hold together as far as they are not split.
    fn paddle(&self, m: &mut MeshData, draft: bool) {
        let form = self.form;
        let mat = form.material as u8;
        let mut rng = LineageRng::new(u64::from(self.seed) + 1);
        let fold = 0.5 * mix(form.hollow[0], form.hollow[1], self.old).to_radians();
        let across = if draft { 3 } else { 7usize.min(2 + form.sides as usize / 2) };
        let slant = form.cuts.map_or([65.0, 50.0], |c| c.slant);
        for sign in [-1.0f32, 1.0] {
            // Where the leaf is split, how deep, and how far each strip hangs.
            let mut splits: Vec<(f32, f32)> = vec![(0.0, 0.0)];
            if let Some(c) = form.cuts {
                let n = rng.range(c.count[0], c.count[1] + 0.99) as usize;
                for i in 1..n {
                    let at = (i as f32 + rng.range(-0.32, 0.32) * form.uneven.min(1.0) * 1.5) / n as f32;
                    let depth = mix(c.depth[0], c.depth[1], self.old) * rng.range(1.0 - 0.6 * form.uneven, 1.0 + 0.15 * form.uneven);
                    splits.push((at.clamp(0.01, 0.99), depth.clamp(0.0, 0.97)));
                }
            }
            splits.push((1.0, 0.0));
            splits.sort_by(|a, b| a.0.total_cmp(&b.0));
            for w in splits.windows(2) {
                let (from, to) = (w[0], w[1]);
                let columns = (((to.0 - from.0) * form.rings as f32 * if draft { 0.5 } else { 1.0 }).ceil() as usize).max(if form.cuts.is_some_and(|c| c.round > 0.0) { 4 } else { 2 });
                // Each tooth has a column at its foot and one at its tip.
                let teeth = if draft { 0 } else { (form.teeth[0] * (to.0 - from.0)).round() as usize };
                let columns = if teeth > 0 { 2 * teeth * columns.div_ceil(2 * teeth) } else { columns };
                let cut = from.1.max(to.1) > 0.01;
                let (hang, short, twist) = if cut { (rng.next_f32().powi(2), 1.0 - 0.16 * rng.next_f32() * form.uneven, rng.signed()) } else { (0.0, 1.0, 0.0) };
                let c = form.cuts;
                let droop = c.map_or(0.0, |c| c.droop.to_radians()) * self.old * (0.25 + hang) * f32::from(u8::from(cut));
                let (v0, i0) = (m.positions.len(), m.indices.len());
                for k in 0..=columns {
                    let q = k as f32 / columns as f32;
                    let t = mix(from.0, to.0, q);
                    let depth = mix(from.1, to.1, q);
                    let half = curve(&form.outline, t).max(0.0) * self.half * short;
                    let notch = if teeth > 0 { form.teeth[1] * (2.0 * (q * teeth as f32).fract() - 1.0).abs() } else { 0.0 };
                    let (mut x, mut y) = (0.0f32, 0.0f32);
                    let mut s0 = 0.0;
                    for j in 0..=across {
                        let s = (j as f32 / across as f32).powf(0.85);
                        let open = if depth > 0.0 { smooth((s - 1.0 + depth) / depth.max(0.05) * 1.3) } else { 0.0 };
                        let angle = fold * (1.0 - 0.35 * s) - droop * open * s;
                        // Only the rim is toothed.
                        let reach = half * (s - s0) * (1.0 - if j == across { notch * s / (s - s0) } else { 0.0 }).max(0.05);
                        x += reach * angle.cos();
                        y += reach * angle.sin();
                        s0 = s;
                        // Toward its end a strip narrows.
                        let narrow = c.map_or(0.0, |c| c.gap * open + c.round * (1.0 - c.gap) * (((s - 0.6) / 0.4).clamp(0.0, 1.0)).powi(3) * f32::from(u8::from(cut)));
                        let tt = mix(t, 0.5 * (from.0 + to.0), narrow.min(0.96));
                        let lean = mix(slant[0], slant[1], tt).to_radians();
                        let ahead = (half * s.powf(1.25) / lean.tan().abs().max(0.2) * lean.tan().signum() / self.length).clamp(-0.6, 0.98 - 0.98 * tt.min(1.0));
                        let (p, _, side, up) = self.middle(tt + ahead);
                        let wave = form.wave[1] * 2.0 * half * s * s * (form.wave[0] * (tt + ahead) * TAU + self.phase[1] + sign).sin();
                        let at = p + side * (sign * x) + up * (y + wave + twist * 0.10 * open * half * (q - 0.5));
                        m.positions.push(at);
                        m.normals.push(Vec3::ZERO);
                        m.uvs.push(Vec2::new(0.5 + 0.5 * sign * s, tt));
                        m.colors.push(self.paint(t, s, 0.0, 0.0, at));
                        m.wind_weights.push(0.3 * t);
                        m.mat_ids.push(mat);
                    }
                }
                let row = across + 1;
                for k in 0..columns {
                    for j in 0..across {
                        let [a, b, c, d] = [k * row + j, k * row + j + 1, (k + 1) * row + j + 1, (k + 1) * row + j].map(|i| (v0 + i) as u32);
                        m.indices.extend(if sign > 0.0 { [a, c, b, a, d, c] } else { [a, b, c, a, c, d] });
                    }
                }
                smooth_normals(m, v0, i0);
            }
        }
        // The two halves share the light along the midrib.
        let thick = form.thickness[0][1] * self.half;
        if thick > 0.0 {
            let n = if draft { 5 } else { 12 };
            let line: Vec<Vec3> = (0..=n).map(|i| self.middle(i as f32 / n as f32 * 0.97)).map(|(p, _, _, up)| p - up * (thick * 0.4)).collect();
            let radii: Vec<f32> = (0..=n).map(|i| thick * (1.0 - 0.85 * i as f32 / n as f32)).collect();
            let c = form.edge_color.map_or(Vec3::from_array(form.color) * 1.7 + 0.03, Vec3::from_array) * self.turned;
            let c = form.foot_color.map_or(c, |f| Vec3::from_array(f) * self.turned);
            let v0 = m.uvs.len();
            add_tube(m, &line, &radii, c, c, 6, mat, true);
            m.uvs[v0..].iter_mut().for_each(|uv| *uv = Vec2::new(0.5, uv.y.clamp(0.0, 1.0)));
        }
    }
}

fn form_scan(recipe: &SpeciesRecipe, rng: &mut LineageRng, length: f32, width: f32, tint: Vec3) -> Option<MeshData> {
    let name = recipe.foliage.scan.as_deref()?;
    let lobes = rng.range(2.5, 4.5);
    crate::surfaces::leaf(name, rng, length, width, lobes, 0.06, tint)
}

/// The same surface with plane faces.
fn faceted(m: &MeshData) -> MeshData {
    let mut out = MeshData::default();
    for t in m.indices.as_chunks::<3>().0 {
        let [a, b, c] = t.map(|i| m.positions[i as usize]);
        let n = (b - a).cross(c - a).normalize_or(Vec3::Y);
        for i in t.map(|i| i as usize) {
            out.indices.push(out.positions.len() as u32);
            out.positions.push(m.positions[i]);
            out.normals.push(n);
            out.uvs.push(m.uvs[i]);
            out.colors.push(m.colors[i]);
            out.wind_weights.push(m.wind_weights[i]);
            out.mat_ids.push(m.mat_ids[i]);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with<R>(text: &str, age: f32, f: impl FnOnce(&Builder, &mut LineageRng) -> R) -> R {
        let recipe = SpeciesRecipe::from_toml(text).unwrap();
        let parts = &recipe.assembly.as_ref().unwrap().part;
        let b = Builder { recipe: &recipe, parts, age, season: Season::Summer, draft: false, grown: 1.0, seed: 1, stretch: 1.0, models: HashMap::new(), beside: Vec::new(), planted: false };
        f(&b, &mut LineageRng::new(3))
    }

    fn off(p: Vec3, m: &MeshData) -> f32 {
        let mut least = f32::MAX;
        for t in m.indices.as_chunks::<3>().0 {
            let [a, b, c] = t.map(|i| m.positions[i as usize]);
            let n = (b - a).cross(c - a);
            if n.length_squared() < 1e-20 {
                continue;
            }
            let q = p - n * ((p - a).dot(n) / n.length_squared());
            let inside = [(a, b), (b, c), (c, a)].iter().all(|(x, y)| (*y - *x).cross(q - *x).dot(n) >= -1e-2 * n.length_squared());
            if inside {
                least = least.min(p.distance(q));
            }
        }
        least
    }

    #[test]
    fn seats_lie_on_the_skin_as_drawn() {
        for (text, name) in [
            (include_str!("../../../recipes/golden_barrel_cactus.toml"), "ball"),
            (include_str!("../../../recipes/joshua_tree.toml"), "trunk"),
            (include_str!("../../../recipes/star_moss.toml"), "plant"),
            (include_str!("../../../recipes/moss_campion.toml"), "plant"),
        ] {
            with(text, 1.0, |b, rng| {
                let form = &b.parts[b.find(name).unwrap()];
                let solid = Solid::new(b, form, 0.5, None, rng);
                let m = solid.mesh(b);
                for i in 0..60 {
                    let p = solid.point(0.03 + 0.94 * (i as f32 * 0.618).fract(), i as f32 * 2.4);
                    assert!(off(p, &m) < 0.0002 * solid.length.max(solid.half), "{}: a seat {} off the skin", form.name, off(p, &m));
                }
            });
        }
    }

    #[test]
    fn rough_parts_do_not_fold_over() {
        for (text, name) in [
            (include_str!("../../../recipes/fallen_log.toml"), "log"),
            (include_str!("../../../recipes/weathered_snag.toml"), "trunk"),
            (include_str!("../../../recipes/weathered_snag.toml"), "limb"),
            (include_str!("../../../recipes/tendril_shrub.toml"), "plant"),
            (include_str!("../../../recipes/spore_shrub.toml"), "plant"),
            (include_str!("../../../recipes/ember_tree.toml"), "chimney"),
            (include_str!("../../../recipes/golden_barrel_cactus.toml"), "ball"),
            (include_str!("../../../recipes/forest_floor_debris.toml"), "plant"),
        ] {
            with(text, 1.0, |b, rng| {
                let form = &b.parts[b.find(name).unwrap()];
                for _ in 0..3 {
                    let solid = Solid::new(b, form, 0.5, None, rng);
                    let mut m = solid.mesh(b);
                    top_coat(&mut m, &solid);
                    let folded = m.indices.as_chunks::<3>().0.iter().filter(|t| {
                        let [p, q, r] = t.map(|i| m.positions[i as usize]);
                        let n = t.iter().map(|&i| m.normals[i as usize]).sum::<Vec3>() / 3.0;
                        (q - p).cross(r - p).normalize_or_zero().dot(n) < -0.2
                    });
                    assert_eq!(folded.count(), 0, "{name}");
                }
            });
        }
    }

    #[test]
    fn young_plants_hold_together_like_grown_ones() {
        let recipe = SpeciesRecipe::from_toml(include_str!("../../../recipes/ember_tree.toml")).unwrap();
        for age in [0.05, 0.4, 1.0] {
            let (_, body, _) = build(&recipe.individual(1), 1, age, Season::Summer, true);
            let high = body.positions.iter().map(|p| p.y).fold(0.0, f32::max);
            // The urn at the bottom and the chimneys on it: no height between them without bark.
            for k in 0..40 {
                let y = high * k as f32 / 40.0;
                let crossed = body.indices.as_chunks::<3>().0.iter().any(|t| {
                    let h = t.map(|i| body.positions[i as usize].y);
                    h.iter().any(|h| *h <= y) && h.iter().any(|h| *h > y)
                });
                assert!(crossed, "a gap at {y} m of {high} m at age {age}");
            }
        }
    }

    #[test]
    fn pairs_on_a_compass_part_ways() {
        let recipe = SpeciesRecipe::from_toml(include_str!("../../../recipes/crystal_tree.toml")).unwrap();
        for seed in [recipe.default_seed, recipe.default_seed + 7919] {
            let (_, body, _) = build(&recipe.individual(seed), seed, 1.0, Season::Summer, true);
            let mut seen = HashMap::new();
            for t in body.indices.as_chunks::<3>().0 {
                let middle = t.iter().map(|&i| body.positions[i as usize]).sum::<Vec3>() / 3.0;
                *seen.entry((middle * 2e4).round().as_ivec3()).or_insert(0) += 1;
            }
            let twice = seen.values().filter(|n| **n > 1).count();
            assert!(twice < 4, "{twice} faces lie on another one");
        }
    }

    #[test]
    fn turned_parts_keep_the_corners_of_their_outline() {
        with(include_str!("../../../recipes/spore_shrub.toml"), 1.0, |b, rng| {
            let solid = Solid::new(b, &b.parts[b.find("cup").unwrap()], 0.5, None, rng);
            let rows = &solid.drawn.as_ref().unwrap().rows;
            assert!(rows.is_sorted_by(|a, b| a < b), "{rows:?}");
            // Where the foot begins, and the top of the rim.
            for i in [1, 7] {
                let corner = solid.wide[i][0];
                assert!(rows.iter().any(|r| (r - corner).abs() < 1e-5), "no row at {corner}: {rows:?}");
            }
        });
    }

    #[test]
    fn a_gap_in_a_shelf_leaves_no_holes() {
        with(include_str!("../../../recipes/shelf_fungus_tower.toml"), 1.0, |b, rng| {
            let form = &b.parts[b.find("shelf").unwrap()];
            for _ in 0..4 {
                let m = Solid::new(b, form, 0.5, None, rng).mesh(b);
                let thin = m.indices.as_chunks::<3>().0.iter().filter(|t| {
                    let [p, q, r] = t.map(|i| m.positions[i as usize]);
                    let long = p.distance(q).max(q.distance(r)).max(r.distance(p));
                    (q - p).cross(r - p).length() < 1e-3 * long * long
                });
                // Thinner ones are dropped later, and each leaves a hole.
                assert_eq!(thin.count(), 0);
            }
        });
    }

    /// Stems of their own colour, leaves on a trunk, small things on long threads.
    #[test]
    fn parts_stay_on_their_limbs_in_a_gale() {
        use sylva_core::wind::{Address, Point, Pose, Wind, move_point};
        let texts = [
            include_str!("../../../recipes/banana_plant.toml"),
            include_str!("../../../recipes/sacred_lotus.toml"),
            include_str!("../../../recipes/tendril_shrub.toml"),
        ];
        for text in texts {
            let recipe = SpeciesRecipe::from_toml(text).unwrap();
            let graph = PlantGraph { species_seed: recipe.default_seed, ..Default::default() };
            let a = crate::mesh_plant(graph, &recipe, Season::Summer, crate::MeshOptions::hero_with_tex(64).without_lods(), 0.0);
            let block = a.wind.block();
            let pose = Pose::at_limit(&block, Wind { dir: Vec3::X, speed: 19.0, time: 3.0, delay: 0.0, size: 1.0, gain: 1.0, seed: 2 });
            let go = |p: Vec3, by: Address| move_point(Point { pos: p, nrm: Vec3::Y, tan: Vec3::X }, by.attributes(), &pose).pos;
            let limbs = a.graph.limbs.as_ref().unwrap();
            let (mut worst, mut far) = (0.0f32, 0.0f32);
            for (k, (limb, t, hold)) in limbs.organs.iter().enumerate() {
                let (at, p) = (a.graph.organs.matrix(k), &a.prototypes[a.graph.organs.proto_id[k].0 as usize]);
                let points = || [&p.wood, &p.foliage, &p.accent].into_iter().flat_map(|m| m.positions.iter().copied().zip(m.wind.iter().copied()));
                let moved = |(v, own): (Vec3, Address)| {
                    let v = at.transform_point3(v);
                    go(v, a.wind.organ(k).vertex(own)) - v
                };
                far = points().map(|v| moved(v).length()).fold(far, f32::max);
                if let (Some(limb), true) = (limb, *hold != Hold::Limb) {
                    let foot = points().min_by(|a, b| a.0.length().total_cmp(&b.0.length())).unwrap();
                    let v = at.transform_point3(foot.0);
                    worst = worst.max(moved(foot).distance(go(v, a.wind.wood(*limb, *t)) - v));
                }
            }
            assert!(worst < 0.004 && far > 0.1, "{}: a part comes {:.1} mm off its limb, and the farthest goes {far:.2} m", recipe.id, worst * 1e3);
        }
    }
}
