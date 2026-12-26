//! Slender twigs with leaves all along them. Ordinary ones grow like every twig; whips hang, and there `+Y` points down.

use super::{across, bud, tangent, wood_color, Twig, SKY};
use crate::leaf_mesh::{add_petiole, transform_mesh};
use crate::leaf_compound::compound;
use crate::leaf_outline::{blade, facing};
use crate::parts::{lamina, shell, Row};
use crate::prototypes::{leaf_tint, sample_poly};
use glam::{Mat4, Quat, Vec2, Vec3};
use std::f32::consts::{FRAC_PI_2, PI, TAU};
use sylva_core::{FruitForm, FruitHold, FruitKind, MeshData, PrototypeMesh, PrototypeSpec, Season, SpeciesRecipe, TwigForm, TwigKind};

pub fn leafy(form: &TwigForm, spec: &PrototypeSpec, recipe: &SpeciesRecipe, season: Season, draft: bool) -> PrototypeMesh {
    let mut t = Twig::new(spec, recipe, season, draft);
    let f = &recipe.foliage;
    let whip = spec.kind == TwigKind::Hanging;
    let down = if whip { Vec3::Y } else { -SKY };
    let wood = wood_color(recipe) * t.rng.range(0.88, 1.12);
    let shoots = if whip { falling(&mut t, form, spec, wood) } else { spreading(&mut t, form, spec, wood) };
    for pts in &shoots {
        leaves(&mut t, form, pts, down, wood);
        thorns(&mut t, form, pts);
    }
    if f.deciduous && season == Season::Winter {
        for pts in &shoots {
            let (tip, tan) = (*pts.last().unwrap(), tangent(pts, 1.0));
            let (flat, _) = across(tan);
            let color = wood * Vec3::new(1.3, 0.85, 0.7);
            for s in if form.opposite { &[-1.0f32, 1.0][..] } else { &[0.0][..] } {
                bud(&mut t.out.wood, tip + (flat * (s * 0.0012) - tan * 0.0008), (tan + flat * (s * 0.35)).normalize(), 0.75, color);
            }
        }
    }
    let bears = spec.kind == TwigKind::Fruiting || (whip && t.rng.chance(0.4));
    for (i, fruit) in recipe.broadleaf.fruit.iter().enumerate() {
        if fruit.wood.is_some() {
            continue;
        }
        let fruit = sized(fruit, i, recipe);
        let Some(color) = fruit.color(season) else { continue };
        if !bears && !(fruit.everywhere > 0.0 && t.rng.chance(fruit.everywhere)) {
            continue;
        }
        let down = if fruit.upright { -down } else { down };
        for pts in &shoots {
            for k in 0..1 + (length(pts) * fruit.every) as u32 {
                let u = if k == 0 { 0.99 } else { t.rng.range(0.25, 0.95) };
                if t.rng.chance(fruit.chance) {
                    bunch(&mut t, &fruit, color, pts, u, down);
                }
            }
        }
    }
    t.out
}

/// A kind of fruit in this plant's own size.
fn sized(fruit: &FruitForm, i: usize, recipe: &SpeciesRecipe) -> FruitForm {
    let mut fruit = fruit.clone();
    if i == 0 {
        // Longer fruit are thicker too.
        let own = recipe.own("fruit_length", fruit.length);
        fruit.width *= own / fruit.length.max(1e-6);
        fruit.length = own;
    }
    fruit
}

/// A bunch that hangs from a limb or the trunk. Here `+Y` points down and `+Z` away from the wood.
pub fn pendant(kind: usize, spec: &PrototypeSpec, recipe: &SpeciesRecipe, season: Season, draft: bool) -> PrototypeMesh {
    let mut t = Twig::new(spec, recipe, season, draft);
    let mut fruit = sized(&recipe.broadleaf.fruit[kind], kind, recipe);
    let Some(color) = fruit.color(season) else { return t.out };
    if fruit.kind.petalled() {
        // Here `+Y` points away from the wood. The spur they grow from reaches down into a furrowed bark.
        t.stem(&[Vec3::Y * -0.014, Vec3::Y * 0.003], 0.0028, 0.002, Vec3::from_array(recipe.bark.base_color));
        for _ in 0..if draft { 1 } else { 2 } {
            bunch(&mut t, &fruit, color, &[Vec3::ZERO, Vec3::Y * 0.004], 1.0, Vec3::Y);
        }
        return t.out;
    }
    // The stalk first leads clear of the wood, as far as it can, and what it cannot clear the fruit itself leans away.
    let clear = 0.5 * fruit.width;
    let reach = clear.min(0.6 * fruit.stalk);
    let fall = (fruit.stalk - reach) * t.rng.range(0.8, 1.2);
    // Out of the wood level, then round and down.
    let mut cord: Vec<Vec3> = (0..=4).map(|k| k as f32 * std::f32::consts::FRAC_PI_8).map(|a| Vec3::new(0.0, 0.5 * reach * (1.0 - a.cos()), reach * a.sin())).collect();
    cord.extend([0.5, 1.0].map(|s| Vec3::new(0.0, 0.5 * reach + s * fall, reach)));
    let thick = 0.0012 + 0.05 * fruit.width.min(0.12);
    let green = color.lerp(Vec3::new(0.12, 0.12, 0.05), 0.6);
    t.stem(&cord, thick, thick * 0.8, green);
    let down = (Vec3::Y + Vec3::Z * ((clear - reach) / fruit.length.max(1e-3)).min(0.8)).normalize();
    fruit.stalk = if fruit.count[1] > 1 { fruit.width * 1.4 } else { 0.0 };
    bunch(&mut t, &fruit, color, &cord, 1.0, down);
    t.out
}

