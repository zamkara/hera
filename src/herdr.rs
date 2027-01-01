//! Every other agent, through herdr: it knows which agent runs in which pane, and whether it works or waits.
//! <https://herdr.dev>. What comes back is the screen of the agent, not its conversation.
use crate::{Result, files::Files};
use serde::Deserialize;
use serde_json::Value;
use std::{path::Path, process::Command, thread::sleep, time::Duration};

/// The kinds `herdr agent start` knows.
pub const KINDS: [&str; 24] = [
    "pi",
    "claude",
    "codex",
    "gemini",
    "cursor",
    "devin",
    "agy",
    "cline",
    "omp",
    "mastracode",
    "opencode",
    "copilot",
    "kimi",
    "kiro",
    "droid",
    "amp",
    "grok",
    "hermes",
    "kilo",
    "qodercli",
    "qwen",
    "letta",
    "maki",
    "muse",
];
const LINES: &str = "60";
/// The shell of a new pane needs a moment before an agent can be started in it.
const TRIES: usize = 20;
const BETWEEN: Duration = Duration::from_millis(500);

#[derive(Deserialize, Clone)]
pub struct Agent {
    pub pane_id: String,
    pub agent: Option<String>,
    pub name: Option<String>,
    pub cwd: Option<String>,
    /// `idle`, `working`, `blocked`, `done` or `unknown`.
    pub agent_status: String,
    /// Grows with every change of the state.
    #[serde(default)]
    pub state_change_seq: u64,
}

/// herdr answers with JSON, also when it says no. Only the screen is plain text.
fn run(program: &Path, arguments: &[&str]) -> Result<String> {
    let done = Command::new(program).args(arguments).output().map_err(|error| format!("herdr could not be run: {error}"))?;
    if !done.status.success() {
        let said = String::from_utf8_lossy(&done.stderr);
        let message = serde_json::from_str::<Value>(&said).ok().and_then(|it| it["error"]["message"].as_str().map(str::to_owned));
        return Err(format!("herdr: {}", message.unwrap_or_else(|| said.trim().to_owned())).into());
    }
    Ok(String::from_utf8_lossy(&done.stdout).into_owned())
}

fn json(program: &Path, arguments: &[&str]) -> Result<Value> {
    Ok(serde_json::from_str(&run(program, arguments)?)?)
}

impl Files {
    pub fn agents(&self) -> Result<Vec<Agent>> {
        let mut said = json(&self.herdr, &["agent", "list"])?;
        Ok(serde_json::from_value(said["result"]["agents"].take())?)
    }

    pub fn screen(&self, pane: &str) -> Result<String> {
        let text = run(&self.herdr, &["agent", "read", pane, "--source", "recent-unwrapped", "--lines", LINES])?;
        let lines: Vec<_> = text.lines().map(str::trim_end).filter(|it| !it.is_empty()).collect();
        Ok(lines.join("\n"))
    }

    pub fn prompt(&self, pane: &str, text: &str) -> Result<()> {
        // A text that begins with a dash would be read as an option.
        let text = if text.starts_with('-') { format!(" {text}") } else { text.to_owned() };
        run(&self.herdr, &["agent", "prompt", pane, &text]).map(drop)
    }

    pub fn keys(&self, pane: &str, keys: &[&str]) -> Result<()> {
        let mut arguments = vec!["agent", "send-keys", pane];
        arguments.extend(keys);
        run(&self.herdr, &arguments).map(drop)
    }

    /// A workspace of its own, without taking the screen from whoever sits at the computer. Gives its pane.
    pub fn new_pane(&self, cwd: &Path, label: &str) -> Result<String> {
        let cwd = cwd.to_str().ok_or("herdr: the folder has no readable name")?;
        let made = json(&self.herdr, &["workspace", "create", "--cwd", cwd, "--label", label, "--no-focus"])?;
        Ok(made["result"]["root_pane"]["pane_id"].as_str().ok_or("herdr: no pane")?.to_owned())
    }

    pub fn close_pane(&self, pane: &str) -> Result<()> {
        run(&self.herdr, &["pane", "close", pane]).map(drop)
    }
}

/// Takes a while: it waits until the agent is ready.
pub fn start(program: &Path, name: &str, kind: &str, pane: &str) -> Result<()> {
    let arguments = ["agent", "start", name, "--kind", kind, "--pane", pane];
    for _ in 1..TRIES {
        match run(program, &arguments) {
            Err(error) if error.to_string().contains("not an available shell") => sleep(BETWEEN),
            done => return done.map(drop),
        }
    }
    run(program, &arguments).map(drop)
}
