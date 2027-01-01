//! Builds a plant or thing from a graph of general operations. The design is in `docs/plans/nodes.md`.
//!
//! No operation here may know what it is making. A graph that needs that has found a missing operation.

mod arrange;
mod limbs;
mod picture;
mod probe;
mod grow;
mod reach;
mod tree;
pub(crate) use picture::Sort;

mod settle;
mod shape;
mod solid;

use crate::parts::Plant;
use glam::{Quat, Vec2, Vec3};
use std::collections::{BTreeSet, HashMap};
use std::sync::{Arc, Mutex};
use sylva_core::form_nodes::{is_value, like, op_of, read_again};
use sylva_core::formula::{Field, Formula, Names, Place, num};
use sylva_core::wind::Stem;
use sylva_core::{MeshData, NodeGraph, NodeInput, PlantGraph, PrototypeMesh, Season, SpeciesRecipe, TextureSet, hash_str, splitmix64};

/// What operations make and change. Any layer may be empty.
#[derive(Clone, Default)]
pub(crate) struct Thing {
    points: Vec<Point>,
    lines: Vec<Line>,
    /// Lines that get one common bark, and what the graph says about it.
    wood: Vec<Line>,
    bark: Bark,
    skin: Skin,
    solid: Option<Arc<solid::Solid>>,
    copies: Vec<Copied>,
    /// Copies that become one with the bark of a tree, once that is made.
    set: Vec<Copied>,
    /// The line along which it sways when it is copied.
    sways: Option<Stem>,
    /// What its copies are called in an export, if not after its block, and whether they keep still in the wind.
    called: Option<String>,
    still: bool,
    /// Merged from things that all keep still, but for the copies it carries.
    firm: bool,
    /// For each of its lines, the corners of the skin that was swept along it.
    spans: Vec<(u32, u32)>,
    /// Its stems, if each of them sways on its own.
    limbs: Vec<Limb>,
}

#[derive(Clone, Default)]
struct Bark {
    /// How far the trunk is from its middle line, place by place.
    wide: Option<Formula>,
    relief: Option<Formula>,
    colour: Option<Formula>,
    /// How wide its seams are, and how far up it is one solid.
    soft: Option<Formula>,
    high: [Option<Formula>; 2],
    /// How many the trunk has at least.
    sides: usize,
}

/// A stem that is a stretch of the skin.
#[derive(Clone)]
struct Limb {
    line: Vec<Vec3>,
    thick: Vec<f32>,
    span: (u32, u32),
}

#[derive(Clone)]
struct Point {
    at: Vec3,
    out: Vec3,
    up: Vec3,
    place: Place,
    /// The room it has, around it and seen from outside; `edge` reads it.
    outline: Option<Arc<Vec<Vec2>>>,
    /// The line it is on, and where, as a share of the length.
    seat: Option<(u64, f32)>,
    /// The colour of the surface it is on.
    under: Option<Vec3>,
    /// On the bark of a tree, which is made later.
    bark: bool,
}

#[derive(Clone, Default)]
struct Line {
    /// No other line has the same.
    id: u64,
    /// The line that it leaves, and where.
    on: Option<(u64, f32)>,
    called: Option<String>,
    /// How many ends each of its points feeds, if it is known; `n` for what stands there.
    load: Vec<f32>,
    /// Places on older lines that it runs through: the line, where on that one, and where on this one.
    was: Vec<(u64, f32, f32)>,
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
    /// The first of those numbers that is free.
    welds: u32,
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
    /// Hangs straight, whichever way what carries it is turned.
    plumb: bool,
    seat: Option<(u64, f32)>,
    /// How far it reaches, in its own metres, and which share of that it keeps clear of all others of its name in the plant.
    room: Option<[f32; 2]>,
}

/// The balls that copies which keep clear of each other fill so far, by name, in cells.
#[derive(Default)]
struct Taken(HashMap<String, Balls>);

#[derive(Default)]
struct Balls {
    cell: f32,
    most: f32,
    at: HashMap<glam::IVec3, Vec<(Vec3, f32)>>,
}

