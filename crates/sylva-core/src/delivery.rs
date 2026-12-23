//! What an engine has to know to use the files, told once for the manifest and for glTF.

use crate::{GeneratedAsset, ImageBuf, LOD_SCREEN_SIZES, LodSet, SpeciesRecipe, impostor_recommended};
use serde::Serialize;
use std::collections::BTreeMap;

/// The sun map stores this much to either side of zero.
pub const SUN_RANGE: f32 = 2.0;
/// Below this mip level the tiles of an impostor run into each other.
pub const IMPOSTOR_LEVEL_MAX: u32 = 4;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ImpostorSeason {
    pub depth_shadow: f32,
    /// What each map holds, and its file.
    pub png: BTreeMap<&'static str, &'static str>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Impostor {
    pub projection: String,
    pub grid_size: u32,
    pub center_m: [f32; 3],
    pub radius_m: f32,
    /// Share of the screen's height.
    pub takes_over_below: f32,
    pub recommended: bool,
    pub max_level: u32,
    pub cutoff: f32,
    pub sun_range: f32,
    /// What 0 and 1 in the depth map stand for, along the view.
    pub depth_range_m: [f32; 2],
    pub row_0: &'static str,
    /// The file with the 64 directions.
    pub views: &'static str,
    pub maps: BTreeMap<&'static str, ImpostorSeason>,
}

type Map = fn(&LodSet) -> &Option<ImageBuf>;

/// `None` where the plant has no impostor. Spring and autumn change only the colour and share the other maps with summer.
pub fn impostor(asset: &GeneratedAsset, recipe: &SpeciesRecipe) -> Option<Impostor> {
    let l = asset.lods.as_ref().filter(|l| l.impostor_atlas.is_some())?;
    let m = &l.impostor_meta;
    let summer: [(&str, Map, &str); 6] = [
        ("colour", |l| &l.impostor_atlas, "textures/impostor_atlas.png"),
        ("normal", |l| &l.impostor_normal_os, "textures/impostor_normal_os.png"),
        ("depth", |l| &l.impostor_depth, "textures/impostor_depth.png"),
        ("orm", |l| &l.impostor_orm, "textures/impostor_orm.png"),
        ("transmission", |l| &l.impostor_sss, "textures/impostor_sss.png"),
        ("sun", |l| &l.impostor_sun, "textures/impostor_sun.png"),
    ];
    // A bare tree lets no light through leaves.
    let winter: [(&str, Map, &str); 5] = [
        ("colour", |l| &l.impostor_atlas_winter, "textures/impostor_atlas_winter.png"),
        ("normal", |l| &l.impostor_normal_winter, "textures/impostor_normal_winter.png"),
        ("depth", |l| &l.impostor_depth_winter, "textures/impostor_depth_winter.png"),
        ("orm", |l| &l.impostor_orm_winter, "textures/impostor_orm_winter.png"),
        ("sun", |l| &l.impostor_sun_winter, "textures/impostor_sun_winter.png"),
    ];
    let files = |of: &[(&'static str, Map, &'static str)]| -> BTreeMap<_, _> { of.iter().filter(|(_, map, _)| map(l).is_some()).map(|(what, _, file)| (*what, *file)).collect() };
    let base = files(&summer);
    let mut maps = BTreeMap::from([("summer", ImpostorSeason { depth_shadow: m.depth_shadow, png: base.clone() })]);
    for (name, map, file) in [("spring", &l.impostor_atlas_spring, "textures/impostor_atlas_spring.png"), ("autumn", &l.impostor_atlas_autumn, "textures/impostor_atlas_autumn.png")] {
        if map.is_some() {
            let mut png = base.clone();
            png.insert("colour", file);
            maps.insert(name, ImpostorSeason { depth_shadow: m.depth_shadow, png });
        }
    }
    if l.impostor_atlas_winter.is_some() {
        maps.insert("winter", ImpostorSeason { depth_shadow: m.depth_shadow_winter, png: files(&winter) });
    }
    Some(Impostor {
        projection: m.projection.clone(),
        grid_size: m.grid_size,
        center_m: m.center_m,
        radius_m: m.radius_m,
        takes_over_below: LOD_SCREEN_SIZES[4],
        recommended: impostor_recommended(recipe, asset.drawn_height()),
        max_level: IMPOSTOR_LEVEL_MAX,
        cutoff: m.alpha_cutoff,
        sun_range: SUN_RANGE,
        depth_range_m: [-m.radius_m, m.radius_m],
        row_0: "top",
        views: "impostor_meta.json",
        maps,
    })
}
