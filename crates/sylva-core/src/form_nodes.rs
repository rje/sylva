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

/// The operations that make and change things, and their inputs. `@` marks an input that takes a thing, `=` one that takes a word;
/// all others take values. Every block also takes `when`.
pub const OPS: [(&str, &[&str]); 23] = [
    ("line", &["length", "steps", "rise", "veer", "start", "shift", "thick", "count", "wide", "low", "twist", "toward", "pull", "until", "@from", "way", "high", "stop"]),
    ("curve", &["through", "thick", "steps"]),
    ("project", &["@on", "along", "round", "side", "steps", "count", "thick"]),
    ("reach", &["@from", "@to", "thick", "split", "crook", "step", "low"]),
    ("grow", &["@from", "@to", "step", "see", "near", "toward", "flat", "crook", "where", "sprout", "thick", "shoulder", "ease", "keep"]),
    ("points", &["@on", "at", "count", "spacing", "apart", "where", "from", "face"]),
    ("sweep", &["@line", "radius", "angle", "sides", "rings", "step", "panels", "dome", "open", "pace", "section", "join", "soft", "high"]),
    ("revolve", &["@line", "radius", "angle", "sides", "panels", "thick", "open"]),
    ("sheet", &["@line", "left", "right", "fold", "across", "=scan", "ear", "back", "mirror", "columns", "pace", "ahead", "lift", "rings", "cuts", "cut", "gap", "tips", "droop"]),
    ("bend", &["@what", "@along"]),
    ("fit", &["@what", "wide", "high", "squeeze", "low", "stop"]),
    ("solid", &["inside", "low", "high", "cell"]),
    ("displace", &["@what", "by", "along", "lift"]),
    ("wear", &["@what", "steps", "soft", "hollows"]),
    ("blend", &["@of", "@cut", "@within", "soft", "cell"]),
    ("fracture", &["@what", "size", "gap", "@at", "cell"]),
    ("coat", &["@what", "deep", "where"]),
    ("settle", &["@what", "@on", "sink", "tip", "grip", "cell"]),
    ("voronoi", &["size", "piece", "gap", "depth"]),
    ("copy", &["@what", "@at", "size", "turn", "lean", "roll", "sink", "pick", "variants", "with", "where", "tint", "fuse", "spin", "upright", "frame", "apart", "plumb"]),
    ("merge", &["@of", "fuse"]),
    ("part", &["@what", "=called", "pick", "still", "limbs"]),
    ("paint", &["@what", "colour", "uv", "=to", "picture", "tile", "relief", "rough", "through", "open", "tint", "flat", "slope"]),
];

/// The operations whose result is a value: a number or colour that may differ from place to place.
pub const VALUES: [(&str, &[&str]); 6] = [
    ("pattern", &["=kind", "at", "frequency", "offset", "faces", "=give", "fit"]),
    ("measure", &["=what", "@to", "within", "fit"]),
    ("image", &["=of", "at", "=give"]),
    ("ramp", &["by", "keys", "=join"]),
    ("random", &["low", "high", "=per"]),
    ("mix", &["a", "b", "by"]),
];

/// The inputs of an operation, marked as in [`OPS`].
pub fn inputs_of(op: &str) -> Option<&'static [&'static str]> {
    OPS.iter().chain(&VALUES).find(|o| o.0 == op).map(|o| o.1)
}

pub fn bare(input: &str) -> &str {
    input.trim_start_matches(['@', '='])
}

/// Whether a node is a value: a formula, a number, or a block that makes one.
pub fn is_value(node: &NodeInput) -> bool {
    !matches!(node, NodeInput::Table(_)) || op_of(node).is_some_and(|(op, _)| VALUES.iter().any(|v| v.0 == op))
}

