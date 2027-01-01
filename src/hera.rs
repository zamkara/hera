//! Turns what the owner does in Telegram into sessions, and what the sessions say into messages.
//! Everything that happens comes in through one queue, so nothing here is shared between threads.
use crate::{
    Result,
    claude::{Claude, Said},
    files::{Files, Launch, Memory, Topic, write},
    link::{self, Answer, Request, Wish},
    places::Earlier,
    telegram::{Message, Press, Telegram, Update, short},
    terminal::Terminal,
    tidy::{asks, needs_login, tidy, trust},
    unique, words,
};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
    sync::mpsc::{Receiver, Sender, channel},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

/// Sessions that may work at the same time.
const MOST: usize = 4;
const PAGE: usize = 8;
/// A screen that stays the same this long is sent.
const TICK: Duration = Duration::from_secs(3);
/// Agents in terminals at the same time.
const MOST_TERMINALS: usize = 8;
/// An agent that never stops drawing is written to after this time.
const READY_WITHIN: Duration = Duration::from_secs(25);
/// Some show their first screen before they read what is typed.
const READY_AFTER: Duration = Duration::from_secs(8);
/// Lines of a question that stay open: its choices.
const CHOICES: usize = 8;
/// Messages between agents until the owner writes again, so that two of them cannot talk on for ever.
const MOST_PASSED: usize = 20;
/// How long a passing notice stays.
const FLASH: Duration = Duration::from_secs(30);
const RETRY: Duration = Duration::from_secs(10);
/// After a week without any, Telegram begins to count updates somewhere else.
const COUNTED: u64 = 6 * 24 * 60 * 60;
const ANSWER_WITHIN: Duration = Duration::from_secs(30 * 60);
const SLEEP_AFTER: Duration = Duration::from_secs(30 * 60);
/// Leaves room under a question for what became of it.
const SHOWN: usize = 3500;
const BUTTON: usize = 60;

pub enum Event {
    /// The sender falls away when it is done, and only then is the next one asked for.
    Update(Box<Update>, Sender<()>),
    /// From the session with this number in this topic.
    Said(i64, u64, Said),
    /// An agent asks for another one.
    Asked(Request, Sender<Answer>),
    /// The install script is done for the topic that asked: the version that is there now, or why not.
    Updated(i64, std::result::Result<String, String>),
    Tick,
}

struct Session {
    claude: Claude,
    number: u64,
    /// Since when nothing is going on, or nothing while it works.
    idle: Option<Instant>,
    /// Its settings changed while it worked: it ends when it is done.
    stale: bool,
}

/// Buttons under one message, known by a name that never comes back: after a restart an old button must not answer a new question.
struct Choice {
    name: String,
    topic: i64,
    message: i64,
    text: String,
    labels: Vec<String>,
    about: About,
}

enum About {
    /// With what was written before there was a folder.
    Folder(Vec<Value>),
    Session(Vec<Earlier>),
    Agent,
    /// Which agent to log in.
    LoginPick,
    /// This one says it is not logged in.
    Login(String),
    /// The folder for this agent.
    AgentFolder(String),
    /// Keys for the screen above them, good only while it is still the same.
    Keys,
    /// May the agent of this topic reach that one.
    Link {
        to: i64,
    },
    /// How to start the agent of a topic again.
    Restart,
    Setting(Setting),
    /// Agents would stop for the update.
    Update,
    Permission {
        /// What Claude Code proposes for not asking again.
        always: Option<Value>,
        /// The parts of a long request above the buttons.
        above: Vec<i64>,
        request: String,
        input: Value,
        until: Instant,
    },
    Question {
        request: String,
        input: Value,
        until: Instant,
    },
}

impl About {
    fn request(&self) -> Option<(&str, &Value, Instant)> {
        match self {
            Self::Permission { request, input, until, .. } | Self::Question { request, input, until } => Some((request, input, *until)),
            _ => None,
        }
    }
}

mod extras;
mod login;
mod settings;
use settings::Setting;

/// An agent in a terminal of Hera.
struct Running {
    terminal: Terminal,
    name: String,
    /// The screen at the last look, and the one that was last sent.
    looked: String,
    sent: String,
    /// What the owner wrote last.
    said: String,
    /// What was written before the agent was there to read it, and since when it starts.
    waiting: Vec<String>,
    starting: Option<Instant>,
    /// The message with the screen. A newer one takes its place.
    shown: Option<i64>,
    /// The question of trust was answered: once is enough.
    trusted: bool,
    /// The agent that logs in here, when this is a login and no agent.
    login: Option<String>,
}

impl Running {
    fn new(terminal: Terminal, name: String, login: Option<String>) -> Self {
        let starting = login.is_none().then(Instant::now);
        let (looked, sent, said, waiting) = Default::default();
        Self { terminal, name, looked, sent, said, waiting, starting, shown: None, trusted: false, login }
    }
}

pub struct Hera {
    telegram: Telegram,
    owner: i64,
    bot: String,
    files: Files,
    memory: Memory,
    sessions: BTreeMap<i64, Session>,
    terminals: BTreeMap<i64, Running>,
    /// Who may reach whom, as long as Hera runs.
    links: BTreeSet<(i64, i64)>,
    passed: usize,
    updating: bool,
    /// Notices that go away by themselves.
    flashes: Vec<(i64, Instant)>,
    /// A new version is installed: end, so that the service starts it.
    over: bool,
    /// What Claude said last in a topic.
    last: BTreeMap<i64, String>,
    choices: Vec<Choice>,
    events: Sender<Event>,
    count: u64,
}

