//! Builds a plant or thing from a graph of general operations. The design is in `docs/plans/nodes.md`.
//!
//! No operation here may know what it is making. A graph that needs that has found a missing operation.

mod arrange;
mod picture;
mod shape;
mod solid;

use crate::parts::Plant;
use glam::{Quat, Vec2, Vec3};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use sylva_core::formula::{Field, Formula, Names, Place, num};
use sylva_core::wind::Stem;
use sylva_core::{MeshData, NodeGraph, NodeInput, PlantGraph, PrototypeMesh, Season, SpeciesRecipe, TextureSet, hash_str, splitmix64};

/// What operations make and change. Any layer may be empty.
#[derive(Clone, Default)]
pub(crate) struct Thing {
    points: Vec<Point>,
    lines: Vec<Line>,
    skin: Skin,
    solid: Option<Arc<solid::Solid>>,
    copies: Vec<Copied>,
    /// The line along which it sways when it is copied.
    sways: Option<Stem>,
}

#[derive(Clone)]
struct Point {
    at: Vec3,
    out: Vec3,
    up: Vec3,
    place: Place,
    /// The room it has, around it and seen from outside; `edge` reads it.
    outline: Option<Arc<Vec<Vec2>>>,
}

#[derive(Clone, Default)]
struct Line {
    at: Vec<Vec3>,
    /// The side that a sheet along it turns up.
    up: Vec<Vec3>,
    thick: Vec<f32>,
    place: Place,
}

/// A surface, with what formulas may ask at every corner.
#[derive(Clone, Default)]
struct Skin {
    m: MeshData,
    place: Vec<Place>,
    /// Corners at one place that differ in their chart share a number here.
    weld: Vec<u32>,
    /// The rows and columns of a swept surface, to find places on it.
    grid: Vec<Grid>,
}

#[derive(Clone)]
struct Grid {
    /// Which side (0 or 1) and how far along each row is, and its first corner.
    rows: Vec<(f32, f32, u32)>,
    /// Corners from one panel's edge to the other's, and panels.
    across: usize,
    panels: usize,
}

#[derive(Clone)]
struct Copied {
    piece: Arc<Thing>,
    name: String,
    at: Vec3,
    turn: Quat,
    size: Vec3,
    tint: f32,
    /// Does not bend in the wind, nor does what it carries.
    still: bool,
}

type Res<T> = Result<T, String>;

/// What every block can see.
struct World<'a> {
    recipe: &'a SpeciesRecipe,
    draft: bool,
}

/// One run of a group: its blocks, the values handed to it, and what it made so far.
struct Scope<'a> {
    world: &'a World<'a>,
    group: &'a NodeGraph,
    given: HashMap<String, Vec3>,
    outline: Option<Arc<Vec<Vec2>>>,
    seed: u64,
    above: Option<&'a Scope<'a>>,
    made: Mutex<HashMap<String, Arc<Thing>>>,
    /// Its named values, once each.
    known: Mutex<HashMap<String, Formula>>,
}

/// One block being run.
struct Block<'a> {
    scope: &'a Scope<'a>,
    inputs: &'a NodeGraph,
    seed: u64,
}

struct Seeds<'a>(&'a Scope<'a>, u64);

impl Names for Seeds<'_> {
    fn named(&self, name: &str) -> Res<Formula> {
        self.0.value(name)
    }
    fn seed(&self) -> u64 {
        self.1
    }
    fn outline(&self) -> Option<Arc<Vec<Vec2>>> {
        let mut s = Some(self.0);
        while let Some(at) = s {
            if at.outline.is_some() {
                return at.outline.clone();
            }
            s = at.above;
        }
        None
    }
}

