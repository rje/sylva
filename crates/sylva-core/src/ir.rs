//! Flat Structure-of-Arrays (SoA) botanical IR shared across all growth solvers,
//! meshers, wind bakers, and USD exporters.

use crate::rng::LineageId;
use glam::{Mat4, Quat, Vec3};
use std::ops::Range;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash, Ord, PartialOrd)]
pub struct BranchId(pub u32);

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash, Ord, PartialOrd)]
pub struct ProtoId(pub u16);

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash, Ord, PartialOrd)]
pub struct BoneId(pub u16);

impl BoneId {
    pub const INVALID: Self = Self(u16::MAX);
    #[inline]
    pub const fn is_valid(self) -> bool {
        self.0 != u16::MAX
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum BranchRole {
    Trunk,
    Bough,
    Branch,
    Twig,
    Root,
    Whip,      // Weeping willow / pendulous shoot
    VineStem,
    Rachis,    // Palm / fern frond spine
    Deadwood,
}

#[derive(Clone, Debug, Default)]
pub struct BranchTable {
    pub lineage: Vec<LineageId>,
    pub parent: Vec<Option<BranchId>>,
    pub parent_t: Vec<f32>,
    pub order: Vec<u8>,
    pub role: Vec<BranchRole>,
    pub age: Vec<f32>,
    pub vigor: Vec<f32>,
    pub light_score: Vec<f32>,
    pub point_range: Vec<Range<u32>>,
    pub bone_id: Vec<BoneId>,
    /// True if the branch was naturally shed or pruned into a dead stub.
    pub dead: Vec<bool>,
    /// Upright walls that reach down from their line into the soil.
    pub wall: Vec<bool>,
    /// True if the branch was severed by a declarative `PrunePlane` edit and omitted from meshing.
    pub severed: Vec<bool>,

    // Contiguous spline/polyline buffers
    pub pos: Vec<Vec3>,
    pub radius: Vec<f32>,
    pub up_hint: Vec<Vec3>,
    pub arc_len: Vec<f32>,
}

impl BranchTable {
    pub fn len(&self) -> usize {
        self.lineage.len()
    }

    pub fn is_empty(&self) -> bool {
        self.lineage.is_empty()
    }

    #[allow(clippy::too_many_arguments)]
    pub fn push_branch(
        &mut self,
        lineage: LineageId,
        parent: Option<BranchId>,
        parent_t: f32,
        order: u8,
        role: BranchRole,
        age: f32,
        vigor: f32,
        light_score: f32,
        points: &[Vec3],
        radii: &[f32],
        up_hints: &[Vec3],
    ) -> BranchId {
        let id = BranchId(self.lineage.len() as u32);
        let start = self.pos.len() as u32;
        let mut s = 0.0f32;
        for i in 0..points.len() {
            if i > 0 {
                s += (points[i] - points[i - 1]).length();
            }
            self.pos.push(points[i]);
            self.radius.push(radii.get(i).copied().unwrap_or(0.01));
            self.up_hint.push(up_hints.get(i).copied().unwrap_or(Vec3::Y));
            self.arc_len.push(s);
        }
        let end = self.pos.len() as u32;

        self.lineage.push(lineage);
        self.parent.push(parent);
        self.parent_t.push(parent_t);
        self.order.push(order);
        self.role.push(role);
        self.age.push(age);
        self.vigor.push(vigor);
        self.light_score.push(light_score);
        self.point_range.push(start..end);
        self.bone_id.push(BoneId::INVALID);
        self.dead.push(false);
        self.wall.push(false);
        self.severed.push(false);
        id
    }

    #[inline]
    pub fn points(&self, id: BranchId) -> &[Vec3] {
        let r = self.point_range[id.0 as usize].clone();
        &self.pos[r.start as usize..r.end as usize]
    }

    #[inline]
    pub fn radii(&self, id: BranchId) -> &[f32] {
        let r = self.point_range[id.0 as usize].clone();
        &self.radius[r.start as usize..r.end as usize]
    }

    #[inline]
    pub fn radii_mut(&mut self, id: BranchId) -> &mut [f32] {
        let r = self.point_range[id.0 as usize].clone();
        &mut self.radius[r.start as usize..r.end as usize]
    }

    #[inline]
    pub fn arc_lens(&self, id: BranchId) -> &[f32] {
        let r = self.point_range[id.0 as usize].clone();
        &self.arc_len[r.start as usize..r.end as usize]
    }

    #[inline]
    pub fn up_hints(&self, id: BranchId) -> &[Vec3] {
        let r = self.point_range[id.0 as usize].clone();
        &self.up_hint[r.start as usize..r.end as usize]
    }

    /// Sample position, tangent, and radius along a branch at normalized `t` in `[0, 1]`.
    pub fn sample(&self, id: BranchId, t: f32) -> (Vec3, Vec3, f32) {
        let pts = self.points(id);
        let rads = self.radii(id);
        if pts.is_empty() {
            return (Vec3::ZERO, Vec3::Y, 0.01);
        }
        if pts.len() == 1 {
            return (pts[0], Vec3::Y, rads[0]);
        }
        let u = t.clamp(0.0, 1.0) * (pts.len() - 1) as f32;
        let idx = (u.floor() as usize).min(pts.len() - 2);
        let f = u - idx as f32;
        let (p, dir) = curve_at(pts, idx, f);
        let r = rads[idx] + (rads[idx + 1] - rads[idx]) * f;
        (p, dir.normalize_or((pts[idx + 1] - pts[idx]).normalize_or(Vec3::Y)), r)
    }
}

/// Point and direction on the smooth curve through `pts`, a fraction `t` along segment `i`.
///
/// Bark is drawn along this curve, so whatever grows on a branch has to be placed on it too. Directions at the
/// points allow for uneven spacing; ignoring that makes the curve loop back where a short segment meets a long one.
pub fn curve_at(pts: &[Vec3], i: usize, t: f32) -> (Vec3, Vec3) {
    let (p1, p2) = (pts[i], pts[i + 1]);
    let len = p1.distance(p2).max(1e-6);
    let slope = |j: usize| -> Vec3 {
        let step = |a: usize| (pts[a + 1] - pts[a], pts[a].distance(pts[a + 1]).max(1e-6));
        let ends = |a: usize| step(a).0 / step(a).1;
        if j == 0 {
            return ends(0);
        }
        if j + 1 == pts.len() {
            return ends(j - 1);
        }
        let ((d0, h0), (d1, h1)) = (step(j - 1), step(j));
        (d0 * (h1 / h0) + d1 * (h0 / h1)) / (h0 + h1)
    };
    let (m1, m2) = (slope(i) * len, slope(i + 1) * len);
    let (t2, t3) = (t * t, t * t * t);
    let p = p1 + (p2 - p1) * (3.0 * t2 - 2.0 * t3) + m1 * (t3 - 2.0 * t2 + t) + m2 * (t3 - t2);
    let d = (p2 - p1) * (6.0 * t - 6.0 * t2) + m1 * (3.0 * t2 - 4.0 * t + 1.0) + m2 * (3.0 * t2 - 2.0 * t);
    (p, d)
}

/// What the season's chance does to the colour of a placed part, its wood included.
pub fn instance_tint(seasonal_tint: f32) -> Vec3 {
    let t = seasonal_tint * 2.0 - 1.0;
    Vec3::new(1.0 + t * 0.16, 1.0 + t * 0.07, 1.0 - t * 0.10)
}

#[derive(Clone, Debug, Default)]
pub struct OrganInstanceTable {
    pub lineage: Vec<LineageId>,
    pub proto_id: Vec<ProtoId>,
    pub host_branch: Vec<BranchId>,
    pub host_t: Vec<f32>,
    pub position: Vec<Vec3>,
    pub orientation: Vec<Quat>,
    pub scale: Vec<Vec3>,
    pub age: Vec<f32>,
    pub seasonal_tint: Vec<f32>,
    pub wind_phase: Vec<f32>,
    /// 0.0 = deepest shaded interior, 1.0 = sun-exposed outer shell.
    pub occlusion_rank: Vec<f32>,
    pub bone_id: Vec<BoneId>,
    /// Share of the open sky's light that arrives, see `open_to_sky`. Empty where it was not measured.
    pub sky: Vec<glam::Vec4>,
    /// What a look multiplies the colour of each part by, beside `seasonal_tint`. Empty without a look.
    pub tint: Vec<Vec3>,
}

impl OrganInstanceTable {
    /// What the colour of a placed part is multiplied by.
    pub fn colour(&self, i: usize) -> Vec3 {
        instance_tint(self.seasonal_tint[i]) * self.tint.get(i).copied().unwrap_or(Vec3::ONE)
    }

    pub fn len(&self) -> usize {
        self.lineage.len()
    }

    pub fn is_empty(&self) -> bool {
        self.lineage.is_empty()
    }

    #[allow(clippy::too_many_arguments)]
    pub fn push(
        &mut self,
        lineage: LineageId,
        proto_id: ProtoId,
        host_branch: BranchId,
        host_t: f32,
        position: Vec3,
        orientation: Quat,
        scale: Vec3,
        age: f32,
        seasonal_tint: f32,
        wind_phase: f32,
        occlusion_rank: f32,
        bone_id: BoneId,
    ) {
        self.lineage.push(lineage);
        self.proto_id.push(proto_id);
        self.host_branch.push(host_branch);
        self.host_t.push(host_t);
        self.position.push(position);
        self.orientation.push(orientation);
        self.scale.push(scale);
        self.age.push(age);
        self.seasonal_tint.push(seasonal_tint);
        self.wind_phase.push(wind_phase);
        self.occlusion_rank.push(occlusion_rank);
        self.bone_id.push(bone_id);
    }

    /// Leaves only the parts numbered in `keep`, in that order.
    pub fn keep(&mut self, keep: &[usize]) {
        macro_rules! pick {
            ($($field:ident)*) => { $(self.$field = keep.iter().map(|&i| self.$field[i]).collect();)* };
        }
        pick!(lineage proto_id host_branch host_t position orientation scale age seasonal_tint wind_phase occlusion_rank bone_id);
        if !self.sky.is_empty() {
            pick!(sky);
        }
        if !self.tint.is_empty() {
            pick!(tint);
        }
    }

    #[inline]
    pub fn matrix(&self, idx: usize) -> Mat4 {
        Mat4::from_scale_rotation_translation(
            self.scale[idx],
            self.orientation[idx],
            self.position[idx],
        )
    }
}

#[derive(Clone, Debug)]
pub struct PrototypeSpec {
    pub id: ProtoId,
    pub name: String,
    pub light_exposure: f32,
    pub vigor: f32,
    pub droop: f32,
    pub seed: u64,
}

#[derive(Clone, Debug, Default)]
pub struct SkeletonRig {
    pub names: Vec<String>,
    pub parents: Vec<i32>, // -1 for root
    pub rest_local: Vec<Mat4>,
    pub bind_world: Vec<Mat4>,
    pub mass_kg: Vec<f32>,
    pub center_of_mass: Vec<Vec3>,
    pub wind_area_m2: Vec<f32>,
    pub stiffness: Vec<f32>,
    pub branch_order: Vec<u8>,
    /// Per-branch ordered `(t, BoneId)` bone chain for multi-bone primary boughs (smooth 2-bone skinning & zero unused distal bones).
    pub branch_bone_chains: Vec<Vec<(f32, BoneId)>>,
}

impl SkeletonRig {
    pub fn len(&self) -> usize {
        self.names.len()
    }

    pub fn is_empty(&self) -> bool {
        self.names.is_empty()
    }

    /// Recompute `rest_local` directly from `bind_world` (`parent_bind^-1 * child_bind`)
    /// so `accum(restTransforms) == bindTransforms` to floating-point precision for every bone.
    pub fn recompute_rest_from_bind(&mut self) {
        let n = self.bind_world.len();
        if self.parents.len() != n {
            return;
        }
        self.rest_local.resize(n, Mat4::IDENTITY);
        for i in 0..n {
            let p = self.parents[i];
            if p >= 0 && (p as usize) < n {
                self.rest_local[i] = self.bind_world[p as usize].inverse() * self.bind_world[i];
            } else {
                self.rest_local[i] = self.bind_world[i];
            }
        }
    }
}

#[derive(Clone, Debug)]
pub struct SurfaceDetail {
    pub kind: String,
    pub branch: BranchId,
    pub t: f32,
    pub angle: f32,
    pub scale: f32,
}

/// How a placed part of a plant built from parts hangs on its limb.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Hold {
    /// As a twig: it turns a little about its foot, or bends along its own line if it has one.
    #[default]
    Twig,
    /// As one piece with the limb, such as a pad that bears others.
    Firm,
    /// It is the limb.
    Limb,
}

/// The limbs of a plant built from parts, for the wind and for collisions. `PlantGraph::branches` holds only an axis then, because
/// its bark cannot be drawn again from centre lines.
#[derive(Clone, Debug, Default)]
pub struct Limbs {
    pub branches: BranchTable,
    /// For each placed part: the limb it sits on, where, and how.
    pub organs: Vec<(Option<BranchId>, f32, Hold)>,
    /// The same place for each vertex of the body. Emptied once the wind has it.
    pub body: Vec<Option<(BranchId, f32)>>,
}

/// A saw cut through an upright tree. Bark is drawn on the whole tree and then cut, so that its colours and patterns stay in place.
#[derive(Clone, Copy, Debug)]
pub struct SawCut {
    /// On the axis of the trunk.
    pub at: Vec3,
    /// Out of the stump.
    pub normal: Vec3,
    /// How the part above comes to lie. Without it the part below is meant.
    pub laid: Option<(Quat, Vec3)>,
}

#[derive(Clone, Debug)]
pub struct Standing {
    pub graph: PlantGraph,
    pub cut: SawCut,
}

/// What the graph of a tree says about its bark.
#[derive(Clone, Debug)]
pub struct WoodLook {
    /// Two formulas: how far it stands out from the plain limb, in metres, and its colour.
    pub says: crate::formula::Field,
    /// How far the bark of the trunk is from its middle line, in metres; `r` is what the line says.
    pub wide: Option<crate::formula::Field>,
    /// How far that goes on the trunk, in metres.
    pub deep: f32,
    /// How wide the seam is where a limb meets what carries it, in metres. At 0 it stays a piece of its own that hardly swells there.
    pub soft: Option<crate::formula::Field>,
    /// How far up the trunk is one solid with its limbs, in metres, and how far a second solid above that goes. `y` is the height
    /// of the lowest limb, or 0.
    pub high: [Option<crate::formula::Field>; 2],
    /// How many sides the trunk has at least; 0 leaves it to the mesher.
    pub sides: usize,
}

/// A thing that is set into the bark: a curl of it, a burr, a cushion of moss.
#[derive(Clone, Debug)]
pub struct SetPiece {
    /// Seen from its foot, turned as it stands. Its picture coordinates are metres.
    pub mesh: std::sync::Arc<crate::MeshData>,
    /// The middle of the limb below its foot, the way out from there, and how thick the plain limb is.
    pub mid: Vec3,
    pub out: Vec3,
    pub radius: f32,
    /// 0 on the trunk.
    pub level: u8,
}

#[derive(Clone, Debug, Default)]
pub struct PlantGraph {
    pub species_id: String,
    pub species_seed: u64,
    pub bounds_min: Vec3,
    pub bounds_max: Vec3,
    pub branches: BranchTable,
    pub wood: Option<std::sync::Arc<WoodLook>>,
    /// What becomes one with the bark, once that is made.
    pub set: Vec<SetPiece>,
    pub limbs: Option<Limbs>,
    pub organs: OrganInstanceTable,
    pub prototypes: Vec<PrototypeSpec>,
    pub skeleton: SkeletonRig,
    pub details: Vec<SurfaceDetail>,
    /// Crown height captured before declarative `[[edits]]` (anchors PrunePlane overlay accurately).
    pub unpruned_height: f32,
    /// For a stump or a felled tree: the tree it was cut from.
    pub standing: Option<std::sync::Arc<Standing>>,
    /// How much shorter than the recipe's this plant's twigs are, `[0, 1)`: a sapling bears the same needles and leaves as
    /// an old tree, on shorter shoots.
    pub youth: f32,
    /// Side of the square, for ground cover (m).
    pub patch: Option<f32>,
}

impl PlantGraph {
    /// Largest share of the picture's height that the plant's height fills at each detail level and the impostor. Of ground cover the
    /// width counts in place of the height, so it gives lower numbers.
    pub fn lod_sizes(&self) -> [f32; 5] {
        let flat = self.patch.map_or(1.0, |wide| (self.height() / wide).min(1.0));
        crate::LOD_SCREEN_SIZES.map(|s| s * flat)
    }