impl Taken {
    /// The middle of a copy's ball and how large it is.
    fn ball(c: &Copied) -> Option<(Vec3, f32, f32)> {
        let [reach, share] = c.room?;
        let r = reach * c.size.y;
        Some((c.at + c.turn * Vec3::Y * (0.55 * r), r, share))
    }

    /// Whether there is room for it, which is then taken. It may touch the one that carries it.
    fn fits(&mut self, c: &Copied, by: Option<&Copied>) -> bool {
        let Some((middle, r, share)) = Self::ball(c) else { return true };
        let by = by.and_then(Self::ball).map(|b| b.0);
        let balls = self.0.entry(c.name.clone()).or_default();
        if balls.cell == 0.0 {
            balls.cell = r.max(1e-4);
        }
        let of = |p: Vec3| (p / balls.cell).floor().as_ivec3();
        let far = Vec3::splat(share * 0.5 * (r + balls.most));
        let (lo, hi) = (of(middle - far), of(middle + far));
        // Those of one block have settled this among themselves, but for rounding.
        let free = (lo.x..=hi.x).all(|x| (lo.y..=hi.y).all(|y| (lo.z..=hi.z).all(|z| balls.at.get(&glam::IVec3::new(x, y, z)).is_none_or(|l| l.iter().all(|(o, s)| Some(*o) == by || o.distance(middle) >= share * 0.4999 * (r + s))))));
        if free {
            balls.most = balls.most.max(r);
            balls.at.entry(of(middle)).or_default().push((middle, r));
        }
        free
    }
}

/// These copies and all that they carry, each a copy of its own. Those without the room they need are left out with all on them.
fn spread(copies: &[Copied]) -> Vec<Copied> {
    let (mut out, mut taken) = (Vec::new(), Taken::default());
    copies.iter().for_each(|c| c.spread(None, &mut out, &mut taken));
    out
}

type Res<T> = Result<T, String>;

/// A piece that copies share: the thing, the values handed to it that it uses, and which of its variants.
type Kind = (String, Vec<(String, [u32; 3])>, usize);

/// What every block can see.
struct World<'a> {
    recipe: &'a SpeciesRecipe,
    draft: bool,
    /// The names that each block or group uses, however indirectly; by its address.
    needs: Mutex<HashMap<usize, Arc<BTreeSet<String>>>>,
    /// How often the names in each group, those within included, are used; by the group's address.
    users: Mutex<HashMap<usize, Arc<HashMap<String, u32>>>>,
}

/// How a group stands in the whole: where its middle is, how it is turned, and how large one of its metres is.
#[derive(Clone, Copy)]
struct Stand {
    at: Vec3,
    turn: Quat,
    size: f32,
}

impl Stand {
    const HOME: Self = Self { at: Vec3::ZERO, turn: Quat::IDENTITY, size: 1.0 };

    fn point(&self, p: Vec3) -> Vec3 {
        self.at + self.turn * (p * self.size)
    }

    fn then(&self, at: Vec3, turn: Quat, size: f32) -> Self {
        Self { at: self.point(at), turn: (self.turn * turn).normalize(), size: self.size * size }
    }
}

/// One run of a group: its blocks, the values handed to it, and what it made so far.
struct Scope<'a> {
    world: &'a World<'a>,
    group: &'a NodeGraph,
    given: HashMap<String, Vec3>,
    outline: Option<Arc<Vec<Vec2>>>,
    seed: u64,
    /// How many copies of groups lie round it.
    deep: u32,
    /// Where it stands in the plant.
    stand: Stand,
    above: Option<&'a Scope<'a>>,
    made: Mutex<HashMap<String, Arc<Thing>>>,
    /// Pieces that several copies share.
    pieces: Mutex<HashMap<Kind, Arc<Thing>>>,
    /// Its named values, once each.
    known: Mutex<HashMap<String, Formula>>,
}

/// One block being run.
struct Block<'a> {
    scope: &'a Scope<'a>,
    inputs: &'a NodeGraph,
    seed: u64,
    /// Whether it runs only once in its scope, as its result is kept.
    once: bool,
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