impl Hera {
    pub fn start(telegram: Telegram, owner: i64, files: Files, events: Sender<Event>) -> Result<Self> {
        let memory = files.memory()?;
        let bot = telegram.me()?.username;
        let commands: Vec<_> =
            words::COMMANDS.iter().map(|(command, description)| json!({ "command": command, "description": description })).collect();
        telegram.call::<Value>("setMyCommands", &json!({ "commands": commands, "scope": { "type": "chat", "chat_id": owner } }))?;
        let (poller, offset, heard, updates) = (telegram.clone(), memory.offset, memory.heard, events.clone());
        thread::spawn(move || poll(&poller, offset, heard, &updates));
        let ticks = events.clone();
        thread::spawn(move || {
            while ticks.send(Event::Tick).is_ok() {
                thread::sleep(TICK);
            }
        });
        let asked = events.clone();
        link::listen(&files.socket, move |request, reply| asked.send(Event::Asked(request, reply)).is_ok())?;
        println!("{}", words::AWAKE);
        let mut hera = Self {
            telegram,
            owner,
            bot,
            files,
            memory,
            sessions: BTreeMap::new(),
            terminals: BTreeMap::new(),
            links: BTreeSet::new(),
            passed: 0,
            updating: false,
            flashes: Vec::new(),
            over: false,
            last: BTreeMap::new(),
            choices: Vec::new(),
            events,
            count: 0,
        };
        if let Some(topic) = hera.memory.updated.take() {
            hera.remember()?;
            if let Err(error) = hera.tell(topic, &words::up(env!("CARGO_PKG_VERSION"))) {
                eprintln!("{error}");
            }
        }
        Ok(hera)
    }

    pub fn run(mut self, inbox: &Receiver<Event>) -> Result<()> {
        for event in inbox {
            self.take(event)?;
            if self.over {
                // Leaving with an error is what makes the service start again.
                return Err(words::RESTARTING.into());
            }
        }
        Ok(())
    }

    /// What goes wrong is said where it went wrong. Only a memory that cannot be written ends Hera.
    fn take(&mut self, event: Event) -> Result<()> {
        // Held until the end of this function.
        let _done;
        let (topic, done) = match event {
            Event::Tick => return self.tick(),
            Event::Said(topic, number, said) => (topic, self.heard(topic, number, said)),
            Event::Updated(topic, done) => (topic, self.updated(topic, done)),
            Event::Asked(request, reply) => {
                let from = request.from;
                let (answer, done) = match self.asked(request) {
                    Ok((ok, text)) => (Answer { ok, text }, Ok(())),
                    Err(error) => (Answer { ok: false, text: error.to_string() }, Err(error)),
                };
                // Nothing to do when the one who asked is gone.
                let _ = reply.send(answer);
                (from, done)
            }
            Event::Update(update, done) => {
                _done = done;
                // Noted before it is done: after a crash a message is missed, never done twice.
                self.memory.offset = update.update_id + 1;
                self.memory.heard = now();
                self.remember()?;
                match (update.message, update.callback_query) {
                    (Some(message), _) if self.is_owner(message.from.as_ref().map(|it| it.id), &message) => {
                        let topic = message.message_thread_id.unwrap_or_default();
                        self.passed = 0;
                        (topic, self.read(topic, &message))
                    }
                    (_, Some(press)) if press.message.as_ref().is_some_and(|it| self.is_owner(Some(press.from.id), it)) => {
                        let topic = press.message.as_ref().and_then(|it| it.message_thread_id).unwrap_or_default();
                        (topic, self.press(&press))
                    }
                    // Anybody else is not answered at all.
                    _ => return Ok(()),
                }
            }
        };
        if let Err(error) = done {
            eprintln!("{error}");
            if let Err(error) = self.tell(topic, &words::failed(&error.to_string())) {
                eprintln!("{error}");
            }
        }
        Ok(())
    }

    fn is_owner(&self, from: Option<i64>, message: &Message) -> bool {
        from == Some(self.owner) && message.chat.id == self.owner && message.chat.kind == "private"
    }

    fn remember(&self) -> Result<()> {
        write(&self.files.memory, &self.memory)
    }

    fn tell(&self, topic: i64, text: &str) -> Result<()> {
        self.telegram.send(self.owner, topic, text, None).map(drop)
    }

    /// Takes a message out of the chat. One that stays is not worth stopping for.
    fn delete(&self, message: i64) {
        if let Err(error) = self.telegram.call::<Value>("deleteMessage", &json!({ "chat_id": self.owner, "message_id": message })) {
            eprintln!("{error}");
        }
    }

    /// Says something that is of no use a moment later.
    fn flash(&mut self, topic: i64, text: &str) -> Result<()> {
        let message = self.telegram.send(self.owner, topic, text, None)?;
        self.flashes.push((message, Instant::now() + FLASH));
        Ok(())
    }

    fn working(&self) -> usize {
        self.sessions.values().filter(|it| it.idle.is_none()).count()
    }

    fn tick(&mut self) -> Result<()> {
        let now = Instant::now();
        self.sessions.retain(|_, it| it.idle.is_none_or(|since| now - since < SLEEP_AFTER));
        let choices = std::mem::take(&mut self.choices);
        self.choices = choices.into_iter().filter(|it| !self.is_late(it)).collect();
        for (&topic, _) in self.sessions.iter().filter(|(_, it)| it.idle.is_none()) {
            if let Err(error) = self.telegram.typing(self.owner, topic) {
                eprintln!("{error}");
            }
        }
        let (old, fresh): (Vec<_>, Vec<_>) = std::mem::take(&mut self.flashes).into_iter().partition(|it| it.1 <= now);
        self.flashes = fresh;
        old.into_iter().for_each(|it| self.delete(it.0));
        if let Err(error) = self.watch() {
            eprintln!("{error}");
        }
        Ok(())
    }

    // What the owner writes.

