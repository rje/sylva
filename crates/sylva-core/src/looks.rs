//! Looks: one file that restyles any plant. It says how the plant's own colours are repainted, how its shapes are made simpler, and how
//! light falls on it. Every rule is a formula of what the plant already is, so that one look serves an oak as well as a fern.

use crate::formula::{Field, Formula, NX, Names, Place, U, V, X};
use glam::Vec3;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::Arc;

/// A number or a formula.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum Says {
    Number(f32),
    Text(String),
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LookFile {
    /// What it looks like, in a sentence.
    #[serde(default)]
    pub about: String,
    #[serde(default)]
    pub leaf: Paint,
    #[serde(default)]
    pub bark: Paint,
    /// Flowers, fruit, cones, caps.
    #[serde(default)]
    pub accent: Paint,
    #[serde(default)]
    pub shape: Shape,
    /// How light falls. The files of an export hold only surfaces, so this is a wish to the engine's shader, passed on in the manifest.
    /// Sylva's own pictures follow it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub light: Option<LookLight>,
}

/// How one kind of surface is repainted.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct Paint {
    /// The new colour. It may use `own` (the plant's own colour there), `light` (how bright that is), `high` (0 at the foot of the plant,
    /// 1 at its top), `out` (0 in the middle of the plant, 1 at its rim) and `rand(a, b)`, another number for every placed part.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub colour: Option<Says>,
    /// Multiplies the picture of the surface; `u` and `v` run from 0 to 1 across it, and it repeats.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub picture: Option<Says>,
    /// How much of the picture's own detail stays: 0 is one plain colour, 1 is all of it.
    pub detail: f32,
    /// How much of its bumps stays.
    pub relief: f32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rough: Option<f32>,
    /// Times as much light passes through.
    pub through: f32,
}

impl Default for Paint {
    fn default() -> Self {
        Self { colour: None, picture: None, detail: 1.0, relief: 1.0, rough: None, through: 1.0 }
    }
}

/// How shapes are made simpler. Lengths are in metres; formulas may use `tall`, the height of the plant, and `long`, the length of its
/// usual leaf or needle.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct Shape {
    /// Times as large each leaf is.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub leaf_size: Option<Says>,
    /// The least width of a leaf, as a share of its length: needles become blades that can cover something.
    pub leaf_wide: f32,
    /// Share of the leaves that stay. It may use `size`, what `leaf_size` says.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub leaf_share: Option<Says>,
    /// The same for fruit and flowers, where they are not most of the crown. `long` is then the size of the usual one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fruit_size: Option<Says>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fruit_share: Option<Says>,
    /// Radius of the lumps that the leaves are gathered into. 0 leaves them on their twigs.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lump: Option<Says>,
    /// Leaves on the outside of each lump. 0 makes the lumps solid.
    pub lump_leaves: u32,
    /// How far leaves are lit as if they were one soft ball: 0 not at all, 1 wholly.
    pub soft: f32,
    /// Size of the flat faces that everything is made of. 0 leaves surfaces smooth.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub facet: Option<Says>,
}

/// How light falls. Colours are linear, as everywhere.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct LookLight {
    /// Tones from shade to sun. 0 is a smooth change.
    pub steps: u32,
    /// How soft the step from one tone to the next is: 0 is a hard edge, 1 as wide as the tone.
    pub edge: f32,
    /// What the surface's colour is multiplied by in full shade, and in full sun.
    pub shade: [f32; 3],
    pub sun: [f32; 3],
    /// How dark the hollows inside the plant get: 0 not at all, 1 as they are.
    pub hollow: f32,
    /// How dark the shadows are that the plant casts on itself: 0 none, 1 as they are. Without them clumps stay clean, as if painted.
    pub cast: f32,
    /// Width of the ink line, as a share of the picture's height. 0 draws none.
    pub line: f32,
    /// A line is drawn where one thing stands this far before another, as a share of the plant's height.
    pub line_gap: f32,
    pub line_colour: [f32; 3],
    /// The sky at the horizon and above, and the ground, behind the plant in Sylva's pictures.
    pub sky: [[f32; 3]; 2],
    /// How fast things fade into the colour of the horizon: at 1, things 100 m away have lost two thirds of their own.
    pub haze: f32,
    pub ground: [f32; 3],
}