/// A formula from however it is written.
fn read(input: &NodeInput) -> Res<Formula> {
    let list = |l: &[NodeInput]| l.iter().map(read).collect::<Res<Vec<_>>>();
    Ok(match input {
        NodeInput::Flag(b) => num(f32::from(u8::from(*b))),
        NodeInput::Number(v) => num(*v),
        NodeInput::Text(t) => Formula::parse(t)?,
        NodeInput::List(l) if l.len() > 1 && l.iter().all(|k| matches!(k, NodeInput::List(p) if p.len() == 2)) => {
            let keys = l.iter().map(|k| match k {
                NodeInput::List(p) => match &p[0] {
                    NodeInput::Number(t) => Ok((*t, read(&p[1])?)),
                    _ => Err("the first of each pair must be a number".to_string()),
                },
                _ => unreachable!(),
            });
            Formula::Keys(Box::new(Formula::Var(sylva_core::formula::T)), Arc::new(keys.collect::<Res<_>>()?))
        }
        NodeInput::List(l) if l.len() == 2 => Formula::Draw(0, Box::new(<[Formula; 2]>::try_from(list(l)?).unwrap())),
        NodeInput::List(l) if l.len() == 3 => Formula::Op(sylva_core::formula::Op::Rgb, list(l)?),
        _ => return Err("this is neither a number nor a formula, a range, a colour or pairs along `t`".into()),
    })
}

fn plain(v: f32) -> Field {
    Field::new(&num(v))
}

fn op_of(node: &NodeInput) -> Option<(&str, &NodeGraph)> {
    let NodeInput::Table(t) = node else { return None };
    match t.get("op") {
        Some(NodeInput::Text(op)) => Some((op, t)),
        _ => None,
    }
}

impl<'a> Scope<'a> {
    fn value(&self, name: &str) -> Res<Formula> {
        if let Some(v) = self.given.get(name) {
            return Ok(Formula::Is(*v));
        }
        match self.group.get(name) {
            Some(node @ (NodeInput::Number(_) | NodeInput::Text(_) | NodeInput::List(_) | NodeInput::Flag(_))) => {
                if let Some(hit) = self.known.lock().unwrap().get(name) {
                    return Ok(hit.clone());
                }
                let f = read(node).and_then(|f| f.bind(&Seeds(self, splitmix64(self.seed ^ hash_str(name))))).map_err(|e| format!("{name}: {e}"))?;
                let f = if matches!(f, Formula::Is(_) | Formula::Var(_)) { f } else { Formula::Shared(Arc::new(f)) };
                Ok(self.known.lock().unwrap().entry(name.into()).or_insert(f).clone())
            }
            Some(NodeInput::Table(_)) => Err(format!("`{name}` makes a thing, not a number")),
            None => match self.above {
                Some(s) => s.value(name),
                None => Err(format!("nothing is called `{name}`{}", self.like(name))),
            },
        }
    }

    fn like(&self, name: &str) -> String {
        let far = |k: &str| {
            let (a, b): (Vec<char>, Vec<char>) = (k.chars().collect(), name.chars().collect());
            let mut row: Vec<usize> = (0..=b.len()).collect();
            for i in 1..=a.len() {
                let mut last = std::mem::replace(&mut row[0], i);
                for j in 1..=b.len() {
                    let new = (last + usize::from(a[i - 1] != b[j - 1])).min(row[j] + 1).min(row[j - 1] + 1);
                    last = std::mem::replace(&mut row[j], new);
                }
            }
            row[b.len()]
        };
        let near = self.group.keys().chain(self.given.keys()).map(|k| (far(k), k)).min();
        near.filter(|n| n.0 <= 2).map_or(String::new(), |n| format!("; did you mean `{}`?", n.1))
    }