/// Worked out once for each place, however many formulas use it.
fn shared(f: Formula) -> Formula {
    if matches!(f, Formula::Is(_) | Formula::Var(_)) { f } else { Formula::Shared(Arc::new(f)) }
}

fn plain(v: f32) -> Field {
    Field::new(&num(v))
}

impl<'a> Scope<'a> {
    fn value(&self, name: &str) -> Res<Formula> {
        if let Some(v) = self.given.get(name) {
            return Ok(Formula::Is(*v));
        }
        match self.group.get(name) {
            Some(node) if is_value(node) => {
                if let Some(hit) = self.known.lock().unwrap().get(name) {
                    return Ok(hit.clone());
                }
                let seed = splitmix64(self.seed ^ hash_str(name));
                let f = match op_of(node) {
                    Some((op, inputs)) => {
                        // Each input draws from a seed of its own, and is not bound a second time with the block.
                        let of = |input: &str, n: &NodeInput| read_again(n).and_then(|f| f.bind(&Seeds(self, splitmix64(seed ^ hash_str(input))))).map_err(|e| format!("{input}: {e}")).map(shared);
                        sylva_core::form_nodes::value(op, inputs, &of, &|what| probe::ask(&Block { scope: self, inputs, seed, once: false }, what))
                    }
                    None => read_again(node).map(|f| (*f).clone()),
                };
                let f = f.and_then(|f| f.bind(&Seeds(self, seed))).map(shared).map_err(|e| format!("{name}: {e}"))?;
                Ok(self.known.lock().unwrap().entry(name.into()).or_insert(f).clone())
            }
            Some(_) => Err(format!("`{name}` makes a thing, not a value")),
            None => match self.above {
                Some(s) => s.value(name),
                None => Err(format!("nothing is called `{name}`{}", like(name, self.group.keys().chain(self.given.keys()).map(String::as_str)))),
            },
        }
    }

