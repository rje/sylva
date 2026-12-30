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
        let recipe = if name.ends_with(".toml") { sylva_core::SpeciesRecipe::from_toml(&std::fs::read_to_string(name)?)? } else { sylva_species::load_builtin(name)? };
        let t0 = std::time::Instant::now();
        let t = sylva_mesh::textures::bake_textures(&recipe, Season::Summer, 1, res);
        println!("{name}: {:.2} s", t0.elapsed().as_secs_f32());
        // With LEAF set, the picture of a leaf in place of the bark.
        let t = if std::env::var_os("LEAF").is_some() {
            let through = t.leaf_sss.data.iter().step_by(4).map(|v| *v as f32 / 255.0).sum::<f32>() / (t.leaf_sss.data.len() / 4) as f32;
            println!("  through {through:.3}");
            sylva_core::TextureSet { bark_albedo: t.leaf_albedo.clone(), bark_normal: t.leaf_normal.clone(), bark_orm: t.leaf_orm.clone(), ..t }
        } else {
            t
        };
        // What two barks can be compared by: colour, its spread, how steep and rough it is, and how much sky it sees.
        let (n, lin) = ((res * res) as f32, |v: u8| (v as f32 / 255.0).powf(2.2));
        let of = |b: &sylva_core::ImageBuf, c: usize| b.data.iter().skip(c).step_by(4).map(|v| lin(*v)).sum::<f32>() / n;
        let flat = |b: &sylva_core::ImageBuf, c: usize| b.data.iter().skip(c).step_by(4).map(|v| *v as f32 / 255.0).sum::<f32>() / n;
        let colour: [f32; 3] = std::array::from_fn(|c| of(&t.bark_albedo, c));
        let grey = |p: &[u8]| (lin(p[0]) + lin(p[1]) + lin(p[2])) / 3.0;
        let mean = colour.iter().sum::<f32>() / 3.0;
        let spread = (t.bark_albedo.data.chunks_exact(4).map(|p| (grey(p) - mean).powi(2)).sum::<f32>() / n).sqrt() / mean;
        let tilt = t.bark_normal.data.chunks_exact(4).map(|p| ((p[0] as f32 / 127.5 - 1.0).powi(2) + (p[1] as f32 / 127.5 - 1.0).powi(2)).sqrt()).sum::<f32>() / n;
        println!("  colour {:.3} {:.3} {:.3} spread {spread:.2} tilt {tilt:.3} rough {:.2} open {:.2}", colour[0], colour[1], colour[2], flat(&t.bark_orm, 1), flat(&t.bark_orm, 0));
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