/// The formula of a block that makes a value. `of` reads and binds one input; `ask` answers what needs a thing, by its word.
pub fn value(op: &str, inputs: &NodeGraph, of: &dyn Fn(&str, &NodeInput) -> Res<Formula>, ask: &dyn Fn(&str) -> Res<Formula>) -> Res<Formula> {
    use crate::formula::{A, I, Join, NX, Op, Pattern, R, T, V, X};
    let get = |input: &str, usual: f32| inputs.get(input).map_or(Ok(num(usual)), |n| of(input, n));
    let word = |input: &str, usual: &'static str| match inputs.get(input) {
        Some(NodeInput::Text(t)) => Ok(t.as_str()),
        None => Ok(usual),
        _ => Err(format!("{input}: this must be a word")),
    };
    let one_of = |input: &str, word: &str, known: &[&str]| format!("{input}: `{word}` is not one of {}", known.join(", "));
    let part = |f: Formula, k: usize| Formula::Op(Op::Part(k as u8), vec![f]);
    let fit = |f: Formula| match inputs.get("fit") {
        None => Ok(f),
        Some(NodeInput::List(l)) if l.len() == 2 => Ok(Formula::Op(Op::Smooth, vec![of("fit.0", &l[0])?, of("fit.1", &l[1])?, f])),
        Some(_) => Err("fit: this must be two values, which become 0 and 1".to_string()),
    };
    match op {
        "pattern" => {
            let kind = match word("kind", "noise")? {
                "noise" => Pattern::Noise,
                "ridged" => Pattern::Ridged,
                "ring" => Pattern::Ring,
                "cells" => Pattern::Cells,
                "hull" => Pattern::Hull,
                "hash" => Pattern::Hash,
                "flakes" => Pattern::Flakes,
                other => return Err(one_of("kind", other, &["noise", "ridged", "ring", "cells", "hull", "hash", "flakes"])),
            };
            let mut at: Vec<Formula> = match inputs.get("at") {
                None => (X..X + 3).map(Formula::Var).collect(),
                Some(NodeInput::List(l)) if l.len() == 3 => l.iter().enumerate().map(|(k, n)| of(&format!("at.{k}"), n)).collect::<Res<_>>()?,
                Some(n) => {
                    let f = of("at", n)?;
                    (0..3).map(|k| part(f.clone(), k)).collect()
                }
            };
            for (input, o) in [("frequency", Op::Mul), ("offset", Op::Add)] {
                if let Some(n) = inputs.get(input) {
                    let f = of(input, n)?;
                    at = at.into_iter().enumerate().map(|(k, a)| Formula::Op(o, vec![a, part(f.clone(), k)])).collect();
                }
            }
            if kind == Pattern::Hull {
                at.push(get("faces", 12.0)?);
            }
            let f = Formula::Pattern(kind, 1, at);
            let usual = if matches!(kind, Pattern::Cells | Pattern::Flakes) { "all" } else { "middle" };
            fit(match word("give", usual)? {
                "all" => f,
                "middle" | "height" => part(f, 0),
                "border" | "rim" => part(f, 1),
                "number" => part(f, 2),
                other => return Err(one_of("give", other, &["middle", "border", "number", "height", "rim", "all"])),
            })
        }
        "measure" => fit(match word("what", "height")? {
            "height" => Formula::Var(X + 1),
            "up" => Formula::Var(NX + 1),
            "along" => Formula::Var(T),
            "length" => Formula::Var(V),
            "round" => Formula::Var(A),
            "radius" => Formula::Var(R),
            "number" => Formula::Var(I),
            w @ ("distance" | "hollow" | "inside") => {
                if !inputs.contains_key("to") {
                    return Err(format!("`{w}` needs a thing: `to` is missing"));
                }
                ask(w)?
            }
            other => return Err(one_of("what", other, &["height", "up", "along", "length", "round", "radius", "number", "distance", "hollow", "inside"])),
        }),
        "image" => {
            use crate::formula::{U, V};
            let give = word("give", "colour")?;
            if !["colour", "slope", "height"].contains(&give) {
                return Err(one_of("give", give, &["colour", "slope", "height"]));
            }
            let at = inputs.get("at").map_or_else(|| Ok(Formula::Op(Op::Rgb, vec![Formula::Var(U), Formula::Var(V), num(0.0)])), |n| of("at", n))?;
            // While a graph is only read over for mistakes there are no pictures.
            Ok(if let Formula::Seen(picture, _) = ask(give)? { Formula::Seen(picture, Box::new(at)) } else { at })
        }
        "ramp" => {
            let Some(NodeInput::List(l)) = inputs.get("keys") else { return Err("keys: this must be a list of pairs, a place and its value".into()) };
            let keys = l.iter().enumerate().map(|(k, n)| match n {
                NodeInput::List(p) if p.len() == 2 && let NodeInput::Number(t) = &p[0] => Ok((*t, of(&format!("keys.{k}"), &p[1])?)),
                _ => Err(format!("keys.{k}: this must be a number and a value")),
            });
            let keys = keys.collect::<Res<Vec<_>>>()?;
            let join = match word("join", "eased")? {
                "eased" => Join::Eased,
                "curve" => Join::Curve,
                "straight" => Join::Straight,
                other => return Err(one_of("join", other, &["eased", "curve", "straight"])),
            };
            if keys.is_empty() {
                return Err("keys: there are none".into());
            }
            Ok(Formula::Keys(Box::new(inputs.get("by").map_or(Ok(Formula::Var(T)), |n| of("by", n))?), Arc::new(keys), join))
        }
        "random" => {
            let ends = Box::new([get("low", 0.0)?, get("high", 1.0)?]);
            match word("per", "copy")? {
                "copy" => Ok(Formula::Rand(1, ends)),
                "group" => Ok(Formula::Draw(1, ends)),
                other => Err(one_of("per", other, &["copy", "group"])),
            }
        }
        "mix" => Ok(Formula::Op(Op::Mix, vec![get("a", 0.0)?, get("b", 1.0)?, get("by", 0.5)?])),
        _ => Err(format!("`{op}` makes no value")),
    }
}

