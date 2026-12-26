//! Settings of woody grasses: a stand of jointed culms with leafy branches from their upper joints.
//!
//! `growth.crown_base` is where the branches begin, `growth.trunk_radius` the foot of the thickest culm, `bark.crevice_color`
//! the rings at the joints and `bark.upper_color` the leafy branches. `bark.base_color` is the average of green, white and
//! yellow skin: exported colours are stored relative to it and may be 4.5 times as bright at most.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct CaneForm {
    /// Culms of a grown stand.
    pub culms: u32,
    /// Length of the longest internode of a grown culm, in metres.
    pub internode: f32,
    /// Branches at a joint; the first is the strongest.
    pub branches: u32,
    /// Length of the longest leafy branches, in metres.
    pub branch_length: f32,
    /// How far the top of a culm bends over, in radians.
    pub nod: f32,
    /// Depth of the hollow that runs up a culm above each branched joint, as a share of its radius.
    pub groove: f32,
    /// Strength of the white ring under the joints of young culms, 0 to 1.
    pub bloom: f32,
    /// Colour of grown culms, and of this year's.
    pub color: [f32; 3],
    pub fresh_color: [f32; 3],
    /// Share of the culms that are old and have changed colour.
    pub aged: f32,
    /// Colour of old culms.
    pub aged_color: [f32; 3],
    /// Joints from the ground up that may still wear their dry sheath.
    pub sheaths: u32,
    /// Colour of dry sheaths, and of the ground under the blotches of fresh ones.
    pub sheath_color: [f32; 3],
    /// How much of the sheaths of new shoots is covered by dark blotches, 0 to 1.
    pub blotches: f32,
}

impl Default for CaneForm {
    fn default() -> Self {
        Self {
            culms: 16,
            internode: 0.38,
            branches: 2,
            branch_length: 1.5,
            nod: 1.1,
            groove: 0.13,
            bloom: 0.75,
            color: [0.075, 0.150, 0.040],
            fresh_color: [0.047, 0.130, 0.046],
            aged: 0.25,
            aged_color: [0.34, 0.27, 0.075],
            sheaths: 4,
            sheath_color: [0.44, 0.34, 0.19],
            blotches: 0.7,
        }
    }
}
