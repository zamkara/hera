//! A Telegram that writes down what it is asked to do, and an owner who writes and presses.
use hera::{Result, files::Files, hera::Hera, telegram::Telegram};
use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    os::unix::fs::symlink,
    path::Path,
    sync::{Arc, Mutex, mpsc},
    thread::{self, sleep},
    time::{Duration, Instant},
};
use tempfile::TempDir;

pub const OWNER: i64 = 7;

#[derive(Default)]
struct Desk {
    calls: Vec<(String, Value)>,
    updates: Vec<Value>,
    count: i64,
}

pub struct Fake {
    desk: Arc<Mutex<Desk>>,
    pub files: Files,
    pub home: TempDir,
}

impl Fake {
    pub fn new(claude: &Path) -> Result<Self> {
        let home = TempDir::new()?;
        let at = home.path().canonicalize()?;
        fs::create_dir_all(at.join("Projects/pear"))?;
        fs::create_dir_all(at.join("secret"))?;
        symlink(at.join("secret"), at.join("Projects/way-out"))?;
        fs::write(at.join("terminals"), "[]")?;
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let server = format!("http://{}", listener.local_addr()?);
        let desk = Arc::new(Mutex::new(Desk { count: 100, ..Desk::default() }));
        let behind = desk.clone();
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let desk = behind.clone();
                thread::spawn(move || serve(stream, &desk));
            }
        });
        let files = Files {
            settings: at.join("settings.json"),
            memory: at.join("memory.json"),
            projects: at.join("Projects"),
            conversations: at.join("conversations"),
            services: at.join("services"),
            claude: claude.into(),
            path: vec![at.join("bin")],
            socket: at.join("hera.sock"),
            program: env!("CARGO_BIN_EXE_hera").into(),
            more: at.join("agents"),
            installer: "true".into(),
            server,
        };
        Ok(Self { desk, files, home })
    }

    /// With the pretended Claude Code.
    pub fn pretended() -> Result<Self> {
        let mut fake = Self::new(Path::new("claude"))?;
        fake.files.claude = fake.home.path().join("claude");
        // A link, not a copy: a file that was just written may still be "busy" when it is run.
        symlink(Path::new("tests/claude.sh").canonicalize()?, &fake.files.claude)?;
        fs::create_dir(fake.home.path().join("bin"))?;
        symlink(Path::new("tests/agent.sh").canonicalize()?, fake.home.path().join("bin/codex"))?;
        fake.start()?;
        Ok(fake)
    }

    pub fn start(&self) -> Result<()> {
        let (telegram, files) = (Telegram::new(&self.files.server, "1:x"), self.files.clone());
        let (events, inbox) = mpsc::channel();
        let hera = Hera::start(telegram, OWNER, files, events)?;
        thread::spawn(move || hera.run(&inbox).expect("Hera goes on"));
        Ok(())
    }

    fn update(&self, mut update: Value) {
        let mut desk = self.desk.lock().expect("the desk");
        desk.count += 1;
        update["update_id"] = desk.count.into();
        desk.updates.push(update);
    }

    pub fn writes_as(&self, from: i64, topic: i64, text: &str) {
        let mut message = json!({ "message_id": 1, "from": { "id": from }, "chat": { "id": from, "type": "private" }, "text": text });
        if topic != 0 {
            message["message_thread_id"] = topic.into();
        }
        self.update(json!({ "message": message }));
    }

    /// A private message from somebody with a username.
    pub fn named(&self, from: i64, username: &str, text: &str) {
        let person = json!({ "id": from, "username": username });
        self.update(json!({ "message": { "message_id": 1, "from": person, "chat": { "id": from, "type": "private" }, "text": text } }));
    }

    /// The owner sends a file.
    pub fn sends(&self, topic: i64, name: &str, caption: &str) {
        let chat = json!({ "id": OWNER, "type": "private" });
        let mut message = json!({ "message_id": 1, "from": { "id": OWNER }, "chat": chat, "caption": caption });
        message["document"] = json!({ "file_id": "f", "file_name": name });
        message["message_thread_id"] = topic.into();
        self.update(json!({ "message": message }));
    }

    pub fn writes(&self, topic: i64, text: &str) {
        self.writes_as(OWNER, topic, text);
    }

    pub fn presses_as(&self, from: i64, topic: i64, data: &str) {
        let message = json!({ "message_id": 1, "message_thread_id": topic, "chat": { "id": OWNER, "type": "private" } });
        self.update(json!({ "callback_query": { "id": "p", "from": { "id": from }, "data": data, "message": message } }));
    }

    /// What was sent and said so, newest first. It is waited for.
    pub fn sent(&self, words: &str) -> Value {
        self.sent_within(words, Duration::from_secs(5))
    }

    pub fn sent_within(&self, words: &str, time: Duration) -> Value {
        let start = Instant::now();
        while start.elapsed() < time {
            let desk = self.desk.lock().expect("the desk");
            if let Some((_, body)) = desk.calls.iter().rev().find(|(_, body)| body.to_string().contains(words)) {
                return body.clone();
            }
            drop(desk);
            sleep(Duration::from_millis(20));
        }
        panic!("\"{words}\" did not come. There were: {:#?}", self.desk.lock().expect("the desk").calls);
    }

    /// Everything but what every start does.
    pub fn calls(&self) -> Vec<(String, Value)> {
        let desk = self.desk.lock().expect("the desk");
        desk.calls.iter().filter(|(method, _)| method != "getme" && method != "setmycommands").cloned().collect()
    }

    pub fn forget(&self) {
        self.desk.lock().expect("the desk").calls.clear();
    }

    /// A session in the folder `pear`, and the number of its topic.
    pub fn pear(&self) -> i64 {
        self.writes(0, "/new pear");
        let link = self.sent("https://t.me/hera/")["text"].as_str().expect("words").to_owned();
        link.rsplit('/').next().and_then(|it| it.parse().ok()).expect("a number")
    }

    pub fn told(&self) -> String {
        fs::read_to_string(self.home.path().join("told")).unwrap_or_default()
    }
}

