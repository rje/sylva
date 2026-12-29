use super::*;

fn thing(text: &str) -> Res<Thing> {
    let group: NodeGraph = toml::from_str(text).unwrap();
    let recipe = sylva_core::SpeciesRecipe::from_toml(include_str!("../../../../recipes/amanita_mushroom.toml")).unwrap();
    sylva_core::form_nodes::check(&group, std::iter::empty())?;
    let world = World { recipe: &recipe, draft: false };
    let scope = Scope { world: &world, group: &group, given: HashMap::new(), outline: None, seed: 3, above: None, made: Mutex::default(), known: Mutex::default() };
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
    let world = World { recipe: &recipe, draft: false };
    let scope = Scope { world: &world, group: &group, given: HashMap::new(), outline: None, seed: 3, above: None, made: Mutex::default(), known: Mutex::default() };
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
