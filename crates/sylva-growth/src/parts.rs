//! Shared by the growth models: twig kinds, twig placement, taper.

use glam::{Quat, Vec3};
use sylva_core::{BoneId, BranchId, LineageId, LineageRng, PlantGraph, ProtoId, PrototypeSpec, SpeciesRecipe, TwigKind};

/// Prototype ids of one kind of twig.
#[derive(Clone, Copy)]
pub struct Pool {
    first: u16,
    count: u16,
}

impl Pool {
    /// A twig that grew in about this much light; prototypes are stored from shaded to sunlit.
    pub fn pick(self, light: f32, rng: &mut LineageRng) -> ProtoId {
        let at = (light + 0.18 * rng.signed()).clamp(0.0, 0.999) * f32::from(self.count);
        ProtoId(self.first + at as u16)
    }

    /// The twig that grew in the amount of light closest to this, and that amount.
    pub fn nearest(self, light: f32) -> (ProtoId, f32) {
        let i = ((light * f32::from(self.count)) as u16).min(self.count - 1);
        (ProtoId(self.first + i), (f32::from(i) + 0.5) / f32::from(self.count))
    }
}

pub struct Kinds(Vec<(TwigKind, Pool)>);

impl Kinds {
    pub fn of(&self, kind: TwigKind) -> Pool {
        self.0.iter().find(|k| k.0 == kind).unwrap_or(&self.0[0]).1
    }
}

/// Fills `graph.prototypes` with the recipe's number of twigs, split into kinds by `mix` (at least one each).
pub fn prototypes(graph: &mut PlantGraph, recipe: &SpeciesRecipe, root: LineageId, mix: &[(TwigKind, f32)]) -> Kinds {
    let total = f32::from(recipe.foliage.prototype_count.clamp(4, 32));
    let mut kinds = Vec::new();
    for (kind, share) in mix {
        let (first, count) = (graph.prototypes.len() as u16, (total * share).round().max(1.0) as u16);
        for i in 0..count {
            let id = first + i;
            let mut r = root.child(u32::from(id), 0x7716).rng(1);
            graph.prototypes.push(PrototypeSpec {
                id: ProtoId(id),
                name: format!("Twig_{id:02}"),
                light_exposure: (f32::from(i) + 0.5) / f32::from(count),
                vigor: r.range(0.0, 1.0),
                droop: r.range(0.0, 1.0),
                seed: root.child(u32::from(id), 0x7717).0,
                kind: *kind,
            });
        }
        kinds.push((*kind, Pool { first, count }));
    }
    Kinds(kinds)
}

pub struct Placed {
    pub proto: ProtoId,
    pub lineage: LineageId,
    pub branch: BranchId,
    /// Position along the branch.
    pub t: f32,
    pub turn: Quat,
    pub size: f32,
    pub light: f32,
}

/// Puts a twig on a branch.
pub fn place(graph: &mut PlantGraph, o: Placed) {
    let (at, _, _) = graph.branches.sample(o.branch, o.t);
    let mut r = o.lineage.rng(0x9A);
    graph.organs.push(
        o.lineage, o.proto, o.branch, o.t, at, o.turn, Vec3::splat(o.size.max(0.05)), 0.75 + 0.25 * r.next_f32(), r.next_f32(),
        r.range(0.0, std::f32::consts::TAU), (0.6 * o.light + 0.4 * o.t).clamp(0.0, 1.0), BoneId::INVALID,
    );
}

/// `n` radii from `r0` to `r1`; `power` below 1 keeps a branch thick for longer.
pub fn radius_along(n: usize, r0: f32, r1: f32, power: f32) -> Vec<f32> {
    (0..n).map(|i| r1.min(r0) + (r0 - r1).max(0.0) * (1.0 - i as f32 / (n - 1).max(1) as f32).powf(power)).collect()
}