    /// The scope that holds the thing `name`.
    fn holder(&self, name: &str) -> Res<&Scope<'a>> {
        if matches!(self.group.get(name), Some(NodeInput::Table(_))) {
            return Ok(self);
        }
        self.above.map_or_else(|| Err(format!("nothing is called `{name}`{}", like(name, self.group.keys().chain(self.given.keys()).map(String::as_str)))), |s| s.holder(name))
    }

    fn thing(&self, name: &str) -> Res<Arc<Thing>> {
        let home = self.holder(name)?;
        if let Some(hit) = home.made.lock().unwrap().get(name) {
            return Ok(hit.clone());
        }
        let out = Arc::new(home.run(name, splitmix64(home.seed ^ hash_str(name)), HashMap::new(), None, self.deep, self.stand, true)?);
        home.made.lock().unwrap().insert(name.into(), out.clone());
        Ok(out)
    }

    /// How often a name is used in this group and those within.
    fn users(&self, name: &str) -> u32 {
        fn all(node: &NodeInput, out: &mut HashMap<String, u32>) {
            match node {
                NodeInput::Table(t) if op_of(node).is_none() => t.values().for_each(|n| all(n, out)),
                _ => sylva_core::form_nodes::uses(node).into_iter().for_each(|n| *out.entry(n).or_default() += 1),
            }
        }
        let count = |out: &mut HashMap<String, u32>| self.group.values().for_each(|n| all(n, out));
        let known = self.world.users.lock().unwrap().entry(std::ptr::from_ref(self.group) as usize).or_insert_with(|| {
            let mut out = HashMap::new();
            count(&mut out);
            Arc::new(out)
        }).clone();
        known.get(name).copied().unwrap_or(0)
    }

    /// Every name that the thing `name` of this scope takes from outside, itself or through others. Its own values count too, because a
    /// copy may hand in others; those of the groups that it copies do not.
    fn needs(&self, name: &str) -> Arc<BTreeSet<String>> {
        fn all(node: &NodeInput, out: &mut Vec<String>) {
            match node {
                NodeInput::Table(t) if op_of(node).is_none() => {
                    let from = out.len();
                    t.values().for_each(|n| all(n, out));
                    let inner = out.split_off(from);
                    out.extend(inner.into_iter().filter(|n| !t.contains_key(n)));
                }
                _ => out.extend(sylva_core::form_nodes::uses(node)),
            }
        }
        let key = std::ptr::from_ref(&self.group[name]) as usize;
        if let Some(hit) = self.world.needs.lock().unwrap().get(&key) {
            return hit.clone();
        }
        let mut out = BTreeSet::new();
        let mut todo = Vec::new();
        match &self.group[name] {
            NodeInput::Table(t) if op_of(&self.group[name]).is_none() => t.values().for_each(|n| all(n, &mut todo)),
            node => all(node, &mut todo),
        }
        while let Some(n) = todo.pop() {
            if out.insert(n.clone()) {
                let mut at = Some(self);
                while let Some(s) = at {
                    if let Some(node) = s.group.get(&n) {
                        all(node, &mut todo);
                        break;
                    }
                    at = s.above;
                }
            }
        }
        let out = Arc::new(out);
        self.world.needs.lock().unwrap().insert(key, out.clone());
        out
    }

    /// A value that came with the plant or from a caller, from here outward.
    fn handed(&self, name: &str) -> Option<Vec3> {
        self.given.get(name).copied().or_else(|| self.above.and_then(|s| s.handed(name)))
    }

    /// Runs a block or group of this scope with values of its own.
    fn run(&self, name: &str, seed: u64, given: HashMap<String, Vec3>, outline: Option<Arc<Vec<Vec2>>>, deep: u32, stand: Stand, once: bool) -> Res<Thing> {
        let node = self.group.get(name).ok_or("gone")?;
        let NodeInput::Table(table) = node else { return Err(format!("`{name}` is a number, not a thing")) };
        if let Some((op, inputs)) = op_of(node) {
            if given.is_empty() && outline.is_none() {
                return Block { scope: self, inputs, seed, once }.run(op).map_err(|e| format!("{name}: {e}"));
            }
            let given = self.given.clone().into_iter().chain(given).collect();
            let own = Scope { world: self.world, group: self.group, given, outline, seed, deep, stand, above: self.above, made: Mutex::default(), pieces: Mutex::default(), known: Mutex::default() };
            return Block { scope: &own, inputs, seed, once: true }.run(op).map_err(|e| format!("{name}: {e}"));
        }
        let inner = Scope { world: self.world, group: table, given, outline, seed, deep, stand, above: Some(self), made: Mutex::default(), pieces: Mutex::default(), known: Mutex::default() };
        let out = inner.thing("out").map_err(|e| format!("{name}.{e}"))?;
        // It holds the thing as well, which would have to be copied.
        drop(inner);
        Ok(Arc::unwrap_or_clone(out))
    }
}

impl Block<'_> {
    fn run(&self, op: &str) -> Res<Thing> {
        let run = match op {
            "line" => shape::line,
            "curve" => shape::curve,
            "project" => shape::project,
            "reach" => reach::reach,
            "grow" => grow::grow,
            "sweep" => shape::sweep,
            "revolve" => shape::revolve,
            "sheet" => shape::sheet,
            "bend" => shape::bend,
            "fit" => shape::fit,
            "displace" => shape::displace,
            "paint" => shape::paint,
            "solid" => solid::solid,
            "wear" => solid::wear,
            "blend" => solid::blend,
            "fracture" => solid::fracture,
            "coat" => shape::coat,
            "settle" => settle::settle,
            "points" => arrange::points,
            "voronoi" => arrange::voronoi,
            "copy" => arrange::copy,
            "merge" => arrange::merge,
            "part" => arrange::part,
            _ => return Err(format!("no operation is called `{op}`")),
        };
        if self.number("when", 1.0)? <= 0.0 {
            return Ok(Thing::default());
        }
        run(self)
    }

    fn has(&self, input: &str) -> bool {
        self.inputs.contains_key(input)
    }

    fn bound(&self, input: &str, node: &NodeInput) -> Res<Formula> {
        if let NodeInput::Number(v) = node {
            return Ok(num(*v));
        }
        let seed = splitmix64(self.seed ^ hash_str(input));
        read_again(node).and_then(|f| f.bind(&Seeds(self.scope, seed))).map_err(|e| format!("{input}: {e}"))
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
            // One value alone is the first.
            Some(n) if k == 0 => self.bind(input, n),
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

    /// A thing of its own to change. What nothing else uses is taken over, not copied.
    fn own(&self, input: &str) -> Res<Thing> {
        let name = self.names(input)?[0];
        let out = self.scope.thing(name)?;
        if self.once && self.scope.group.contains_key(name) && self.scope.users(name) == 1 {
            self.scope.made.lock().unwrap().remove(name);
        }
        Ok(Arc::unwrap_or_clone(out))
    }

    fn thing(&self, input: &str) -> Res<Arc<Thing>> {
        self.scope.thing(self.names(input)?[0])
    }
}

