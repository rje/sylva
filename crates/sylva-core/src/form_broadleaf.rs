//! Broad-leaved trees grown by the `decurrent` model: crown, twigs, leaves and fruit. The defaults are an old oak's crown.

use crate::{LeafForm, Season};
use glam::Vec3;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct BroadleafForm {
    pub crown: CrownForm,
    /// Slender or hanging twigs with leaves all along them; if absent, crooked ones with leaves bunched at their ends.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub twig: Option<TwigForm>,
    /// The leaves of `twig`.
    pub leaf: LeafForm,
    /// Flowers and fruit of `twig`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub fruit: Vec<FruitForm>,
}

/// Lengths are shares of the tree's height or of its crown's radius.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct CrownForm {
    /// Height at which the trunk first forks, as a share of `growth.crown_base`.
    pub fork: f32,
    /// Fewest and most trunks that rise from one foot, spreading apart; `limbs` counts those of all of them.
    pub trunks: [u32; 2],
    /// Height at which they part, as a share of the plant's; 0 = in the ground, so that each has a foot of its own.
    pub part: f32,
    /// Share of the height up to which one leading stem runs through the crown; 0 = the trunk dissolves into limbs.
    pub leader: f32,
    /// How much thinner than the area rule the stem gets on its way to the top.
    pub taper: f32,
    /// Fewest and most main limbs.
    pub limbs: [u32; 2],
    /// Fewest and most steps of the stem between two limbs, where it has no `leader`.
    pub limb_gap: [u32; 2],
    /// Slope of the lowest limb where it leaves the stem, and how much steeper the topmost is.
    pub limb_rise: [f32; 2],
    /// Least and most length of the lowest limb.
    pub limb_reach: [f32; 2],
    /// How much shorter than that the topmost limb is.
    pub limb_taper: f32,
    /// Lift at every step: more of it keeps limbs steep for longer.
    pub limb_lift: f32,
    /// A limb that points lower than this rises again.
    pub limb_hold: f32,
    /// How far limbs and branches bend over toward the rim of the crown.
    pub arch: f32,
    /// How level outer branches and twigs lie: 0 = as they grow, 1 = flat.
    pub level: f32,
    /// Height of the widest part of the crown, as a share of its depth.
    pub belt: f32,
    /// Roundness: below 0.5 the crown is a full dome, above it a cone or spindle.
    pub dome: f32,
    /// The crown is heaped up from this many billows of foliage.
    pub billows: u32,
    /// Least and most radius of a billow.
    pub billow_size: [f32; 2],
    /// Height of a billow against its width: well below 1 the foliage lies in tiers.
    pub billow_flat: f32,
    /// Share of the billows that are missing and leave sky between the others.
    pub gaps: f32,
    /// Foliage inside the crown, against that in its billows.
    pub inner: f32,
    /// Lowest leafy wood in units of `growth.crown_base`: beside the stem, and how much lower at the rim.
    pub skirt: [f32; 2],
    /// Radius of the thinnest branches (m).
    pub tip_radius: f32,
    /// Strands of wood that wind up round the lower trunk, as on old olives.
    pub strands: u32,
    /// Turn of the strands between the ground and the fork, in radians.
    pub strand_twist: f32,
    /// Roots in the air that prop up trunk and limbs.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub props: Option<PropForm>,
    /// A trunk that stands on several legs with air between them.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub legs: Option<LegForm>,
    /// Hollows the crown from above: 0 = a dome, near 1 = a thin layer of foliage lying in a bowl, highest at the rim and open in the middle.
    pub bowl: f32,
}

