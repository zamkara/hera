//! Hera's own terminals, so that any agent can be used without another tool. One program in each, drawn the way a
//! terminal draws it: what goes to Telegram is its screen.
use crate::{Result, files::Files};
use portable_pty::{CommandBuilder, PtySize, native_pty_system};
use rustix::process::{Pid, Signal, kill_process_group};
use std::{
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{Sender, channel},
    },
    thread,
    time::Duration,
};

/// The agents Hera knows by name. Only those that are installed are offered, and you can name more yourself.
pub const KINDS: [&str; 28] = [
    "claude",
    "codex",
    "opencode",
    "agy",
    "gemini",
    "copilot",
    "cursor-agent",
    "qwen",
    "amp",
    "aider",
    "goose",
    "crush",
    "pi",
    "omp",
    "kimi",
    "grok",
    "droid",
    "kiro-cli",
    "cline",
    "hermes",
    "kilo",
    "qodercli",
    "letta",
    "mastracode",
    "devin",
    "muse",
    "maki",
    "openhands",
];

/// What makes an agent take up its last conversation of the folder again, for those where this is known.
pub fn resume(kind: &str) -> Option<&'static [&'static str]> {
    match kind {
        "codex" => Some(&["resume", "--last"]),
        "claude" | "opencode" | "agy" | "copilot" | "cursor-agent" | "pi" | "grok" | "hermes" => Some(&["--continue"]),
        _ => None,
    }
}
/// As wide as a phone shows, tall enough to hold an answer.
const COLUMNS: u16 = 44;
const ROWS: u16 = 100;
const HISTORY: usize = 2000;
const WIDE: u16 = 600;
/// An agent takes what comes at once for a paste, where enter is a new line. So enter follows a moment later.
const BEFORE_ENTER: Duration = Duration::from_millis(300);
const GRACE: Duration = Duration::from_secs(5);

/// The names that `/key` and the buttons know, and what a terminal sends for them.
fn bytes(key: &str) -> Option<Vec<u8>> {
    let named: &[u8] = match key {
        "enter" => b"\r",
        "esc" => b"\x1b",
        "tab" => b"\t",
        "shift+tab" => b"\x1b[Z",
        "space" => b" ",
        "backspace" => b"\x7f",
        "delete" => b"\x1b[3~",
        "home" => b"\x1b[H",
        "end" => b"\x1b[F",
        "pageup" => b"\x1b[5~",
        "pagedown" => b"\x1b[6~",
        "up" => b"\x1b[A",
        "down" => b"\x1b[B",
        "right" => b"\x1b[C",
        "left" => b"\x1b[D",
        _ => {
            if let Some(letter) = key.strip_prefix("ctrl+") {
                return match letter.as_bytes() {
                    [it @ b'a'..=b'z'] => Some(vec![it - b'a' + 1]),
                    _ => None,
                };
            }
            return (key.chars().count() == 1).then(|| key.as_bytes().to_vec());
        }
    };
    Some(named.to_vec())
}

struct Input {
    after: Duration,
    bytes: Vec<u8>,
}

pub struct Terminal {
    screen: Arc<Mutex<vt100::Parser>>,
    input: Sender<Input>,
    /// It is the leader of its own session, so this number also names everything it started.
    leader: Pid,
    over: Arc<AtomicBool>,
    /// Kept open as long as the program is.
    _master: Box<dyn portable_pty::MasterPty + Send>,
}

impl Files {
    /// The known agents and the ones you named. A name is the name of a program, never a path.
    pub fn kinds(&self) -> Vec<String> {
        let more = std::fs::read_to_string(&self.more).unwrap_or_default();
        let named =
            |it: &&str| !it.is_empty() && !it.starts_with(['.', '-', '#']) && it.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c));
        let mut all: Vec<String> = KINDS.iter().map(|it| (*it).to_owned()).collect();
        let more: Vec<_> = more.lines().map(str::trim).filter(named).filter(|it| !KINDS.contains(it)).map(str::to_owned).collect();
        all.extend(more);
        all
    }

    /// Where an agent is installed, if it is one Hera knows.
    pub fn installed(&self, kind: &str) -> Option<PathBuf> {
        self.kinds().iter().any(|it| it == kind).then(|| self.path.iter().map(|it| it.join(kind)).find(|it| it.is_file())).flatten()
    }
}

impl Terminal {
    pub fn start(program: &Path, arguments: &[&str], cwd: &Path, surroundings: &[(&str, std::ffi::OsString)]) -> Result<Self> {
        Self::sized(COLUMNS, program, arguments, cwd, surroundings)
    }

    /// For what must not be cut at the end of a line.
    pub fn wide(program: &Path, arguments: &[&str], cwd: &Path, surroundings: &[(&str, std::ffi::OsString)]) -> Result<Self> {
        Self::sized(WIDE, program, arguments, cwd, surroundings)
    }

