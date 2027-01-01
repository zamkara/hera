//! Where sessions may be, and which ones there already are.
use crate::{Result, files::Files};
use serde::Deserialize;
use serde_json::Value;
use std::{
    collections::HashSet,
    fs::{self, File},
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    process::Command,
    time::SystemTime,
};

/// A conversation can be hundreds of megabytes. Its folder stands at the beginning, its title at the end.
const EDGE: u64 = 64 * 1024;

pub struct Earlier {
    pub id: String,
    pub cwd: PathBuf,
    pub title: String,
    changed: SystemTime,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Open {
    pub session_id: Option<String>,
    pub name: Option<String>,
    pub cwd: PathBuf,
    kind: String,
}

impl Files {
    pub fn short(&self, path: &Path) -> String {
        path.strip_prefix(&self.projects).unwrap_or(path).display().to_string()
    }

    /// The real folder behind a name, or nothing when it is not inside Projects.
    pub fn folder(&self, name: &str) -> Option<PathBuf> {
        let real = self.projects.join(name).canonicalize().ok()?;
        (real.is_dir() && real != self.projects && real.starts_with(&self.projects)).then_some(real)
    }

    /// A folder that was fine when it was chosen may have become a way out since.
    pub fn still_inside(&self, path: &Path) -> bool {
        path.strip_prefix(&self.projects).ok().and_then(Path::to_str).and_then(|name| self.folder(name)).is_some_and(|real| real == path)
    }

    /// Conversations inside Projects, newest first.
    pub fn earlier(&self) -> Vec<Earlier> {
        let folders = fs::read_dir(&self.conversations).into_iter().flatten().flatten();
        let files = folders.flat_map(|it| fs::read_dir(it.path()).into_iter().flatten().flatten());
        let mut all: Vec<_> = files.filter_map(|it| self.conversation(&it.path())).collect();
        all.sort_by_key(|it| std::cmp::Reverse(it.changed));
        all
    }

    fn conversation(&self, path: &Path) -> Option<Earlier> {
        if path.extension()? != "jsonl" {
            return None;
        }
        let mut file = File::open(path).ok()?;
        let about = file.metadata().ok()?;
        let first = lines(&mut file, 0);
        let last = lines(&mut file, about.len().saturating_sub(EDGE));
        let cwd = PathBuf::from(first.iter().find_map(|it| it["cwd"].as_str())?);
        if !self.still_inside(&cwd) {
            return None;
        }
        let latest = |kind: &str, field: &str| {
            last.iter().rev().chain(first.iter().rev()).filter(|it| it["type"] == kind).find_map(|it| it[field].as_str().map(str::to_owned))
        };
        let title =
            latest("custom-title", "customTitle").or_else(|| latest("ai-title", "aiTitle")).or_else(|| latest("last-prompt", "lastPrompt"))?;
        Some(Earlier { id: path.file_stem()?.to_str()?.into(), cwd, title, changed: about.modified().ok()? })
    }

    /// Folders with a conversation come first, then the others by name.
    pub fn folders(&self) -> Vec<String> {
        let mut others: Vec<_> =
            fs::read_dir(&self.projects).into_iter().flatten().flatten().filter_map(|it| it.file_name().into_string().ok()).collect();
        others.retain(|name| !name.starts_with('.') && self.folder(name).is_some());
        others.sort_by_key(|name| name.to_lowercase());
        let mut seen = HashSet::new();
        let mut all: Vec<_> = self.earlier().iter().map(|it| self.short(&it.cwd)).filter(|name| self.folder(name).is_some()).chain(others).collect();
        all.retain(|name| seen.insert(name.clone()));
        all
    }

    /// Sessions that are open in a terminal of this computer.
    pub fn in_terminals(&self) -> Result<Vec<Open>> {
        let asked = Command::new(&self.claude).args(["agents", "--json"]).output()?;
        if !asked.status.success() {
            return Err(format!("claude agents: {}", String::from_utf8_lossy(&asked.stderr).trim()).into());
        }
        let mut all: Vec<Open> = serde_json::from_slice(&asked.stdout)?;
        all.retain(|it| it.kind == "interactive");
        Ok(all)
    }
}

/// The whole lines in one edge of a file. A line that was cut is not JSON, and falls out.
fn lines(file: &mut File, from: u64) -> Vec<Value> {
    let mut bytes = Vec::new();
    match file.seek(SeekFrom::Start(from)).and_then(|_| file.take(EDGE).read_to_end(&mut bytes)) {
        Ok(_) => bytes.split(|&it| it == b'\n').filter_map(|line| serde_json::from_slice(line).ok()).collect(),
        Err(_) => Vec::new(),
    }
}
