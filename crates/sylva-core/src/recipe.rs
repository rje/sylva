//! Declarative species recipe schema (`recipes/*.toml`).

use glam::Vec3;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use toml::Table;

/// Shared foliage dimension & age bounds across TOML recipes, CLI, Quick/Graph Studio sliders and Python.
pub const AGE_MIN: f32 = 0.25;
pub const AGE_MAX: f32 = 1.50;
pub const CANOPY_DENSITY_MIN: f32 = 0.10;
pub const CANOPY_DENSITY_MAX: f32 = 1.0;
pub const LEAF_LEN_MIN: f32 = 0.015;
pub const LEAF_LEN_MAX: f32 = 0.35;
pub const LEAF_WIDTH_MIN: f32 = 0.005;
pub const LEAF_WIDTH_MAX: f32 = 0.25;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Season {
    Spring,
    #[default]
    Summer,
    #[serde(alias = "fall")]
    Autumn,
    Winter,
}

impl Season {
    pub const ALL: [Season; 4] = [Season::Spring, Season::Summer, Season::Autumn, Season::Winter];

    pub fn as_str(self) -> &'static str {
        match self {
            Season::Spring => "spring",
            Season::Summer => "summer",
            Season::Autumn => "autumn",
            Season::Winter => "winter",
        }
    }
}

/// What a game needs of a plant beside the living one.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PlantState {
    #[default]
    Living,
    /// Long dead: wood without leaves, soft plants dry and brown.
    Dead,
    /// What the saw leaves standing. Only for plants with a trunk.
    Stump,
    /// The rest of the same tree, lying beside its stump.
    Felled,
    /// In winter, with snow on everything that faces up.
    Snowy,
}

