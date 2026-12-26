//! Soft plants put together from named leaves and flowers: tufts of leaves from the ground, and stems that carry leaves,
//! side branches and flowers. Everything is data: a recipe names its leaves in `[forb.leaf.<name>]` and its flowers in
//! `[forb.bloom.<name>]`, and `[[forb.tuft]]` and `[[forb.stem]]` say where they go.
//!
//! Lengths are in metres and angles in degrees. `growth.height` is the top of the tallest stem and `growth.trunk_radius`
//! the foot of a stem. A range of a name given below in `[individuals]` replaces the value here.

use crate::{HerbStage, LeafTeeth};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// A leaf. Shapes are shares of the blade's length and of its half width.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct ForbLeaf {
    /// Length and width relative to `foliage.leaf_length` and `foliage.leaf_width`.
    pub size: [f32; 2],
    /// The edge from foot to tip: [along the midrib, along the edge, half width]. The edge may start behind the stalk.
    pub outline: Vec<[f32; 3]>,
    /// Teeth or lobes. A negative `lean` points them back to the foot.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub teeth: Option<LeafTeeth>,
    /// Leaflets: [place on the common stalk, angle from it, size as a share of the leaf]. None for a single blade.
    pub leaflets: Vec<[f32; 3]>,
    /// Divides every leaflet once more in the same way: [place on its stalk, angle, size as a share of the leaflet].
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub again: Vec<[f32; 3]>,
    /// `petiole_length`: the stalk below the blade, and its radius.
    pub stalk: f32,
    pub stalk_radius: f32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stalk_color: Option<[f32; 3]>,
    /// How far the stalk, and then the blade, turn down along their length, and how late along it.
    pub stalk_bend: f32,
    pub bend: f32,
    pub late: f32,
    /// How far the blade turns down where it meets the stalk.
    pub hinge: f32,
    /// How far the halves rise from the midrib, and how far they curl up (or, if negative, down) toward the edge.
    pub fold: f32,
    pub cup: f32,
    /// Ripples along the edge: how many, and their height as a share of the half width.
    pub wave: [f32; 2],
    /// Pads between the side veins: pairs of veins, how far they lean forward, and height as a share of the half width.
    pub pucker: [f32; 3],
    /// Strong veins that run from foot to tip: how many on each half, and their depth as a share of the half width.
    pub strands: [f32; 2],
    /// Turn about the midrib by the tip, to either side.
    pub twist: f32,
    /// Share of the leaves whose tips have dried. 0 for fleshy ones.
    pub dry_tips: f32,
    /// Tears from the edge to near the midrib.
    pub torn: u32,
    /// Rolled up into a wire as thick as the leaf is wide.
    pub rolled: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<[f32; 3]>,
    /// Colour of the midrib, and its strength along the leaf's foot and tip.
    pub rib_color: [f32; 3],
    pub rib: [f32; 2],
    /// A pale mark across the blade: place along it, width, and strength. It bends to a V.
    pub mark: [f32; 3],
    /// Points along the blade, and across each half.
    pub grid: [usize; 2],
}

impl Default for ForbLeaf {
    fn default() -> Self {
        Self {
            size: [1.0, 1.0],
            outline: vec![[0.0, 0.0, 0.05], [0.15, 0.15, 0.6], [0.4, 0.4, 1.0], [0.75, 0.75, 0.65], [1.0, 1.0, 0.0]],
            teeth: None,
            leaflets: Vec::new(),
            again: Vec::new(),
            stalk: 0.0,
            stalk_radius: 0.001,
            stalk_color: None,
            stalk_bend: 0.0,
            bend: 40.0,
            late: 1.0,
            hinge: 0.0,
            fold: 12.0,
            cup: 0.0,
            wave: [0.0, 0.0],
            pucker: [0.0, 0.5, 0.0],
            dry_tips: 0.3,
            strands: [0.0, 0.0],
            twist: 10.0,
            torn: 0,
            rolled: false,
            color: None,
            rib_color: [0.35, 0.42, 0.22],
            rib: [0.4, 0.1],
            mark: [0.0; 3],
            grid: [12, 3],
        }
    }
}

/// How leaves or flowers stand around a stem.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ForbOrder {
    #[default]
    Spiral,
    /// Pairs, each at right angles to the last.
    Opposite,
    /// Two rows on opposite sides.
    Ranks,
    /// All at one height.
    Ring,
}

