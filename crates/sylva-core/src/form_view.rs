//! A node graph as something to look at and change by hand: cards with a place, and the text of their inputs.

use crate::form_nodes::{NodeGraph, NodeInput, bare, inputs_of, is_value, op_of, uses};
use std::collections::{BTreeMap, BTreeSet};

pub const WIDE: f32 = 184.0;
pub const HEAD: f32 = 26.0;
pub const ROW: f32 = 17.0;
const GAP: [f32; 2] = [56.0, 16.0];

/// One block, group or named value of a graph.
pub struct Card {
    pub name: String,
    /// The operation; `group` or `formula` for those that have none.
    pub op: String,
    pub value: bool,
    pub ports: Vec<Port>,
    /// Upper left corner.
    pub at: [f32; 2],
}

/// An input that has been set, or what a group takes from outside.
pub struct Port {
    pub name: String,
    pub text: String,
    /// Blocks of the same graph that it uses.
    pub from: Vec<String>,
}

impl Card {
    pub fn tall(&self) -> f32 {
        HEAD + ROW * self.ports.len() as f32 + 6.0
    }

    /// Where the wire into a port ends.
    pub fn inlet(&self, port: usize) -> [f32; 2] {
        [self.at[0], self.at[1] + HEAD + ROW * (port as f32 + 0.5)]
    }

    pub fn outlet(&self) -> [f32; 2] {
        [self.at[0] + WIDE, self.at[1] + HEAD * 0.5]
    }
}

/// What an operation does, in a sentence.
pub fn about(op: &str) -> &'static str {
    match op {
        "line" => "Walks forward and turns on the way: arcs, coils, wandering stems.",
        "curve" => "A line through given places.",
        "project" => "Draws lines on a surface.",
        "points" => "Picks places: on a line or surface, in rows and spirals, or evenly spread.",
        "sweep" => "Carries a cross-section along a line.",
        "revolve" => "Turns an outline round the upright axis.",
        "sheet" => "A thin blade along a line, with its own outline and fold.",
        "solid" => "Fills wherever a value is above zero.",
        "bend" => "Lays an upright thing along a line.",
        "fit" => "Makes lines or points as wide and as high as asked.",
        "reach" => "Wood from feet to goals, forking on the way.",
        "displace" => "Moves a surface by a value.",
        "wear" => "Rounds what sticks out of a solid, soft places first.",
        "voronoi" => "Divides a face into pieces that fit together.",
        "copy" => "Puts things at points. Each copy can be handed values of its own.",
        "merge" => "Several things as one.",
        "part" => "Names a thing for the export, or keeps it still in the wind.",
        "paint" => "Sets colour, roughness and fine relief.",
        "pattern" => "Noise, ridges, cells or flakes, in metres.",
        "measure" => "Reads a fact: height, facing, place along a line, distance to a thing, hollows.",
        "ramp" => "A value drawn as a curve.",
        "random" => "Another value for each copy, or for each run of the group.",
        "mix" => "Blends two values by a third.",
        "group" => "A part of the graph with values of its own. Its result is its block `out`.",
        _ => "A formula.",
    }
}

/// An input as one would type it.
pub fn show(n: &NodeInput) -> String {
    match n {
        NodeInput::Text(t) => t.clone(),
        _ => quoted(n),
    }
}

fn quoted(n: &NodeInput) -> String {
    match n {
        NodeInput::Flag(b) => b.to_string(),
        NodeInput::Number(v) => v.to_string(),
        NodeInput::Text(t) => format!("\"{t}\""),
        NodeInput::List(l) => format!("[{}]", l.iter().map(quoted).collect::<Vec<_>>().join(", ")),
        NodeInput::Table(t) => format!("{{ {} }}", t.iter().map(|(k, n)| format!("{k} = {}", quoted(n))).collect::<Vec<_>>().join(", ")),
    }
}

/// Reads what [`show`] writes: a number, a list or table as in a recipe, or else a formula or a block's name.
pub fn typed(text: &str) -> Result<NodeInput, String> {
    let text = text.trim();
    if let Ok(v) = text.parse::<f32>() {
        return Ok(NodeInput::Number(v));
    }
    if text.starts_with(['[', '{']) || matches!(text, "true" | "false") {
        let t: NodeGraph = toml::from_str(&format!("x = {text}")).map_err(|e| e.message().to_string())?;
        return t.into_values().next().ok_or("this is empty".into());
    }
    Ok(NodeInput::Text(text.into()))
}

/// The graph inside the groups of `path`.
pub fn inside<'a>(graph: &'a NodeGraph, path: &[String]) -> Option<&'a NodeGraph> {
    path.iter().try_fold(graph, |g, n| match g.get(n) {
        Some(NodeInput::Table(t)) if op_of(&g[n]).is_none() => Some(t),
        _ => None,
    })
}

pub fn inside_mut<'a>(graph: &'a mut NodeGraph, path: &[String]) -> Option<&'a mut NodeGraph> {
    path.iter().try_fold(graph, |g, n| match g.get_mut(n) {
        Some(NodeInput::Table(t)) => Some(t),
        _ => None,
    })
}

/// Names that a group uses and does not have itself.
fn asks(group: &NodeGraph) -> BTreeSet<String> {
    let of = |n: &NodeInput| match n {
        NodeInput::Table(t) if op_of(n).is_none() => asks(t),
        n => uses(n).into_iter().collect(),
    };
    group.values().flat_map(of).filter(|n| !group.contains_key(n)).collect()
}

