//! Close views of one spot of a plant from four sides: `-- out.png recipe.toml seed-step x y z metres`, leaves left out unless `leaves` follows.
use glam::Vec3;
use sylva_core::{MeshData, SpeciesRecipe};
use sylva_mesh::MeshOptions;
use sylva_render::{Camera, RenderSceneSettings, Representation, SylvaRenderer};

fn main() -> anyhow::Result<()> {
    let v: Vec<String> = std::env::args().skip(1).collect();
    anyhow::ensure!(v.len() == 7 || v.len() == 8, "out.png recipe.toml seed-step x y z metres [leaves]");
    let r = SpeciesRecipe::from_toml(&std::fs::read_to_string(&v[1])?)?;
    let f: Vec<f32> = v[2..7].iter().map(|x| x.parse()).collect::<Result<_, _>>()?;
    let mut a = sylva_verify::generate_as(&r, r.default_seed + f[0] as u64 * 7919, r.season, MeshOptions::hero_with_tex(512).without_lods());
    if v.len() == 7 {
        a.prototypes.iter_mut().for_each(|p| (p.foliage, p.accent) = (MeshData::default(), MeshData::default()));
    }
    let ren = SylvaRenderer::new_headless()?;
    let gpu = ren.upload_asset(&a);
    let (at, px) = (Vec3::new(f[1], f[2], f[3]), 480u32);
    let mut sheet = image::RgbaImage::new(px * 4, px);
    for k in 0..4 {
        let way = k as f32 * std::f32::consts::FRAC_PI_2 + 0.4;
        let eye = at + Vec3::new(way.cos(), 0.25, way.sin()) * f[4] * 1.5;
        let s = RenderSceneSettings { show_mannequin: false, isolate: true, representation: Representation::Instanced, sun_azimuth_deg: way.to_degrees() + 40.0, sun_elevation_deg: 35.0, ..Default::default() };
        let i = ren.render_supersampled(&gpu, &Camera { eye, target: at, fov_y_deg: 37.0 }, px, px, 2, &s)?;
        for (x, y, p) in i.enumerate_pixels() {
            let q = [90.0, 120.0, 160.0].map(|b: f32| b * (1.0 - p[3] as f32 / 255.0));
            sheet.put_pixel(k * px + x, y, image::Rgba([0, 1, 2, 3].map(|c| if c == 3 { 255 } else { (p[c] as f32 + q[c]) as u8 })));
        }
    }
    sheet.save(&v[0])?;
    Ok(())
}