/// Petals, sepals, rays or bracts of one kind. Pairs of numbers go from the outermost to the innermost.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct ForbPetals {
    pub count: f32,
    /// Directions, if they are not spread evenly: 0 is the upper side of a flower that faces sideways.
    pub at: Vec<f32>,
    /// They wind inward in a spiral rather than stand in one ring.
    pub spiral: bool,
    pub size: [f32; 2],
    /// Relative sizes of the outermost and the innermost, and how much each strays.
    pub scale: [f32; 2],
    pub vary: f32,
    /// Half width from foot to tip: [along, share].
    pub shape: Vec<[f32; 2]>,
    /// Distance from the axis and height along it, of the feet.
    pub radius: [f32; 2],
    pub height: [f32; 2],
    /// Angle above the flower's plane at the foot, and how far they turn down toward the tip (up if negative).
    pub rise: [f32; 2],
    pub bend: [f32; 2],
    pub late: f32,
    /// How far they curl up toward the edges: angle at the edge.
    pub cup: f32,
    /// Ripples near the tip as a share of the half width.
    pub ruffle: f32,
    pub twist: f32,
    /// Points that the end is cut into, and how deep, as a share of the length.
    pub cut: [f32; 2],
    pub color: [f32; 3],
    /// Colour of the foot, and how far up it reaches.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub foot_color: Option<[f32; 3]>,
    pub foot: f32,
    /// Colour of the edge and the tip.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub edge_color: Option<[f32; 3]>,
    /// Dark dots on both faces, as on many lilies.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spots: Option<ForbSpots>,
    /// Drawn as a leaf, with its veins and its colour in autumn, instead of as a petal.
    pub leafy: bool,
    pub grid: [usize; 2],
}

/// Dots on a petal.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ForbSpots {
    /// How many on each petal.
    pub count: f32,
    /// Radius (m).
    pub size: f32,
    /// Where they begin and end along the petal, and how far they reach to the side: 1 = to the edge.
    pub from: f32,
    pub to: f32,
    pub reach: f32,
    /// How much longer than wide they are; streaks above about 4.
    #[serde(default = "round_spots")]
    pub long: f32,
    pub color: [f32; 3],
}

fn round_spots() -> f32 { 1.0 }

impl Default for ForbPetals {
    fn default() -> Self {
        Self {
            count: 5.0,
            at: Vec::new(),
            spiral: false,
            size: [0.02, 0.012],
            scale: [1.0, 1.0],
            vary: 0.06,
            shape: vec![[0.0, 0.25], [0.3, 0.75], [0.65, 1.0], [0.9, 0.7], [1.0, 0.0]],
            radius: [0.001, 0.001],
            height: [0.0, 0.0],
            rise: [25.0, 25.0],
            bend: [20.0, 20.0],
            late: 1.0,
            cup: 15.0,
            ruffle: 0.0,
            twist: 6.0,
            cut: [1.0, 0.0],
            color: [0.8, 0.8, 0.8],
            foot_color: None,
            foot: 0.25,
            edge_color: None,
            spots: None,
            leafy: false,
            grid: [7, 5],
        }
    }
}

/// A round body: a cup, a pod, a fruit or a spike.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct ForbSolid {
    /// [Radius, height along the axis] from foot to top.
    pub profile: Vec<[f32; 2]>,
    pub sides: usize,
    /// Ribs around it, and their height as a share of the radius.
    pub ribs: [f32; 2],
    /// Roughness of its surface as a share of the radius.
    pub rough: f32,
    pub color: [f32; 3],
    #[serde(skip_serializing_if = "Option::is_none")]
    pub top_color: Option<[f32; 3]>,
    /// This many in a ring of this radius; 1 stands on the axis.
    pub ring: [f32; 2],
}

impl Default for ForbSolid {
    fn default() -> Self {
        Self {
            profile: vec![[0.001, 0.0], [0.002, 0.002], [0.001, 0.004]],
            sides: 8,
            ribs: [0.0, 0.0],
            rough: 0.0,
            color: [0.12, 0.2, 0.05],
            top_color: None,
            ring: [1.0, 0.0],
        }
    }
}

/// Many slender parts on a dome: florets, stamens, bristles or hairs.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct ForbFlorets {
    pub count: f32,
    /// Radius and height of the dome that they stand on, and the height of its foot.
    pub core: [f32; 2],
    pub height: f32,
    /// Part of the dome that carries them: angles from its top. 90 is the rim, and 180 all round a ball.
    pub from: f32,
    pub to: f32,
    /// How far they fan out: 0 all along the axis, 1 straight off the dome.
    pub fan: f32,
    /// How far they hang under their own weight, as a share of their length.
    pub droop: f32,
    /// Length of the innermost and the outermost, and thickness.
    pub length: [f32; 2],
    pub width: f32,
    /// Width at foot, middle and tip as shares of `width`. The tip may be a knob.
    pub shape: [f32; 3],
    pub color: [f32; 3],
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tip_color: Option<[f32; 3]>,
    /// Colour of the innermost.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub eye_color: Option<[f32; 3]>,
    /// Hairs that spread from each tip, and their length.
    pub plume: [f32; 2],
    pub sides: usize,
}