fn length(pts: &[Vec3]) -> f32 {
    pts.windows(2).map(|w| w[0].distance(w[1])).sum()
}

/// An axis with side shoots that leave it alternately or in pairs, the longer ones forked again.
fn spreading(t: &mut Twig, form: &TwigForm, spec: &PrototypeSpec, wood: Vec3) -> Vec<Vec<Vec3>> {
    let len = t.recipe.foliage.twig_length * (0.88 + 0.24 * spec.vigor);
    let [r0, r1] = form.radius;
    let axis = t.path(Vec3::ZERO, Vec3::Y, len, 9, form.wander, 0.10 + 0.25 * spec.droop);
    t.stem(&axis, r0, r1, wood);
    let mut out = vec![axis.clone()];
    let n = if t.draft { form.shoots.div_ceil(2) } else { form.shoots };
    for i in 0..n {
        let u = 0.12 + 0.80 * (i as f32 + t.rng.range(0.0, 0.6)) / n as f32;
        let first = if i % 2 == 0 { 1.0 } else { -1.0 };
        for side in if form.opposite { &[1.0f32, -1.0][..] } else { &[1.0][..] } {
            if form.opposite && t.rng.chance(0.15) {
                continue;
            }
            let l = len * t.rng.range(form.shoot_length[0], form.shoot_length[1]) * (1.0 - 0.45 * u);
            let p = fork(t, form, &axis, u, side * first, l);
            t.stem(&p, r0 * 0.65, r1, wood);
            if l > len * 0.25 && !t.draft {
                for s in [1.0, -1.0] {
                    let (at, l) = (t.rng.range(0.35, 0.65), l * t.rng.range(0.35, 0.6));
                    let sub = fork(t, form, &p, at, s, l);
                    t.stem(&sub, r0 * 0.45, r1, wood);
                    out.push(sub);
                }
            }
            out.push(p);
        }
    }
    out
}

fn fork(t: &mut Twig, form: &TwigForm, on: &[Vec3], u: f32, side: f32, len: f32) -> Vec<Vec3> {
    let (at, tan) = (sample_poly(on, u), tangent(on, u));
    let (flat, up) = across(tan);
    let lift = t.rng.range(-0.35, 0.5) * (1.0 - form.flat);
    let d = tan * t.rng.range(0.65, 0.95) + flat * (side * t.rng.range(0.6, 0.85)) + up * lift;
    t.path(at, d, len, 5, form.wander, 0.08)
}

/// A whip: arches out from its branch, then hangs, and so do its side shoots.
fn falling(t: &mut Twig, form: &TwigForm, spec: &PrototypeSpec, wood: Vec3) -> Vec<Vec<Vec3>> {
    let twig = t.recipe.foliage.twig_length;
    let len = form.whip_length(twig, spec.light_exposure);
    let [r0, r1] = form.radius;
    let axis = hang(t, Vec3::ZERO, Vec3::new(0.0, -0.35, 1.0), len, form.wander);
    t.stem(&axis, r0, r1, wood);
    let mut out = vec![axis.clone()];
    let n = if t.draft { form.whip_shoots / 2 } else { form.whip_shoots };
    let spin = t.rng.range(0.0, TAU);
    for i in 0..n {
        let u = 0.06 + 0.74 * (i as f32 + t.rng.next_f32()) / n as f32;
        let (at, tan) = (sample_poly(&axis, u), tangent(&axis, u));
        let (flat, up) = across(tan);
        let a = spin + i as f32 * 2.399_963;
        let l = (twig * t.rng.range(form.shoot_length[0], form.shoot_length[1])).min(len * (1.0 - u) * 0.95);
        let p = hang(t, at, tan * 0.75 + (flat * a.cos() + up * a.sin()) * 0.7, l, form.wander);
        t.stem(&p, r0 * 0.6, r1, wood);
        out.push(p);
    }
    out
}

