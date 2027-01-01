//! Turns what the owner does in Telegram into sessions, and what the sessions say into messages.
//! Everything that happens comes in through one queue, so nothing here is shared between threads.
use crate::{
    Result,
    claude::{Claude, Said},
    files::{Files, Memory, Topic, Watched, write},
    herdr::{self, Agent},
    places::Earlier,
    telegram::{Message, Press, Telegram, Update, short},
    unique, words,
};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    path::PathBuf,
    sync::mpsc::{Receiver, Sender, channel},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

/// Sessions that may work at the same time.
const MOST: usize = 4;
const PAGE: usize = 8;
const TICK: Duration = Duration::from_secs(5);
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
    /// An agent was started for the topic that asked, with what went wrong if anything did.
    Started(i64, PathBuf, Watched, Option<String>),
    Tick,
}

struct Session {
    claude: Claude,
    number: u64,
    /// Since when nothing is going on, or nothing while it works.
    idle: Option<Instant>,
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
    Agent(Vec<Agent>),
    /// Keys for an agent that waits, good only while it waits for the same thing.
    Keys {
        pane: String,
        seen: u64,
    },
    Permission {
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
            Self::Permission { request, input, until } | Self::Question { request, input, until } => Some((request, input, *until)),
            _ => None,
        }
    }
}

