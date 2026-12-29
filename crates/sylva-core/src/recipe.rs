//! Declarative species recipe schema (`recipes/*.toml`).

use glam::Vec3;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::sync::atomic::Ordering::Relaxed;
use toml::Table;

/// Shared foliage dimension & age bounds across TOML recipes, CLI, Quick/Graph Studio sliders and Python.
pub const AGE_MIN: f32 = 0.25;
pub const AGE_MAX: f32 = 1.50;
pub const CANOPY_DENSITY_MIN: f32 = 0.10;
pub const CANOPY_DENSITY_MAX: f32 = 3.20;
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

    pub fn leaf_density_mult(self) -> f32 {
        match self {
            Season::Spring => 0.78,
            Season::Summer => 1.0,
            Season::Autumn => 0.88,
            Season::Winter => 0.0,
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
    PalubickiSelfOrg,
    ConiferWhorled,
    /// One leader, tiers of boughs, hanging twigs (spruce, fir, larch).
    Excurrent,
    /// A short trunk dissolving into a spreading crown (oak, lime).
    Decurrent,
    Palm,
    Fern,
    Shrub,
    Vine,
    Grass,
    Herbaceous,
    Succulent,
    Fungi,
    Deadwood,
}

/// The bark of the `ridged` style. The defaults make the soft, stringy bark of a redwood.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct BarkRidges {
    /// Ridges side by side in one repeat of the texture (`bark.tile`).
    pub across: u32,
    /// Ridges one above the other in one repeat: 1 = as long as the repeat is wide.
    pub along: u32,
    /// Width of the furrows, least and most, as a share of a ridge.
    pub furrow: [f32; 2],
    /// Depth of the furrows [0..1].
    pub depth: f32,
    /// How far ridges wander from side to side: 0 = straight.
    pub weave: f32,
    /// How far the ridges are split into strings [0..1]: 0 = smooth, 1 = shaggy.
    pub fray: f32,
    /// How much the bark weathers to grey, in streaks many metres long [0..1].
    pub weather: f32,
}

