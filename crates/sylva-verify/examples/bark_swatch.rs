//! One square metre of bark in raking light: `bark_swatch out.png resolution species…`
use glam::Vec3;
use sylva_core::Season;

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let res: u32 = args[1].parse()?;
    let names = &args[2..];
    let mut out = image::RgbImage::new(res * names.len() as u32, res);
    let sun = Vec3::new(-0.62, 0.45, 0.64).normalize();
    for (k, name) in names.iter().enumerate() {
        let recipe = sylva_species::load_builtin(name)?;
        let t = sylva_mesh::textures::bake_textures(&recipe, Season::Summer, 1, res);
        for y in 0..res {
            for x in 0..res {
                let i = ((y * res + x) * 4) as usize;
                let n = Vec3::from_array(std::array::from_fn(|c| t.bark_normal.data[i + c] as f32 / 127.5 - 1.0));
                let ao = t.bark_orm.data[i] as f32 / 255.0;
                let light = n.dot(sun).max(0.0) * 3.2 * ao.sqrt() + 0.55 * ao;
                let px = std::array::from_fn(|c| {
                    let a = (t.bark_albedo.data[i + c] as f32 / 255.0).powf(2.2);
                    ((a * light).min(1.0).powf(1.0 / 2.2) * 255.0) as u8
                });
                out.put_pixel(x + k as u32 * res, y, image::Rgb(px));
            }
        }
    }
    out.save(&args[0])?;
    Ok(())
}
