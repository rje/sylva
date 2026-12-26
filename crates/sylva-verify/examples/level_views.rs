//! The full plant and its detail levels side by side, each with its brightness against the full one: `-- out.png species…`
use sylva_render::{Camera, RenderSceneSettings, Representation, SylvaRenderer};
fn main() -> anyhow::Result<()> {
    let mut a = std::env::args().skip(1);
    let out = a.next().unwrap();
    let r = SylvaRenderer::new_headless()?;
    let (n, ids): (u32, Vec<String>) = (300, a.collect());
    // Camera and sun, each azimuth and elevation: against the light and with it.
    let views = [(20.0f32, 6.0f32, 282.0f32, 15.0f32), (203.0, 3.0, 222.0, 44.0)];
    let shown = [Representation::Instanced, Representation::Lod(0), Representation::Lod(1), Representation::Lod(2), Representation::Lod(3), Representation::Impostor];
    let mut sheet = image::RgbaImage::new(n * shown.len() as u32, n * (ids.len() * views.len()) as u32);
    for (row, id) in ids.iter().enumerate() {
        let mut rec = sylva_species::load_builtin(id)?;
        // `AGE=0.4` draws a younger plant, which takes less time.
        rec.age *= std::env::var("AGE").ok().and_then(|a| a.parse().ok()).unwrap_or(1.0f32);
        let asset = sylva_verify::generate(&rec, sylva_mesh::MeshOptions::hero_with_tex(512));
        let gpu = r.upload_asset(&asset);
        let (lo, hi) = (asset.graph.bounds_min, asset.graph.bounds_max);
        let (c, e) = ((lo + hi) * 0.5, (hi - lo).max_element());
        for (k, view) in views.into_iter().enumerate() {
            let (az, el) = (view.0.to_radians(), view.1.to_radians());
            let d = glam::Vec3::new(az.cos() * el.cos(), el.sin(), az.sin() * el.cos());
            let cam = Camera { eye: c + d * e * 8.0, target: c, fov_y_deg: 8.5 };
            let mut m = [[0.0f64; 4]; 6];
            for (j, rep) in shown.into_iter().enumerate() {
                let s = RenderSceneSettings { show_mannequin: false, isolate: true, sun_azimuth_deg: view.2, sun_elevation_deg: view.3, representation: rep, ..Default::default() };
                let img = r.render_supersampled(&gpu, &cam, n, n, 2, &s)?;
                // Many samples in few pixels average light, not display values, which would favour a level with less contrast.
                for p in r.render_supersampled(&gpu, &cam, 40, 40, 12, &s)?.pixels() {
                    (0..4).for_each(|c| m[j][c] += f64::from(p[c]));
                }
                image::imageops::replace(&mut sheet, &img, i64::from(j as u32 * n), i64::from((row * views.len() + k) as u32 * n));
            }
            let level = |j: usize| (0..3).map(|c| format!("{:.2}", m[j][c] / m[j][3] / (m[0][c] / m[0][3]))).collect::<Vec<_>>().join("/");
            println!("{id} view {k}: red/green/blue against the full plant: {}", (1..6).map(level).collect::<Vec<_>>().join("  "));
        }
    }
    sheet.save(out)?;
    Ok(())
}
