//! Places, and copies at them.

use super::shape::run_of;
use super::*;
use glam::Mat3;
use rayon::prelude::*;
use sylva_core::formula::{A, I, K, LEVEL, N, R, SIDE, T, V};

pub(super) fn points(b: &Block) -> Res<Thing> {
    let on = b.has("on").then(|| b.thing("on")).transpose()?;
    let keep = b.formula("where", 1.0)?;
    let mut out: Vec<Point> = Vec::new();
    let many = b.formula("count", 1.0)?;
    let count_at = |p: &Place| many.num(p).round().max(0.0) as usize;
    let count = count_at(&Place::default());
    let place = |i: usize, n: usize| Place { element: splitmix64(i as u64 + 1), ..Default::default() }.with(I, i as f32).with(N, n as f32);
    match &on {
        Some(on) if !on.wood.is_empty() && !b.has("at") => out = on_bark(b, on, &keep)?,
        // A swept skin still knows its line. Without a place to stand at, points spread over what can be seen, and so do those that
        // only keep a distance.
        Some(on) if !on.lines.is_empty() && (on.skin.m.positions.is_empty() || !b.has("spacing") || b.has("at") || b.has("from")) && !(on.skin.grid.len() == 1 && (!(b.has("at") || b.has("spacing") || b.has("from")) || b.part("at", "a", -1.0)?.num(&Place::default()) != -1.0)) => {
            let (t, a, from) = (b.part("at", "t", 1.0)?, b.part("at", "a", 0.0)?, b.formula("from", 0.0)?);
            let spacing = b.has("spacing").then(|| b.formula("spacing", 0.1)).transpose()?;
            for (w, l) in on.lines.iter().enumerate() {
                let run = run_of(&l.at);
                let total = run[run.len() - 1];
                let mut ts = Vec::new();
                if let Some(s) = &spacing {
                    let mut v = from.num(&l.place) * total;
                    while v < total && ts.len() < 100_000 {
                        ts.push(v / total);
                        v += s.num(&l.place.with(T, v / total).with(V, v)).max(total * 1e-4);
                    }
                }
                // A longer line may carry more.
                let n = if spacing.is_some() { ts.len() } else { count_at(&l.place.with(V, total)) };
                for i in 0..n {
                    let mut p = place(i, n);
                    p.element = splitmix64(p.element ^ (w as u64) << 32);
                    // What the line knows and the point does not have a word for itself stays.
                    let own = p.of;
                    p.of = l.place.of;
                    (p.of[I], p.of[N], p.chart) = (own[I], own[N], [0.0, total]);
                    let t = if spacing.is_some() { ts[i] } else { t.num(&p) }.clamp(0.0, 1.0);
                    let p = p.with(T, t).with(V, t * total);
                    let (at, way, up, thick) = l.at(&run, t);
                    let mut p = p.with(R, thick).going(way);
                    if !l.load.is_empty() {
                        p = p.with(N, l.load[(run.partition_point(|r| *r < t * total - 1e-6 * total)).min(l.load.len() - 1)]);
                    }
                    if b.inputs.get("at").is_some_and(|n| matches!(n, NodeInput::Table(t) if t.contains_key("a"))) {
                        // Round the line, on its skin.
                        let round = a.num(&p);
                        let out_ = Quat::from_axis_angle(way, round * std::f32::consts::TAU) * up;
                        out.push(Point { at: at + out_ * thick, out: out_, up: way, place: p.with(A, round.rem_euclid(1.0)).at(at).facing(out_), outline: None, under: None, bark: false, seat: Some((l.id, t)) });
                    } else {
                        out.push(Point { at, out: up, up: way, place: p.at(at), outline: None, under: None, bark: false, seat: Some((l.id, t)) });
                    }
                }
            }
        }
        Some(on) => {
            let mut skin = on.meshed();
            if skin.m.positions.is_empty() {
                // Copies have surfaces to stand on as well.
                skin = on.whole();
            }
            if skin.m.positions.is_empty() {
                return Ok(Thing::default());
            }
            if b.has("at") {
                let (k, t, a, side) = (b.part("at", "k", 0.0)?, b.part("at", "t", 0.5)?, b.part("at", "a", 0.0)?, b.part("at", "side", 0.0)?);
                let long = skin.place[0].chart[1];
                for i in 0..count {
                    // Each may use the one before: the panel, how far along, and where round.
                    let p = place(i, count);
                    let p = p.with(K, k.num(&p));
                    let t = t.num(&p);
                    let p = p.with(T, t).with(V, t * long);
                    let a = a.num(&p);
                    if let Some((at, way, up, q)) = skin.find(t, a, side.num(&p)) {
                        let p = Place { element: p.element, ..q }.with(I, i as f32).with(N, count as f32).with(T, t).with(A, a.rem_euclid(1.0)).with(SIDE, q.of[SIDE]).going(up);
                        out.push(Point { at, out: way, up, place: p.at(at).facing(way), outline: None, under: None, bark: false, seat: None });
                    }
                }
            } else {
                spread(b, &skin, &keep, &mut out)?;
            }
        }
        None => {
            let at = [b.part("at", "x", 0.0)?, b.part("at", "y", 0.0)?, b.part("at", "z", 0.0)?];
            let (k, apart) = (b.part("at", "k", 0.0)?, b.formula("apart", 0.0)?);
            let (mut room, mut most): (Vec<f32>, f32) = (Vec::new(), 0.0);
            for i in 0..count {
                let p = place(i, count);
                let p = p.with(K, k.num(&p));
                let r = apart.num(&p);
                // Another draw as long as it stands in another's room.
                for again in 0..60u64 {
                    let q = Place { element: splitmix64(p.element ^ again << 40), ..p }.with(V, again as f32);
                    let at = Vec3::from_array(std::array::from_fn(|k| at[k].num(&q)));
                    if again == 59 || r + most <= 0.0 || out.iter().zip(&room).all(|(o, other)| o.at.distance(at) >= r + other) {
                        out.push(Point { at, out: Vec3::Y, up: Vec3::Z, place: p.at(at).facing(Vec3::Y), outline: None, under: None, bark: false, seat: None });
                        room.push(r);
                        most = most.max(r);
                        break;
                    }
                }
            }
        }
    }
    if b.has("face") {
        let face = b.formula("face", 0.0)?;
        out.iter_mut().for_each(|p| p.out = face.at(&p.place).normalize_or(Vec3::Y));
    }
    out.retain(|p| keep.num(&p.place) > 0.0);
    Ok(Thing { points: out, ..Default::default() })
}