/// A limp shoot: sets out along `dir` and soon hangs straight down.
fn hang(t: &mut Twig, from: Vec3, dir: Vec3, len: f32, wander: f32) -> Vec<Vec3> {
    let (mut p, mut d, mut gone) = (from, dir.normalize_or(Vec3::Y), 0.0);
    let mut pts = vec![p];
    while gone < len - 1e-3 {
        // Short steps round the bend, long ones below it.
        let usual: f32 = if gone < 0.25 { 0.035 } else { 0.12 };
        let step = (usual * if t.draft { 2.0 } else { 1.0 }).min(len - gone);
        d = (d + Vec3::Y * (step / 0.10) + t.rng.unit_vec3() * (wander * step / 0.12)).normalize_or(Vec3::Y);
        p += d * step;
        gone += step;
        pts.push(p);
    }
    pts
}

/// Spines that stand off the shoot, and one at its end.
fn thorns(t: &mut Twig, form: &TwigForm, pts: &[Vec3]) {
    let Some(thorn) = &form.thorns else { return };
    let color = Vec3::from_array(thorn.color);
    let n = (length(pts) * thorn.every).round() as u32;
    for i in 0..n {
        let u = (i as f32 + t.rng.range(0.2, 0.8)) / n as f32;
        let (at, tan) = (sample_poly(pts, u), tangent(pts, u));
        let (flat, up) = across(tan);
        let a = i as f32 * 2.399_963;
        for s in if thorn.pairs { &[-1.0f32, 1.0][..] } else { &[1.0f32][..] } {
            let l = t.rng.range(thorn.length[0], thorn.length[1]);
            let d = ((flat * a.cos() + up * a.sin()) * *s + tan * 0.25).normalize_or(up);
            t.wood(&[at, at + d * (l * 0.5), at + d * l], 0.0007 + 0.012 * l, 0.0001, color);
        }
    }
    if thorn.tip {
        let (at, tan) = (sample_poly(pts, 1.0), tangent(pts, 1.0));
        let l = t.rng.range(thorn.length[0], thorn.length[1]);
        t.wood(&[at - tan * 0.002, at + tan * (l * 0.5), at + tan * l], form.radius[1], 0.0001, color);
    }
}

fn leaves(t: &mut Twig, form: &TwigForm, pts: &[Vec3], down: Vec3, wood: Vec3) {
    let (recipe, season) = (t.recipe, t.season);
    let (f, leaf) = (&recipe.foliage, &recipe.broadleaf.leaf);
    let keep = if f.deciduous { season.leaf_density_mult().clamp(0.0, 1.0) } else { 1.0 };
    let keep = if season == Season::Spring { keep * form.spring_leaves } else { keep };
    if keep <= 0.0 {
        return;
    }
    let whip = down == Vec3::Y;
    let base = f.color_for_season(season);
    let turned = f.deciduous && season == Season::Autumn;
    let spurs = form.cluster > 1;
    let sides = if spurs { form.cluster } else if form.opposite { 2 } else { 1 };
    let count = length(pts) * f.leaves_per_prototype as f32 * t.lush * if t.draft { 0.5 } else { 1.0 };
    let nodes = (count / sides as f32).ceil().max(1.0) as u32;
    // The two ranks of leaves lie level on a twig and any way round on a whip.
    let spin = if whip { t.rng.range(0.0, TAU) } else { 0.0 };
    let loose = 1.0 - form.flat;
    let hang = form.leaf_hang;
    for i in 0..nodes {
        let u = 0.10 + 0.90 * (i + 1) as f32 / nodes as f32;
        let u = if form.bunched > 0.0 { 1.0 - (1.0 - u) * (1.0 - 0.94 * form.bunched) } else { u };
        let (at, tan) = (sample_poly(pts, u), tangent(pts, u));
        let (flat, up) = across(tan);
        for k in 0..sides {
            if !t.rng.chance(keep) {
                continue;
            }
            // Each pair stands crosswise to the last one, unless the shoot is flat.
            let quarter = if form.opposite && i % 2 == 1 { FRAC_PI_2 * loose } else { 0.0 };
            let a = spin + (i * u32::from(!form.opposite) + k) as f32 * PI + quarter + t.rng.signed() * 0.9 * loose;
            // Rosettes and spurs turn their leaves every way.
            let a = if spurs { i as f32 * 2.399_963 + k as f32 / sides as f32 * TAU } else if form.bunched > 0.3 && !form.opposite { i as f32 * 2.399_963 } else { a };
            let ring = flat * a.cos() + up * a.sin();
            let last = i + 1 == nodes && !form.opposite && !spurs;
            let angle = form.leaf_angle.to_radians() * t.rng.range(0.82, 1.18) * if last { 0.3 } else { 1.0 };
            let d = (tan * angle.cos() + ring * angle.sin() + t.rng.unit_vec3() * 0.10).normalize_or(tan);
            let stalk = (d + down * (hang * 0.5)).normalize_or(d);
            let along = (d * (1.0 - hang) + down * hang + t.rng.unit_vec3() * 0.16).normalize_or(d);
            let face = if whip {
                ring + t.rng.unit_vec3() * 0.6
            } else {
                SKY * (1.0 - 0.6 * hang) + ring * (0.1 + 0.5 * hang) + t.rng.unit_vec3() * (0.38 - 0.2 * form.flat)
            };
            // The youngest leaves at the very tip are still small.
            let size = t.rng.range(0.74, 1.10) * (1.0 - 0.35 * u.powi(8));
            let tint = leaf_tint(f, season, base, u, false, &mut t.rng);
            let paler = |c| if turned { tint * 1.2 } else { Vec3::from_array(c) * (tint.y / base.y.max(1e-3)) };
            let under = leaf.under.filter(|_| !t.draft).map(paler);
            let stem_color = leaf.petiole_color.map_or(tint.lerp(wood, 0.35), Vec3::from_array);
            let mut b = match &leaf.divided {
                Some(parts) => {
                    let leaflet = [recipe.own("leaflet_length", parts.leaflet[0]) * size, recipe.own("leaflet_width", parts.leaflet[1]) * size];
                    compound(leaf, parts, &mut t.rng, f.leaf_length * size, leaflet, [Some(tint), under], stem_color, t.draft)
                }
                None => blade(leaf, &mut t.rng, [f.leaf_length * size, f.leaf_width * size], [Some(tint), under], t.draft),
            };
            let long = recipe.own("petiole_length", leaf.petiole) * size;
            // `add_petiole` leaves out the shortest stalks. Such a leaf sits on the shoot itself.
            let long = if long < 0.002 { 0.0 } else { long };
            transform_mesh(&mut b, Mat4::from_rotation_translation(facing(along, face), at + stalk * long));
            t.out.foliage.append(&b);
            if !t.draft {
                let mut s = MeshData::default();
                add_petiole(&mut s, long, 0.0004 + 0.010 * long, stem_color, Vec2::new(0.5, 0.04));
                transform_mesh(&mut s, Mat4::from_rotation_translation(Quat::from_rotation_arc(Vec3::Z, stalk), at));
                t.out.foliage.append(&s);
            }
        }
    }
}