    /// The scope that holds the thing `name`.
    fn holder(&self, name: &str) -> Res<&Scope<'a>> {
        if matches!(self.group.get(name), Some(NodeInput::Table(_))) {
            return Ok(self);
        }
        self.above.map_or_else(|| Err(format!("nothing is called `{name}`{}", self.like(name))), |s| s.holder(name))
    }

    fn thing(&self, name: &str) -> Res<Arc<Thing>> {
        let home = self.holder(name)?;
        if let Some(hit) = home.made.lock().unwrap().get(name) {
            return Ok(hit.clone());
        }
        let out = Arc::new(home.run(name, splitmix64(home.seed ^ hash_str(name)), HashMap::new(), None)?);
        home.made.lock().unwrap().insert(name.into(), out.clone());
        Ok(out)
    }

    /// Runs a block or group of this scope with values of its own.
    fn run(&self, name: &str, seed: u64, given: HashMap<String, Vec3>, outline: Option<Arc<Vec<Vec2>>>) -> Res<Thing> {
        let node = self.group.get(name).ok_or("gone")?;
        let NodeInput::Table(table) = node else { return Err(format!("`{name}` is a number, not a thing")) };
        if let Some((op, inputs)) = op_of(node) {
            if given.is_empty() && outline.is_none() {
                return Block { scope: self, inputs, seed }.run(op).map_err(|e| format!("{name}: {e}"));
            }
            let given = self.given.clone().into_iter().chain(given).collect();
            let own = Scope { world: self.world, group: self.group, given, outline, seed, above: self.above, made: Mutex::default(), known: Mutex::default() };
            return Block { scope: &own, inputs, seed }.run(op).map_err(|e| format!("{name}: {e}"));
        }
        let inner = Scope { world: self.world, group: table, given, outline, seed, above: Some(self), made: Mutex::default(), known: Mutex::default() };
        let out = inner.thing("out").map_err(|e| format!("{name}.{e}"))?;
        Ok(Arc::unwrap_or_clone(out))
    }
}

impl Block<'_> {
    fn run(&self, op: &str) -> Res<Thing> {
        let (run, known): (fn(&Self) -> Res<Thing>, &[&str]) = match op {
            "line" => (shape::line, &["length", "steps", "rise", "veer", "start", "shift", "thick", "through", "on", "along", "round", "side", "count", "wide", "low", "twist"]),
            "sweep" => (shape::sweep, &["line", "profile", "radius", "angle", "sides", "rings", "step", "panels", "dome", "thick", "open", "pace"]),
            "sheet" => (shape::sheet, &["line", "left", "right", "fold", "across", "scan", "ear", "back", "mirror"]),
            "push" => (shape::push, &["what", "by", "along", "lift"]),
            "paint" => (shape::paint, &["what", "colour", "uv", "to", "picture", "tile", "relief", "rough", "tint"]),
            "fill" => (solid::fill, &["inside", "low", "high", "cell"]),
            "wear" => (solid::wear, &["what", "steps", "soft", "hollows"]),
            "points" => (arrange::points, &["on", "at", "count", "spacing", "apart", "where", "from", "face"]),
            "pack" => (arrange::pack, &["size", "piece", "gap", "depth"]),
            "copy" => (arrange::copy, &["what", "at", "size", "turn", "lean", "roll", "sink", "pick", "variants", "with", "where", "tint", "fuse", "called", "still"]),
            "join" => (arrange::join, &["of"]),
            _ => return Err(format!("no operation is called `{op}`")),
        };
        if let Some(odd) = self.inputs.keys().find(|k| !["op", "when"].contains(&k.as_str()) && !known.contains(&k.as_str())) {
            return Err(format!("`{op}` has no input `{odd}`; it takes {}", known.join(", ")));
        }
        if self.number("when", 1.0)? <= 0.0 {
            return Ok(Thing::default());
        }
        run(self)
    }

    fn has(&self, input: &str) -> bool {
        self.inputs.contains_key(input)
    }

    fn bound(&self, input: &str, node: &NodeInput) -> Res<Formula> {
        let seed = splitmix64(self.seed ^ hash_str(input));
        read(node).and_then(|f| f.bind(&Seeds(self.scope, seed))).map_err(|e| format!("{input}: {e}"))
    }

    fn bind(&self, input: &str, node: &NodeInput) -> Res<Field> {
        self.bound(input, node).map(|f| Field::new(&f))
    }

    /// Several inputs at once, each with its usual value.
    fn several(&self, inputs: &[(&str, f32)]) -> Res<Field> {
        let all = inputs.iter().map(|(input, usual)| self.inputs.get(*input).map_or(Ok(num(*usual)), |n| self.bound(input, n))).collect::<Res<Vec<_>>>()?;
        Ok(Field::several(&all))
    }

    fn formula(&self, input: &str, usual: f32) -> Res<Field> {
        self.inputs.get(input).map_or(Ok(plain(usual)), |n| self.bind(input, n))
    }

    /// One of several formulas of an input that is a table or a list.
    fn part(&self, input: &str, key: &str, usual: f32) -> Res<Field> {
        match self.inputs.get(input) {
            Some(NodeInput::Table(t)) => t.get(key).map_or(Ok(plain(usual)), |n| self.bind(&format!("{input}.{key}"), n)),
            _ => Ok(plain(usual)),
        }
    }

    fn item(&self, input: &str, k: usize, usual: f32) -> Res<Field> {
        match self.inputs.get(input) {
            Some(NodeInput::List(l)) => l.get(k).map_or(Ok(plain(usual)), |n| self.bind(&format!("{input}.{k}"), n)),
            _ => Ok(plain(usual)),
        }
    }

    fn number(&self, input: &str, usual: f32) -> Res<f32> {
        Ok(self.formula(input, usual)?.num(&Place::default()))
    }

    fn vector(&self, input: &str, usual: Vec3) -> Res<Vec3> {
        if self.has(input) { Ok(self.formula(input, 0.0)?.at(&Place::default())) } else { Ok(usual) }
    }

    fn word(&self, input: &str) -> Option<&str> {
        match self.inputs.get(input) {
            Some(NodeInput::Text(t)) => Some(t),
            _ => None,
        }
    }

    fn names(&self, input: &str) -> Res<Vec<&str>> {
        let one = |n: &'_ NodeInput| match n {
            NodeInput::Text(t) if t.starts_with('@') => Ok(()),
            _ => Err(format!("{input}: this must name blocks, as `@name`")),
        };
        let list = match self.inputs.get(input) {
            Some(NodeInput::List(l)) => l.as_slice(),
            Some(n) => std::slice::from_ref(n),
            None => return Err(format!("`{input}` is missing")),
        };
        list.iter().map(|n| { one(n)?; Ok(match n { NodeInput::Text(t) => &t[1..], _ => "" }) }).collect()
    }

    fn thing(&self, input: &str) -> Res<Arc<Thing>> {
        self.scope.thing(self.names(input)?[0])
    }
}