impl Default for ForbFlorets {
    fn default() -> Self {
        Self {
            count: 30.0,
            core: [0.004, 0.001],
            height: 0.0,
            from: 0.0,
            to: 90.0,
            fan: 0.3,
            droop: 0.0,
            length: [0.003, 0.003],
            width: 0.0008,
            shape: [0.8, 0.8, 1.0],
            color: [0.7, 0.45, 0.02],
            tip_color: None,
            eye_color: None,
            plume: [0.0, 0.0],
            sides: 4,
        }
    }
}

/// A hollow tube with an open, lobed mouth.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct ForbBell {
    pub length: f32,
    /// [Radius, share of the length] from foot to mouth.
    pub profile: Vec<[f32; 2]>,
    /// Lobes at the mouth, their share of the length, and how far their tips curl back.
    pub lobes: u32,
    pub cut: f32,
    pub curl: f32,
    /// The mouth is cut off at this angle.
    pub slant: f32,
    pub color: [f32; 3],
    #[serde(skip_serializing_if = "Option::is_none")]
    pub foot_color: Option<[f32; 3]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inner_color: Option<[f32; 3]>,
    pub grid: [usize; 2],
}

impl Default for ForbBell {
    fn default() -> Self {
        Self {
            length: 0.02,
            profile: vec![[0.002, 0.0], [0.004, 0.2], [0.005, 0.7], [0.006, 1.0]],
            lobes: 5,
            cut: 0.2,
            curl: 40.0,
            slant: 0.0,
            color: [0.3, 0.2, 0.7],
            foot_color: None,
            inner_color: None,
            grid: [10, 20],
        }
    }
}

/// A flower, bud or fruit, with its foot at the origin.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct ForbBloom {
    pub petals: Vec<ForbPetals>,
    pub solid: Vec<ForbSolid>,
    pub florets: Vec<ForbFlorets>,
    pub bell: Vec<ForbBell>,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ForbHeadKind {
    /// One at the end.
    #[default]
    Single,
    /// Along the stem, each on a stalk of its own.
    Raceme,
    /// On stalks from one point.
    Umbel,
    /// Along side branches that leave the stem.
    Panicle,
}

/// Flowers on a stem. Pairs of numbers go from the lowest to the highest.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct ForbHead {
    pub kind: ForbHeadKind,
    /// `flower_count`: flowers, or side branches of a panicle.
    pub count: f32,
    /// `spike_length`: the part of the stem that carries them.
    pub length: f32,
    /// Bare stem above them.
    pub below: f32,
    pub order: ForbOrder,
    /// How far they all turn to one side, 0 to 1: the side that the stem leans to.
    pub one_sided: f32,
    /// Stalks of the flowers or side branches: length, radius, angle from the stem, and how far they bend down.
    pub stalk: [f32; 2],
    pub stalk_radius: f32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stalk_color: Option<[f32; 3]>,
    pub angle: [f32; 2],
    pub droop: f32,
    /// A single flower hangs by `droop` when it is open too, not only as a bud.
    pub nod: bool,
    /// How far the flowers turn to face the side that the stem leans to, 0 to 1.
    pub face: f32,
    /// How far each strays from the way it should face.
    pub stray: f32,
    /// Flowers per metre of a panicle's branch.
    pub grains: f32,
    /// Names in `[forb.bloom]`: open flowers, those above and those below them.
    pub open: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bud: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fruit: Option<String>,
    /// Up to the first share of the way all are in fruit, from the second one on all are in bud. For a single flower: shares
    /// of the stems.
    pub shown: [f32; 2],
    /// Relative size of the lowest and the highest.
    pub scale: [f32; 2],
    /// Radius of the stem that a single flower is drawn for; it grows and shrinks with the stem. 0 if it does not.
    pub fit: f32,
    /// Side branches carry this too.
    pub on_branches: bool,
}

