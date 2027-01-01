//! Groups that many recipes use, such as the picture of a leaf with a net of veins. A group with `shared = "netted_leaf"` starts as the
//! one in `recipes/shared/netted_leaf.toml`; what the recipe says beside that comes on top. A folder `shared` next to a recipe's file may
//! hold more of them, and goes first. A saved recipe has them written out.

use crate::form_nodes::{NodeGraph, NodeInput, like, op_of};
use std::path::Path;

macro_rules! shared {
    ($($name:literal),* $(,)?) => {
        pub const SHARED: &[(&str, &str)] = &[$(($name, include_str!(concat!("../../../recipes/shared/", $name, ".toml")))),*];
    };
}

shared![
    "ball",
    "bark_strip",
    "braided_bark",
    "branched_shoot",
    "budding_twig",
    "bunch",
    "catkin",
    "domed_bunch",
    "fanned_leaf",
    "feathered_leaf",
    "fibrous_bark",
    "flat_hair",
    "flat_needle",
    "flat_petal",
    "flower_stalk",
    "forking_twig",
    "furrowed_bark",
    "green_stem",
    "knobbed_cone",
    "leafy_shoot",
    "needle_leaf",
    "netted_leaf",
    "open_flower",
    "pale_needle",
    "papery_bark",
    "patchy_bark",
    "plain_leaf",
    "plated_bark",
    "ribbed_leaf",
    "rosette",
    "round_cone",
    "scaly_bark",
    "shredded_bark",
    "small_bud",
    "smooth_bark",
    "smooth_fruit",
    "spiral_cone",
    "stalked_leaf",
    "stem_joint",
    "stone_skin",
    "stone_wall",
    "stringy_bark",
    "thin_scale",
    "toothed_leaf",
    "trunk_bark",
];

/// Writes every shared group into the graph of a recipe that lies in the folder `home`.
pub fn fill(graph: &mut NodeGraph, home: Option<&Path>) -> Result<(), String> {
    all(graph, "nodes", home, 0)
}

fn find(name: &str, home: Option<&Path>) -> Result<NodeGraph, String> {
    // Read once, for hundreds of recipes may want the same one.
    static READ: std::sync::LazyLock<std::collections::HashMap<&str, std::sync::OnceLock<NodeGraph>>> = std::sync::LazyLock::new(|| SHARED.iter().map(|s| (s.0, Default::default())).collect());
    let parse = |text: &str| toml::from_str::<NodeGraph>(text).map_err(|e| format!("shared/{name}.toml: {e}"));
    let plain = name.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_');
    let file = home.filter(|_| plain).map(|h| h.join("shared").join(format!("{name}.toml")));
    if let Some(file) = file.filter(|f| f.is_file()) {
        return parse(&std::fs::read_to_string(&file).map_err(|e| format!("cannot read {}: {e}", file.display()))?);
    }
    if let (Some(slot), Some((_, text))) = (READ.get(name), SHARED.iter().find(|s| s.0 == name)) {
        return Ok(match slot.get() {
            Some(g) => g.clone(),
            None => slot.get_or_init(|| parse(text).expect("shared groups are read by a test")).clone(),
        });
    }
    Err(format!("there is no shared group `{name}`{}. `sylva shared` lists them; your own go into a folder `shared` next to the recipe", like(name, SHARED.iter().map(|s| s.0))))
}

fn all(group: &mut NodeGraph, path: &str, home: Option<&Path>, deep: usize) -> Result<(), String> {
    for (name, node) in group.iter_mut() {
        let block = op_of(node).is_some();
        let NodeInput::Table(own) = node else { continue };
        let path = format!("{path}.{name}");
        if !block && let Some(from) = own.remove("shared") {
            let NodeInput::Text(from) = from else { return Err(format!("{path}: `shared` takes the name of a shared group")) };
            let whole = find(&from, home).map_err(|e| format!("{path}: {e}"))?;
            if deep > 8 {
                return Err(format!("{path}: shared groups go in circles at `{from}`"));
            }
            // It may be built on another one itself.
            let mut inside = NodeGraph::from([(from, NodeInput::Table(whole))]);
            all(&mut inside, &path, home, deep + 1)?;
            let Some((_, NodeInput::Table(mut whole))) = inside.pop_first() else { unreachable!() };
            over(&mut whole, std::mem::take(own));
            *own = whole;
        }
        if !block {
            all(own, &path, home, deep)?;
        }
    }
    Ok(())
}