pub struct Hera {
    telegram: Telegram,
    owner: i64,
    bot: String,
    files: Files,
    memory: Memory,
    sessions: BTreeMap<i64, Session>,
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
        println!("{}", words::AWAKE);
        Ok(Self { telegram, owner, bot, files, memory, sessions: BTreeMap::new(), choices: Vec::new(), events, count: 0 })
    }

    pub fn run(mut self, inbox: &Receiver<Event>) -> Result<()> {
        for event in inbox {
            self.take(event)?;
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
            Event::Started(from, cwd, watched, wrong) => (from, self.started(from, &cwd, watched, wrong)),
            Event::Update(update, done) => {
                _done = done;
                // Noted before it is done: after a crash a message is missed, never done twice.
                self.memory.offset = update.update_id + 1;
                self.memory.heard = now();
                self.remember()?;
                match (update.message, update.callback_query) {
                    (Some(message), _) if self.is_owner(message.from.as_ref().map(|it| it.id), &message) => {
                        let topic = message.message_thread_id.unwrap_or_default();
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
        if picture.is_none() {
            let (command, rest) = text.split_once(char::is_whitespace).unwrap_or((text, ""));
            match command.split('@').next().unwrap_or_default() {
                "/start" | "/help" => return self.tell(topic, words::HELP),
                "/new" => return self.new_session(topic, rest.trim()),
                "/list" => return self.list(topic),
                "/resume" => return self.resume(topic),
                "/stop" => return self.stop(topic),
                "/agents" => return self.agents(topic),
                "/agent" => return self.new_agent(topic, rest.trim()),
                "/screen" => return self.show(topic),
                "/key" => return self.key(topic, rest.trim()),
                "/close" => return self.close(topic),
                _ => {}
            }
            if text.is_empty() {
                return self.tell(topic, words::TEXT_AND_PICTURES);
            }
            if let Some(asked) = self.choices.iter().position(|it| it.topic == topic && matches!(it.about, About::Question { .. })) {
                let choice = self.choices.remove(asked);
                return self.answer(choice, text.into());
            }
        }
        if let Some(watched) = self.memory.agents.get(&topic) {
            return match picture {
                Some(_) => self.tell(topic, words::NO_PICTURES_HERE),
                None => self.prompt(topic, &watched.pane.clone(), text),
            };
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
            let claude = Claude::start(&self.files.claude, about, move |said| {
                // When nobody listens any more, Hera is ending.
                let _ = events.send(Event::Said(topic, number, said));
            })?;
            self.sessions.insert(topic, Session { claude, number, idle: None });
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
        if self.memory.agents.remove(&topic).is_some() {
            self.remember()?;
            return self.tell(topic, words::DETACHED);
        }
        if self.sessions.remove(&topic).is_none() {
            return self.tell(topic, words::NOTHING_TO_STOP);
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
        self.open(topic, Topic { cwd, name, session })?;
        self.tell(from, &words::open_topic(&self.link(topic)))?;
        Ok(topic)
    }

    fn open(&mut self, topic: i64, about: Topic) -> Result<()> {
        let hello = if about.session.is_some() { words::continued(&about.name) } else { words::opened(&self.files.short(&about.cwd)) };
        self.memory.topics.insert(topic, about);
        self.remember()?;
        self.tell(topic, &hello)
    }

    // Agents in herdr.

    fn agents(&mut self, topic: i64) -> Result<()> {
        let agents = self.files.agents()?;
        if agents.is_empty() {
            return self.tell(topic, words::NO_AGENTS);
        }
        let labels = agents.iter().map(|it| format!("{} · {}", name_of(it), it.agent_status)).collect();
        self.pick(topic, words::PICK_AGENT, labels, About::Agent(agents), 0)
    }

    /// A topic of its own that shows this agent. One that shows it already is used again.
    fn attach(&mut self, from: i64, agent: &Agent) -> Result<()> {
        if let Some((&topic, _)) = self.memory.agents.iter().find(|(_, it)| it.pane == agent.pane_id) {
            return self.tell(from, &words::open_topic(&self.link(topic)));
        }
        let name = name_of(agent);
        let topic = self.telegram.create_topic(self.owner, &name)?;
        let kind = agent.agent.clone().unwrap_or_default();
        // Not yet told anything: what it shows now follows at the next look.
        self.memory.agents.insert(topic, Watched { pane: agent.pane_id.clone(), kind, seen: u64::MAX, mine: false });
        self.remember()?;
        self.tell(topic, &words::watching(&name))?;
        self.tell(from, &words::open_topic(&self.link(topic)))
    }

    fn new_agent(&mut self, from: i64, rest: &str) -> Result<()> {
        let Some((kind, folder)) = rest.split_once(char::is_whitespace) else { return self.tell(from, words::AGENT_USAGE) };
        if !herdr::KINDS.contains(&kind) {
            return self.tell(from, &words::no_kind(kind));
        }
        let Some(cwd) = self.files.folder(folder.trim()) else { return self.tell(from, &words::no_folder(folder.trim())) };
        let pane = self.files.new_pane(&cwd, &format!("{kind} {}", self.files.short(&cwd)))?;
        let name = format!("hera-{:08x}", getrandom::u32()?);
        self.tell(from, words::STARTING)?;
        let (program, events, kind) = (self.files.herdr.clone(), self.events.clone(), kind.to_owned());
        thread::spawn(move || {
            let wrong = herdr::start(&program, &name, &kind, &pane).err().map(|it| it.to_string());
            let _ = events.send(Event::Started(from, cwd, Watched { pane, kind, seen: u64::MAX, mine: true }, wrong));
        });
        Ok(())
    }

    /// Also shown when it could not start: it may be waiting at a question of its own, and that is on its screen.
    fn started(&mut self, from: i64, cwd: &std::path::Path, watched: Watched, wrong: Option<String>) -> Result<()> {
        let name = format!("{} · {}", watched.kind, self.files.short(cwd));
        // Nothing runs there: no topic for it, and the empty pane goes again.
        if let Some(why) = &wrong
            && !self.files.agents()?.iter().any(|it| it.pane_id == watched.pane)
        {
            self.files.close_pane(&watched.pane)?;
            return self.tell(from, &words::failed(why));
        }
        let topic = self.telegram.create_topic(self.owner, &name)?;
        self.memory.agents.insert(topic, watched);
        self.remember()?;
        self.tell(topic, &words::watching(&name))?;
        if let Some(wrong) = wrong {
            self.tell(topic, &words::failed(&wrong))?;
        }
        self.tell(from, &words::open_topic(&self.link(topic)))
    }

    /// The agent of this topic, if its pane still holds the same one.
    fn agent(&self, topic: i64) -> Result<Option<Agent>> {
        let Some(watched) = self.memory.agents.get(&topic) else { return Ok(None) };
        Ok(self.files.agents()?.into_iter().find(|it| it.pane_id == watched.pane && it.agent.as_deref() == Some(&watched.kind)))
    }

    fn prompt(&mut self, topic: i64, pane: &str, text: &str) -> Result<()> {
        match self.agent(topic)? {
            None => self.tell(topic, words::AGENT_GONE),
            Some(agent) if agent.agent_status == "blocked" => self.tell(topic, words::AGENT_WAITS),
            Some(_) => self.files.prompt(pane, text),
        }
    }

    fn key(&mut self, topic: i64, keys: &str) -> Result<()> {
        let Some(agent) = self.agent(topic)? else { return self.tell(topic, words::NOT_AN_AGENT) };
        let keys: Vec<_> = keys.split_whitespace().filter(|it| !it.starts_with('-')).collect();
        if keys.is_empty() {
            return self.show(topic);
        }
        self.files.keys(&agent.pane_id, &keys)
    }

    fn show(&mut self, topic: i64) -> Result<()> {
        let Some(agent) = self.agent(topic)? else { return self.tell(topic, words::NOT_AN_AGENT) };
        self.screen(topic, &agent)
    }

    /// The screen, and under it the keys when the agent waits for an answer.
    fn screen(&mut self, topic: i64, agent: &Agent) -> Result<()> {
        let text = self.files.screen(&agent.pane_id)?;
        let text = if text.is_empty() { words::EMPTY_SCREEN.to_owned() } else { text };
        if agent.agent_status != "blocked" {
            return self.telegram.screen(self.owner, topic, &text, None).map(drop);
        }
        let name = unique()?;
        let keys = |row: &[&str], from: usize| -> Value {
            row.iter().enumerate().map(|(index, key)| json!({ "text": key, "callback_data": format!("{name}:{}", from + index) })).collect()
        };
        let rows = json!([keys(&KEYS[..3], 0), keys(&KEYS[3..], 3)]);
        let message = self.telegram.screen(self.owner, topic, &text, Some(rows))?;
        let labels = KEYS.iter().map(|it| (*it).to_owned()).collect();
        let about = About::Keys { pane: agent.pane_id.clone(), seen: agent.state_change_seq };
        self.choices.push(Choice { name, topic, message, text, labels, about });
        Ok(())
    }

    fn close(&mut self, topic: i64) -> Result<()> {
        let Some(watched) = self.memory.agents.get(&topic).cloned() else { return self.tell(topic, words::NOT_AN_AGENT) };
        if !watched.mine {
            return self.tell(topic, words::NOT_MINE);
        }
        self.files.close_pane(&watched.pane)?;
        self.memory.agents.remove(&topic);
        self.remember()?;
        self.tell(topic, words::CLOSED)
    }

    /// Says what changed in the agents that are shown.
    fn watch(&mut self) -> Result<()> {
        if self.memory.agents.is_empty() {
            return Ok(());
        }
        let agents = self.files.agents()?;
        for (topic, watched) in self.memory.agents.clone() {
            let Some(agent) = agents.iter().find(|it| it.pane_id == watched.pane && it.agent.as_deref() == Some(&watched.kind)) else {
                self.memory.agents.remove(&topic);
                self.remember()?;
                self.tell(topic, words::AGENT_GONE)?;
                continue;
            };
            if agent.agent_status == "working" {
                self.telegram.typing(self.owner, topic)?;
            } else if agent.state_change_seq != watched.seen {
                self.screen(topic, agent)?;
                if let Some(it) = self.memory.agents.get_mut(&topic) {
                    it.seen = agent.state_change_seq;
                }
                self.remember()?;
            }
        }
        Ok(())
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
            self.telegram.call::<Value>("deleteMessage", &json!({ "chat_id": self.owner, "message_id": choice.message }))?;
            return self.pick(choice.topic, &choice.text, choice.labels.clone(), choice.about, index - choice.labels.len());
        };
        match choice.about {
            About::Permission { ref request, ref input, .. } => {
                let allowed = index == 0;
                let session = self.sessions.get_mut(&choice.topic).ok_or(words::GONE)?;
                if allowed {
                    session.claude.allow(request, input)?
                } else {
                    session.claude.deny(request, DENIED)?
                }
                self.settle(&choice, if allowed { words::ALLOWED } else { words::DENIED });
                Ok(())
            }
            About::Question { .. } => self.answer(choice, label),
            About::Folder(first) => {
                self.telegram.settle(self.owner, choice.message, &label)?;
                let cwd = self.files.folder(&label).ok_or_else(|| words::no_folder(&label))?;
                if first.is_empty() {
                    return self.open_apart(choice.topic, cwd, None).map(drop);
                }
                let topic = if choice.topic == 0 {
                    self.open_apart(0, cwd, None)?
                } else {
                    self.open(choice.topic, Topic { name: label, cwd, session: None })?;
                    choice.topic
                };
                first.iter().try_for_each(|content| self.say(topic, content))
            }
            About::Agent(agents) => {
                self.telegram.settle(self.owner, choice.message, &label)?;
                self.attach(choice.topic, &agents[index])
            }
            About::Keys { ref pane, seen } => {
                // It may wait for something else by now, which the owner has not seen.
                let same =
                    self.agent(choice.topic)?.is_some_and(|it| it.pane_id == *pane && it.state_change_seq == seen && it.agent_status == "blocked");
                if !same {
                    return self.tell(choice.topic, words::OLD);
                }
                self.files.keys(pane, &[&label])?;
                // The buttons stay: a choice can take several keys.
                self.choices.push(choice);
                Ok(())
            }
            About::Session(mut earlier) => {
                self.telegram.settle(self.owner, choice.message, &label)?;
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
        gone.iter().for_each(|it| self.settle(it, words::GONE));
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
                if text.trim().is_empty() { Ok(()) } else { self.telegram.write(self.owner, topic, &text) }
            }
            "result" => {
                session.idle = Some(Instant::now());
                if line["is_error"] != true {
                    return Ok(());
                }
                let errors = line["errors"].as_array().into_iter().flatten().filter_map(Value::as_str).collect::<Vec<_>>().join("\n");
                let why = if errors.is_empty() { line["result"].as_str().or(line["subtype"].as_str()).unwrap_or_default() } else { &errors };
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
                    self.settle(&choice, words::GONE);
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
        let whole = format!("{}: {}\n\n{}", words::ASKS, plain(tool), detail(&about["input"]));
        // Every part is shown, and the buttons stand under the last one: nobody can agree to what they cannot see.
        let mut parts = crate::telegram::parts(&whole, SHOWN);
        let last = parts.pop().unwrap_or_default();
        for part in parts {
            self.tell(topic, part)?;
        }
        let name = unique()?;
        let buttons = json!([[
            { "text": words::ALLOW, "callback_data": format!("{name}:0"), "style": "success" },
            { "text": words::DENY, "callback_data": format!("{name}:1"), "style": "danger" },
        ]]);
        let message = self.telegram.send(self.owner, topic, last, Some(buttons))?;
        let about = About::Permission { request: request.into(), input: about["input"].clone(), until: Instant::now() + ANSWER_WITHIN };
        self.choices.push(Choice { name, topic, message, text: last.into(), labels: vec![words::ALLOW.into(), words::DENY.into()], about });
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

/// What an agent that waits can be answered with.
const KEYS: [&str; 6] = ["1", "2", "3", "up", "down", "enter"];

fn name_of(agent: &Agent) -> String {
    let kind = agent.agent.as_deref().unwrap_or("agent");
    let folder = agent.cwd.as_deref().and_then(|it| std::path::Path::new(it).file_name()).and_then(|it| it.to_str()).unwrap_or_default();
    format!("{} · {kind} · {folder}", agent.name.as_deref().unwrap_or(&agent.pane_id))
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