/// The blocks of one graph, those that others need to the left of them.
pub fn cards(group: &NodeGraph) -> Vec<Card> {
    let known = |names: Vec<String>, own: &str| {
        let mut l: Vec<String> = names.into_iter().filter(|n| group.contains_key(n) && n != own).collect();
        l.sort();
        l.dedup();
        l
    };
    let mut all: Vec<Card> = group
        .iter()
        .map(|(name, node)| {
            let (op, ports) = match (op_of(node), node) {
                (Some((op, inputs)), _) => {
                    let order = inputs_of(op).unwrap_or(&[]);
                    let rank = |i: &str| order.iter().position(|o| bare(o) == i).unwrap_or(99);
                    let mut l: Vec<_> = inputs.iter().filter(|i| i.0 != "op").collect();
                    l.sort_by_key(|i| rank(i.0));
                    let port = |(k, n): (&String, &NodeInput)| {
                        let word = order.iter().any(|o| o.starts_with('=') && bare(o) == k);
                        Port { name: k.clone(), text: show(n), from: if word { vec![] } else { known(uses(n), name) } }
                    };
                    (op.to_string(), l.into_iter().map(port).collect())
                }
                (None, NodeInput::Table(t)) => ("group".into(), known(asks(t).into_iter().collect(), name).into_iter().map(|n| Port { name: n.clone(), text: String::new(), from: vec![n] }).collect()),
                _ => ("formula".into(), vec![Port { name: String::new(), text: show(node), from: known(uses(node), name) }]),
            };
            Card { name: name.clone(), op, value: is_value(node), ports, at: [0.0; 2] }
        })
        .collect();
    place(&mut all);
    all
}

fn place(all: &mut [Card]) {
    let ids: BTreeMap<String, usize> = all.iter().enumerate().map(|(i, c)| (c.name.clone(), i)).collect();
    let from: Vec<Vec<usize>> = all.iter().map(|c| c.ports.iter().flat_map(|p| &p.from).map(|n| ids[n]).collect()).collect();
    // How many steps each is from the end, at most. No graph that was read has circles; the bound is for one being edited.
    let mut far = vec![0usize; all.len()];
    for _ in 0..all.len() {
        let mut moved = false;
        for (i, l) in from.iter().enumerate() {
            for &j in l {
                if far[j] < far[i] + 1 && far[i] < all.len() {
                    far[j] = far[i] + 1;
                    moved = true;
                }
            }
        }
        if !moved {
            break;
        }
    }
    let last = far.iter().copied().max().unwrap_or(0);
    let mut columns: Vec<Vec<usize>> = vec![vec![]; last + 1];
    far.iter().enumerate().for_each(|(i, f)| columns[last - f].push(i));
    let mut beside: Vec<Vec<usize>> = from.clone();
    from.iter().enumerate().for_each(|(i, l)| l.iter().for_each(|&j| beside[j].push(i)));
    let mut y = vec![0.0f32; all.len()];
    // Each card moves toward its neighbours; those of a column then make room for each other.
    for round in 0..24 {
        let order: Vec<usize> = if round % 2 == 0 { (0..=last).rev().collect() } else { (0..=last).collect() };
        for c in order {
            let l = &mut columns[c];
            if round > 0 {
                for &i in l.iter() {
                    if !beside[i].is_empty() {
                        y[i] = beside[i].iter().map(|&j| y[j]).sum::<f32>() / beside[i].len() as f32;
                    }
                }
            }
            l.sort_by(|a, b| y[*a].total_cmp(&y[*b]).then(a.cmp(b)));
            let tall = |i: usize| all[i].tall() + GAP[1];
            let want: f32 = l.iter().map(|&i| y[i]).sum::<f32>() / l.len().max(1) as f32;
            let mut at = want - l.iter().map(|&i| tall(i)).sum::<f32>() * 0.5;
            for &i in l.iter() {
                y[i] = at + tall(i) * 0.5;
                at += tall(i);
            }
        }
    }
    let top = (0..all.len()).map(|i| y[i] - all[i].tall() * 0.5).fold(f32::INFINITY, f32::min);
    for (i, c) in all.iter_mut().enumerate() {
        c.at = [(last - far[i]) as f32 * (WIDE + GAP[0]), y[i] - c.tall() * 0.5 - top];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cards_stand_apart_and_wires_run_to_the_right() {
        let recipe = crate::SpeciesRecipe::from_toml(include_str!("../../../recipes/sword_fern.toml")).unwrap();
        let graph = recipe.nodes.unwrap();
        for path in [vec![], vec!["frond".to_string()], vec!["frond".to_string(), "leaflet".to_string()]] {
            let all = cards(inside(&graph, &path).unwrap());
            for (i, c) in all.iter().enumerate() {
                for d in &all[..i] {
                    assert!((c.at[0] - d.at[0]).abs() >= WIDE || c.at[1] >= d.at[1] + d.tall() || d.at[1] >= c.at[1] + c.tall(), "{} lies on {}", c.name, d.name);
                }
                for name in c.ports.iter().flat_map(|p| &p.from) {
                    assert!(all.iter().find(|d| d.name == *name).unwrap().outlet()[0] < c.at[0], "{name} to {}", c.name);
                }
            }
        }
    }

    #[test]
    fn what_is_shown_can_be_typed_again() {
        for text in ["0.25", "2 * x + cracks", "@stem", "[0.2, 0.7]", "[[0, 1], [0.5, \"2 * wide\"], [1, 0]]", "{ a = 0.5, t = \"rand(0, 1)\" }", "true"] {
            assert_eq!(show(&typed(text).unwrap()), text);
        }
        assert!(typed("[1, 2").is_err());
    }
}
