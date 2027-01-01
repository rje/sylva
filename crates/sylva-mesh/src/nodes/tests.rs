use super::*;

fn build(recipe: &SpeciesRecipe, seed: u64, age: f32, season: Season, draft: bool) -> Built {
    super::build(recipe, seed, age, season, draft).0
}

fn thing(text: &str) -> Res<Thing> {
    let group: NodeGraph = toml::from_str(text).unwrap();
    let recipe = sylva_core::SpeciesRecipe::from_toml(include_str!("../../../../recipes/amanita_mushroom.toml")).unwrap();
    sylva_core::form_nodes::check(&group, std::iter::empty())?;
    let world = World { recipe: &recipe, draft: false, needs: Mutex::default(), users: Mutex::default() };
    let scope = Scope { world: &world, group: &group, given: HashMap::new(), outline: None, seed: 3, deep: 0, stand: Stand::HOME, above: None, made: Mutex::default(), pieces: Mutex::default(), known: Mutex::default() };
    scope.thing("out").map(Arc::unwrap_or_clone)
}

fn volume(s: &Skin) -> f32 {
    s.m.indices.as_chunks::<3>().0.iter().map(|t| {
        let [a, b, c] = t.map(|i| s.m.positions[i as usize]);
        a.dot(b.cross(c)) / 6.0
    }).sum()
}

/// Every edge has as many faces one way as the other.
fn closed(s: &Skin) -> bool {
    let mut open: HashMap<(u32, u32), i32> = HashMap::new();
    for t in s.m.indices.as_chunks::<3>().0 {
        for k in 0..3 {
            let (a, b) = (s.weld[t[k] as usize], s.weld[t[(k + 1) % 3] as usize]);
            if a != b {
                *open.entry((a.min(b), a.max(b))).or_default() += if a < b { 1 } else { -1 };
            }
        }
    }
    open.values().all(|n| *n == 0)
}

#[test]
fn a_sweep_is_closed_and_has_its_volume() {
    let t = thing("bow = { op = \"line\", length = 2, rise = 90, steps = 4 }\nout = { op = \"sweep\", line = \"@bow\", radius = 0.5, sides = 64, panels = [4, 0.7] }").unwrap();
    assert!(closed(&t.skin));
    let v = volume(&t.skin);
    assert!((v - std::f32::consts::PI * 0.5).abs() < 0.02, "{v}");
}

