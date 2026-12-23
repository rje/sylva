//! A plant beside its detail levels, whole and close: `-- out.png species season camera_az camera_el sun_az sun_el zoom height`
//! (radians; `zoom` is the share of the plant's radius in the close row, `height` where it looks, -1..1).
use glam::Vec3;
use sylva_core::Season;
use sylva_mesh::MeshOptions;
use sylva_render::{Camera, RenderSceneSettings, Representation, SylvaRenderer};

fn main() -> anyhow::Result<()> {
    let v: Vec<String> = std::env::args().skip(1).collect();
    anyhow::ensure!(v.len() == 9, "out.png species season camera_az camera_el sun_az sun_el zoom height");
    let r = sylva_species::load_builtin(&v[1])?;
    let season = match v[2].as_str() {
        "spring" => Season::Spring,
        "summer" => Season::Summer,
        "autumn" => Season::Autumn,
        "winter" => Season::Winter,
        _ => r.season,
    };
    let a = sylva_verify::generate_as(&r, r.default_seed, season, MeshOptions::hero_with_tex(512));
    let f: Vec<f32> = v[3..].iter().map(|x| x.parse()).collect::<Result<_, _>>()?;
    let ren = SylvaRenderer::new_headless()?;
    let gpu = ren.upload_asset(&a);
    let m = &a.lods.as_ref().unwrap().impostor_meta;
    let (c, rad) = (Vec3::from(m.center_m), m.radius_m);
    let reps = [Representation::Instanced, Representation::Lod(0), Representation::Lod(1), Representation::Lod(3), Representation::Impostor];
    let px = 480u32;
    let mut sheet = image::RgbaImage::from_pixel(px * 5, px * 2, image::Rgba([90, 120, 160, 255]));
    let dir = Vec3::new(f[1].cos() * f[0].cos(), f[1].sin(), f[1].cos() * f[0].sin());
    for (row, zoom) in [1.0f32, f[4]].into_iter().enumerate() {
        for (col, rep) in reps.into_iter().enumerate() {
            let t = c + Vec3::Y * if row == 1 { rad * f[5] } else { 0.0 };
            let cam = Camera { eye: t + dir * rad * 30.0, target: t, fov_y_deg: 2.0 * (zoom / 30.0).atan().to_degrees() };
            let s = RenderSceneSettings { show_mannequin: false, isolate: true, representation: rep, sun_azimuth_deg: f[2].to_degrees(), sun_elevation_deg: f[3].to_degrees(), ..Default::default() };
            let i = ren.render_supersampled(&gpu, &cam, px, px, 3, &s)?;
            for (x, y, p) in i.enumerate_pixels() {
                let q = sheet.get_pixel_mut(col as u32 * px + x, row as u32 * px + y);
                for k in 0..3 {
                    q[k] = (p[k] as f32 + q[k] as f32 * (1.0 - p[3] as f32 / 255.0)) as u8;
                }
            }
        }
    }
    sheet.save(&v[0])?;
    Ok(())
}