pub(crate) type Built = (PlantGraph, MeshData, Vec<PrototypeMesh>);

/// What a graph made on the way, by name. Its pictures can ask about it, and making it again would take as long as all the rest.
#[derive(Default)]
pub(crate) struct Made(HashMap<String, Arc<Thing>>);

pub(crate) fn build(recipe: &SpeciesRecipe, seed: u64, age: f32, season: Season, draft: bool) -> (Built, Made) {
    make(recipe, seed, age, season, draft).unwrap_or_else(|e| panic!("{}: {e}", recipe.id))
}

/// What is wrong with a graph, if it cannot be built. Quick: it is built coarsely.
pub fn graph_problem(recipe: &SpeciesRecipe, seed: u64, age: f32, season: Season) -> Option<String> {
    recipe.nodes.as_ref()?;
    run(recipe, seed, age, season, true).err()
}

/// Pictures that the graph painted itself, in place of the recipe's bark.
pub(crate) fn textures(recipe: &SpeciesRecipe, seed: u64, season: Season, res: u32, set: &mut TextureSet, m: &mut MeshData, made: Made) {
    if let Some(group) = &recipe.nodes
        && let Err(e) = picture::bake(recipe, group, seed, season, res, set, m, made)
    {
        panic!("{}: {e}", recipe.id);
    }
}

/// The tile that the graph paints for the wood, the leaves or the flesh, or a plain one: colour, slopes, occlusion with roughness, height, and how much light passes.
pub(crate) fn tile(recipe: &SpeciesRecipe, sort: Sort, seed: u64, season: Season, res: u32) -> [sylva_core::ImageBuf; 5] {
    static PLAIN: std::sync::LazyLock<NodeGraph> = std::sync::LazyLock::new(|| toml::from_str(include_str!("plain.toml")).expect("the built-in pictures are a graph"));
    let paint = |group| picture::picture(recipe, group, sort, seed, season, res, None, Made::default()).unwrap_or_else(|e| panic!("{}: {e}", recipe.id));
    recipe.nodes.as_ref().and_then(paint).or_else(|| paint(&PLAIN)).expect("the built-in graph has all pictures")
}

fn root(recipe: &SpeciesRecipe, age: f32, season: Season) -> HashMap<String, Vec3> {
    let mut given: HashMap<String, Vec3> = recipe.individuals.keys().map(|k| (k.clone(), Vec3::splat(recipe.own(k, 0.0)))).collect();
    let g = &recipe.growth;
    let numbers = [("height", g.height), ("trunk_radius", g.trunk_radius), ("crown_radius", g.crown_radius), ("age", age), ("dead", f32::from(u8::from(recipe.state == sylva_core::PlantState::Dead)))];
    given.extend(numbers.map(|(k, v)| (k.to_string(), Vec3::splat(v))));
    let is = |s| Vec3::splat(f32::from(u8::from(season == s)));
    given.extend([("spring", Season::Spring), ("summer", Season::Summer), ("autumn", Season::Autumn), ("winter", Season::Winter)].map(|(k, s)| (k.to_string(), is(s))));
    let colours = [("base", Vec3::from_array(recipe.bark.base_color)), ("crevice", Vec3::from_array(recipe.bark.crevice_color)), ("upper_bark", Vec3::from_array(recipe.bark.upper_color)), ("leaf", recipe.foliage.color_for_season(season)), ("accent", Vec3::from_array(recipe.accent_color.unwrap_or([0.5; 3])))];
    given.extend(colours.map(|(k, v)| (k.to_string(), v)));
    given.extend([("sky".to_string(), Vec3::Y), ("north".to_string(), Vec3::NEG_Z), ("under".to_string(), Vec3::from_array(recipe.bark.base_color))]);
    given
}