impl Default for BarkRidges {
    fn default() -> Self {
        Self { across: 15, along: 1, furrow: [0.16, 0.36], depth: 0.72, weave: 0.5, fray: 0.7, weather: 0.5 }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum BarkStyle {
    #[default]
    FurrowedOak,
    BirchLenticel,
    WillowRidged,
    ScotsPinePlated,
    SpruceScaly,
    PalmRinged,
    SmoothGrey,
    WeatheredGrey,
    GreenCulm,
    FibrousFern,
    CypressFibrous,
    /// Long ridges that run into one another, parted by furrows. `bark.ridges` says how many, how long and how frayed.
    Ridged,
    /// Waxy skin of cacti and other stem succulents: fine wrinkles, pale flecks and corky scars.
    SucculentSkin,
    /// Smooth bark that sheds thin plates and leaves a patchwork of base, crevice and paler colours (plane, eucalyptus).
    Mottled,
    /// Smooth bark shed in long upright ribbons, which leave streaks of base, crevice and paler colours (many gum trees).
    Ribboned,
    /// Thick bark cracked into small, nearly square blocks (pear, dogwood, persimmon, monkey puzzle).
    Blocky,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LeafShape {
    #[default]
    OakLobed,
    BirchSerrate,
    WillowLanceolate,
    PineNeedleFascicle,
    SpruceNeedleSpray,
    MaplePalmate,
    OliveNarrow,
    CypressScale,
    IvyLobed,
    RhododendronOblong,
    BuxusOval,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SpeciesRecipe {
    /// The form of the recipe itself. An older one is upgraded when it is read; without this it counts as version 1.
    #[serde(default = "first_version", skip_serializing_if = "is_first")]
    pub recipe_version: u32,
    pub id: String,
    pub display_name: String,
    pub family: String,
    pub solver: GrowthSolver,
    #[serde(default = "default_seed")]
    pub default_seed: u64,
    #[serde(default = "default_age")]
    pub age: f32,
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

    pub growth: GrowthParams,
    pub bark: BarkParams,
    /// Where roots and boughs grow out of the trunk of a tree.
    #[serde(default, skip_serializing_if = "CollarParams::is_default")]
    pub collar: CollarParams,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub herb: Option<crate::HerbForm>,
    /// Soft plants put together from named leaves and flowers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub forb: Option<crate::ForbForm>,
    /// Shape of an `excurrent` tree's crown.
    #[serde(default, skip_serializing_if = "crate::CrownParams::is_default")]
    pub crown: crate::CrownParams,
    /// Domes of moss shoots.
    #[serde(default, skip_serializing_if = "is_default")]
    pub cushion: crate::CushionParams,
    /// Funnel-shaped mushrooms.
    #[serde(default, skip_serializing_if = "is_default")]
    pub funnel: crate::FunnelParams,
    /// A stand of jointed culms.
    #[serde(default, skip_serializing_if = "is_default")]
    pub cane: crate::CaneForm,
    /// A fountain of long blades with plumes.
    #[serde(default, skip_serializing_if = "is_default")]
    pub tussock: crate::TussockForm,
    /// Fronds divided two or three times, and how they stand.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fern: Option<crate::FernForm>,
    /// How a broadleaf tree differs from an oak.
    #[serde(default, skip_serializing_if = "is_default")]
    pub broadleaf: crate::BroadleafForm,
    /// A shrub: its stems, shoots, leaves and flowers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shrub: Option<crate::ShrubParams>,
    /// Climbers: stems, how they hold on, leaves and flowers.
    #[serde(default, skip_serializing_if = "is_default")]
    pub vine: crate::VineForm,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rosette: Option<crate::RosetteParams>,
    /// A plant or thing built by a graph of general operations.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nodes: Option<crate::NodeGraph>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub palm: Option<crate::PalmForm>,
    #[serde(default)]
    pub foliage: FoliageParams,
    #[serde(default)]
    pub conifer: Option<ConiferParams>,
    #[serde(default)]
    pub variant: Option<String>,
    /// Never moves: exported without bones, wind and seasonal tint.
    #[serde(default, rename = "static", skip_serializing_if = "is_default")]
    pub is_static: bool,
    #[serde(default, skip_serializing_if = "is_default")]
    pub wind: WindParams,
    #[serde(default, skip_serializing_if = "is_default")]
    pub lod: LodParams,
    /// Colour of what stands out, as the builder understands it: the plumes of a tussock, the spines and teeth of a rosette, the ripe
    /// ears of a herb, the open flowers of a climber. Builders whose tables name their own colours do not read it.
    #[serde(default)]
    pub accent_color: Option<[f32; 3]>,
    /// Name of a built-in scan for the accent material, laid out for the plant that uses it.
    #[serde(default)]
    pub accent_scan: Option<String>,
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
    /// Which names of `individuals` a builder has asked for, one bit each in their order. Copies of a recipe share it.
    #[serde(skip)]
    pub asked: std::sync::Arc<std::sync::atomic::AtomicU64>,
    #[serde(default)]
    pub edits: Vec<EditOp>,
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
        if text.lines().any(|l| l.trim_start().starts_with("[assembly]") || l.trim_start().starts_with("[[assembly.part]]")) {
            let why = "[assembly] is gone: such plants are graphs now, in [nodes]. Start from the [nodes] of a plant like yours (docs/guide.md), or build this recipe with Sylva 1.1";
            return Err(serde::de::Error::custom(why));
        }
        let mut r: Self = crate::version::upgraded(text)?.map_or_else(|| toml::from_str(text), Table::try_into)?;
        if let Some(wrong) = r.forb.as_ref().and_then(crate::ForbForm::unknown_name) {
            return Err(serde::de::Error::custom(wrong));
        }
        if let Some(wrong) = r.unbuildable() {
            return Err(serde::de::Error::custom(wrong));
        }
        if let Some(graph) = &r.nodes {
            crate::form_nodes::check(graph, r.individuals.keys().map(String::as_str)).map_err(serde::de::Error::custom)?;
        }
        r.authored_seed.get_or_insert(r.default_seed);
        Ok(r)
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
        let named = |names: &[&str]| self.variant.as_deref().is_some_and(|v| names.contains(&v));
        if self.nodes.is_some() || self.forb.is_some() || self.herb.is_some() {
            return None;
        }
        let (solver, ways, ok) = match self.solver {
            GrowthSolver::Fern => ("fern", " or [fern]", self.fern.is_some()),
            GrowthSolver::Grass => ("grass", ", or variant = \"meadow\", \"tussock\" or \"cane\"", named(&["meadow", "tussock", "cane"])),
            GrowthSolver::Fungi => ("fungi", ", or variant = \"funnel\" or \"cushion\"", named(&["funnel", "cushion"])),
            GrowthSolver::Succulent => ("succulent", " or [rosette]", self.rosette.is_some()),
            GrowthSolver::Herbaceous => ("herbaceous", " or [rosette]", self.rosette.is_some()),
            GrowthSolver::Deadwood => ("deadwood", "", false),
            _ => return None,
        };
        (!ok).then(|| format!("nothing says how to build this plant: solver = \"{solver}\" needs [nodes], [forb]{ways}"))
    }

    /// The tables this plant's builder reads, the most telling one first. None for a builder that knows sizes and colours only.
    pub fn read_tables(&self) -> &'static [&'static str] {
        use GrowthSolver::*;
        let named = |name: &str| self.variant.as_deref() == Some(name);
        // In the order in which a builder is chosen; the first that fits builds the plant.
        match self.solver {
            Excurrent => &["conifer", "crown", "collar"],
            Decurrent => &["broadleaf", "crown", "collar"],
            ConiferWhorled => &["conifer", "collar"],
            PalubickiSelfOrg => &["collar"],
            _ if self.nodes.is_some() => &["nodes"],
            _ if self.forb.is_some() => &["forb"],
            _ if self.herb.is_some() => &["herb"],
            Vine => &["vine", "shrub"],
            Shrub => &["shrub"],
            Fern if self.fern.is_some() => &["fern"],
            Fungi if named("cushion") => &["cushion"],
            Fungi if named("funnel") => &["funnel"],
            Grass if named("cane") => &["cane"],
            Grass if named("tussock") => &["tussock"],
            _ if self.rosette.is_some() => &["rosette"],
            Palm => &["palm"],
            _ => &[],
        }
    }

    /// Tables that say how another kind of plant is built. This plant's builder does not read them.
    pub fn idle_tables(&self) -> Vec<&'static str> {
        let read = self.read_tables();
        let written = [
            ("forb", self.forb.is_some()),
            ("herb", self.herb.is_some()),
            ("rosette", self.rosette.is_some()),
            ("shrub", self.shrub.is_some()),
            ("fern", self.fern.is_some()),
            ("palm", self.palm.is_some()),
            ("conifer", self.conifer.is_some()),
            ("vine", !is_default(&self.vine)),
            ("crown", !crate::CrownParams::is_default(&self.crown)),
            ("collar", !CollarParams::is_default(&self.collar)),
            ("broadleaf", !is_default(&self.broadleaf)),
            ("cushion", !is_default(&self.cushion)),
            ("funnel", !is_default(&self.funnel)),
            ("cane", !is_default(&self.cane)),
            ("tussock", !is_default(&self.tussock)),
        ];
        written.into_iter().filter(|(name, on)| *on && !read.contains(name)).map(|(name, _)| name).collect()
    }

    pub fn to_toml(&self) -> Result<String, toml::ser::Error> {
        toml::to_string_pretty(self)
    }

    /// Grown as a trunk with branches, rather than put together by a builder.
    pub fn is_tree(&self) -> bool {
        matches!(
            self.solver,
            GrowthSolver::PalubickiSelfOrg | GrowthSolver::ConiferWhorled | GrowthSolver::Excurrent | GrowthSolver::Decurrent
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
        g.crown_base = (g.crown_base * vary(0.30)).clamp(0.02, 0.75);
        g.root_flare *= vary(0.30);
        g.apical_dominance = (g.apical_dominance * vary(0.20)).clamp(0.10, 0.95);
        g.gnarl = (g.gnarl * vary(0.35)).clamp(0.0, 1.0);
        g.branch_angle_deg = (g.branch_angle_deg * vary(0.16)).clamp(18.0, 78.0);
        g.gravitropism *= vary(0.30);
        g.self_prune_light = (g.self_prune_light * vary(0.25)).clamp(0.05, 0.60);
        g.max_branches = (g.max_branches as f32 * vary(0.15)).round() as u32;
        if is_tree {
            let lean = 0.10 * (0.3 + self.growth.gnarl);
            g.trunk_lean[0] += (vary(1.0) - 1.0) * lean;
            g.trunk_lean[2] += (vary(1.0) - 1.0) * lean;
        }
        if let Some(c) = &mut r.conifer {
            c.whorl_tiers = (c.whorl_tiers as f32 * vary(0.14)).round().max(4.0) as u32;
            // Keeps umbrella (< 0.6) and conical crowns on their own side.
            let shape = c.crown_shape * vary(0.18);
            c.crown_shape = if c.crown_shape < 0.6 { shape.min(0.59) } else { shape.max(0.61) };
            c.droop_deg *= vary(0.28);
            c.tip_upturn *= vary(0.25);
            c.bare_lower_fraction = (c.bare_lower_fraction * vary(0.30)).clamp(0.02, 0.72);
        }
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
            "crown_base" => &mut self.growth.crown_base,
            "trunk_radius" => &mut self.growth.trunk_radius,
            "leaf_length" => &mut self.foliage.leaf_length,
            "leaf_width" => &mut self.foliage.leaf_width,
            _ => return None,
        })
    }

