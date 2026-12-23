//! Reference views for import tests: the plant as Sylva draws it, with the camera and light an engine needs to draw the same.

use anyhow::Result;
use glam::Vec3;
use serde_json::json;
use std::path::Path;
use sylva_core::GeneratedAsset;
use sylva_render::{Camera, DiagMode, SylvaRenderer, RenderSceneSettings, Representation};

const SIZE: u32 = 512;
const FOV: f32 = 40.0;

/// Writes `reference/*.png` and `reference/views.json` into the export folder `dir`.
pub fn write(asset: &GeneratedAsset, dir: &Path) -> Result<()> {
    let out = dir.join("reference");
    std::fs::create_dir_all(&out)?;
    let renderer = SylvaRenderer::new_headless()?;
    let gpu = renderer.upload_asset(asset);
    let (lo, hi) = asset.drawn_bounds();
    let (target, wide) = ((lo + hi) * 0.5, (hi - lo).max_element());
    let mut views = Vec::new();
    // Sunlit side, shaded side, and from the side a little above.
    for (k, (turn, up)) in [(20.0f32, 0.15f32), (200.0, 0.15), (110.0, 0.9)].into_iter().enumerate() {
        let (s, c) = turn.to_radians().sin_cos();
        let eye = target + Vec3::new(s, up, c) * wide * 1.7;
        let camera = Camera { eye, target, fov_y_deg: FOV };
        let mut files = serde_json::Map::new();
        for (name, representation) in [("levels", Representation::Lod(0)), ("full", Representation::Instanced)] {
            for (part, sun_intensity, diag_mode) in [("", 2.8, DiagMode::PbrSss), ("_sky", 0.0, DiagMode::PbrSss), ("_color", 0.0, DiagMode::Albedo)] {
                let settings = RenderSceneSettings { show_mannequin: false, isolate: true, sun_intensity, diag_mode, sun_azimuth_deg: 42.0, sun_elevation_deg: 44.0, representation, ..Default::default() };
                let file = format!("{name}{part}_{k}.png");
                renderer.render_supersampled(&gpu, &camera, SIZE, SIZE, 4, &settings)?.save(out.join(&file))?;
                files.insert(format!("{name}{part}"), json!(file));
            }
        }
        views.push(json!({ "eye": eye.to_array(), "target": target.to_array(), "images": files }));
    }
    let (az, el) = (42.0f32.to_radians(), 44.0f32.to_radians());
    let doc = json!({
        "species_id": asset.species_id,
        "about": "`*_sky` leave out the sun, `*_color` all light: they show the colour of the surface. Pictures are sRGB-like: scene light x 0.92, then the ACES fit (x(2.51x+0.03))/(x(2.43x+0.59)+0.14), then ^(1/2.2), then x coverage. Alpha is coverage.",
        "size": SIZE,
        "fov_y_deg": FOV,
        "views": views,
        "light": {
            "to_sun": [el.cos() * az.sin(), el.sin(), el.cos() * az.cos()],
            // Light reflected by a white matte surface facing the sun, and by one facing straight up or down under the sky alone.
            "sun": ([1.0f32, 0.93, 0.80].map(|c| c * 2.8 * 0.92)),
            "sky_up": [0.21, 0.29, 0.42],
            "sky_down": [0.09, 0.09, 0.07],
        },
    });
    std::fs::write(out.join("views.json"), serde_json::to_vec_pretty(&doc)?)?;
    Ok(())
}
