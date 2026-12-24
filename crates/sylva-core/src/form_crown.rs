//! What sets the crown of one `excurrent` tree apart from that of another.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CrownHabit {
    /// Rings of boughs that rise near the top and sag with age, twigs hanging from them (spruce, fir).
    #[default]
    Tiered,
    /// Rings of limbs when young; later a few crooked limbs, each holding up cushions of foliage (pine, cedar).
    Open,
    /// Thin limbs that run up beside the trunk, covered in upright tufts (columnar cypress, juniper).
    Columnar,
}

/// The crown of an `excurrent` tree. Rings and limbs per ring, the bluntness of the top and the lift of the limbs' ends are
/// in `conifer`. A `tiered` crown uses none of the other fields.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct CrownParams {
    pub habit: CrownHabit,
    /// Angle above level at which the lowest and the highest limbs of a full-grown tree leave the trunk, in degrees.
    pub rise: [f32; 2],
    /// Where the crown is widest, as a share of its own height.
    pub widest: f32,
    /// Share of a young tree's trunk that has no limbs; `conifer.bare_lower_fraction` is that of a full-grown one.
    pub bare_when_young: f32,
    /// Radius of a cushion of foliage in an `open` crown, as a share of the length of the limb that carries it.
    pub cushion: f32,
}

impl Default for CrownParams {
    fn default() -> Self {
        Self { habit: CrownHabit::Tiered, rise: [10.0, 50.0], widest: 0.35, bare_when_young: 0.05, cushion: 0.30 }
    }
}

impl CrownParams {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
}
