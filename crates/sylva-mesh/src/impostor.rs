//! Hemi-octahedral impostor bake (8x8 views) from the same geometry and materials the LODs use.
//!
//! * albedo is unlit; occlusion lives only in `impostor_orm.r`
//! * normals are exported in object space (`impostor_normal_os`) and view space (`impostor_normal`)
//! * `impostor_sun` holds how much of the sun reaches each texel, as a linear function of the sun's direction
//! * depth is linear across the bounding sphere, for parallax correction between views

use crate::cards::{leaf_ref, CardAtlas, SourceTextures, CARD_ALPHA_CUTOFF};
use crate::light;
use crate::shadow::{Caster, Shadows};
use crate::regions::{self, Glows};
use crate::raster::{dilate_tile, linear_to_srgb_u8, pack_normal_u8, plant_coverage, unorm_u8, BakeMaterial, GBuffer, GSample, MipTex, OrthoView, Resolved};
use glam::{Mat4, Vec2, Vec3, Vec4};
use rayon::prelude::*;
use sylva_core::{CrownField, GeneratedAsset, PrototypeMesh, ImageBuf, ImpostorMeta, MeshData, Season, SpeciesRecipe};

pub const GRID: usize = 8;

pub struct ImpostorSet {
    pub mesh: MeshData,
    pub albedo: ImageBuf,
    pub normal: ImageBuf,
    pub normal_os: ImageBuf,
    pub depth: ImageBuf,
    pub orm: ImageBuf,
    pub sss: ImageBuf,
    pub sun: ImageBuf,
    pub spring: Option<ImageBuf>,
    pub autumn: Option<ImageBuf>,
    pub winter: Option<WinterSet>,
    pub meta: ImpostorMeta,
}

pub struct WinterSet {
    pub albedo: ImageBuf,
    pub normal: ImageBuf,
    pub depth: ImageBuf,
    pub orm: ImageBuf,
    pub sun: ImageBuf,
}

/// View frame of one atlas cell: (right, up, towards camera). Row 0 is the top image row (`v = +1`).
pub fn cell_frame(col: usize, row: usize) -> (Vec3, Vec3, Vec3) {
    let d = (GRID - 1) as f32;
    let u = -1.0 + 2.0 * col as f32 / d;
    let v = 1.0 - 2.0 * row as f32 / d;
    let (x, z) = (0.5 * (u + v), 0.5 * (u - v));
    let fwd = Vec3::new(x, (1.0 - x.abs() - z.abs()).max(0.0), z).normalize_or(Vec3::Y);
    let right = if fwd.y > 0.999 { Vec3::X } else { Vec3::Y.cross(fwd).normalize_or(Vec3::X) };
    (right, fwd.cross(right).normalize_or(Vec3::Y), fwd)
}

pub struct Bounds {
    min_y: f32,
    max_y: f32,
    pub center: Vec3,
    pub radius: f32,
    radius_xz: f32,
}