#[test]
fn a_sheet_with_two_sides_is_closed_and_its_sides_look_apart() {
    let t = thing(r#"
middle = { op = "line", length = 1, rise = "90 - 200 * t * t", steps = 8 }
sheet = { op = "sweep", line = "@middle", panels = 2, sides = 6, section = ["(0.5 - q) * (1 - 2 * k)", "-0.01 * sin(3.1416 * q) * (0.5 - k)"] }
out = { op = "displace", what = "@sheet", along = "way", by = "0.2 * t * t * (noise(4 * x, 1) - 0.5)" }
"#).unwrap();
    assert!(closed(&t.skin));
    assert!(volume(&t.skin) > 0.0);
    let m = &t.skin.m;
    let wrong = m.indices.as_chunks::<3>().0.iter().filter(|t| {
        let [a, b, c] = t.map(|i| m.positions[i as usize]);
        (b - a).cross(c - a).normalize_or_zero().dot(t.iter().map(|i| m.normals[*i as usize]).sum::<Vec3>() / 3.0) < -0.2
    });
    assert_eq!(wrong.count(), 0);
}

#[test]
fn a_turned_outline_with_thickness_is_closed() {
    let t = thing("cap = { op = \"line\", length = 1, rise = \"-90 * t\", wide = 0.5 }\nout = { op = \"revolve\", line = \"@cap\", thick = \"0.02 + 0.05 * (1 - t)\", sides = 24 }").unwrap();
    assert!(closed(&t.skin) && volume(&t.skin) > 0.0);
}

#[test]
fn places_lie_on_the_surface_as_drawn() {
    let t = thing("cap = { op = \"line\", length = 1, rise = \"-90 * t\" }\nball = { op = \"revolve\", line = \"@cap\", thick = 0.05, sides = 24 }\nat = { op = \"points\", on = \"@ball\", count = 50, at = { t = \"rand(0.05, 0.95)\", a = \"rand(0, 1)\" } }\nout = { op = \"merge\", of = [\"@at\", \"@ball\"] }").unwrap();
    assert_eq!(t.points.len(), 50);
    for p in &t.points {
        let near = t.skin.m.indices.as_chunks::<3>().0.iter().map(|k| {
            let [a, b, c] = k.map(|i| t.skin.m.positions[i as usize]);
            let n = (b - a).cross(c - a).normalize_or_zero();
            let inside = [(a, b), (b, c), (c, a)].iter().all(|(a, b)| (*b - *a).cross(p.at - *a).dot(n) > -1e-3);
            if inside { (p.at - a).dot(n).abs() } else { 1.0 }
        }).fold(1.0, f32::min);
        assert!(near < 4e-3, "{near} m off");
    }
}

#[test]
fn a_solid_is_closed_and_wears_at_its_edges() {
    let of = |steps: u32| thing(&format!("a = {{ op = \"solid\", inside = \"0.4 - max(abs(x), abs(y), abs(z))\", low = [-0.6, -0.6, -0.6], high = [0.6, 0.6, 0.6], cell = 0.04 }}\nout = {{ op = \"wear\", what = \"@a\", steps = {steps} }}")).unwrap().meshed().into_owned();
    let (new, old) = (of(0), of(20));
    assert!(closed(&new) && closed(&old));
    let far = |s: &Skin| s.m.positions.iter().map(|p| p.length()).fold(0.0, f32::max);
    assert!((volume(&new) - 0.512).abs() < 0.01);
    assert!(far(&old) < far(&new) - 0.05, "corners go");
    assert!(volume(&old) > 0.42, "the rest stays");
}

const CUBE: &str = "a = { op = \"solid\", inside = \"0.4 - max(abs(x), abs(y), abs(z))\", low = [-0.6, -0.6, -0.6], high = [0.6, 0.6, 0.6], cell = 0.04 }\n";
const ROD: &str = "l = { op = \"line\", start = \"rgb(0, -1, 0)\", length = 2, rise = 90, steps = 4, thick = 0.1 }\nrod = { op = \"sweep\", line = \"@l\", sides = 24 }\n";

#[test]
fn solids_and_surfaces_blend() {
    let of = |inputs: &str| thing(&format!("{CUBE}{ROD}out = {{ op = \"blend\", {inputs}, cell = 0.02 }}")).unwrap().meshed().into_owned();
    let (cube, rod) = (0.512, 0.0314);
    let all = [of("of = [\"@a\", \"@rod\"]"), of("of = \"@a\", cut = \"@rod\""), of("of = \"@a\", within = \"@rod\""), of("of = [\"@a\", \"@rod\"], soft = 0.15")];
    assert!(all.iter().all(closed));
    let [both, holed, core, soft] = all.each_ref().map(volume);
    assert!((both - cube - 2.0 * rod * 0.6).abs() < 0.015, "{both}");
    assert!((holed - cube + 0.8 * rod).abs() < 0.015, "{holed}");
    assert!((core - 0.8 * rod).abs() < 0.006, "{core}");
    assert!(soft > both + 0.002, "a wide seam fills the corner");
}

#[test]
fn what_breaks_keeps_its_volume() {
    let t = thing(&format!("{CUBE}out = {{ op = \"fracture\", what = \"@a\", size = 0.4, cell = 0.02 }}")).unwrap();
    assert!(t.copies.len() > 5 && t.copies.len() == t.points.len());
    let pieces: Vec<Skin> = t.copies.iter().map(Copied::moved).collect();
    assert!(pieces.iter().all(closed));
    let sum: f32 = pieces.iter().map(volume).sum();
    // The edges are round, a cell or two wide.
    assert!((0.43..0.513).contains(&sum), "{sum} of 0.512");
    let one = thing(&format!("{CUBE}b = {{ op = \"fracture\", what = \"@a\", size = 0.4, cell = 0.02 }}\nout = {{ op = \"merge\", of = \"@b\", fuse = true }}")).unwrap();
    // Another block draws other pieces.
    assert!(one.copies.is_empty() && (volume(&one.skin) - sum).abs() < 0.03);
}

#[test]
fn what_falls_lies_flat_and_on_top_of_each_other() {
    let t = thing(r#"
brick = { op = "solid", inside = "min(0.3 - abs(x), 0.05 - abs(y), 0.15 - abs(z))", low = [-0.4, -0.1, -0.2], high = [0.4, 0.1, 0.2], cell = 0.02 }
at = { op = "points", count = 3, at = { x = "0.02 * i", y = "1 + i", z = 0 } }
two = { op = "copy", what = "@brick", at = "@at", lean = 25, turn = 40 }
out = { op = "settle", what = "@two" }
"#).unwrap();
    let tall = |c: &Copied| c.moved().m.positions.iter().fold((f32::INFINITY, f32::NEG_INFINITY), |(a, b), p| (a.min(p.y), b.max(p.y)));
    let mut all: Vec<(f32, f32)> = t.copies.iter().map(tall).collect();
    all.sort_by(|a, b| a.0.total_cmp(&b.0));
    assert!(all[0].0.abs() < 0.01, "{all:?}");
    assert!(all.iter().all(|(low, high)| high - low < 0.2), "each lies on its broad side: {all:?}");
    assert!(all.last().unwrap().1 < 0.42, "{all:?}");
}

#[test]
fn a_coat_is_closed_and_lies_on_top() {
    let t = thing(&format!("{CUBE}out = {{ op = \"coat\", what = \"@a\", deep = 0.1 }}")).unwrap();
    assert!(closed(&t.skin));
    let v = volume(&t.skin);
    // The top is 0.8 by 0.8 metres; the layer reaches a little below it.
    assert!((0.05..0.1).contains(&v), "{v}");
    assert!(t.skin.m.positions.iter().all(|p| p.y > 0.3 && p.y < 0.52));
}

#[test]
fn packed_pieces_fill_the_face_and_do_not_overlap() {
    let t = thing("out = { op = \"voronoi\", size = [3, 1.2], piece = [0.3, 0.15], gap = 0 }").unwrap();
    let sum: f32 = t.points.iter().map(|p| {
        let l = p.outline.as_ref().unwrap();
        (0..l.len()).map(|k| l[k].perp_dot(l[(k + 1) % l.len()])).sum::<f32>() * 0.5
    }).sum();
    assert!((sum - 3.6).abs() < 0.25, "{sum} of 3.6 square metres");
}

#[test]
fn mistakes_are_named() {
    let wrong = |t: &str| thing(t).err().unwrap();
    assert!(wrong("out = { op = \"line\", lenght = 2 }").contains("lenght"));
    assert!(wrong("bow = { op = \"line\" }\nout = { op = \"sweep\", line = \"@bwo\" }").contains("did you mean `bow`"));
    assert!(wrong("a = { op = \"merge\", of = \"@out\" }\nout = { op = \"merge\", of = \"@a\" }").contains("circle"));
    assert!(wrong("out = { op = \"lnie\" }").contains("did you mean `line`"));
    assert!(wrong("wide = 2\nout = { op = \"line\", length = \"wdie * 3\" }").contains("out.length: nothing is called `wdie`; did you mean `wide`"));
    assert!(wrong("group = { a = 1 }\nout = { op = \"line\" }").contains("nodes.group"));
    assert!(wrong("out = { op = \"line\", length = \"2 *\" }").contains("out.length"));
    assert!(wrong("val = { op = \"pattern\", kind = \"nosie\" }\nout = { op = \"line\", length = \"val\" }").contains("`nosie` is not one of noise"));
    assert!(wrong("val = { op = \"pattern\" }\nout = { op = \"sweep\", line = \"@val\" }").contains("`val` is a value, not a thing"));
    assert!(wrong("val = { op = \"line\" }\nout = { op = \"line\", length = \"2 * val\" }").contains("`val` makes a thing, not a value"));
    assert!(wrong("p = 2\nout = { op = \"line\", length = \"p\" }").contains("`p` already has a meaning"));
}

/// The value `val` of a graph, at places along `x`.
fn values(text: &str) -> Vec<f32> {
    let group: NodeGraph = toml::from_str(&format!("{text}\nout = {{ op = \"line\" }}")).unwrap();
    let recipe = sylva_core::SpeciesRecipe::from_toml(include_str!("../../../../recipes/amanita_mushroom.toml")).unwrap();
    sylva_core::form_nodes::check(&group, std::iter::empty()).unwrap();
    let world = World { recipe: &recipe, draft: false, needs: Mutex::default(), users: Mutex::default() };
    let scope = Scope { world: &world, group: &group, given: HashMap::new(), outline: None, seed: 3, deep: 0, stand: Stand::HOME, above: None, made: Mutex::default(), pieces: Mutex::default(), known: Mutex::default() };
    let f = Field::new(&scope.value("val").unwrap());
    (0..40).map(|k| f.num(&Place { element: k, ..Default::default() }.at(Vec3::X * k as f32 * 0.1).facing(Vec3::Y).with(0, k as f32 / 40.0))).collect()
}

#[test]
fn a_value_block_is_the_formula_it_stands_for() {
    for (block, formula) in [
        ("{ op = \"pattern\", frequency = 1.7 }", "noise(x * 1.7, y * 1.7, z * 1.7)"),
        ("{ op = \"pattern\", kind = \"cells\", at = [\"x\", 2, 0], give = \"border\" }", "cells(x, 2, 0).y"),
        ("{ op = \"random\", low = 2, high = 5 }", "rand(2, 5)"),
        ("{ op = \"random\", low = 2, high = 5, per = \"group\" }", "draw(2, 5)"),
        ("{ op = \"mix\", a = 1, b = \"x\", by = \"t\" }", "mix(1, x, t)"),
        ("{ op = \"measure\", what = \"up\", fit = [0.5, 2] }", "smooth(0.5, 2, ny)"),
    ] {
        assert_eq!(values(&format!("val = {block}")), values(&format!("val = \"{formula}\"")), "{block}");
    }
    assert_eq!(values("val = { op = \"ramp\", keys = [[0, 1], [1, 3]] }"), values("val = [[0, 1], [1, 3]]"));
}

#[test]
fn a_thing_can_be_measured() {
    let wall = "wall = { op = \"solid\", inside = \"max(1 - x, x - 3)\", low = [-1, -1, -1], high = [5, 1, 1], cell = 0.05 }";
    // Inside to x = 1, then a gap of two metres.
    let d = values(&format!("{wall}\nval = {{ op = \"measure\", what = \"distance\", to = \"@wall\" }}"));
    assert!((d[5] + 0.5).abs() < 0.03 && (d[15] - 0.5).abs() < 0.03 && (d[25] - 0.5).abs() < 0.03, "{d:?}");
    let at = values("dots = { op = \"points\", count = 40, at = { x = \"i * 0.31\", y = \"rand(0, 1)\", z = 2 } }\nval = { op = \"measure\", what = \"distance\", to = \"@dots\" }");
    assert!(at.iter().all(|d| (2.0..2.7).contains(d)), "{at:?}");
}

#[test]
fn a_bent_thing_follows_its_line() {
    let t = thing("up = { op = \"line\", length = 1, rise = 90, steps = 20 }\nrod = { op = \"sweep\", line = \"@up\", radius = 0.02, rings = 20 }\nway = { op = \"line\", length = 1, rise = \"90 - 90 * t\", steps = 20 }\nout = { op = \"bend\", what = \"@rod\", along = \"@way\" }").unwrap();
    let hi = t.skin.m.positions.iter().fold(Vec3::MIN, |a, p| a.max(*p));
    // A quarter of a circle is as high as it is wide: 2 / pi of its length.
    assert!((hi.y - 0.64).abs() < 0.04 && (hi.z - 0.64).abs() < 0.04, "{hi}");
}

#[test]
fn copies_keep_apart_and_turn_to_the_sky() {
    let t = thing("rod = { op = \"line\", length = 1 }\nball = { up = { op = \"line\", length = 0.1 }, out = { op = \"sweep\", line = \"@up\", radius = 0.01 } }\nat = { op = \"points\", count = 40, at = { x = \"rand(0, 1)\", z = \"rand(0, 1)\" } }\nout = { op = \"copy\", what = \"@ball\", at = \"@at\", lean = \"rand(-60, 60)\", upright = 1, apart = [0.2, 1], variants = 2 }").unwrap();
    assert!(t.copies.len() > 5, "{}", t.copies.len());
    for (i, a) in t.copies.iter().enumerate() {
        assert!((a.turn * Vec3::Y).distance(Vec3::Y) < 1e-3);
        assert!(t.copies[..i].iter().all(|b| a.at.distance(b.at) > 0.19));
    }
    // Two kinds serve them all.
    let kinds: std::collections::HashSet<_> = t.copies.iter().map(|c| Arc::as_ptr(&c.piece)).collect();
    assert!(kinds.len() <= 2, "{}", kinds.len());
}

#[test]
fn a_group_may_copy_itself_until_it_ends() {
    let tree = |end: &str| format!("one = {{ op = \"points\" }}\nout = {{ op = \"copy\", what = \"@stem\", at = \"@one\", with = {{ deep = 0 }} }}\n[stem]\ntwo = \"2 * (deep < {end})\"\nline = {{ op = \"line\", length = 1, rise = 90 }}\nwood = {{ op = \"sweep\", line = \"@line\", radius = 0.02 }}\nends = {{ op = \"points\", on = \"@line\", count = \"two\", at = {{ t = 1, a = \"i / n\" }} }}\nmore = {{ op = \"copy\", what = \"@stem\", at = \"@ends\", with = {{ deep = \"deep + 1\" }}, turn = 180, lean = -60 }}\nout = {{ op = \"merge\", of = [\"@wood\", \"@more\"] }}\n");
    fn count(t: &Thing) -> usize { t.copies.iter().map(|c| 1 + count(&c.piece)).sum() }
    let t = thing(&tree("3")).unwrap();
    assert_eq!(count(&t), 1 + 2 + 4 + 8);
    assert!(thing(&tree("99")).err().unwrap().contains("copies itself for ever"));
}

#[test]
fn a_line_ends_where_it_is_told_and_a_sheet_is_split() {
    let t = thing("up = { op = \"line\", length = 1, rise = 60, steps = 8, until = 2 }\nout = { op = \"sheet\", line = \"@up\", left = 0.2, right = 0.2, cuts = 6, cut = 0.8, gap = 0.3 }").unwrap();
    assert!((t.lines[0].at.last().unwrap().y - 2.0).abs() < 1e-3);
    let area = |s: &Skin| s.m.indices.as_chunks::<3>().0.iter().map(|t| { let [a, b, c] = t.map(|i| s.m.positions[i as usize]); (b - a).cross(c - a).length() * 0.5 }).sum::<f32>();
    let whole = thing("up = { op = \"line\", length = 1, rise = 60, steps = 8, until = 2 }\nout = { op = \"sheet\", line = \"@up\", left = 0.2, right = 0.2 }").unwrap();
    assert!(area(&t.skin) < 0.95 * area(&whole.skin), "{} of {}", area(&t.skin), area(&whole.skin));
}

#[test]
fn young_plants_hold_together_like_grown_ones() {
    let recipe = SpeciesRecipe::from_toml(include_str!("../../../../recipes/ember_tree.toml")).unwrap();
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
    let recipe = SpeciesRecipe::from_toml(include_str!("../../../../recipes/crystal_tree.toml")).unwrap();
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

/// Stems of their own colour, leaves on a trunk, small things on long threads.
#[test]
fn parts_stay_on_their_limbs_in_a_gale() {
    use sylva_core::wind::{Address, Point, Pose, Wind, move_point};
    let texts = [
        include_str!("../../../../recipes/banana_plant.toml"),
        include_str!("../../../../recipes/sacred_lotus.toml"),
        include_str!("../../../../recipes/tendril_shrub.toml"),
    ];
    for text in texts {
        let recipe = SpeciesRecipe::from_toml(text).unwrap();
        let a = crate::plant(&recipe, recipe.default_seed, recipe.age, Season::Summer, crate::MeshOptions::hero_with_tex(64).without_lods());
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
            if let (Some(limb), true) = (limb, *hold != sylva_core::Hold::Limb) {
                let foot = points().min_by(|a, b| a.0.length().total_cmp(&b.0.length())).unwrap();
                let v = at.transform_point3(foot.0);
                worst = worst.max(moved(foot).distance(go(v, a.wind.wood(*limb, *t)) - v));
            }
        }
        assert!(worst < 0.004 && far > 0.1, "{}: a part comes {:.1} mm off its limb, and the farthest goes {far:.2} m", recipe.id, worst * 1e3);
    }
}

#[test]
fn the_fold_of_a_sheet_is_in_degrees() {
    for more in ["", ", columns = 4", ", cuts = 3, cut = 0"] {
        let t = thing(&format!("up = {{ op = \"line\", length = 1, rise = 90 }}\nout = {{ op = \"sheet\", line = \"@up\", left = 0.1, right = 0.1, fold = 45{more} }}")).unwrap();
        // The upper side of a line that stands looks to -Z.
        let far = t.skin.m.positions.iter().map(|p| (p.z + p.x.abs()).abs()).fold(0.0, f32::max);
        assert!(far < 1e-3, "{more}: {far}");
    }
}

#[test]
fn parts_that_touch_along_an_edge_share_no_edge_of_four_faces() {
    let t = thing("out = { op = \"solid\", inside = \"max(0.4 - max(abs(x + 0.5), abs(y + 0.5)), 0.4 - max(abs(x - 0.4), abs(y - 0.4)))\", cell = 0.1 }").unwrap();
    let skin = t.meshed();
    let mut faces: HashMap<(u32, u32), i32> = HashMap::new();
    for t in skin.m.indices.as_chunks::<3>().0 {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            *faces.entry((a.min(b), a.max(b))).or_default() += 1;
        }
    }
    assert!(!faces.is_empty() && faces.values().all(|n| *n == 2));
}

#[test]
fn a_leaf_has_a_picture_of_its_own() {
    let mut recipe = sylva_core::SpeciesRecipe::from_toml(include_str!("../../../../recipes/agave.toml")).unwrap();
    recipe.nodes = Some(toml::from_str("out = { op = \"paint\", what = \"@blade\", to = \"leaf\", tile = 1, colour = \"rgb(u > 0.5, 0, 0)\", through = 0.2 }\nblade = { op = \"solid\", inside = \"0.5 - r\" }").unwrap());
    let set = crate::textures::bake_textures(&recipe, Season::Summer, 1, 128);
    let red = |b: &sylva_core::ImageBuf, x: usize| b.data[(64 * 128 + x) * 4];
    assert!(red(&set.leaf_albedo, 20) < 5 && red(&set.leaf_albedo, 100) > 250 && (50..53).contains(&set.leaf_sss.data[0]));
    assert!(red(&set.bark_albedo, 20).abs_diff(red(&set.bark_albedo, 100)) < 60, "the leaf's picture is on the bark");
}

#[test]
fn the_axis_of_a_plant_follows_its_trunk() {
    let mut recipe = SpeciesRecipe::from_toml(include_str!("../../../../recipes/amanita_mushroom.toml")).unwrap();
    let text = "line = { op = \"line\", length = 5, steps = 20, rise = 70, thick = 0.1 }\nout = { op = \"sweep\", line = \"@line\" }";
    recipe.nodes = Some(toml::from_str(text).unwrap());
    recipe.growth.trunk_radius = 0.1;
    let (graph, _, _) = build(&recipe, 1, 1.0, Season::Summer, false);
    let axis = graph.branches.points(sylva_core::BranchId(0));
    assert!(axis[axis.len() - 1].z > 1.5, "{axis:?}");
}

#[test]
fn what_keeps_still_does_so_among_others() {
    let t = thing("at = { op = \"points\", count = 3 }\nball = { op = \"solid\", inside = \"1 - length(x, y, z)\", low = [-1.2, -1.2, -1.2], high = [1.2, 1.2, 1.2], cell = 0.3 }\nballs = { op = \"copy\", what = \"@ball\", at = \"@at\" }\nfirm = { op = \"part\", what = \"@balls\", still = true }\nout = { op = \"merge\", of = [\"@firm\"] }").unwrap();
    assert!(t.copies.len() == 3 && t.copies.iter().all(|c| c.still));
}

#[test]
fn a_count_alone_scatters_over_the_skin() {
    let t = thing("bow = { op = \"line\", length = 2, rise = 90, steps = 4 }\npole = { op = \"sweep\", line = \"@bow\", radius = 0.1 }\nout = { op = \"points\", on = \"@pole\", count = 200 }").unwrap();
    assert_eq!(t.points.len(), 200);
    let low = t.points.iter().filter(|p| p.at.y < 1.0).count();
    assert!((70..130).contains(&low), "{low} of 200 on the lower half");
    assert!(t.points.iter().any(|p| p.out.x > 0.5) && t.points.iter().any(|p| p.out.x < -0.5));
}

#[test]
fn wood_reaches_every_goal_from_the_nearest_foot() {
    let t = thing("feet = { op = \"points\", count = 3, at = { x = \"0.1 * i\", y = -0.05 } }\ngoals = { op = \"points\", count = 60, at = { x = \"rand(-1, 1)\", y = \"rand(1, 2)\", z = \"rand(-1, 1)\" } }\nwood = { op = \"reach\", from = \"@feet\", to = \"@goals\", thick = \"0.002 * 10 ^ p\", low = \"r\" }\nskin = { op = \"sweep\", line = \"@wood\", sides = \"5 + 4 * (r > 0.008)\", angle = \"a + 0.137 * i\" }\nstems = { op = \"part\", what = \"@skin\", limbs = true }\nout = { op = \"merge\", of = [\"@goals\", \"@stems\"] }").unwrap();
    assert!(closed(&t.skin));
    for g in &t.points {
        assert!(t.lines.iter().any(|l| l.at.last().unwrap().distance(g.at) < 1e-4), "nothing ends at {}", g.at);
    }
    let thick = t.lines.iter().map(|l| l.thick[0]).fold(0.0, f32::max);
    assert!((thick - 0.02).abs() < 1e-4, "{thick}");
    // Every stem holds its own stretch of the skin.
    assert_eq!(t.limbs.len(), t.lines.len());
    assert_eq!(t.limbs.iter().map(|l| (l.span.1 - l.span.0) as usize).sum::<usize>(), t.skin.m.positions.len());
}

#[test]
fn a_place_knows_how_many_things_lie_round_it() {
    let t = thing("up = { op = \"line\", length = 2, rise = 90, steps = 1 }\npost = { op = \"sweep\", line = \"@up\", radius = 0.5, sides = 16 }\ntwo = { op = \"points\", count = 2, at = { x = \"0.6 * i\" } }\nposts = { op = \"copy\", what = \"@post\", at = \"@two\" }\nin_ = { op = \"measure\", what = \"inside\", to = \"@posts\" }\nout = { op = \"points\", count = 4, at = { x = \"0.3 + 0.6 * k - 0.6 * (i > 2.5) * 4\", y = \"1\", k = \"i - 0.0\" }, face = \"rgb(in_, 1, 0)\" }").unwrap();
    let of: Vec<f32> = t.points.iter().map(|p| (p.out.x / p.out.y).round()).collect();
    assert_eq!(of, [2.0, 1.0, 0.0, 1.0], "{of:?}");
}

#[test]
fn what_hangs_plumb_does_not_lean_with_its_bearer() {
    let t = thing("down = { op = \"line\", length = 1, rise = -90 }\none = { op = \"points\" }\ncord = { op = \"sweep\", line = \"@down\", radius = 0.01 }\nup = { op = \"line\", length = 1, rise = 90 }\npost = { op = \"sweep\", line = \"@up\", radius = 0.01 }\nout = { op = \"copy\", what = \"@twig\", at = \"@one\", lean = 60, turn = 40 }\n[twig]\nout = { op = \"merge\", of = [\"@post\", \"@cords\"] }\ncords = { op = \"copy\", what = \"@cord\", at = \"@one\", plumb = true }").unwrap();
    let mut all = Vec::new();
    all.extend(spread(&t.copies));
    let cord = all.iter().find(|c| c.name == "Cord").unwrap();
    assert!((cord.turn * Vec3::Y).distance(Vec3::Y) < 1e-5, "{}", cord.turn * Vec3::Y);
}

fn shipped(id: &str, k: u64, age: f32) -> (PlantGraph, MeshData, Vec<PrototypeMesh>) {
    let r = SpeciesRecipe::from_toml(&std::fs::read_to_string(format!("../../recipes/{id}.toml")).unwrap()).unwrap();
    let seed = r.default_seed + k * 7919;
    build(&r.individual(seed), seed, age, r.season, false)
}

/// Shrubs whose bark once turned inside out: in tight bends of stems and roots, and on strips of loose bark.
#[test]
fn the_bark_of_shrubs_faces_outward() {
    for (id, k) in [("sagebrush", 5), ("sagebrush", 20), ("heather", 3), ("heather", 22), ("monstera", 4), ("common_lilac", 17), ("rosemary", 15), ("blackthorn", 14)] {
        let (_, m, _) = shipped(id, k, 1.0);
        let wrong = m.indices.as_chunks::<3>().0.iter().filter(|t| {
            let [a, b, c] = t.map(|i| m.positions[i as usize]);
            let n = t.iter().map(|&i| m.normals[i as usize]).sum::<Vec3>() / 3.0;
            (b - a).cross(c - a).normalize_or_zero().dot(n) < -0.2
        });
        assert_eq!(wrong.count(), 0, "{id} {k}");
    }
}

#[test]
fn shoots_and_bark_are_held_by_the_cane_that_bears_them() {
    for id in ["common_hazel", "red_osier_dogwood", "rosemary", "bramble"] {
        let (g, body, _) = shipped(id, 0, 1.0);
        let limbs = g.limbs.unwrap();
        let b = &limbs.branches;
        assert!(b.len() > 5 && limbs.body.len() == body.positions.len() && limbs.organs.len() == g.organs.len(), "{id}");
        assert!((0..b.len()).all(|i| b.parent[i].is_none_or(|p| (p.0 as usize) < i)), "{id}: bearers go first");
        assert!(limbs.body.iter().all(Option::is_some) && limbs.organs.iter().all(|o| o.0.is_some()), "{id}: nothing hangs in the air");
    }
    assert!(shipped("boxwood_hedge", 0, 1.0).0.limbs.is_none_or(|l| l.branches.is_empty()), "a clipped hedge stands as one block");
}

#[test]
fn pumpkins_rest_on_the_soil() {
    let mut seen = 0;
    for k in 0..8 {
        let (graph, _, parts) = shipped("pumpkin_vine", k, 1.0);
        let o = &graph.organs;
        for i in 0..o.len() {
            let part = &parts[o.proto_id[i].0 as usize];
            if part.foliage.indices.is_empty() && !part.accent.indices.is_empty() {
                let low = part.wood.positions.iter().chain(&part.accent.positions).map(|p| (o.position[i] + o.orientation[i].mul_vec3(*p * o.scale[i])).y).fold(f32::MAX, f32::min);
                assert!(low.abs() < 0.02, "plant {k}: {low}");
                seen += 1;
            }
        }
    }
    assert!(seen > 8, "{seen}");
}

/// Short bases that hold the stems of a clump together would tip over in the wind and take them along.
#[test]
fn a_stub_is_no_trunk() {
    for id in ["common_reed", "foxglove", "garden_tulip", "garden_carrot", "stemless_gentian"] {
        let limbs = shipped(id, 0, 1.0).0.limbs;
        assert!(limbs.is_none_or(|l| l.branches.is_empty() && l.organs.iter().all(|o| o.0.is_none())), "{id}: stems hang on the stub");
    }
}

/// The wind asks how thick a stem is, also where only the sweep says so.
#[test]
fn a_sweep_knows_how_thick_it_is() {
    for (radius, line) in [("radius = 0.2", ""), ("", "thick = 0.2")] {
        let t = thing(&format!("bow = {{ op = \"line\", length = 5, rise = 90, steps = 9{}{line} }}\nout = {{ op = \"sweep\", line = \"@bow\", sides = 40{}{radius} }}", if line.is_empty() { "" } else { ", " }, if radius.is_empty() { "" } else { ", " })).unwrap();
        let firm = &t.sways.as_ref().unwrap().radius;
        assert!(firm.len() == 10 && firm.iter().all(|r| (r - 0.2).abs() < 0.003), "{firm:?}");
    }
}

/// The wall behind a climber stands still and can be left out; shoots stand on the stems.
#[test]
fn climbers_grow_on_a_wall_that_can_go() {
    for id in ["english_ivy", "wisteria_vine", "honeysuckle", "rangoon_creeper"] {
        let text = std::fs::read_to_string(format!("{}/../../recipes/{id}.toml", env!("CARGO_MANIFEST_DIR"))).unwrap();
        let build = |support: &str| {
            let recipe = SpeciesRecipe::from_toml(&text.replace("support = 1", support)).unwrap();
            super::build(&recipe, 3, 1.0, Season::Spring, false).0
        };
        let (with, without) = (build("support = 1"), build("support = 0"));
        let low = |body: &MeshData| body.positions.iter().map(|p| p.z).fold(0.0, f32::min);
        // The stones lie in front of a slab. More of them than slab means that some lie in each other and flicker.
        let front = |z: f32| -> f32 {
            let faces = with.1.indices.chunks(3).map(|t| [0, 1, 2].map(|k| with.1.positions[t[k] as usize]));
            faces.filter(|t| t.iter().all(|p| (p.z - z).abs() < 1e-3)).map(|[a, b, c]| 0.5 * (b - a).cross(c - a).z).filter(|area| *area > 0.004).sum()
        };
        let share = front(0.0) / front(-0.008);
        assert!((0.88..0.97).contains(&share), "{id}: stones cover {share} of their wall");
        assert!(low(&with.1) < -0.2 && low(&without.1) > -0.15, "{id}: {} {}", low(&with.1), low(&without.1));
        assert!(with.0.limbs.as_ref().is_some_and(|l| l.body.iter().all(Option::is_none)), "{id}: the wall sways");
        for foot in without.0.organs.position.iter().step_by(23) {
            let near = without.1.positions.iter().map(|p| p.distance(*foot)).fold(f32::MAX, f32::min);
            assert!(near < 0.12, "{id}: a part {near} m from the nearest stem");
        }
    }
}

/// Lines are as wide as asked, stay above the ground once they have risen, and end where they come down.
#[test]
fn fitted_lines_are_as_wide_as_asked() {
    let line = "[arc]\nop = \"line\"\ncount = 3\nlength = 2\nsteps = 20\nrise = \"80 - 170 * t\"\nveer = \"120 * i\"\nstart = [0, -0.05, 0]\n";
    let g = |more: &str| thing(&format!("{line}[out]\nop = \"fit\"\nwhat = \"@arc\"\n{more}")).unwrap();
    let far = |t: &Thing| t.lines.iter().flat_map(|l| &l.at).map(|p| p.with_y(0.0).length()).fold(0.0, f32::max);
    assert!((far(&g("wide = 3")) - 3.0).abs() < 1e-3);
    let held = g("wide = 0.1\nsqueeze = [0.5, 2]\nlow = 0.01\nstop = \"(t > 0.3) * (y < 0.01)\"");
    assert!(far(&held) <= 0.1 + 1e-3);
    assert!(held.lines.iter().all(|l| l.at[0].y < 0.0 && l.at[2..].iter().all(|p| p.y >= 0.01 - 1e-5)));
}

#[test]
fn a_grown_line_can_be_kept_whole() {
    let grown = |keep: u32| {
        // All the goals lie to one side of the lower half of the post.
        let t = thing(&format!("post = {{ op = \"line\", length = 4, rise = 90, steps = 16 }}\ngoals = {{ op = \"points\", count = 60, at = {{ x = \"rand(1, 3)\", y = \"rand(1, 2)\", z = \"rand(-1, 1)\" }} }}\nout = {{ op = \"grow\", from = \"@post\", to = \"@goals\", step = 0.2, see = 5, near = 0.2, thick = 0.02, keep = {keep} }}")).unwrap();
        assert!(t.lines.len() > 5, "{} lines", t.lines.len());
        t.lines[0].at.last().unwrap().distance(Vec3::Y * 4.0)
    };
    assert!(grown(1) < 0.3, "the post ends {} m from its top", grown(1));
    assert!(grown(0) > 0.5, "without `keep` it goes where most goals are");
}

#[test]
fn a_thinner_crown_has_fewer_twigs_on_the_same_branches() {
    let mut r = SpeciesRecipe::from_toml(include_str!("../../../../recipes/silver_birch.toml")).unwrap();
    let full = crate::skeleton(&r, r.default_seed, 0.5, Season::Summer);
    r.foliage.canopy_density = 0.5;
    let thin = crate::skeleton(&r, r.default_seed, 0.5, Season::Summer);
    assert_eq!(thin.branches.pos, full.branches.pos);
    let share = thin.organs.len() as f32 / full.organs.len() as f32;
    assert!((0.4..0.6).contains(&share), "{share}");
}

#[test]
fn a_recipe_without_pictures_gets_plain_ones() {
    let mut recipe = sylva_core::SpeciesRecipe::from_toml(include_str!("../../../../recipes/amanita_mushroom.toml")).unwrap();
    recipe.nodes = None;
    for leaves in [false, true] {
        let [colour, ..] = tile(&recipe, if leaves { Sort::Leaf } else { Sort::Wood }, 3, Season::Summer, 128);
        assert!(colour.data.as_chunks::<4>().0.iter().any(|p| p[..3] != colour.data[..3]), "leaves {leaves}: one flat colour");
    }
}

#[test]
fn the_graph_says_how_bark_stands_out_and_what_colour_it_has() {
    let grown = |bark: &str| {
        let text = format!(
            r#"tall = {{ op = "line", length = 4, rise = 90, thick = 0.3 }}
skin = {{ op = "sweep", line = "@tall", join = true }}
{bark}"#
        );
        let mut recipe = sylva_core::SpeciesRecipe::from_toml(include_str!("../../../../recipes/european_beech.toml")).unwrap();
        recipe.nodes = Some(toml::from_str(&text).unwrap());
        crate::plant(&recipe, 1, 1.0, Season::Summer, crate::MeshOptions::HERO.without_lods()).skeleton_mesh
    };
    let wide = |m: &MeshData| {
        let r = m.positions.iter().filter(|p| (2.0..3.0).contains(&p.y)).map(|p| p.x.hypot(p.z)).collect::<Vec<_>>();
        r.iter().sum::<f32>() / r.len() as f32
    };
    let plain = grown("out = { op = \"merge\", of = \"@skin\" }");
    let shaped = grown("raised = { op = \"displace\", what = \"@skin\", by = \"0.04 * (y > 1.5)\" }\nout = { op = \"paint\", what = \"@raised\", colour = \"rgb(0.1, 0.5, 0.2)\" }");
    let more = wide(&shaped) - wide(&plain);
    assert!((more - 0.04).abs() < 0.004, "{more}");
    // The sweep's own radius may differ all round.
    let oval = grown("wood = { op = \"sweep\", line = \"@tall\", join = true, radius = \"r * (1 + 0.3 * wave(2 * a))\" }\nout = { op = \"merge\", of = \"@wood\" }");
    let r: Vec<f32> = oval.positions.iter().filter(|p| (2.0..3.0).contains(&p.y)).map(|p| p.x.hypot(p.z)).collect();
    let (low, high) = r.iter().fold((9.0f32, 0.0f32), |m, r| (m.0.min(*r), m.1.max(*r)));
    assert!((low - 0.21).abs() < 0.02 && (high - 0.39).abs() < 0.02, "{low} to {high}");
    let c = shaped.colors[shaped.colors.len() / 2];
    assert!(c.distance(Vec3::new(0.1, 0.5, 0.2)) < 0.02, "{c}");
}

#[test]
fn what_is_fused_to_bark_sits_on_it() {
    let text = r#"
tall = { op = "line", length = 4, rise = 90, thick = 0.3 }
skin = { op = "sweep", line = "@tall", join = true }
raised = { op = "displace", what = "@skin", by = 0.05 }
bark = { op = "paint", what = "@raised", colour = "rgb(0.1, 0.5, 0.2)" }
places = { op = "points", on = "@bark", spacing = 0.4, where = "(y > 1) * (y < 3)" }
chips = { op = "copy", what = "@chip", at = "@places", frame = "way", fuse = true }
out = { op = "merge", of = ["@bark", "@chips"] }
[chip]
middle = { op = "line", length = 0.1, rise = 90, steps = 4 }
sheet = { op = "sweep", line = "@middle", panels = 2, sides = 6, section = ["0.1 * (0.5 - q) * (1 - 2 * k)", "-0.004 * sin(3.1416 * q) * (0.5 - k)"] }
out = { op = "paint", what = "@sheet", to = "wood", colour = "mix(under, rgb(0.9, 0, 0), k)" }
"#;
    let mut recipe = sylva_core::SpeciesRecipe::from_toml(include_str!("../../../../recipes/european_beech.toml")).unwrap();
    recipe.nodes = Some(toml::from_str(text).unwrap());
    let m = crate::plant(&recipe, 1, 1.0, Season::Summer, crate::MeshOptions::HERO.without_lods()).skeleton_mesh;
    // Pieces come after the bark: 5 rows of 8 corners and 2 ends each.
    let first = m.colors.iter().position(|c| c.x > 0.8).expect("the inner side is red") as u32 - 4;
    let (mut outer, mut inner) = (0, 0);
    for t in m.indices.as_chunks::<3>().0.iter().filter(|t| t.iter().all(|i| *i >= first)) {
        let [a, b, c] = t.map(|i| m.positions[i as usize]);
        let out = (b - a).cross(c - a).dot(a.with_y(0.0));
        let side = |i: u32| m.colors[i as usize].x > 0.8;
        assert!((0.33..0.36).contains(&a.x.hypot(a.z)), "{a}");
        if (i32::from(side(t[0])) + i32::from(side(t[1])) + i32::from(side(t[2]))) % 3 != 0 || (b - a).cross(c - a).normalize().y.abs() > 0.9 {
            continue;
        }
        assert!(if side(t[0]) { out < 0.0 } else { out > 0.0 }, "{t:?} looks the wrong way");
        *(if side(t[0]) { &mut inner } else { &mut outer }) += 1;
    }
    assert!(outer > 100 && inner == outer, "{outer} outside, {inner} inside");
}

#[test]
fn a_seed_always_gives_the_same_pieces() {
    // Many groups side by side share a piece that hangs from the sky: which of them comes first must not matter.
    let hangs = r#"
flower = { bow = { op = "line", length = 0.1, steps = 6, toward = "-sky", pull = 0.8 }, out = { op = "sweep", line = "@bow", radius = 0.01 } }
twig = { rod = { op = "line", length = 0.5 }, along = { op = "points", on = "@rod", count = 4, at = { t = "(i + 1) / 4", a = "rand(0, 1)" } }, out = { op = "copy", what = "@flower", at = "@along", lean = 60, variants = 1 } }
at = { op = "points", count = 200, at = { x = "rand(0, 9)", z = "rand(0, 9)" } }
out = { op = "copy", what = "@twig", at = "@at", turn = "rand(0, 360)", lean = "rand(-90, 90)", with = { old = "rand(0, 1)" } }
"#;
    // One that holds its parts upright asks for the sky as well, without a word of it.
    let stands = hangs.replace(r#"bow = { op = "line", length = 0.1, steps = 6, toward = "-sky", pull = 0.8 }, out = { op = "sweep", line = "@bow", radius = 0.01 }"#, r#"rod = { op = "line", length = 0.1 }, tip = { op = "points", on = "@rod", count = 1, at = { t = 1 } }, out = { op = "copy", what = "@bud", at = "@tip", upright = 0.5 }"#)
        + "bud = { up = { op = \"line\", length = 0.02 }, out = { op = \"sweep\", line = \"@up\", radius = 0.01 } }";
    let all = |t: &Thing| {
        let mut out = Vec::new();
        out.extend(spread(&t.copies));
        out.iter().flat_map(|c| c.moved().m.positions).collect::<Vec<Vec3>>()
    };
    for text in [hangs, stands.as_str()] {
        let first = all(&thing(text).unwrap());
        assert!(first.len() > 1000);
        for _ in 0..10 {
            assert!(first == all(&thing(text).unwrap()));
        }
    }
}

/// Balls on two arms that end in nearly the same place: only one of them has room, and what the other carries goes with it.
#[test]
fn copies_keep_apart_across_the_whole_plant() {
    let ball = "up = { op = \"line\", length = 0.1 }, out = { op = \"sweep\", line = \"@up\", radius = 0.01 }";
    let text = |apart: &str| format!("both = {{ op = \"points\", count = 2, at = {{ x = \"0.01 * i\" }} }}
out = {{ op = \"copy\", what = \"@arm\", at = \"@both\" }}
bud = {{ {ball} }}
[arm]
up = {{ op = \"line\", length = 1 }}
tip = {{ op = \"points\", on = \"@up\", at = {{ t = 1 }} }}
out = {{ op = \"copy\", what = \"@ball\", at = \"@tip\"{apart} }}
[ball]
{}
tip = {{ op = \"points\", on = \"@up\", at = {{ t = 1 }} }}
skin = {{ op = \"sweep\", line = \"@up\", radius = 0.01 }}
buds = {{ op = \"copy\", what = \"@bud\", at = \"@tip\" }}
out = {{ op = \"merge\", of = [\"@skin\", \"@buds\"] }}", "up = { op = \"line\", length = 0.1 }");
    let left = |apart: &str| spread(&thing(&text(apart)).unwrap().copies).len();
    assert_eq!(left(""), 4);
    assert_eq!(left(", apart = [0.2, 1]"), 2);
}

#[test]
fn points_stand_on_copies_as_well() {
    let t = thing("at = { op = \"points\", count = 2, at = { x = \"3 * i\" } }\nball = { op = \"solid\", inside = \"1 - length(x, y, z)\", low = [-1.2, -1.2, -1.2], high = [1.2, 1.2, 1.2], cell = 0.3 }\nballs = { op = \"copy\", what = \"@ball\", at = \"@at\" }\nout = { op = \"points\", on = \"@balls\", spacing = 0.3 }").unwrap();
    let near = |x: f32| t.points.iter().filter(|p| (p.at.distance(Vec3::X * x) - 1.0).abs() < 0.2).count();
    assert!(near(0.0) > 40 && near(3.0) > 40 && near(0.0) + near(3.0) == t.points.len(), "{} {} of {}", near(0.0), near(3.0), t.points.len());
}