/// Over the bark of a tree. That is not there yet, so they stand on plain limbs; what is fused to them moves onto the bark later.
fn on_bark(b: &Block, on: &Thing, keep: &Field) -> Res<Vec<Point>> {
    const SIDES: usize = 8;
    let order: HashMap<u64, usize> = on.wood.iter().enumerate().map(|(i, l)| (l.id, i)).collect();
    let level = |of: usize| {
        let (mut l, mut n) = (&on.wood[of], 0);
        while let Some(up) = l.on.and_then(|o| order.get(&o.0)).filter(|_| n < 16) {
            (l, n) = (&on.wood[*up], n + 1);
        }
        n as f32
    };
    let mut skin = Skin::default();
    for (which, l) in on.wood.iter().enumerate() {
        let run = run_of(&l.at);
        let total = run[run.len() - 1].max(1e-9);
        let level = level(which);
        let first = skin.m.positions.len() as u32;
        for (i, v) in run.iter().enumerate() {
            let (_, way, up, thick) = l.at(&run, v / total);
            for s in 0..=SIDES {
                let a = s as f32 / SIDES as f32;
                let out = Quat::from_axis_angle(way, a * std::f32::consts::TAU) * up;
                let p = Place { chart: [std::f32::consts::TAU * thick, total], ..l.place }.with(T, v / total).with(A, a).with(V, *v).with(R, thick).with(LEVEL, level);
                skin.corner(l.at[i] + out * thick, Vec2::ZERO, 0, p.with(K, which as f32), 0);
                *skin.m.normals.last_mut().unwrap() = out;
                if i > 0 && s > 0 {
                    let d = first + (i * (SIDES + 1) + s) as u32;
                    let c = d - SIDES as u32 - 1;
                    skin.m.indices.extend([c - 1, c, d, c - 1, d, d - 1]);
                }
            }
        }
    }
    let colour = on.bark.colour.as_ref().map(Field::new);
    let mut out = Vec::new();
    // `k` says which limb each is on while they are spread.
    spread(b, &skin, keep, &mut out)?;
    out.par_iter_mut().for_each(|p| {
        let l = &on.wood[p.place.of[K] as usize];
        let (mid, way, _, thick) = l.at(&run_of(&l.at), p.place.of[T]);
        p.out = (p.at - mid).reject_from(way).normalize_or(p.out);
        (p.at, p.up) = (mid + p.out * thick, way);
        let mut place = p.place.at(p.at).facing(p.out).going(way).with(R, thick).with(K, l.place.of[K]);
        if place.of[LEVEL] == 0.0 {
            place = place.with(A, (p.out.z.atan2(p.out.x) / std::f32::consts::TAU).rem_euclid(1.0));
        }
        (p.place, p.bark, p.seat) = (place, true, Some((l.id, place.of[T])));
        p.under = colour.as_ref().map(|c| c.at(&place).clamp(Vec3::ZERO, Vec3::ONE));
    });
    Ok(out)
}