    /// Settles every range in `individuals` on this seed's own value.
    fn draw_individual(&mut self, seed: u64, authored: bool) {
        let (tall, leaf_area) = (self.growth.height, self.foliage.leaf_length * self.foliage.leaf_width);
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
        // Plants with small leaves carry more of them, and a taller conifer is an older one, with more yearly rings of boughs.
        let area = self.foliage.leaf_length * self.foliage.leaf_width;
        let count = &mut self.foliage.leaves_per_prototype;
        *count = (*count as f32 * (leaf_area / area.max(1e-9)).clamp(0.6, 1.8)).round() as _;
        if let Some(c) = &mut self.conifer {
            c.whorl_tiers = (c.whorl_tiers as f32 * self.growth.height / tall.max(1e-3)).round() as _;
        }
    }

    /// This individual's value for a trait its builder knows, or `usual` if the recipe gives no range for it.
    pub fn own(&self, name: &str, usual: f32) -> f32 {
        let Some((i, r)) = self.individuals.iter().enumerate().find(|(_, (k, _))| *k == name).map(|(i, (_, r))| (i, r)) else { return usual };
        let bit = 1 << i.min(63);
        if self.asked.load(Relaxed) & bit == 0 {
            self.asked.fetch_or(bit, Relaxed);
        }
        0.5 * (r[0] + r[1])
    }

