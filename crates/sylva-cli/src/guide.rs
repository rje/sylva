//! `sylva guide`: how to work with Sylva, for people and agents who have nothing but the program.

use anyhow::{Context, Result};

const GUIDE: &str = include_str!("../../../docs/guide.md");

/// Name, what it is about, and the text: a file of its own, or the chapters of the guide from one heading up to another.
const TOPICS: &[(&str, &str, Text)] = &[
    ("start", "How to work: the loop, the commands, what to read next", Text::File(include_str!("../../../docs/guide/start.md"))),
    ("plant", "A plant of your own: which one to start from, fields, graph, typical mistakes", Text::Part("## 3. ", "## 4. ")),
    ("photo", "Match a photo: what to read off it, comparing, colours", Text::File(include_str!("../../../docs/guide/photo.md"))),
    ("leaf", "Make a leaf: outline, teeth, bend, veins", Text::File(include_str!("../../../docs/guide/leaf.md"))),
    ("bark", "Make a bark: its picture, relief and colours", Text::File(include_str!("../../../docs/guide/bark.md"))),
    ("look", "Art styles: write a file that restyles any plant, and use it in an engine", Text::File(include_str!("../../../docs/looks.md"))),
    ("scene", "Draw a place: plants, stones and a ground in one picture", Text::File(include_str!("../../../docs/guide/scene.md"))),
    ("blocks", "Reference: every block of a graph, every input, everything a formula may say", Text::File(include_str!("../../../docs/blocks.md"))),
    ("fields", "Reference: every field of a recipe outside its graph", Text::File(include_str!("../../../docs/fields.md"))),
    ("check", "Look for mistakes, and what the numbers mean", Text::Part("## 4. ", "## 5. ")),
    ("export", "Export: files and flags; Blender, Unreal, Unity and others", Text::Part("## 5. ", "## 10. ")),
    ("levels", "Detail levels, the far stand-in, wind", Text::Part("## 10. ", "## 12. ")),
    ("variants", "Seeds, ages, seasons, stumps, snow, ground cover, packs of many plants", Text::Part("## 12. ", "## 13. ")),
    ("delivery", "Reference: every exported file, field and formula, for people who write an importer", Text::File(include_str!("../../../docs/05-delivery-contract.md"))),
    ("limits", "What Sylva cannot do", Text::Part("## 15. ", "")),
    ("skill", "A skill file for AI agents: save it as SKILL.md where yours looks for skills", Text::File(include_str!("../../../docs/guide/SKILL.md"))),
];

enum Text {
    File(&'static str),
    Part(&'static str, &'static str),
}

impl Text {
    fn get(&self) -> &'static str {
        match self {
            Text::File(t) => t,
            Text::Part(from, to) => {
                let at = |head: &str| GUIDE.find(&format!("\n{head}")).map(|i| i + 1);
                let start = at(from).unwrap_or(0);
                &GUIDE[start..if to.is_empty() { None } else { at(to) }.unwrap_or(GUIDE.len())]
            }
        }
    }
}

pub fn print(topic: Option<&str>) -> Result<()> {
    let Some(topic) = topic else {
        println!("sylva guide <topic>\n");
        for (name, about, _) in TOPICS {
            println!("  {name:9} {about}");
        }
        println!("\nNew here, or an AI agent? Begin with `sylva guide start`.");
        return Ok(());
    };
    let found = TOPICS.iter().find(|t| t.0 == topic).with_context(|| format!("there is no topic `{topic}`; there are {}", TOPICS.iter().map(|t| t.0).collect::<Vec<_>>().join(", ")))?;
    println!("{}", spoken(found.2.get()).trim_end());
    Ok(())
}