/// Evenly over a surface, no two closer than the spacing; or, with only a count, that many anywhere on it.
fn spread(b: &Block, skin: &Skin, keep: &Field, out: &mut Vec<Point>) -> Res<()> {
    let spacing = b.formula("spacing", 0.1)?;
    let tris = skin.m.indices.as_chunks::<3>().0;
    let mut sum = 0.0;
    let areas: Vec<f32> = tris.iter().map(|t| {
        let [a, b, c] = t.map(|i| skin.m.positions[i as usize]);
        sum += (b - a).cross(c - a).length() * 0.5;
        sum
    }).collect();
    let least = skin.place.iter().map(|p| spacing.num(p)).fold(f32::INFINITY, f32::min).max(1e-5);
    let wanted = if b.has("spacing") || !b.has("count") { None } else { Some(b.number("count", 1.0)?.round().clamp(0.0, 100_000.0)) };
    let tries = wanted.unwrap_or(((sum / (least * least)) * 8.0).min(400_000.0)) as usize;
    let mut rng = sylva_core::LineageRng::new(b.seed);
    let mut cells: HashMap<glam::IVec3, Vec<usize>> = HashMap::new();
    for _ in 0..tries {
        let (area, x, y, own) = (rng.next_f32() * sum, rng.next_f32().sqrt(), rng.next_f32(), rng.next_u64());
        let t = tris[areas.partition_point(|a| *a < area).min(tris.len() - 1)].map(|i| i as usize);
        let w = [1.0 - x, x * (1.0 - y), x * y];
        let mix = |f: &dyn Fn(usize) -> Vec3| (0..3).map(|k| f(t[k]) * w[k]).sum::<Vec3>();
        let (at, way) = (mix(&|i| skin.m.positions[i]), mix(&|i| skin.m.normals[i]).normalize_or(Vec3::Y));
        let under = mix(&|i| skin.m.colors[i]);
        let mut p = skin.place[t[0]];
        for k in [T, A, V, 2] {
            p.of[k] = (0..3).map(|j| skin.place[t[j]].of[k] * w[j]).sum();
        }
        let p = Place { element: own, ..p }.at(at).facing(way).with(I, out.len() as f32);
        if let Some(n) = wanted {
            let up = (Vec3::Y - way * way.y).try_normalize().unwrap_or_else(|| way.any_orthonormal_vector());
            out.push(Point { at, out: way, up, place: p.with(N, n), outline: None, under: Some(under), bark: false, seat: None });
            continue;
        }
        // What is left out takes no room.
        if keep.num(&p) <= 0.0 {
            continue;
        }
        let gap = spacing.num(&p).max(least);
        let c = (at / least).floor().as_ivec3();
        let far = (gap / least).ceil().min(6.0) as i32;
        let free = (-far..=far).all(|x| (-far..=far).all(|y| (-far..=far).all(|z| cells.get(&(c + glam::IVec3::new(x, y, z))).is_none_or(|l| l.iter().all(|&k| out[k].at.distance(at) >= gap)))));
        if free {
            cells.entry(c).or_default().push(out.len());
            let up = (Vec3::Y - way * way.y).try_normalize().unwrap_or_else(|| way.any_orthonormal_vector());
            out.push(Point { at, out: way, up, place: p, outline: None, under: Some(under), bark: false, seat: None });
        }
    }
    Ok(())
}