/// Every block's references, so that blocks which need each other are refused and not run for ever.
fn loops(group: &NodeGraph, above: &[(&str, &NodeGraph)], path: &mut Vec<*const NodeInput>, node: &NodeInput) -> Res<()> {
    fn texts<'a>(n: &'a NodeInput, out: &mut Vec<&'a str>) {
        match n {
            NodeInput::Text(t) => out.push(t),
            NodeInput::List(l) => l.iter().for_each(|n| texts(n, out)),
            NodeInput::Table(t) => t.values().for_each(|n| texts(n, out)),
            _ => {}
        }
    }
    if path.contains(&std::ptr::from_ref(node)) {
        return Err("blocks need each other in a circle".into());
    }
    path.push(node);
    let mut inside: Vec<(&str, &NodeGraph)> = above.to_vec();
    inside.push(("", group));
    if let NodeInput::Table(t) = node && op_of(node).is_none() {
        for n in t.values() {
            loops(t, &inside, path, n)?;
        }
    } else {
        let mut all = Vec::new();
        texts(node, &mut all);
        for text in all {
            for word in text.split(|c: char| !(c.is_alphanumeric() || c == '_' || c == '@')).filter(|w| !w.is_empty()) {
                let name = word.trim_start_matches('@');
                if let Some(at) = inside.iter().rposition(|g| g.1.contains_key(name)) && std::ptr::from_ref(&inside[at].1[name]) != std::ptr::from_ref(node) {
                    loops(inside[at].1, &inside[..at], path, &inside[at].1[name])?;
                }
            }
        }
    }
    path.pop();
    Ok(())
}

pub(crate) type Built = (PlantGraph, MeshData, Vec<PrototypeMesh>);

pub(crate) fn build(recipe: &SpeciesRecipe, seed: u64, age: f32, season: Season, draft: bool) -> Built {
    make(recipe, seed, age, season, draft).unwrap_or_else(|e| panic!("{}: {e}", recipe.id))
}