    /// Names in `individuals` that no plant made from this recipe or a copy of it has asked for so far.
    pub fn unasked(&self) -> Vec<&str> {
        let asked = self.asked.load(Relaxed);
        let known = |name: &str| self.clone().field(name).is_some();
        self.individuals.keys().enumerate().filter(|(i, name)| asked & (1 << (*i).min(63)) == 0 && !known(name)).map(|(_, name)| name.as_str()).collect()
    }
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
    /// Fraction of trunk height before main crown limbs begin.
    pub crown_base: f32,
    /// Trunk base radius in meters (overridden/blended by Pipe Model).
    pub trunk_radius: f32,
    /// Pipe model exponent (typically 2.1 - 2.4).
    #[serde(default = "default_pipe_exp")]
    pub pipe_exponent: f32,
    /// Root buttress flare multiplier (0 = none, 0.55 = classic oak).
    #[serde(default = "default_flare")]
    pub root_flare: f32,
    /// Number of harmonic buttress flutes around the base.
    #[serde(default = "default_flare_lobes")]
    pub flare_lobes: u32,
    /// Apical dominance lambda for Extended Borchert-Honda (higher = taller leader).
    #[serde(default = "default_apical")]
    pub apical_dominance: f32,
    /// Upward light-seeking bias.
    #[serde(default = "default_photo")]
    pub phototropism: f32,
    /// Gravity pull (+ = upward anti-gravity, - = downward weeping).
    #[serde(default = "default_gravi")]
    pub gravitropism: f32,
    /// Trunk/limb crookedness and organic gnarl.
    #[serde(default = "default_gnarl")]
    pub gnarl: f32,
    /// Lateral fork angle from parent in degrees.
    #[serde(default = "default_branch_angle")]
    pub branch_angle_deg: f32,
    /// Variation around fork angle in degrees.
    #[serde(default = "default_branch_angle_var")]
    pub branch_angle_var_deg: f32,
    /// Number of self-organizing growth epochs.
    #[serde(default = "default_epochs")]
    pub epochs: u32,
    /// Target maximum branch count for growth budget.
    #[serde(default = "default_max_branches")]
    pub max_branches: u32,
    /// Maximum branch hierarchy order.
    #[serde(default = "default_max_order")]
    pub max_order: u8,
    /// Light threshold below which interior buds abort (creates natural sky holes).
    #[serde(default = "default_prune_light")]
    pub self_prune_light: f32,
    /// Slight lean vector (e.g., willow leaning over water).
    #[serde(default)]
    pub trunk_lean: [f32; 3],
    /// Adds drooping whip shoots (weeping willow, pendulous silver birch).
    #[serde(default)]
    pub pendulous_whips: f32,
    /// Average whip length in meters when `pendulous_whips > 0`.
    #[serde(default = "default_whip_len")]
    pub whip_length: f32,
    /// Exposed root tendrils flaring out at base.
    #[serde(default = "default_root_count")]
    pub exposed_roots: u32,
}

