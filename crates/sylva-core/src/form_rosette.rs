//! Fleshy rosettes: thick leaves in a spiral round a short stem (agave, aloe, echeveria, houseleek).

use crate::Season;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// `foliage.leaf_length` and `leaf_width` are those of the longest leaf of a grown plant, `growth.height` is its height without
/// flowers, and `growth.crown_radius` how far its offsets reach. Pairs hold a value for the youngest leaf, in the middle, and one
/// for the oldest, at the rim. Angles are in degrees.
///
/// `[individuals]` may name `leaf_count`, `offset_count`, `tooth_length`, `tooth_spacing`, `end_spine_length`,
/// `flower_stalk_length`, `flowers_per_stalk` and `flower_length`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct RosetteParams {
    /// Leaves of a grown plant.
    pub leaves: f32,
    /// How early a leaf is full-grown: 1 = evenly toward the rim, higher = sooner.
    pub matures: f32,
    /// Angle above the horizon at which a leaf leaves the stem.
    pub rise: [f32; 2],
    /// Below 1 more leaves lie low, above 1 more stand upright.
    pub upright: f32,
    /// How far a leaf curves upward over its length; negative sags.
    pub curl: [f32; 2],
    /// How far the cross-section of a leaf closes: 0 = flat, 180 = half a pipe.
    pub hollow: [f32; 2],
    /// Length of the youngest, a full-grown and the oldest leaf, as shares of the longest.
    pub size: [f32; 3],
    /// Width of the youngest leaves in relation to their length, against 1 at the rim.
    pub bud_width: f32,
    /// Width along a leaf: place from foot to tip, share of its full width.
    pub outline: Vec<[f32; 2]>,
    /// Thickness along a leaf: place from foot to tip, share of its full width.
    pub thickness: Vec<[f32; 2]>,
    /// How sharp the margins are: 0.5 = round, 1 = an edge.
    pub edge: f32,
    /// How far the lower side is drawn out into a keel toward the tip, 0 to 1.
    pub keel: f32,
    /// How much leaves differ from a perfect spiral, 0 to 1.
    pub uneven: f32,

    /// Colour of the youngest leaves.
    pub bud_color: [f32; 3],
    /// Colour of the oldest living leaves.
    pub old_color: [f32; 3],
    /// Colour of the margins, and how strongly it shows, 0 to 1. Sun and cold of autumn and winter bring it out.
    pub edge_color: [f32; 3],
    pub blush: f32,
    /// Colour of the last bit of a leaf, and where that begins.
    pub tip_color: [f32; 3],
    pub tip_from: f32,
    /// Brightness of a leaf's foot.
    pub foot: f32,
    /// Powdery wax: how much its rubbed and thick patches show, 0 to 1.
    pub bloom: f32,
    /// Fibres along the leaf and pale bands across it, 0 to 1.
    pub fibres: f32,
    /// Outlines of neighbours pressed into a leaf in the bud: how much further out the neighbour stood, as a share of the leaf's
    /// length, and how far beside it, in half widths.
    pub prints: Vec<[f32; 2]>,

    /// Dry leaves left below the living ones.
    pub dry: u32,
    /// Hooked teeth along the margins, in `accent_color`.
    pub teeth: Option<ToothParams>,
    /// Length in metres of the spine that ends a leaf, in `accent_color`; 0 = none.
    pub end_spine: f32,
    pub seedling: SeedlingParams,
    /// Small rosettes round a grown plant.
    pub offsets: Option<OffsetParams>,
    pub flowers: Option<FlowerStalkParams>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ToothParams {
    /// Metres from one tooth to the next.
    pub spacing: f32,
    /// Metres.
    pub length: f32,
}

/// What sets the smallest plant apart from a grown one; ages between are in between.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct SeedlingParams {
    /// Length of its leaves, against 1 when grown.
    pub length: f32,
    /// Width of its leaves in relation to their length, against 1 when grown.
    pub width: f32,
    /// Number of its leaves, against 1 when grown.
    pub leaves: f32,
    /// Added to `curl` of its oldest leaves, in degrees.
    pub curl: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OffsetParams {
    pub count: f32,
    /// Smallest and largest, against the plant itself.
    pub size: [f32; 2],
    /// Share of the plant's number of leaves.
    pub leaves: f32,
}

/// Stalks bent over at the top, with hanging bells in `accent_color`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FlowerStalkParams {
    pub seasons: Vec<Season>,
    /// Most stalks on one plant; each has at least one.
    pub stalks: u32,
    /// Metres.
    pub length: f32,
    pub flowers: f32,
    /// Metres.
    pub flower_length: f32,
    pub stalk_color: [f32; 3],
    /// Colour of the mouth of a flower.
    pub mouth_color: [f32; 3],
}

impl Default for RosetteParams {
    fn default() -> Self {
        Self {
            leaves: 40.0,
            matures: 2.0,
            rise: [85.0, 5.0],
            upright: 1.0,
            curl: [0.0, 0.0],
            hollow: [90.0, 40.0],
            size: [0.6, 1.0, 0.9],
            bud_width: 1.0,
            outline: vec![[0.0, 0.7], [0.5, 1.0], [0.9, 0.35], [1.0, 0.03]],
            thickness: vec![[0.0, 0.4], [0.5, 0.2], [1.0, 0.04]],
            edge: 0.8,
            keel: 0.3,
            uneven: 0.5,
            bud_color: [0.25, 0.40, 0.30],
            old_color: [0.22, 0.30, 0.20],
            edge_color: [0.30, 0.36, 0.30],
            blush: 0.3,
            tip_color: [0.20, 0.12, 0.08],
            tip_from: 0.98,
            foot: 1.0,
            bloom: 0.5,
            fibres: 0.0,
            prints: Vec::new(),
            dry: 0,
            teeth: None,
            end_spine: 0.0,
            seedling: SeedlingParams::default(),
            offsets: None,
            flowers: None,
        }
    }
}

impl Default for SeedlingParams {
    fn default() -> Self {
        Self { length: 0.25, width: 1.0, leaves: 0.25, curl: 0.0 }
    }
}