    fn read(&mut self, topic: i64, message: &Message) -> Result<()> {
        if message.forum_topic_created.is_some() || message.forum_topic_edited.is_some() {
            return Ok(());
        }
        let text = message.text.as_ref().or(message.caption.as_ref()).map_or("", |it| it.trim());
        let picture = message.photo.as_ref().and_then(|it| it.last());
        let document = message.document.as_ref();
        if picture.is_none() && document.is_none() {
            let (command, rest) = text.split_once(char::is_whitespace).unwrap_or((text, ""));
            match command.split('@').next().unwrap_or_default() {
                "/start" | "/help" => return self.tell(topic, words::HELP),
                "/new" => return self.new_session(topic, rest.trim()),
                "/list" => return self.list(topic),
                "/resume" => return self.resume(topic),
                "/stop" => return self.stop(topic),
                "/agent" => return self.new_agent(topic, rest.trim()),
                "/screen" => return self.show(topic, 0),
                "/up" => return self.show(topic, 1),
                "/key" => return self.key(topic, rest.trim()),
                "/update" => return self.update(topic),
                "/login" => return self.login_here(topic, rest.trim()),
                "/model" => return self.setting(topic, Setting::Model, rest.trim()),
                "/effort" => return self.setting(topic, Setting::Effort, rest.trim()),
                "/mode" => return self.setting(topic, Setting::Mode, rest.trim()),
                "/version" => return self.tell(topic, &words::up(env!("CARGO_PKG_VERSION"))),
                "/get" => return self.get(topic, rest.trim()),
                "/folder" => return self.new_folder(topic, rest.trim()),
                _ => {}
            }
            if text.is_empty() {
                return self.tell(topic, words::TEXT_AND_PICTURES);
            }
            if let Some(asked) = self.choices.iter().position(|it| it.topic == topic && matches!(it.about, About::Question { .. })) {
                let choice = self.choices.remove(asked);
                return self.answer(choice, text.into());
            }
            if self.terminals.get(&topic).is_some_and(|it| it.login.is_some()) {
                return self.login_input(topic, message.message_id, text);
            }
        }
        let attached = match (document, picture) {
            (Some(file), _) => Some((file.file_id.as_str(), file.file_name.clone().unwrap_or_else(|| "file".into()))),
            (None, Some(photo)) => Some((photo.file_id.as_str(), "photo.jpg".into())),
            _ => None,
        };
        if self.memory.agents.contains_key(&topic) {
            if !self.terminals.contains_key(&topic) {
                return self.offer_restart(topic);
            }
            let text = match attached {
                Some((id, name)) => self.hand_over(topic, id, &name, text)?,
                None => text.to_owned(),
            };
            return match self.terminals.get_mut(&topic) {
                Some(running) => {
                    running.said.clone_from(&text);
                    running.shown = None;
                    if running.starting.is_some() {
                        running.waiting.push(text);
                        Ok(())
                    } else {
                        running.terminal.say(&text)
                    }
                }
                None => self.offer_restart(topic),
            };
        }
        // Claude sees pictures itself. Any other file is put in its folder.
        if let Some(file) = document {
            if !self.memory.topics.contains_key(&topic) {
                return self.tell(topic, words::FOLDER_FIRST);
            }
            let name = file.file_name.clone().unwrap_or_else(|| "file".into());
            let content = self.hand_over(topic, &file.file_id, &name, text)?;
            return self.say(topic, &content.into());
        }
        let content = match picture {
            None => text.into(),
            Some(photo) => {
                let data = self.telegram.picture(&photo.file_id)?;
                let mut blocks = vec![json!({ "type": "image", "source": { "type": "base64", "media_type": "image/jpeg", "data": data } })];
                if !text.is_empty() {
                    blocks.push(json!({ "type": "text", "text": text }));
                }
                blocks.into()
            }
        };
        if self.memory.topics.contains_key(&topic) { self.say(topic, &content) } else { self.wait_for_folder(topic, content) }
    }

    fn say(&mut self, topic: i64, content: &Value) -> Result<()> {
        if !self.sessions.contains_key(&topic) {
            if self.working() >= MOST {
                return self.tell(topic, &words::full(MOST));
            }
            let about = self.memory.topics.get(&topic).ok_or("no session")?;
            if about.session.is_some() && self.files.in_terminals()?.iter().any(|it| it.session_id == about.session) {
                return self.tell(topic, words::ELSEWHERE);
            }
            if !self.files.still_inside(&about.cwd) {
                return self.tell(topic, words::OUTSIDE);
            }
            self.count += 1;
            let (number, events) = (self.count, self.events.clone());
            let surroundings = link::surroundings(&self.files.socket, &self.files.program, topic);
            let claude = Claude::start(&self.files.claude, about, &surroundings, move |said| {
                // When nobody listens any more, Hera is ending.
                let _ = events.send(Event::Said(topic, number, said));
            })?;
            self.sessions.insert(topic, Session { claude, number, idle: None, stale: false });
        }
        let session = self.sessions.get_mut(&topic).ok_or("no session")?;
        session.idle = None;
        session.claude.say(content)
    }

    fn new_session(&mut self, from: i64, name: &str) -> Result<()> {
        if name.is_empty() {
            return self.pick_folder(from, Vec::new());
        }
        match self.files.folder(name) {
            Some(cwd) => self.open_apart(from, cwd, None).map(drop),
            None => self.tell(from, &words::no_folder(name)),
        }
    }

    fn resume(&mut self, topic: i64) -> Result<()> {
        let earlier = self.files.earlier();
        if earlier.is_empty() {
            return self.tell(topic, words::NO_SESSIONS);
        }
        let labels = earlier.iter().map(|it| format!("{} · {}", short(&it.title, 40), self.files.short(&it.cwd))).collect();
        self.pick(topic, words::PICK_SESSION, labels, About::Session(earlier), 0)
    }

    fn list(&self, topic: i64) -> Result<()> {
        let mut all: Vec<_> = self
            .memory
            .topics
            .iter()
            .map(|(id, it)| {
                let state = match self.sessions.get(id) {
                    Some(Session { idle: None, .. }) => words::WORKING,
                    Some(_) => words::IDLE,
                    None => words::ASLEEP,
                };
                format!("{} · {} · {state}\n{}", it.name, self.files.short(&it.cwd), self.link(*id))
            })
            .collect();
        all.extend(self.terminals.iter().map(|(id, it)| format!("{}\n{}", it.name, self.link(*id))));
        all.extend(self.files.in_terminals()?.iter().map(|it| {
            let folder = self.files.short(&it.cwd);
            format!("{} · {folder} · {}", it.name.as_ref().unwrap_or(&folder), words::TERMINAL)
        }));
        if all.is_empty() {
            return self.tell(topic, words::NONE);
        }
        crate::telegram::parts(&all.join("\n\n"), SHOWN).into_iter().try_for_each(|part| self.tell(topic, part))
    }