impl Default for LookLight {
    fn default() -> Self {
        Self {
            steps: 0,
            edge: 0.2,
            shade: [0.35, 0.40, 0.55],
            sun: [1.0, 1.0, 1.0],
            hollow: 0.5,
            cast: 1.0,
            line: 0.0,
            line_gap: 0.03,
            line_colour: [0.01, 0.01, 0.015],
            sky: [[0.60, 0.75, 0.85], [0.18, 0.42, 0.75]],
            haze: 0.0,
            ground: [0.35, 0.40, 0.25],
        }
    }
}

/// Which of the three kinds of surface, numbered as in `MeshData::mat_ids`.
pub const BARK: u8 = 0;
pub const LEAF: u8 = 1;
pub const ACCENT: u8 = 2;

macro_rules! looks {
    ($($name:literal),* $(,)?) => {
        /// The looks that come with Sylva, by name.
        pub const LOOKS: &[(&str, &str)] = &[$(($name, include_str!(concat!("../../../looks/", $name, ".toml")))),*];
    };
}

looks!["inked_cartoon", "low_poly", "painted_anime", "watercolour"];

/// What the names in a look's formulas stand for. `own` lives in the place's position, the rest in its direction.
struct Known<'a>(&'a [&'a str], Vec3);

const HIGH: usize = NX;
const OUT: usize = NX + 1;

impl Names for Known<'_> {
    fn named(&self, name: &str) -> Result<Formula, String> {
        if !self.0.contains(&name) {
            return Err(format!("nothing is called `{name}` here; there is {}", self.0.iter().map(|n| format!("`{n}`")).collect::<Vec<_>>().join(", ")));
        }
        let var = Formula::Var;
        Ok(match name {
            "own" => Formula::Op(crate::formula::Op::Rgb, vec![var(X), var(X + 1), var(X + 2)]),
            "light" => return Formula::parse("0.2126 * x + 0.7152 * y + 0.0722 * z"),
            "high" => var(HIGH),
            "out" => var(OUT),
            "tall" => Formula::Is(Vec3::splat(self.1.x)),
            "long" => Formula::Is(Vec3::splat(self.1.y)),
            _ => Formula::Is(Vec3::splat(self.1.z)),
        })
    }
    fn seed(&self) -> u64 {
        0x100C
    }
    fn outline(&self) -> Option<Arc<Vec<glam::Vec2>>> {
        None
    }
}

const COLOUR: &[&str] = &["own", "light", "high", "out"];

impl Says {
    fn bound(&self, names: &[&str], given: Vec3) -> Result<Field, String> {
        let f = match self {
            Self::Number(v) => crate::formula::num(*v),
            Self::Text(t) => Formula::parse(t)?.bind(&Known(names, given))?,
        };
        Ok(Field::new(&f))
    }

    fn number(&self, names: &[&str], given: Vec3) -> Result<f32, String> {
        let v = self.bound(names, given)?.num(&Place::default());
        if v.is_finite() { Ok(v) } else { Err("it comes out as no number".into()) }
    }
}

/// Turns the plant's own colours of one kind of surface into those of the look.
#[derive(Clone, Default)]
pub struct Painter(Option<Field>);

/// A colour, how high and how far out it is, and which part it is on.
pub type Spot = (Vec3, f32, f32, u64);

impl Painter {
    fn place((own, high, out, element): Spot) -> Place {
        let mut p = Place { element, ..Default::default() }.at(own);
        (p.of[HIGH], p.of[OUT]) = (high, out);
        p
    }

    pub fn at(&self, spot: Spot) -> Vec3 {
        self.0.as_ref().map_or(spot.0, |f| f.at(&Self::place(spot))).clamp(Vec3::ZERO, Vec3::splat(4.0))
    }

    pub fn many(&self, spots: &[Spot]) -> Vec<Vec3> {
        let Some(f) = &self.0 else { return spots.iter().map(|s| s.0).collect() };
        let places: Vec<Place> = spots.iter().map(|s| Self::place(*s)).collect();
        f.many(&places).into_iter().map(|c| c.clamp(Vec3::ZERO, Vec3::splat(4.0))).collect()
    }

