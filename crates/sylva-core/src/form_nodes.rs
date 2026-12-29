//! The text of a node graph. What the operations mean is in `sylva-mesh/src/nodes`, and `docs/plans/nodes.md` has the design.

use crate::formula::{Formula, num};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::Arc;

type Res<T> = Result<T, String>;

/// Named blocks. A table with an `op` is a block; one without is a group of blocks, whose result is its block `out`.
pub type NodeGraph = BTreeMap<String, NodeInput>;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum NodeInput {
    Flag(bool),
    Number(f32),
    /// A formula, or another block by `@name`.
    Text(String),
    /// Two numbers: every plant draws one between them. Three: a colour or a place. Pairs: values along `t`.
    List(Vec<NodeInput>),
    Table(NodeGraph),
}

/// The operations and their inputs. Every block also takes `when`.
pub const OPS: [(&str, &[&str]); 13] = [
    ("line", &["length", "steps", "rise", "veer", "start", "shift", "thick", "count", "wide", "low", "twist"]),
    ("path", &["through", "thick"]),
    ("trace", &["on", "along", "round", "side", "steps", "count", "thick"]),
    ("sweep", &["line", "profile", "radius", "angle", "sides", "rings", "step", "panels", "dome", "thick", "open", "pace"]),
    ("sheet", &["line", "left", "right", "fold", "across", "scan", "ear", "back", "mirror"]),
    ("push", &["what", "by", "along", "lift"]),
    ("paint", &["what", "colour", "uv", "to", "picture", "tile", "relief", "rough", "tint"]),
    ("fill", &["inside", "low", "high", "cell"]),
    ("wear", &["what", "steps", "soft", "hollows"]),
    ("points", &["on", "at", "count", "spacing", "apart", "where", "from", "face"]),
    ("pack", &["size", "piece", "gap", "depth"]),
    ("copy", &["what", "at", "size", "turn", "lean", "roll", "sink", "pick", "variants", "with", "where", "tint", "fuse", "called", "still"]),
    ("join", &["of"]),
];

/// Inputs that take a word as it is.
const WORDS: [&str; 3] = ["scan", "to", "called"];

/// What every graph is given, besides the names in `[individuals]`.
pub const GIVEN: [&str; 12] = ["height", "trunk_radius", "crown_radius", "age", "spring", "summer", "autumn", "winter", "base", "crevice", "leaf", "accent"];

/// A formula from however it is written.
pub fn read(input: &NodeInput) -> Res<Formula> {
    let list = |l: &[NodeInput]| l.iter().map(read).collect::<Res<Vec<_>>>();
    Ok(match input {
        NodeInput::Flag(b) => num(f32::from(u8::from(*b))),
        NodeInput::Number(v) => num(*v),
        NodeInput::Text(t) => Formula::parse(t)?,
        NodeInput::List(l) if l.len() > 1 && l.iter().all(|k| matches!(k, NodeInput::List(p) if p.len() == 2)) => {
            let keys = l.iter().map(|k| match k {
                NodeInput::List(p) => match &p[0] {
                    NodeInput::Number(t) => Ok((*t, read(&p[1])?)),
                    _ => Err("the first of each pair must be a number".to_string()),
                },
                _ => unreachable!(),
            });
            Formula::Keys(Box::new(Formula::Var(crate::formula::T)), Arc::new(keys.collect::<Res<_>>()?))
        }
        NodeInput::List(l) if l.len() == 2 => Formula::Draw(0, Box::new(<[Formula; 2]>::try_from(list(l)?).unwrap())),
        NodeInput::List(l) if l.len() == 3 => Formula::Op(crate::formula::Op::Rgb, list(l)?),
        _ => return Err("this is neither a number nor a formula, a range, a colour or pairs along `t`".into()),
    })
}

/// The operation of a block and its inputs; nothing for a group.
pub fn op_of(node: &NodeInput) -> Option<(&str, &NodeGraph)> {
    let NodeInput::Table(t) = node else { return None };
    match t.get("op") {
        Some(NodeInput::Text(op)) => Some((op, t)),
        _ => None,
    }
}


/// "; did you mean ...?", if one of the names is close.
pub fn like<'a>(name: &str, known: impl Iterator<Item = &'a str>) -> String {
    let far = |k: &str| {
        let (a, b): (Vec<char>, Vec<char>) = (k.chars().collect(), name.chars().collect());
        let mut row: Vec<usize> = (0..=b.len()).collect();
        for i in 1..=a.len() {
            let mut last = std::mem::replace(&mut row[0], i);
            for j in 1..=b.len() {
                let new = (last + usize::from(a[i - 1] != b[j - 1])).min(row[j] + 1).min(row[j - 1] + 1);
                last = std::mem::replace(&mut row[j], new);
            }
        }
        row[b.len()]
    };
    known.map(|k| (far(k), k)).min().filter(|n| n.0 <= 2).map_or(String::new(), |n| format!("; did you mean `{}`?", n.1))
}

