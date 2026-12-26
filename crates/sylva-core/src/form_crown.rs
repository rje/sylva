//! What sets the crown of one `excurrent` tree apart from that of another.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, JsonSchema)]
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
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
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
    pub needles: NeedleForm,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ConeForm {
    /// Long cones of thin scales that hang (spruce).
    #[default]
    Hanging,
    /// The same, standing on the boughs (fir, larch).
    Upright,
    /// Round ones made of a few shields, or berries.
    Ball,
    /// Many small smooth berries all along the shoots, on the outside of the crown too (junipers with scale leaves).
    Berry,
}

/// Needles and scale leaves of conifer twigs. The defaults are those of a spruce, a pine or a cypress, as the leaf shape says.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct NeedleForm {
    /// 0 = all round the shoot, 1 = combed into two flat ranks; for scale leaves, shoots that fork in one plane.
    pub flat: f32,
    /// Needles and side shoots stand in opposite pairs, each pair a quarter turn from the last unless they are combed flat.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub opposite: bool,
    /// Colour of the underside of needles whose two sides differ.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub under: Option<[f32; 3]>,
    /// Needles that spring from one point; 0 = one, or two on a pine.
    pub bundle: u32,
    /// Distance between those points along the shoot (m); not used by pines.
    pub gap: f32,
    /// Length of the spurs that carry them (m); 0 = they ring the shoot itself.
    pub spur: f32,
    pub cone: ConeForm,
    /// Height in the crown from which cones grow, as a share.
    pub cones_from: f32,
}

impl Default for NeedleForm {
    fn default() -> Self {
        Self { flat: 0.0, opposite: false, under: None, bundle: 0, gap: 0.01, spur: 0.0, cone: ConeForm::Hanging, cones_from: 0.62 }
    }
}

impl Default for CrownParams {
    fn default() -> Self {
        Self { habit: CrownHabit::Tiered, rise: [10.0, 50.0], widest: 0.35, bare_when_young: 0.05, cushion: 0.30, needles: NeedleForm::default() }
    }
}

impl CrownParams {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
}