/// A text as it is printed. Its links lead to files that only the repository has: they become the command that prints them, or a web address.
fn spoken(text: &str) -> String {
    // Remarks for those who write the texts stand in comments.
    let text: String = text.split_inclusive('\n').filter(|l| !l.starts_with("<!--")).collect();
    let (mut out, mut rest) = (String::new(), text.as_str());
    while let Some(i) = rest.find("](") {
        let (Some(open), Some(end)) = (rest[..i].rfind('['), rest[i..].find(')').map(|n| i + n)) else {
            out += &rest[..i + 2];
            rest = &rest[i + 2..];
            continue;
        };
        let (name, target) = (&rest[open + 1..i], &rest[i + 2..end]);
        out += &rest[..open];
        let file = target.split('#').next().unwrap_or("").trim_start_matches("../").trim_start_matches("docs/");
        let topic = [("guide.md", ""), ("agents.md", "start"), ("05-delivery-contract.md", "delivery"), ("looks.md", "look"), ("blocks.md", "blocks"), ("fields.md", "fields")];
        let topic = topic.iter().find(|t| t.0 == file).map(|t| t.1).or_else(|| file.strip_prefix("guide/").and_then(|f| f.strip_suffix(".md")));
        out += &match topic {
            _ if file.is_empty() || target.starts_with("http") => format!("{name}{}", if file.is_empty() { String::new() } else { format!(" ({target})") }),
            Some("") => format!("{name} (`sylva guide`)"),
            Some(t) if name.contains(".md") || name.contains('/') => format!("`sylva guide {t}`"),
            Some(t) => format!("{name} (`sylva guide {t}`)"),
            None => {
                let up = if target.starts_with("../") { "" } else { "docs/" };
                format!("{name} (https://github.com/rje/sylva/tree/main/{up}{})", target.trim_start_matches("../"))
            }
        };
        rest = &rest[end + 1..];
    }
    out + rest
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_topic_has_its_text() {
        for (name, _, text) in TOPICS {
            assert!(text.get().len() > 300, "{name}");
            if let Text::Part(from, to) = text {
                assert!(text.get().starts_with(from) && !(text.get().contains(&format!("\n{to}")) && !to.is_empty()), "{name}");
            }
        }
    }

    #[test]
    fn links_become_commands() {
        assert_eq!(spoken("see [fields.md](fields.md) and [the leaf](guide/leaf.md)."), "see `sylva guide fields` and the leaf (`sylva guide leaf`).");
        assert_eq!(spoken("[a](#b), [c](plans/nodes), `[1, 2]`"), "a, c (https://github.com/rje/sylva/tree/main/docs/plans/nodes), `[1, 2]`");
        for (name, _, text) in TOPICS {
            assert!(!spoken(text.get()).contains("]("), "{name}"); assert!(!spoken(text.get()).contains("`docs/"), "{name} sends to a file that its reader does not have");
        }
    }

    /// A block or an input that the reference leaves out is one that nobody finds.
    #[test]
    fn the_reference_names_every_block_and_input() {
        let text = TOPICS.iter().find(|t| t.0 == "blocks").unwrap().2.get();
        let mut missing = Vec::new();
        for (op, inputs) in sylva_core::form_nodes::OPS.iter().chain(&sylva_core::form_nodes::VALUES) {
            let head = format!("\n### {op}\n");
            let Some(at) = text.find(&head) else {
                missing.push(op.to_string());
                continue;
            };
            let own = &text[at + head.len()..];
            let own = &own[..own.find("\n### ").unwrap_or(own.len())];
            missing.extend(inputs.iter().map(|i| sylva_core::form_nodes::bare(i)).filter(|i| !own.contains(&format!("`{i}`"))).map(|i| format!("{op}.{i}")));
        }
        assert!(missing.is_empty(), "docs/blocks.md says nothing about {}", missing.join(", "));
    }

    /// Commands that the texts for agents show have to exist.
    #[test]
    fn commands_in_the_guides_exist() {
        use clap::CommandFactory;
        let known: Vec<String> = crate::Cli::command().get_subcommands().map(|c| c.get_name().to_string()).collect();
        for (name, _, text) in TOPICS {
            for line in text.get().lines().map(str::trim_start).filter(|l| l.starts_with("sylva ")) {
                let word = line.split_whitespace().nth(1).unwrap_or("");
                assert!(known.iter().any(|k| k == word) || word == "help", "{name}: {line}");
            }
        }
    }
}