    fn stop(&mut self, topic: i64) -> Result<()> {
        if let Some(running) = self.terminals.remove(&topic) {
            self.drop_keys(topic);
            return self.tell(topic, if running.login.is_some() { words::LOGIN_STOPPED } else { words::STOPPED_AGENT });
        }
        if self.sessions.remove(&topic).is_none() {
            return self.flash(topic, words::NOTHING_TO_STOP);
        }
        self.forget(topic);
        self.tell(topic, words::STOPPED)
    }

    // Topics.

    fn link(&self, topic: i64) -> String {
        format!("https://t.me/{}/{topic}", self.bot)
    }

    /// Always a topic of its own, so that an old conversation is never replaced by accident.
    fn open_apart(&mut self, from: i64, cwd: PathBuf, earlier: Option<Earlier>) -> Result<i64> {
        let (name, session) = earlier.map_or_else(|| (self.files.short(&cwd), None), |it| (it.title, Some(it.id)));
        let topic = self.telegram.create_topic(self.owner, &name)?;
        self.open(topic, Topic { cwd, name, session, ..Topic::default() })?;
        self.tell(from, &words::open_topic(&self.link(topic)))?;
        Ok(topic)
    }

    fn open(&mut self, topic: i64, about: Topic) -> Result<()> {
        let hello = if about.session.is_some() { words::continued(&about.name) } else { words::opened(&self.files.short(&about.cwd)) };
        self.memory.topics.insert(topic, about);
        self.remember()?;
        self.tell(topic, &hello)
    }

    // Agents in terminals of Hera.

    /// `/agent`, `/agent codex`, or `/agent codex my-app` with what the agent itself takes after it.
    fn new_agent(&mut self, from: i64, rest: &str) -> Result<()> {
        let mut parts = rest.split_whitespace();
        let Some(kind) = parts.next() else {
            let installed: Vec<String> = self.files.kinds().into_iter().filter(|it| self.files.installed(it).is_some()).collect();
            if installed.is_empty() {
                return self.tell(from, words::NO_AGENTS);
            }
            return self.pick(from, words::PICK_AGENT, installed, About::Agent, 0);
        };
        if self.files.installed(kind).is_none() {
            return self.tell(from, &words::no_kind(kind));
        }
        let Some(folder) = parts.next() else { return self.pick_agent_folder(from, kind) };
        let Some(cwd) = self.files.folder(folder) else { return self.tell(from, &words::no_folder(folder)) };
        self.start_agent(from, kind, &cwd, &parts.collect::<Vec<_>>())
    }

    fn pick_agent_folder(&mut self, from: i64, kind: &str) -> Result<()> {
        self.pick(from, words::PICK_FOLDER, self.files.folders(), About::AgentFolder(kind.into()), 0)
    }

    fn start_agent(&mut self, from: i64, kind: &str, cwd: &std::path::Path, arguments: &[&str]) -> Result<()> {
        if self.terminals.len() >= MOST_TERMINALS {
            return self.tell(from, &words::full(MOST_TERMINALS));
        }
        let name = format!("{kind} · {}", self.files.short(cwd));
        let topic = self.telegram.create_topic(self.owner, &name)?;
        self.memory.agents.insert(topic, name.clone());
        self.memory.started.insert(topic, Launch { kind: kind.into(), cwd: cwd.into() });
        self.remember()?;
        self.run_agent(topic, arguments)?;
        self.flash(topic, &words::started(&name))?;
        self.flash(from, &words::open_topic(&self.link(topic)))
    }

    /// The agent of this topic, in a terminal of its own.
    fn run_agent(&mut self, topic: i64, arguments: &[&str]) -> Result<()> {
        let Launch { kind, cwd } = self.memory.started.get(&topic).cloned().ok_or("no agent")?;
        if !self.files.still_inside(&cwd) {
            return Err(words::OUTSIDE.into());
        }
        let program = self.files.installed(&kind).ok_or_else(|| words::no_kind(&kind))?;
        let name = self.memory.agents.get(&topic).cloned().unwrap_or_default();
        let surroundings = link::surroundings(&self.files.socket, &self.files.program, topic);
        let terminal = Terminal::start(&program, arguments, &cwd, &surroundings)?;
        self.terminals.insert(topic, Running::new(terminal, name, None));
        Ok(())
    }

    fn key(&mut self, topic: i64, keys: &str) -> Result<()> {
        let Some(running) = self.terminals.get(&topic) else { return self.tell(topic, words::NOT_AN_AGENT) };
        let keys: Vec<_> = keys.split_whitespace().collect();
        if keys.is_empty() || running.terminal.press(&keys).is_err() {
            return self.flash(topic, words::UNKNOWN_KEY);
        }
        Ok(())
    }

    fn show(&mut self, topic: i64, up: usize) -> Result<()> {
        let Some(running) = self.terminals.get(&topic) else { return self.tell(topic, words::NOT_AN_AGENT) };
        let text = running.terminal.screen(up);
        self.screen(topic, text, true)
    }

