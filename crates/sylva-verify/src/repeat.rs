//! Gate 3: separate processes, with different thread counts, must export the same bytes.

use crate::{RepeatLimits, Status};
use anyhow::{Context, Result, bail};
use rayon::prelude::*;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use sylva_core::SpeciesRecipe;

/// Every file under `dir` with its contents.
pub fn contents(dir: &Path) -> Result<BTreeMap<PathBuf, Vec<u8>>> {
    let mut out = BTreeMap::new();
    let mut todo = vec![dir.to_path_buf()];
    while let Some(d) = todo.pop() {
        for e in std::fs::read_dir(&d).with_context(|| format!("list {}", d.display()))? {
            let p = e?.path();
            if p.is_dir() {
                todo.push(p);
            } else {
                out.insert(p.strip_prefix(dir)?.to_path_buf(), std::fs::read(&p)?);
            }
        }
    }
    Ok(out)
}

/// Files that are not the same in both exports, including files only one of them has.
pub fn differences(a: &BTreeMap<PathBuf, Vec<u8>>, b: &BTreeMap<PathBuf, Vec<u8>>) -> Vec<String> {
    let names: std::collections::BTreeSet<_> = a.keys().chain(b.keys()).collect();
    names.into_iter().filter(|n| a.get(*n) != b.get(*n)).map(|n| n.display().to_string()).collect()
}

/// Has a process of its own build a species into `dir`. `--ktx2` goes in here once `sylva build` has it.
pub fn build(id: &str, threads: usize, dir: &Path) -> Result<()> {
    let _ = std::fs::remove_dir_all(dir);
    let out = Command::new(std::env::current_exe()?)
        .args(["build", id, "--tex-res", "256", "--gltf", "--force-impostor", "--out"])
        .arg(dir)
        .env("RAYON_NUM_THREADS", threads.to_string())
        .output()?;
    if !out.status.success() {
        bail!("building {id} failed: {}", String::from_utf8_lossy(&out.stderr));
    }
    Ok(())
}

/// What `sylva build` writes for a species.
pub fn export(id: &str, threads: usize, dir: &Path) -> Result<BTreeMap<PathBuf, Vec<u8>>> {
    build(id, threads, dir)?;
    let files = contents(dir)?;
    std::fs::remove_dir_all(dir)?;
    Ok(files)
}

pub fn run(recipes: &[SpeciesRecipe], lim: &RepeatLimits) -> Result<(Status, String, Vec<String>)> {
    if lim.threads.len() != lim.processes {
        bail!("gates.toml: [repeat] needs one thread count per process");
    }
    let tmp = std::env::temp_dir().join(format!("sylva_verify_{}", std::process::id()));
    let pool = rayon::ThreadPoolBuilder::new().num_threads(4).build()?;
    let rows: Vec<(String, Vec<String>, usize)> = pool.install(|| {
        recipes
            .par_iter()
            .map(|r| {
                let first = export(&r.id, lim.threads[0], &tmp.join(format!("{}_0", r.id)))?;
                let mut bad = Vec::new();
                for (i, &t) in lim.threads.iter().enumerate().skip(1) {
                    let next = export(&r.id, t, &tmp.join(format!("{}_{i}", r.id)))?;
                    bad.extend(differences(&first, &next).into_iter().map(|f| format!("{f} (run {}, {t} threads)", i + 1)));
                }
                Ok((r.id.clone(), bad, first.len()))
            })
            .collect::<Result<_>>()
    })?;
    let _ = std::fs::remove_dir_all(&tmp);
    let good = rows.iter().filter(|r| r.1.is_empty() && r.2 > 0).count();
    let files: usize = rows.iter().map(|r| r.2).sum();
    let details = rows
        .iter()
        .filter(|r| !r.1.is_empty())
        .map(|r| format!("{}: {} files differ, e.g. {}", r.0, r.1.len(), r.1[0]))
        .collect();
    Ok((
        Status::of(good == rows.len()),
        format!("{good} of {} species identical ({files} files, {} processes)", rows.len(), lim.processes),
        details,
    ))
}