fn default_pipe_exp() -> f32 { 2.25 }
fn default_flare() -> f32 { 0.42 }
fn default_flare_lobes() -> u32 { 6 }
fn default_apical() -> f32 { 0.56 }
fn default_photo() -> f32 { 0.35 }
fn default_gravi() -> f32 { 0.12 }
fn default_gnarl() -> f32 { 0.38 }
fn default_branch_angle() -> f32 { 44.0 }
fn default_branch_angle_var() -> f32 { 14.0 }
fn default_epochs() -> u32 { 10 }
fn default_max_branches() -> u32 { 420 }
fn default_max_order() -> u8 { 4 }
fn default_prune_light() -> f32 { 0.22 }
fn default_whip_len() -> f32 { 3.6 }
fn default_root_count() -> u32 { 5 }

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ConiferParams {
    /// Number of vertical whorl tiers along the live crown.
    pub whorl_tiers: u32,
    /// Branches per whorl (base count, jittered ±1).
    pub branches_per_whorl: u32,
    /// Envelope shape exponent: 1.0 = cone (spruce), 0.35 = flat-topped umbrella (scots pine).
    pub crown_shape: f32,
    /// Downward droop angle of mid/lower whorls (degrees).
    pub droop_deg: f32,
    /// Phototropic upward curl at limb tips.
    pub tip_upturn: f32,
    /// Fraction of lower trunk with bare dead-branch stubs.
    pub bare_lower_fraction: f32,
    /// Number of short deadwood stub branches along bare lower bole.
    pub dead_stub_count: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BarkParams {
    pub style: BarkStyle,
    /// A scanned surface from `sylva-mesh/surfaces` to use in place of the drawn `style`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scan: Option<String>,
    /// Base lower-trunk linear-ish RGB albedo (0..1).
    pub base_color: [f32; 3],
    /// Secondary crevice / fissure RGB albedo.
    pub crevice_color: [f32; 3],
    /// Upper-trunk color (e.g. coppery red upper Scots Pine or crisp white Silver Birch).
    pub upper_color: [f32; 3],
    /// Height fraction where color transitions from `base_color` to `upper_color`.
    #[serde(default = "default_upper_start")]
    pub upper_transition_t: f32,
    #[serde(default = "default_roughness")]
    pub roughness: f32,
    /// Vertex displacement depth in meters for macro bark relief.
    #[serde(default = "default_disp")]
    pub displacement_amp: f32,
    /// Circumferential/longitudinal furrow frequency.
    #[serde(default = "default_disp_freq")]
    pub displacement_freq: f32,
    /// Blocks side by side across about two metres of bark, for the `blocky` style.
    #[serde(default = "default_blocks", skip_serializing_if = "is_default_blocks")]
    pub blocks: u32,
    /// Width of bark that one repeat of the texture covers, in metres. Thick trunks with coarse bark need more, or the repeats show.
    #[serde(default = "default_bark_tile", skip_serializing_if = "is_default_bark_tile")]
    pub tile: f32,
    /// What the `ridged` style draws.
    #[serde(default, skip_serializing_if = "is_default_ridges")]
    pub ridges: BarkRidges,
    /// Subtle base moss tint strength.
    #[serde(default = "default_moss")]
    pub base_moss: f32,
    /// Young wood, on the cut face of a stump.
    #[serde(default = "default_wood", skip_serializing_if = "is_default_wood")]
    pub wood_color: [f32; 3],
    /// The old wood inside it. The same colour for trees whose heartwood does not show.
    #[serde(default = "default_heart", skip_serializing_if = "is_default_heart")]
    pub heart_color: [f32; 3],
    /// Bark that comes off the wood in curls, strips or plates.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub peel: Vec<Peel>,
}

/// One kind of loose bark.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct Peel {
    /// Pieces per square metre of all bark; those that fall on wood outside `wood` are left out.
    pub per_m2: f32,
    /// How far a piece has come off, least and most, in metres.
    pub length: [f32; 2],
    /// Width of a piece across that way, least and most, in metres.
    pub width: [f32; 2],
    /// How far it rolls up on the way to its end, least and most, in turns.
    pub curl: [f32; 2],
    /// They come off down the stem instead of round it.
    pub along: bool,
    /// How far they hang down of their own weight: 0 = not at all, 1 = the end hangs straight.
    pub hang: f32,
    /// How much narrower the loose end is, as a share.
    pub taper: f32,
    /// How uneven that end is, as a share of the length. Long narrow pieces are less uneven.
    pub ragged: f32,
    /// Thickness in metres.
    pub thickness: f32,
    /// Radius of the thinnest and of the thickest wood that sheds it, in metres.
    pub wood: [f32; 2],
    /// Height above the ground from which it does, in metres.
    pub above: f32,
    /// Colour of the side that lay on the wood.
    pub inner_color: [f32; 3],
}

