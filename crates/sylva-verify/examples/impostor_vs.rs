//! Source and impostor side by side from several views and suns: `impostor_vs out.png species…`
use sylva_render::{Camera, RenderSceneSettings, Representation, SylvaRenderer};
fn main() -> anyhow::Result<()> {
    let mut a = std::env::args().skip(1);
    let out = a.next().unwrap();
    let r = SylvaRenderer::new_headless()?;
    let (n, ids): (u32, Vec<String>) = (300, a.collect());
    let views = [(203.0f32, 3.0f32, 42.0f32, 44.0f32), (203.0, 3.0, 222.0, 44.0), (149.0, 66.0, 342.0, 70.0), (100.0, 13.0, 102.0, 15.0)];
    let mut sheet = image::RgbaImage::new(n * 8, n * ids.len() as u32);
    for (row, id) in ids.iter().enumerate() {
        let rec = sylva_species::load_builtin(id)?;
        let asset = sylva_verify::generate(&rec, sylva_mesh::MeshOptions::hero_with_tex(512));
        let gpu = r.upload_asset(&asset);
        let (lo, hi) = (asset.graph.bounds_min, asset.graph.bounds_max);
        let (c, e) = ((lo + hi) * 0.5, (hi - lo).max_element());
        for (k, (az, el, saz, sel)) in views.into_iter().enumerate() {
            let (az, el) = (az.to_radians(), el.to_radians());
            let d = glam::Vec3::new(az.cos() * el.cos(), el.sin(), az.sin() * el.cos());
            let cam = Camera { eye: c + d * e * 8.0, target: c, fov_y_deg: 8.5 };
            let mut m = [[0.0f64; 4]; 2];
            for (j, rep) in [Representation::Instanced, Representation::Impostor].into_iter().enumerate() {
                let s = RenderSceneSettings { show_mannequin: false, isolate: true, sun_azimuth_deg: saz, sun_elevation_deg: sel, representation: rep, ..Default::default() };
                let img = r.render_supersampled(&gpu, &cam, n, n, 2, &s)?;
                for p in img.pixels() {
                    (0..4).for_each(|c| m[j][c] += f64::from(p[c]));
                }
                image::imageops::replace(&mut sheet, &img, i64::from((k as u32 * 2 + j as u32) * n), i64::from(row as u32 * n));
            }
            let c = |j: usize, c: usize| m[j][c] / m[j][3] * 255.0;
            println!("{id} view {k}: source {:.0} {:.0} {:.0}, impostor {:.0} {:.0} {:.0}, coverage {:.2}", c(0, 0), c(0, 1), c(0, 2), c(1, 0), c(1, 1), c(1, 2), m[1][3] / m[0][3]);
        }
    }
    sheet.save(out)?;
    Ok(())
}