pub fn measure_bounds(asset: &GeneratedAsset) -> Bounds {
    let mut pts: Vec<Vec3> = asset.skeleton_mesh.positions.iter().copied().filter(|p| p.is_finite()).collect();
    let org = &asset.graph.organs;
    for oi in 0..org.len() {
        let Some(p) = asset.prototypes.get(org.proto_id[oi].0 as usize) else { continue };
        let xf = org.matrix(oi);
        for m in [&p.foliage, &p.accent] {
            // Exact for small plants, dense sampling for large canopies.
            let step = if org.len() <= 64 { 1 } else { (m.positions.len() / 48).max(1) };
            pts.extend(m.positions.iter().step_by(step).map(|&q| xf.transform_point3(q)));
        }
    }
    let (mut lo, mut hi) = (asset.graph.bounds_min, asset.graph.bounds_max);
    if !pts.is_empty() {
        lo = pts.iter().copied().fold(Vec3::splat(f32::INFINITY), Vec3::min);
        hi = pts.iter().copied().fold(Vec3::splat(f32::NEG_INFINITY), Vec3::max);
    }
    let min_y = lo.y.max(-0.08);
    let max_y = hi.y.max(min_y + 0.02);
    // Centre on the plant, not the origin, so leaning or spreading plants do not waste atlas texels.
    let center = Vec3::new((lo.x + hi.x) * 0.5, (min_y + max_y) * 0.5, (lo.z + hi.z) * 0.5);
    let mut r2 = 0.0f32;
    let mut rxz2 = 0.0f32;
    for p in &pts {
        let d = Vec3::new(p.x, p.y.max(min_y), p.z) - center;
        r2 = r2.max(d.length_squared());
        rxz2 = rxz2.max(d.x * d.x + d.z * d.z);
    }
    let radius = r2.sqrt().max((max_y - min_y) * 0.5).max(0.02) * 1.02;
    Bounds { min_y, max_y, center, radius, radius_xz: rxz2.sqrt().max(0.02) }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn bake_impostor(
    asset: &GeneratedAsset,
    // Its parts as seen from afar.
    parts: &[PrototypeMesh],
    recipe: Option<&SpeciesRecipe>,
    src: &SourceTextures,
    cards: Option<(&MeshData, &CardAtlas)>,
    b: Bounds,
    // Light from the plant itself, one colour for each of `light::LOOKS`.
    shine: &[Vec3],
    // The same region by region.
    (glows, plant): (&Glows, &light::Texels),
) -> ImpostorSet {
    let crown = CrownField::measure(asset);
    let size: usize = match asset.textures.bark_albedo.width {
        0..=128 => 512,
        129..=512 => 1024,
        _ if b.max_y - b.min_y < 1.0 => 1024,
        513..=2048 => 2048,
        _ => 4096,
    };
    let cell = size / GRID;
    let ss = if cell <= 128 { 3 } else { 2 };

    let (bark, leaf, accent) = (src.bark(asset), src.leaf(asset), src.accent());
    let card_tex = cards.map(|(m, a)| {
        (m.split_by_material(1), [MipTex::colour(&a.albedo), MipTex::new(&a.normal), MipTex::new(&a.orm), MipTex::new(&a.sss)])
    });
    let org = &asset.graph.organs;
    let body = crate::lod::firm_body(asset);

    let stage = light::Stage { center: b.center, radius: b.radius, all_body: false };
    let raster = |k: usize, winter: bool| -> GBuffer {
        let (right, up, fwd) = cell_frame(k % GRID, k / GRID);
        let view = OrthoView { center: b.center, right, up, fwd, half: Vec2::splat(b.radius) };
        // No extra crevice shading: the LODs do not have it, and an impostor must not turn darker than they are.
        let mut gb = GBuffer::new(cell, cell, ss, view);
        // The sky was measured with the leaves on, so it says nothing about the bare tree.
        gb.sky = (!winter).then_some(Vec4::W);
        gb.draw_body(&body, None, [&bark, &accent]);
        if winter {
            stage.draw_plant(asset, parts, cell * ss, [&bark, &leaf, &accent], false)(&mut gb);
        } else if let Some((mesh, [a, n, o, t])) = &card_tex {
            let mat = BakeMaterial {
                albedo: Some(a),
                normal: Some(n),
                orm: Some(o),
                sss: Some(t),
                tint_ref: leaf_ref(asset),
                tint_range: (0.2, 4.2),
                alpha_cut: CARD_ALPHA_CUTOFF,
                is_foliage: true,
                through: 0.0,
                two_sided: true,
                default_rough: asset.leaf_roughness,
            };
            gb.draw(mesh, None, Mat4::IDENTITY, Vec3::ONE, &mat);
        } else {
            stage.draw_plant(asset, parts, cell * ss, [&bark, &leaf, &accent], true)(&mut gb);
        }
        gb
    };
    let render = |winter: bool| -> (Vec<_>, Vec<Seen>) {
        (0..GRID * GRID)
            .into_par_iter()
            .map(|k| {
                let gb = raster(k, winter);
                (gb.resolve(), points(&gb))
            })
            .unzip()
    };

    let (mut summer, seen) = render(false);
    // What was drawn also casts the shadows.
    let every_sun: Vec<Vec3> = suns().into_iter().chain(light::SCREEN.iter().flat_map(|(_, suns)| suns.map(light::sun_dir))).collect();
    let dark = Shadows::new(b.center, b.radius, &every_sun, &match &card_tex {
        Some((mesh, tex)) => vec![Caster::solid(&asset.skeleton_mesh), Caster::cut_out(mesh, &tex[0], CARD_ALPHA_CUTOFF)],
        None => Caster::plant(asset, parts, true),
    });
    let mut sun = sun_reach(&summer, cell, &b, &dark);
    // The plant itself, every twig in full, seen from `dir`.
    let covers = |dir: Vec3, winter: bool| plant_coverage(asset, parts, b.center, b.radius, dir, 384, !winter);
    let alpha = solve_alpha(&summer, cell, &b, &|d| covers(d, false));
    let gain = light_gain(shine, &summer, &sun, cell, &b, crown);
    fit_regions(glows, &mut summer, &sun, cell, &light::Stage { center: b.center, ..stage }, [0.0, asset.graph.height().max(0.1)], gain);
    fit_tiles(&mut summer, &mut sun, &seen, cell, &b, gain, plant, &dark);
    let maps = write_maps(asset, &summer, &sun, size, cell, &b, gain, &alpha);

    let seasonal = recipe.filter(|r| r.state == sylva_core::PlantState::Living && r.foliage.deciduous && !asset.prototypes.is_empty() && !org.is_empty());
    let recolour = |to: Season| {
        seasonal.map(|r| {
            let mul = r.foliage.season_multiplier(asset.season, to);
            write_albedo(asset, &summer, size, cell, &alpha, mul, gain.0)
        })
    };
    let (spring, autumn) = (recolour(Season::Spring), recolour(Season::Autumn));
    let winter = seasonal.filter(|_| card_tex.is_some()).map(|_| {
        let (bare, _) = render(true);
        let sun = sun_reach(&bare, cell, &b, &Shadows::new(b.center, b.radius, &suns(), &Caster::plant(asset, parts, false)));
        let alpha = solve_alpha(&bare, cell, &b, &|d| covers(d, true));
        let gain = light_gain(&stage.plant(asset, parts, &stage.shade(&Caster::plant(asset, parts, false)), [&bark, &leaf, &accent], false), &bare, &sun, cell, &b, crown);
        let w = write_maps(asset, &bare, &sun, size, cell, &b, gain, &alpha);
        (WinterSet { albedo: w.albedo, normal: w.normal, depth: w.depth, orm: w.orm, sun: w.sun }, gain.2)
    });

    let mut dirs = Vec::new();
    let mut angles = Vec::new();
    for k in 0..GRID * GRID {
        let f = cell_frame(k % GRID, k / GRID).2;
        dirs.push([f.x, f.y, f.z]);
        angles.push([f.z.atan2(f.x).to_degrees(), f.y.clamp(0.0, 1.0).asin().to_degrees()]);
    }
    let c = crown.unwrap_or_default();
    let meta = ImpostorMeta {
        projection: "hemi_octahedral".into(),
        grid_size: GRID as u32,
        atlas_width: size as u32,
        atlas_height: size as u32,
        radius_m: b.radius,
        height_m: b.max_y - b.min_y,
        center_y_m: b.center.y,
        center_m: b.center.to_array(),
        bounds_min_y_m: b.min_y,
        half_extent_m: b.radius,
        cell_pad_fraction: 0.0,
        alpha_cutoff: CARD_ALPHA_CUTOFF,
        sun_range: SUN_RANGE,
        max_level: sylva_core::IMPOSTOR_LEVEL_MAX,
        depth_shadow: gain.2,
        depth_shadow_winter: winter.as_ref().map_or(gain.2, |w| w.1),
        crown: c,
        normal_space: "view_tangent_opengl_y_up; impostor_normal_os.png is object-space and holds the plain average of the surfaces under each texel: do not normalise it for diffuse light, its length is how far they agree. Sunlight reaching a texel = saturate(sun.a + dot(sun.rgb, direction to the sun)) with impostor_sun.png decoded as 4x-2 in all four channels. Mix that by depth_shadow (depth_shadow_winter for the winter maps) with a test of the depth map: in the three tiles nearest the sun, is a surface in front of this point?".into(),
        albedo_lighting: "unlit; ambient occlusion only in impostor_orm.r".into(),
        octahedral_mapping: "OpenUSD bottom-up st.y (row 0 = st.y = 1.0); st.x = col / (grid_size - 1), st.y = 1.0 - row / (grid_size - 1); u=2*st.x-1, v=2*st.y-1; x=0.5*(u+v), z=0.5*(u-v), y=1-|x|-|z|; dir=normalize(x,y,z)".into(),
        tile_angles_deg: angles,
        tile_view_dirs: dirs,
    };
    ImpostorSet {
        mesh: static_cross(asset, &b),
        albedo: maps.albedo,
        normal: maps.normal,
        normal_os: maps.normal_os,
        depth: maps.depth,
        orm: maps.orm,
        sss: maps.sss,
        sun: maps.sun,
        spring,
        autumn,
        winter: winter.map(|w| w.0),
        meta,
    }
}

/// The sun map stores -2..2: a stem under a cap is lit by a low sun and dark under one only a little higher, which takes a
/// steep slope.
use sylva_core::SUN_RANGE;

/// Share of the sun that reaches a texel: `w + xyz · direction to the sun`, clamped to 0..1.
fn reach(s: Vec4, sun: Vec3) -> f32 {
    (s.w + s.truncate().dot(sun)).clamp(0.0, 1.0)
}

/// An impostor is drawn about this many pixels tall.
const SHOWN: usize = 64;

/// The suns that the baked views are fitted to: half of their own directions.
pub(crate) fn suns() -> Vec<Vec3> {
    (0..GRID * GRID).filter(|k| (k % GRID + k / GRID).is_multiple_of(2)).map(|k| cell_frame(k % GRID, k / GRID).2).collect()
}

/// What a baked view shows: pixel, place and surface.
type Seen = Vec<(u32, Vec3, GSample)>;

/// Some of the points a view sees, relative to the plant's centre, each with its pixel at the size an impostor is drawn at.
fn points(gb: &GBuffer) -> Seen {
    const WIDE: usize = 4 * SHOWN;
    let (step, v) = ((gb.w / WIDE).max(1), &gb.view);
    let at = |i: usize| ((i as f32 + 0.5) / gb.w as f32 * 2.0 - 1.0) * v.half.x;
    (0..gb.w * gb.h)
        .filter(|i| (i % gb.w).is_multiple_of(step) && (i / gb.w).is_multiple_of(step))
        .filter_map(|i| Some(gb.px[i]).filter(|p| p.z.is_finite()).map(|p| ((i / gb.w * SHOWN / gb.h * SHOWN + i % gb.w * SHOWN / gb.w) as u32, v.right * at(i % gb.w) - v.up * at(i / gb.w) + v.fwd * p.z, p)))
        .collect()
}

/// Gives each baked view the light of what it was drawn from, under every sun. The sun map of a texel is a straight line, and the
/// texels of a whole view tend to miss in the same way: too dark under a high sun, or too bright seen from above. So each view gets
/// a brightness and one more such line for all its texels, fitted together to what a screen shows: an impostor has less contrast than
/// the plant, and with the same light it would look brighter.
#[allow(clippy::too_many_arguments)]
fn fit_tiles(tiles: &mut [Vec<Option<Resolved>>], reaches: &mut [Vec<Vec4>], seen: &[Seen], cell: usize, b: &Bounds, gain: (Vec3, f32, f32), plant: &light::Texels, dark: &Shadows) {
    let (step, suns) = ((cell / SHOWN).max(1), suns());
    let sw = cell / step;
    let small: Vec<_> = tiles.par_iter().map(|t| shrink(t, cell, step)).collect();
    // What a screen shows of what a view was drawn from.
    let shows = |k: usize, under: std::ops::Range<usize>| -> Vec<f32> {
        let view = cell_frame(k % GRID, k / GRID).2;
        let mut pixels = vec![[(0.0f32, 0.0f32); 2]; SHOWN * SHOWN * under.len()];
        // Sun by sun over a few rows at a time: points side by side ask for places side by side in a map.
        for (block, points) in seen[k].chunks(1024).enumerate() {
            let look = |p: &GSample| light::Seen::new(&light::Lit { albedo: p.albedo, normal: p.normal, ao: p.ao, rough: p.rough, sss: p.sss, foliage: p.foliage, sun: 1.0, sky: p.sky }, view);
            let looks: Vec<_> = points.iter().map(|(_, _, p)| look(p)).collect();
            for (pixels, s) in pixels.chunks_exact_mut(SHOWN * SHOWN).zip(under.clone()) {
                for (j, ((i, q, p), look)) in points.iter().zip(&looks).enumerate() {
                    let sent = look.under(dark.sun(s), dark.on(s, *q + b.center, p.surface));
                    let to = &mut pixels[*i as usize][(block * 1024 + j) % 2];
                    *to = (to.0 + light::luma(sent.total()), to.1 + 1.0);
                }
            }
        }
        // A pixel shows the mean of many more points than are looked at here.
        pixels.chunks_exact(SHOWN * SHOWN).map(|p| p.iter().map(|p| light::mean_shown(*p)).sum::<f32>() / seen[k].len().max(1) as f32).collect()
    };
    // The views are drawn from cards, which are not quite as bright as the plant: too bright from the side under a high sun, and too dark
    // from above. By how much is known for a few heights of the eye and of the sun, and runs on evenly between them.
    let real = plant.shown(SHOWN, Vec2::X, true);
    let first = suns.len();
    let known = light::SCREEN.iter().enumerate().flat_map(|(i, &((col, row), own))| {
        let shows = shows(row * GRID + col, first + 2 * i..first + 2 * i + 2);
        own.into_iter().zip(shows).map(move |(s, shows)| (cell_frame(col, row).2.y, light::sun_dir(s), shows))
    });
    let terms = |eye: f32, sun: f32| [1.0, eye, sun, eye * sun];
    let mut a = [[0.0f32; 5]; 4];
    (0..4).for_each(|i| a[i][i] = [1e-3, 0.03, 0.03, 0.03][i]);
    for ((eye, sun, shows), real) in known.zip(&real) {
        let (t, more) = (terms(eye, sun.y), (real / shows.max(1e-3)).clamp(0.7, 1.4) - 1.0);
        (0..4).for_each(|i| (0..4).for_each(|j| a[i][j] += t[i] * t[j]));
        (0..4).for_each(|i| a[i][4] += t[i] * more);
    }
    let by = regions::eliminate(a);
    let brighter = |eye: f32, sun: f32| (1.0 + terms(eye, sun).iter().zip(by).map(|(t, b)| t * b).sum::<f32>()).clamp(0.75, 1.35);
    tiles.par_iter_mut().zip(reaches).enumerate().for_each(|(k, (tile, reached))| {
        let (right, up, view) = cell_frame(k % GRID, k / GRID);
        let want: Vec<f32> = suns.iter().zip(shows(k, 0..suns.len())).map(|(sun, shows)| brighter(view.y, sun.y) * shows).collect();
        // For each texel its share, its sun map, and what it sends under each sun: body and gloss without the sun, and what the sun adds.
        let mut texels = Vec::new();
        for (i, p) in small[k].iter().enumerate() {
            let Some(p) = p else { continue };
            let (mut s, mut c) = (Vec4::ZERO, 0.0);
            for j in 0..step * step {
                let t = (i / sw * step + j / step) * cell + i % sw * step + j % step;
                if let Some(p) = &tile[t] {
                    s += reached[t] * p.coverage;
                    c += p.coverage;
                }
            }
            let at = |i: usize| ((i as f32 + 0.5) / sw as f32 * 2.0 - 1.0) * b.radius;
            let (here, mask) = (right * at(i % sw) - up * at(i / sw) + view * p.z, p.sss * p.thin);
            let look = light::Seen::new(
                &light::Lit {
                    albedo: p.albedo * gain.0, normal: p.normal * p.coherence, ao: p.ao, rough: p.rough, sss: (mask * gain.1).min(1.0),
                    foliage: if mask > 0.25 { 1.0 } else { 0.0 }, sun: 1.0, sky: [1.0; 2],
                },
                view,
            );
            let sent = |sun: Vec3, lit: f32| {
                let s = look.under(sun, lit);
                (light::luma(s.reflected + s.through), light::luma(s.shine))
            };
            let dark = sent(Vec3::Y, 0.0);
            let lit: Vec<(f32, f32, f32)> = suns
                .iter()
                .map(|&sun| {
                    let (b1, s1) = sent(sun, 1.0);
                    let sharp = if gain.2 > 0.0 { depth_reach(&small, sw, b.radius, here, p.normal, sun) } else { 0.0 };
                    (b1 - dark.0, s1 - dark.1, sharp)
                })
                .collect();
            texels.push((p.coverage, s / c.max(1e-6), dark, lit));
        }
        let cover: f32 = texels.iter().map(|t| t.0).sum();
        if cover < 1.0 || seen[k].is_empty() {
            return;
        }
        let (mut bright, mut more) = (1.0f32, Vec4::ZERO);
        for _ in 0..4 {
            let mut a = [[0.0f32; 6]; 5];
            // Held back, so that they only move for a clear gain.
            const HOLD: f32 = 0.3;
            for (i, moved) in [bright - 1.0, more.x, more.y, more.z, more.w].into_iter().enumerate() {
                a[i][i] = HOLD;
                a[i][5] = -HOLD * moved;
            }
            for (j, &sun) in suns.iter().enumerate() {
                let (mut got, mut own, mut slope) = (0.0f32, 0.0f32, 0.0f32);
                for (c, s, dark, lit) in &texels {
                    let (b1, s1, sharp) = lit[j];
                    let line = (s.w + more.w) + (s.truncate() + more.truncate()).dot(sun);
                    let sun_in = line.clamp(0.0, 1.0) * (1.0 - gain.2) + sharp * gain.2;
                    let body = dark.0 + b1 * sun_in;
                    let (shows, rise) = light::shown(body * bright + dark.1 + s1 * sun_in);
                    got += c * shows;
                    let c = c * rise;
                    own += c * body;
                    if (0.0..=1.0).contains(&line) {
                        slope += c * (b1 * bright + s1) * (1.0 - gain.2);
                    }
                }
                let k = 1.0 / (want[j] * cover).max(1e-6);
                let row = [own * k, slope * k * sun.x, slope * k * sun.y, slope * k * sun.z, slope * k, 1.0 - got * k];
                for m in 0..5 {
                    for n in 0..6 {
                        a[m][n] += row[m] * row[n];
                    }
                }
            }
            let x = regions::eliminate(a);
            bright = (bright + x[0]).clamp(0.6, 1.6);
            more = (more + Vec4::new(x[1], x[2], x[3], x[4])).clamp(Vec4::splat(-0.5), Vec4::splat(0.5));
        }
        tile.iter_mut().flatten().for_each(|p| p.albedo *= bright);
        reached.iter_mut().for_each(|s| *s += more);
    });
}

/// Fits [`reach`] to the shadows of [`suns`], which come first in `dark`.
///
/// A leaf on the south side of a crown is lit from the south and dark from the north; a straight line holds that, survives mip-mapping, and
/// unlike a shadow lookup cannot land on the wrong leaf. Four texels side by side share a line, so that each sun is asked at one of four places.
fn sun_reach(tiles: &[Vec<Option<Resolved>>], cell: usize, b: &Bounds, dark: &Shadows) -> Vec<Vec<Vec4>> {
    let suns: Vec<Vec4> = suns().iter().map(|s| s.extend(1.0)).collect();
    let square = |a: Vec4| Mat4::from_cols(a * a.x, a * a.y, a * a.z, a);
    type Place = (Vec3, Vec3, f32);
    // Places, mean directions and leafiness of four texels side by side, as many as show something.
    let gather = |k: usize, tile: &[Option<Resolved>], four: [usize; 4]| -> ([Place; 4], usize) {
        let (right, up, view) = cell_frame(k % GRID, k / GRID);
        let at = |i: usize| ((i as f32 + 0.5) / cell as f32 * 2.0 - 1.0) * b.radius;
        let mut seen = [(Vec3::ZERO, Vec3::ZERO, 0.0f32); 4];
        let mut n = 0;
        for (i, t) in four.into_iter().filter_map(|i| Some((i, tile[i].as_ref()?))) {
            seen[n] = (b.center + right * at(i % cell) - up * at(i / cell) + view * t.z, t.normal * t.coherence, t.foliage);
            n += 1;
        }
        (seen, n)
    };
    // `lit` has a bit for each sun that reaches them.
    let fit = |seen: &[Place], lit: u32| -> Vec4 {
        let n = seen.len();
        let mean = seen.iter().map(|s| s.1).sum::<Vec3>() / n as f32;
        let looks: [(f32, bool); GRID * GRID / 2] = std::array::from_fn(|j| (light::mean_sun(mean, suns[j].truncate()) + 0.1 * seen[j % n].2 + 0.02, lit >> j & 1 == 1));
        let lit = looks.iter().filter(|l| l.1).count();
        if lit == 0 || lit == looks.len() {
            return Vec4::W * f32::from(u8::from(lit > 0));
        }
        let mut line = Vec4::splat(f32::NAN);
        for _ in 0..4 {
            let (mut a, mut rhs) = (Mat4::ZERO, Vec4::ZERO);
            for (s, (weight, lit)) in suns.iter().zip(&looks) {
                // The result is clamped, so overshooting on the right side is no error.
                let now = line.dot(*s);
                if *lit && now > 1.0 || !*lit && now < 0.0 {
                    continue;
                }
                a += square(*s) * *weight;
                rhs += if *lit { *s * *weight } else { Vec4::ZERO };
            }
            if a.w_axis.w <= 1e-6 {
                break;
            }
            let soften = 0.03 * a.w_axis.w;
            a += Mat4::from_diagonal(Vec4::new(soften, soften, soften, 1e-4));
            line = a.inverse() * rhs;
        }
        // Shrinking all four together keeps the line between light and shade where it is.
        let steep = (line.abs().max_element() / SUN_RANGE).max(1.0);
        (line - Vec4::W * 0.5) / steep + Vec4::W * 0.5
    };
    let half = cell / 2;
    tiles
        .par_iter()
        .enumerate()
        .map(|(k, tile)| {
            let view = cell_frame(k % GRID, k / GRID).2;
            let mut lines = vec![Vec4::W; half * half];
            for (row, lines) in lines.chunks_mut(half).enumerate() {
                let fours = (0..half).map(|x| {
                    let first = row * 2 * cell + x * 2;
                    gather(k, tile, [first, first + 1, first + cell + 1, first + cell])
                });
                let fours: Vec<_> = fours.zip(lines).filter(|((_, n), _)| *n > 0).collect();
                let mut lit = vec![0u32; fours.len()];
                // Sun by sun: places side by side are near each other in its map.
                for j in 0..suns.len() {
                    for (((seen, n), _), lit) in fours.iter().zip(&mut lit) {
                        let (p, normal, _) = seen[j % n];
                        *lit |= u32::from(dark.on(j, p, normal.normalize_or(view)) > 0.5) << j;
                    }
                }
                fours.into_iter().zip(lit).for_each(|(((seen, n), line), lit)| *line = fit(&seen[..n], lit));
            }
            (0..cell * cell).map(|i| if tile[i].is_some() { lines[i / cell / 2 * half + i % cell / 2] } else { Vec4::W }).collect()
        })
        .collect()
}

/// Share of the sun that reaches a point seen in an impostor, as `imp_shadow` in the runtime shader finds it: is anything in
/// front of the point in the three baked views nearest the sun? `p` is relative to the plant's centre.
fn depth_reach(tiles: &[Vec<Option<Resolved>>], w: usize, r: f32, p: Vec3, n: Vec3, sun: Vec3) -> f32 {
    let (gx, gy) = grid_of(sun);
    let (bx, by) = (gx.floor().min(GRID as f32 - 2.0), gy.floor().min(GRID as f32 - 2.0));
    let (fx, fy) = (gx - bx, gy - by);
    let (bx, by) = (bx as usize, by as usize);
    let middle = if fx > fy { (bx + 1, by) } else { (bx, by + 1) };
    let texel = 2.0 * r / w as f32;
    let q = p + n * (1.5 * texel * n.dot(sun).signum());
    [((bx, by), (1.0 - fx).min(1.0 - fy)), (middle, (fx - fy).abs()), ((bx + 1, by + 1), fx.min(fy))]
        .into_iter()
        .map(|((c, row), weight)| {
            let (right, up, fwd) = cell_frame(c, row);
            let at = |v: f32| (((v / r * 0.5 + 0.5) * w as f32).max(0.0) as usize).min(w - 1);
            let front = tiles[row * GRID + c][at(-q.dot(up)) * w + at(q.dot(right))].filter(|t| t.coverage > 0.45);
            let dark = front.map_or(0.0, |t| {
                let x = (((t.z - q.dot(fwd)) / texel - 1.0) / 3.0).clamp(0.0, 1.0);
                x * x * (3.0 - 2.0 * x)
            });
            weight * (1.0 - dark)
        })
        .sum()
}

/// Where a direction falls on the grid of baked views; the inverse of [`cell_frame`].
fn grid_of(dir: Vec3) -> (f32, f32) {
    let sum = (dir.x.abs() + dir.y.max(0.0) + dir.z.abs()).max(1e-5);
    let (x, z) = (dir.x / sum, dir.z / sum);
    let d = (GRID - 1) as f32;
    (((x + z) * 0.5 + 0.5).clamp(0.0, 1.0) * d, (0.5 - (x - z) * 0.5).clamp(0.0, 1.0) * d)
}

/// Albedo gain, transmission relative to it, and the share of depth-map shading that make the lit impostor match the plant:
/// `want`, one colour for each of [`light::LOOKS`].
fn light_gain(want: &[Vec3], tiles: &[Vec<Option<Resolved>>], reaches: &[Vec<Vec4>], cell: usize, b: &Bounds, crown: Option<CrownField>) -> (Vec3, f32, f32) {
    // Judge the mip an impostor is really drawn with (about 128 px tall): normals average out further.
    let step = (cell / 128).max(1);
    let sw = cell / step;
    let small: Vec<_> = tiles.par_iter().map(|t| shrink(t, cell, step)).collect();
    // Shaded by the sun map, then by the depth map.
    let got: Vec<[light::Sent; 2]> = light::LOOKS
        .par_iter()
        .map(|&(v, s)| {
            let (vc, vr) = light::VIEWS[v];
            let ((right, up, view), sun) = (cell_frame(vc, vr), light::sun_dir(s));
            let (tile, reached) = (&tiles[vr * GRID + vc], &reaches[vr * GRID + vc]);
            let reach_at = |i: usize| {
                let (mut s, mut c) = (Vec4::ZERO, 0.0);
                for j in 0..step * step {
                    let t = (i / sw * step + j / step) * cell + i % sw * step + j % step;
                    if let Some(p) = &tile[t] {
                        s += reached[t] * p.coverage;
                        c += p.coverage;
                    }
                }
                reach(s / c.max(1e-6), sun)
            };
            let (mut got, mut m) = ([light::Sent::default(); 2], 0.0f32);
            for (i, p) in small[vr * GRID + vc].iter().enumerate() {
                let Some(p) = p else { continue };
                // The shader takes a texel for leaf or for wood by its transmission.
                let at = |i: usize| ((i as f32 + 0.5) / sw as f32 * 2.0 - 1.0) * b.radius;
                let here = right * at(i % sw) - up * at(i / sw) + view * p.z;
                let mask = p.sss * p.thin;
                let s = light::Lit {
                    albedo: p.albedo, normal: p.normal * p.coherence, ao: p.ao, rough: p.rough, sss: mask,
                    foliage: if mask > 0.25 { 1.0 } else { 0.0 }, sun: 1.0, sky: [1.0; 2],
                };
                let look = light::Seen::new(&s, view);
                for (got, reached) in got.iter_mut().zip([reach_at(i), depth_reach(&small, sw, b.radius, here, p.normal, sun)]) {
                    got.add(&look.under(sun, reached), p.coverage);
                }
                m += p.coverage;
            }
            got.map(|g| {
                let mut mean = light::Sent::default();
                mean.add(&g, 1.0 / m.max(1e-3));
                mean
            })
        })
        .collect();
    let bright: Vec<f32> = want.iter().map(|w| light::luma(*w)).collect();
    // The runtime blends the points three views hit. In loose foliage that is no real surface, so its depth says nothing.
    let most = light::headroom(small.iter().flatten().flatten().map(|p| p.sss * p.thin)).min(1.8);
    let shares: &[f32] = if crown.is_some() { &[0.0] } else { &[0.0, 0.5, 1.0] };
    shares
        .iter()
        .map(|&share| {
            let got: Vec<light::Sent> = got
                .iter()
                .map(|[smooth, sharp]| {
                    let mut g = light::Sent::default();
                    g.add(smooth, 1.0 - share);
                    g.add(sharp, share);
                    g
                })
                .collect();
            let lumas: Vec<Vec3> = got.iter().map(light::Sent::lumas).collect();
            let (k, through) = light::solve_light(&bright, &lumas, (0.6, most));
            let miss: f32 = bright.iter().zip(&lumas).map(|(w, g)| ((k * (g.x + through * g.y) + g.z) / w.max(1e-5) - 1.0).powi(2)).sum();
            (miss, light::solve_tint(want, &got, through).clamp(Vec3::splat(0.5), Vec3::splat(1.6)), through, share)
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, tint, through, share)| (tint, through, share))
        .unwrap()
}

/// Fits the light of the baked views to the plant's region by region, as [`crate::regions`] does for the other levels.
/// `gain` is what [`light_gain`] found for the whole.
fn fit_regions(glows: &Glows, tiles: &mut [Vec<Option<Resolved>>], reaches: &[Vec<Vec4>], cell: usize, stage: &light::Stage, tall: [f32; 2], gain: (Vec3, f32, f32)) {
    const ROUNDS: usize = 3;
    let step = (cell / 128).max(1);
    let sw = cell / step;
    let place = |(right, up, view): (Vec3, Vec3, Vec3), i: usize, w: usize, z: f32| {
        let at = |i: usize| ((i as f32 + 0.5) / w as f32 * 2.0 - 1.0) * stage.radius;
        right * at(i % w) - up * at(i / w) + view * z
    };
    let mut best: Option<(f32, Vec<Vec<Option<Resolved>>>)> = None;
    for round in 0..=ROUNDS {
        let small: Vec<_> = tiles.par_iter().map(|t| shrink(t, cell, step)).collect();
        let got: Glows = (0..regions::VIEWS.len() * regions::SUNS)
            .into_par_iter()
            .map(|look| {
                let ((col, row), sun) = (regions::VIEWS[look / regions::SUNS], light::sun_dir(look % regions::SUNS));
                let (k, frame) = (row * GRID + col, cell_frame(col, row));
                let mut out = Default::default();
                for (i, p) in small[k].iter().enumerate() {
                    let Some(p) = p else { continue };
                    let here = place(frame, i, sw, p.z);
                    let (mut s, mut c) = (Vec4::ZERO, 0.0);
                    for j in 0..step * step {
                        let t = (i / sw * step + j / step) * cell + i % sw * step + j % step;
                        if let Some(p) = &tiles[k][t] {
                            s += reaches[k][t] * p.coverage;
                            c += p.coverage;
                        }
                    }
                    let smooth = reach(s / c.max(1e-6), sun);
                    let sharp = if gain.2 > 0.0 { depth_reach(&small, sw, stage.radius, here, p.normal, sun) } else { 0.0 };
                    let mask = p.sss * p.thin;
                    let lit = light::Lit {
                        albedo: p.albedo * gain.0, normal: p.normal * p.coherence, ao: p.ao, rough: p.rough, sss: (mask * gain.1).min(1.0),
                        foliage: if mask > 0.25 { 1.0 } else { 0.0 }, sun: smooth + (sharp - smooth) * gain.2, sky: [1.0; 2],
                    };
                    regions::add(&mut out, stage, tall, stage.center + here, &lit, frame.2, sun, p.normal.y.abs(), false, true, p.coverage);
                }
                regions::settle(&mut out, sw);
                out
            })
            .collect();
        let off = regions::off(glows, &got);
        if std::env::var_os("SYLVA_LOD_LIGHT").is_some() {
            eprintln!("  impostor, round {round}: off by {:.1}%", off * 100.0);
        }
        if best.as_ref().is_none_or(|b| off < b.0) {
            best = Some((off, tiles.to_vec()));
        }
        if round == ROUNDS {
            break;
        }
        let fit = regions::Fit::solve(glows, &got);
        tiles.par_iter_mut().enumerate().for_each(|(k, tile)| {
            let frame = cell_frame(k % GRID, k / GRID);
            for (i, p) in tile.iter_mut().enumerate() {
                let Some(p) = p else { continue };
                let (bright, lean) = fit.at(stage, tall, stage.center + place(frame, i, cell, p.z), p.normal);
                p.albedo *= bright;
                p.normal = (p.normal + lean).normalize_or(p.normal);
            }
        });
    }
    tiles.clone_from_slice(&best.unwrap().1);
}

fn shrink(tile: &[Option<Resolved>], w: usize, k: usize) -> Vec<Option<Resolved>> {
    let n = w / k;
    (0..n * n)
        .map(|i| {
            let mut acc: Option<Resolved> = None;
            let mut sum = 0.0f32;
            for y in 0..k {
                for x in 0..k {
                    let Some(p) = &tile[(i / n * k + y) * w + i % n * k + x] else { continue };
                    let c = p.coverage;
                    sum += c;
                    let a = acc.get_or_insert(Resolved {
                        coverage: 0.0, albedo: Vec3::ZERO, normal: Vec3::ZERO, coherence: 1.0, z: 0.0,
                        ao: 0.0, rough: 0.0, sss: 0.0, foliage: 0.0, thin: 0.0,
                    });
                    a.albedo += p.albedo * c;
                    a.normal += p.normal * (p.coherence * c);
                    a.z += p.z * c;
                    a.ao += p.ao * c;
                    a.rough += p.rough * c;
                    a.sss += p.sss * c;
                    a.foliage += p.foliage * c;
                    a.thin += p.thin * c;
                }
            }
            acc.map(|mut a| {
                let f = 1.0 / sum.max(1e-6);
                a.coverage = sum / (k * k) as f32;
                a.albedo *= f;
                a.normal *= f;
                a.coherence = a.normal.length().min(1.0);
                a.normal = a.normal.normalize_or(Vec3::Y);
                a.z *= f;
                a.ao *= f;
                a.rough *= f;
                a.sss *= f;
                a.foliage *= f;
                a.thin *= f;
                a
            })
        })
        .collect()
}

struct Maps {
    albedo: ImageBuf,
    normal: ImageBuf,
    normal_os: ImageBuf,
    depth: ImageBuf,
    orm: ImageBuf,
    sss: ImageBuf,
    sun: ImageBuf,
}

/// Assemble one atlas from per-tile pixels, then dilate each tile independently.
fn assemble(
    size: usize,
    cell: usize,
    tiles: &[Vec<Option<Resolved>>],
    fill: [u8; 4],
    px: impl Fn(usize, usize, usize, &Resolved) -> [u8; 4] + Sync,
) -> ImageBuf {
    let baked: Vec<ImageBuf> = tiles
        .par_iter()
        .enumerate()
        .map(|(k, t)| {
            let mut img = ImageBuf::new(cell as u32, cell as u32);
            let mut covered = vec![false; cell * cell];
            for y in 0..cell {
                for x in 0..cell {
                    let i = y * cell + x;
                    let c = if let Some(p) = &t[i] {
                        covered[i] = true;
                        px(k, x, y, p)
                    } else {
                        fill
                    };
                    img.data[i * 4..i * 4 + 4].copy_from_slice(&c);
                }
            }
            if covered.iter().any(|&c| c) {
                dilate_tile(&mut img, &mut covered, (0, 0, cell, cell));
            }
            img
        })
        .collect();
    let mut out = ImageBuf::new(size as u32, size as u32);
    for (k, t) in baked.iter().enumerate() {
        let (x0, y0) = ((k % GRID) * cell, (k / GRID) * cell);
        for y in 0..cell {
            let d = ((y0 + y) * size + x0) * 4;
            out.data[d..d + cell * 4].copy_from_slice(&t.data[y * cell * 4..(y + 1) * cell * 4]);
        }
    }
    out
}

/// Coverage with a little of its neighbours', so that texels rank smoothly instead of in a few sampled steps.
fn soften(tile: &[Option<Resolved>], w: usize) -> Vec<f32> {
    let raw = |x: usize, y: usize| tile[y * w + x].as_ref().map_or(0.0, |p| p.coverage);
    (0..tile.len())
        .map(|i| {
            let (x, y) = (i % w, i / w);
            if tile[i].is_none() {
                return 0.0;
            }
            let (mut sum, mut n) = (0.0, 0.0);
            for ny in y.saturating_sub(1)..=(y + 1).min(w - 1) {
                for nx in x.saturating_sub(1)..=(x + 1).min(w - 1) {
                    sum += raw(nx, ny);
                    n += 1.0;
                }
            }
            raw(x, y) * 0.8 + sum / n * 0.2
        })
        .collect()
}

/// What to multiply a view's coverage by so that the alpha test keeps `keep` texels of it.
///
/// Needles and bare twigs mostly fill less than half a texel. Tested as they are, a sparse crown would vanish.
fn falling(soft: &[f32]) -> Vec<f32> {
    let mut c: Vec<f32> = soft.iter().copied().filter(|c| *c > 0.0).collect();
    c.sort_unstable_by(|a, b| b.total_cmp(a));
    c
}

/// `c` as [`falling`] has it.
fn alpha_scale(c: &[f32], keep: f32) -> f32 {
    if c.is_empty() {
        return 1.0;
    }
    // Past keeping every texel, make them opaque enough to win the blend against views that miss them.
    let extra = (keep / c.len() as f32).max(1.0);
    (CARD_ALPHA_CUTOFF + 0.01) / c[(keep.round() as usize).clamp(1, c.len()) - 1].max(0.02) * extra
}

/// The alpha of every view, such that the drawn impostor covers what the plant covers.
///
/// The shader blends three views whose thin parts never quite line up, so each has to keep more than its own area. How
/// much is found by blending the way `fs_impostor` does, for cameras at several heights. `real` gives the share of the
/// frame that the plant itself covers from a direction.
fn solve_alpha(tiles: &[Vec<Option<Resolved>>], cell: usize, b: &Bounds, real: &(dyn Fn(Vec3) -> f32 + Sync)) -> Vec<Vec<f32>> {
    // Pixels across the frame at the size where the impostor takes over, on a 4K screen, and the mip that suits them.
    let px = (sylva_core::LOD_SCREEN_SIZES[4] * 2160.0 * 2.0 * b.radius / (b.max_y - b.min_y).max(0.01)).clamp(64.0, 400.0) as usize;
    let mut step = 1;
    while cell / (step * 2) >= px {
        step *= 2;
    }
    let n = cell / step;
    let small: Vec<_> = tiles.par_iter().map(|t| shrink(t, cell, step)).collect();
    // The shader follows a blurred depth map, two mips down.
    const BLUR: usize = 4;
    let deep: Vec<_> = small
        .par_iter()
        .map(|t| {
            let (coarse, m) = (shrink(t, n, BLUR), n / BLUR);
            (0..m * m)
                .map(|i| {
                    let near = |r: usize| {
                        let (mut sum, mut c) = (0.0, 0.0);
                        for y in (i / m).saturating_sub(r)..=(i / m + r).min(m - 1) {
                            for x in (i % m).saturating_sub(r)..=(i % m + r).min(m - 1) {
                                if let Some(p) = &coarse[y * m + x] {
                                    sum += p.z * p.coverage;
                                    c += p.coverage;
                                }
                            }
                        }
                        (c > 0.0).then(|| sum / c / b.radius)
                    };
                    near(0).or_else(|| near(1)).or_else(|| near(2)).unwrap_or(0.0)
                })
                .collect::<Vec<f32>>()
        })
        .collect();
    let soft: Vec<Vec<f32>> = small.par_iter().map(|t| soften(t, n)).collect();
    let ranked: Vec<Vec<f32>> = soft.par_iter().map(|s| falling(s)).collect();
    // How much of its frame each view covers. A low or lopsided plant differs a lot from one view to the next.
    let areas: Vec<f32> = tiles.par_iter().map(|t| t.iter().flatten().map(|p| p.coverage).sum::<f32>() / (cell * cell) as f32).collect();
    // Grid squares from the rim, where the camera is level with the plant, to the middle, straight above it.
    let rings: [&[(usize, usize)]; 4] = [&[(0, 3), (3, 0), (6, 3), (3, 6)], &[(1, 3), (3, 1), (5, 3), (3, 5)], &[(2, 3), (3, 2), (4, 3), (3, 4)], &[(3, 3)]];
    let solved: Vec<(f32, f32)> = rings
        .par_iter()
        .map(|spots| {
            let views: Vec<_> = spots
                .iter()
                .flat_map(|&(c, r)| {
                    let cells = [(c, r), (c + 1, r), (c + 1, r + 1)];
                    [[0.34f32, 0.33, 0.33], [0.7, 0.2, 0.1], [0.1, 0.2, 0.7]].map(|w| (cells, w))
                })
                .collect();
            let look = |v: &([(usize, usize); 3], [f32; 3])| {
                let f = v.0.map(|(c, r)| cell_frame(c, r).2);
                (f[0] * v.1[0] + f[1] * v.1[1] + f[2] * v.1[2]).normalize()
            };
            // The views show cards; `real` says how far those are off the plant itself.
            let drawn = |cells: &[(usize, usize); 3], w: &[f32; 3]| (0..3).map(|i| areas[cells[i].1 * GRID + cells[i].0] * w[i]).sum::<f32>();
            let fix = (real(look(&views[0])) / drawn(&views[0].0, &views[0].1).max(1e-6)).clamp(0.5, 2.0);
            let kept = |boost: f32| -> f32 {
                views
                    .par_iter()
                    .map(|(cells, w)| {
                        let frames = cells.map(|(c, r)| cell_frame(c, r));
                        let view = cells.map(|(c, r)| (&deep[r * GRID + c], &soft[r * GRID + c]));
                        let scale = [0, 1, 2].map(|i| {
                            let (c, r) = cells[i];
                            alpha_scale(&ranked[r * GRID + c], areas[r * GRID + c] * fix * boost * (n * n) as f32)
                        });
                        let dir = look(&(*cells, *w));
                        let (right, up) = crate::cards::basis(dir);
                        let mut hit = 0.0;
                        // Every other pixel each way says enough for a share.
                        for i in (0..px / 2 * (px / 2)).map(|i| i / (px / 2) * 2 * px + i % (px / 2) * 2) {
                            let at = |v: usize| (v as f32 + 0.5) / px as f32 * 2.0 - 1.0;
                            let ro = right * at(i % px) - up * at(i / px);
                            let mut alpha = 0.0;
                            for (k, (fr, fu, ff)) in frames.iter().enumerate() {
                                let mut h = 0.0;
                                for pass in 0..3 {
                                    let q = ro + dir * ((h - ro.dot(*ff)) / dir.dot(*ff).max(0.15));
                                    let (x, y) = ((q.dot(*fr) * 0.5 + 0.5) * n as f32, (0.5 - q.dot(*fu) * 0.5) * n as f32);
                                    let at = (x.max(0.0) as usize).min(n - 1) + (y.max(0.0) as usize).min(n - 1) * n;
                                    if pass < 2 {
                                        h = view[k].0[at / n / BLUR * (n / BLUR) + at % n / BLUR];
                                    } else {
                                        // Filtered, as the GPU reads it: that thickens thin lines.
                                        let (x, y) = ((x - 0.5).clamp(0.0, n as f32 - 1.001), (y - 0.5).clamp(0.0, n as f32 - 1.001));
                                        let (i, fx, fy) = (y as usize * n + x as usize, x.fract(), y.fract());
                                        let a = |j: usize| (view[k].1[j] * scale[k]).min(1.0);
                                        let row = |j: usize| a(j) * (1.0 - fx) + a((j + 1).min(n * n - 1)) * fx;
                                        alpha += (row(i) * (1.0 - fy) + row((i + n).min(n * n - 1)) * fy) * w[k];
                                    }
                                }
                            }
                            hit += if alpha >= CARD_ALPHA_CUTOFF { 1.0 } else { 0.0 };
                        }
                        hit / (drawn(cells, w) * fix * (px / 2 * (px / 2)) as f32).max(1.0)
                    })
                    .collect::<Vec<f32>>()
                    .iter()
                    .sum::<f32>()
                    / views.len() as f32
            };
            let (mut lo, mut hi) = (0.7f32, 6.0f32);
            for _ in 0..8 {
                let mid = (lo * hi).sqrt();
                if kept(mid) < 1.0 { lo = mid } else { hi = mid }
            }
            let height = views.iter().map(|v| cell_frame(v.0[0].0, v.0[0].1).2.y + cell_frame(v.0[2].0, v.0[2].1).2.y).sum::<f32>() / (2 * views.len()) as f32;
            (height, (lo * hi).sqrt() * fix)
        })
        .collect();
    (0..GRID * GRID)
        .into_par_iter()
        .map(|k| {
            let y = cell_frame(k % GRID, k / GRID).2.y;
            let i = solved.iter().rposition(|s| s.0 <= y).unwrap_or(0).min(solved.len() - 2);
            let (a, b) = (solved[i], solved[i + 1]);
            let f = ((y - a.0) / (b.0 - a.0).max(1e-4)).clamp(0.0, 1.0);
            let keep = (a.1 + (b.1 - a.1) * f) * areas[k] * (cell * cell) as f32;
            let full = soften(&tiles[k], cell);
            let scale = alpha_scale(&falling(&full), keep);
            full.iter().map(|c| (c * scale).min(1.0)).collect()
        })
        .collect()
}

fn write_albedo(asset: &GeneratedAsset, tiles: &[Vec<Option<Resolved>>], size: usize, cell: usize, alpha: &[Vec<f32>], foliage_mul: Vec3, gain: Vec3) -> ImageBuf {
    let f = asset.leaf_tint * foliage_mul;
    let fill = [linear_to_srgb_u8(f.x), linear_to_srgb_u8(f.y), linear_to_srgb_u8(f.z), 0];
    assemble(size, cell, tiles, fill, |k, x, y, p| {
        let c = p.albedo * Vec3::ONE.lerp(foliage_mul, (p.foliage * p.sss * 2.0).min(1.0)) * gain;
        [linear_to_srgb_u8(c.x), linear_to_srgb_u8(c.y), linear_to_srgb_u8(c.z), unorm_u8(alpha[k][y * cell + x])]
    })
}

#[allow(clippy::too_many_arguments)]
fn write_maps(asset: &GeneratedAsset, tiles: &[Vec<Option<Resolved>>], reaches: &[Vec<Vec4>], size: usize, cell: usize, b: &Bounds, gain: (Vec3, f32, f32), alpha: &[Vec<f32>]) -> Maps {
    let gray = |v: f32| [unorm_u8(v), unorm_u8(v), unorm_u8(v), 255];
    let unit = |mut img: ImageBuf| {
        // Dilation averages neighbouring normals, which shortens them; keep every texel a direction.
        for px in img.data.as_chunks_mut::<4>().0 {
            let n = Vec3::new(px[0] as f32, px[1] as f32, px[2] as f32) / 127.5 - 1.0;
            px[..3].copy_from_slice(&pack_normal_u8(n)[..3]);
        }
        img
    };
    Maps {
        albedo: write_albedo(asset, tiles, size, cell, alpha, Vec3::ONE, gain.0),
        normal: unit(assemble(size, cell, tiles, [128, 128, 255, 255], |k, _, _, p| {
            let (r, u, f) = cell_frame(k % GRID, k / GRID);
            let n = pack_normal_u8(Vec3::new(p.normal.dot(r), p.normal.dot(u), p.normal.dot(f).max(0.05)));
            [n[0], n[1], n[2], 255]
        })),
        // The plain average, not made unit length: how short it is tells the shader how scattered the surfaces are.
        normal_os: assemble(size, cell, tiles, [128, 192, 128, 255], |_, _, _, p| {
            let n = p.normal * p.coherence * 0.5 + 0.5;
            [unorm_u8(n.x), unorm_u8(n.y), unorm_u8(n.z), 255]
        }),
        depth: assemble(size, cell, tiles, [128, 128, 128, 255], |_, _, _, p| gray(p.z / b.radius * 0.5 + 0.5)),
        orm: assemble(size, cell, tiles, [200, unorm_u8(asset.leaf_roughness), 0, 255], |_, _, _, p| {
            [unorm_u8(p.ao), unorm_u8(p.rough), 0, 255]
        }),
        sss: assemble(size, cell, tiles, [0, 0, 0, 255], |_, _, _, p| gray(p.sss * p.thin * gain.1)),
        sun: {
            let at = |k: usize, x: usize, y: usize| reaches[k][y * cell + x] * (0.5 / SUN_RANGE) + 0.5;
            let mut sun = assemble(size, cell, tiles, [128, 128, 128, 255], |k, x, y, _| {
                let s = at(k, x, y);
                [unorm_u8(s.x), unorm_u8(s.y), unorm_u8(s.z), 255]
            });
            let base = assemble(size, cell, tiles, [255; 4], |k, x, y, _| gray(at(k, x, y).w));
            for (d, s) in sun.data.as_chunks_mut::<4>().0.iter_mut().zip(base.data.as_chunks::<4>().0) {
                d[3] = s[0];
            }
            sun
        },
    }
}

/// Static cross for viewers without an octahedral shader: two upright views plus one from above.
fn static_cross(asset: &GeneratedAsset, b: &Bounds) -> MeshData {
    let mut m = MeshData::default();
    let g = 1.0 / GRID as f32;
    for (col, row) in [(GRID - 1, GRID - 1), (GRID - 1, 0), (GRID / 2 - 1, GRID / 2 - 1)] {
        let (r, u, f) = cell_frame(col, row);
        let upright = f.y < 0.5;
        let hx = (b.radius_xz * 1.02).min(b.radius);
        let hy = if upright { ((b.max_y - b.min_y) * 0.5).min(b.radius) } else { hx };
        let (cu, cv) = ((col as f32 + 0.5) * g, 1.0 - (row as f32 + 0.5) * g);
        let i = m.positions.len() as u32;
        for (sx, sy) in [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
            m.positions.push(b.center + r * (hx * sx) + u * (hy * sy));
            m.normals.push(f);
            m.uvs.push(Vec2::new(
                cu + sx * hx / b.radius * 0.5 * g,
                cv + sy * hy / b.radius * 0.5 * g,
            ));
            m.colors.push(leaf_ref(asset));
            m.wind_weights.push(if sy > 0.0 { 0.6 } else { 0.0 });
            m.mat_ids.push(1);
        }
        m.indices.extend_from_slice(&[i, i + 1, i + 2, i, i + 2, i + 3]);
    }
    m
}
