//! Recipe table `[shrub]`: several stems from the ground, forking toward leafy shoots that cover the crown's surface.

use crate::LeafForm;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// How leaves sit on a shoot.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LeafOrder {
    /// Pairs along the shoot (box, privet).
    #[default]
    Opposite,
    /// A ring at the shoot's end, bare wood below (rhododendron).
    Rosette,
    /// Tight tufts at every node (sagebrush).
    Tufted,
    /// All along a shoot and its side shoots, as `spray` describes: alternate, opposite or in whorls.
    Spray,
    /// Pressed flat in rows, so that a shoot is a square green cord (heather).
    Scaly,
    /// One large leaf on a long stalk of `foliage.twig_length`. The first parts are the plant's youngest, smallest leaves.
    Stalked,
}

/// How the shoots are set out.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ShrubHabit {
    /// Over the surface of a mound of heaps, or of a clipped box.
    #[default]
    Mound,
    /// Along canes that rise from the ground and arch, or trail over it, as `canes` describes.
    Canes,
    /// Side by side from the ground: a carpet of small stems, each a shoot as tall as the plant.
    Patch,
}

/// Canes from one root. Angles in degrees.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct ShrubCanes {
    /// Least and most angle from upright at the foot.
    pub lean: [f32; 2],
    /// How far a cane has turned over at its tip.
    pub bend: [f32; 2],
    /// Where it bends: 1 evenly, above 1 toward the tip.
    pub late: f32,
    /// Height of the lowest cane as a share of the tallest.
    pub shortest: f32,
    /// Share of the cane without shoots, from the foot.
    pub bare: f32,
    /// Radius at the tip as a share of that at the foot.
    pub taper: f32,
    /// Crookedness, 0 to 1.
    pub wander: f32,
    /// Rods that branch off a cane, their angle, and how many times over they branch.
    pub rods: u32,
    pub rod_angle: f32,
    pub rod_orders: u32,
    /// Angle between a cane and its shoots; 0 hides none of the cane.
    pub shoot_angle: f32,
    /// Length of prickles and the distance between them, in metres; 0 for none.
    pub prickles: [f32; 2],
    pub prickle_color: [f32; 3],
    /// Distance between the pale rings that fallen leaves left, in metres; 0 for none.
    pub rings: f32,
    /// Canes lie on the ground and run outward.
    pub trail: bool,
    /// Leaves in a low heap round the foot.
    pub skirt: u32,
    /// Longest aerial root that hangs from a cane, in metres, and how many there are on a metre of it.
    pub roots: [f32; 2],
    /// Width of a flat stem over its thickness, and its turns per metre.
    pub ribbon: [f32; 2],
}

impl Default for ShrubCanes {
    fn default() -> Self {
        Self {
            lean: [5.0, 25.0],
            bend: [20.0, 60.0],
            late: 1.5,
            shortest: 0.6,
            bare: 0.15,
            taper: 0.35,
            wander: 0.3,
            rods: 0,
            rod_angle: 25.0,
            rod_orders: 1,
            shoot_angle: 50.0,
            prickles: [0.0, 0.05],
            prickle_color: [0.30, 0.16, 0.08],
            rings: 0.0,
            trail: false,
            skirt: 0,
            roots: [0.0, 0.0],
            ribbon: [1.0, 0.0],
        }
    }
}

/// Leaves along a shoot. Angles in degrees.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct ShrubSpray {
    /// Leaves at each node: 1 alternate, 2 opposite, 3 in whorls.
    pub per_node: u32,
    /// Least and most angle between a leaf and its shoot.
    pub open: [f32; 2],
    /// 0: leaves and side shoots stand all round; 1: they lie in one plane.
    pub flat: f32,
    /// How far leaves hang, 0 to 1.
    pub hang: f32,
    /// Leaves crowd toward the tip of a shoot: 0 evenly spread.
    pub crowd: f32,
    /// Share of a shoot without leaves, from its foot.
    pub bare: f32,
    /// Angle and relative length of the side shoots.
    pub side_angle: f32,
    pub side_length: f32,
    /// Side shoots end in a thorn.
    pub thorns: bool,
}

impl Default for ShrubSpray {
    fn default() -> Self {
        Self { per_node: 1, open: [45.0, 75.0], flat: 0.0, hang: 0.2, crowd: 0.0, bare: 0.15, side_angle: 42.0, side_length: 0.5, thorns: false }
    }
}

/// A leaf made of leaflets. `foliage.leaf_length` and `leaf_width` are those of one leaflet.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CompoundLeaf {
    /// Leaflets spread from one point instead of standing in pairs.
    #[serde(default)]
    pub palmate: bool,
    /// Fewest and most leaflets. An odd number ends in a single one.
    pub leaflets: [u32; 2],
    /// Length of the common stalk with the axis between the leaflets, in metres.
    pub stalk: f32,
    /// Width of the wings along the axis, in metres.
    #[serde(default)]
    pub wing: f32,
}

