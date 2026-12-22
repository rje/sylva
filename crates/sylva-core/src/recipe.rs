//! Declarative species recipe schema (`recipes/*.toml`).

use glam::Vec3;
use serde::{Deserialize, Serialize};

/// Shared foliage dimension & age bounds across TOML recipes, CLI, Quick/Graph Studio sliders, Python, and MCP.
pub const AGE_MIN: f32 = 0.25;
pub const AGE_MAX: f32 = 1.50;
pub const CANOPY_DENSITY_MIN: f32 = 0.10;
pub const CANOPY_DENSITY_MAX: f32 = 3.20;
pub const LEAF_LEN_MIN: f32 = 0.015;
pub const LEAF_LEN_MAX: f32 = 0.35;
pub const LEAF_WIDTH_MIN: f32 = 0.005;
pub const LEAF_WIDTH_MAX: f32 = 0.25;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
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

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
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

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TargetProfile {
    #[default]
    #[serde(alias = "standard")]
    Nanite,
    Lod,
    #[serde(alias = "ue5.7", alias = "ue5_7")]
    Ue57,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GrowthSolver {
    #[default]
    PalubickiSelfOrg,
    ConiferWhorled,
    WeberPenn,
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

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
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
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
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

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpeciesRecipe {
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
    #[serde(default)]
    pub style: StyleProfile,
    #[serde(default)]
    pub target: TargetProfile,

    pub growth: GrowthParams,
    pub bark: BarkParams,
    #[serde(default)]
    pub foliage: FoliageParams,
    #[serde(default)]
    pub conifer: Option<ConiferParams>,
    #[serde(default)]
    pub variant: Option<String>,
    #[serde(default)]
    pub accent_color: Option<[f32; 3]>,
    #[serde(default)]
    pub edits: Vec<EditOp>,
}

fn default_seed() -> u64 {
    42
}
fn default_age() -> f32 {
    1.0
}

impl SpeciesRecipe {
    pub fn from_toml(text: &str) -> Result<Self, toml::de::Error> {
        toml::from_str(text)
    }

    pub fn to_toml(&self) -> Result<String, toml::ser::Error> {
        toml::to_string_pretty(self)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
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

#[derive(Clone, Debug, Serialize, Deserialize)]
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

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BarkParams {
    pub style: BarkStyle,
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
    /// Subtle base moss tint strength.
    #[serde(default = "default_moss")]
    pub base_moss: f32,
}

fn default_upper_start() -> f32 { 0.4 }
fn default_roughness() -> f32 { 0.88 }
fn default_disp() -> f32 { 0.018 }
fn default_disp_freq() -> f32 { 10.0 }
fn default_moss() -> f32 { 0.18 }

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FoliageParams {
    pub leaf_shape: LeafShape,
    /// Whether this species sheds leaves in winter (false for evergreen conifers).
    #[serde(default = "default_deciduous")]
    pub deciduous: bool,
    /// Number of unique Synthetic Silviculture twig/spray prototypes (16..24 recommended).
    #[serde(default = "default_proto_count")]
    pub prototype_count: u16,
    /// Leaves/needle-fascicles per twig prototype.
    #[serde(default = "default_leaves_per_proto")]
    pub leaves_per_prototype: u32,
    /// Individual leaf/needle length in meters.
    pub leaf_length: f32,
    /// Individual leaf width in meters.
    pub leaf_width: f32,
    /// Prototype twig overall length in meters.
    pub twig_length: f32,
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
            deciduous: false,
            prototype_count: 0,
            leaves_per_prototype: 0,
            leaf_length: 0.08,
            leaf_width: 0.04,
            twig_length: 0.30,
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

    pub fn effective_density(&self, season: Season) -> f32 {
        if !self.deciduous {
            self.canopy_density
        } else {
            self.canopy_density * season.leaf_density_mult()
        }
    }
}

/// Canonical latency budget (ms) per botanical family shared by Studio HUD, CLI bench, and MCP.
pub fn budget_ms_for_family(family: &str) -> f32 {
    match family {
        "broadleaf" | "conifer" | "palm" => 50.0,
        "shrub" | "vine" | "fern" => 25.0,
        _ => 2.0,
    }
}

/// Whether an 8×8 hemi-octahedral impostor atlas is recommended for distant rendering.
pub fn impostor_recommended(recipe: &SpeciesRecipe, height_m: f32) -> bool {
    height_m >= 2.5
        && !matches!(
            recipe.family.as_str(),
            "fern" | "fungi" | "grass" | "herbaceous" | "shrub" | "vine"
        )
        && recipe.id != "fallen_log"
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

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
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

#[derive(Clone, Debug, Serialize, Deserialize)]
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