    fn sized(columns: u16, program: &Path, arguments: &[&str], cwd: &Path, surroundings: &[(&str, std::ffi::OsString)]) -> Result<Self> {
        let pair = native_pty_system().openpty(PtySize { rows: ROWS, cols: columns, pixel_width: 0, pixel_height: 0 })?;
        let mut command = CommandBuilder::new(program);
        command.args(arguments);
        command.cwd(cwd);
        command.env("TERM", "xterm-256color");
        // Nobody sits at this computer: a browser that opens there helps no one, so agents are to show the link.
        command.env_remove("DISPLAY");
        command.env_remove("WAYLAND_DISPLAY");
        command.env("BROWSER", "false");
        command.env("NO_BROWSER", "true");
        command.env("NO_OPEN_BROWSER", "1");
        for (name, value) in surroundings {
            command.env(name, value);
        }
        let mut child = pair.slave.spawn_command(command)?;
        drop(pair.slave);
        let leader = child.process_id().and_then(|it| i32::try_from(it).ok()).and_then(Pid::from_raw).ok_or("the program has no process")?;

        let (input, typed) = channel::<Input>();
        let mut writer = pair.master.take_writer()?;
        // A thread of its own: a program that does not read must not hold up Hera.
        thread::spawn(move || {
            typed.iter().try_for_each(|it| {
                thread::sleep(it.after);
                writer.write_all(&it.bytes).and_then(|()| writer.flush())
            })
        });

        let size = (std::num::NonZeroU16::new(ROWS).ok_or("rows")?, std::num::NonZeroU16::new(columns).ok_or("columns")?);
        let screen = Arc::new(Mutex::new(vt100::Parser::new(size.0, size.1, HISTORY)));
        let (drawn, answers, mut reader) = (screen.clone(), input.clone(), pair.master.try_clone_reader()?);
        thread::spawn(move || {
            let mut buffer = [0; 8192];
            while let Ok(read @ 1..) = reader.read(&mut buffer) {
                let Ok(mut parser) = drawn.lock() else { return };
                parser.process(&buffer[..read]);
                // Programs ask their terminal things, and some do not go on without an answer.
                let asked = |question: &[u8]| buffer[..read].windows(question.len()).any(|it| it == question);
                let (row, column) = parser.screen().cursor_position();
                let replies = [(asked(b"\x1b[6n"), format!("\x1b[{};{}R", row + 1, column + 1)), (asked(b"\x1b[c"), "\x1b[?62;22c".to_owned())];
                for (_, reply) in replies.into_iter().filter(|it| it.0) {
                    // It is over when nobody takes it.
                    let _ = answers.send(Input { after: Duration::ZERO, bytes: reply.into_bytes() });
                }
            }
        });

        let over = Arc::new(AtomicBool::new(false));
        let ended = over.clone();
        thread::spawn(move || {
            // Only that it ended matters, not how.
            let _ = child.wait();
            ended.store(true, Ordering::SeqCst);
        });
        Ok(Self { screen, input, leader, over, _master: pair.master })
    }

    pub fn ended(&self) -> bool {
        self.over.load(Ordering::SeqCst)
    }

    /// What is on the screen, or a number of screens further up.
    pub fn screen(&self, up: usize) -> String {
        let Ok(mut parser) = self.screen.lock() else { return String::new() };
        parser.screen_mut().set_scrollback(up * usize::from(ROWS));
        let text = parser.screen().contents();
        parser.screen_mut().set_scrollback(0);
        text.lines().map(str::trim_end).filter(|it| !it.is_empty()).collect::<Vec<_>>().join("\n")
    }

    /// Writes a message and sends it.
    pub fn say(&self, text: &str) -> Result<()> {
        // What could steer the terminal is left out.
        let text: String = text.chars().filter(|it| !it.is_control() || *it == '\n').collect();
        let pasted = self.screen.lock().is_ok_and(|it| it.screen().bracketed_paste());
        let typed = if pasted { format!("\x1b[200~{text}\x1b[201~") } else { text.replace('\n', " ") };
        self.input.send(Input { after: Duration::ZERO, bytes: typed.into_bytes() })?;
        Ok(self.input.send(Input { after: BEFORE_ENTER, bytes: b"\r".to_vec() })?)
    }

    /// Nothing is pressed when one of the names is unknown.
    pub fn press(&self, keys: &[&str]) -> Result<()> {
        let all: Option<Vec<_>> = keys.iter().map(|it| bytes(it)).collect();
        for bytes in all.ok_or("unknown key")? {
            self.input.send(Input { after: Duration::from_millis(50), bytes })?;
        }
        Ok(())
    }
}

impl Drop for Terminal {
    fn drop(&mut self) {
        if self.ended() {
            return;
        }
        let (leader, over) = (self.leader, self.over.clone());
        // When it is over already there is nothing to stop.
        let _ = kill_process_group(leader, Signal::TERM);
        thread::spawn(move || {
            thread::sleep(GRACE);
            if !over.load(Ordering::SeqCst) {
                let _ = kill_process_group(leader, Signal::KILL);
            }
        });
    }
}