/// The name behind a button.
pub fn button(sent: &Value, words: &str) -> String {
    let rows = sent["reply_markup"]["inline_keyboard"].as_array().expect("buttons");
    let found = rows
        .iter()
        .flat_map(|row| row.as_array().expect("a row"))
        .find(|it| it["text"].as_str().is_some_and(|text| text.to_lowercase().contains(&words.to_lowercase())));
    found.and_then(|it| it["callback_data"].as_str()).expect("the button").into()
}

fn serve(stream: TcpStream, desk: &Mutex<Desk>) {
    let mut from = BufReader::new(stream);
    loop {
        let (mut path, mut size) = (String::new(), 0);
        loop {
            let mut line = String::new();
            if from.read_line(&mut line).unwrap_or_default() == 0 {
                return;
            }
            let line = line.trim().to_lowercase();
            if line.is_empty() {
                break;
            }
            if let Some(length) = line.strip_prefix("content-length:") {
                size = length.trim().parse().expect("a length");
            } else if path.is_empty() {
                path = line.split(' ').nth(1).expect("a path").into();
            }
        }
        let mut body = vec![0; size];
        from.read_exact(&mut body).expect("a body");
        let answer = json!({ "ok": true, "result": answer(path.rsplit('/').next().expect("a method"), &body, desk) }).to_string();
        write!(from.get_mut(), "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\n\r\n{answer}", answer.len())
            .expect("an answer");
    }
}

fn answer(method: &str, body: &[u8], desk: &Mutex<Desk>) -> Value {
    if method == "getupdates" {
        sleep(Duration::from_millis(20));
        return desk.lock().expect("the desk").updates.drain(..).collect();
    }
    let mut desk = desk.lock().expect("the desk");
    let said = || json!({ "upload": String::from_utf8_lossy(body) });
    desk.calls.push((method.into(), serde_json::from_slice(body).unwrap_or_else(|_| said())));
    desk.count += 1;
    match method {
        "getme" => json!({ "username": "hera", "has_topics_enabled": true }),
        "getfile" => json!({ "file_path": "docs/file" }),
        "senddocument" => json!({ "message_id": desk.count }),
        "createforumtopic" => json!({ "message_thread_id": desk.count }),
        "sendmessage" => json!({ "message_id": desk.count, "chat": { "id": OWNER, "type": "private" } }),
        _ => json!(true),
    }
}