/// Flowers or fruit that spring from one point of a shoot.
fn bunch(t: &mut Twig, form: &FruitForm, color: Vec3, on: &[Vec3], u: f32, down: Vec3) {
    let (at, tan) = (sample_poly(on, u), tangent(on, u));
    let (flat, up) = across(tan);
    let n = t.rng.range_u32(form.count[0], form.count[1]);
    let spin = t.rng.range(0.0, TAU);
    let green = color.lerp(Vec3::new(0.16, 0.18, 0.05), 0.6);
    let spray = (tan * 0.6 + flat * spin.cos() + up * spin.sin()).normalize_or(tan);
    let hold = form.hold.unwrap_or(if form.kind.petalled() { FruitHold::Spray } else { FruitHold::Loose });
    // The common stalk of a panicle stands up or arches down.
    let axis = (spray * 0.45 + down).normalize_or(down);
    // That of a spike sets out with the shoot and bends the way its flowers are pulled.
    let raceme = hold == FruitHold::Spray && form.kind.petalled();
    let spike: Vec<Vec3> = (0..=5).map(|i| i as f32 / 5.0).map(|s| at + (spray * (s - 0.45 * s * s) + down * (0.55 * s * s)) * form.stalk).collect();
    if raceme {
        t.wood(&spike, 0.0007 + 0.003 * form.stalk, 0.0005, green);
    }
    if hold == FruitHold::Panicle {
        t.wood(&[at, at + axis * (form.stalk * 0.5), at + axis * form.stalk], 0.0009 + 0.004 * form.stalk, 0.0005, green);
    }
    for k in 0..n {
        let a = spin + k as f32 * 2.399_963;
        let mut ring = flat * a.cos() + up * a.sin();
        let (len, r) = (form.length * t.rng.range(0.88, 1.1), form.width * 0.5 * t.rng.range(0.92, 1.08));
        let color = color * t.rng.range(0.82, 1.18);
        // Flowers sit along a common stalk, everything else hangs on its own.
        let along = (k + 1) as f32 / n as f32;
        let (at, set_out, half, sink) = match hold {
            FruitHold::Spray => (at, spray, form.stalk * 0.5 * along, 0.1),
            FruitHold::Loose => (at, (ring + tan * 0.4 + down * 0.4).normalize_or(down), form.stalk * 0.5 * t.rng.range(0.8, 1.2), 0.9),
            FruitHold::Umbel => {
                let wide = ((k as f32 + 0.5) / n as f32).sqrt();
                (at, (spray * (1.2 - 0.7 * wide) + ring * (0.9 * wide) + down * 0.35).normalize_or(spray), form.stalk * 0.5 * t.rng.range(0.92, 1.08), 0.25)
            }
            FruitHold::Panicle => {
                let (x, z) = axis.any_orthonormal_pair();
                let out = (x * a.cos() + z * a.sin() + axis * 0.5).normalize();
                (at + axis * (form.stalk * (0.12 + 0.88 * along)), out, form.stalk * 0.17 * (1.15 - along) * t.rng.range(0.6, 1.2), 0.1)
            }
        };
        let mut first = at + set_out * half;
        let mut foot = first + (set_out * 0.4 + down * sink).normalize_or(down) * half;
        if raceme {
            // Each flower has a short stalk of its own, longest at the foot of the spike.
            let u = 0.18 + 0.82 * along;
            let (x, z) = tangent(&spike, u).any_orthonormal_pair();
            first = sample_poly(&spike, u);
            ring = x * a.cos() + z * a.sin();
            foot = first + (ring + tangent(&spike, u) * 0.5).normalize() * ((form.stalk * 0.08 + len * 0.3) * (1.2 - 0.6 * along));
        }
        // A heavy fruit pulls its cord straight.
        let hang = (down + ring * if form.wood.is_some() && n == 1 { 0.04 } else { 0.25 }).normalize_or(down);
        // Two big fruit never fill the same place.
        if form.kind == FruitKind::Drupe && r > 0.012 {
            let middle = foot + hang * (len * 0.5);
            if t.big.iter().any(|(p, own)| p.distance(middle) < (own + r) * 0.95) {
                continue;
            }
            t.big.push((middle, r));
        }
        if form.stalk > 0.0 {
            let own = [at, first, foot];
            t.wood(if raceme { &own[1..] } else { &own }, 0.0006, 0.0005, green);
        }
        let m = &mut t.out.accent;
        // Fruit the size of an orange needs more sides to look round.
        let sides = if r > 0.02 && !t.draft { [11, 18] } else { [6, 9] };
        match form.kind {
            FruitKind::Catkin => {
                // Overlapping scales show as beads in a spiral.
                let rings = if t.draft { 6 } else { 14 };
                bead(m, foot - hang * 0.001, hang, [len, r], [rings, 6], 0.16, color);
            }
            FruitKind::Drupe if form.shaped() && !t.draft => shaped(m, form, foot - hang * 0.0008, hang, ring, [len, r], color),
            FruitKind::Drupe if form.flat < 1.0 || form.bend != 0.0 => pod(m, foot - hang * 0.0008, hang, ring, [len, r], form.flat, form.bend, color),
            FruitKind::Drupe => {
                bead(m, foot - hang * 0.0008, hang, [len, r], sides, 0.0, color);
            }
            FruitKind::Key => {
                let side = hang.cross(ring).normalize_or(hang.any_orthonormal_vector());
                for s in [-1.0f32, 1.0] {
                    let d = (side * s + hang * 0.35).normalize();
                    let broad = hang.cross(side).cross(d).normalize_or(hang);
                    bead(m, foot, d, [len * 0.30, len * 0.11], [4, 5], 0.0, color * 0.7);
                    // The wing: narrow at the seed, broad and round near its end.
                    let rows = [(0.16, 0.35), (0.42, 0.70), (0.72, 1.0), (0.92, 0.75), (1.0, 0.0)].map(|(x, w)| Row {
                        at: foot + d * (len * x) + broad * (r * 0.5 * x),
                        side: broad,
                        up: d.cross(broad),
                        left: r * w,
                        right: r * w,
                    });
                    lamina(m, &rows, 0.1, 2, |x, e| color * (0.9 + 0.35 * x - 0.15 * e.abs()), |_| 1.0);
                }
            }
            FruitKind::Blossom if form.tube > 0.0 => {
                let nod = if form.upright && n == 1 { spray * 0.4 + SKY } else { set_out - SKY * 0.5 }.normalize_or(set_out);
                trumpet(m, foot - nod * 0.0005, nod, [len, r], form, color);
            }
            FruitKind::Pea => {
                let face = (spray * 0.25 + ring - down * 0.1).normalize_or(ring);
                pea_flower(m, foot - face * 0.0005, face, [len, r], color, form.center.map_or(color * 0.5, Vec3::from_array));
            }
            FruitKind::Blossom => {
                // A single flower can stand up on its twig; those of a bunch look every way.
                let open = if form.upright && n == 1 { spray * 0.4 + ring * 0.15 + SKY } else { spray * 0.4 + ring }.normalize_or(ring);
                let foot_color = form.blush.map_or(color, |c| Vec3::from_array(c) * (color.y / form.color(t.season).map_or(color.y, |c| c.y).max(1e-3)));
                let (x, z) = open.any_orthonormal_pair();
                for p in 0..form.petals {
                    let a = p as f32 / form.petals as f32 * TAU;
                    // The inner petals of a many-petalled flower stand up more.
                    let cup = form.cup * if form.petals > 6 && p % 2 == 1 { 1.35 } else { 1.0 };
                    let (out, side) = (x * a.cos() + z * a.sin(), z * a.cos() - x * a.sin());
                    let row = |y: f32, w: f32| Row {
                        at: foot + (out * (y * (1.0 - 0.62 * cup * y)) + open * (0.25 * y * y + 0.85 * cup * y)) * len,
                        side,
                        // The edges bend to the inside of the cup.
                        up: (open - out * cup).normalize_or(open),
                        left: r * w,
                        right: r * w,
                    };
                    // Five or more petals are rounded, with a small notch left between them.
                    let rows: &[Row] = if len > 0.03 && !t.draft {
                        // Big petals need more rows to look round.
                        let w = if form.petals > 4 { [0.28, 0.55, 0.82, 0.98, 1.0, 0.8, 0.22] } else { [0.35, 0.62, 0.88, 1.0, 0.92, 0.62, 0.12] };
                        &[0.0, 0.16, 0.35, 0.56, 0.75, 0.91, 1.0].iter().zip(w).map(|(y, w)| row(*y, w)).collect::<Vec<_>>()
                    } else if form.petals > 4 { &[row(0.0, 0.3), row(0.5, 0.9), row(0.8, 0.85), row(1.0, 0.25)] } else { &[row(0.0, 0.4), row(0.55, 1.0), row(1.0, 0.0)] };
                    lamina(m, rows, if len > 0.03 { 0.1 + 0.3 * cup } else { 0.1 }, 2, |y, _| foot_color.lerp(color, (y / 0.8).min(1.0)), |_| 1.0);
                }
                bead(m, foot, open, [len * 0.6, len * 0.22], [3, 5], 0.0, form.center.map_or(Vec3::new(0.62, 0.48, 0.10), Vec3::from_array));
            }
        }
        let (n, long) = form.spines;
        if n > 0 && !form.kind.petalled() {
            spines(m, foot + hang * (len * 0.5), hang, [len * 0.46, r], sides, if t.draft { n / 3 } else { n }, [long, form.stout], color * if form.stout > 0.0 { 1.0 } else { 1.25 });
        }
    }
}

