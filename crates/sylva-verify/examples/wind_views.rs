//! Plants in the wind, one to a row: calm, then three moments of each speed: `-- out.png speed species...` (metres per second).
use glam::Vec3;
use sylva_mesh::MeshOptions;
use sylva_render::{Camera, RenderSceneSettings, SylvaRenderer};

fn main() -> anyhow::Result<()> {
    let v: Vec<String> = std::env::args().skip(1).collect();
    anyhow::ensure!(v.len() >= 3, "out.png speed species...");
    let speed: f32 = v[1].parse()?;
    let ren = SylvaRenderer::new_headless()?;
    let px = 480u32;
    let mut sheet = image::RgbaImage::new(px * 4, px * (v.len() as u32 - 2));
    for (row, id) in v[2..].iter().enumerate() {
        let r = sylva_species::load_builtin(id)?;
        let a = sylva_verify::generate_as(&r, r.default_seed, r.season, MeshOptions::hero_with_tex(512).without_lods());
        let gpu = ren.upload_asset(&a);
        let (lo, hi) = (a.graph.bounds_min, a.graph.bounds_max);
        let (c, rad) = ((lo + hi) * 0.5, (hi - lo).length() * 0.5);
        // From the side, as the wind blows toward +X.
        let cam = Camera { eye: c + Vec3::new(0.0, 0.12, 1.0).normalize() * rad * 4.2, target: c, fov_y_deg: 28.0 };
        for (col, (speed, time)) in [(0.0, 0.0), (speed, 11.0), (speed, 12.3), (speed, 14.1)].into_iter().enumerate() {
            let s = RenderSceneSettings { show_mannequin: false, wind_speed: speed, wind_time: time, ..Default::default() };
            let i = ren.render_to_image(&gpu, &cam, px, px, &s)?;
            image::imageops::replace(&mut sheet, &i, i64::from(col as u32 * px), i64::from(row as u32 * px));
        }
    }
    sheet.save(&v[0])?;
    Ok(())
}
