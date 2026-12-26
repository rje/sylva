//! Ferns with fronds divided two or three times: how the fronds stand, and how their blades are cut.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum FernStand {
    /// Fronds rise one by one from stems that creep under the ground, `growth.trunk_radius` thick (bracken).
    #[default]
    Colony,
    /// Fronds spread from the top of a trunk, which a young plant does not have yet (tree ferns).
    Crown,
}

/// Lengths are in metres, angles in radians. A frond is a bare stalk and a blade; the blade's side branches are its pinnae,
/// and theirs are the pinnules.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct FernForm {
    pub stand: FernStand,
    /// Living fronds of a grown plant.
    pub fronds: f32,
    /// Dead fronds that hang around the trunk.
    pub skirt: f32,
    /// Fronds still rolled up: a crown's number in spring, a colony's share of its fronds in spring.
    pub croziers: f32,

    /// How steeply a frond leaves its foot.
    pub rise: f32,
    /// How far it bends back where the blade begins.
    pub nod: f32,
    /// How far it arches over between foot and tip.
    pub droop: f32,

    /// Bare stalk, as a share of the frond.
    pub stalk: f32,
    /// Radius of the stalk near its foot.
    pub stalk_radius: f32,
    pub stalk_color: [f32; 3],
    /// Midribs of the blade.
    pub rachis_color: [f32; 3],
    /// Hairs on young fronds and on the feet of old ones.
    pub hair_color: [f32; 3],

    /// Longest pinna, as a share of the blade.
    pub pinna: f32,
    /// Where along the blade the pinnae are longest, 0 to 1.
    pub widest: f32,
    /// Length of the lowest pinnae, as a share of the longest.
    pub foot: f32,
    /// How long the blade stays wide on its way to the tip: 1 tapers evenly, more is blunter.
    pub tip: f32,
    /// How much the lowest pinnae outgrow the others.
    pub lowest: f32,
    /// Distance between pinnae, as a share of their length.
    pub spacing: f32,
    /// How far pinnae and pinnules lean toward the tip.
    pub lean: f32,
    /// The same as `tip`, for a pinna.
    pub pinna_tip: f32,
    /// Pinnule length as a share of its pinna: on short pinnae, and on the longest.
    pub pinnule: [f32; 2],
    /// Pinnules longer than this carry leaflets of their own; shorter ones are lobed.
    pub divided_from: f32,
    /// Length and width of the largest leaflet without lobes. Lobes are as wide.
    pub leaflet: [f32; 2],
}

impl Default for FernForm {
    fn default() -> Self {
        Self {
            stand: FernStand::Colony,
            fronds: 16.0,
            skirt: 0.0,
            croziers: 0.5,
            rise: 1.42,
            nod: 0.9,
            droop: 0.5,
            stalk: 0.4,
            stalk_radius: 0.0028,
            stalk_color: [0.16, 0.20, 0.05],
            rachis_color: [0.16, 0.20, 0.05],
            hair_color: [0.30, 0.17, 0.06],
            pinna: 0.5,
            widest: 0.0,
            foot: 1.0,
            tip: 1.05,
            lowest: 0.2,
            spacing: 0.25,
            lean: 0.45,
            pinna_tip: 1.5,
            pinnule: [0.14, 0.25],
            divided_from: 0.042,
            leaflet: [0.024, 0.0055],
        }
    }
}