/// A pea flower that looks along `face`: `len` from its foot to the end of the keel, its standard 2 `r` wide.
fn pea_flower(m: &mut MeshData, foot: Vec3, face: Vec3, [len, r]: [f32; 2], color: Vec3, cup: Vec3) {
    let up = (SKY - face * face.y).normalize_or(face.any_orthonormal_vector());
    let side = up.cross(face);
    bead(m, foot, face, [len * 0.34, len * 0.13], [3, 5], 0.0, cup);
    let throat = foot + face * (len * 0.24);
    // The standard rises and leans back.
    let rows = [(0.0, 0.0, 0.30), (0.16, 0.30, 0.95), (0.13, 0.62, 1.0), (0.0, 0.88, 0.45)].map(|(ahead, high, w)| Row {
        at: throat + (face * ahead + up * high) * len,
        side,
        up: face,
        left: r * w,
        right: r * w,
    });
    lamina(m, &rows, 0.25, 2, |t, _| color * (0.86 + 0.3 * t), |_| 1.0);
    // Wings and keel, folded to a boat.
    let rows = [(0.0, 0.22), (0.42, 0.62), (0.76, 0.12)].map(|(ahead, w)| Row {
        at: throat + (face * ahead - up * 0.06) * len,
        side,
        up,
        left: r * w,
        right: r * w,
    });
    lamina(m, &rows, 1.0, 2, |t, _| color.lerp(cup, 0.35) * (0.95 + 0.2 * t), |_| 1.0);
}