impl PlantState {
    pub const ALL: [PlantState; 5] = [Self::Living, Self::Dead, Self::Stump, Self::Felled, Self::Snowy];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Living => "living",
            Self::Dead => "dead",
            Self::Stump => "stump",
            Self::Felled => "felled",
            Self::Snowy => "snowy",
        }
    }

    pub fn parse(s: &str) -> Result<Self, String> {
        let known = Self::ALL.map(Self::as_str);
        Self::ALL.into_iter().find(|x| x.as_str() == s.to_ascii_lowercase()).ok_or_else(|| format!("no state is called '{s}'; there are {}", known.join(", ")))
    }

    pub fn is_cut(self) -> bool {
        matches!(self, Self::Stump | Self::Felled)
    }

    /// The season to grow the plant in when `asked` is wanted.
    pub fn season(self, asked: Season) -> Season {
        if self == Self::Snowy { Season::Winter } else { asked }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum StyleProfile {
    #[default]
    NaniteRealistic,
    RealtimeCards,
    StylizedPainterly,
    Toon,
    LowPoly,
    Voxel,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TargetProfile {
    #[default]
    #[serde(alias = "standard")]
    Nanite,
    Lod,
    #[serde(alias = "ue5.7", alias = "ue5_7")]
    Ue57,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum GrowthSolver {
    #[default]
    /// A tree with a trunk that parts into a spreading crown.
    Decurrent,
    /// A tree with one leader.
    Excurrent,
    Palm,
    Fern,
    Shrub,
    Vine,
    Grass,
    Herbaceous,
    Succulent,
    Fungi,
    Deadwood,
    /// Not a plant: stones, walls and other things.
    Prop,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SpeciesRecipe {
    /// The form of the recipe itself. An older one is upgraded when it is read; without this it counts as version 1.
    #[serde(default = "first_version", skip_serializing_if = "is_first")]
    pub recipe_version: u32,
    /// Name of the files, in small letters, digits and `_`.
    pub id: String,
    /// Name for people, usually with the Latin one.
    pub display_name: String,
    /// Group in `sylva list-species`, such as `broadleaf`, `fern` or `herbaceous`. It builds nothing.
    pub family: String,
    /// `decurrent` or `excurrent` for trees, whose graph has a `sweep` with `join = true`; `prop` for things that do not grow; any other for the rest.
    pub solver: GrowthSolver,
    /// The individual that is drawn when no `--seed` is given.
    #[serde(default = "default_seed")]
    pub default_seed: u64,
    /// 1 is grown up, 0.3 a young plant but no sapling (an oak is 10 m tall), above 1 an old one.
    #[serde(default = "default_age")]
    pub age: f32,
    /// `spring`, `summer`, `autumn` or `winter`: the season it is drawn in when no `--season` is given.
    #[serde(default)]
    pub season: Season,
    /// `living`, `dead`, `stump`, `felled` or `snowy`. The last is always in winter. A stump and its felled tree need a trunk.
    #[serde(default, skip_serializing_if = "is_default")]
    pub state: PlantState,
    /// Ground cover: a square full of these plants that fits beside itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub patch: Option<PatchParams>,
    #[serde(default)]
    pub style: StyleProfile,
    #[serde(default)]
    pub target: TargetProfile,
    /// An art style: the name of a look that comes with Sylva, a look file as seen from this one, or the look itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub look: Option<Look>,

    /// How large it gets. The graph reads these as `height`, `crown_radius` and `trunk_radius`.
    pub growth: GrowthParams,
    /// Colours and size of the bark picture. The graph reads the colours as `base`, `crevice` and `upper_bark`.
    pub bark: BarkParams,
    /// A plant or thing built by a graph of general operations.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nodes: Option<crate::NodeGraph>,
    /// Colours and sizes of leaves. The graph reads the colour of the season as `leaf`.
    #[serde(default)]
    pub foliage: FoliageParams,
    #[serde(default)]
    pub variant: Option<String>,
    /// Never moves: exported without bones, wind and seasonal tint.
    #[serde(default, rename = "static", skip_serializing_if = "is_default")]
    pub is_static: bool,
    #[serde(default, skip_serializing_if = "is_default")]
    pub wind: WindParams,
    /// How detail levels and the far stand-in are made. Seldom needed.
    #[serde(default, skip_serializing_if = "is_default")]
    pub lod: LodParams,
    /// Colour of what stands out, as the builder understands it: in a graph `accent`, on a climber the open flowers. Builders whose tables name their own colours do not read it.
    #[serde(default)]
    pub accent_color: Option<[f32; 3]>,
    /// Roughness of flowers, fruit, spines and mushroom flesh.
    #[serde(default = "default_accent_roughness")]
    pub accent_roughness: f32,
    /// How far individuals (seeds) stray from this recipe's proportions: 0 = clones, 1 = natural stand.
    #[serde(default = "default_variation")]
    pub variation: f32,
    /// Ranges that individuals are drawn from, by trait: growth and leaf sizes, or counts and sizes the plant's builder
    /// knows (`arm_count`, `cone_length`…). Lengths are in metres. These replace `variation` for the traits they name.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub individuals: std::collections::BTreeMap<String, [f32; 2]>,
    /// The seed whose plant is exactly this recipe, with no individual variation. Filled in on load with
    /// `default_seed`, and kept when tools later change `default_seed`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub authored_seed: Option<u64>,
    /// Changes made by hand in Studio, such as a limb cut off.
    #[serde(default)]
    pub edits: Vec<EditOp>,
    /// The values that the file itself gives its graph, by path: the others come from shared groups.
    #[serde(skip)]
    pub written: Vec<String>,
}

/// A look by its name, or read. Once a recipe is loaded it is always read.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum Look {
    Named(String),
    Read(Box<crate::LookFile>),
}

fn is_default<T: Default + PartialEq>(v: &T) -> bool {
    *v == T::default()
}

fn first_version() -> u32 {
    1
}

fn is_first(version: &u32) -> bool {
    *version == 1
}

fn default_accent_roughness() -> f32 {
    0.72
}

fn default_variation() -> f32 {
    1.0
}
fn default_seed() -> u64 {
    42
}
fn default_age() -> f32 {
    1.0
}

/// A draw that leans on `a` with weight `w` (at least a half) and on `b` for the rest, still even over 0 to 1.
fn blend(a: f32, b: f32, w: f32) -> f32 {
    let (x, v) = (a * w + b * (1.0 - w), 1.0 - w);
    let tail = |x: f32| x * x / (2.0 * w * v);
    if x < v { tail(x) } else if x < w { (x - v * 0.5) / w } else { 1.0 - tail(1.0 - x) }
}

/// A square of ground cover. Squares of all seeds fit beside each other in any order, all turned the same way.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct PatchParams {
    /// Side of the square (m).
    pub size: f32,
    /// Least distance from plant to plant (m). Without it they touch their neighbours.
    pub spacing: Option<f32>,
    /// How many different plants it is made of. Each adds its triangles to the files once.
    pub plants: u32,
}

impl Default for PatchParams {
    fn default() -> Self {
        Self { size: 2.0, spacing: None, plants: 5 }
    }
}

impl SpeciesRecipe {
    pub fn from_toml(text: &str) -> Result<Self, toml::de::Error> {
        Self::from_toml_in(text, None)
    }

    /// The same for the text of a file in the folder `home`, which may have shared groups of its own (see [`crate::shared`]).
    pub fn from_toml_in(text: &str, home: Option<&std::path::Path>) -> Result<Self, toml::de::Error> {
        for gone in ["assembly", "forb", "rosette", "cushion", "funnel", "cane", "fern", "tussock", "palm", "herb", "shrub", "vine", "conifer", "crown", "broadleaf"] {
            if text.lines().any(|l| l.trim_start().trim_start_matches('[').strip_prefix(gone).is_some_and(|rest| l.trim_start().starts_with('[') && rest.starts_with([']', '.']))) {
                let why = "such plants are graphs now, in [nodes]. Start from the [nodes] of a plant like yours (`sylva guide plant`), or build this recipe with Sylva 1.1";
                return Err(serde::de::Error::custom(format!("[{gone}] is gone: {why}")));
            }
        }
        let mut r: Self = crate::version::upgraded(text)?.map_or_else(|| toml::from_str(text), Table::try_into)?;
        if let Some(wrong) = r.unbuildable() {
            return Err(serde::de::Error::custom(wrong));
        }
        let tree = r.is_tree();
        if let Some(graph) = &mut r.nodes {
            written(graph, "nodes", &mut r.written);
            crate::shared::fill(graph, home).map_err(serde::de::Error::custom)?;
            crate::form_nodes::check(graph, r.individuals.keys().map(String::as_str)).map_err(serde::de::Error::custom)?;
            // The wood of a tree is one skin, and only trees have one.
            let wrong = match (tree, joins(graph)) {
                (true, false) => "this solver builds a tree, and its graph needs a `sweep` with `join = true` for the wood",
                (false, true) => "a `sweep` with `join = true` is the wood of a tree and needs solver = \"decurrent\" or \"excurrent\": leave `join` out",
                _ => "",
            };
            if !wrong.is_empty() {
                return Err(serde::de::Error::custom(wrong));
            }
        }
        r.look = match r.look.take() {
            Some(Look::Named(name)) => Some(Look::Read(Box::new(crate::LookFile::find(&name, home).map_err(serde::de::Error::custom)?))),
            Some(Look::Read(look)) => {
                look.check().map_err(serde::de::Error::custom)?;
                Some(Look::Read(look))
            }
            None => None,
        };
        r.authored_seed.get_or_insert(r.default_seed);
        Ok(r)
    }

    /// The look it is drawn in, if not its own.
    pub fn look(&self) -> Option<&crate::LookFile> {
        match &self.look {
            Some(Look::Read(l)) => Some(l),
            _ => None,
        }
    }

    pub fn with_look(mut self, look: crate::LookFile) -> Self {
        self.look = Some(Look::Read(Box::new(look)));
        self
    }

    /// Why no builder can make a plant of this recipe, if so.
    pub fn unbuildable(&self) -> Option<String> {
        if self.state.is_cut() && !self.has_trunk() {
            return Some(format!("state = \"{}\" needs a trunk to cut, and {} has none", self.state.as_str(), self.id));
        }
        if let Some(p) = &self.patch {
            if self.has_trunk() {
                return Some(format!("[patch] is ground cover, and {} is a tree", self.id));
            }
            if !(0.1..=50.0).contains(&p.size) || p.spacing.is_some_and(|s| s <= 0.0 || !s.is_finite()) || !(1..=32).contains(&p.plants) {
                return Some("[patch] needs a size from 0.1 to 50 metres, a spacing above 0 and 1 to 32 plants".into());
            }
        }
        if self.nodes.is_some() {
            return None;
        }
        Some("nothing says how to build this plant: it needs [nodes]".into())
    }

    pub fn to_toml(&self) -> Result<String, toml::ser::Error> {
        toml::to_string_pretty(self)
    }

    /// Grown as a trunk with branches, rather than put together by a builder.
    pub fn is_tree(&self) -> bool {
        matches!(
            self.solver,
            GrowthSolver::Excurrent | GrowthSolver::Decurrent
        )
    }

    /// This recipe in another state, if its plant can be in it.
    pub fn in_state(mut self, state: PlantState) -> Result<Self, String> {
        self.state = state;
        self.unbuildable().map_or(Ok(self), Err)
    }

    /// This recipe as a square of ground cover, `size` metres wide.
    pub fn as_patch(mut self, size: f32) -> Result<Self, String> {
        self.patch = Some(PatchParams { size, ..self.patch.unwrap_or_default() });
        self.unbuildable().map_or(Ok(self), Err)
    }

    /// Whether a saw leaves a stump of it.
    pub fn has_trunk(&self) -> bool {
        self.is_tree() || self.solver == GrowthSolver::Palm
    }

    /// The recipe for one individual: height, spread, lean, limb angles and crown shape vary with `seed`.
    ///
    /// `authored_seed` gives the recipe exactly as written. Use the result for both growing and meshing.
    pub fn individual(&self, seed: u64) -> Self {
        let mut r = self.clone();
        // The plants of a patch are drawn one by one when it is built.
        if self.patch.is_some() {
            return r;
        }
        r.variation = 0.0;
        let is_tree = self.is_tree();
        let k = self.variation.clamp(0.0, 1.5) * if is_tree { 1.0 } else { 0.55 };
        let authored = seed == self.authored_seed.unwrap_or(self.default_seed);
        r.draw_individual(seed, authored);
        if authored || k <= 0.0 {
            return r;
        }
        let drawn = r.clone();
        let mut rng = crate::LineageId::root(seed).rng(0x1D1F);
        let mut vary = |amount: f32| 1.0 + rng.signed() * amount * k;
        // `vigour` moves everything together (site and luck); `build` trades height against spread.
        let (vigour, build) = (vary(0.16), vary(0.17));
        let g = &mut r.growth;
        g.height *= vigour * build;
        g.crown_radius *= vigour / build * vary(0.08);
        g.trunk_radius *= vigour * vary(0.12);
        for name in self.individuals.keys() {
            if let (Some(to), Some(from)) = (r.field(name), drawn.clone().field(name)) {
                *to = *from;
            }
        }
        r
    }

    /// Settings that `individuals` may name directly.
    fn field(&mut self, name: &str) -> Option<&mut f32> {
        Some(match name {
            "height" => &mut self.growth.height,
            "crown_radius" => &mut self.growth.crown_radius,
            "trunk_radius" => &mut self.growth.trunk_radius,
            "leaf_length" => &mut self.foliage.leaf_length,
            "leaf_width" => &mut self.foliage.leaf_width,
            _ => return None,
        })
    }

    /// Settles every range in `individuals` on this seed's own value.
    fn draw_individual(&mut self, seed: u64, authored: bool) {
        let shared = |salt: u64| crate::LineageId::root(seed ^ salt).rng(0x5A3E).next_f32();
        // Large plants are large in every part, and long leaves are wide ones.
        let (vigour, leaf) = (shared(0x51), shared(0x1EAF));
        let mut ranges = std::mem::take(&mut self.individuals);
        for (name, range) in &mut ranges {
            let own = crate::LineageId::root(name.bytes().fold(seed, |h, b| crate::splitmix64(h ^ u64::from(b)))).rng(0x07A1).next_f32();
            let u = match name.as_str() {
                "height" | "crown_radius" | "trunk_radius" | "cap_diameter" => blend(vigour, own, 0.6),
                "leaf_length" | "leaf_width" => blend(leaf, own, 0.75),
                _ => own,
            };
            let mut v = range[0] + (range[1] - range[0]) * if authored { 0.5 } else { u };
            if let Some(f) = self.field(name) {
                if authored { v = *f } else { *f = v }
            }
            *range = [v; 2];
        }
        self.individuals = ranges;
    }

    /// This individual's value for a name in `individuals`, or `usual` if the recipe gives no range for it.
    pub fn own(&self, name: &str, usual: f32) -> f32 {
        self.individuals.get(name).map_or(usual, |r| 0.5 * (r[0] + r[1]))
    }

    /// Names in `individuals` that the graph also gives a value of its own, which is never read.
    pub fn hidden_values(&self) -> Vec<&str> {
        let own = |n: &&str| self.nodes.as_ref().and_then(|g| g.get(*n)).is_some_and(crate::form_nodes::is_value);
        self.individuals.keys().map(String::as_str).filter(own).collect()
    }

    /// Values written in the recipe itself that no formula of their group reads, with the group before the name, and the most similar name there.
    pub fn unread_values(&self) -> Vec<(String, String)> {
        fn look(graph: &crate::NodeGraph, path: &str, out: &mut Vec<(String, String)>) {
            let mut used = std::collections::BTreeSet::new();
            read_in(graph, &mut used);
            for (name, node) in graph {
                match node {
                    crate::NodeInput::Table(t) if crate::form_nodes::op_of(node).is_none() => look(t, &format!("{path}.{name}"), out),
                    _ if crate::form_nodes::is_value(node) && !used.contains(name) => out.push((format!("{path}.{name}"), crate::form_nodes::like(name, used.iter().map(String::as_str)))),
                    _ => {}
                }
            }
        }
        let mut out = Vec::new();
        self.nodes.iter().for_each(|g| look(g, "nodes", &mut out));
        // A shared group may offer more than one plant needs.
        out.retain(|v| self.written.contains(&v.0));
        // What reads a value that `with` hands in has a say in how many different pieces there are.
        let mut handed = Vec::new();
        self.nodes.iter().for_each(|g| crate::form_nodes::handed(g, &mut handed));
        out.retain(|v| {
            let mut at = self.nodes.as_ref();
            let mut steps = v.0.split('.').skip(1).peekable();
            while let (Some(group), Some(step)) = (at, steps.next()) {
                match group.get(step) {
                    Some(crate::NodeInput::Table(t)) if steps.peek().is_some() => at = Some(t),
                    Some(node) => return !crate::form_nodes::uses(node).iter().any(|n| handed.contains(&n.as_str())),
                    None => break,
                }
            }
            true
        });
        out
    }

    /// Names in `individuals` that no formula of the graph uses: misspelt, or left over.
    pub fn unused_ranges(&self) -> Vec<&str> {
        let mut used = std::collections::BTreeSet::new();
        self.nodes.iter().for_each(|n| read_in(n, &mut used));
        let known = |name: &str| ["height", "crown_radius", "trunk_radius", "leaf_length", "leaf_width"].contains(&name);
        self.individuals.keys().map(String::as_str).filter(|n| !used.contains(*n) && !known(n)).collect()
    }
}

/// Where the values stand that a graph gives itself, before shared groups fill it.
fn written(graph: &crate::NodeGraph, path: &str, out: &mut Vec<String>) {
    for (name, node) in graph.iter().filter(|n| n.0 != "shared") {
        match node {
            _ if crate::form_nodes::is_value(node) => out.push(format!("{path}.{name}")),
            crate::NodeInput::Table(t) if crate::form_nodes::op_of(node).is_none() => written(t, &format!("{path}.{name}"), out),
            _ => {}
        }
    }
}

/// Every name that a formula of the graph or of its groups reads.
fn read_in(graph: &crate::NodeGraph, out: &mut std::collections::BTreeSet<String>) {
    for node in graph.values() {
        match node {
            crate::NodeInput::Table(t) if crate::form_nodes::op_of(node).is_none() => read_in(t, out),
            _ => out.extend(crate::form_nodes::uses(node)),
        }
    }
}

/// Whether a graph or one of its groups makes the one skin of a tree's wood.
fn joins(graph: &crate::NodeGraph) -> bool {
    graph.values().any(|node| match crate::form_nodes::op_of(node) {
        Some((op, inputs)) => op == "sweep" && inputs.get("join").is_some_and(|j| !matches!(j, crate::NodeInput::Flag(false) | crate::NodeInput::Number(0.0))),
        None => matches!(node, crate::NodeInput::Table(t) if joins(t)),
    })
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ImpostorUse {
    /// For plants of 2.5 m and up.
    #[default]
    Auto,
    Always,
    Never,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct LodParams {
    /// Whether a picture of the plant replaces it in the distance.
    pub impostor: ImpostorUse,
}

/// Suggested motion for engines with a simple wind shader, passed on in the manifest.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct WindParams {
    /// How far the plant swings, in metres.
    pub sway: f32,
    /// Swings per second.
    pub rate: f32,
    /// Strength of gusts, 0 to 1.
    pub gust: f32,
}

impl Default for WindParams {
    fn default() -> Self {
        Self { sway: 0.08, rate: 0.70, gust: 0.25 }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GrowthParams {
    /// Total approximate mature height in meters.
    pub height: f32,
    /// Approximate crown horizontal radius in meters.
    pub crown_radius: f32,
    /// Trunk base radius in meters.
    pub trunk_radius: f32,
}


#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BarkParams {
    /// Base lower-trunk linear-ish RGB albedo (0..1).
    pub base_color: [f32; 3],
    /// Secondary crevice / fissure RGB albedo.
    pub crevice_color: [f32; 3],
    /// Upper-trunk color (e.g. coppery red upper Scots Pine or crisp white Silver Birch).
    pub upper_color: [f32; 3],
    #[serde(default = "default_roughness")]
    pub roughness: f32,
    /// Width of bark that one repeat of the texture covers, in metres. Thick trunks with coarse bark need more, or the repeats show.
    #[serde(default = "default_bark_tile", skip_serializing_if = "is_default_bark_tile")]
    pub tile: f32,
    /// Young wood, on the cut face of a stump.
    #[serde(default = "default_wood", skip_serializing_if = "is_default_wood")]
    pub wood_color: [f32; 3],
    /// The old wood inside it. The same colour for trees whose heartwood does not show.
    #[serde(default = "default_heart", skip_serializing_if = "is_default_heart")]
    pub heart_color: [f32; 3],
}

fn default_roughness() -> f32 { 0.88 }

fn default_bark_tile() -> f32 {
    1.0
}

fn is_default_bark_tile(x: &f32) -> bool {
    *x == 1.0
}

fn default_wood() -> [f32; 3] { [0.56, 0.39, 0.22] }
fn default_heart() -> [f32; 3] { [0.40, 0.235, 0.115] }
fn is_default_wood(c: &[f32; 3]) -> bool { *c == default_wood() }
fn is_default_heart(c: &[f32; 3]) -> bool { *c == default_heart() }

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FoliageParams {
    /// Whether this species sheds leaves in winter (false for evergreen conifers).
    #[serde(default = "default_deciduous")]
    pub deciduous: bool,
    /// Individual leaf/needle length in meters.
    pub leaf_length: f32,
    /// Individual leaf width in meters.
    pub leaf_width: f32,
    /// Share of its twigs that a tree keeps, from 0.1 to 1.
    #[serde(default = "default_density")]
    pub canopy_density: f32,
    /// Base summer foliage RGB.
    pub summer_color: [f32; 3],
    /// Spring fresh-shoot RGB.
    pub spring_color: [f32; 3],
    /// Autumn senescence RGB.
    pub autumn_color: [f32; 3],
    /// Backlit subsurface scattering tint RGB.
    pub sss_color: [f32; 3],
    #[serde(default = "default_leaf_rough")]
    pub roughness: f32,
}

fn default_deciduous() -> bool { true }
fn default_density() -> f32 { 1.0 }
fn default_leaf_rough() -> f32 { 0.44 }

impl Default for FoliageParams {
    fn default() -> Self {
        Self {
            deciduous: false,
            leaf_length: 0.08,
            leaf_width: 0.04,
            canopy_density: 1.0,
            summer_color: [0.22, 0.36, 0.14],
            spring_color: [0.28, 0.44, 0.16],
            autumn_color: [0.42, 0.24, 0.08],
            sss_color: [0.36, 0.52, 0.18],
            roughness: 0.52,
        }
    }
}

impl FoliageParams {
    pub fn color_for_season(&self, season: Season) -> Vec3 {
        let c = match season {
            Season::Spring => self.spring_color,
            Season::Summer => self.summer_color,
            Season::Autumn => self.autumn_color,
            Season::Winter => {
                if self.deciduous {
                    self.autumn_color
                } else {
                    // Subtle cool/darker winter evergreen shift (no thinning!)
                    [self.summer_color[0] * 0.86, self.summer_color[1] * 0.90, self.summer_color[2] * 0.94]
                }
            }
        };
        Vec3::from_array(c)
    }

    /// Linear multiplier that recolours foliage baked for season `from` as season `to`.
    pub fn season_multiplier(&self, from: Season, to: Season) -> Vec3 {
        if !self.deciduous || from == to {
            return Vec3::ONE;
        }
        let (a, b) = (self.color_for_season(from), self.color_for_season(to));
        (b / a.max(Vec3::splat(0.02))).clamp(Vec3::splat(0.1), Vec3::splat(8.0))
    }
}

/// Whether an 8×8 hemi-octahedral impostor atlas is recommended for distant rendering.
pub fn impostor_recommended(recipe: &SpeciesRecipe, height_m: f32) -> bool {
    match recipe.lod.impostor {
        ImpostorUse::Auto => height_m >= 2.5,
        ImpostorUse::Always => true,
        ImpostorUse::Never => false,
    }
}

impl TargetProfile {
    pub fn as_str(self) -> &'static str {
        match self {
            TargetProfile::Nanite => "standard",
            TargetProfile::Lod => "lod",
            TargetProfile::Ue57 => "ue5.7",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "standard" | "nanite" => Some(TargetProfile::Nanite),
            "lod" => Some(TargetProfile::Lod),
            "ue5.7" | "ue57" | "ue5_7" => Some(TargetProfile::Ue57),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ForceVolumeKind {
    TopiarySdf,
    RepelBox,
    AttractSphere,
}

impl ForceVolumeKind {
    pub fn as_str(self) -> &'static str {
        match self {
            ForceVolumeKind::TopiarySdf => "topiary_sdf",
            ForceVolumeKind::RepelBox => "repel_box",
            ForceVolumeKind::AttractSphere => "attract_sphere",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum EditOp {
    PrunePlane {
        #[serde(default)]
        lineage: String,
        t: f32,
        plane_normal: [f32; 3],
        spawn_regrowth: bool,
        #[serde(default)]
        emit_debris: bool,
    },
    GuideSpline {
        target_role: String,
        points: Vec<[f32; 3]>,
        strength: f32,
    },
    ForceVolume {
        kind: ForceVolumeKind,
        center: [f32; 3],
        half_extents: [f32; 3],
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOML: &str = r#"
        id = "t"
        display_name = "T"
        family = "broadleaf"
        solver = "decurrent"
        default_seed = 7
        [growth]
        height = 10.0
        crown_radius = 4.0
        trunk_radius = 0.4
        [bark]
        style = "furrowed_oak"
        base_color = [0.2, 0.2, 0.2]
        crevice_color = [0.1, 0.1, 0.1]
        upper_color = [0.2, 0.2, 0.2]
        [nodes.out]
        op = "sweep"
        line = "@stem"
        join = true
        [nodes.stem]
        op = "line"
        length = "height"
    "#;

    #[test]
    fn a_value_that_nothing_reads_is_named() {
        let graph = "[nodes]\nbent = 2\nlenght = \"3 * bent\"\n[nodes.leaf_picture]\nshared = \"netted_leaf\"\nvens = 9\n[nodes.out]";
        let r = SpeciesRecipe::from_toml(&TOML.replacen("[nodes.out]", graph, 1)).unwrap();
        let idle = r.unread_values();
        assert_eq!(idle.iter().map(|v| v.0.as_str()).collect::<Vec<_>>(), ["nodes.leaf_picture.vens", "nodes.lenght"]);
        assert!(idle[0].1.contains("veins"), "{idle:?}");
    }

    #[test]
    fn individuals_depend_only_on_the_seed() {
        let r = SpeciesRecipe::from_toml(TOML).unwrap();
        assert_eq!(r.individual(7).growth.height, 10.0);
        let h = r.individual(8).growth.height;
        assert_ne!(h, 10.0);
        // Re-saving with another default seed (as the studio and the exporter do) must not change any plant.
        let mut saved = r.clone();
        saved.default_seed = 8;
        let back = SpeciesRecipe::from_toml(&saved.to_toml().unwrap()).unwrap();
        assert_eq!(back.individual(8).growth.height, h);
        assert_eq!(back.individual(7).growth.height, 10.0);
    }

    #[test]
    fn a_recipe_that_no_builder_can_make_is_refused() {
        let bare = TOML.split("[nodes.out]").next().unwrap();
        let with = |solver: &str| SpeciesRecipe::from_toml(&bare.replacen("solver = \"decurrent\"", solver, 1));
        for wrong in ["solver = \"decurrent\"", "solver = \"shrub\"", "solver = \"vine\"", "solver = \"palm\"", "solver = \"grass\"", "solver = \"grass\"\nvariant = \"canes\"", "solver = \"deadwood\"", "solver = \"succulent\"", "solver = \"fern\""] {
            assert!(with(wrong).unwrap_err().to_string().contains("[nodes]"), "{wrong}");
        }
    }

    #[test]
    fn old_tables_are_told_what_became_of_them() {
        for old in ["[[assembly.part]]\nname = \"plant\"", "[forb]\nfoot = 0.1", "[forb.leaf.blade]\nbend = 20.0", "[cane]\nculms = 9", "[shrub.canes]\nrods = 3", "[vine]\nstems = 3", "[broadleaf.twig]\npairs = 3", "[conifer]\nwhorl_tiers = 9"] {
            let e = SpeciesRecipe::from_toml(&format!("{TOML}\n{old}\n")).unwrap_err();
            assert!(e.to_string().contains("[nodes]"), "{e}");
        }
    }

    #[test]
    fn export_fields_are_optional_but_not_free_text() {
        let r = SpeciesRecipe::from_toml(TOML).unwrap();
        assert!(!r.is_static && r.wind == WindParams { sway: 0.08, rate: 0.70, gust: 0.25 });
        assert!(impostor_recommended(&r, 2.5) && !impostor_recommended(&r, 2.4));
        let text = r.to_toml().unwrap();
        assert!(!text.contains("static") && !text.contains("[wind]") && !text.contains("[lod]"), "{text}");
        let with = |more: &str| SpeciesRecipe::from_toml(&format!("{TOML}\n{more}"));
        assert!(impostor_recommended(&with("[lod]\nimpostor = \"always\"").unwrap(), 0.1));
        assert!(!impostor_recommended(&with("[lod]\nimpostor = \"never\"").unwrap(), 30.0));
        assert_eq!(with("[wind]\nsway = 0.5").unwrap().wind, WindParams { sway: 0.5, ..Default::default() });
        for wrong in ["[lod]\nimpostor = \"sometimes\"", "[lod]\ncards = 1", "[wind]\nspeed = 1.0"] {
            assert!(with(wrong).is_err(), "{wrong}");
        }
    }
}