impl Default for ForbHead {
    fn default() -> Self {
        Self {
            kind: ForbHeadKind::Single,
            count: 12.0,
            length: 0.1,
            below: 0.0,
            order: ForbOrder::Spiral,
            one_sided: 0.0,
            stalk: [0.01, 0.01],
            stalk_radius: 0.0006,
            stalk_color: None,
            angle: [50.0, 40.0],
            droop: 0.0,
            nod: false,
            face: 0.0,
            stray: 8.0,
            grains: 300.0,
            open: String::new(),
            bud: None,
            fruit: None,
            shown: [0.0, 1.0],
            scale: [1.0, 1.0],
            fit: 0.0,
            on_branches: true,
        }
    }
}

/// Leaves on a stem. Pairs of numbers go from the lowest to the highest.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct ForbLeaves {
    /// Name in `[forb.leaf]`, or "none" for bare joints.
    pub leaf: String,
    /// `leaf_count`: how many on a stem.
    pub count: f32,
    pub order: ForbOrder,
    /// The part of the stem that carries them, as shares of its length.
    pub span: [f32; 2],
    /// Angle above the horizon.
    pub rise: [f32; 2],
    /// Size at the lowest, the middle and the highest.
    pub scale: [f32; 3],
    /// How far up to the next leaf its sheath wraps the stem.
    pub sheath: f32,
    /// Share of them still on a dead stem. Their sheaths stay.
    pub kept: f32,
    /// How far they all turn to the side that the stem leans to, 0 to 1.
    pub one_sided: f32,
    /// Side branches carry them too: this many each.
    pub on_branches: f32,
}

impl Default for ForbLeaves {
    fn default() -> Self {
        Self {
            leaf: String::new(),
            count: 8.0,
            order: ForbOrder::Spiral,
            span: [0.05, 0.9],
            rise: [20.0, 45.0],
            scale: [0.8, 1.0, 0.4],
            sheath: 0.0,
            kept: 1.0,
            one_sided: 0.0,
            on_branches: 0.0,
        }
    }
}

/// Side branches of a stem. Pairs of numbers go from the lowest to the highest.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct ForbBranches {
    pub count: f32,
    pub span: [f32; 2],
    /// Angle from the stem at the foot, and how far they turn upright again.
    pub angle: f32,
    pub lift: f32,
    /// Length as a share of the stem's.
    pub length: [f32; 2],
    /// Branches on every branch.
    pub again: f32,
}

impl Default for ForbBranches {
    fn default() -> Self {
        Self { count: 4.0, span: [0.4, 0.85], angle: 40.0, lift: 25.0, length: [0.4, 0.2], again: 0.0 }
    }
}

/// Stems of one kind.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct ForbStem {
    /// `stem_count` for the first kind.
    pub count: f32,
    /// The stages in which they stand. Empty: all but `leafy`, and that too with `always`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub stages: Vec<HerbStage>,
    /// Height as a share of `growth.height`: least and most.
    pub height: [f32; 2],
    /// Radius of the foot relative to `growth.trunk_radius`, and of the tip relative to the foot.
    pub radius: [f32; 2],
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<[f32; 3]>,
    /// Colour of the part that bows over, toward its tip.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tip_color: Option<[f32; 3]>,
    /// They stand in single file along a line that winds inward through this angle, the first of `height` at its outer end and
    /// the second in the middle. 0 for a scattered stand.
    pub file: f32,
    /// Colours at the two ends of the file: the oldest, in the middle, and the youngest.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub old_color: Option<[f32; 3]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub young_color: Option<[f32; 3]>,
    /// Ring of the ground that they stand in, as shares of `foot`.
    pub ring: [f32; 2],
    /// Lean of those in the middle and at the rim.
    pub lean: [f32; 2],
    /// How far a stem bows over, and the part of it that does so.
    pub bow: f32,
    pub bow_span: [f32; 2],
    /// How far they stray sideways, as a share of the height.
    pub crooked: f32,
    /// Swelling at the leaf joints as a share of the radius, and its colour.
    pub joint: f32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub joint_color: Option<[f32; 3]>,
    pub leaves: Vec<ForbLeaves>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub branches: Option<ForbBranches>,
    pub head: Vec<ForbHead>,
    /// They stay when the plant has no flowers.
    pub always: bool,
    /// How many different ones are built.
    pub variants: u32,
}

impl Default for ForbStem {
    fn default() -> Self {
        Self {
            count: 5.0,
            stages: Vec::new(),
            height: [0.75, 1.0],
            radius: [1.0, 0.5],
            color: None,
            tip_color: None,
            file: 0.0,
            old_color: None,
            young_color: None,
            ring: [0.0, 1.0],
            lean: [2.0, 12.0],
            bow: 10.0,
            bow_span: [0.0, 1.0],
            crooked: 0.02,
            joint: 0.0,
            joint_color: None,
            leaves: Vec::new(),
            branches: None,
            head: Vec::new(),
            always: false,
            variants: 5,
        }
    }
}