    /// What came by itself is sent as a message, and `/screen` as it is drawn. Keys are under what seems to wait for
    /// one, and under a screen that was asked for.
    fn screen(&mut self, topic: i64, screen: String, as_drawn: bool) -> Result<()> {
        let said = self.terminals.get(&topic).map(|it| it.said.clone()).unwrap_or_default();
        let shown = if as_drawn { screen.clone() } else { tidy(&screen, &said) };
        let keys = as_drawn || asks(&screen);
        if shown.trim().is_empty() && !keys {
            return Ok(());
        }
        let shown = if shown.trim().is_empty() { words::EMPTY_SCREEN.to_owned() } else { shown };
        self.drop_keys(topic);
        let name = unique()?;
        let rows = keys.then(|| keypad(&name));
        let message = if as_drawn {
            self.telegram.screen(self.owner, topic, &shown, rows)?
        } else {
            // Of a long one the end is what matters.
            let skip = shown.chars().count().saturating_sub(SHOWN);
            let shown: String = shown.chars().skip(skip).collect();
            let message = match rows {
                Some(rows) => self.telegram.folded(self.owner, topic, &shown, CHOICES, Some(rows))?,
                None => self.telegram.send(self.owner, topic, &shown, None)?,
            };
            // While the agent adds to one answer, it stays one message.
            if let Some(old) = self.terminals.get_mut(&topic).and_then(|it| it.shown.replace(message)) {
                self.delete(old);
            }
            message
        };
        if keys {
            let labels = KEYS.iter().flat_map(|row| row.iter()).map(|it| (*it).to_owned()).collect();
            self.choices.push(Choice { name, topic, message, text: screen, labels, about: About::Keys });
        }
        Ok(())
    }

    fn drop_keys(&mut self, topic: i64) {
        self.choices.retain(|it| it.topic != topic || !matches!(it.about, About::Keys));
    }

    /// Sends the screens that came to rest, and says which agents ended.
    fn watch(&mut self) -> Result<()> {
        let (mut rested, mut ended, mut ready) = (Vec::new(), Vec::new(), Vec::new());
        for (&topic, running) in &mut self.terminals {
            let now = running.terminal.screen(0);
            let still = !now.is_empty() && now == running.looked;
            if running.terminal.ended() {
                ended.push((topic, now));
            } else if let Some(since) = running.starting {
                let waited = since.elapsed() >= READY_WITHIN;
                running.looked.clone_from(&now);
                // The folder was picked by the owner, so the question whether it is trusted is answered.
                if let Some(key) = trust(&now).filter(|_| still && !running.trusted) {
                    running.terminal.press(&[&key])?;
                    running.trusted = true;
                    running.starting = Some(Instant::now());
                    continue;
                }
                // A question is shown and waits for its answer: a message typed into it would answer it.
                if (still || waited) && (asks(&now) || needs_login(&now)) {
                    if now != running.sent {
                        running.sent.clone_from(&now);
                        rested.push((topic, now));
                    }
                } else if still && since.elapsed() >= READY_AFTER || waited {
                    running.starting = None;
                    running.sent = now;
                    ready.push((topic, std::mem::take(&mut running.waiting)));
                } else {
                    self.telegram.typing(self.owner, topic)?;
                }
            } else if now != running.looked {
                running.looked = now;
                self.telegram.typing(self.owner, topic)?;
            } else if still && now != running.sent {
                running.sent.clone_from(&now);
                rested.push((topic, now));
            }
        }
        for (topic, waiting) in ready {
            if waiting.is_empty() {
                let name = self.terminals.get(&topic).map(|it| it.name.clone()).unwrap_or_default();
                self.flash(topic, &words::ready(&name))?;
            } else if let Some(running) = self.terminals.get_mut(&topic) {
                // The screen with the answer follows.
                running.sent.clear();
                running.terminal.say(&waiting.join("\n"))?;
                running.said = waiting.join("\n");
            }
        }
        for (topic, text) in rested {
            if self.terminals.get(&topic).is_some_and(|it| it.login.is_some()) {
                self.login_screen(topic, text)?;
                continue;
            }
            let kind = needs_login(&text).then(|| self.memory.started.get(&topic).map(|it| it.kind.clone())).flatten();
            self.screen(topic, text, false)?;
            if let Some(kind) = kind {
                self.offer_login(topic, &kind)?;
            }
        }
        for (topic, last) in ended {
            let login = self.terminals.remove(&topic).is_some_and(|it| it.login.is_some());
            self.drop_keys(topic);
            if login {
                self.login_ended(topic, &last)?;
                continue;
            }
            if !last.is_empty() {
                self.telegram.screen(self.owner, topic, &last, None)?;
            }
            self.offer_restart(topic)?;
        }
        Ok(())
    }

    // Agents that reach each other.

    fn name(&self, topic: i64) -> Option<String> {
        // A login is nothing another agent may read or write to.
        if self.terminals.get(&topic).is_some_and(|it| it.login.is_none()) {
            return self.memory.agents.get(&topic).cloned();
        }
        self.memory.topics.get(&topic).map(|it| format!("claude · {}", self.files.short(&it.cwd)))
    }

    /// Whether it was done, and what to say to the agent.
    fn asked(&mut self, request: Request) -> Result<(bool, String)> {
        let from = request.from;
        let Some(asker) = self.name(from) else { return Ok((false, words::UNKNOWN_ASKER.into())) };
        let (to, text) = match request.wish {
            Wish::Agents => return Ok((true, self.others(from))),
            Wish::Read { to } => (to, None),
            Wish::Send { to, text } => (to, Some(text)),
        };
        let Some(other) = self.name(to).filter(|_| to != from) else { return Ok((false, words::NO_SUCH_AGENT.into())) };
        if !self.links.contains(&(from, to)) {
            self.ask_link(from, to, &other)?;
            return Ok((false, words::NOT_YET.into()));
        }
        let Some(text) = text else {
            let shown = self.terminals.get(&to).map(|it| it.terminal.screen(0)).or_else(|| self.last.get(&to).cloned());
            return Ok((true, shown.unwrap_or_default()));
        };
        if self.passed >= MOST_PASSED {
            return Ok((false, words::ENOUGH.into()));
        }
        self.passed += 1;
        let message = words::passed(&asker, from, &text);
        self.tell(to, &message)?;
        match self.terminals.get(&to) {
            Some(running) => running.terminal.say(&message)?,
            None => self.say(to, &message.into())?,
        }
        Ok((true, words::SENT.into()))
    }