/// What a shared group is, from the comment that it starts with.
pub fn about(text: &str) -> String {
    text.lines().map_while(|l| l.strip_prefix('#')).map(str::trim).collect::<Vec<_>>().join(" ")
}

/// What the recipe says goes over what is shared: single inputs of a block or group, or a whole block if it has an `op` of its own.
fn over(base: &mut NodeGraph, own: NodeGraph) {
    for (name, node) in own {
        let whole = op_of(&node).is_some();
        match (base.get_mut(&name), node) {
            (Some(NodeInput::Table(b)), NodeInput::Table(o)) if !whole => over(b, o),
            (_, node) => drop(base.insert(name, node)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> Result<NodeGraph, String> {
        let mut g: NodeGraph = toml::from_str(text).unwrap();
        fill(&mut g, None).map(|()| g)
    }

    #[test]
    fn a_shared_group_takes_changes() {
        let plain = read("[leaf_picture]\nshared = \"netted_leaf\"").unwrap();
        let own = read("[leaf_picture]\nshared = \"netted_leaf\"\nveins = 9\n[leaf_picture.out]\nopen = 0.5").unwrap();
        let get = |g: &NodeGraph, block: &str, key: &str| {
            let NodeInput::Table(p) = &g["leaf_picture"] else { panic!() };
            match p.get(block) { Some(NodeInput::Table(b)) => b.get(key).cloned(), _ => p.get(key).cloned() }
        };
        assert_eq!(get(&own, "", "veins"), Some(NodeInput::Number(9.0)));
        assert_eq!(get(&own, "out", "open"), Some(NodeInput::Number(0.5)));
        assert_ne!(get(&plain, "", "veins"), get(&own, "", "veins"));
        assert_eq!(get(&plain, "out", "colour"), get(&own, "out", "colour"));
        assert!(get(&own, "", "shared").is_none());
        assert!(read("a = { shared = \"nothing\" }").unwrap_err().contains("sylva shared"));
    }

    #[test]
    fn a_shared_group_builds_on_another() {
        let g = read("[twig]\nshared = \"budding_twig\"\nforks = 7").unwrap();
        let NodeInput::Table(t) = &g["twig"] else { panic!() };
        assert!(t.contains_key("buds") && t.contains_key("side_shoots") && !t.contains_key("shared"));
        assert_eq!(t["forks"], NodeInput::Number(7.0));
    }

    /// Each says what it is, and each is used.
    #[test]
    fn every_shared_group_is_in_use() {
        let recipes = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../recipes");
        let mut text: String = SHARED.iter().map(|s| s.1).collect();
        for f in std::fs::read_dir(recipes).unwrap().flatten().filter(|f| f.path().extension().is_some_and(|e| e == "toml")) {
            text += &std::fs::read_to_string(f.path()).unwrap();
        }
        for (name, one) in SHARED {
            assert!(!find(name, None).unwrap().is_empty());
            assert!(about(one).len() > 20, "{name} does not say what it is");
            assert!(text.contains(&format!("shared = \"{name}\"")), "no recipe uses {name}");
        }
    }

    #[test]
    fn a_recipe_brings_its_own() {
        let home = std::env::temp_dir().join(format!("sylva-shared-{}", std::process::id()));
        std::fs::create_dir_all(home.join("shared")).unwrap();
        std::fs::write(home.join("shared/my_dot.toml"), "# A dot.\nwide = 2\nout = { op = \"points\", count = \"wide\" }").unwrap();
        let mut g: NodeGraph = toml::from_str("dot = { shared = \"my_dot\", wide = 3 }").unwrap();
        let told = fill(&mut g.clone(), None).unwrap_err();
        fill(&mut g, Some(&home)).unwrap();
        std::fs::remove_dir_all(&home).unwrap();
        let NodeInput::Table(t) = &g["dot"] else { panic!() };
        assert_eq!(t["wide"], NodeInput::Number(3.0));
        assert!(told.contains("my_dot"), "{told}");
    }
}