impl Default for Peel {
    fn default() -> Self {
        Self {
            per_m2: 5.0, length: [0.03, 0.12], width: [0.05, 0.2], curl: [0.2, 0.8], along: false, hang: 0.0, taper: 0.3, ragged: 0.45,
            thickness: 0.001, wood: [0.03, 9.0], above: 0.3, inner_color: [0.45, 0.27, 0.16],
        }
    }
}

fn default_upper_start() -> f32 { 0.4 }
fn default_roughness() -> f32 { 0.88 }
fn default_disp() -> f32 { 0.018 }
fn default_disp_freq() -> f32 { 10.0 }
fn is_default_ridges(x: &BarkRidges) -> bool {
    *x == BarkRidges::default()
}

fn default_bark_tile() -> f32 {
    1.0
}

fn is_default_bark_tile(x: &f32) -> bool {
    *x == 1.0
}

fn default_moss() -> f32 { 0.18 }
fn default_blocks() -> u32 { 13 }
fn is_default_blocks(n: &u32) -> bool { *n == default_blocks() }
fn default_wood() -> [f32; 3] { [0.56, 0.39, 0.22] }
fn default_heart() -> [f32; 3] { [0.40, 0.235, 0.115] }
fn is_default_wood(c: &[f32; 3]) -> bool { *c == default_wood() }
fn is_default_heart(c: &[f32; 3]) -> bool { *c == default_heart() }

/// How far up the sculpted base of a tree reaches, in metres.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged, deny_unknown_fields)]
pub enum CollarTop {
    /// Always the same height.
    Fixed { fixed: f32 },
    /// A number of trunk radii, but at least `min`.
    Radii { radii: f32, min: f32 },
    /// Above the lowest bough, within `min`, `max` and a share of the trunk's height; `without_bough` if there is none.
    AboveBough {
        above_bough: f32,
        min: f32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        max: Option<f32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        max_share: Option<f32>,
        without_bough: f32,
    },
}

/// Twisted hollows running up the lower trunk.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CollarFlutes {
    /// Hollows around the trunk.
    pub count: u32,
    /// Turn in radians per metre of height, shared between the hollows.
    pub twist: f32,
    /// Depth at the ground, as a share of the trunk's radius.
    pub depth: f32,
    /// Height in metres at which they have faded out.
    pub top: f32,
    /// Exponent of the fade: below 1 the hollows stay deep for longer.
    pub fade: f32,
}

/// Buttresses that are thin upright walls, as on many rainforest giants. All lengths are shares of the trunk's radius.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Planks {
    /// Height at which a wall leaves the trunk, least and most.
    pub height: [f32; 2],
    /// How far a wall runs out from the trunk's face, least and most.
    pub reach: [f32; 2],
    /// Thickness of a wall's crest.
    pub thickness: f32,
}

/// Cones of wood that rise from the roots into the air: knees, breathing roots.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct Knees {
    /// How many stand round a grown tree. Saplings have none.
    pub count: f32,
    /// Height, least and most, in metres. Most are low.
    pub height: [f32; 2],
    /// Width at the ground as a share of the height, least and most.
    pub width: [f32; 2],
    /// Width of the round top as a share of the width at the ground.
    pub knob: f32,
    /// How far from the trunk they stand, least and most, in metres.
    pub reach: [f32; 2],
    /// Number of roots that they stand along.
    pub rows: u32,
    /// Colour, if it differs from the foot of the trunk.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<[f32; 3]>,
}

impl Default for Knees {
    fn default() -> Self {
        Self { count: 20.0, height: [0.12, 0.7], width: [0.35, 0.6], knob: 0.45, reach: [0.3, 3.0], rows: 7, color: None }
    }
}