/// Looks for mistakes in the text of a graph: unknown operations, inputs and names, formulas that make no sense, and circles.
/// `own` are the names that the recipe gives beside [`GIVEN`].
pub fn check<'a>(graph: &'a NodeGraph, own: impl Iterator<Item = &'a str>) -> Res<()> {
    let mut given: Vec<&str> = GIVEN.into_iter().chain(own).collect();
    // A value handed in by one caller is taken to be there for all.
    handed(graph, &mut given);
    if !matches!(graph.get("out"), Some(NodeInput::Table(_))) {
        return Err("nodes: a graph needs a block `out`".into());
    }
    look(graph, &mut vec![], &given, "nodes")?;
    graph.iter().try_for_each(|(name, node)| loops(graph, &[], &mut Vec::new(), node).map_err(|e| format!("nodes.{name}: {e}")))
}

fn handed<'a>(group: &'a NodeGraph, out: &mut Vec<&'a str>) {
    for node in group.values() {
        if let NodeInput::Table(t) = node {
            match (op_of(node), t.get("with")) {
                (Some(_), Some(NodeInput::Table(w))) => out.extend(w.keys().map(String::as_str)),
                (Some(_), _) => {}
                (None, _) => handed(t, out),
            }
        }
    }
}

fn look<'a>(group: &'a NodeGraph, above: &mut Vec<&'a NodeGraph>, given: &[&str], path: &str) -> Res<()> {
    above.push(group);
    for (name, node) in group {
        let path = format!("{path}.{name}");
        if let Some((op, inputs)) = op_of(node) {
            let Some((_, known)) = OPS.iter().find(|o| o.0 == op) else {
                return Err(format!("{path}: no operation is called `{op}`{}", like(op, OPS.iter().map(|o| o.0))));
            };
            for (input, value) in inputs.iter().filter(|i| i.0 != "op") {
                if input != "when" && !known.contains(&input.as_str()) {
                    return Err(format!("{path}: `{op}` has no input `{input}`{}; it takes {}", like(input, known.iter().copied()), known.join(", ")));
                }
                if !WORDS.contains(&input.as_str()) {
                    texts(value, above, given).map_err(|e| format!("{path}.{input}: {e}"))?;
                }
            }
        } else if let NodeInput::Table(inner) = node {
            if !matches!(inner.get("out"), Some(NodeInput::Table(_))) {
                return Err(format!("{path}: a table is a block with an `op`, or a group with a block `out`"));
            }
            look(inner, above, given, &path)?;
        } else {
            texts(node, above, given).map_err(|e| format!("{path}: {e}"))?;
        }
    }
    above.pop();
    Ok(())
}

/// Every text in a value: `@name` must be a thing, all else a formula whose names exist.
fn texts(value: &NodeInput, above: &[&NodeGraph], given: &[&str]) -> Res<()> {
    let known = || above.iter().flat_map(|g| g.keys()).map(String::as_str);
    match value {
        NodeInput::Flag(_) | NodeInput::Number(_) => Ok(()),
        NodeInput::List(l) => l.iter().try_for_each(|v| texts(v, above, given)),
        NodeInput::Table(t) => t.values().try_for_each(|v| texts(v, above, given)),
        NodeInput::Text(t) => {
            if let Some(name) = t.strip_prefix('@') {
                return match above.iter().rev().find_map(|g| g.get(name)) {
                    Some(NodeInput::Table(_)) => Ok(()),
                    Some(_) => Err(format!("`{name}` is a number, not a thing")),
                    None => Err(format!("nothing is called `{name}`{}", like(name, known()))),
                };
            }
            let mut names = Vec::new();
            let f = Formula::parse(t)?;
            f.names(&mut names);
            for name in names {
                match above.iter().rev().find_map(|g| g.get(name)) {
                    _ if given.contains(&name) => {}
                    Some(NodeInput::Table(_)) => return Err(format!("`{name}` makes a thing, not a number")),
                    Some(_) => {}
                    None => return Err(format!("nothing is called `{name}`{}", like(name, known().chain(given.iter().copied())))),
                }
            }
            Ok(())
        }
    }
}

/// Every block's references, so that blocks which need each other are refused and not run for ever.
fn loops(group: &NodeGraph, above: &[(&str, &NodeGraph)], path: &mut Vec<*const NodeInput>, node: &NodeInput) -> Res<()> {
    fn texts<'a>(n: &'a NodeInput, out: &mut Vec<&'a str>) {
        match n {
            NodeInput::Text(t) => out.push(t),
            NodeInput::List(l) => l.iter().for_each(|n| texts(n, out)),
            NodeInput::Table(t) => t.values().for_each(|n| texts(n, out)),
            _ => {}
        }
    }
    if path.contains(&std::ptr::from_ref(node)) {
        return Err("blocks need each other in a circle".into());
    }
    path.push(node);
    let mut inside: Vec<(&str, &NodeGraph)> = above.to_vec();
    inside.push(("", group));
    if let NodeInput::Table(t) = node && op_of(node).is_none() {
        for n in t.values() {
            loops(t, &inside, path, n)?;
        }
    } else {
        let mut all = Vec::new();
        texts(node, &mut all);
        for text in all {
            for word in text.split(|c: char| !(c.is_alphanumeric() || c == '_' || c == '@')).filter(|w| !w.is_empty()) {
                let name = word.trim_start_matches('@');
                if let Some(at) = inside.iter().rposition(|g| g.1.contains_key(name)) && std::ptr::from_ref(&inside[at].1[name]) != std::ptr::from_ref(node) {
                    loops(inside[at].1, &inside[..at], path, &inside[at].1[name])?;
                }
            }
        }
    }
    path.pop();
    Ok(())
}
