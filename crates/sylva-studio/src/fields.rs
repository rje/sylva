//! Every field of a recipe: as a tree of values to drag, and as the text of its file.

use egui::{Color32, RichText};
use sylva_core::SpeciesRecipe;
use toml::Value;

#[derive(Default)]
pub struct Fields {
    /// The text window's contents while it is open.
    pub text: Option<String>,
    /// Why the last entry was refused.
    pub error: String,
    /// Shows only fields whose name contains this.
    pub filter: String,
}

/// The recipe as a table, with the tables that a recipe may leave out.
pub fn table_of(r: &SpeciesRecipe) -> Result<Value, toml::ser::Error> {
    let mut v = Value::try_from(r)?;
    if let Some(t) = v.as_table_mut() {
        let mut add = |name: &str, default: Value| {
            t.entry(name).or_insert(default);
        };
        add("wind", Value::try_from(r.wind)?);
        add("lod", Value::try_from(r.lod)?);
        add("static", Value::Boolean(r.is_static));
        add("collar", Value::try_from(&r.collar)?);
        // The rest only shapes plants of its own kind.
        match r.solver {
            sylva_core::GrowthSolver::Excurrent => add("crown", Value::try_from(&r.crown)?),
            sylva_core::GrowthSolver::Decurrent => add("broadleaf", Value::try_from(&r.broadleaf)?),
            sylva_core::GrowthSolver::Vine => add("vine", Value::try_from(&r.vine)?),
            _ => {}
        }
    }
    Ok(v)
}

/// Draws the tree. Returns the recipe if a value was changed to one it accepts.
pub fn tree(ui: &mut egui::Ui, recipe: &SpeciesRecipe, fields: &mut Fields) -> Option<SpeciesRecipe> {
    let mut v = match table_of(recipe) {
        Ok(v) => v,
        Err(e) => {
            ui.colored_label(Color32::from_rgb(245, 96, 86), e.to_string());
            return None;
        }
    };
    ui.horizontal(|ui| {
        ui.label("Find");
        ui.add(egui::TextEdit::singleline(&mut fields.filter).desired_width(150.0));
    });
    let filter = fields.filter.trim().to_ascii_lowercase();
    let changed = table(ui, "", &mut v, &filter);
    if !fields.error.is_empty() {
        ui.colored_label(Color32::from_rgb(245, 96, 86), RichText::new(&fields.error).small());
    }
    if !changed {
        return None;
    }
    match v.try_into::<SpeciesRecipe>() {
        Ok(r) => {
            fields.error.clear();
            Some(r)
        }
        Err(e) => {
            fields.error = e.to_string();
            None
        }
    }
}

/// Whether the field or anything in it is looked for.
fn found(name: &str, v: &Value, filter: &str) -> bool {
    filter.is_empty() || name.to_ascii_lowercase().contains(filter) || v.as_table().is_some_and(|t| t.iter().any(|(k, v)| found(k, v, filter)))
}

fn table(ui: &mut egui::Ui, path: &str, v: &mut Value, filter: &str) -> bool {
    let Some(t) = v.as_table_mut() else { return false };
    let mut changed = false;
    for (key, value) in t.iter_mut().filter(|(k, v)| !v.is_table() && found(k, v, filter)) {
        let id = format!("{path}.{key}");
        changed |= ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(key.as_str()).small());
            single(ui, &id, key, value)
        }).inner;
    }
    for (key, value) in t.iter_mut().filter(|(k, v)| v.is_table() && found(k, v, filter)) {
        let id = format!("{path}.{key}");
        // A table that is looked for by its own name shows everything in it.
        let inner = if key.to_ascii_lowercase().contains(filter) { "" } else { filter };
        let open = (!filter.is_empty()).then_some(true);
        let head = egui::CollapsingHeader::new(key.as_str()).id_salt(&id).open(open);
        changed |= head.show(ui, |ui| table(ui, &id, value, inner)).body_returned.unwrap_or(false);
    }
    changed
}

fn single(ui: &mut egui::Ui, id: &str, key: &str, v: &mut Value) -> bool {
    match v {
        Value::Boolean(b) => ui.checkbox(b, "").changed(),
        Value::Integer(n) => {
            let speed = (*n as f64 * 0.01).abs().max(0.1);
            ui.add(egui::DragValue::new(n).speed(speed).update_while_editing(false)).changed()
        }
        Value::Float(x) => {
            let speed = (*x * 0.005).abs().max(0.0005);
            ui.add(egui::DragValue::new(x).speed(speed).max_decimals(4).update_while_editing(false)).changed()
        }
        // Applied when the field is left, because half a word is not a value.
        Value::String(s) => {
            let id = egui::Id::unique(id);
            let mut typed = ui.data(|d| d.get_temp::<String>(id)).unwrap_or_else(|| s.clone());
            let field = ui.add(egui::TextEdit::singleline(&mut typed).desired_width(150.0));
            if field.has_focus() {
                ui.data_mut(|d| d.insert_temp(id, typed));
                return false;
            }
            ui.data_mut(|d| d.remove::<String>(id));
            let changed = field.lost_focus() && typed != *s;
            if changed {
                *s = typed;
            }
            changed
        }
        Value::Array(a) => {
            if let ([Value::Float(r), Value::Float(g), Value::Float(b)], true) = (a.as_mut_slice(), key.ends_with("color")) {
                let mut rgb = [*r as f32, *g as f32, *b as f32];
                let changed = ui.color_edit_button_rgb(&mut rgb).changed();
                if changed {
                    (*r, *g, *b) = (f64::from(rgb[0]), f64::from(rgb[1]), f64::from(rgb[2]));
                }
                return changed;
            }
            let mut changed = false;
            for (i, v) in a.iter_mut().enumerate() {
                let id = format!("{id}.{i}");
                changed |= if v.is_table() { table(ui, &id, v, "") } else { single(ui, &id, "", v) };
            }
            changed
        }
        Value::Table(_) => table(ui, id, v, ""),
        Value::Datetime(_) => false,
    }
}

