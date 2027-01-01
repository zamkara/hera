//! What lets an agent in one topic reach an agent in another: a socket only this account can open, and the
//! `hera agents`, `hera read` and `hera send` that the agents run. Who may reach whom, the owner decides.
use crate::Result;
use serde::{Deserialize, Serialize};
use std::{
    env,
    ffi::OsString,
    fs,
    io::{BufRead, BufReader, Read, Write},
    os::unix::{
        fs::PermissionsExt,
        net::{UnixListener, UnixStream},
    },
    path::{Path, PathBuf},
    sync::mpsc::{Sender, channel},
    thread,
};

/// The longest request that is read.
const LARGEST: u64 = 64 * 1024;
pub const USAGE: &str = "hera agents             the other agents: number, name, state
hera read <number>      what that agent shows or said last
hera send <number> <text>
The owner is asked in Telegram before two agents can reach each other.";

#[derive(Serialize, Deserialize, Debug)]
#[serde(tag = "do", rename_all = "lowercase")]
pub enum Wish {
    Agents,
    Read { to: i64 },
    Send { to: i64, text: String },
}

#[derive(Serialize, Deserialize)]
pub struct Request {
    /// The topic of the agent that asks.
    pub from: i64,
    #[serde(flatten)]
    pub wish: Wish,
}

#[derive(Serialize, Deserialize)]
pub struct Answer {
    pub ok: bool,
    pub text: String,
}

/// What an agent is given so that it can ask.
pub fn surroundings(socket: &Path, program: &Path, topic: i64) -> [(&'static str, OsString); 3] {
    [("HERA_SOCKET", socket.into()), ("HERA", program.into()), ("HERA_TOPIC", topic.to_string().into())]
}

pub fn listen(socket: &Path, ask: impl Fn(Request, Sender<Answer>) -> bool + Clone + Send + 'static) -> Result<()> {
    if let Some(folder) = socket.parent() {
        fs::create_dir_all(folder)?;
    }
    // One that was left behind is in the way.
    let _ = fs::remove_file(socket);
    let listener = UnixListener::bind(socket)?;
    fs::set_permissions(socket, fs::Permissions::from_mode(0o600))?;
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let ask = ask.clone();
            thread::spawn(move || {
                let mut line = String::new();
                let Ok(mut out) = stream.try_clone() else { return };
                if BufReader::new(stream.take(LARGEST)).read_line(&mut line).is_err() {
                    return;
                }
                let Ok(request) = serde_json::from_str(&line) else { return };
                let (reply, replied) = channel();
                if ask(request, reply)
                    && let Ok(answer) = replied.recv()
                    && let Ok(text) = serde_json::to_string(&answer)
                {
                    // Nothing to do when the one who asked is gone.
                    let _ = writeln!(out, "{text}");
                }
            });
        }
    });
    Ok(())
}

/// The side of the agent.
pub fn ask(arguments: &[String]) -> Result<()> {
    let wish = match arguments {
        [command] if command == "agents" => Wish::Agents,
        [command, to] if command == "read" => Wish::Read { to: to.parse()? },
        [command, to, text @ ..] if command == "send" && !text.is_empty() => Wish::Send { to: to.parse()?, text: text.join(" ") },
        _ => return Err(USAGE.into()),
    };
    let from = env::var("HERA_TOPIC").map_err(|_| "This only works for an agent that Hera started.")?.parse()?;
    let socket = PathBuf::from(env::var_os("HERA_SOCKET").ok_or("HERA_SOCKET is not set")?);
    let mut stream = UnixStream::connect(socket)?;
    writeln!(stream, "{}", serde_json::to_string(&Request { from, wish })?)?;
    let mut line = String::new();
    BufReader::new(stream).read_line(&mut line)?;
    let answer: Answer = serde_json::from_str(&line)?;
    if !answer.ok {
        return Err(answer.text.into());
    }
    println!("{}", answer.text);
    Ok(())
}