    pub fn recompute_bounds(&mut self) {
        let mut min = Vec3::splat(f32::INFINITY);
        let mut max = Vec3::splat(f32::NEG_INFINITY);
        for bi in 0..self.branches.len() {
            if self.branches.severed.get(bi).copied().unwrap_or(false) {
                continue;
            }
            let r = self.branches.point_range[bi].clone();
            for pi in r.start as usize..r.end as usize {
                let p = self.branches.pos[pi];
                let rad = self.branches.radius[pi];
                min = min.min(p - Vec3::splat(rad));
                max = max.max(p + Vec3::splat(rad));
            }
        }
        for (p, s) in self.organs.position.iter().zip(self.organs.scale.iter()) {
            let pad = s.max_element() * 0.85;
            min = min.min(*p - Vec3::splat(pad));
            max = max.max(*p + Vec3::splat(pad));
        }
        if !min.is_finite() {
            min = Vec3::new(-1.0, 0.0, -1.0);
            max = Vec3::new(1.0, 2.0, 1.0);
        }
        self.bounds_min = min;
        self.bounds_max = max;
    }

    pub fn height(&self) -> f32 {
        (self.bounds_max.y - self.bounds_min.y).max(0.01)
    }

    pub fn center(&self) -> Vec3 {
        (self.bounds_min + self.bounds_max) * 0.5
    }
}
