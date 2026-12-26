//! Gates 5 (half), 7, 8, 9 and 20: what blind reviewers answered, read against the key of the batch (see `sylva review`).

use crate::Status;
use anyhow::{Context, Result, ensure};
use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::Path;

pub const TASKS: [&str; 6] = ["name", "variety", "defects", "closeup", "yardstick", "better"];

#[derive(Clone, Copy, Debug, Deserialize)]
pub struct ReviewLimits {
    pub reviewers: usize,
    pub missed_max: f32,
    pub named_min: f32,
    pub picked_max: f32,
    pub picked_pair_max: f32,
    pub judgements_per_pair: usize,
}

/// One line of quality/reviews/index.toml. Every batch that was started has one.
#[derive(Deserialize)]
struct Started {
    commit: String,
    state: String,
    /// The questions that were asked. Empty for all of them.
    #[serde(default)]
    only: Vec<String>,
}

#[derive(Deserialize)]
struct Index {
    #[serde(default)]
    batch: Vec<Started>,
}

pub struct Batch {
    pub commit: String,
    key: Value,
    /// Answers per question, one list for each reviewer.
    answers: BTreeMap<String, Vec<Value>>,
    names: BTreeMap<String, Vec<String>>,
    /// Second looks at reported defects: picture, kind, and whether the fault is real.
    second: Vec<Value>,
}

fn json(path: &Path) -> Result<Value> {
    let text = std::fs::read_to_string(path).with_context(|| path.display().to_string())?;
    serde_json::from_str(&text).with_context(|| path.display().to_string())
}

fn list<'a>(v: &'a Value, k: &str) -> &'a [Value] {
    v[k].as_array().map_or(&[], Vec::as_slice)
}

fn has_kind(v: &Value, k: &str, kind: &str) -> bool {
    list(v, k).iter().any(|f| f["kind"] == kind)
}

fn text<'a>(v: &'a Value, k: &str) -> &'a str {
    v[k].as_str().unwrap_or("")
}

/// The question whose answers a gate reads.
pub fn task(gate: u8) -> &'static str {
    match gate {
        5 => "variety",
        7 => "name",
        8 => "yardstick",
        9 => "defects",
        _ => "closeup",
    }
}

/// The latest completed batch that asked this question, if any.
pub fn latest(quality: &Path, task: &str) -> Result<Option<Batch>> {
    let index = quality.join("reviews/index.toml");
    if !index.exists() {
        return Ok(None);
    }
    let index: Index = toml::from_str(&std::fs::read_to_string(index)?)?;
    let Some(last) = index.batch.iter().rev().find(|b| b.state == "complete" && (b.only.is_empty() || b.only.iter().any(|t| t == task))) else { return Ok(None) };
    Batch::read(&quality.join("reviews").join(&last.commit), &quality.join("prompts/names.toml")).map(Some)
}