    fn others(&self, from: i64) -> String {
        let state = |busy: bool| if busy { words::WORKING } else { words::IDLE };
        let terminals = self.terminals.iter().map(|(&id, it)| (id, state(it.looked != it.sent)));
        let claudes = self.memory.topics.keys().map(|&id| (id, state(self.sessions.get(&id).is_some_and(|it| it.idle.is_none()))));
        let all: Vec<_> = terminals
            .chain(claudes)
            .filter(|&(id, _)| id != from)
            .filter_map(|(id, state)| Some(format!("{id}  {}  {state}", self.name(id)?)))
            .collect();
        if all.is_empty() { words::NONE.into() } else { all.join("\n") }
    }

    fn ask_link(&mut self, from: i64, to: i64, other: &str) -> Result<()> {
        if self.choices.iter().any(|it| it.topic == from && matches!(it.about, About::Link { to: asked } if asked == to)) {
            return Ok(());
        }
        let text = words::may_link(other);
        self.pick(from, &text, vec![words::ALLOW.into(), words::DENY.into()], About::Link { to }, 0)
    }

    // Buttons.

    fn pick_folder(&mut self, topic: i64, first: Vec<Value>) -> Result<()> {
        self.pick(topic, words::PICK_FOLDER, self.files.folders(), About::Folder(first), 0)
    }

    /// All that is written in a topic without a folder waits for the same choice.
    fn wait_for_folder(&mut self, topic: i64, content: Value) -> Result<()> {
        let mut waiting = Vec::new();
        if let Some(at) = self.choices.iter().position(|it| it.topic == topic && matches!(&it.about, About::Folder(first) if !first.is_empty())) {
            let choice = self.choices.remove(at);
            self.settle(&choice, words::BELOW);
            if let About::Folder(first) = choice.about {
                waiting = first;
            }
        }
        waiting.push(content);
        self.pick_folder(topic, waiting)
    }

    /// A list of which some are shown at a time.
    fn pick(&mut self, topic: i64, text: &str, labels: Vec<String>, about: About, from: usize) -> Result<()> {
        let name = unique()?;
        let button = |text: &str, index: usize| json!([{ "text": short(text, BUTTON), "callback_data": format!("{name}:{index}") }]);
        let mut rows: Vec<_> = labels.iter().enumerate().skip(from).take(PAGE).map(|(index, label)| button(label, index)).collect();
        let next = from + PAGE;
        if next < labels.len() {
            // Further than the last one: the page that begins there.
            rows.push(button(words::MORE, labels.len() + next));
        }
        let message = self.telegram.send(self.owner, topic, text, Some(rows.into()))?;
        self.choices.push(Choice { name, topic, message, text: text.into(), labels, about });
        Ok(())
    }

    fn press(&mut self, press: &Press) -> Result<()> {
        let (name, index) = press.data.as_deref().and_then(|it| it.split_once(':')).unwrap_or_default();
        let found = self.choices.iter().position(|it| it.name == name).zip(index.parse::<usize>().ok());
        let note =
            if found.is_some() { json!({ "callback_query_id": press.id }) } else { json!({ "callback_query_id": press.id, "text": words::OLD }) };
        if let Err(error) = self.telegram.call::<Value>("answerCallbackQuery", &note) {
            eprintln!("{error}");
        }
        let Some((at, index)) = found else { return Ok(()) };
        let choice = self.choices.remove(at);
        if self.is_late(&choice) {
            return Ok(());
        }
        let Some(label) = choice.labels.get(index).cloned() else {
            self.delete(choice.message);
            return self.pick(choice.topic, &choice.text, choice.labels.clone(), choice.about, index - choice.labels.len());
        };
        match choice.about {
            About::Permission { ref request, ref input, ref above, ref always, .. } => {
                let allowed = index != 1;
                let session = self.sessions.get_mut(&choice.topic).ok_or(words::GONE)?;
                match always {
                    Some(rules) if index == 2 => session.claude.allow_always(request, input, rules)?,
                    _ if allowed => session.claude.allow(request, input)?,
                    _ => session.claude.deny(request, DENIED)?,
                }
                above.iter().chain([&choice.message]).for_each(|&it| self.delete(it));
                Ok(())
            }
            About::Question { .. } => self.answer(choice, label),
            About::Folder(first) => {
                self.delete(choice.message);
                let cwd = self.files.folder(&label).ok_or_else(|| words::no_folder(&label))?;
                if first.is_empty() {
                    return self.open_apart(choice.topic, cwd, None).map(drop);
                }
                let topic = if choice.topic == 0 {
                    self.open_apart(0, cwd, None)?
                } else {
                    self.open(choice.topic, Topic { name: label, cwd, ..Topic::default() })?;
                    choice.topic
                };
                first.iter().try_for_each(|content| self.say(topic, content))
            }
            About::LoginPick => {
                self.delete(choice.message);
                self.login(choice.topic, &label)
            }
            About::Login(ref kind) => {
                self.delete(choice.message);
                self.login(choice.topic, kind)
            }
            About::Agent => {
                self.delete(choice.message);
                self.pick_agent_folder(choice.topic, &label)
            }
            About::AgentFolder(ref kind) => {
                self.delete(choice.message);
                let cwd = self.files.folder(&label).ok_or_else(|| words::no_folder(&label))?;
                self.start_agent(choice.topic, kind, &cwd, &[])
            }
            About::Link { to } => {
                self.delete(choice.message);
                if label == words::ALLOW {
                    self.links.insert((choice.topic, to));
                }
                Ok(())
            }
            About::Restart => {
                self.delete(choice.message);
                self.restart(choice.topic, label == words::CONTINUE)
            }
            About::Setting(which) => {
                self.delete(choice.message);
                self.set(choice.topic, which, &label)
            }
            About::Update => {
                self.delete(choice.message);
                if label == words::UPDATE { self.install(choice.topic) } else { Ok(()) }
            }
            About::Keys => {
                // The screen may ask something else by now, which the owner has not seen.
                let same = self.terminals.get(&choice.topic).filter(|it| it.terminal.screen(0) == choice.text);
                let Some(running) = same else { return self.flash(choice.topic, words::OLD) };
                running.terminal.press(&[&label])?;
                // The buttons stay: a choice can take several keys.
                self.choices.push(choice);
                Ok(())
            }
            About::Session(mut earlier) => {
                self.delete(choice.message);
                let it = earlier.swap_remove(index);
                self.open_apart(choice.topic, it.cwd.clone(), Some(it)).map(drop)
            }
        }
    }