/// A blade built from the strips between its side veins: it can have holes beside the midrib, be cut from the edge, or carry
/// coloured veins and blotches. It replaces `leaf.outline`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct RibbedBlade {
    /// Side veins on each half.
    pub ribs: u32,
    /// How far the foot reaches back beside the stalk, as a share of the length.
    pub heart: f32,
    /// Width of the holes and of the cuts between ribs, as a share of a strip. Young leaves have neither.
    pub holes: f32,
    pub cuts: f32,
    /// How far strips bulge between the ribs.
    pub pillow: f32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vein_color: Option<[f32; 3]>,
    /// Share of the blade with streaks of `blotch_color`.
    pub blotch: f32,
    pub blotch_color: [f32; 3],
}

impl Default for RibbedBlade {
    fn default() -> Self {
        Self { ribs: 6, heart: 0.0, holes: 0.0, cuts: 0.0, pillow: 0.03, vein_color: None, blotch: 0.0, blotch_color: [0.5, 0.5, 0.1] }
    }
}

/// What a flower or fruit is.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum BearKind {
    /// Petals round a centre, with or without a tube below them.
    #[default]
    Flower,
    /// A small closed urn or bell.
    Bell,
    /// A curved tube with two lips and long stamens.
    Lipped,
    /// A pea flower.
    Pea,
    /// A round or egg-shaped fruit, a nut or a capsule.
    Berry,
    Catkin,
    /// A flat pod.
    Pod,
    /// A thin bristle: a style, or a long needle.
    Bristle,
    /// A hanging paper lantern on ribs.
    Lantern,
}

/// Where flowers and fruit sit.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum BearPlace {
    /// On the ends of a shoot and its side shoots.
    #[default]
    Tips,
    /// Beside leaves, or on bare wood, along a shoot and its side shoots.
    Nodes,
    /// On the end of a cane.
    Canes,
    /// On the ground beside the canes.
    Ground,
}

/// How the flowers or fruits of one head stand.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum BearHead {
    /// Each on a stalk from one point.
    #[default]
    Cluster,
    /// A flat or slightly domed plate on branched stalks.
    Plate,
    Ball,
    /// Wide below, narrowing to its tip.
    Cone,
    /// Close along one stalk.
    Spike,
}

/// Flowers or fruits that a shrub bears in some seasons. Lengths in metres.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct ShrubBears {
    pub kind: BearKind,
    pub place: BearPlace,
    pub head: BearHead,
    pub seasons: Vec<crate::Season>,
    /// Share of the outer shoots, or of the canes, that bear them.
    pub share: f32,
    /// Heads on one shoot, and flowers or fruits in one head.
    pub heads: u32,
    pub count: u32,
    /// Length and width of a head.
    pub size: [f32; 2],
    /// Length of the stalk of a head, and of the stalk of one flower or fruit in a cluster.
    pub stalk: f32,
    pub foot_stalk: f32,
    /// How far the outermost of a cluster lean away from its middle, in degrees.
    pub spread: f32,
    /// Heads hang straight down instead of going on in the direction of their shoot.
    pub hang: bool,
    /// Length and width of one flower or fruit. The width of a flower is that between the tips of its petals.
    pub length: f32,
    pub width: f32,
    pub petals: u32,
    /// Width of a petal over its length.
    pub petal_width: f32,
    /// Angle of the petals from the flower's axis: 0 closed, 90 flat. In degrees.
    pub open: f32,
    /// Rings of petals; a filled flower has several.
    pub rings: u32,
    /// Stamens and their length.
    pub stamens: u32,
    pub stamen: f32,
    /// Leafy scales at the foot of a flower or round a fruit, and their length.
    pub sepals: u32,
    pub sepal: f32,
    /// Grooves from top to bottom of a fruit, or the ribs of a lantern.
    pub ribs: u32,
    /// Small globes that make up one fruit.
    pub drupelets: u32,
    /// Turns of a pod about its own length.
    pub twist: f32,
    pub color: [f32; 3],
    /// Flowers or fruits of one head range from `color` to this one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub other_color: Option<[f32; 3]>,
    /// Colour in the throat of a flower, or at the tip of a fruit.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inner_color: Option<[f32; 3]>,
    /// Colour of the centre and the stamens' ends.
    pub center_color: [f32; 3],
    pub stalk_color: [f32; 3],
}

