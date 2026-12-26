//! Shape of a vine that grows on a wall.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum VineHabit {
    /// Creeps over the surface and holds on to it, with undivided leaves in one layer.
    #[default]
    Cling,
    /// Woody stems wind round each other and spread in tiers along the wall, with divided leaves.
    Twine,
}

/// What sets one vine apart from another. Leaf and flower sizes in metres can also be drawn per plant: `individuals` takes
/// `petiole_length`, `whole_leaf_length`, `chain_length`, `flower_length`, `pod_length` and `fruit_diameter`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct VineForm {
    /// Adds a plain wall, as a part of its own, for the vine to hang on. Off for games that bring their own.
    pub support: bool,
    pub habit: VineHabit,
    /// Stems that rise from the ground.
    pub stems: u32,
    /// How thickly leaves cover the plant; 1 hides nearly all of the wall behind a creeper.
    pub cover: f32,
    /// Depth of the bays between the lobes of an undivided leaf, 0 to 1.
    pub lobing: f32,
    /// How much of a pale colour the veins of an undivided leaf have, 0 to 1.
    pub pale_veins: f32,
    /// Length of the stalk of an undivided leaf, in metres.
    pub petiole: f32,
    /// Fur of clinging rootlets on old stems, 0 to 1.
    pub rootlets: f32,
    /// Stiff shoots with unlobed leaves and round flower heads that a grown creeper bears at its top.
    pub bushy_shoots: u32,
    /// Diameter of the berries on those shoots, in metres.
    pub berry: f32,
    /// Fewest and most leaflets of a divided leaf; always an odd number.
    pub leaflets: [u32; 2],
    /// Length of a divided leaf with its stalk, in metres. `foliage.leaf_length` is that of a leaflet.
    pub whole_leaf: f32,
    /// Turns per metre of twining stems, counter-clockwise seen from above; below 0 clockwise.
    pub twist: f32,
    /// Hanging flower chains per metre of branch.
    pub chains: f32,
    /// Share of the chains that open once more in summer.
    pub summer_chains: f32,
    /// Length of a flower chain, of a flower and of a pod, in metres.
    pub chain: f32,
    pub flower: f32,
    pub pod: f32,
    /// Colour of closed flower buds. Open flowers have `accent_color`, paler above and deeper below.
    pub bud_color: [f32; 3],
}

impl Default for VineForm {
    fn default() -> Self {
        Self {
            support: true,
            habit: VineHabit::Cling,
            stems: 6,
            cover: 1.0,
            lobing: 0.5,
            pale_veins: 0.2,
            petiole: 0.04,
            rootlets: 0.0,
            bushy_shoots: 0,
            berry: 0.0075,
            leaflets: [9, 13],
            whole_leaf: 0.26,
            twist: 1.6,
            chains: 0.0,
            summer_chains: 0.0,
            chain: 0.24,
            flower: 0.0235,
            pod: 0.125,
            bud_color: [0.24, 0.05, 0.36],
        }
    }
}