    /// Refuses what was answered too late.
    fn is_late(&mut self, choice: &Choice) -> bool {
        let late = choice.about.request().is_some_and(|(.., until)| until <= Instant::now());
        if late {
            self.refuse(choice);
            self.settle(choice, words::LATE);
        }
        late
    }

    /// Takes the buttons away. That they stay is not worth stopping for: they no longer do anything.
    fn settle(&self, choice: &Choice, note: &str) {
        if let Err(error) = self.telegram.settle(self.owner, choice.message, &format!("{}\n\n{note}", choice.text)) {
            eprintln!("{error}");
        }
    }

    fn withdraw(&self, choice: &Choice) {
        if let About::Permission { above, .. } = &choice.about {
            above.iter().for_each(|&it| self.delete(it));
        }
        self.delete(choice.message);
    }

    fn refuse(&mut self, choice: &Choice) {
        if let (Some(session), Some((request, ..))) = (self.sessions.get_mut(&choice.topic), choice.about.request())
            && let Err(error) = session.claude.deny(request, DENIED)
        {
            eprintln!("{error}");
        }
    }

    /// The questions of a session that is over.
    fn forget(&mut self, topic: i64) {
        let (gone, left) = std::mem::take(&mut self.choices).into_iter().partition(|it| it.topic == topic && it.about.request().is_some());
        self.choices = left;
        let gone: Vec<Choice> = gone;
        gone.iter().for_each(|it| self.withdraw(it));
    }

    // What a session says.

    fn heard(&mut self, topic: i64, number: u64, said: Said) -> Result<()> {
        let Some(session) = self.sessions.get_mut(&topic).filter(|it| it.number == number) else { return Ok(()) };
        let line = match said {
            Said::Line(line) => line,
            Said::End(why) => {
                let worked = session.idle.is_none();
                self.sessions.remove(&topic);
                self.forget(topic);
                return if worked { Err(why.into()) } else { Ok(()) };
            }
        };
        match line["type"].as_str().unwrap_or_default() {
            "system" if line["subtype"] == "init" => {
                session.idle = None;
                let id = line["session_id"].as_str().map(str::to_owned);
                if let Some(about) = self.memory.topics.get_mut(&topic).filter(|it| it.session != id) {
                    about.session = id;
                    self.remember()?;
                }
                Ok(())
            }
            // What its helpers say is for Claude, not for the owner.
            "assistant" if line["parent_tool_use_id"].is_null() => {
                let blocks = line["message"]["content"].as_array().into_iter().flatten();
                let text = blocks.filter_map(|it| it["text"].as_str()).collect::<Vec<_>>().join("\n\n");
                if text.trim().is_empty() {
                    return Ok(());
                }
                self.last.insert(topic, text.clone());
                self.telegram.write(self.owner, topic, &text)
            }
            "result" => {
                session.idle = Some(Instant::now());
                let failed = line["is_error"] == true;
                if session.stale {
                    self.sessions.remove(&topic);
                }
                if !failed {
                    return Ok(());
                }
                let errors = line["errors"].as_array().into_iter().flatten().filter_map(Value::as_str).collect::<Vec<_>>().join("\n");
                let why = if errors.is_empty() { line["result"].as_str().or(line["subtype"].as_str()).unwrap_or_default() } else { &errors };
                if needs_login(why) {
                    let why = words::failed(why);
                    self.sessions.remove(&topic);
                    self.tell(topic, &why)?;
                    return self.offer_login(topic, "claude");
                }
                Err(why.into())
            }
            "control_request" => {
                let request = line["request_id"].as_str().unwrap_or_default();
                if line["request"]["subtype"] == "can_use_tool" { self.ask(topic, request, &line["request"]) } else { session.claude.refuse(request) }
            }
            "control_cancel_request" => {
                let request = line["request_id"].as_str();
                if let Some(at) = self.choices.iter().position(|it| it.about.request().map(|(name, ..)| name) == request) {
                    let choice = self.choices.remove(at);
                    self.withdraw(&choice);
                }
                Ok(())
            }
            _ => Ok(()),
        }
    }

    fn ask(&mut self, topic: i64, request: &str, about: &Value) -> Result<()> {
        let asked = match about["tool_name"].as_str() {
            Some("AskUserQuestion") => self.question(topic, request, about["input"].clone()),
            tool => self.permission(topic, request, tool.unwrap_or_default(), about),
        };
        // A question that never arrived cannot be answered.
        if asked.is_err()
            && let Some(session) = self.sessions.get_mut(&topic)
        {
            session.claude.deny(request, DENIED)?;
        }
        asked
    }

