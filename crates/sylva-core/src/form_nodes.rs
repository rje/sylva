//! The text of a node graph. What the operations mean is in `sylva-mesh/src/nodes`, and `docs/plans/nodes.md` has the design.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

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