/// The recipe's file with the values of `recipe`: comments and order stay where they can. `None` if they cannot.
pub fn keep_comments(old: &str, recipe: &SpeciesRecipe) -> Option<String> {
    let want = recipe.to_toml().ok()?;
    let same = |text: &str| SpeciesRecipe::from_toml(text).ok().and_then(|r| r.to_toml().ok()).is_some_and(|t| t == want);
    if same(old) {
        return Some(old.to_string());
    }
    let before = Value::try_from(SpeciesRecipe::from_toml(old).ok()?).ok()?;
    let after = Value::try_from(recipe).ok()?;
    let mut changes = Vec::new();
    differences("", &before, &after, &mut changes);
    // Reading a file without `authored_seed` fills it in, so a changed seed needs the old one written down.
    if recipe.authored_seed != Some(recipe.default_seed) && !changes.iter().any(|c| c.1 == "authored_seed") {
        changes.extend(recipe.authored_seed.map(|s| (String::new(), "authored_seed".to_string(), Some(s.to_string()))));
    }
    let mut lines: Vec<String> = old.lines().map(str::to_string).collect();
    for (path, key, value) in changes {
        let find = |lines: &[String]| lines.iter().position(|l| l.split('#').next().unwrap_or("").trim() == format!("[{path}]"));
        // A table the file leaves out is written whole at the end, because some of its fields may be needed.
        if !path.is_empty() && find(&lines).is_none() {
            let table = path.split('.').try_fold(&after, |v, k| v.get(k))?.as_table()?;
            lines.extend([String::new(), format!("[{path}]")]);
            lines.extend(table.iter().filter(|(_, v)| !v.is_table()).map(|(k, v)| format!("{k} = {}", plain(v))));
        }
        // The lines of this table, up to the next one.
        let head = if path.is_empty() { None } else { Some(find(&lines)?) };
        let first = head.map_or(0, |h| h + 1);
        let last = lines[first..].iter().position(|l| l.starts_with('[')).map_or(lines.len(), |n| first + n);
        let at = lines[first..last].iter().position(|l| l.split('=').next().unwrap_or("").trim() == key).map(|n| first + n);
        match (at, value) {
            (Some(i), Some(v)) => {
                let rest = lines[i].split_once('=')?.1.to_string();
                // Strings may hold a #; then the comment is lost, not the value.
                let comment = rest.find('#').filter(|_| !rest.contains('"') || rest.rfind('"') < rest.find('#')).map_or("", |c| &rest[c..]);
                lines[i] = format!("{key} = {v}{}{comment}", if comment.is_empty() { "" } else { "  " });
            }
            (Some(i), None) => {
                lines.remove(i);
            }
            (None, Some(v)) => lines.insert(first.max(lines[..last].iter().rposition(|l| !l.trim().is_empty()).map_or(0, |n| n + 1)), format!("{key} = {v}")),
            (None, None) => {}
        }
    }
    let text = lines.join("\n") + "\n";
    // What this cannot do, such as values over several lines, is left to the plain way.
    same(&text).then_some(text)
}

/// Fields that differ: table, name, and the new value or `None` if it is gone.
fn differences(path: &str, a: &Value, b: &Value, out: &mut Vec<(String, String, Option<String>)>) {
    let (Some(a), Some(b)) = (a.as_table(), b.as_table()) else { return };
    let keys: std::collections::BTreeSet<&String> = a.keys().chain(b.keys()).collect();
    for k in keys {
        match (a.get(k), b.get(k)) {
            (Some(x), Some(y)) if x.is_table() && y.is_table() => differences(&if path.is_empty() { k.clone() } else { format!("{path}.{k}") }, x, y, out),
            (x, y) if x != y => out.push((path.to_string(), k.clone(), y.map(plain))),
            _ => {}
        }
    }
}

/// As a person would write it: 0.1, not 0.10000000149011612.
fn plain(v: &Value) -> String {
    match v {
        Value::Float(x) => format!("{:?}", *x as f32),
        Value::Array(a) => format!("[{}]", a.iter().map(plain).collect::<Vec<_>>().join(", ")),
        other => other.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saving_keeps_the_comments() {
        for (id, text) in sylva_species::BUILTIN_RECIPES {
            let mut r = SpeciesRecipe::from_toml(text).unwrap();
            assert_eq!(keep_comments(text, &r).as_deref(), Some(*text), "{id}");
            r.growth.height *= 1.1;
            r.default_seed += 1;
            r.bark.base_moss = 0.123;
            r.foliage.summer_color = [0.1, 0.2, 0.3];
            let saved = keep_comments(text, &r).unwrap_or_else(|| panic!("{id} lost its comments"));
            assert_eq!(SpeciesRecipe::from_toml(&saved).unwrap().to_toml().unwrap(), r.to_toml().unwrap(), "{id}");
            assert_eq!(saved.matches('#').count(), text.matches('#').count(), "{id}");
        }
    }

    /// What the tree shows is the whole recipe, and reading it back gives the same plant.
    #[test]
    fn the_tree_holds_every_field() {
        for (id, text) in sylva_species::BUILTIN_RECIPES {
            let r = SpeciesRecipe::from_toml(text).unwrap();
            let back: SpeciesRecipe = table_of(&r).unwrap().try_into().unwrap();
            assert_eq!(back.to_toml().unwrap(), r.to_toml().unwrap(), "{id}");
        }
    }
}
