//! Settings of funnel-shaped mushrooms whose cap flows into the stem, with ridges in place of gills.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct FunnelParams {
    /// Fewest and most mushrooms in a group.
    pub count: [u32; 2],
    /// Width of a grown cap in metres; `individuals` may give a range.
    pub cap_diameter: f32,
    /// Thickness of a grown stem in metres; `individuals` may give a range.
    pub stem_diameter: f32,
    /// Depth of the hollow in a grown cap: 0 is flat, 1 a funnel.
    pub hollow: f32,
    /// How strongly the rim of a grown cap is waved and lobed: 0 is a plain circle.
    pub wave: f32,
    /// Distance between neighbouring ridges in metres. A ridge forks where the cap widens beyond that.
    pub ridge_spacing: f32,
    /// Height of the ridges in metres.
    pub ridge_height: f32,
    /// How far the ridges run down the stem, as a share of its length.
    pub ridge_run: f32,
    /// Colour of the ridges.
    pub ridge_color: [f32; 3],
    /// Colour of the stem's foot.
    pub foot_color: [f32; 3],
}

impl Default for FunnelParams {
    fn default() -> Self {
        Self {
            count: [4, 8],
            cap_diameter: 0.055,
            stem_diameter: 0.012,
            hollow: 1.0,
            wave: 1.0,
            ridge_spacing: 0.0013,
            ridge_height: 0.0010,
            ridge_run: 0.45,
            ridge_color: [0.86, 0.52, 0.14],
            foot_color: [0.72, 0.58, 0.28],
        }
    }
}
