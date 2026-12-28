//! The one question a GPU is asked while a plant is exported: what is in front, at each pixel?
//!
//! `sylva-render` answers it. Without a GPU, or without anyone who registered one, the software rasteriser does.

use crate::raster::MipTex;
use glam::{Affine3A, Vec2, Vec3};
use std::sync::OnceLock;

/// Copies of one mesh.
pub struct Part<'a> {
    pub positions: &'a [Vec3],
    pub uvs: &'a [Vec2],
    pub indices: &'a [u32],
    pub places: &'a [Affine3A],
    /// The texture whose alpha cuts holes, and the least alpha that remains.
    pub holes: Option<(&'a MipTex, f32)>,
}

pub struct View<'a> {
    /// To a column, a row (downward) and a height; the highest is in front.
    pub to_px: Affine3A,
    /// Pixels kept each way.
    pub size: [u32; 2],
    /// Only every so many-th row and column is kept, each pixel just as if all of them were drawn.
    pub every: u32,
    /// Only what is within so much of a height given for each pixel is drawn.
    pub layer: Option<(&'a [f32], f32)>,
}

/// What a pixel shows. `part` is `u32::MAX` where nothing is.
#[derive(Clone, Copy)]
#[repr(C)]
pub struct Front {
    pub part: u32,
    pub place: u32,
    pub triangle: u32,
    pub z: f32,
}

pub trait Rasterizer: Send + Sync {
    /// Row by row. `None` if it cannot be drawn this way.
    fn draw(&self, parts: &[Part], view: &View) -> Option<Vec<Front>>;
}

static GPU: OnceLock<Option<Box<dyn Rasterizer>>> = OnceLock::new();
static MAKER: OnceLock<fn() -> Option<Box<dyn Rasterizer>>> = OnceLock::new();

/// Says how to get at the GPU. It is looked for only once something is large enough to be worth it.
pub fn use_gpu(make: fn() -> Option<Box<dyn Rasterizer>>) {
    let _ = MAKER.set(make);
}

/// Below this many triangles the way to the GPU and back takes longer than drawing.
const FEW: usize = 2_000;

pub(crate) fn draw(parts: &[Part], view: &View) -> Option<Vec<Front>> {
    let work: usize = parts.iter().map(|p| p.indices.len() / 3 * p.places.len()).sum();
    let make = MAKER.get()?;
    if work < FEW {
        return None;
    }
    GPU.get_or_init(make).as_ref()?.draw(parts, view)
}