/// A second sculpted piece round the boughs above the base.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CollarUpper {
    /// Takes in boughs from this far below the lowest one, in metres.
    pub below: f32,
    /// Takes in boughs up to this far above the lowest one, in metres.
    pub above: f32,
    /// The most boughs it takes in, counted from the lowest.
    pub boughs: u32,
    /// Width of the blend between bough and trunk: share of the bough's radius, least and most in metres.
    #[serde(default = "default_upper_blend")]
    pub blend: [f32; 3],
    /// Size of the sculpting grid's cells in metres.
    #[serde(default = "default_upper_cell")]
    pub cell: f32,
}

fn default_upper_blend() -> [f32; 3] { [1.85, 0.11, 0.24] }
fn default_upper_cell() -> f32 { 0.028 }

/// The sculpted base of a tree, where roots and boughs flow into the trunk, and the collars of its other branches.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct CollarParams {
    /// Every branch joins its parent with the slim collar of a sharp angle, whatever its angle is.
    pub acute: bool,
    /// Whether boughs that leave the trunk low down are sculpted into its base.
    pub boughs: bool,
    /// How far up the sculpted base reaches; if absent, just past the lowest boughs.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub top: Option<CollarTop>,
    /// Whether a trunk of up to 6.5 m may be sculpted in one piece.
    pub whole_trunk: bool,
    /// Twisted hollows running up the lower trunk.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub flutes: Option<CollarFlutes>,
    /// Makes the roots of `growth.exposed_roots` upright walls.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub planks: Option<Planks>,
    /// Woody cones that stand up from the roots around the trunk.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub knees: Option<Knees>,
    /// Swelling of the trunk at the ground, as a share of its radius; if absent, 0.22 of `growth.root_flare`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub flare: Option<f32>,
    /// How fast the swelling dies away up the trunk.
    pub flare_decay: f32,
    /// Above 0, the plain trunk takes over from the sculpted base without a step: it swells at the foot as the base does, and
    /// what limbs add to its width sets in over this many metres.
    /// It also stays whole where it bends over at the top.
    #[serde(skip_serializing_if = "nothing")]
    pub seamless: f32,
    /// Second-order limbs from this radius in metres up are sculpted into the base too.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub limbs_from: Option<f32>,
    /// Width of the blend between bough and trunk: share of the bough's radius, share of the trunk's, least and most in metres.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub blend: Option<[f32; 4]>,
    /// Whether second-order branches near the trunk are sculpted into the boughs they grow on.
    pub second_order: bool,
    /// A second sculpted piece round the boughs higher up.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub upper: Option<CollarUpper>,
}

impl Default for CollarParams {
    fn default() -> Self {
        Self {
            acute: false,
            boughs: true,
            top: None,
            whole_trunk: true,
            flutes: None,
            planks: None,
            knees: None,
            flare: None,
            flare_decay: 9.0,
            seamless: 0.0,
            limbs_from: None,
            blend: None,
            second_order: false,
            upper: None,
        }
    }
}

/// Settings that are off are left out of a written recipe.
fn nothing(v: &f32) -> bool {
    *v == 0.0
}