/// The nearest of fourteen ways: the sides and corners of a cube.
fn coarse(way: Vec3) -> Vec3 {
    let most = way.abs().max_element();
    let side = Vec3::from_array(way.to_array().map(|x| if x.abs() == most { x.signum() } else { 0.0 })).normalize_or(Vec3::Y);
    let corner = Vec3::from_array(way.to_array().map(f32::signum)).normalize();
    if side.dot(way) >= corner.dot(way) { side } else { corner }
}

pub(super) fn copy(b: &Block) -> Res<Thing> {
    let at = b.thing("at")?;
    let what = b.names("what")?;
    let keep = b.formula("where", 1.0)?;
    let (size, turn, lean, roll, sink, pick, tint) = (b.formula("size", 1.0)?, b.formula("turn", 0.0)?, b.formula("lean", 0.0)?, b.formula("roll", 0.0)?, b.formula("sink", 0.0)?, b.formula("pick", 0.0)?, b.formula("tint", 0.0)?);
    let (spin, upright) = (b.formula("spin", 0.0)?, b.formula("upright", 0.0)?);
    let sky = b.scope.value("sky").map_or(Vec3::Y, |f| Field::new(&f).at(&Place::default()));
    let north = b.scope.value("north").map_or(Vec3::NEG_Z, |f| Field::new(&f).at(&Place::default()));
    let along = b.has("frame").then(|| b.formula("frame", 0.0)).transpose()?;
    let with: Vec<(&String, Field)> = match b.inputs.get("with") {
        Some(NodeInput::Table(t)) => t.iter().map(|(k, n)| Ok((k, b.bind(&format!("with.{k}"), n)?))).collect::<Res<_>>()?,
        _ => vec![],
    };
    let mut points: Vec<std::borrow::Cow<Point>> = at.points.iter().filter(|p| keep.num(&p.place) > 0.0).map(std::borrow::Cow::Borrowed).collect();
    // Where each stands: its place, foot, turn and size.
    let stand = |p: &Point, place: &Place| {
        let (out, up) = match &along {
            Some(f) => {
                let out = f.at(place).normalize_or(Vec3::Y);
                (out, if out.dot(p.out).abs() < 0.99 { p.out } else { p.up })
            }
            None => (p.out, p.up),
        };
        // An upper side along the way itself leaves nothing but rounding.
        let up = (up - out * up.dot(out)).try_normalize().filter(|u| u.dot(out).abs() < 1e-3).unwrap_or_else(|| out.any_orthonormal_vector());
        let frame = Quat::from_mat3(&Mat3::from_cols(out.cross(up), out, up));
        let a = |f: &Field| f.num(place).to_radians();
        let mut q = frame * Quat::from_rotation_y(a(&turn)) * Quat::from_rotation_x(a(&lean)) * Quat::from_rotation_z(a(&roll));
        let share = upright.num(place);
        if share > 0.0 {
            let way = q * Vec3::Y;
            q = Quat::from_rotation_arc(way, way.lerp(sky, share.min(1.0)).normalize_or(sky)) * q;
        }
        ((p.at - p.out * sink.num(place)), (q * Quat::from_rotation_y(a(&spin))).normalize(), size.at(place))
    };
    if b.has("apart") {
        // Each keeps clear of those before it, as balls round their middles. It draws again up to ten times, then stays away.
        let (reach, share) = (b.item("apart", 0, 0.1)?, b.item("apart", 1, 1.0)?);
        let mut taken: Vec<(Vec3, f32)> = Vec::new();
        points = points
            .into_iter()
            .filter_map(|p| {
                (0..10u64).find_map(|again| {
                    let place = if again == 0 { p.place } else { Place { element: splitmix64(p.place.element ^ again << 40), ..p.place } };
                    let (foot, q, size) = stand(&p, &place);
                    let r = reach.num(&place) * size.y;
                    let middle = foot + q * Vec3::Y * (0.55 * r);
                    let free = taken.iter().all(|(o, s)| o.distance(middle) >= share.num(&place) * 0.5 * (r + s));
                    free.then(|| {
                        taken.push((middle, r));
                        std::borrow::Cow::Owned(Point { place, ..p.clone().into_owned() })
                    })
                })
            })
            .collect();
    }
    let picked = |p: &Place| (pick.num(p).max(0.0) as usize).min(what.len() - 1);
    let given = |name: &str, p: &Point, turn: Quat| -> Res<HashMap<String, Vec3>> {
        let mut given: HashMap<String, Vec3> = with.iter().map(|(k, f)| ((*k).clone(), f.at(&p.place))).collect();
        let home = b.scope.holder(name)?;
        if sylva_core::form_nodes::op_of(&home.group[name]).is_none() {
            given.insert("sky".into(), turn.inverse() * sky);
            given.insert("north".into(), turn.inverse() * north);
        }
        if let Some(under) = p.under.filter(|_| home.needs(name).contains("under")) {
            given.insert("under".into(), under);
        }
        if !std::ptr::eq(home, std::ptr::from_ref(b.scope).cast()) {
            // What the caller was given is handed on, except where the group has a value of its own by that name.
            let group = match &home.group[name] {
                NodeInput::Table(t) if sylva_core::form_nodes::op_of(&home.group[name]).is_none() => Some(t),
                _ => None,
            };
            for (k, v) in b.scope.given.iter().filter(|(k, _)| group.is_none_or(|g| !g.contains_key(*k))) {
                given.entry(k.clone()).or_insert(*v);
            }
        }
        Ok(given)
    };
    // Without `variants`, each copy has a piece of its own if anything could differ. With it, all copies of that thing in the plant
    // that are handed the same values share so many pieces, whichever block makes them.
    let own = !b.has("variants") && (b.has("with") || points.iter().any(|p| p.outline.is_some()));
    let few = if b.scope.world.draft { 2 } else { 64 }.min(b.number("variants", 1.0)?.max(1.0) as usize);
    let needs: Vec<Arc<std::collections::BTreeSet<String>>> = what.iter().map(|n| Ok(b.scope.holder(n)?.needs(n))).collect::<Res<_>>()?;
    let mut kinds: HashMap<Kind, usize> = HashMap::new();
    let mut jobs: Vec<(&Point, HashMap<String, Vec3>, Option<Kind>)> = Vec::new();
    let which: Vec<usize> = points
        .iter()
        .map(|p| {
            let k = picked(&p.place);
            let mut given = given(what[k], p, stand(p, &p.place).1)?;
            if own {
                jobs.push((&**p, given, None));
                return Ok(jobs.len() - 1);
            }
            // Groups that run side by side share these. Whose sky a piece hangs under must not depend on which of them comes first.
            let beside = !std::ptr::eq(b.scope.holder(what[k])?, std::ptr::from_ref(b.scope).cast());
            if beside {
                for way in ["sky", "north"] {
                    given.entry(way.into()).and_modify(|v| *v = coarse(*v));
                }
            }
            let values = given.iter().filter(|(k, _)| (beside || *k != "sky" && *k != "north") && needs[picked(&p.place)].contains(*k)).map(|(k, v)| (k.clone(), v.to_array().map(f32::to_bits)));
            let mut values: Vec<_> = values.collect();
            values.sort_unstable();
            // One for each way is variety enough.
            let few = if beside && values.iter().any(|v| v.0 == "sky") { 1 } else { few };
            let kind = (what[k].to_string(), values, (splitmix64(p.place.element ^ b.seed) >> 9) as usize % few);
            Ok(*kinds.entry(kind.clone()).or_insert_with(|| {
                jobs.push((&**p, given, Some(kind)));
                jobs.len() - 1
            }))
        })
        .collect::<Res<_>>()?;
    let pieces: Vec<Arc<Thing>> = jobs
        .into_par_iter()
        .map(|(p, given, kind)| {
            let name = what[picked(&p.place)];
            let (at, turn, size) = stand(p, &p.place);
            let here = b.scope.stand.then(at, turn, size.x);
            let home = b.scope.holder(name)?;
            if b.scope.deep > 12 {
                return Err(format!("`{name}` copies itself for ever; let `count` or `when` end it"));
            }
            let Some(kind) = kind else {
                return home.run(name, splitmix64(b.seed ^ p.place.element), given, p.outline.clone(), b.scope.deep + 1, here, false).map(Arc::new);
            };
            if let Some(hit) = home.pieces.lock().unwrap().get(&kind) {
                return Ok(hit.clone());
            }
            let mut seed = splitmix64(home.seed ^ hash_str(name) ^ kind.2 as u64);
            for (k, v) in &kind.1 {
                seed = v.iter().fold(splitmix64(seed ^ hash_str(k)), |s, x| splitmix64(s ^ u64::from(*x)));
            }
            let made = Arc::new(home.run(name, seed, given, None, b.scope.deep + 1, here, false)?);
            // Another thread may have made the same one meanwhile.
            Ok(home.pieces.lock().unwrap().entry(kind).or_insert(made).clone())
        })
        .collect::<Res<_>>()?;
    let plumb = b.number("plumb", 0.0)? > 0.0;
    let room = b.has("apart").then(|| Ok::<_, String>([b.item("apart", 0, 0.1)?, b.item("apart", 1, 1.0)?])).transpose()?;
    let copies: Vec<Copied> = points
        .iter()
        .zip(which)
        .map(|(p, k)| {
            let (at, turn, size) = stand(p, &p.place);
            Copied {
                name: pieces[k].called.clone().unwrap_or_else(|| title(what[picked(&p.place)])),
                piece: pieces[k].clone(),
                at,
                turn,
                size,
                tint: tint.num(&p.place),
                still: false,
                plumb,
                seat: p.seat,
                room: room.as_ref().map(|r| [r[0].num(&p.place), r[1].num(&p.place)]),
            }
        })
        .collect();
    let mut out = Thing { points: at.points.clone(), ..Default::default() };
    if b.number("fuse", 0.0)? > 0.0 && points.iter().any(|p| p.bark) {
        out.set = copies;
    } else if b.number("fuse", 0.0)? > 0.0 {
        // The surfaces become one, and what they carry themselves stays shared.
        for c in &copies {
            out.skin.join(&c.moved());
            out.copies.extend(c.piece.copies.iter().map(|d| c.carry(d)));
        }
        // Leaves from one foot that rise steeply bend together. What lies on the ground stays there.
        let rise = |c: &Copied| c.piece.sways.as_ref().map(|s| (c.turn * (s.line[1] - s.line[0])).normalize_or_zero().y.asin().to_degrees());
        if copies.len() > 1
            && let Some(rises) = copies.iter().map(rise).collect::<Option<Vec<f32>>>()
            && rises.iter().sum::<f32>() > 50.0 * rises.len() as f32
        {
            let [wood, leaf] = [0, 1].map(|k| only(&out.skin.m, k));
            out.sways = Some(crate::parts::fan(&wood, &leaf));
        }
        if let [c] = copies.as_slice() {
            // One thing that was only put somewhere is still the same thing.
            let go = |p: Vec3| c.at + c.turn * (p * c.size);
            out.sways = c.piece.sways.clone().map(|mut s| {
                s.line.iter_mut().for_each(|p| *p = go(*p));
                s.radius.iter_mut().for_each(|r| *r *= c.size.x);
                s
            });
            out.still = c.piece.still;
        }
    } else {
        out.copies = copies;
    }
    Ok(out)
}

