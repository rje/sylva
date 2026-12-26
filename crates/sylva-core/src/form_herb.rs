//! Herbs with upright stems: what a recipe says about their stems, leaves and flowers.
//!
//! Counts and sizes may be drawn for each plant: a range of the same name in `[individuals]` replaces the value here.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// What the plant is doing in a season.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum HerbStage {
    /// Leaves, no flowers.
    Leafy,
    /// Flowers still closed.
    Bud,
    #[default]
    Bloom,
    /// Spent or ripe; the flowers have lost their colour and the stems are drying.
    Ripe,
    /// Standing dead.
    Dead,
    /// Mown down to stubs.
    Cut,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum HerbLeafKind {
    /// Toothed blades on stalks, in a spiral up the stem.
    #[default]
    Broad,
    /// Narrow, blunt and rolled at the edges, in crossed pairs on leafy shoots: a low cushion on a woody base that lives for
    /// years, with bare flower stalks fanning out of it.
    Narrow,
    /// Grass blades, each on a sheath that starts at a joint of the stem.
    Grass,
}

/// Leaves; their length and width are in `[foliage]`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct HerbLeaf {
    pub kind: HerbLeafKind,
    /// `leaf_count`: leaves on a stem, or on a leafy shoot if `narrow`. Grasses have one at each of four joints.
    pub count: f32,
    /// `petiole_length`: stalk of the largest leaf in metres.
    pub stalk: f32,
    /// Shape of the base of a broad leaf, from tapered (0) to heart-shaped (1).
    pub heart: f32,
    /// Teeth along each side of a broad leaf.
    pub teeth: u32,
}

impl Default for HerbLeaf {
    fn default() -> Self {
        Self { kind: HerbLeafKind::Broad, count: 14.0, stalk: 0.04, heart: 0.3, teeth: 14 }
    }
}

/// A head: a disc of tiny florets with rays around it and green bracts behind. The rays take `accent_color`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct HerbHead {
    /// `head_diameter`: from ray tip to ray tip in metres.
    pub diameter: f32,
    /// `ray_length` in metres.
    pub ray_length: f32,
    /// `ray_count`.
    pub rays: f32,
    pub florets: u32,
    /// `bract_length` in metres.
    pub bract_length: f32,
    pub bracts: u32,
    /// Open florets.
    pub disc_color: [f32; 3],
    /// Florets that are still closed, in the middle.
    pub eye_color: [f32; 3],
    /// The dark or yellow column that stands in an open floret.
    pub anther_color: [f32; 3],
    /// Angle in radians between the stem and the way the head faces: in bud, in bloom and when ripe.
    pub tilt: [f32; 3],
}

impl Default for HerbHead {
    fn default() -> Self {
        Self {
            diameter: 0.05,
            ray_length: 0.017,
            rays: 22.0,
            florets: 300,
            bract_length: 0.008,
            bracts: 30,
            disc_color: [0.70, 0.40, 0.02],
            eye_color: [0.42, 0.36, 0.03],
            anther_color: [0.62, 0.33, 0.02],
            tilt: [0.1, 0.35, 0.3],
        }
    }
}

/// A spike of flowers in whorls. The open flowers take `accent_color`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct HerbSpike {
    /// `spike_length` in metres.
    pub length: f32,
    /// Distance between two whorls in metres.
    pub spacing: f32,
    /// Bare stem between the lowest whorl and the next in metres.
    pub gap: f32,
    /// Flowers in a full whorl.
    pub flowers: f32,
    /// Length of the tube each flower sits in, in metres.
    pub calyx_length: f32,
    pub calyx_color: [f32; 3],
    /// Share of the flowers open at one time.
    pub open: f32,
}

impl Default for HerbSpike {
    fn default() -> Self {
        Self { length: 0.05, spacing: 0.008, gap: 0.016, flowers: 10.0, calyx_length: 0.006, calyx_color: [0.10, 0.062, 0.25], open: 0.25 }
    }
}

/// An ear: spikelets in two ranks. It takes `accent_color` when ripe.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct HerbEar {
    /// `spike_length`: without the awns, in metres.
    pub length: f32,
    pub spikelets: u32,
    /// `florets_per_spikelet`.
    pub florets: f32,
    /// Length and width of a spikelet's scale in metres.
    pub scale: [f32; 2],
    /// `awn_length` in metres; 0 for none.
    pub awn: f32,
    /// How far a ripe ear may nod, in radians.
    pub nod: f32,
}

impl Default for HerbEar {
    fn default() -> Self {
        Self { length: 0.08, spikelets: 18, florets: 4.0, scale: [0.011, 0.0044], awn: 0.04, nod: 1.6 }
    }
}

/// Herbs with upright stems, each ending in a head, a spike or an ear.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct HerbForm {
    /// `stem_count`: flowering stems of a grown plant.
    pub stems: f32,
    /// `shoot_count`: leafy shoots without flowers. Grasses have them only while they are leafy.
    pub shoots: f32,
    /// Length of a leafy shoot in metres.
    pub shoot_length: f32,
    /// Lean of the outermost stems of a tuft in radians.
    pub lean: f32,
    /// Stiff hairs per square centimetre of stem.
    pub bristles: f32,
    /// Spring, summer, autumn and winter.
    pub seasons: [HerbStage; 4],
    /// Leaves in winter, if they differ from the summer's.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub winter_color: Option<[f32; 3]>,
    /// Stems and flowers once dry.
    pub dry_color: [f32; 3],
    pub leaf: HerbLeaf,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub head: Option<HerbHead>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spike: Option<HerbSpike>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ear: Option<HerbEar>,
}

impl Default for HerbForm {
    fn default() -> Self {
        Self {
            stems: 5.0,
            shoots: 0.0,
            shoot_length: 0.15,
            lean: 0.25,
            bristles: 0.0,
            seasons: [HerbStage::Leafy, HerbStage::Bloom, HerbStage::Ripe, HerbStage::Dead],
            winter_color: None,
            dry_color: [0.36, 0.26, 0.12],
            leaf: HerbLeaf::default(),
            head: None,
            spike: None,
            ear: None,
        }
    }
}