/// A tubular flower: its wall runs from the foot to the lobes round the mouth, and back down inside.
fn trumpet(m: &mut MeshData, foot: Vec3, dir: Vec3, [len, r]: [f32; 2], form: &FruitForm, color: Vec3) {
    let (x, z) = dir.any_orthonormal_pair();
    let sides = form.petals.max(3) as usize * 3;
    // Along the bell and out from its middle, as shares of its length and its mouth.
    let wall = [(0.0, 0.16), (0.34 * form.tube, 0.40), (form.tube, 0.62), (1.0, 1.0), (form.tube * 0.96, 0.50)];
    let point = |i: usize, s: usize| {
        let (mut t, mut out) = wall[i];
        // Between two lobes the edge is notched down to the tube.
        if i == 3 && s.is_multiple_of(3) {
            (t, out) = (form.tube + (1.0 - form.tube) * 0.35, 0.72);
        }
        let a = s as f32 / sides as f32 * TAU;
        foot + dir * (t * len) + (x * a.cos() + z * a.sin()) * (out * r)
    };
    let throat = form.center.map_or(color * 0.7, Vec3::from_array);
    let shade = |i: usize, _: usize| [color * 0.8, color * 0.92, color, color * 1.12, throat][i];
    let uv = |i: usize, s: usize| Vec2::new(s as f32 / sides as f32, wall[i].0);
    shell(m, wall.len(), sides, [foot - dir * (0.02 * len), foot + dir * (form.tube * 0.4 * len)], 2, point, shade, uv, |_| 1.0);
}

