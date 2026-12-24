//! Shape of a broad leaf as data (`docs/plans/parts.md`, section 4.1).

use serde::{Deserialize, Serialize};

/// The edge of a leaf. Lengths are shares of the leaf's own: 0 at the foot of the blade, 1 at its tip.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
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

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LeafCurve {
    Sine,
}

/// Saw teeth along the edge.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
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

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct LeafForm {
    pub outline: LeafOutline,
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
