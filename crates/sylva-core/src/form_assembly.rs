//! Plants put together from parts that the recipe describes: every part has a shape and says which other parts grow on it, and
//! where. Serves plants that are neither trees nor tufts: pads on pads, ribbed columns, paddle leaves in a fan, rosettes at the
//! ends of forked limbs, floating leaves, cups, shelves and crystals.

use crate::Season;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// The first part is the plant itself. It stands at the origin and grows straight up.
///
/// Lengths are in metres, angles in degrees. A part grows from its foot along its own axis, and its upper side is the one that
/// faces the axis of the part it grows on. `[individuals]` may name `<part>_length`, `<part>_width` and `<part>_count`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct AssemblyForm {
    /// Pattern of the leaves' texture.
    pub veins: VeinStyle,
    /// Size of the smallest plant against a grown one; ages between are in between.
    pub seedling: f32,
    pub part: Vec<PartForm>,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum VeinStyle {
    /// Smooth skin with a little wax; hardly lets light through.
    #[default]
    Plain,
    /// Parallel lines from foot to tip; on a round leaf, spokes from the middle.
    Along,
    /// Many fine parallel side veins from the midrib to the margin.
    Across,
    /// A midrib with side veins and a net between them.
    Net,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PartShape {
    /// Nothing to see: a place from which others grow.
    #[default]
    Point,
    /// A round stem of `width`, narrowed along its length by `outline`.
    Stem,
    /// `profile` turned about the axis: caps, cups, pads, fruits, round leaves.
    Turned,
    /// A thick, closed leaf with `outline`, `thickness` and `hollow`.
    Blade,
    /// A thin leaf on a midrib, which `cuts` may split along its side veins.
    Paddle,
    /// A scanned leaf, see `foliage.scan`.
    Scan,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PartMaterial {
    Bark,
    #[default]
    Leaf,
    /// Flowers, fruit, spines, fungi.
    Flesh,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct PartForm {
    pub name: String,
    pub shape: PartShape,
    pub material: PartMaterial,
    /// Models made of this part and shared by all places where it grows. 0 = every one is its own, which limbs need.
    pub variants: u32,
    pub length: f32,
    /// Full width, or diameter.
    pub width: f32,
    /// How much single parts stray in size and bend, 0 to 1.
    pub uneven: f32,
    /// Its length is what makes the plant as tall as `growth.height`.
    pub stretch: bool,
    /// Its length is such that its tip ends at this share of `growth.height`: above the middle of the plant, and at `growth.crown_radius`.
    pub level: Option<[f32; 2]>,

    /// Place from foot to tip, share of the full width.
    pub outline: Vec<[f32; 2]>,
    /// `turned`: distance from the axis as a share of half the width, and height as a share of the length. Runs from the axis at the
    /// foot, round the outside, to the axis again; the outside lies to its right.
    pub profile: Vec<[f32; 2]>,
    /// `blade`: place from foot to tip, share of the full width. `paddle`: the first value is the midrib's thickness.
    pub thickness: Vec<[f32; 2]>,
    /// Bend over its length for the youngest and the oldest: positive toward the upper side, negative sags.
    pub curl: [f32; 2],
    /// The shares of the length between which it bends.
    pub curl_at: [f32; 2],
    /// How strongly an own stem turns up (positive) or down on its way.
    pub seek: f32,
    /// Crookedness of a stem.
    pub wiggle: f32,
    /// Blades and paddles: how far the cross-section closes, for the youngest and the oldest. 0 = flat.
    pub hollow: [f32; 2],
    /// The same at the foot of a blade, where it may clasp what it grows on.
    pub foot_hollow: Option<f32>,
    /// Thickness from upper to lower side against the width.
    pub flat: f32,
    /// The same at the foot of a turned part, where it may be rounder.
    pub foot_flat: Option<f32>,
    pub sides: u32,
    pub rings: u32,
    /// Sharp edges and plane faces.
    pub facets: bool,

    pub coil: Option<CoilForm>,
    pub ribs: Option<RibForm>,
    pub joints: Option<JointForm>,
    pub lobes: Option<LobeForm>,
    /// A slit from the edge toward the middle of a round leaf: its angle, and its depth as a share of the radius.
    pub notch: Option<[f32; 2]>,
    /// Waves round the rim or along a margin, and their height as a share of the width.
    pub wave: [f32; 2],
    /// Lumps and dents: their height as a share of the width, and how many fit round it.
    pub lumps: [f32; 2],
    /// Relief of the recipe's bark style: its depth, and its turn per metre of length.
    pub furrows: [f32; 2],
    /// Parts beside each other on the ground share it out: each fills the cell between its neighbours, less a gap this wide.
    pub fit: Option<f32>,
    /// Jagged end of broken wood or a torn rim, as a share of the width.
    pub ragged: f32,
    pub cuts: Option<CutForm>,
    /// Teeth along each edge of a paddle: how many, and how deep, as a share of half its width.
    pub teeth: [f32; 2],

    pub color: [f32; 3],
    /// Colour of the oldest, against `color` of the youngest.
    pub old_color: Option<[f32; 3]>,
    /// Colour at the foot, and up to which share of the length.
    pub foot_color: Option<[f32; 3]>,
    pub foot_to: f32,
    /// Colour at the tip, and from which share of the length.
    pub tip_color: Option<[f32; 3]>,
    pub tip_from: f32,
    /// Colour of the margins, and of the rim of a turned part.
    pub edge_color: Option<[f32; 3]>,
    pub edge: f32,
    /// Colour of the lower side; on a coil, of its inner side.
    pub under_color: Option<[f32; 3]>,
    /// Colour in the valleys between ribs and in dents.
    pub valley_color: Option<[f32; 3]>,
    /// Colour of what faces the sky, in patches: how much of it they cover.
    pub top_color: Option<[f32; 3]>,
    /// For the youngest and the oldest.
    pub top: [f32; 2],
    pub bands: Option<BandForm>,
    /// Blotches of lighter and darker colour, 0 to 1.
    pub mottle: f32,
    /// Size of one tile of the bark's texture.
    pub tile: f32,

    pub grows: Vec<GrowthForm>,
}

/// A spring round the part's axis.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CoilForm {
    pub turns: [f32; 2],
    /// Width of the coil at its foot and at its top.
    pub width: [f32; 2],
    /// Share of the length, at the end, that reaches out sideways instead.
    #[serde(default)]
    pub free: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RibForm {
    pub count: [f32; 2],
    /// Depth of the valleys as a share of the radius.
    pub depth: f32,
    /// 1 = V-shaped valleys, below 1 broad ribs with narrow gaps, above 1 thin wings.
    pub sharp: f32,
    /// Shares of the way along the outline between which there are ribs.
    #[serde(default)]
    pub from: f32,
    #[serde(default = "one")]
    pub to: f32,
    /// Share from which a rib is split in two; above 1 never.
    #[serde(default = "two")]
    pub fork: f32,
}

/// Narrow places at which a stem's segments meet.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct JointForm {
    /// Length of a segment, least and most.
    pub every: [f32; 2],
    /// How deep the waist is, as a share of the radius; negative makes a raised ring.
    pub depth: f32,
    /// Share of a segment that the waist takes up.
    pub wide: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LobeForm {
    /// A single one leaves a gap toward the bearer: a half-round shelf. As many as there are ribs: one on each rib.
    pub count: [f32; 2],
    /// How far the gaps reach toward the middle, as a share of the radius.
    pub depth: f32,
    /// Width of a gap, as a share of a lobe.
    pub gap: f32,
    /// How far lobes bend up along the axis, as a share of the width.
    #[serde(default)]
    pub lift: f32,
}

/// Splits from the margin toward the midrib.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CutForm {
    /// On each side: fewest and most, the youngest and the oldest leaf differ in `depth`.
    pub count: [f32; 2],
    /// Depth for the youngest and the oldest, as a share of the way to the midrib.
    pub depth: [f32; 2],
    /// Share of a strip's width that is lost at the margin.
    pub gap: f32,
    /// How round the ends of the strips are, 0 to 1.
    #[serde(default)]
    pub round: f32,
    /// How far single strips hang down, for the oldest.
    #[serde(default)]
    pub droop: f32,
    /// Angle between midrib and side veins, at the foot and at the tip. Above 90 they point back.
    #[serde(default = "square")]
    pub slant: [f32; 2],
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BandForm {
    pub count: f32,
    pub color: [f32; 3],
    /// Share of a band's distance that it covers.
    pub wide: f32,
    /// How ragged and faint they are in places, 0 to 1.
    #[serde(default)]
    pub uneven: f32,
    /// How far they have faded on the oldest, 0 to 1.
    #[serde(default)]
    pub fade: f32,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Arrange {
    /// One after the other along the axis, each `turn` further round: 137.5 is a spiral, 180 a flat fan, 0 a row.
    #[default]
    Along,
    /// At the tip, going on in the same direction.
    Tip,
    /// Rings of `count`, evenly round, at `rows` heights. A count of 0 on a lobed part puts one in the middle of each lobe.
    Whorl,
    /// Round the edge of a flat part, in its plane.
    Rim,
    /// In a diagonal grid on both faces of a flat part, `spacing` apart.
    Faces,
    /// In a row on every rib, `spacing` apart.
    Crests,
    /// Along both margins, `spacing` apart.
    Margins,
    /// Evenly over the surface, by `count` or `spacing`.
    Surface,
    /// Evenly over the ground, up to `reach` from the foot.
    Ground,
}

/// Parts that grow on another part. Pairs hold a value for the youngest, at `to`, and one for the oldest, at `from`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct GrowthForm {
    pub part: String,
    pub arrange: Arrange,
    /// Fewest and most, for each generation of a part that grows on its own kind; the last goes for all later ones.
    pub count: Vec<[f32; 2]>,
    /// Distance between them. `along`: takes the place of `count` when it is set.
    pub spacing: f32,
    pub rows: u32,
    /// Shares of the length, or of the way along the outline, between which they grow.
    pub from: f32,
    pub to: f32,
    /// `from` on the smallest plant; ages between are in between. A young conifer bears limbs down to the ground, an old one lost them.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub young_from: Option<f32>,
    /// How far they keep their grown size on a young plant: 0 = they shrink with it, 1 = full size from the start, as the leaves of
    /// plants whose trunk grows up under them.
    pub keep: f32,
    /// `ground`: distance from the foot.
    pub reach: [f32; 2],
    pub turn: f32,
    /// Angle away from the axis, or from the surface's own direction.
    pub lean: [f32; 2],
    /// Below 1 more of them lean like the oldest, above 1 more like the youngest.
    pub ease: f32,
    /// Turn about their own axis, least and most, to either side.
    pub roll: [f32; 2],
    pub size: [f32; 2],
    /// Size of each further generation against the one before.
    pub shrink: f32,
    /// A small bearer bears small ones.
    pub inherit: bool,
    /// How irregular place, angle and size are, 0 to 1.
    pub jitter: f32,
    /// How deep the foot is sunk in, as a share of the bearer's radius.
    pub sink: f32,
    /// Distance from the surface, least and most, in metres.
    pub raise: [f32; 2],
    /// They lie in the bearer's own plane, side by side with it.
    pub flat: bool,
    /// Turns their axis toward the sky, 0 to 1.
    pub upright: f32,
    /// Angle above the horizon, least and most, in place of `lean`.
    pub rise: Option<[f32; 2]>,
    /// They point in only so many directions of the compass.
    pub compass: u32,
    /// No two come closer than this share of their size.
    pub clear: f32,
    /// Generations of the bearer that bear them.
    pub generations: [u32; 2],
    /// Only where nothing named before them grows.
    pub ends: bool,
    /// Only where the surface faces the sky at least this much, -1 to 1.
    pub facing: f32,
    /// Leaves out this share, in patches as wide as `patch`.
    pub bare: f32,
    pub patch: f32,
    pub seasons: Vec<Season>,
    /// Share of the bearers that have them.
    pub chance: f32,
    /// Age from which they grow.
    pub age: f32,
    /// Part of the bearer's model, rather than placed one by one.
    pub bake: bool,
}

fn one() -> f32 { 1.0 }
fn two() -> f32 { 2.0 }
fn square() -> [f32; 2] { [70.0, 50.0] }

impl Default for PartForm {
    fn default() -> Self {
        Self {
            name: String::new(),
            shape: PartShape::Point,
            material: PartMaterial::Leaf,
            variants: 4,
            length: 0.1,
            width: 0.05,
            uneven: 0.3,
            stretch: false,
            level: None,
            outline: vec![[0.0, 1.0], [1.0, 1.0]],
            profile: Vec::new(),
            thickness: vec![[0.0, 0.04]],
            curl: [0.0; 2],
            curl_at: [0.0, 1.0],
            seek: 0.0,
            wiggle: 0.0,
            hollow: [0.0; 2],
            foot_hollow: None,
            flat: 1.0,
            foot_flat: None,
            sides: 12,
            rings: 12,
            facets: false,
            coil: None,
            ribs: None,
            joints: None,
            lobes: None,
            notch: None,
            wave: [0.0; 2],
            lumps: [0.0, 3.0],
            furrows: [0.0; 2],
            fit: None,
            ragged: 0.0,
            cuts: None,
            teeth: [0.0; 2],
            color: [0.2, 0.3, 0.1],
            old_color: None,
            foot_color: None,
            foot_to: 0.3,
            tip_color: None,
            tip_from: 0.8,
            edge_color: None,
            edge: 0.12,
            under_color: None,
            valley_color: None,
            top_color: None,
            top: [0.5; 2],
            bands: None,
            mottle: 0.15,
            tile: 0.5,
            grows: Vec::new(),
        }
    }
}

impl Default for GrowthForm {
    fn default() -> Self {
        Self {
            part: String::new(),
            arrange: Arrange::Along,
            count: vec![[1.0, 1.0]],
            spacing: 0.0,
            rows: 1,
            from: 0.0,
            young_from: None,
            keep: 0.0,
            to: 1.0,
            reach: [0.0; 2],
            turn: 137.507_77,
            lean: [0.0; 2],
            ease: 1.0,
            roll: [0.0; 2],
            size: [1.0; 2],
            shrink: 1.0,
            inherit: true,
            jitter: 0.3,
            sink: 0.3,
            raise: [0.0; 2],
            flat: false,
            upright: 0.0,
            rise: None,
            compass: 0,
            clear: 0.0,
            generations: [0, 99],
            ends: false,
            facing: -2.0,
            bare: 0.0,
            patch: 0.1,
            seasons: Vec::new(),
            chance: 1.0,
            age: 0.0,
            bake: false,
        }
    }
}
