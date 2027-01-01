//! Starting an agent again, handing files to and from it, and updating Hera from Telegram.
use super::{About, Event, Hera};
use crate::{Result, terminal, unique, words};
use std::{
    fs::{self, OpenOptions},
    io::Write,
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
};

/// Where files from Telegram are put, inside the folder of the project.
const INBOX: &str = ".hera-inbox";
/// The most a bot may send.
const LARGEST: u64 = 50 * 1024 * 1024;

impl Hera {
    pub(super) fn offer_restart(&mut self, topic: i64) -> Result<()> {
        let Some(launch) = self.memory.started.get(&topic) else { return self.tell(topic, words::NOT_AN_AGENT) };
        let mut labels = vec![words::FRESH.to_owned()];
        if terminal::resume(&launch.kind).is_some() {
            labels.insert(0, words::CONTINUE.into());
        }
        // One question is enough.
        self.choices.retain(|it| it.topic != topic || !matches!(it.about, About::Restart));
        self.pick(topic, words::AGENT_ENDED, labels, About::Restart, 0)
    }

    pub(super) fn restart(&mut self, topic: i64, go_on: bool) -> Result<()> {
        if self.terminals.contains_key(&topic) {
            return Ok(());
        }
        if self.terminals.len() >= super::MOST_TERMINALS {
            return self.tell(topic, &words::full(super::MOST_TERMINALS));
        }
        let launch = self.memory.started.get(&topic).ok_or("no agent")?;
        let arguments = terminal::resume(&launch.kind).filter(|_| go_on).unwrap_or_default();
        self.run_agent(topic, arguments)?;
        self.flash(topic, words::STARTED_AGAIN)
    }

    /// The folder the agent of a topic works in.
    pub(super) fn folder_of(&self, topic: i64) -> Option<PathBuf> {
        let cwd = self.memory.started.get(&topic).map(|it| &it.cwd).or_else(|| self.memory.topics.get(&topic).map(|it| &it.cwd))?;
        self.files.still_inside(cwd).then(|| cwd.clone())
    }

    /// Puts a file from Telegram into the project and gives the message that tells the agent about it.
    pub(super) fn hand_over(&self, topic: i64, id: &str, name: &str, text: &str) -> Result<String> {
        let folder = self.folder_of(topic).ok_or(words::OUTSIDE)?;
        let bytes = self.telegram.file(id)?;
        Ok(words::attached(&keep(&folder, name, &bytes)?, text))
    }

    pub(super) fn get(&mut self, topic: i64, name: &str) -> Result<()> {
        if name.is_empty() {
            return self.tell(topic, words::GET_USAGE);
        }
        let file = self.folder_of(topic).and_then(|folder| {
            // Where it really is counts: a link must not lead out of the folder.
            let real = folder.join(name).canonicalize().ok()?;
            let fine = real.starts_with(&folder) && real.metadata().is_ok_and(|it| it.is_file() && it.len() <= LARGEST);
            fine.then_some(real)
        });
        let Some(file) = file else { return self.tell(topic, words::NO_FILE) };
        let name = file.file_name().and_then(|it| it.to_str()).unwrap_or("file");
        self.telegram.send_file(self.owner, topic, name, &fs::read(&file)?)
    }

    pub(super) fn new_folder(&mut self, topic: i64, name: &str) -> Result<()> {
        let one = !name.is_empty() && !name.starts_with(['.', '-']) && name.chars().all(|it| it.is_alphanumeric() || "-_.".contains(it));
        if !one {
            return self.tell(topic, words::FOLDER_USAGE);
        }
        let path = self.files.projects.join(name);
        if !path.is_dir() {
            fs::create_dir(&path)?;
        }
        self.tell(topic, &words::made(name))
    }

    pub(super) fn update(&mut self, topic: i64) -> Result<()> {
        if self.terminals.is_empty() {
            return self.install(topic);
        }
        let text = words::agents_stop(self.terminals.len());
        self.pick(topic, &text, vec![words::UPDATE.into(), words::CANCEL.into()], About::Update, 0)
    }

    /// Runs the install script beside everything else: it downloads.
    pub(super) fn install(&mut self, topic: i64) -> Result<()> {
        if self.updating {
            return Ok(());
        }
        self.updating = true;
        self.flash(topic, words::UPDATING)?;
        let (script, program, events) = (self.files.installer.clone(), self.files.program.clone(), self.events.clone());
        thread::spawn(move || {
            let done = fetch(&script, &program).map_err(|error| error.to_string());
            // When nobody listens any more, Hera is ending.
            let _ = events.send(Event::Updated(topic, done));
        });
        Ok(())
    }

    pub(super) fn updated(&mut self, topic: i64, done: std::result::Result<String, String>) -> Result<()> {
        self.updating = false;
        let version = done?;
        if version == format!("hera {}", env!("CARGO_PKG_VERSION")) {
            return self.flash(topic, words::NEWEST);
        }
        self.memory.updated = Some(topic);
        self.remember()?;
        self.over = true;
        self.tell(topic, &words::installed(&version))
    }
}

/// Installs over `program` and asks what is there now.
fn fetch(script: &str, program: &Path) -> Result<String> {
    let into = program.parent().ok_or("no folder")?;
    let mut shell = Command::new("sh")
        .env("HERA_NO_SETUP", "1")
        .env("HERA_BIN", into)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()?;
    shell.stdin.take().ok_or("no input")?.write_all(script.as_bytes())?;
    let done = shell.wait_with_output()?;
    if !done.status.success() {
        return Err(String::from_utf8_lossy(&done.stderr).trim().to_owned().into());
    }
    let says = Command::new(program).arg("--version").output()?;
    Ok(String::from_utf8_lossy(&says.stdout).trim().to_owned())
}

/// A new file in the inbox of the folder, and its path from there. Nothing that is there already is written to.
fn keep(folder: &Path, name: &str, bytes: &[u8]) -> Result<String> {
    let inbox = folder.join(INBOX);
    if !inbox.is_dir() {
        fs::create_dir(&inbox)?;
    }
    if inbox.canonicalize()? != inbox {
        return Err(format!("{INBOX} is not a plain folder").into());
    }
    // It is not part of the project.
    match OpenOptions::new().write(true).create_new(true).open(inbox.join(".gitignore")) {
        Ok(mut file) => file.write_all(b"*\n")?,
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
        Err(error) => return Err(error.into()),
    }
    let last = Path::new(name).file_name().and_then(|it| it.to_str()).unwrap_or("file");
    let plain: String = last.chars().map(|it| if it.is_alphanumeric() || "-_.".contains(it) { it } else { '_' }).collect();
    let short: String = plain.trim_start_matches('.').chars().rev().take(60).collect::<Vec<_>>().into_iter().rev().collect();
    let name = format!("{}-{short}", unique()?);
    let mut file = OpenOptions::new().write(true).create_new(true).mode(0o600).open(inbox.join(&name))?;
    file.write_all(bytes)?;
    Ok(format!("{INBOX}/{name}"))
}