    /// Whether it changes nothing.
    pub fn is_plain(&self) -> bool {
        self.0.is_none()
    }
}

/// What the shape of a look comes to for one plant.
#[derive(Clone, Copy, Debug)]
pub struct Sizes {
    pub leaf_size: f32,
    pub leaf_share: f32,
    pub lump: f32,
    pub facet: f32,
}

impl LookFile {
    /// A look that comes with Sylva, or a file. `home` is where a relative path starts.
    pub fn find(name: &str, home: Option<&Path>) -> Result<Self, String> {
        if let Some((_, text)) = LOOKS.iter().find(|l| l.0 == name) {
            return Self::from_toml(text).map_err(|e| format!("look {name}: {e}"));
        }
        let near = home.map(|h| h.join(name)).filter(|f| f.is_file()).unwrap_or_else(|| name.into());
        if !near.is_file() {
            return Err(format!("there is no look `{name}`: it is neither a file nor one of {}", LOOKS.iter().map(|l| l.0).collect::<Vec<_>>().join(", ")));
        }
        let text = std::fs::read_to_string(&near).map_err(|e| format!("cannot read {}: {e}", near.display()))?;
        Self::from_toml(&text).map_err(|e| format!("{}: {e}", near.display()))
    }

    pub fn from_toml(text: &str) -> Result<Self, String> {
        let look: Self = toml::from_str(text).map_err(|e| e.to_string().trim_end().to_string())?;
        look.check()?;
        Ok(look)
    }

    pub fn paint(&self, mat: u8) -> &Paint {
        match mat {
            LEAF => &self.leaf,
            ACCENT => &self.accent,
            _ => &self.bark,
        }
    }

    pub fn painter(&self, mat: u8) -> Painter {
        Painter(self.paint(mat).colour.as_ref().map(|c| c.bound(COLOUR, Vec3::ZERO).expect("checked when it was read")))
    }

    /// What `picture` says for a square of so many texels, row by row from the bottom left.
    pub fn picture(&self, mat: u8, res: u32) -> Option<Vec<Vec3>> {
        let f = self.paint(mat).picture.as_ref()?.bound(&[], Vec3::ZERO).expect("checked when it was read");
        let at = |i: u32| (i as f32 + 0.5) / res as f32;
        let places: Vec<Place> = (0..res * res).map(|i| Place { cell: 1.0 / res as f32, wrap: 1.0, ..Default::default() }.with(U, at(i % res)).with(V, at(i / res))).collect();
        Some(f.many(&places))
    }

    /// How many times as large each fruit is, and what share of them stays.
    pub fn fruit(&self, tall: f32, long: f32) -> (f32, f32) {
        self.fruit_of(tall, long).expect("checked when it was read")
    }

    fn fruit_of(&self, tall: f32, long: f32) -> Result<(f32, f32), String> {
        let one = |what: &str, says: &Option<Says>, names: &[&str], size: f32| {
            says.as_ref().map_or(Ok(1.0), |v| v.number(names, Vec3::new(tall, long, size))).map_err(|e| format!("[shape] {what}: {e}"))
        };
        let size = one("fruit_size", &self.shape.fruit_size, &["tall", "long"], 1.0)?.clamp(0.05, 200.0);
        Ok((size, one("fruit_share", &self.shape.fruit_share, &["tall", "long", "size"], size)?.clamp(0.0, 1.0)))
    }

    pub fn sizes(&self, tall: f32, long: f32) -> Sizes {
        self.worked_out(tall, long).expect("checked when it was read")
    }

    fn worked_out(&self, tall: f32, long: f32) -> Result<Sizes, String> {
        let s = &self.shape;
        let one = |what: &str, says: &Option<Says>, usual: f32, names: &[&str], size: f32| {
            says.as_ref().map_or(Ok(usual), |v| v.number(names, Vec3::new(tall, long, size))).map_err(|e| format!("[shape] {what}: {e}"))
        };
        const PLANT: &[&str] = &["tall", "long"];
        let leaf_size = one("leaf_size", &s.leaf_size, 1.0, PLANT, 1.0)?.clamp(0.05, 200.0);
        Ok(Sizes {
            leaf_size,
            leaf_share: one("leaf_share", &s.leaf_share, 1.0, &["tall", "long", "size"], leaf_size)?.clamp(0.0, 1.0),
            lump: one("lump", &s.lump, 0.0, PLANT, 1.0)?.clamp(0.0, 20.0),
            facet: one("facet", &s.facet, 0.0, PLANT, 1.0)?.clamp(0.0, 20.0),
        })
    }

