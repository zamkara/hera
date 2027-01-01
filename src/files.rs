//! What Hera keeps on this computer: the token, who the owner is, and which topic belongs to which session.
use crate::Result;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{
    collections::BTreeMap,
    env,
    fs::{self, DirBuilder, OpenOptions},
    io::{ErrorKind, Write},
    os::unix::fs::{DirBuilderExt, OpenOptionsExt},
    path::{Path, PathBuf},
};

#[derive(Serialize, Deserialize)]
pub struct Settings {
    pub token: String,
    /// The account that is answered. 0 until the owner has written for the first time.
    pub owner: i64,
    /// Who that first message has to come from.
    #[serde(default)]
    pub username: String,
}

#[derive(Serialize, Deserialize, Clone, Default)]
pub struct Topic {
    pub cwd: PathBuf,
    pub name: String,
    pub session: Option<String>,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub effort: Option<String>,
    /// The permission mode.
    #[serde(default)]
    pub mode: Option<String>,
}

/// An agent that was started in a topic, so that it can be started there again.
#[derive(Serialize, Deserialize, Clone)]
pub struct Launch {
    pub kind: String,
    pub cwd: PathBuf,
}

#[derive(Serialize, Deserialize, Default)]
pub struct Memory {
    pub offset: i64,
    /// When the last update came, in seconds since 1970.
    #[serde(default)]
    pub heard: u64,
    /// By the number of the topic. Messages outside a topic have the number 0.
    pub topics: BTreeMap<i64, Topic>,
    /// Topics that had an agent in a terminal. They end with Hera, but the topic is still not one for Claude.
    #[serde(default)]
    pub agents: BTreeMap<i64, String>,
    #[serde(default)]
    pub started: BTreeMap<i64, Launch>,
    /// The topic that asked for an update, told once the new version is up.
    #[serde(default)]
    pub updated: Option<i64>,
}

#[derive(Clone)]
pub struct Files {
    pub settings: PathBuf,
    pub memory: PathBuf,
    /// Sessions are only opened inside this folder.
    pub projects: PathBuf,
    /// Where Claude Code keeps its conversations.
    pub conversations: PathBuf,
    pub services: PathBuf,
    pub claude: PathBuf,
    /// Where agents are looked for.
    pub path: Vec<PathBuf>,
    /// Where agents ask for each other, and the program they ask with.
    pub socket: PathBuf,
    pub program: PathBuf,
    /// More agents than Hera knows, one name in a line.
    pub more: PathBuf,
    /// What `/update` runs: the install script this version was built with.
    pub installer: String,
    pub server: String,
}

impl Files {
    pub fn of_this_computer() -> Result<Self> {
        let home = PathBuf::from(env::var_os("HOME").ok_or("HOME is not set")?);
        Ok(Self {
            settings: home.join(".config/hera/settings.json"),
            memory: home.join(".local/share/hera/memory.json"),
            projects: home.join("Projects").canonicalize().map_err(|error| format!("The folder ~/Projects cannot be opened: {error}"))?,
            conversations: home.join(".claude/projects"),
            services: home.join(".config/systemd/user"),
            claude: "claude".into(),
            socket: home.join(".local/share/hera/hera.sock"),
            program: env::current_exe()?,
            more: home.join(".config/hera/agents"),
            installer: include_str!("../install.sh").into(),
            path: env::var_os("PATH").map(|it| env::split_paths(&it).collect()).unwrap_or_default(),
            server: "https://api.telegram.org".into(),
        })
    }

    pub fn settings(&self) -> Result<Option<Settings>> {
        read(&self.settings)
    }

    pub fn memory(&self) -> Result<Memory> {
        Ok(read(&self.memory)?.unwrap_or_default())
    }
}

fn read<T: DeserializeOwned>(path: &Path) -> Result<Option<T>> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(serde_json::from_slice(&bytes)?)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.into()),
    }
}

/// Only for the owner of this account. Written beside the file first, so that a power cut never leaves half a file.
pub fn write(path: &Path, value: &impl Serialize) -> Result<()> {
    DirBuilder::new().recursive(true).mode(0o700).create(path.parent().ok_or("no folder")?)?;
    let new = path.with_extension("new");
    match fs::remove_file(&new) {
        Err(error) if error.kind() != ErrorKind::NotFound => return Err(error.into()),
        _ => {}
    }
    let mut file = OpenOptions::new().write(true).create_new(true).mode(0o600).open(&new)?;
    file.write_all(&serde_json::to_vec_pretty(value)?)?;
    file.sync_all()?;
    Ok(fs::rename(new, path)?)
}
