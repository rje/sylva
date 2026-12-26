//! Settings of cushion mosses: domes packed with small leafy shoots. The leaves' size and colour are in `foliage`.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct CushionParams {
    /// The most domes that a grown cushion has merged from.
    pub domes: u32,
    /// Distance between neighbouring shoots in metres.
    pub spacing: f32,
    /// Leaves on the part of a shoot that shows.
    pub leaves: u32,
    /// How far the lowest leaves lean away from the shoot, in radians.
    pub splay: f32,
    /// How far a leaf bends outward over its length, in radians.
    pub curl: f32,
    /// How steeply the leaf margins are raised: 0 is a flat leaf, 1 a right-angled channel, more is nearly a tube.
    pub channel: f32,
    /// Colour of the leaf points; the rest of the leaf has the season's.
    pub tip_color: [f32; 3],
    /// Spore capsules on a grown cushion; `individuals` may give a range.
    pub capsules: f32,
    /// Length of a capsule's stalk in metres.
    pub stalk_length: f32,
    /// Length of a capsule in metres.
    pub capsule_length: f32,
}

impl Default for CushionParams {
    fn default() -> Self {
        Self {
            domes: 4,
            spacing: 0.0044,
            leaves: 26,
            splay: 0.95,
            curl: 0.7,
            channel: 1.4,
            tip_color: [0.52, 0.61, 0.32],
            capsules: 0.0,
            stalk_length: 0.013,
            capsule_length: 0.00175,
        }
    }
}