/// Runs the whole graph.
fn run(recipe: &SpeciesRecipe, seed: u64, age: f32, season: Season, draft: bool) -> Res<(Arc<Thing>, Made)> {
    let group = recipe.nodes.as_ref().ok_or("there is no graph")?;
    let world = World { recipe, draft, needs: Mutex::default(), users: Mutex::default() };
    let scope = Scope { world: &world, group, given: root(recipe, age, season), outline: None, seed: splitmix64(seed), deep: 0, stand: Stand::HOME, above: None, made: Mutex::default(), pieces: Mutex::default(), known: Mutex::default() };
    let out = scope.thing("out")?;
    let mut made = scope.made.into_inner().unwrap();
    // No picture asks about the finished plant, and it is the largest of them.
    made.remove("out");
    Ok((out, Made(made)))
}

/// The skeleton of a tree, with its twigs and what else sits on it. Its bark is made later.
pub(crate) fn tree(recipe: &SpeciesRecipe, seed: u64, age: f32, season: Season, draft: bool) -> (PlantGraph, Vec<PrototypeMesh>) {
    let (out, _) = run(recipe, seed, age, season, draft).unwrap_or_else(|e| panic!("{}: {e}", recipe.id));
    let (graph, parts) = tree::build(recipe, seed, age, &out);
    (sylva_growth::finish(graph, recipe), parts)
}

fn make(recipe: &SpeciesRecipe, seed: u64, age: f32, season: Season, draft: bool) -> Res<(Built, Made)> {
    let (out, made) = run(recipe, seed, age, season, draft)?;
    let mut plant = Plant::new(recipe, seed, age);
    if !out.limbs.is_empty() {
        limbs::stems(&mut plant, &out);
        return Ok((plant.finish_on(recipe.growth.trunk_radius, out.sways.as_ref()), made));
    }
    if limbs::has(&out) {
        limbs::put(&mut plant, &out, age);
        return Ok((plant.finish_on(recipe.growth.trunk_radius, out.sways.as_ref()), made));
    }
    plant.body = out.skin.m.clone();
    if let Some(s) = &out.solid && plant.body.is_empty() {
        plant.body = s.skin(0.0).m;
    }
    let mut parts: HashMap<*const Thing, sylva_core::ProtoId> = HashMap::new();
    let all = spread(&out.copies);
    let bending = limbs::bend(&all);
    let own = out.sways.as_ref().filter(|_| !limbs::stub(&out));
    for c in &all {
        let id = *parts.entry(Arc::as_ptr(&c.piece)).or_insert_with(|| {
            let whole = c.piece.meshed();
            let [wood, leaf, flesh] = [0, 1, 2].map(|k| only(&whole.m, k));
            match &c.piece.sways {
                Some(s) if bending.contains(&c.name) => {
                    // Of a short stem under long leaves one sees the leaves move, and those reach far past its line.
                    let long: f32 = s.line.windows(2).map(|w| w[0].distance(w[1])).sum();
                    let far = leaf.positions.iter().fold(0.0f32, |r, p| r.max(p.length()));
                    let s = if !s.fan && far > 1.9 * long { crate::parts::fan(&wood, &leaf) } else { limbs::rod(s, &wood) };
                    plant.stem(&c.name, s, wood, leaf, flesh)
                }
                _ => plant.part(&c.name, wood, leaf, flesh),
            }
        });
        plant.place(id, c.at, c.turn, c.size.x, c.tint, c.at.x * 7.0 + c.at.z * 5.0);
    }
    if !all.is_empty() && (out.firm || own.is_none() && !bending.is_empty() && !plant.body.is_empty()) {
        // The body stands like a wall, or lies there like a cushion. What grows on it sways from where it stands.
        plant.graph.limbs = Some(sylva_core::Limbs { body: vec![None; plant.body.positions.len()], organs: vec![(None, 0.0, sylva_core::Hold::Twig); all.len()], ..Default::default() });
    }
    Ok((plant.finish_on(recipe.growth.trunk_radius, own), made))
}

