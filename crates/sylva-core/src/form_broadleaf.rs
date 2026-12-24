//! Broad-leaved trees grown by the `decurrent` model: crown, twigs, leaves and fruit. The defaults are an old oak's crown.

use crate::{LeafForm, Season};
use glam::Vec3;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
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
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct CrownForm {
    /// Height at which the trunk first forks, as a share of `growth.crown_base`.
    pub fork: f32,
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
}

impl Default for CrownForm {
    fn default() -> Self {
        Self {
            fork: 0.62,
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
        }
    }
}

/// Twigs with leaves along them. `foliage.leaves_per_prototype` counts leaves per metre of shoot.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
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

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FruitKind {
    /// Tassels of tiny flowers or seeds.
    Catkin,
    /// Pairs of winged seeds.
    Key,
    /// Fleshy fruit with a stone.
    Drupe,
    /// Loose sprays of small flowers with four petals.
    Blossom,
}

/// One kind of flower or fruit. It is there in the seasons that have a colour.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FruitForm {
    pub kind: FruitKind,
    /// Length and width of one catkin, seed with its wing, fruit or petal (m).
    pub length: f32,
    pub width: f32,
    /// Fewest and most in a bunch.
    pub count: [u32; 2],
    /// Length of the stalk (m).
    pub stalk: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spring: Option<[f32; 3]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summer: Option<[f32; 3]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub autumn: Option<[f32; 3]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub winter: Option<[f32; 3]>,
}

impl FruitForm {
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
