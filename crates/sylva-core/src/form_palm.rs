//! What sets one palm apart from another, beyond the sizes and colours that every recipe has.
//!
//! In a palm's recipe `foliage.leaf_length` and `leaf_width` are those of one leaflet of a feather leaf, or of the free end
//! of one segment of a fan. `growth.trunk_radius` is measured above the swollen foot. Traits marked with a name in backticks
//! can have a range in `[individuals]`.

use crate::Season;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PalmBlade {
    /// Two rows of leaflets along a midrib.
    #[default]
    Feather,
    /// A round pleated blade, split into segments at the rim.
    Fan,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct PalmForm {
    pub blade: PalmBlade,
    /// Green leaves in a grown crown: `green_fronds`.
    pub leaves: f32,
    /// Bare stalk of a leaf in metres: `petiole_length`.
    pub petiole_length: f32,
    /// Leaf without its stalk in metres: `blade_length`.
    pub blade_length: f32,
    /// Width of a fan in metres: `blade_width`.
    pub blade_width: f32,
    /// Pairs of leaflets along a feather: `leaflet_pairs`.
    pub leaflet_pairs: f32,
    /// How far leaflets are folded along their midrib: above 0 like a V, below 0 like a roof.
    pub leaflet_fold: f32,
    /// How far leaflets, or the ends of a fan's segments, hang: 0 = stiff, 1 = limp.
    pub droop: f32,
    /// 0 = leaflets evenly spaced in one plane, 1 = in groups that point different ways.
    pub bristly: f32,
    /// Longest spine in metres: the lowest leaflets of a feather, or teeth along the stalk of a fan. 0 = none.
    pub thorns: f32,
    /// White threads that hang from the splits of a fan; old plants keep few.
    pub threads: f32,
    /// Angle above the horizon at which the youngest and the oldest green leaves leave the trunk, in degrees.
    pub rise_deg: [f32; 2],
    /// How far a level leaf bends down under its own weight, in radians.
    pub sag: f32,
    /// Width of a leaf's stalk in metres, where it clasps the trunk and halfway to the blade.
    pub stalk_width: [f32; 2],
    /// Colour of the stalk, at its foot and further on.
    pub stalk_color: [[f32; 3]; 2],
    /// Height of trunk that carries the green leaves, in metres.
    pub crown_depth: f32,
    /// Dry leaves that still hang.
    pub dead_leaves: f32,
    /// Height of trunk that the dry leaves hang from, in metres: `skirt_length`.
    pub skirt_length: f32,
    /// Share of the trunk, from the crown down, that still wears the stubs of old leaves: `boot_share`.
    pub boot_share: f32,
    /// Width and length of a stub in metres.
    pub boot_size: [f32; 2],
    /// Whether stubs split in two as the trunk thickens.
    pub boot_split: bool,
    /// Pieces of brown fibre around the leaf bases.
    pub fibre: f32,
    /// Distance between leaf scars on the bare trunk, in metres.
    pub ring_spacing: f32,
    /// Thickness of the trunk under the crown, as a share of that lower down.
    pub taper: f32,
    /// Thickness of the trunk at the ground, as a multiple of that above the swelling.
    pub foot: f32,
    /// Height of that swelling in metres.
    pub foot_height: f32,
    pub fruit: PalmFruit,
}

/// The branched clusters that bear flowers and then fruit.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct PalmFruit {
    /// Clusters on a grown palm: `cluster_count`.
    pub clusters: f32,
    /// Length of a cluster's main stalk in metres: `inflorescence_length`.
    pub length: f32,
    /// Share of the main stalk that is bare.
    pub bare: f32,
    /// Angle above the horizon at which clusters leave the trunk, in degrees, and how far their weight bends them, in radians.
    pub rise_deg: f32,
    pub sag: f32,
    /// Branches of the main stalk, and their length in metres. 0 = the strands sit on the main stalk.
    pub branches: f32,
    pub branch_length: f32,
    /// Strands of a cluster, and their length in metres.
    pub strands: f32,
    pub strand_length: f32,
    /// Colour of stalk and strands once the fruit is set. Flowers have the recipe's accent colour.
    pub stalk_color: [f32; 3],
    /// Fruits in a cluster. If there are fewer than strands, each hangs on a strand of its own in a tight bunch.
    pub count: f32,
    /// Length and width of a fruit in metres.
    pub size: [f32; 2],
    /// Height of the three keels of a fruit, as a share of its width. 0 = round.
    pub edges: f32,
    /// Colour of unripe and of ripe fruit.
    pub colors: [[f32; 3]; 2],
    pub flower_seasons: Vec<Season>,
    /// Seasons with fruit. It ripens from the first to the last; with all four, every stage is there at once.
    pub fruit_seasons: Vec<Season>,
}

impl Default for PalmForm {
    fn default() -> Self {
        Self {
            blade: PalmBlade::Feather,
            leaves: 30.0,
            petiole_length: 0.8,
            blade_length: 3.2,
            blade_width: 1.1,
            leaflet_pairs: 80.0,
            leaflet_fold: 0.2,
            droop: 0.4,
            bristly: 0.0,
            thorns: 0.0,
            threads: 0.0,
            rise_deg: [80.0, -30.0],
            sag: 1.0,
            stalk_width: [0.14, 0.045],
            stalk_color: [[0.20, 0.17, 0.06], [0.19, 0.21, 0.06]],
            crown_depth: 0.6,
            dead_leaves: 2.0,
            skirt_length: 0.3,
            boot_share: 0.0,
            boot_size: [0.15, 0.15],
            boot_split: false,
            fibre: 0.0,
            ring_spacing: 0.07,
            taper: 0.8,
            foot: 1.3,
            foot_height: 0.4,
            fruit: PalmFruit::default(),
        }
    }
}

impl Default for PalmFruit {
    fn default() -> Self {
        Self {
            clusters: 4.0,
            length: 1.0,
            bare: 0.4,
            rise_deg: 40.0,
            sag: 1.6,
            branches: 0.0,
            branch_length: 0.5,
            strands: 40.0,
            strand_length: 0.35,
            stalk_color: [0.36, 0.26, 0.08],
            count: 200.0,
            size: [0.015, 0.012],
            edges: 0.0,
            colors: [[0.20, 0.24, 0.05], [0.22, 0.05, 0.02]],
            flower_seasons: vec![Season::Spring],
            fruit_seasons: vec![Season::Summer, Season::Autumn],
        }
    }
}