impl CollarParams {
    fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum VeinStyle {
    /// Smooth skin with a little wax; hardly lets light through.
    #[default]
    Plain,
    /// Parallel lines from foot to tip; on a round leaf, spokes from the middle.
    Along,
    /// Many fine parallel side veins from the midrib to the margin.
    Across,
    /// A midrib with side veins and a net between them.
    Net,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FoliageParams {
    pub leaf_shape: LeafShape,
    /// Scanned leaves from `sylva-mesh/surfaces` to use in place of the drawn `leaf_shape`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scan: Option<String>,
    /// How the picture of a leaf shows its veins, for leaves that a node graph makes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub veins: Option<VeinStyle>,
    /// Whether this species sheds leaves in winter (false for evergreen conifers).
    #[serde(default = "default_deciduous")]
    pub deciduous: bool,
    /// Number of unique Synthetic Silviculture twig/spray prototypes (16..24 recommended).
    #[serde(default = "default_proto_count")]
    pub prototype_count: u16,
    /// Leaves or needle clusters per twig prototype; for `excurrent` trees, needles per metre of shoot.
    #[serde(default = "default_leaves_per_proto")]
    pub leaves_per_prototype: u32,
    /// Individual leaf/needle length in meters.
    pub leaf_length: f32,
    /// Individual leaf width in meters.
    pub leaf_width: f32,
    /// Prototype twig overall length in meters.
    pub twig_length: f32,
    /// Bark of the youngest wood; the upper bark colour if absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub twig_color: Option<[f32; 3]>,
    /// Instance density multiplier across terminal sockets.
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
    /// Optional cone count ratio on conifer shoots (0 = none).
    #[serde(default)]
    pub cone_chance: f32,
}

fn default_deciduous() -> bool { true }
fn default_proto_count() -> u16 { 18 }
fn default_leaves_per_proto() -> u32 { 28 }
fn default_density() -> f32 { 1.0 }
fn default_leaf_rough() -> f32 { 0.44 }

impl Default for FoliageParams {
    fn default() -> Self {
        Self {
            leaf_shape: LeafShape::OakLobed,
            scan: None,
            veins: None,
            deciduous: false,
            prototype_count: 0,
            leaves_per_prototype: 0,
            leaf_length: 0.08,
            leaf_width: 0.04,
            twig_length: 0.30,
            twig_color: None,
            canopy_density: 1.0,
            summer_color: [0.22, 0.36, 0.14],
            spring_color: [0.28, 0.44, 0.16],
            autumn_color: [0.42, 0.24, 0.08],
            sss_color: [0.36, 0.52, 0.18],
            roughness: 0.52,
            cone_chance: 0.0,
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

    pub fn effective_density(&self, season: Season) -> f32 {
        if !self.deciduous {
            self.canopy_density
        } else {
            self.canopy_density * season.leaf_density_mult()
        }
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
        solver = "palubicki_self_org"
        default_seed = 7
        [growth]
        height = 10.0
        crown_radius = 4.0
        crown_base = 0.3
        trunk_radius = 0.4
        [bark]
        style = "furrowed_oak"
        base_color = [0.2, 0.2, 0.2]
        crevice_color = [0.1, 0.1, 0.1]
        upper_color = [0.2, 0.2, 0.2]
    "#;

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
        let with = |solver: &str| SpeciesRecipe::from_toml(&TOML.replacen("solver = \"palubicki_self_org\"", solver, 1));
        for ok in ["solver = \"shrub\"", "solver = \"palm\"", "solver = \"grass\"\nvariant = \"cane\""] {
            assert!(with(ok).is_ok(), "{ok}");
        }
        for wrong in ["solver = \"grass\"", "solver = \"grass\"\nvariant = \"canes\"", "solver = \"deadwood\"", "solver = \"succulent\"", "solver = \"fern\""] {
            assert!(with(wrong).unwrap_err().to_string().contains("[nodes]"), "{wrong}");
        }
    }

    #[test]
    fn an_old_assembly_is_told_what_became_of_it() {
        let e = SpeciesRecipe::from_toml(&format!("{TOML}\n[[assembly.part]]\nname = \"plant\"\n")).unwrap_err();
        assert!(e.to_string().contains("[nodes]"), "{e}");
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

    #[test]
    fn a_collar_table_survives_saving_and_only_shows_when_it_says_something() {
        let plain = SpeciesRecipe::from_toml(TOML).unwrap();
        assert!(!plain.to_toml().unwrap().contains("collar"));
        let with = |lines: &str| SpeciesRecipe::from_toml(&format!("{TOML}\n[collar]\n{lines}"));
        for top in [
            "{ fixed = 3.8 }",
            "{ radii = 4.2, min = 1.1 }",
            "{ above_bough = 2.2, min = 4.0, max_share = 0.96, without_bough = 3.8 }",
        ] {
            let r = with(&format!("top = {top}\nsecond_order = true")).unwrap();
            assert!(r.collar.top.is_some() && r.collar.second_order && r.collar.boughs);
            assert_eq!(SpeciesRecipe::from_toml(&r.to_toml().unwrap()).unwrap().collar, r.collar);
        }
        assert!(with("tpo = 1.0").is_err());
        assert!(with("top = { fixed = 3.8, min = 1.0 }").is_err());
    }

    #[test]
    fn names_of_leaves_and_flowers_must_exist() {
        let with = |lines: &str| SpeciesRecipe::from_toml(&format!("{TOML}\n[forb]\n{lines}"));
        assert!(with("leaf.blade = {}\ntuft = [{ leaf = \"blade\" }]").is_ok());
        assert!(with("stem = [{ leaves = [{ leaf = \"none\" }] }]").is_ok());
        let e = with("leaf.blade = {}\ntuft = [{ leaf = \"balde\" }]").unwrap_err().to_string();
        assert!(e.contains("'balde'") && e.contains("blade"), "{e}");
        let e = with("bloom.star = {}\nstem = [{ head = [{ open = \"star\", bud = \"knob\" }] }]").unwrap_err().to_string();
        assert!(e.contains("'knob'") && e.contains("star"), "{e}");
    }
}