/// Legs that stand in a ring, lean or wind round the empty middle, and run together into one trunk. Lengths in metres.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct LegForm {
    pub count: u32,
    /// Ribs of wood side by side in each leg: 1 = a round leg, 3 = a flat strap.
    pub lanes: u32,
    /// Radius of a rib.
    pub radius: f32,
    /// Height at which the legs come together.
    pub join: f32,
    /// Height up to which they can be followed as ridges on the trunk.
    pub top: f32,
    /// Radius of the ring of legs on the ground, and from `join` upwards.
    pub ring: [f32; 2],
    /// How far the ring bulges out half way up.
    pub belly: f32,
    /// How late a leg turns in towards the trunk: 1 = a straight line, 2 = an arch.
    pub arch: f32,
    /// Turn round the middle between ground and `join`, in degrees.
    pub turn: f32,
    /// Radius with which limbs leave the trunk, as a share of the trunk's.
    pub shoulder: f32,
}

impl Default for LegForm {
    fn default() -> Self {
        Self { count: 5, lanes: 1, radius: 0.15, join: 3.0, top: 3.5, ring: [0.7, 0.3], belly: 0.0, arch: 1.5, turn: 0.0, shoulder: 0.4 }
    }
}

/// Roots that leave the wood above the ground and grow down into it. Lengths in metres.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct PropForm {
    /// Roots that arch out from the trunk like stilts.
    pub stilts: u32,
    /// Least and most height at which they leave the trunk.
    pub stilt_from: [f32; 2],
    /// Least and most distance from the trunk at which they enter the ground.
    pub stilt_reach: [f32; 2],
    pub stilt_radius: f32,
    /// Roots that hang down from the limbs.
    pub hanging: u32,
    /// Share of those that have reached the ground and thickened into pillars.
    pub rooted: f32,
    /// Radius of a loose root and of the stoutest pillar.
    pub hanging_radius: [f32; 2],
}

impl Default for PropForm {
    fn default() -> Self {
        Self { stilts: 0, stilt_from: [0.8, 2.0], stilt_reach: [1.0, 2.5], stilt_radius: 0.05, hanging: 0, rooted: 0.7, hanging_radius: [0.015, 0.08] }
    }
}

impl Default for CrownForm {
    fn default() -> Self {
        Self {
            fork: 0.62,
            trunks: [1, 1],
            part: 0.02,
            leader: 0.0,
            taper: 0.0,
            limbs: [5, 7],
            limb_gap: [1, 2],
            limb_rise: [0.30, 1.1],
            limb_reach: [0.42, 0.60],
            limb_taper: 0.35,
            limb_lift: 0.05,
            limb_hold: 0.20,
            arch: 0.0,
            level: 0.0,
            belt: 0.36,
            dome: 0.42,
            billows: 26,
            billow_size: [0.17, 0.36],
            billow_flat: 1.0,
            gaps: 0.0,
            inner: 0.16,
            skirt: [1.6, 1.05],
            tip_radius: 0.0065,
            strands: 0,
            strand_twist: 1.6,
            props: None,
            legs: None,
            bowl: 0.0,
        }
    }
}

/// Twigs with leaves along them. `foliage.leaves_per_prototype` counts leaves per metre of shoot.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct TwigForm {
    /// Share of the twigs of a grown tree that are whips, hanging straight down.
    pub hanging: f32,
    /// Length of the longest whips, in units of `foliage.twig_length`.
    pub whip: f32,
    /// Least and most height above the ground at which a long whip ends (m).
    pub clear: [f32; 2],
    /// Side shoots of a whip.
    pub whip_shoots: u32,
    /// Side shoots of an ordinary twig.
    pub shoots: u32,
    /// Least and most length of a side shoot as a share of its twig or, on whips, of `foliage.twig_length`.
    pub shoot_length: [f32; 2],
    /// Radius at the foot and at the tip (m).
    pub radius: [f32; 2],
    /// How much shoots wander from a straight line.
    pub wander: f32,
    /// Leaves and side shoots stand in opposite pairs, otherwise one by one.
    pub opposite: bool,
    /// Angle between leaf and shoot in degrees.
    pub leaf_angle: f32,
    /// 0 = leaves are held out from the shoot, 1 = they dangle.
    pub leaf_hang: f32,
    /// 0 = leaves and side shoots all round the shoot, 1 = all in one plane.
    pub flat: f32,
    /// 0 = leaves stand all along the shoot, 1 = crowded in a rosette at its end.
    pub bunched: f32,
    /// Leaves that spring from one point, on short spurs; 1 = single leaves (or pairs, if `opposite`).
    pub cluster: u32,
    /// Share of the summer's leaves that is out while the tree flowers in spring.
    pub spring_leaves: f32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thorns: Option<ThornForm>,
}