/// Pictures that the graph painted itself, in place of the recipe's bark.
pub(crate) fn textures(recipe: &SpeciesRecipe, seed: u64, season: Season, res: u32, set: &mut TextureSet, m: &mut MeshData) {
    if let Some(group) = &recipe.nodes
        && let Err(e) = picture::bake(recipe, group, seed, season, res, set, m)
    {
        panic!("{}: {e}", recipe.id);
    }
}

fn root(recipe: &SpeciesRecipe, age: f32, season: Season) -> HashMap<String, Vec3> {
    let mut given: HashMap<String, Vec3> = recipe.individuals.keys().map(|k| (k.clone(), Vec3::splat(recipe.own(k, 0.0)))).collect();
    let g = &recipe.growth;
    let numbers = [("height", g.height), ("trunk_radius", g.trunk_radius), ("crown_radius", g.crown_radius), ("age", age)];
    given.extend(numbers.map(|(k, v)| (k.to_string(), Vec3::splat(v))));
    let is = |s| Vec3::splat(f32::from(u8::from(season == s)));
    given.extend([("spring", Season::Spring), ("summer", Season::Summer), ("autumn", Season::Autumn), ("winter", Season::Winter)].map(|(k, s)| (k.to_string(), is(s))));
    let colours = [("base", Vec3::from_array(recipe.bark.base_color)), ("crevice", Vec3::from_array(recipe.bark.crevice_color)), ("leaf", recipe.foliage.color_for_season(season)), ("accent", Vec3::from_array(recipe.accent_color.unwrap_or([0.5; 3])))];
    given.extend(colours.map(|(k, v)| (k.to_string(), v)));
    given
}

fn make(recipe: &SpeciesRecipe, seed: u64, age: f32, season: Season, draft: bool) -> Res<Built> {
    let group = recipe.nodes.as_ref().ok_or("there is no graph")?;
    for (name, node) in group {
        loops(group, &[], &mut Vec::new(), node).map_err(|e| format!("{name}: {e}"))?;
    }
    let world = World { recipe, draft };
    let scope = Scope { world: &world, group, given: root(recipe, age, season), outline: None, seed: splitmix64(seed), above: None, made: Mutex::default(), known: Mutex::default() };
    let out = scope.thing("out")?;
    let mut plant = Plant::new(recipe, seed, age);
    plant.body = out.skin.m.clone();
    if let Some(s) = &out.solid && plant.body.is_empty() {
        plant.body = s.skin(0.0).m;
    }
    let mut parts: HashMap<*const Thing, sylva_core::ProtoId> = HashMap::new();
    let mut all = Vec::new();
    out.copies.iter().for_each(|c| c.spread(&mut all));
    for c in &all {
        let id = *parts.entry(Arc::as_ptr(&c.piece)).or_insert_with(|| {
            let whole = c.piece.meshed();
            let [wood, leaf, flesh] = [0, 1, 2].map(|k| only(&whole.m, k));
            match &c.piece.sways {
                Some(s) if !c.still => plant.stem(&c.name, s.clone(), wood, leaf, flesh),
                _ => plant.part(&c.name, wood, leaf, flesh),
            }
        });
        plant.place(id, c.at, c.turn, c.size.x, c.tint, c.at.x * 7.0 + c.at.z * 5.0);
    }
    Ok(plant.finish(recipe.growth.trunk_radius))
}

impl Copied {
    /// A copy that is carried by this one, seen from outside.
    fn carry(&self, inner: &Copied) -> Copied {
        Copied { at: self.at + self.turn * (inner.at * self.size), turn: self.turn * inner.turn, size: inner.size * self.size.x, still: self.still || inner.still, ..inner.clone() }
    }

    /// Itself and all that it carries, each a copy of its own.
    fn spread(&self, out: &mut Vec<Copied>) {
        if !self.piece.skin.m.indices.is_empty() || self.piece.solid.is_some() {
            out.push(self.clone());
        }
        self.piece.copies.iter().for_each(|c| self.carry(c).spread(out));
    }

    /// Its surface, where it stands.
    fn moved(&self) -> Skin {
        let mut s = self.piece.meshed().into_owned();
        for i in 0..s.place.len() {
            s.m.positions[i] = self.at + self.turn * (s.m.positions[i] * self.size);
            s.m.normals[i] = self.turn * (s.m.normals[i] / self.size).normalize_or(Vec3::Y);
            s.place[i] = s.place[i].at(s.m.positions[i]).facing(s.m.normals[i]);
        }
        s
    }
}