impl Batch {
    pub fn read(dir: &Path, names: &Path) -> Result<Self> {
        let key = json(&dir.join("key.json"))?;
        let mut answers = BTreeMap::new();
        let mut files: Vec<_> = std::fs::read_dir(dir.join("answers"))?.map(|e| Ok(e?.path())).collect::<Result<_>>()?;
        files.sort();
        for task in TASKS {
            let given: Vec<Value> = files.iter().filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with(&format!("{task}_")))).map(|p| json(p)).collect::<Result<_>>()?;
            for item in list(&key, task) {
                let full = given.iter().all(|g| g.as_array().is_some_and(|a| a.iter().any(|x| x["image"] == item["image"])));
                ensure!(full, "{task} {}: a reviewer gave no answer", item["image"]);
            }
            answers.insert(task.to_string(), given);
        }
        let second = dir.join("second_look.json");
        let second = if second.exists() { json(&second)?.as_array().cloned().unwrap_or_default() } else { Vec::new() };
        let commit = text(&key, "commit").chars().take(7).collect();
        Ok(Self { commit, key, answers, names: toml::from_str(&std::fs::read_to_string(names)?)?, second })
    }

    fn given(&self, task: &str, item: &Value) -> Vec<&Value> {
        self.answers[task].iter().filter_map(|a| a.as_array()?.iter().find(|x| x["image"] == item["image"])).collect()
    }

    /// The answer finds the planted fault or, where nothing is planted, finds nothing to say against Sylva.
    fn right(&self, task: &str, item: &Value, v: &Value) -> bool {
        let planted = &item["planted"];
        match task {
            "name" => {
                let said = text(v, "name").to_lowercase();
                self.names.get(text(item, "species")).is_some_and(|all| all.iter().any(|n| said.contains(n)))
            }
            "variety" => match (planted["same"].as_array(), planted["odd"].as_u64()) {
                (Some(pair), _) => list(v, "same").iter().any(|s| s.as_array().is_some_and(|s| pair.iter().all(|p| s.contains(p)))),
                (_, Some(odd)) => list(v, "odd").iter().any(|o| o.as_u64() == Some(odd)),
                _ => list(v, "same").is_empty() && list(v, "odd").is_empty(),
            },
            "yardstick" => v["artist"] == item["artist"],
            "better" => v["better"] == item["new"],
            // A planted fault may be given another kind, as long as it is seen.
            "defects" => list(v, "faults").is_empty() == planted.is_null(),
            _ => planted.as_str().map_or_else(|| list(v, "problems").is_empty(), |k| has_kind(v, "problems", k)),
        }
    }

    /// What the second look said about a report, if it had one.
    fn verdict(&self, item: &Value, kind: &str) -> Option<bool> {
        self.second.iter().find(|s| s["image"] == item["image"] && s["kind"] == kind).and_then(|s| s["real"].as_bool())
    }

    /// Right answers and answers, for the pictures that pass `which`.
    fn tally(&self, task: &str, which: impl Fn(&Value) -> bool) -> (usize, usize) {
        list(&self.key, task).iter().filter(|i| which(i)).fold((0, 0), |(hit, all), item| {
            let given = self.given(task, item);
            (hit + given.iter().filter(|v| self.right(task, item, v)).count(), all + given.len())
        })
    }

    pub fn judge(&self, gate: u8, lim: &ReviewLimits) -> (Status, String, Vec<String>) {
        let task = task(gate);
        let reviewers = self.answers[task].len();
        if reviewers < lim.reviewers {
            return (Status::Missing, format!("{reviewers} of {} reviewers have answered", lim.reviewers), Vec::new());
        }
        let share = |(hit, all): (usize, usize)| hit as f32 / all.max(1) as f32;
        let planted = self.tally(task, |i| !i["planted"].is_null());
        let seen = format!("planted {} of {} seen, commit {}", planted.0, planted.1, self.commit);
        if 1.0 - share(planted) > lim.missed_max {
            return (Status::Missing, format!("void: {seen}"), Vec::new());
        }
        let real: Vec<&Value> = list(&self.key, task).iter().filter(|i| i["planted"].is_null()).collect();
        let majority = |n: usize| n * 2 > reviewers;
        let mut details = Vec::new();
        let (ok, said) = match gate {
            7 => {
                let all = self.tally(task, |i| i["planted"].is_null());
                let weak: Vec<&str> = real.iter().filter(|i| !majority(self.given(task, i).iter().filter(|v| self.right(task, i, v)).count())).map(|i| text(i, "species")).collect();
                details.extend(weak.iter().map(|s| format!("    {s}: most reviewers did not recognise it")));
                (share(all) >= lim.named_min && weak.is_empty(), format!("{} of {} answers right", all.0, all.1))
            }
            8 => {
                let mut pairs: Vec<&str> = real.iter().map(|i| text(i, "against")).collect();
                pairs.sort_unstable();
                pairs.dedup();
                let all = self.tally(task, |i| i["planted"].is_null());
                let each: Vec<_> = pairs.iter().map(|p| (p, self.tally(task, |i| i["planted"].is_null() && text(i, "against") == *p))).collect();
                details.extend(each.iter().map(|(p, t)| format!("    {p:<22}told apart {} of {}{}", t.0, t.1, if share(*t) > lim.picked_pair_max { "  <-" } else { "" })));
                let ok = share(all) <= lim.picked_max && each.iter().all(|(_, t)| share(*t) <= lim.picked_pair_max && t.1 >= lim.judgements_per_pair);
                (ok, format!("artist's model told apart {} of {}", all.0, all.1))
            }
            9 => {
                let (mut confirmed, mut open) = (0, 0);
                for i in &real {
                    for kind in ["floating", "torn", "inverted", "untextured", "other"] {
                        let n = self.given(task, i).iter().filter(|v| has_kind(v, "faults", kind)).count();
                        if n == 0 {
                            continue;
                        }
                        let verdict = self.verdict(i, kind);
                        // Only the four kinds the gate names can fail it.
                        let counts = kind != "other";
                        confirmed += usize::from(counts && verdict == Some(true));
                        open += usize::from(counts && verdict.is_none());
                        let word = match verdict { Some(true) => "confirmed", Some(false) => "rejected", None => "not looked at again" };
                        details.push(format!("    {} {} {}: {kind} from {n} of {reviewers}, {word}", text(i, "image"), text(i, "species"), text(i, "view")));
                    }
                }
                if confirmed == 0 && open > 0 {
                    return (Status::Missing, format!("{open} reports need a second look; {seen}"), details);
                }
                (confirmed == 0, format!("{confirmed} confirmed, {open} not looked at again"))
            }
            20 => {
                // Most reviewers have to name a fault, and a fresh one has to say that a player would notice it. That one also gets
                // the planted faults, unmarked: whoever calls those harmless is no judge.
                let (mut bad, mut open, mut blind) = (0, 0, 0);
                for i in list(&self.key, task) {
                    if let Some(kind) = i["planted"].as_str() {
                        open += usize::from(self.verdict(i, kind).is_none());
                        blind += usize::from(self.verdict(i, kind) == Some(false));
                    }
                }
                for i in &real {
                    for kind in ["plastic", "wrong_shape", "streaks", "seams", "tiling"] {
                        let n = self.given(task, i).iter().filter(|v| has_kind(v, "problems", kind)).count();
                        if majority(n) {
                            let verdict = self.verdict(i, kind);
                            bad += usize::from(verdict == Some(true));
                            open += usize::from(verdict.is_none());
                            let word = match verdict { Some(true) => "a player would notice", Some(false) => "a player would not notice", None => "not looked at again" };
                            details.push(format!("    {} {} {}: {kind} from {n} of {reviewers}, {word}", text(i, "image"), text(i, "species"), text(i, "view")));
                        }
                    }
                }
                if blind > 0 {
                    return (Status::Missing, format!("void: the second look called {blind} planted faults harmless; {seen}"), details);
                }
                if bad == 0 && open > 0 {
                    return (Status::Missing, format!("{open} reports need a second look; {seen}"), details);
                }
                (bad == 0, format!("{bad} faults a player would notice, over {} close-ups", real.len()))
            }
            _ => {
                let fine = real.iter().filter(|i| self.given(task, i).iter().all(|v| self.right(task, i, v))).count();
                (fine == real.len(), format!("{fine} of {} species: eight plants of one kind", real.len()))
            }
        };
        (Status::of(ok), format!("{said}; {seen}"), details)
    }

    /// Every answer to a question, for reading.
    pub fn table(&self, task: &str) -> Vec<String> {
        let mut out = vec![String::new(), format!("== {task}: {} reviewers", self.answers[task].len())];
        for item in list(&self.key, task) {
            let given = self.given(task, item);
            let hits = given.iter().filter(|v| self.right(task, item, v)).count();
            let planted = if item["planted"].is_null() { String::new() } else { format!("  planted {}", item["planted"]) };
            out.push(format!("{} {:<18}{:<20}{hits}/{}{planted}", text(item, "image"), text(item, "species"), text(item, if task == "yardstick" { "against" } else { "view" }), given.len()));
            for v in given {
                match task {
                    "name" => out.push(format!("      {}", text(v, "name"))),
                    "variety" => out.push(format!("      same {} odd {}: {}", v["same"], v["odd"], text(v, "because"))),
                    "yardstick" => out.push(format!("      {}: {}", text(v, "artist"), text(v, "because"))),
                    "better" => out.push(format!("      {}: {}", text(v, "better"), text(v, "because"))),
                    "defects" => out.extend(list(v, "faults").iter().map(|f| format!("      {} at {},{}: {}", text(f, "kind"), f["x"], f["y"], text(f, "what")))),
                    _ => out.extend(list(v, "problems").iter().map(|f| format!("      {}: {}, {}", text(f, "kind"), text(f, "where"), text(f, "what")))),
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const LIM: ReviewLimits = ReviewLimits { reviewers: 3, missed_max: 0.2, named_min: 0.9, picked_max: 0.6, picked_pair_max: 0.7, judgements_per_pair: 30 };

    fn batch(task: &str, items: Value, answers: Vec<Value>) -> Batch {
        let mut all: BTreeMap<String, Vec<Value>> = TASKS.iter().map(|t| (t.to_string(), Vec::new())).collect();
        all.insert(task.into(), answers);
        Batch { commit: "test".into(), key: json!({ task: items }), answers: all, names: BTreeMap::from([("oak".into(), vec!["oak".into()])]), second: Vec::new() }
    }

    #[test]
    fn yardstick_passes_just_inside_the_limit_and_fails_just_past_it() {
        let items: Vec<Value> = (0..11).map(|i| json!({ "image": i, "against": "fern", "artist": "left", "planted": if i == 10 { json!("untextured") } else { Value::Null } })).collect();
        let picks = |hits: usize| (0..3).map(|r| (0..11).map(|i| json!({ "image": i, "artist": if i == 10 || i * 3 + r < hits { "left" } else { "right" } })).collect::<Value>()).collect::<Vec<_>>();
        assert_eq!(batch("yardstick", items.clone().into(), picks(18)).judge(8, &LIM).0, Status::Pass);
        assert_eq!(batch("yardstick", items.clone().into(), picks(19)).judge(8, &LIM).0, Status::Fail);
        // Fewer than 30 judgements prove nothing.
        assert_eq!(batch("yardstick", items[1..].to_vec().into(), picks(10)).judge(8, &LIM).0, Status::Fail);
    }

    #[test]
    fn missed_faults_void_a_question_and_silence_is_missing() {
        let items = json!([{ "image": 1, "species": "oak", "planted": null }, { "image": 2, "species": "oak", "planted": "torn" }]);
        let fault = |k: &str| json!([{ "image": 1, "faults": [] }, { "image": 2, "faults": [{ "kind": k }] }]);
        let blind = json!([{ "image": 1, "faults": [] }, { "image": 2, "faults": [] }]);
        assert_eq!(batch("defects", items.clone(), vec![fault("torn"), fault("other"), fault("torn")]).judge(9, &LIM).0, Status::Pass);
        assert_eq!(batch("defects", items.clone(), vec![fault("torn"), fault("torn"), blind]).judge(9, &LIM).0, Status::Missing);
        assert_eq!(batch("defects", items, vec![fault("torn")]).judge(9, &LIM).0, Status::Missing);
    }

    #[test]
    fn a_reported_defect_waits_for_a_second_look() {
        let items = json!([{ "image": 1, "species": "oak", "planted": null }, { "image": 2, "species": "oak", "planted": "torn" }]);
        let said = json!([{ "image": 1, "faults": [{ "kind": "floating" }] }, { "image": 2, "faults": [{ "kind": "torn" }] }]);
        let mut b = batch("defects", items, vec![said.clone(), said.clone(), said]);
        assert_eq!(b.judge(9, &LIM).0, Status::Missing);
        b.second = vec![json!({ "image": 1, "kind": "floating", "real": false })];
        assert_eq!(b.judge(9, &LIM).0, Status::Pass);
        b.second = vec![json!({ "image": 1, "kind": "floating", "real": true })];
        assert_eq!(b.judge(9, &LIM).0, Status::Fail);
    }

    #[test]
    fn close_ups_fail_on_a_fault_most_reviewers_name_and_a_player_would_notice() {
        let items = json!([{ "image": 1, "species": "oak", "planted": null }, { "image": 2, "species": "oak", "planted": "tiling" }]);
        let said = |k: &str| json!([{ "image": 1, "problems": [{ "kind": k }] }, { "image": 2, "problems": [{ "kind": "tiling" }] }]);
        let look = |plastic: Option<bool>, tiling: Option<bool>| -> Vec<Value> {
            [(1, "plastic", plastic), (2, "tiling", tiling)].into_iter().filter_map(|(i, k, real)| Some(json!({ "image": i, "kind": k, "real": real? }))).collect()
        };
        let judged = |first: [&str; 3], second| {
            let mut b = batch("closeup", items.clone(), first.map(said).to_vec());
            b.second = second;
            b.judge(20, &LIM).0
        };
        assert_eq!(judged(["plastic", "seams", "streaks"], look(None, Some(true))), Status::Pass);
        let most = ["plastic", "plastic", "streaks"];
        assert_eq!(judged(most, look(Some(true), Some(true))), Status::Fail);
        assert_eq!(judged(most, look(Some(false), Some(true))), Status::Pass);
        // Not looked at again, by nobody or by somebody who finds a planted fault harmless.
        assert_eq!(judged(most, look(None, Some(true))), Status::Missing);
        assert_eq!(judged(most, look(Some(false), None)), Status::Missing);
        assert_eq!(judged(most, look(Some(false), Some(false))), Status::Missing);
    }
}