fn title(name: &str) -> String {
    name.split('_').map(|w| w.chars().next().map_or(String::new(), |c| c.to_uppercase().collect::<String>() + &w[c.len_utf8()..])).collect()
}

/// Says what a thing is in an export, and whether its copies keep still in the wind.
pub(super) fn part(b: &Block) -> Res<Thing> {
    let mut out = b.own("what")?;
    let called: Vec<&str> = match b.inputs.get("called") {
        Some(NodeInput::Text(t)) => vec![t],
        Some(NodeInput::List(l)) => l.iter().filter_map(|n| if let NodeInput::Text(t) = n { Some(t.as_str()) } else { None }).collect(),
        _ => vec![],
    };
    if let Some(last) = called.len().checked_sub(1) {
        out.called = Some(called[(b.number("pick", 0.0)?.max(0.0) as usize).min(last)].into());
        out.lines.iter_mut().chain(&mut out.wood).for_each(|l| l.called = out.called.clone());
    }
    if b.number("still", 0.0)? > 0.0 {
        // What it carries as well: merged with others, only the copies are left of it.
        out.still = true;
        out.copies.iter_mut().for_each(|c| c.still = true);
    }
    if b.number("limbs", 0.0)? > 0.0 {
        out.limbs = out.lines.iter().zip(&out.spans).filter(|(_, s)| s.1 > s.0).map(|(l, s)| Limb { line: l.at.clone(), thick: l.thick.iter().map(|r| r.max(1e-4)).collect(), span: *s }).collect();
        out.sways = None;
    }
    Ok(out)
}