impl Default for ShrubBears {
    fn default() -> Self {
        Self {
            kind: BearKind::Flower,
            place: BearPlace::Tips,
            head: BearHead::Cluster,
            seasons: Vec::new(),
            share: 0.4,
            heads: 1,
            count: 1,
            size: [0.05, 0.05],
            stalk: 0.0,
            foot_stalk: 0.0,
            spread: 66.0,
            hang: false,
            length: 0.01,
            width: 0.01,
            petals: 5,
            petal_width: 0.8,
            open: 75.0,
            rings: 1,
            stamens: 0,
            stamen: 0.005,
            sepals: 0,
            sepal: 0.005,
            ribs: 0,
            drupelets: 0,
            twist: 0.0,
            color: [0.8, 0.78, 0.7],
            other_color: None,
            inner_color: None,
            center_color: [0.60, 0.42, 0.06],
            stalk_color: [0.16, 0.22, 0.06],
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum FlowerForm {
    /// A dome of funnel-shaped flowers on the shoot's end.
    #[default]
    Truss,
    /// A tall stalk with many tiny heads.
    Panicle,
}

/// What flowering shoots carry in a season.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum FlowerStage {
    #[default]
    None,
    /// Closed buds, some of them just opening.
    Bud,
    Open,
    /// Ripe or empty fruit.
    Seed,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct ShrubFlowers {
    pub form: FlowerForm,
    /// Share of the crown's outer shoots that flower.
    pub share: f32,
    /// Spring, summer, autumn, winter.
    pub seasons: [FlowerStage; 4],
    /// Colour of ripe fruit and dry stalks.
    pub seed_color: [f32; 3],
}

impl Default for ShrubFlowers {
    fn default() -> Self {
        Self { form: FlowerForm::Truss, share: 0.4, seasons: [FlowerStage::None; 4], seed_color: [0.19, 0.11, 0.055] }
    }
}

/// A shrub clipped to a box: a piece of hedge that can stand end to end with others. It is `2 * growth.crown_radius` thick.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ClippedRow {
    /// Length of the piece in metres.
    pub length: f32,
    /// Plants along each metre.
    pub plants_per_metre: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct ShrubParams {
    #[serde(skip_serializing_if = "is_default")]
    pub habit: ShrubHabit,
    #[serde(skip_serializing_if = "is_default")]
    pub canes: ShrubCanes,
    /// 0: the mound is a dome; 1: a cone.
    #[serde(skip_serializing_if = "is_default")]
    pub cone: f32,
    /// Stems that rise from the ground, for each plant.
    pub stems: f32,
    /// Radius of the patch of ground they rise from, in metres.
    pub base: f32,
    /// Distance from a fork to the shoots it feeds, relative to how far those spread: small for narrow, late forks.
    pub fork: f32,
    /// How far old bark hangs off in strips, 0 to 1.
    pub shreds: f32,
    /// Clipped to a box instead of growing into a mound.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub clipped: Option<ClippedRow>,
    /// Heaps of foliage that make up a mound.
    pub heaps: u32,
    /// 0: they merge into one mass; 1: they stand apart with gaps between them.
    pub apart: f32,
    /// How unevenly far they reach, 0 to 1.
    pub uneven: f32,
    /// Height of a heap over its width.
    pub tall: f32,
    /// Distance between neighbouring shoots on the crown's surface, in metres.
    pub spacing: f32,
    /// How far shoots turn from the crown's surface to the sky, 0 to 1.
    pub upright: f32,
    /// Share of the shoots that stand inside the crown.
    pub inside: f32,
    /// Radius of a shoot at its foot, in metres.
    pub shoot_radius: f32,
    /// Side shoots of one twig.
    pub side_shoots: u32,
    /// Distance between neighbouring leaf pairs or tufts, in metres.
    pub internode: f32,
    pub leaves: LeafOrder,
    pub leaf: LeafForm,
    /// Colour of the newest leaves.
    pub fresh_color: [f32; 3],
    /// How much new growth shows in spring, summer, autumn and winter, 0 to 1.
    pub flush: [f32; 4],
    /// How far the leaves of a rosette hang in winter, in radians.
    pub winter_droop: f32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub flowers: Option<ShrubFlowers>,
    #[serde(skip_serializing_if = "is_default")]
    pub spray: ShrubSpray,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub compound: Option<CompoundLeaf>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ribbed: Option<RibbedBlade>,
    /// Colour that the oldest leaves of a shoot turn to, some more than others.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub aged_color: Option<[f32; 3]>,
    /// Share of the leaves that are on the plant in spring, summer, autumn and winter.
    pub leafy: [f32; 4],
    /// Wood this many times as thick as a shoot has the colour of old bark.
    pub old_wood: f32,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub bears: Vec<ShrubBears>,
}

fn is_default<T: Default + PartialEq>(v: &T) -> bool {
    *v == T::default()
}

impl Default for ShrubParams {
    fn default() -> Self {
        Self {
            stems: 5.0,
            base: 0.10,
            fork: 0.60,
            shreds: 0.0,
            clipped: None,
            heaps: 22,
            apart: 0.3,
            uneven: 0.6,
            tall: 1.0,
            spacing: 0.10,
            upright: 0.45,
            inside: 0.2,
            shoot_radius: 0.0025,
            side_shoots: 5,
            internode: 0.012,
            leaves: LeafOrder::Opposite,
            leaf: LeafForm::default(),
            fresh_color: [0.24, 0.32, 0.08],
            flush: [0.8, 0.3, 0.0, 0.0],
            winter_droop: 0.0,
            flowers: None,
            habit: ShrubHabit::Mound,
            canes: ShrubCanes::default(),
            cone: 0.0,
            spray: ShrubSpray::default(),
            compound: None,
            ribbed: None,
            aged_color: None,
            leafy: [1.0; 4],
            old_wood: 5.0,
            bears: Vec::new(),
        }
    }
}
