//! Shape of a broad leaf as data (`docs/plans/parts.md`, section 4.1).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// The edge of a leaf. Lengths are shares of the leaf's own: 0 at the foot of the blade, 1 at its tip.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged, deny_unknown_fields)]
pub enum LeafOutline {
    /// Half width `sin(πt)^power · (base + gain·t)`, scaled to a widest point of 1.
    Curve { curve: LeafCurve, power: f32, base: f32, gain: f32 },
    /// Points of the edge from foot to tip: [along the midrib, along the edge, half width]. A smooth line joins them.
    Rows { rows: Vec<[f32; 3]> },
    /// Lobes that radiate from the stalk, from left to right: [angle in degrees, length, width]. Neighbours are joined for
    /// the share `web` of their length.
    Lobes { lobes: Vec<[f32; 3]>, web: f32 },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LeafCurve {
    Sine,
}

/// Saw teeth along the edge.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LeafTeeth {
    /// Large teeth on each side of the leaf, or of each lobe.
    pub count: u32,
    /// Depth as a share of the half width.
    pub depth: f32,
    /// How far a tooth points forward: 0 = straight out, 1 = its tip lies over the next notch.
    pub lean: f32,
    /// A small tooth sits on the back of each large one.
    #[serde(default)]
    pub double: bool,
}

/// Leaflets of a compound leaf. `foliage.leaf_length` is then the whole leaf without its stalk, and the `outline` that of one leaflet.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct LeafDivision {
    /// Leaflets spread like fingers from the end of the stalk; otherwise they stand in pairs along it.
    pub fingers: bool,
    /// Fewest and most pairs of leaflets, or of side stalks if the leaf is divided twice. With `fingers`, the number of leaflets.
    pub pairs: [u32; 2],
    /// A single leaflet closes the end of the leaf.
    pub end: bool,
    /// Fewest and most pairs of leaflets on each side stalk; `[0, 0]` = divided once.
    pub twice: [u32; 2],
    /// Length of the longest side stalk as a share of the leaf's.
    pub side: f32,
    /// Usual length and width of a leaflet in metres; `individuals.leaflet_length` and `leaflet_width` override it.
    pub leaflet: [f32; 2],
    /// Angle between leaflet or side stalk and the leaf's stalk, in degrees. With `fingers`, that of the outermost ones.
    pub angle: f32,
    /// How far leaflets hang: 0 = level, 1 = steeply down.
    pub droop: f32,
    /// How much smaller the leaflets nearest the foot are.
    pub taper: f32,
}

impl Default for LeafDivision {
    fn default() -> Self {
        Self { fingers: false, pairs: [4, 5], end: true, twice: [0, 0], side: 0.35, leaflet: [0.07, 0.03], angle: 62.0, droop: 0.15, taper: 0.2 }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct LeafForm {
    pub outline: LeafOutline,
    /// For leaves made of leaflets.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub divided: Option<LeafDivision>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub teeth: Option<LeafTeeth>,
    /// Usual length of the stalk in metres; `individuals.petiole_length` overrides it.
    pub petiole: f32,
    /// Colour of the stalk; if absent, that of the leaf mixed with the twig's.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub petiole_color: Option<[f32; 3]>,
    /// Colour of the lower side, for leaves whose two sides differ. In autumn both sides turn alike.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub under: Option<[f32; 3]>,
    /// Least and most angle at which the halves rise from the midrib, as a slope.
    pub fold: [f32; 2],
    /// Least and most sinking of the tip, as a share of the length.
    pub sag: [f32; 2],
    /// Side veins drawn on the leaf: pairs, how much they lean forward, and their strength (0 = hidden).
    pub veins: [f32; 3],
}

impl Default for LeafForm {
    fn default() -> Self {
        Self {
            outline: LeafOutline::Curve { curve: LeafCurve::Sine, power: 0.75, base: 1.0, gain: 0.0 },
            divided: None,
            teeth: None,
            petiole: 0.008,
            petiole_color: None,
            under: None,
            fold: [0.05, 0.35],
            sag: [0.0, 0.25],
            veins: [5.2, 1.0, 1.0],
        }
    }
}
