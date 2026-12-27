//! Outside files the gates need: found, fetched and checked against their hashes.

use anyhow::{Context, Result, bail};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Deserialize)]
struct Models {
    model: Vec<Model>,
    /// Programs that checks run.
    #[serde(default)]
    tool: Vec<Model>,
}

#[derive(Debug, Deserialize)]
struct Model {
    name: String,
    files: Vec<Remote>,
}

#[derive(Debug, Deserialize)]
struct Remote {
    path: String,
    url: String,
    sha256: String,
}

#[derive(Debug, Deserialize)]
struct Reference {
    #[serde(default)]
    photo: Vec<Photo>,
}

#[derive(Debug, Deserialize)]
struct Photo {
    shows: String,
    file: String,
    sha256: String,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum State {
    Ready,
    Absent,
    WrongHash,
}

pub struct Input {
    pub local: PathBuf,
    pub url: String,
    pub sha256: String,
}

impl Input {
    pub fn state(&self) -> State {
        match std::fs::read(&self.local) {
            Err(_) => State::Absent,
            Ok(b) if hex(&b) == self.sha256 => State::Ready,
            Ok(_) => State::WrongHash,
        }
    }

    fn fetch(&self) -> Result<()> {
        std::fs::create_dir_all(self.local.parent().context("input has no folder")?)?;
        let partial = self.local.with_extension("part");
        let ok = Command::new("curl")
            .args(["--fail", "--silent", "--show-error", "--location", "--proto", "=https", "--max-time", "300"])
            // A busy server asks for patience (error 429): wait as long as it says, or longer each time.
            .args(["--retry", "6", "--retry-max-time", "240"])
            .args(["--user-agent", "asset-check/1.0", "--output"])
            .arg(&partial)
            .arg("--")
            .arg(&self.url)
            .status()
            .context("run curl")?
            .success();
        if !ok {
            bail!("could not fetch {}", self.url);
        }
        let found = hex(&std::fs::read(&partial)?);
        if found != self.sha256 {
            std::fs::remove_file(&partial)?;
            bail!("{} has changed: expected {}, got {found}", self.url, self.sha256);
        }
        Ok(std::fs::rename(partial, &self.local)?)
    }
}

pub fn hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

fn plain(name: &str) -> bool {
    let parts = Path::new(name).components();
    !name.is_empty() && parts.into_iter().all(|c| matches!(c, std::path::Component::Normal(_)))
}

/// Every input listed under `quality`, with its place under `store`.
pub fn list(quality: &Path, store: &Path) -> Result<Vec<Input>> {
    let read = |p: &Path| std::fs::read_to_string(p).with_context(|| format!("read {}", p.display()));
    let mut out = Vec::new();
    let models: Models = toml::from_str(&read(&quality.join("inputs.toml"))?)?;
    for (kind, m) in models.model.into_iter().map(|m| ("models", m)).chain(models.tool.into_iter().map(|m| ("tools", m))) {
        for f in m.files {
            if !plain(&m.name) || !plain(&f.path) {
                bail!("{}/{} is not a plain relative path", m.name, f.path);
            }
            out.push(Input { local: store.join(kind).join(&m.name).join(f.path), url: f.url, sha256: f.sha256 });
        }
    }
    let mut files: Vec<_> = std::fs::read_dir(quality.join("references"))?.map(|e| Ok(e?.path())).collect::<Result<_>>()?;
    files.retain(|p| p.extension().is_some_and(|e| e == "toml"));
    files.sort();
    for p in files {
        let id = p.file_stem().and_then(|s| s.to_str()).context("reference file name")?.to_owned();
        let r: Reference = toml::from_str(&read(&p)?).with_context(|| format!("parse {}", p.display()))?;
        for (i, photo) in r.photo.into_iter().enumerate() {
            if !plain(&photo.shows) {
                bail!("{id}: odd photo kind {}", photo.shows);
            }
            let ext = if photo.file.to_ascii_lowercase().ends_with(".png") { "png" } else { "jpg" };
            let name = format!("{:02}_{}.{ext}", i + 1, photo.shows);
            out.push(Input { local: store.join("photos").join(&id).join(name), url: photo.file, sha256: photo.sha256 });
        }
    }
    Ok(out)
}

/// Fetches whatever is not ready. Returns how many are ready, how many there are, and what went wrong.
pub fn setup(quality: &Path, store: &Path) -> Result<(usize, usize, Vec<String>)> {
    let all = list(quality, store)?;
    let mut problems = Vec::new();
    // One at a time: these are other people's servers.
    for i in all.iter().filter(|i| i.state() != State::Ready) {
        if let Err(e) = i.fetch() {
            problems.push(format!("{e:#}"));
        }
        std::thread::sleep(std::time::Duration::from_millis(1000));
    }
    Ok((all.iter().filter(|i| i.state() == State::Ready).count(), all.len(), problems))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notices_absent_and_changed_files() {
        let dir = std::env::temp_dir().join(format!("sylva_inputs_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let at = |name: &str| Input { local: dir.join(name), url: String::new(), sha256: hex(b"leaf") };
        std::fs::write(dir.join("a"), "leaf").unwrap();
        std::fs::write(dir.join("b"), "loaf").unwrap();
        assert_eq!([at("a"), at("b"), at("c")].map(|i| i.state()), [State::Ready, State::WrongHash, State::Absent]);
        std::fs::remove_dir_all(dir).unwrap();
        assert!(plain("textures/a.png") && !plain("../a") && !plain("/a"));
    }
}
