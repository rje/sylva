//! Quick look at one plant's detail levels: `-- species [summer|winter|...]`. Gate 6 is the real check.
use sylva_core::Season;
use sylva_mesh::MeshOptions;
use sylva_render::{SylvaRenderer, lodcheck::{View, match_views}};

fn main() -> anyhow::Result<()> {
    let id = std::env::args().nth(1).expect("species");
    let r = sylva_species::load_builtin(&id)?;
    let season = match std::env::args().nth(2).as_deref() {
        Some("spring") => Season::Spring,
        Some("summer") => Season::Summer,
        Some("autumn") => Season::Autumn,
        Some("winter") => Season::Winter,
        _ => r.season,
    };
    let t = std::time::Instant::now();
    let a = sylva_verify::generate_as(&r, r.default_seed, season, MeshOptions::hero_with_tex(512));
    let made = t.elapsed();
    // (camera, sun): sun behind the camera, to the side, and against the light.
    let views = [(0.35, 0.10, 0.73, 0.77), (3.55, 0.06, 4.92, 0.26), (0.35, 0.10, 4.92, 0.26), (1.75, 0.22, 3.87, 0.77), (2.60, 1.15, 5.97, 1.22)]
        .map(|(azimuth, elevation, sun_azimuth, sun_elevation)| View { azimuth, elevation, sun_azimuth, sun_elevation });
    let found = match_views(&SylvaRenderer::new_headless()?, &a, &views)?;
    println!("{id} {season:?}: built in {:.1} s", made.as_secs_f32());
    let levels = &a.lods.as_ref().unwrap().levels;
    for name in ["LOD0", "LOD1", "LOD2", "LOD3", "IMPOSTOR"] {
        let m: Vec<_> = found.iter().filter(|f| f.representation == name).collect();
        let list = |f: &dyn Fn(&sylva_render::lodcheck::ViewMatch) -> f32| m.iter().map(|x| format!("{:5.2}", f(x))).collect::<Vec<_>>().join(" ");
        let tris = levels.iter().find(|l| l.name == name).map_or(2, |l| l.mesh.triangle_count());
        println!("{name:<9}{tris:>7} tris | cover {} | bright {} | colour {} | overlap {} | layers {}", list(&|x| x.result.coverage()), list(&|x| x.result.brightness()), list(&|x| x.result.color_delta()), list(&|x| x.result.overlap()), list(&|x| x.layers));
    }
    Ok(())
}