pub(super) fn merge(b: &Block) -> Res<Thing> {
    let mut out = Thing { firm: true, ..Default::default() };
    for name in b.names("of")? {
        let t = b.scope.thing(name)?;
        out.firm &= t.still || t.firm || (t.skin.m.indices.is_empty() && t.solid.is_none());
        let first = out.skin.m.positions.len() as u32;
        out.limbs.extend(t.limbs.iter().map(|l| Limb { span: (l.span.0 + first, l.span.1 + first), ..l.clone() }));
        out.skin.join(&t.meshed());
        out.copies.extend(t.copies.iter().cloned());
        out.set.extend(t.set.iter().cloned());
        out.points.extend(t.points.iter().cloned());
        out.lines.extend(t.lines.iter().cloned());
        if out.wood.is_empty() {
            out.bark = t.bark.clone();
        }
        out.wood.extend(t.wood.iter().cloned());
        // What is told to keep still does not make the others sway along its line.
        if out.sways.is_none() && !t.still {
            out.sways = t.sways.clone();
        }
    }
    if b.number("fuse", 0.0)? > 0.0 {
        out.skin = out.whole().into_owned();
        out.copies.clear();
    }
    out.firm &= !out.skin.m.indices.is_empty();
    Ok(out)
}

/// Pieces that fill a face without overlapping. They start in rough rows, and shift until each sits in the middle of its room.
pub(super) fn voronoi(b: &Block) -> Res<Thing> {
    let nowhere = Place::default();
    let (w, h) = (b.item("size", 0, 1.0)?.num(&nowhere), b.item("size", 1, 1.0)?.num(&nowhere));
    let (pw, ph) = (b.item("piece", 0, 0.3)?, b.item("piece", 1, 0.2)?);
    let (gap, depth) = (b.number("gap", 0.01)?, b.formula("depth", 0.0)?);
    let mut rng = sylva_core::LineageRng::new(b.seed);
    // Middle and shape (how much wider than high) of each.
    let mut mid: Vec<(Vec2, f32)> = Vec::new();
    let mut y = 0.0;
    while y < h {
        let p = |x: f32, r: &mut sylva_core::LineageRng| Place { element: r.next_u64(), ..Default::default() }.at(Vec3::new(x, y, 0.0));
        let row = ph.num(&p(0.0, &mut rng)).max(0.01).min(h - y).max(0.01);
        let mut x = -rng.next_f32() * 0.5 * pw.num(&p(0.0, &mut rng));
        while x < w {
            let wide = pw.num(&p(x, &mut rng)).max(0.01);
            // Courses are only roughly level: a high stone reaches into the next.
            let high = ph.num(&p(x, &mut rng)).max(0.01);
            let m = Vec2::new((x + wide * 0.5).clamp(0.0, w), (y + row * 0.5 + 0.4 * row * rng.signed()).clamp(0.0, h));
            mid.push((m, (wide / high).clamp(0.5, 3.0)));
            x += wide;
        }
        y += row;
    }
    let room = |mid: &[(Vec2, f32)], i: usize| {
        let (c, shape) = mid[i];
        let mut poly = vec![Vec2::ZERO, Vec2::new(w, 0.0), Vec2::new(w, h), Vec2::new(0.0, h)];
        for (k, &(o, s)) in mid.iter().enumerate() {
            let d = o - c;
            if k == i || d.length_squared() > (w * w).min(4.0) || d == Vec2::ZERO {
                continue;
            }
            // Halfway, as measured by wide stones: neighbours beside push less than those above.
            let shape = 0.5 * (shape + s);
            let n = Vec2::new(d.x, d.y * shape * shape);
            let at = c + d * 0.5;
            let mut cut = Vec::with_capacity(poly.len() + 1);
            for j in 0..poly.len() {
                let (p, q) = (poly[j], poly[(j + 1) % poly.len()]);
                let (dp, dq) = ((p - at).dot(n), (q - at).dot(n));
                if dp <= 0.0 {
                    cut.push(p);
                }
                if (dp < 0.0) != (dq < 0.0) && dp != dq {
                    cut.push(p + (q - p) * (dp / (dp - dq)));
                }
            }
            poly = cut;
            if poly.len() < 3 {
                break;
            }
        }
        poly
    };
    let middle = |poly: &[Vec2]| {
        let (mut sum, mut area) = (Vec2::ZERO, 0.0);
        for k in 1..poly.len().max(2) - 1 {
            let a = (poly[k] - poly[0]).perp_dot(poly[k + 1] - poly[0]);
            sum += (poly[0] + poly[k] + poly[k + 1]) / 3.0 * a;
            area += a;
        }
        (area > 1e-8).then(|| (sum / area, area * 0.5))
    };
    // Few rounds: many would make a honeycomb.
    for _ in 0..2 {
        let next: Vec<_> = (0..mid.len()).into_par_iter().filter_map(|i| Some((middle(&room(&mid, i))?.0, mid[i].1))).collect();
        mid = next;
    }
    let n = mid.len();
    let points = (0..n)
        .into_par_iter()
        .filter_map(|i| {
            let poly = room(&mid, i);
            let (c, area) = middle(&poly)?;
            let mut line: Vec<Vec2> = poly.iter().map(|p| Vec2::new(c.x - p.x, p.y - c.y)).collect();
            // Seen from the front the piece's own first axis runs to the left, so this turned the outline round.
            line.reverse();
            let shrink = gap * 0.5;
            let line: Vec<Vec2> = line.iter().map(|p| *p * (1.0 - shrink / p.length().max(shrink * 2.0))).collect();
            let place = Place { element: splitmix64(b.seed ^ i as u64), ..Default::default() }.with(I, i as f32).with(N, n as f32);
            let at = Vec3::new(c.x - w * 0.5, c.y, 0.0);
            let at = at + Vec3::Z * depth.num(&place.at(at));
            Some(Point { at, out: Vec3::Z, up: Vec3::Y, place: place.at(at).with(sylva_core::formula::R, area.sqrt()), outline: Some(Arc::new(line)), under: None, bark: false, seat: None })
        })
        .collect();
    Ok(Thing { points, ..Default::default() })
}
