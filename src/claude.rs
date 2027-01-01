//! One running Claude Code. It is spoken to in lines of JSON, the way its own Agent SDK does.
//! <https://code.claude.com/docs/en/headless>
use crate::{Result, files::Topic, unique};
use rustix::process::{Pid, PidfdFlags, Signal, WaitId, WaitIdOptions, kill_process_group, pidfd_open, pidfd_send_signal, waitid};
use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Read, Write},
    os::{fd::OwnedFd, unix::process::CommandExt},
    path::Path,
    process::{Child, Command, Stdio},
    sync::{
        Arc,
        mpsc::{Sender, channel},
    },
    thread,
    time::Duration,
};

/// How long it may take to stop by itself.
const GRACE: Duration = Duration::from_secs(5);

pub enum Said {
    Line(Value),
    /// It is over, with what it complained about last.
    End(String),
}

pub struct Claude {
    /// Written by a thread of its own: one that does not read must not hold up the others.
    input: Sender<String>,
    /// This very process. Its number could belong to another one later.
    process: Arc<OwnedFd>,
}

impl Claude {
    /// `hear` gets every line, and is asked from another thread.
    pub fn start(program: &Path, topic: &Topic, surroundings: &[(&str, std::ffi::OsString)], hear: impl Fn(Said) + Send + 'static) -> Result<Self> {
        let mut command = Command::new(program);
        command.args(["--print", "--output-format", "stream-json", "--input-format", "stream-json", "--verbose"]);
        // Without an answer to a question for permission nothing is done.
        let mode = topic.mode.as_deref().unwrap_or("default");
        command.args(["--permission-prompt-tool", "stdio", "--permission-mode", mode]);
        if mode == "bypassPermissions" {
            command.arg("--allow-dangerously-skip-permissions");
        }
        for (option, value) in [("--model", &topic.model), ("--effort", &topic.effort)] {
            if let Some(value) = value {
                command.args([option, value]);
            }
        }
        if let Some(session) = &topic.session {
            command.args(["--resume", session]);
        }
        command.envs(surroundings.iter().map(|(name, value)| (name, value)));
        let mut child =
            command.current_dir(&topic.cwd).process_group(0).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
        let process = Arc::new(pidfd_open(Pid::from_child(&child), PidfdFlags::empty())?);
        let mut stdin = child.stdin.take().ok_or("no input")?;
        let (input, lines) = channel::<String>();
        // A failed write means that it is over, which `listen` says.
        thread::spawn(move || lines.iter().try_for_each(|line| stdin.write_all(line.as_bytes())));
        thread::spawn(move || listen(child, hear));
        let claude = Self { input, process };
        claude.tell(&json!({ "type": "control_request", "request_id": unique()?, "request": { "subtype": "initialize" } }))?;
        Ok(claude)
    }

    fn tell(&self, line: &Value) -> Result<()> {
        Ok(self.input.send(format!("{line}\n"))?)
    }

    pub fn say(&self, content: &Value) -> Result<()> {
        self.tell(&json!({ "type": "user", "message": { "role": "user", "content": content }, "parent_tool_use_id": null }))
    }

    pub fn allow(&self, request: &str, input: &Value) -> Result<()> {
        self.answer(request, json!({ "behavior": "allow", "updatedInput": input }))
    }

    /// Allowed, and not asked again the way Claude Code itself proposed.
    pub fn allow_always(&self, request: &str, input: &Value, rules: &Value) -> Result<()> {
        self.answer(request, json!({ "behavior": "allow", "updatedInput": input, "updatedPermissions": rules }))
    }

    pub fn deny(&self, request: &str, why: &str) -> Result<()> {
        self.answer(request, json!({ "behavior": "deny", "message": why }))
    }

    fn answer(&self, request: &str, answer: Value) -> Result<()> {
        self.tell(&json!({ "type": "control_response", "response": { "subtype": "success", "request_id": request, "response": answer } }))
    }

    /// Something only a newer Claude Code asks for. Silence would leave it waiting.
    pub fn refuse(&self, request: &str) -> Result<()> {
        self.tell(&json!({ "type": "control_response", "response": { "subtype": "error", "request_id": request, "error": "not supported" } }))
    }
}

/// Closing its input would let it finish what it is doing. This stops it now.
impl Drop for Claude {
    fn drop(&mut self) {
        // When it is over already there is nothing to stop.
        if pidfd_send_signal(&self.process, Signal::TERM).is_ok() {
            let process = self.process.clone();
            thread::spawn(move || {
                thread::sleep(GRACE);
                let _ = pidfd_send_signal(&process, Signal::KILL);
            });
        }
    }
}

fn listen(mut child: Child, hear: impl Fn(Said)) {
    let mut complaints = child.stderr.take();
    let complaints = thread::spawn(move || {
        let mut text = Vec::new();
        if let Some(from) = &mut complaints {
            let _ = from.read_to_end(&mut text);
        }
        String::from_utf8_lossy(&text).trim().to_owned()
    });
    let output = child.stdout.take();
    let end = thread::spawn(move || end(child));
    for line in output.map(BufReader::new).into_iter().flat_map(|it| it.lines()).map_while(std::result::Result::ok) {
        if let Ok(value) = serde_json::from_str(&line) {
            hear(Said::Line(value));
        }
    }
    let ended = end.join().unwrap_or_default();
    let complaints = complaints.join().unwrap_or_default();
    hear(Said::End(if complaints.is_empty() { ended } else { complaints }));
}

/// Waits until it is over, and takes what it started with it. Its number stays taken until `wait`, so nobody else is hit.
fn end(mut child: Child) -> String {
    let leader = Pid::from_child(&child);
    if waitid(WaitId::Pid(leader), WaitIdOptions::EXITED | WaitIdOptions::NOWAIT).is_ok() {
        // Mostly there is nobody left.
        let _ = kill_process_group(leader, Signal::KILL);
    }
    child.wait().map_or_else(|error| error.to_string(), |status| status.to_string())
}