    fn permission(&mut self, topic: i64, request: &str, tool: &str, about: &Value) -> Result<()> {
        let mut whole = format!("{}: {}\n\n{}", words::ASKS, plain(tool), detail(&about["input"]));
        let always = about["permission_suggestions"].as_array().filter(|it| !it.is_empty()).map(|_| about["permission_suggestions"].clone());
        if let Some(rules) = &always {
            whole = format!(
                "{whole}\n\n{}\n{}",
                words::ALWAYS_MEANS,
                rules.as_array().into_iter().flatten().map(detail).collect::<Vec<_>>().join("\n\n")
            );
        }
        // Every part is shown, and the buttons stand under the last one: nobody can agree to what they cannot see.
        let mut parts = crate::telegram::parts(&whole, SHOWN);
        let last = parts.pop().unwrap_or_default();
        let above = parts.into_iter().map(|part| self.telegram.folded(self.owner, topic, part, 0, None)).collect::<Result<Vec<_>>>()?;
        let name = unique()?;
        let mut buttons = json!([[
            { "text": words::ALLOW, "callback_data": format!("{name}:0"), "style": "success" },
            { "text": words::DENY, "callback_data": format!("{name}:1"), "style": "danger" },
        ]]);
        let mut labels = vec![words::ALLOW.to_owned(), words::DENY.to_owned()];
        if always.is_some() {
            labels.push(words::ALWAYS.into());
            if let Some(rows) = buttons.as_array_mut() {
                rows.push(json!([{ "text": words::ALWAYS, "callback_data": format!("{name}:2") }]));
            }
        }
        let message = self.telegram.folded(self.owner, topic, last, 0, Some(buttons))?;
        let about =
            About::Permission { always, above, request: request.into(), input: about["input"].clone(), until: Instant::now() + ANSWER_WITHIN };
        self.choices.push(Choice { name, topic, message, text: last.into(), labels, about });
        Ok(())
    }

    /// Claude may ask several things at once. They are asked one after the other: the first without an answer is next.
    fn question(&mut self, topic: i64, request: &str, input: Value) -> Result<()> {
        let question = next_question(&input).ok_or("AskUserQuestion: no question")?;
        let choices = question["options"].as_array().cloned().unwrap_or_default();
        let labels: Vec<String> = choices.iter().filter_map(|it| it["label"].as_str().map(str::to_owned)).collect();
        let mut text = question["question"].as_str().unwrap_or_default().to_owned();
        for choice in &choices {
            text += &format!("\n\n• {}: {}", choice["label"].as_str().unwrap_or_default(), choice["description"].as_str().unwrap_or_default());
        }
        text += &format!("\n\n{}", if question["multiSelect"] == true { words::SEVERAL } else { words::OWN });
        let until = Instant::now() + ANSWER_WITHIN;
        self.pick(topic, short(&text, SHOWN), labels, About::Question { request: request.into(), input, until }, 0)
    }

    fn answer(&mut self, choice: Choice, answer: String) -> Result<()> {
        if self.is_late(&choice) {
            return Ok(());
        }
        self.settle(&choice, &words::answered(&answer));
        let About::Question { request, mut input, .. } = choice.about else { return Ok(()) };
        let question = next_question(&input).and_then(|it| it["question"].as_str()).unwrap_or_default().to_owned();
        input["answers"][question] = answer.into();
        if next_question(&input).is_some() {
            return self.ask(choice.topic, &request, &json!({ "tool_name": "AskUserQuestion", "input": input }));
        }
        self.sessions.get_mut(&choice.topic).ok_or(words::GONE)?.claude.allow(&request, &input)
    }
}

/// The keys under a screen.
const KEYS: [&[&str]; 2] = [&["1", "2", "3", "y", "n"], &["up", "down", "enter", "esc"]];

fn keypad(name: &str) -> Value {
    let mut index = 0;
    let rows: Vec<Vec<Value>> = KEYS
        .iter()
        .map(|row| {
            row.iter()
                .map(|key| {
                    index += 1;
                    json!({ "text": key, "callback_data": format!("{name}:{}", index - 1) })
                })
                .collect()
        })
        .collect();
    rows.into()
}

/// What Claude hears. It is the only thing here that is not for the owner.
const DENIED: &str = "The owner refused this, or did not answer. Do not try to reach the same thing another way.";

fn next_question(input: &Value) -> Option<&Value> {
    input["questions"].as_array()?.iter().find(|it| it["question"].as_str().is_some_and(|question| input["answers"][question].is_null()))
}

/// Letters that change how the others look are written out.
fn plain(text: &str) -> String {
    let hidden = |it: char| {
        it.is_control() && it != '\n' || matches!(it, '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}')
    };
    text.chars().map(|it| if hidden(it) { it.escape_unicode().to_string() } else { it.to_string() }).collect()
}

/// What would be done, in full. Further lines of a value stand further in, so that they never look like another field.
fn detail(input: &Value) -> String {
    let all = input.as_object().into_iter().flatten();
    let shown = |value: &Value| plain(&value.as_str().map_or_else(|| value.to_string(), str::to_owned)).replace('\n', "\n    ");
    all.map(|(name, value)| format!("{}: {}", plain(name), shown(value))).collect::<Vec<_>>().join("\n")
}

/// From where to ask for updates.
fn start_at(offset: i64, heard: u64) -> i64 {
    if now().saturating_sub(heard) < COUNTED { offset } else { 0 }
}

/// One open connection, no timer. What was not done yet stays with Telegram, also when Hera falls over.
fn poll(telegram: &Telegram, mut offset: i64, mut heard: u64, events: &Sender<Event>) {
    loop {
        match telegram.updates(start_at(offset, heard)) {
            Ok(updates) => {
                for update in updates {
                    (offset, heard) = (update.update_id + 1, now());
                    let (done, wait) = channel();
                    if events.send(Event::Update(Box::new(update), done)).is_err() {
                        return;
                    }
                    // Nothing is ever sent: it ends when the other side is done.
                    let _ = wait.recv();
                }
            }
            Err(error) => {
                eprintln!("{error}");
                thread::sleep(RETRY);
            }
        }
    }
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs()
}

#[cfg(test)]
mod tests {
    use super::{COUNTED, detail, now, start_at};
    use serde_json::json;

    #[test]
    fn a_value_cannot_pretend_to_be_another_field() {
        assert_eq!(detail(&json!({ "command": "ls\nmode: safe" })), "command: ls\n    mode: safe");
        assert_eq!(detail(&json!({ "command": "a\u{202e}b\rc" })), "command: a\\u{202e}b\\u{d}c");
    }

    #[test]
    fn after_a_quiet_week_updates_are_counted_anew() {
        assert_eq!(start_at(9, now()), 9);
        assert_eq!(start_at(9, now() - COUNTED), 0);
    }
}