/// A fruit with a neck, a nipple, a furrow, a red cheek or a cup.
fn shaped(m: &mut MeshData, form: &FruitForm, foot: Vec3, dir: Vec3, side: Vec3, [len, r]: [f32; 2], color: Vec3) {
    let x = (side - dir * dir.dot(side)).normalize_or(dir.any_orthonormal_vector());
    let z = dir.cross(x);
    let [rings, sides] = if r > 0.02 { [20usize, 22usize] } else { [14, 12] };
    let whole = 1.0 + form.tip;
    let t = |i: usize| part(i, rings) * whole;
    let cup = form.cap.map_or(0.0, |c| c.0);
    let girth = |t: f32| {
        // The neck is a slim upper half that runs into the round lower one.
        let low = ((t - 0.18) / 0.46).clamp(0.0, 1.0);
        let slim = 1.0 - form.neck * 0.62 * (1.0 - low * low * (3.0 - 2.0 * low));
        let body = if t < 1.0 { bead_girth(t) * slim } else { 0.0 };
        let nipple = if form.tip > 0.0 && t > 0.8 { 0.24 * (1.0 - ((t - 0.8) / (whole - 0.8)).powi(2)).max(0.0).sqrt() } else { 0.0 };
        body.max(nipple) * if t < cup { 1.13 } else { 1.0 }
    };
    let turn = |s: usize| s as f32 / sides as f32 * TAU;
    let point = |i: usize, s: usize| {
        let a = turn(s);
        let near = (a.min(TAU - a) / 0.30).powi(2);
        let deep = 1.0 - form.furrow * (-near).exp() * (part(i, rings) * PI).sin().powf(0.4);
        foot + dir * (t(i) * len) + (x * a.cos() + z * a.sin()) * (r * girth(t(i)) * deep)
    };
    let shade = |i: usize, s: usize| {
        if let Some((share, own)) = form.cap && t(i) < share {
            // The scales of the cup.
            return Vec3::from_array(own) * if (i + s).is_multiple_of(2) { 1.12 } else { 0.8 };
        }
        let Some(cheek) = form.blush else { return color };
        // The edge of the red cheek is ragged.
        let ragged = (turn(s) * 3.0 + t(i) * 7.0).sin() * 0.12 + (turn(s) * 7.0 - t(i) * 11.0).sin() * 0.06;
        let sun = ((turn(s) - 1.9).cos() * 0.75 + 0.5 + ragged).clamp(0.0, 1.0);
        color.lerp(Vec3::from_array(cheek), sun * sun * (3.0 - 2.0 * sun))
    };
    let uv = |i: usize, s: usize| Vec2::new(s as f32 / sides as f32, part(i, rings));
    shell(m, rings, sides, [foot, foot + dir * (len * whole)], 2, point, shade, uv, |_| 0.9);
}

/// Girth of a `bead` at `t` of its length, as a share of its radius: that of its flat faces, which lie inside the round shape.
fn drawn_girth(t: f32, [rings, sides]: [usize; 2]) -> f32 {
    let ring = |i: i32| if i < 0 || i >= rings as i32 { (i.max(0) as f32 / rings as f32, 0.0) } else { (part(i as usize, rings), bead_girth(part(i as usize, rings))) };
    let i = (t * rings as f32 - 0.5).floor() as i32;
    let ((t0, g0), (t1, g1)) = (ring(i), ring(i + 1));
    (g0 + (g1 - g0) * ((t - t0) / (t1 - t0)).clamp(0.0, 1.0)) * (PI / sides as f32).cos()
}

/// Where the ring `i` of `rings` lies along a closed body.
fn part(i: usize, rings: usize) -> f32 {
    (i as f32 + 0.5) / rings as f32
}

fn bead_girth(t: f32) -> f32 {
    (t * PI).sin().powf(0.55)
}

/// Fine spines all over a `bead` of radius `r` and `sides` = [rings, sides] round `middle`, up to `half` its length from there.
#[allow(clippy::too_many_arguments)]
fn spines(m: &mut MeshData, middle: Vec3, dir: Vec3, [half, r]: [f32; 2], sides: [usize; 2], n: u32, [long, stout]: [f32; 2], color: Vec3) {
    let (x, z) = dir.any_orthonormal_pair();
    for i in 0..n {
        let y = 1.0 - 2.0 * (i as f32 + 0.5) / n as f32;
        let (q, a) = ((1.0 - y * y).sqrt(), i as f32 * 2.399_963);
        let out = x * (a.cos() * q) + z * (a.sin() * q) + dir * y;
        let foot = middle + dir * (y * half) + (x * a.cos() + z * a.sin()) * (r * drawn_girth(0.5 + 0.46 * y, sides));
        if stout > 0.0 {
            // Four-sided cones, rooted a little under the skin.
            let (e, f) = out.any_orthonormal_pair();
            let foot = foot - out * (long * 0.12);
            let corner = |k: u32| foot + (e * (k as f32 * FRAC_PI_2).cos() + f * (k as f32 * FRAC_PI_2).sin()) * (long * stout * 0.5);
            let tip = foot + out * (long * 1.12);
            for k in 0..4 {
                let (p, q) = (corner(k), corner(k + 1));
                let normal = (q - p).cross(tip - p).normalize_or(out);
                let b = m.positions.len() as u32;
                for (p, shade) in [(p, 0.62), (q, 0.62), (tip, 1.25)] {
                    m.positions.push(p);
                    m.normals.push(normal);
                    m.uvs.push(Vec2::splat(0.5));
                    m.colors.push(color * shade);
                    m.wind_weights.push(0.9);
                    m.mat_ids.push(2);
                }
                m.indices.extend([b, b + 1, b + 2]);
            }
            continue;
        }
        let side = out.any_orthonormal_vector() * (0.0004 + long * 0.035);
        let b = m.positions.len() as u32;
        for (p, shade) in [(foot - side, 0.7), (foot + side, 0.7), (foot + out * long, 1.2)] {
            m.positions.push(p);
            m.normals.push(out.cross(side).normalize_or(out));
            m.uvs.push(Vec2::splat(0.5));
            m.colors.push(color * shade);
            m.wind_weights.push(0.9);
            m.mat_ids.push(2);
        }
        m.indices.extend([b, b + 1, b + 2]);
    }
}