/// Sharp spines on the shoots.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ThornForm {
    /// Least and most length (m).
    pub length: [f32; 2],
    /// Thorns, or pairs of them, per metre of shoot.
    pub every: f32,
    #[serde(default)]
    pub pairs: bool,
    /// A shoot ends in a thorn.
    #[serde(default)]
    pub tip: bool,
    pub color: [f32; 3],
}

impl Default for TwigForm {
    fn default() -> Self {
        Self {
            hanging: 0.0,
            whip: 3.0,
            clear: [0.3, 1.5],
            whip_shoots: 3,
            shoots: 5,
            shoot_length: [0.25, 0.5],
            radius: [0.0035, 0.0012],
            wander: 0.12,
            opposite: false,
            leaf_angle: 50.0,
            leaf_hang: 0.2,
            flat: 0.5,
            bunched: 0.0,
            cluster: 1,
            spring_leaves: 1.0,
            thorns: None,
        }
    }
}

impl TwigForm {
    /// Length of a whip that grew in this much light, for twigs of the length `twig`. The longest hang on the outside.
    pub fn whip_length(&self, twig: f32, light: f32) -> f32 {
        twig * self.whip * (0.2 + 0.8 * light)
    }

    /// The light in which a whip gets this long.
    pub fn whip_light(&self, twig: f32, length: f32) -> f32 {
        ((length / (twig * self.whip) - 0.2) / 0.8).clamp(0.0, 1.0)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum FruitKind {
    /// Tassels of tiny flowers or seeds.
    Catkin,
    /// Pairs of winged seeds.
    Key,
    /// Fleshy fruit with a stone.
    Drupe,
    /// Flowers with `petals` petals.
    Blossom,
    /// Flowers of the pea family: a broad standard folded back above a boat of wings and keel, in a cup of the colour `center`.
    Pea,
}

impl FruitKind {
    /// Whether it is a flower with petals.
    pub fn petalled(self) -> bool {
        matches!(self, Self::Blossom | Self::Pea)
    }
}

/// How the flowers or fruit of one bunch are held.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum FruitHold {
    /// One after another along a common stalk.
    Spray,
    /// Each on its own stalk from one point, spreading like the ribs of an umbrella.
    Umbel,
    /// A cone of side stalks round a common one.
    Panicle,
    /// Each hangs on its own stalk.
    Loose,
}

/// One kind of flower or fruit. It is there in the seasons that have a colour.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FruitForm {
    pub kind: FruitKind,
    /// Length and width of one catkin, seed with its wing, fruit or petal (m). `individuals.fruit_length` may give a range for
    /// the first `[[broadleaf.fruit]]`; its width follows.
    pub length: f32,
    pub width: f32,
    /// Fewest and most in a bunch.
    pub count: [u32; 2],
    /// Length of the stalk (m).
    pub stalk: f32,
    /// If absent, a spray for blossom and loose for everything else.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hold: Option<FruitHold>,
    /// It stands up instead of hanging down.
    #[serde(default)]
    pub upright: bool,
    /// Bunches per metre of shoot, besides the one at its end.
    #[serde(default = "default_every")]
    pub every: f32,
    /// They spring from old wood instead of twigs: the radius of its thinnest and thickest part, as shares of the trunk's. Each bunch
    /// hangs straight down on one `stalk`, or if it is flowers with petals stands out from the bark, and `every` counts them per metre of
    /// that wood.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wood: Option<[f32; 2]>,
    /// How likely each of those bunches is.
    #[serde(default = "default_chance")]
    pub chance: f32,
    /// Share of the ordinary twigs that bear too; a quarter of all twigs bear anyway.
    #[serde(default)]
    pub everywhere: f32,
    /// Thickness against width: well below 1 for pods and winged seeds.
    #[serde(default = "default_one")]
    pub flat: f32,
    /// How far a fruit is bent sideways, as a share of its length.
    #[serde(default)]
    pub bend: f32,
    /// How far a fruit narrows toward its stalk: 0 = round, 0.8 = a pear.
    #[serde(default)]
    pub neck: f32,
    /// Length of the nipple at its far end, as a share of the fruit's length: about 0.1 on a lemon.
    #[serde(default)]
    pub tip: f32,
    /// Depth of the furrow down one side, as on a peach, as a share of the radius.
    #[serde(default)]
    pub furrow: f32,
    /// Colour of the side that ripened in the sun. On a flower, that of the feet of its petals.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blush: Option<[f32; 3]>,
    /// The cup of an acorn: its share of the length, and its colour.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cap: Option<(f32, [f32; 3])>,
    /// Bristles or spines that cover a fruit, and their length (m). Also the stamens of powder-puff flowers.
    #[serde(default)]
    pub spines: (u32, f32),
    /// Width of those spines at their foot, as a share of their length: 0 = thin bristles, about 0.6 = the cones on a durian.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub stout: f32,
    /// Petals of a blossom.
    #[serde(default = "default_petals")]
    pub petals: u32,
    /// 0 = petals spread flat, 1 = they stand up in a cup.
    #[serde(default)]
    pub cup: f32,
    /// Share of a blossom's length that is one closed tube, with its petals as lobes round the mouth: 0 = separate petals,
    /// about 0.75 = the bells of an empress tree. `length` is then the whole bell's, `width` that of its mouth.
    #[serde(default)]
    pub tube: f32,
    /// Colour of a blossom's middle, and of the inside of its tube.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub center: Option<[f32; 3]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spring: Option<[f32; 3]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summer: Option<[f32; 3]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub autumn: Option<[f32; 3]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub winter: Option<[f32; 3]>,
}

