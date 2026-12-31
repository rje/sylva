//! The fixed views every species is judged by.

use glam::Vec3;
use sylva_core::{BranchId, BranchRole, GeneratedAsset};
use sylva_render::{Camera, RenderSceneSettings};

pub struct Shot {
    pub name: &'static str,
    pub camera: Camera,
    pub settings: RenderSceneSettings,
}

/// The sun relative to the camera.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Light {
    Front,
    Back,
    Overcast,
}

pub const FOV_DEG: f32 = 40.0;

/// The leafy point nearest to where a visitor would look: outside the crown, low enough to reach if possible.
fn leaf_spot(a: &GeneratedAsset, toward: Vec3) -> Vec3 {
    let organs = &a.graph.organs;
    let centre = (a.graph.bounds_min + a.graph.bounds_max) * 0.5;
    if a.graph.height() < 0.4 {
        return centre;
    }
    let eye = (a.graph.bounds_max.y * 0.6).min(1.6);
    let mids: Vec<Vec3> = a.prototypes.iter().map(|p| {
        let (lo, hi) = p.foliage.bounds();
        if p.foliage.is_empty() { Vec3::ZERO } else { (lo + hi) * 0.5 }
    }).collect();
    let spot = |i: usize| organs.matrix(i).transform_point3(mids.get(organs.proto_id[i].0 as usize).copied().unwrap_or_default());
    let score = |p: &Vec3| (*p - centre).dot(toward) - (p.y - eye).abs() * if eye < 1.6 { 2.0 } else { 0.6 };
    (0..organs.len()).map(spot).max_by(|p, q| score(p).total_cmp(&score(q))).unwrap_or(centre)
}

/// Where the lowest bough leaves the trunk, and how thick the trunk is there. What ends in the ground is a root or a leg.
fn fork_spot(a: &GeneratedAsset) -> Option<(Vec3, f32)> {
    let b = &a.graph.branches;
    let bough = |i: &usize| b.parent[*i] == Some(BranchId(0)) && b.order[*i] == 1 && b.role[*i] != BranchRole::Root;
    let spot = |i: usize| {
        let pts = b.points(BranchId(i as u32));
        (pts.first()?.y > 0.3 && pts.last()?.y > 0.3).then(|| (pts[0], b.sample(BranchId(0), b.parent_t[i]).2))
    };
    (1..b.len()).filter(bough).filter_map(spot).min_by(|p, q| p.0.y.total_cmp(&q.0.y))
}

pub fn settings(light: Light, sight: Vec3) -> RenderSceneSettings {
    // The renderer measures azimuth from +z towards +x.
    let azimuth = sight.x.atan2(sight.z).to_degrees();
    let (turn, elevation, intensity) = match light {
        Light::Front => (35.0, 42.0, 2.8),
        Light::Back => (160.0, 28.0, 2.8),
        // Next to nothing, as looks need a sun to say where light comes from.
        Light::Overcast => (35.0, 75.0, 0.02),
    };
    RenderSceneSettings {
        sun_azimuth_deg: azimuth + turn,
        sun_elevation_deg: elevation,
        sun_intensity: intensity,
        cloud: if light == Light::Overcast { 2.2 } else { 0.0 },
        show_mannequin: false,
        ..Default::default()
    }
}

/// The views and what they show.
pub const NAMES: [(&str, &str); 10] = [
    ("plant", "all of it, from the side"),
    ("leaf_0.5m", "leaves or flowers, from half a metre"),
    ("leaf_3m", "the same place from three metres"),
    ("bark_0.5m", "the trunk at eye level; not for plants without a trunk"),
    ("bark_3m", "the same from three metres"),
    ("fork_3m", "where a large limb leaves the trunk"),
    ("above", "from above"),
    ("below", "up into it from beside the trunk"),
    ("far_50m", "from 50 m, cut out"),
    ("far_300m", "from 300 m, cut out"),
];

/// All views of a plant. `turn` walks the camera around it, in radians.
pub fn fixed(a: &GeneratedAsset, turn: f32, light: Light) -> Vec<Shot> {
    let (lo, hi) = (a.graph.bounds_min, a.graph.bounds_max);
    let (centre, height) = ((lo + hi) * 0.5, (hi.y - lo.y).max(0.05));
    let wide = (hi.x - lo.x).max(hi.z - lo.z).max(height);
    let toward = Vec3::new(turn.cos(), 0.0, turn.sin());
    let fit = wide * 0.62 / (FOV_DEG * 0.5).to_radians().tan();
    let mut out = Vec::new();
    let mut add = |name, eye: Vec3, target: Vec3, fov_y_deg: f32| {
        let eye = Vec3::new(eye.x, eye.y.max(0.04), eye.z);
        let sight = eye - target;
        out.push(Shot { name, camera: Camera { eye, target, fov_y_deg }, settings: settings(light, sight) });
    };
    let leaf = leaf_spot(a, toward);
    let trunk = (!a.graph.branches.is_empty()).then(|| a.graph.branches.points(BranchId(0)));
    let up = Vec3::Y;
    add("leaf_0.5m", leaf + (toward + up * 0.35).normalize() * 0.5, leaf, FOV_DEG);
    add("leaf_3m", leaf + (toward + up * 0.12).normalize() * 3.0, leaf, 30.0);
    if height > 1.5
        && let Some(t) = trunk.and_then(|t| t.iter().copied().min_by(|p, q| (p.y - 1.4).abs().total_cmp(&(q.y - 1.4).abs())))
    {
        let r = a.graph.branches.sample(BranchId(0), 0.1).2;
        add("bark_0.5m", t + toward * (r + 0.5), t, FOV_DEG);
        add("bark_3m", t + toward * (r + 3.0) + up * 0.2, t, FOV_DEG);
    }
    if let Some((f, r)) = fork_spot(a) {
        // From the bark, not from the middle of the trunk.
        let d = r + (height * 0.2).clamp(0.3, 3.0);
        add("fork_3m", f + (toward - up * 0.05).normalize() * d, f, FOV_DEG);
    }
    add("plant", centre + toward * fit + up * height * 0.05, centre, FOV_DEG);
    add("above", centre + (toward * 0.6 + up).normalize() * fit, centre, FOV_DEG);
    add("below", Vec3::new(centre.x, 0.0, centre.z) + toward * wide * 0.3 + up * (height * 0.04).min(1.6), centre + up * height * 0.15, 65.0);
    for (name, d) in [("far_50m", 50.0f32), ("far_300m", 300.0)] {
        // Cropped to the plant, as a player with a good eye would see it.
        add(name, centre + toward * (d + wide * 0.5), centre, (2.0 * (wide * 0.62 / d).atan()).to_degrees().min(60.0));
    }
    out
}