/// What every graph is given, besides the names in `[individuals]`. `sky` is the way up and `north` a level direction, seen
/// from inside the group that asks, and `under` the colour of what a copy was put on. `dead` is 1 for a plant that died.
pub const GIVEN: [&str; 17] = ["sky", "north", "under", "height", "trunk_radius", "crown_radius", "age", "dead", "spring", "summer", "autumn", "winter", "base", "crevice", "upper_bark", "leaf", "accent"];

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
            Formula::Keys(Box::new(Formula::Var(crate::formula::T)), Arc::new(keys.collect::<Res<_>>()?), crate::formula::Join::Eased)
        }
        NodeInput::List(l) if l.len() == 2 => Formula::Draw(0, Box::new(<[Formula; 2]>::try_from(list(l)?).unwrap())),
        NodeInput::List(l) if l.len() == 3 => Formula::Op(crate::formula::Op::Rgb, list(l)?),
        _ => return Err("this is neither a number nor a formula, a range, a colour or pairs along `t`".into()),
    })
}

/// [`read`] for inputs that are asked for again and again, as in a group with thousands of copies.
pub fn read_again(input: &NodeInput) -> Res<Arc<Formula>> {
    thread_local!(static KNOWN: std::cell::RefCell<std::collections::HashMap<String, Arc<Formula>>> = Default::default());
    let NodeInput::Text(t) = input else { return read(input).map(Arc::new) };
    if let Some(f) = KNOWN.with_borrow(|k| k.get(t).cloned()) {
        return Ok(f);
    }
    let f = Arc::new(read(input)?);
    KNOWN.with_borrow_mut(|k| k.insert(t.clone(), f.clone()));
    Ok(f)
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
    known.map(|k| (far(k), k)).min().filter(|n| n.0 < 2 || n.0 == 2 && n.1.chars().next() == name.chars().next()).map_or(String::new(), |n| format!("; did you mean `{}`?", n.1))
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
    let mut fine = Default::default();
    graph.iter().try_for_each(|(name, node)| loops(graph, &[], &mut Vec::new(), &mut fine, node).map_err(|e| format!("nodes.{name}: {e}")))
}

