//! Recipe table `[shrub]`: several stems from the ground, forking toward leafy shoots that cover the crown's surface.

use serde::{Deserialize, Serialize};

/// How leaves sit on a shoot.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LeafOrder {
    /// Pairs along the shoot (box, privet).
    #[default]
    Opposite,
    /// A ring at the shoot's end, bare wood below (rhododendron).
    Rosette,
    /// Tight tufts at every node (sagebrush).
    Tufted,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FlowerForm {
    /// A dome of funnel-shaped flowers on the shoot's end.
    #[default]
    Truss,
    /// A tall stalk with many tiny heads.
    Panicle,
}

/// What flowering shoots carry in a season.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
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

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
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
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClippedRow {
    /// Length of the piece in metres.
    pub length: f32,
    /// Plants along each metre.
    pub plants_per_metre: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ShrubParams {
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
    /// Margin of a leaf from base to tip, as [position on the midrib, position of the margin point, half width], all 0 to 1.
    /// The last point is the tip.
    pub outline: Vec<[f32; 3]>,
    /// How strongly the midrib and the side veins show, 0 to 1.
    pub veins: [f32; 2],
    /// Colour of the newest leaves.
    pub fresh_color: [f32; 3],
    /// How much new growth shows in spring, summer, autumn and winter, 0 to 1.
    pub flush: [f32; 4],
    /// How far leaves hang in winter, in radians.
    pub winter_droop: f32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub flowers: Option<ShrubFlowers>,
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
            #[rustfmt::skip]
            outline: vec![[0.05, 0.03, 0.18], [0.15, 0.13, 0.50], [0.30, 0.28, 0.85], [0.48, 0.47, 1.0], [0.66, 0.67, 0.88], [0.82, 0.84, 0.55], [0.94, 0.95, 0.20], [1.0, 1.0, 0.0]],
            veins: [1.0, 1.0],
            fresh_color: [0.24, 0.32, 0.08],
            flush: [0.8, 0.3, 0.0, 0.0],
            winter_droop: 0.0,
            flowers: None,
        }
    }
}