/// The part of a surface that is of one material, its corners in the order they were made.
fn only(m: &MeshData, mat: u8) -> MeshData {
    let mut out = MeshData::default();
    let tris: Vec<&[u32; 3]> = m.indices.as_chunks::<3>().0.iter().filter(|t| m.mat_ids[t[0] as usize] == mat).collect();
    let mut new = vec![u32::MAX; m.positions.len()];
    tris.iter().copied().flatten().for_each(|&i| new[i as usize] = 0);
    for (i, id) in new.iter_mut().enumerate().filter(|(_, id)| **id == 0) {
        *id = out.positions.len() as u32;
        out.positions.push(m.positions[i]);
        out.normals.push(m.normals[i]);
        out.uvs.push(m.uvs[i]);
        out.colors.push(m.colors[i]);
        out.wind_weights.push(m.wind_weights[i]);
        out.mat_ids.push(mat);
    }
    out.indices = tris.into_iter().flatten().map(|&i| new[i as usize]).collect();
    out
}

impl Thing {
    /// Its surface; that of the solid if it has no other.
    fn meshed(&self) -> std::borrow::Cow<'_, Skin> {
        match &self.solid {
            Some(s) if self.skin.m.positions.is_empty() => std::borrow::Cow::Owned(s.skin(0.0)),
            _ => std::borrow::Cow::Borrowed(&self.skin),
        }
    }
}

impl Skin {
    fn corner(&mut self, p: Vec3, uv: Vec2, mat: u8, place: Place, weld: u32) -> u32 {
        self.m.positions.push(p);
        self.m.normals.push(Vec3::Y);
        self.m.uvs.push(uv);
        self.m.colors.push(Vec3::splat(0.5));
        self.m.wind_weights.push(0.05);
        self.m.mat_ids.push(mat);
        self.place.push(place.at(p));
        self.weld.push(weld);
        self.m.positions.len() as u32 - 1
    }

    /// Leaves out faces without an area.
    fn face(&mut self, t: [u32; 3]) {
        let [a, b, c] = t.map(|i| self.m.positions[i as usize]);
        if (b - a).cross(c - a).length_squared() > 1e-24 {
            self.m.indices.extend(t);
        }
    }

    /// Smooth normals across everything that shares a place.
    fn smooth(&mut self) {
        let n = self.weld.iter().max().map_or(0, |m| *m as usize + 1);
        let mut sum = vec![Vec3::ZERO; n];
        for t in self.m.indices.as_chunks::<3>().0 {
            let [a, b, c] = t.map(|i| self.m.positions[i as usize]);
            let way = (b - a).cross(c - a);
            t.iter().for_each(|&i| sum[self.weld[i as usize] as usize] += way);
        }
        for i in 0..self.weld.len() {
            let way = sum[self.weld[i] as usize].normalize_or(Vec3::Y);
            self.m.normals[i] = way;
            self.place[i] = self.place[i].at(self.m.positions[i]).facing(way);
        }
    }

    fn join(&mut self, other: &Skin) {
        let (first, weld) = (self.m.positions.len() as u32, self.weld.iter().max().map_or(0, |m| m + 1));
        self.m.positions.extend(&other.m.positions);
        self.m.normals.extend(&other.m.normals);
        self.m.uvs.extend(&other.m.uvs);
        self.m.colors.extend(&other.m.colors);
        self.m.wind_weights.extend(&other.m.wind_weights);
        self.m.mat_ids.extend(&other.m.mat_ids);
        self.m.indices.extend(other.m.indices.iter().map(|i| i + first));
        self.place.extend(&other.place);
        self.weld.extend(other.weld.iter().map(|w| w + weld));
        self.grid.extend(other.grid.iter().map(|g| Grid { rows: g.rows.iter().map(|r| (r.0, r.1, r.2 + first)).collect(), ..g.clone() }));
    }
}

#[cfg(test)]
mod tests;