/// Shoots whose leaves all come from the ground.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct ForbTuft {
    /// Name in `[forb.leaf]`.
    pub leaf: String,
    /// `shoot_count` for the first kind.
    pub count: f32,
    /// The stages in which they are there, such as `["leafy"]` for a bulb that flowers without leaves. Empty: all.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub stages: Vec<HerbStage>,
    /// `leaves_per_shoot` for the first kind.
    pub leaves: f32,
    pub order: ForbOrder,
    /// Angle above the horizon of the outermost and the innermost leaf.
    pub rise: [f32; 2],
    /// Relative size of the outermost and the innermost leaf.
    pub scale: [f32; 2],
    /// Distance of the outermost leaves from the middle of the shoot.
    pub radius: f32,
    /// Ring of the ground that the shoots stand in, as shares of `foot`.
    pub ring: [f32; 2],
    /// Lean of shoots in the middle and at the rim.
    pub lean: [f32; 2],
    /// Dead already, 0 to 1.
    pub dry: f32,
    pub variants: u32,
}

impl Default for ForbTuft {
    fn default() -> Self {
        Self {
            leaf: String::new(),
            count: 1.0,
            stages: Vec::new(),
            leaves: 8.0,
            order: ForbOrder::Spiral,
            rise: [15.0, 60.0],
            scale: [1.0, 0.6],
            radius: 0.004,
            ring: [0.0, 1.0],
            lean: [0.0, 0.0],
            dry: 0.0,
            variants: 5,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct ForbForm {
    /// Spring, summer, autumn and winter.
    pub seasons: [HerbStage; 4],
    /// Colour of dry leaves and stems, and how dry they are when the fruit is ripe.
    pub dry_color: [f32; 3],
    pub ripe_dry: f32,
    /// `foot_radius`: radius of the ground that the shoots and stems stand on.
    pub foot: f32,
    /// How far all stems and shoots lean the same way, 0 to 1.
    pub lee: f32,
    /// Creeping stems on the ground: how many, and their radius.
    pub runners: [f32; 2],
    /// Side veins drawn on the leaves: pairs, how much they lean forward, and their strength.
    pub veins: [f32; 3],
    pub leaf: BTreeMap<String, ForbLeaf>,
    pub bloom: BTreeMap<String, ForbBloom>,
    pub tuft: Vec<ForbTuft>,
    pub stem: Vec<ForbStem>,
}

impl Default for ForbForm {
    fn default() -> Self {
        Self {
            seasons: [HerbStage::Leafy, HerbStage::Bloom, HerbStage::Ripe, HerbStage::Dead],
            dry_color: [0.36, 0.26, 0.12],
            ripe_dry: 0.4,
            foot: 0.05,
            lee: 0.0,
            runners: [0.0, 0.001],
            veins: [5.2, 1.0, 1.0],
            leaf: BTreeMap::new(),
            bloom: BTreeMap::new(),
            tuft: Vec::new(),
            stem: Vec::new(),
        }
    }
}

impl ForbForm {
    /// What is wrong with the first leaf or flower that a tuft or a stem asks for and the recipe does not describe.
    pub fn unknown_name(&self) -> Option<String> {
        let leaves = self.stem.iter().flat_map(|s| &s.leaves).map(|l| &l.leaf).filter(|n| *n != "none");
        let heads = self.stem.iter().flat_map(|s| &s.head).flat_map(|h| [Some(&h.open), h.bud.as_ref(), h.fruit.as_ref()]);
        let blooms = heads.flatten().filter(|n| !n.is_empty() && *n != "none");
        let list = |names: Vec<&String>| names.iter().map(|n| n.as_str()).collect::<Vec<_>>().join(", ");
        let say = |kind: &str, name: &str, names: String| {
            format!("no [forb.{kind}.*] is called '{name}'; there {}", if names.is_empty() { "are none".into() } else { format!("are {names}") })
        };
        let leaf = self.tuft.iter().map(|t| &t.leaf).chain(leaves).find(|n| !self.leaf.contains_key(*n));
        leaf.map(|n| say("leaf", n, list(self.leaf.keys().collect())))
            .or_else(|| blooms.into_iter().find(|n| !self.bloom.contains_key(*n)).map(|n| say("bloom", n, list(self.bloom.keys().collect()))))
    }
}
