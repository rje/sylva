//! Ink lines for looks that want them: where one thing stands before another, or a surface turns sharply.

use crate::pipeline::{from_display, half_to_f32};
use rayon::prelude::*;
use sylva_core::LookLight;

/// Draws lines into `raw`, four half floats a sample. `edges` holds the same picture as directions and distances, 0 where nothing is.
/// `tall`: what the gap is a share of, in metres, and how much more of it for each metre of distance.
pub fn draw(raw: &mut [u8], edges: &[u8], w: usize, h: usize, light: &LookLight, tall: (f32, f32)) {
    let (r, line) = ((light.line * h as f32 * 0.5).max(0.5), light.line_colour);
    let far: Vec<f32> = edges.par_chunks(8).map(|p| half_to_f32(u16::from_le_bytes([p[6], p[7]]))).collect();
    // The ground has its distance below 0, and never stands in front.
    let read = |x: isize, y: isize| far[y.clamp(0, h as isize - 1) as usize * w + x.clamp(0, w as isize - 1) as usize];
    let at = |x: isize, y: isize| {
        let d = read(x, y);
        if d > 0.0 { d } else { f32::INFINITY }
    };
    // Only what lies behind an edge is inked, so that a line never eats into a thin twig.
    let reach = r.ceil() as isize;
    let around: Vec<(isize, isize)> = (-reach..=reach).flat_map(|y| (-reach..=reach).map(move |x| (x, y))).filter(|(x, y)| (x * x + y * y) as f32 <= r * r + 0.5 && (*x, *y) != (0, 0)).collect();
    let ink: Vec<bool> = (0..w * h)
        .into_par_iter()
        .map(|i| {
            let (x, y) = ((i % w) as isize, (i / w) as isize);
            let own = if read(x, y) == 0.0 { f32::INFINITY } else { read(x, y).abs() };
            let gap = light.line_gap * (tall.0 + if own.is_finite() { tall.1 * own } else { 0.0 });
            around.iter().any(|(dx, dy)| {
                let before = own - at(x + dx, y + dy);
                // A surface that runs away from the eye goes on behind as it came; only a step is an edge.
                before > gap && (own.is_infinite() || {
                    let behind = read(x - dx, y - dy).abs() - own;
                    before > 2.0 * behind || behind > 50.0 * before
                })
            })
        })
        .collect();
    let to: [[u8; 2]; 4] = [from_display(line[0]), from_display(line[1]), from_display(line[2]), 1.0].map(|v| to_half(v).to_le_bytes());
    raw.par_chunks_mut(8).zip(ink).filter(|p| p.1).for_each(|(p, _)| p.as_chunks_mut::<2>().0.iter_mut().zip(to).for_each(|(o, v)| *o = v));
}

fn to_half(v: f32) -> u16 {
    let bits = v.max(0.0).to_bits();
    let e = (bits >> 23) as i32 - 112;
    if e <= 0 { 0 } else { (((e as u32) << 10) | (bits >> 13 & 0x3FF)) as u16 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_goes_round_what_stands_in_front() {
        let (w, h) = (20, 20);
        let half = |v: f32| to_half(v).to_le_bytes();
        let inside = |i: usize| (5..15).contains(&(i % w)) && (5..15).contains(&(i / w));
        let edges: Vec<u8> = (0..w * h).flat_map(|i| [half(0.0), half(0.0), half(0.0), half(if inside(i) { 3.0 } else { 0.0 })].concat()).collect();
        let mut raw = [half(0.5); 4].concat().repeat(w * h);
        draw(&mut raw, &edges, w, h, &LookLight { line: 0.1, line_colour: [0.0; 3], ..Default::default() }, (1.0, 0.0));
        let dark = |x: usize, y: usize| raw[(y * w + x) * 8..][..2] == half(0.0);
        assert!(dark(4, 10) && dark(15, 10) && !dark(10, 10) && !dark(1, 1));
        assert_eq!(half_to_f32(to_half(0.5)), 0.5);
    }

    #[test]
    fn ground_that_runs_away_gets_no_line() {
        let (w, h) = (20, 20);
        let half = |v: f32| to_half(v).to_le_bytes();
        // Seen at a low angle: every row is farther away than the one below by more than the gap.
        let edges: Vec<u8> = (0..w * h).flat_map(|i| [half(0.0), half(0.0), half(0.0), half(60.0 / (1 + i / w) as f32)].concat()).collect();
        let mut raw = [half(0.5); 4].concat().repeat(w * h);
        draw(&mut raw, &edges, w, h, &LookLight { line: 0.1, line_colour: [0.0; 3], ..Default::default() }, (1.0, 0.0));
        let dark = (2..h - 2).filter(|y| raw[(y * w + 10) * 8..][..2] == half(0.0)).count();
        assert_eq!(dark, 0);
    }
}
