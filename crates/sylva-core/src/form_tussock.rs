//! Settings of large tussock grasses: a fountain of long blades with feathery plumes on canes above it.
//!
//! `growth.height` is the top of the plumes, `growth.crown_radius` the reach of the blades, `growth.trunk_radius` the foot of
//! a cane, `bark` the colour of the canes and `accent_color` that of the plumes.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct TussockForm {
    /// Leafy shoots of a grown clump, with nine blades each.
    pub shoots: u32,
    /// Radius of the ground that the shoots stand on, as a share of `growth.crown_radius`.
    pub base: f32,
    /// How far the blades bend over: 1 weeps to the ground, 0.5 stands up.
    pub weep: f32,
    /// Share of the shoots that are dry and hang round the foot.
    pub dead: f32,
    /// Canes with plumes on a grown clump.
    pub canes: u32,
    /// Length of a plume in metres.
    pub plume_length: f32,
    /// How far the plume's branches stand off its axis when fully open, in radians.
    pub plume_open: f32,
    /// How far a cane and its plume lean over at the top, in radians.
    pub nod: f32,
}

impl Default for TussockForm {
    fn default() -> Self {
        Self { shoots: 420, base: 0.3, weep: 1.0, dead: 0.15, canes: 26, plume_length: 0.65, plume_open: 0.46, nod: 0.25 }
    }
}
