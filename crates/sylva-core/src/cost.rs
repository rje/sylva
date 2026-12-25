//! What a plant costs in a game, measured separately for the two ways engines draw it.
//!
//! A cluster renderer (Nanite) stores each part once, places it many times, and picks triangles by their size on
//! screen. A traditional renderer draws every triangle of the level it chose. One triangle count cannot describe both.

use crate::{GeneratedAsset, ImageBuf};
use serde::Serialize;

/// Most part instances one Nanite assembly holds (Epic, "Nanite Foliage").
pub const ASSEMBLY_INSTANCES_MAX: usize = 65_000;

#[derive(Clone, Debug, Serialize)]
pub struct NaniteCost {
    /// Triangles on disk and in memory: the trunk mesh plus each part once.
    pub stored_triangles: usize,
    pub trunk_triangles: usize,
    pub parts: usize,
    pub largest_part_triangles: usize,
    pub instances: usize,
    pub bones: usize,
    /// Near 0.5 for smooth closed meshes, 3 where no triangle shares a corner. Nanite wants it under 2.
    pub vertices_per_triangle: f32,
    /// Every placed part in full. Never drawn as such: it says how fine the source is, not what a frame costs.
    pub placed_triangles: usize,
    /// Always 0: this path has no cutouts.
    pub masked_triangles: usize,
}

#[derive(Clone, Debug, Serialize)]
pub struct LevelCost {
    pub name: String,
    pub triangles: usize,
    /// Alpha-tested ones among them.
    pub masked_triangles: usize,
    /// One draw call each.
    pub materials: usize,
    /// Largest share of the screen height it is meant for.
    pub screen_size: f32,
}

#[derive(Clone, Debug, Serialize)]
pub struct TraditionalCost {
    pub levels: Vec<LevelCost>,
    /// Card and impostor maps with mips, block-compressed at one byte per texel.
    pub texture_mb: f32,
}

impl GeneratedAsset {
    pub fn nanite_cost(&self) -> NaniteCost {
        let used: std::collections::BTreeSet<u16> = self.graph.organs.proto_id.iter().map(|p| p.0).collect();
        let parts: Vec<_> = used.iter().filter_map(|&p| self.prototypes.get(p as usize)).collect();
        let trunk = self.skeleton_mesh.triangle_count();
        let stored = trunk + parts.iter().map(|p| p.triangle_count()).sum::<usize>();
        let vertices = self.skeleton_mesh.vertex_count()
            + parts.iter().flat_map(|p| [&p.wood, &p.foliage, &p.accent]).map(|m| m.vertex_count()).sum::<usize>();
        NaniteCost {
            stored_triangles: stored,
            trunk_triangles: trunk,
            parts: parts.len(),
            largest_part_triangles: parts.iter().map(|p| p.triangle_count()).max().unwrap_or(0),
            instances: self.graph.organs.len(),
            bones: self.graph.skeleton.len(),
            vertices_per_triangle: vertices as f32 / stored.max(1) as f32,
            placed_triangles: self.effective_triangles(),
            masked_triangles: 0,
        }
    }

    /// `None` until the detail levels have been built. `impostor`: whether one goes with them.
    pub fn traditional_cost(&self, impostor: bool) -> Option<TraditionalCost> {
        let l = self.lods.as_ref()?;
        let sizes = self.graph.lod_sizes();
        let mut levels: Vec<LevelCost> = l
            .levels
            .iter()
            .zip(sizes)
            .map(|(level, screen_size)| {
                let m = &level.mesh;
                let mut of = [0usize; 3];
                for t in m.indices.as_chunks::<3>().0 {
                    of[usize::from(m.mat_ids.get(t[0] as usize).copied().unwrap_or(0)).min(2)] += 1;
                }
                LevelCost {
                    name: level.name.clone(),
                    triangles: m.triangle_count(),
                    masked_triangles: if l.uses_alpha_cards { of[1] } else { 0 },
                    materials: of.iter().filter(|n| **n > 0).count(),
                    screen_size,
                }
            })
            .collect();
        let impostor = impostor && l.impostor_atlas.is_some();
        if impostor {
            levels.push(LevelCost { name: "Impostor".into(), triangles: 2, masked_triangles: 2, materials: 1, screen_size: sizes[4] });
        }
        // What one season needs at a time.
        let maps: [&Option<ImageBuf>; 8] =
            [&l.lod_card_albedo, &l.lod_card_normal, &l.lod_card_orm, &l.lod_card_sss, &l.impostor_atlas, &l.impostor_normal_os, &l.impostor_orm, &l.impostor_sun];
        let texels: f32 = maps[..if impostor { 8 } else { 4 }].iter().filter_map(|m| m.as_ref()).map(|m| m.width as f32 * m.height as f32).sum();
        Some(TraditionalCost { levels, texture_mb: texels * 4.0 / 3.0 / 1_048_576.0 })
    }
}