    /// What is wrong with it, if anything.
    pub fn check(&self) -> Result<(), String> {
        for (name, mat) in [("leaf", LEAF), ("bark", BARK), ("accent", ACCENT)] {
            let p = self.paint(mat);
            let bad = |what: &str, e: String| format!("[{name}] {what}: {e}");
            if let Some(c) = &p.colour {
                let field = c.bound(COLOUR, Vec3::ZERO).map_err(|e| bad("colour", e))?;
                if field.asks(U) || field.asks(V) {
                    return Err(bad("colour", "`u` and `v` belong into `picture`".into()));
                }
            }
            if let Some(c) = &p.picture {
                c.bound(&[], Vec3::ZERO).map_err(|e| bad("picture", e))?;
            }
            for (what, v, most) in [("detail", p.detail, 2.0), ("relief", p.relief, 2.0), ("through", p.through, 4.0), ("rough", p.rough.unwrap_or(0.5), 1.0)] {
                if !(0.0..=most).contains(&v) {
                    return Err(bad(what, format!("{v} is not between 0 and {most}")));
                }
            }
        }
        if !(0.0..=1.0).contains(&self.shape.soft) {
            return Err(format!("[shape] soft: {} is not between 0 and 1", self.shape.soft));
        }
        if !(0.0..=1.0).contains(&self.shape.leaf_wide) {
            return Err(format!("[shape] leaf_wide: {} is not between 0 and 1", self.shape.leaf_wide));
        }
        if self.shape.lump_leaves > 1000 {
            return Err(format!("[shape] lump_leaves: {} is more than 1000", self.shape.lump_leaves));
        }
        // An oak, a pine and a clover.
        for (tall, long) in [(20.0, 0.1), (18.0, 0.05), (0.15, 0.02)] {
            self.worked_out(tall, long)?;
            self.fruit_of(tall, long)?;
        }
        Ok(())
    }

    /// The recipe with the colours that its leaves have in this look, for those who only read them.
    pub fn seen(&self, recipe: &crate::SpeciesRecipe) -> crate::SpeciesRecipe {
        let mut r = recipe.clone();
        let paint = self.painter(LEAF);
        let f = &mut r.foliage;
        for c in [&mut f.spring_color, &mut f.summer_color, &mut f.autumn_color, &mut f.sss_color] {
            *c = paint.at((Vec3::from_array(*c), 0.5, 0.7, 0)).to_array();
        }
        r
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_looks_that_come_along_can_be_read() {
        for (name, _) in LOOKS {
            let look = LookFile::find(name, None).unwrap();
            assert!(!look.about.is_empty(), "{name} says what it is");
        }
    }

    #[test]
    fn a_colour_follows_the_plants_own() {
        let look = LookFile::from_toml("[leaf]\ncolour = \"own * (0.5 + high)\"\n[shape]\nleaf_size = \"max(1, 0.02 * tall / long)\"\nleaf_share = \"1 / (size * size)\"").unwrap();
        let c = look.painter(LEAF).at((Vec3::new(0.1, 0.2, 0.3), 0.5, 0.0, 0));
        assert!(c.distance(Vec3::new(0.1, 0.2, 0.3)) < 1e-5, "{c}");
        let s = look.sizes(20.0, 0.1);
        assert!((s.leaf_size - 4.0).abs() < 1e-4 && (s.leaf_share - 0.0625).abs() < 1e-5, "{s:?}");
    }

    #[test]
    fn mistakes_are_named() {
        let wrong = |t: &str| LookFile::from_toml(t).unwrap_err();
        assert!(wrong("[leaf]\ncolour = \"mine * 2\"").contains("`own`"));
        assert!(wrong("[leaf]\ncolour = \"own * u\"").contains("picture"));
        assert!(wrong("[shape]\nlump = \"wide * 2\"").contains("lump"));
        assert!(wrong("[leaf]\ncolor = 1").contains("colour"));
    }
}