/// A flattened body, bent toward `side`: pods, seeds with a wing all round.
#[allow(clippy::too_many_arguments)]
fn pod(m: &mut MeshData, foot: Vec3, dir: Vec3, side: Vec3, [len, r]: [f32; 2], flat: f32, bend: f32, color: Vec3) {
    let x = (side - dir * dir.dot(side)).normalize_or(dir.any_orthonormal_vector());
    let z = dir.cross(x);
    let (rings, sides) = (9usize, 8usize);
    let part = |i: usize| (i as f32 + 0.5) / rings as f32;
    let line = |t: f32| foot + dir * (t * len) + x * (4.0 * t * (1.0 - t) * bend * len);
    let point = |i: usize, s: usize| {
        let (sin, cos) = (s as f32 / sides as f32 * TAU).sin_cos();
        let girth = r * (part(i) * PI).sin().powf(0.45);
        line(part(i)) + x * (cos * girth) + z * (sin * girth * flat)
    };
    let shade = |i: usize, s: usize| color * (0.9 + 0.2 * ((i * 5 + s) % 3) as f32 * 0.5);
    let uv = |i: usize, s: usize| Vec2::new(s as f32 / sides as f32, part(i));
    shell(m, rings, sides, [foot, foot + dir * len], 2, point, shade, uv, |_| 0.9);
}

/// A closed round body from `foot` along `dir`: `[length, radius]`, `[rings, sides]`, and how far its scales stand out.
fn bead(m: &mut MeshData, foot: Vec3, dir: Vec3, [len, r]: [f32; 2], [rings, sides]: [usize; 2], rough: f32, color: Vec3) {
    let (x, z) = dir.any_orthonormal_pair();
    let part = |i: usize| part(i, rings);
    let scale = |i: usize, s: usize| if (i + s).is_multiple_of(2) { 1.0 } else { -1.0 };
    let point = |i: usize, s: usize| {
        let a = s as f32 / sides as f32 * TAU;
        let girth = r * bead_girth(part(i)) * (1.0 + rough * scale(i, s));
        foot + dir * (part(i) * len) + (x * a.cos() + z * a.sin()) * girth
    };
    let shade = |i: usize, s: usize| color * (1.0 + 1.6 * rough * scale(i, s));
    let uv = |i: usize, s: usize| Vec2::new(s as f32 / sides as f32, part(i));
    shell(m, rings, sides, [foot, foot + dir * len], 2, point, shade, uv, |_| 0.9);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spines_stand_on_the_fruit_as_drawn() {
        for sides in [[6, 9], [11, 18]] {
            let (mut fruit, mut on) = (MeshData::default(), MeshData::default());
            bead(&mut fruit, Vec3::ZERO, Vec3::Y, [0.05, 0.02], sides, 0.0, Vec3::ONE);
            spines(&mut on, Vec3::Y * 0.025, Vec3::Y, [0.023, 0.02], sides, 200, [0.004, 0.0], Vec3::ONE);
            for s in on.positions.as_chunks::<3>().0 {
                let foot = (s[0] + s[1]) * 0.5;
                // How far the nearest face lies outside the foot, measured from the middle of the fruit.
                let clear = fruit.indices.as_chunks::<3>().0.iter().map(|t| {
                    let [a, b, c] = t.map(|i| fruit.positions[i as usize]);
                    let n = (b - a).cross(c - a).normalize_or_zero();
                    let n = if n.dot(a - Vec3::Y * 0.025) < 0.0 { -n } else { n };
                    n.dot(a - foot)
                }).fold(f32::MAX, f32::min);
                assert!((-0.0002..0.0016).contains(&clear), "{sides:?}: {clear} at {foot}");
            }
        }
    }
}