fn default_every() -> f32 { 5.0 }
fn default_chance() -> f32 { 0.75 }
fn default_one() -> f32 { 1.0 }
fn default_petals() -> u32 { 4 }

impl FruitForm {
    /// Whether it is more than an egg.
    pub fn shaped(&self) -> bool {
        self.neck > 0.0 || self.tip > 0.0 || self.furrow > 0.0 || self.blush.is_some() || self.cap.is_some()
    }

    pub fn color(&self, season: Season) -> Option<Vec3> {
        let c = match season {
            Season::Spring => self.spring,
            Season::Summer => self.summer,
            Season::Autumn => self.autumn,
            Season::Winter => self.winter,
        };
        c.map(Vec3::from_array)
    }
}

fn is_zero(v: &f32) -> bool { *v == 0.0 }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_table_names_only_what_differs() {
        let f: BroadleafForm = toml::from_str(
            r#"
            crown = { leader = 0.8 }
            twig = { hanging = 0.5 }
            leaf = { outline = { lobes = [[-40, 0.8, 0.3], [0, 1, 0.3]], web = 0.3 } }
            fruit = [{ kind = "key", length = 0.02, width = 0.006, count = [1, 3], stalk = 0.02, autumn = [0.4, 0.2, 0.1] }]
            "#,
        )
        .unwrap();
        assert_eq!(f.crown, CrownForm { leader: 0.8, ..Default::default() });
        assert!(f.fruit[0].color(Season::Autumn).is_some() && f.fruit[0].color(Season::Winter).is_none());
        let t = f.twig.unwrap();
        assert!((t.whip_light(0.5, t.whip_length(0.5, 0.6)) - 0.6).abs() < 1e-5);
        assert!(toml::from_str::<BroadleafForm>("[crown]\nleeder = 1.0").is_err());
    }
}