/// Every name that a `with` in the graph hands in.
pub fn handed<'a>(group: &'a NodeGraph, out: &mut Vec<&'a str>) {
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
        if is_value(node) && (name == "way" || crate::formula::VARS.contains(&name.as_str()) || GIVEN.contains(&name.as_str())) {
            return Err(format!("{path}: `{name}` already has a meaning in formulas; choose another name"));
        }
        if let Some((op, inputs)) = op_of(node) {
            let all = || OPS.iter().chain(&VALUES).map(|o| o.0);
            let Some(known) = inputs_of(op) else {
                return Err(format!("{path}: no operation is called `{op}`{}", like(op, all())));
            };
            for (input, value) in inputs.iter().filter(|i| i.0 != "op") {
                let mark = known.iter().find(|k| bare(k) == input);
                if mark.is_none() && (input != "when" || is_value(node)) {
                    let known: Vec<&str> = known.iter().map(|k| bare(k)).collect();
                    return Err(format!("{path}: `{op}` has no input `{input}`{}; it takes {}", like(input, known.iter().copied()), known.join(", ")));
                }
                match mark.map_or(' ', |m| m.chars().next().unwrap()) {
                    '=' => Ok(()),
                    '@' => things(value, above),
                    _ => texts(value, above, given),
                }
                .map_err(|e| format!("{path}.{input}: {e}"))?;
            }
            if is_value(node) {
                let nothing = |_: &str| Ok(num(0.0));
                value(op, inputs, &|_, _| Ok(num(0.0)), &nothing).map_err(|e| format!("{path}.{e}"))?;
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

/// An input that takes things: one `@name` or several.
fn things(value: &NodeInput, above: &[&NodeGraph]) -> Res<()> {
    match value {
        NodeInput::List(l) => l.iter().try_for_each(|v| things(v, above)),
        NodeInput::Text(t) if t.starts_with('@') => {
            let name = &t[1..];
            match above.iter().rev().find_map(|g| g.get(name)) {
                Some(n) if is_value(n) => Err(format!("`{name}` is a value, not a thing")),
                Some(_) => Ok(()),
                None => Err(format!("nothing is called `{name}`{}", like(name, above.iter().flat_map(|g| g.keys()).map(String::as_str)))),
            }
        }
        _ => Err("this must name blocks, as `@name`".into()),
    }
}

/// Every text in a value: a formula whose names are values.
fn texts(value: &NodeInput, above: &[&NodeGraph], given: &[&str]) -> Res<()> {
    match value {
        NodeInput::Flag(_) | NodeInput::Number(_) => Ok(()),
        NodeInput::List(l) => l.iter().try_for_each(|v| texts(v, above, given)),
        NodeInput::Table(t) => t.values().try_for_each(|v| texts(v, above, given)),
        NodeInput::Text(_) => {
            let mut names = Vec::new();
            let f = read_again(value)?;
            f.names(&mut names);
            for name in names {
                match above.iter().rev().find_map(|g| g.get(name)) {
                    _ if given.contains(&name) => {}
                    Some(n) if is_value(n) => {}
                    Some(_) => return Err(format!("`{name}` makes a thing, not a value")),
                    None => return Err(format!("nothing is called `{name}`{}", like(name, above.iter().flat_map(|g| g.keys()).map(String::as_str).chain(given.iter().copied())))),
                }
            }
            Ok(())
        }
    }
}

/// The names of other blocks that a block or a named value uses.
pub fn uses(node: &NodeInput) -> Vec<String> {
    fn texts(n: &NodeInput, out: &mut Vec<String>) {
        match n {
            NodeInput::Text(_) => {
                if let Ok(f) = read_again(n) {
                    let mut names = Vec::new();
                    f.names(&mut names);
                    out.extend(names.into_iter().map(String::from));
                }
            }
            NodeInput::List(l) => l.iter().for_each(|n| texts(n, out)),
            NodeInput::Table(t) => t.values().for_each(|n| texts(n, out)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    match op_of(node) {
        Some((op, inputs)) => {
            let words: Vec<&str> = inputs_of(op).unwrap_or(&[]).iter().filter(|i| i.starts_with('=')).map(|i| bare(i)).chain(["op"]).collect();
            inputs.iter().filter(|i| !words.contains(&i.0.as_str())).for_each(|i| texts(i.1, &mut out));
            // It turns toward the sky without saying so.
            if op == "copy" && inputs.contains_key("upright") {
                out.push("sky".into());
            }
        }
        None => texts(node, &mut out),
    }
    out
}

/// Every block's references, so that blocks which need each other are refused and not run for ever.
fn loops(group: &NodeGraph, above: &[(&str, &NodeGraph)], path: &mut Vec<*const NodeInput>, fine: &mut std::collections::HashSet<*const NodeInput>, node: &NodeInput) -> Res<()> {
    if path.contains(&std::ptr::from_ref(node)) {
        return Err("blocks need each other in a circle".into());
    }
    if fine.contains(&std::ptr::from_ref(node)) {
        return Ok(());
    }
    path.push(node);
    let mut inside: Vec<(&str, &NodeGraph)> = above.to_vec();
    inside.push(("", group));
    if let NodeInput::Table(t) = node && op_of(node).is_none() {
        for n in t.values() {
            loops(t, &inside, path, fine, n)?;
        }
    } else {
        for name in uses(node) {
            if let Some(at) = inside.iter().rposition(|g| g.1.contains_key(&name)) {
                // A group may copy itself, as long as some copy has no more copies; that shows when it runs.
                let next = &inside[at].1[&name];
                if op_of(node).is_some_and(|(op, _)| op == "copy") && op_of(next).is_none() && path.contains(&std::ptr::from_ref(next)) {
                    continue;
                }
                loops(inside[at].1, &inside[..at], path, fine, &inside[at].1[&name])?;
            }
        }
    }
    path.pop();
    fine.insert(node);
    Ok(())
}