impl Copied {
    /// A copy that is carried by this one, seen from outside.
    fn carry(&self, inner: &Copied) -> Copied {
        let turn = if inner.plumb {
            let ahead = self.turn * Vec3::Z;
            Quat::from_rotation_y(ahead.x.atan2(ahead.z))
        } else {
            self.turn
        };
        Copied { at: self.at + self.turn * (inner.at * self.size), turn: turn * inner.turn, size: inner.size * self.size.x, still: self.still || self.piece.still || inner.still, seat: self.seat, ..inner.clone() }
    }

    /// Itself and all that it carries, each a copy of its own.
    fn spread(&self, by: Option<&Copied>, out: &mut Vec<Copied>, taken: &mut Taken) {
        if !taken.fits(self, by) {
            return;
        }
        if !self.piece.skin.m.indices.is_empty() || self.piece.solid.is_some() {
            out.push(self.clone());
        }
        self.piece.copies.iter().for_each(|c| self.carry(c).spread(Some(self), out, taken));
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
    if !m.mat_ids.contains(&mat) {
        return out;
    }
    if m.mat_ids.iter().all(|k| *k == mat) {
        let mut used = vec![false; m.positions.len()];
        m.indices.iter().for_each(|&i| used[i as usize] = true);
        if used.iter().all(|u| *u) {
            return MeshData { positions: m.positions.clone(), normals: m.normals.clone(), uvs: m.uvs.clone(), colors: m.colors.clone(), wind_weights: m.wind_weights.clone(), mat_ids: m.mat_ids.clone(), indices: m.indices.clone(), ..out };
        }
    }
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

    /// Its surface and those of all copies it carries, as one.
    fn whole(&self) -> std::borrow::Cow<'_, Skin> {
        if self.copies.is_empty() {
            return self.meshed();
        }
        let copies = spread(&self.copies);
        let mut out = self.meshed().into_owned();
        copies.iter().for_each(|c| out.join(&c.moved()));
        std::borrow::Cow::Owned(out)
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
        self.welds = self.welds.max(weld + 1);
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
        let mut sum = vec![Vec3::ZERO; self.welds as usize];
        let mut own = vec![Vec3::ZERO; self.weld.len()];
        for t in self.m.indices.as_chunks::<3>().0 {
            let [a, b, c] = t.map(|i| self.m.positions[i as usize]);
            let way = (b - a).cross(c - a);
            for &i in t {
                sum[self.weld[i as usize] as usize] += way;
                own[i as usize] += way;
            }
        }
        for i in 0..self.weld.len() {
            let (way, own) = (sum[self.weld[i] as usize].normalize_or(Vec3::Y), own[i].normalize_or_zero());
            // Where two sides meet that look away from each other, as at the rim of a thin sheet, the edge is sharp.
            let way = if own != Vec3::ZERO && own.dot(way) < 0.3 { own } else { way };
            self.m.normals[i] = way;
            self.place[i] = self.place[i].at(self.m.positions[i]).facing(way);
        }
    }

    fn join(&mut self, other: &Skin) {
        let (first, weld) = (self.m.positions.len() as u32, self.welds);
        self.m.positions.extend(&other.m.positions);
        self.m.normals.extend(&other.m.normals);
        self.m.uvs.extend(&other.m.uvs);
        self.m.colors.extend(&other.m.colors);
        self.m.wind_weights.extend(&other.m.wind_weights);
        self.m.mat_ids.extend(&other.m.mat_ids);
        self.m.indices.extend(other.m.indices.iter().map(|i| i + first));
        self.place.extend(&other.place);
        self.weld.extend(other.weld.iter().map(|w| w + weld));
        self.welds += other.welds;
        self.grid.extend(other.grid.iter().map(|g| Grid { rows: g.rows.iter().map(|r| (r.0, r.1, r.2 + first)).collect(), ..g.clone() }));
    }
}

#[cfg(test)]
mod tests;
