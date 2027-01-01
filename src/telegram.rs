//! The few things of the Bot API that Hera uses. <https://core.telegram.org/bots/api>
use crate::Result;
use base64::{Engine, prelude::BASE64_STANDARD};
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::{Value, json};
use std::{error::Error, fmt, thread::sleep, time::Duration};
use ureq::Agent;
use ureq::unversioned::multipart::{Form, Part};

/// How long Telegram may hold the connection open while there is nothing new.
const HOLD: u64 = 50;
const PLAIN: usize = 4000;
const RICH: usize = 30_000;
/// The largest file a bot may fetch.
const PICTURE: u64 = 20 * 1024 * 1024;
/// A short loss of the connection does not lose an answer.
const TRIES: usize = 12;
const BETWEEN: Duration = Duration::from_secs(5);

#[derive(Deserialize)]
pub struct Person {
    pub id: i64,
    pub username: Option<String>,
}

#[derive(Deserialize)]
pub struct Chat {
    pub id: i64,
    #[serde(rename = "type")]
    pub kind: String,
}

#[derive(Deserialize)]
pub struct Document {
    pub file_id: String,
    pub file_name: Option<String>,
}

#[derive(Deserialize)]
pub struct Photo {
    pub file_id: String,
}

#[derive(Deserialize)]
pub struct Message {
    pub message_id: i64,
    pub message_thread_id: Option<i64>,
    pub from: Option<Person>,
    pub chat: Chat,
    pub text: Option<String>,
    pub caption: Option<String>,
    pub photo: Option<Vec<Photo>>,
    pub document: Option<Document>,
    pub forum_topic_created: Option<Value>,
    pub forum_topic_edited: Option<Value>,
}

#[derive(Deserialize)]
pub struct Press {
    pub id: String,
    pub from: Person,
    pub data: Option<String>,
    pub message: Option<Message>,
}

#[derive(Deserialize)]
pub struct Update {
    pub update_id: i64,
    pub message: Option<Message>,
    pub callback_query: Option<Press>,
}

#[derive(Deserialize)]
pub struct Me {
    pub username: String,
    #[serde(default)]
    pub has_topics_enabled: bool,
}

#[derive(Deserialize)]
struct Answer<T> {
    result: Option<T>,
    description: Option<String>,
    parameters: Option<Parameters>,
}

#[derive(Deserialize)]
struct Parameters {
    retry_after: Option<u64>,
}

/// Either Telegram said no, or it is not known whether it was done.
#[derive(Debug)]
pub struct Failure {
    pub refused: bool,
    text: String,
}

impl fmt::Display for Failure {
    fn fmt(&self, to: &mut fmt::Formatter) -> fmt::Result {
        to.write_str(&self.text)
    }
}

impl Error for Failure {}

/// Parts of at most `size` letters, cut at the end of a line where there is one.
pub fn parts(text: &str, size: usize) -> Vec<&str> {
    let mut all = Vec::new();
    let mut rest = text;
    while let Some((limit, _)) = rest.char_indices().nth(size) {
        let line = rest[..limit].rfind('\n').filter(|&at| at > limit / 2);
        all.push(&rest[..line.unwrap_or(limit)]);
        rest = &rest[line.map_or(limit, |at| at + 1)..];
    }
    if !rest.trim().is_empty() {
        all.push(rest);
    }
    all
}

#[derive(Clone)]
pub struct Telegram {
    agent: Agent,
    server: String,
    token: String,
}

impl Telegram {
    pub fn new(server: &str, token: &str) -> Self {
        let agent = Agent::config_builder().http_status_as_error(false).timeout_global(Some(Duration::from_secs(HOLD + 15))).build().into();
        Self { agent, server: server.into(), token: token.into() }
    }

    /// The address holds the token, so an error never carries the address.
    fn once<T: DeserializeOwned>(&self, method: &str, body: &Value) -> Option<Answer<T>> {
        self.agent.post(format!("{}/bot{}/{method}", self.server, self.token)).send_json(body).ok()?.body_mut().read_json().ok()
    }

    fn call_within<T: DeserializeOwned>(&self, method: &str, body: &Value, tries: usize) -> std::result::Result<T, Failure> {
        let (mut refused, mut why) = (false, "no connection".to_owned());
        for turn in 1..=tries {
            let wait = match self.once::<T>(method, body) {
                Some(Answer { result: Some(result), .. }) => return Ok(result),
                Some(Answer { description, parameters, .. }) => {
                    (refused, why) = (true, description.unwrap_or_default());
                    let Some(seconds) = parameters.and_then(|it| it.retry_after) else { break };
                    Duration::from_secs(seconds)
                }
                None => {
                    refused = false;
                    BETWEEN
                }
            };
            if turn < tries {
                sleep(wait);
            }
        }
        Err(Failure { refused, text: format!("Telegram {method}: {why}") })
    }

    /// Tried again when the connection is lost: an answer that comes twice is better than one that never comes.
    pub fn call<T: DeserializeOwned>(&self, method: &str, body: &Value) -> std::result::Result<T, Failure> {
        self.call_within(method, body, TRIES)
    }

    /// Not tried again: a second topic would stay.
    pub fn create_topic(&self, chat: i64, name: &str) -> Result<i64> {
        #[derive(Deserialize)]
        struct Created {
            message_thread_id: i64,
        }
        Ok(self.call_within::<Created>("createForumTopic", &json!({ "chat_id": chat, "name": short(name, 128) }), 1)?.message_thread_id)
    }

    pub fn me(&self) -> Result<Me> {
        Ok(self.call("getMe", &json!({}))?)
    }

    pub fn updates(&self, offset: i64) -> Result<Vec<Update>> {
        Ok(self.call_within("getUpdates", &json!({ "offset": offset, "timeout": HOLD, "allowed_updates": ["message", "callback_query"] }), 1)?)
    }

    /// Shown for a few seconds. It is not worth a second try.
    pub fn typing(&self, chat: i64, topic: i64) -> Result<bool> {
        Ok(self.call_within("sendChatAction", &with_topic(json!({ "chat_id": chat, "action": "typing" }), topic), 1)?)
    }

    pub fn send(&self, chat: i64, topic: i64, text: &str, buttons: Option<Value>) -> Result<i64> {
        let mut body = json!({ "chat_id": chat, "text": short(text, PLAIN), "link_preview_options": { "is_disabled": true } });
        if let Some(rows) = buttons {
            body["reply_markup"] = json!({ "inline_keyboard": rows });
        }
        Ok(self.call::<Message>("sendMessage", &with_topic(body, topic))?.message_id)
    }

    /// The first line stands open, what follows is folded away until it is tapped. Of `open` lines at the end, such
    /// as the choices of a question, none are folded.
    pub fn folded(&self, chat: i64, topic: i64, text: &str, open: usize, buttons: Option<Value>) -> Result<i64> {
        let text = short(text, PLAIN);
        let from = text.find('\n').map_or(text.len(), |at| at + 1);
        let from = from + (text[from..].len() - text[from..].trim_start_matches('\n').len());
        let to = match open {
            0 => text.len(),
            _ => text.rmatch_indices('\n').nth(open - 1).map_or(0, |it| it.0),
        };
        let mut body = json!({ "chat_id": chat, "text": text, "link_preview_options": { "is_disabled": true } });
        if to > from {
            let units = |it: &str| it.encode_utf16().count();
            body["entities"] = json!([{ "type": "expandable_blockquote", "offset": units(&text[..from]), "length": units(&text[from..to]) }]);
        }
        if let Some(rows) = buttons {
            body["reply_markup"] = json!({ "inline_keyboard": rows });
        }
        Ok(self.call::<Message>("sendMessage", &with_topic(body, topic))?.message_id)
    }

    /// The screen of an agent, as it is. Of a long one the end is what matters.
    pub fn screen(&self, chat: i64, topic: i64, text: &str, buttons: Option<Value>) -> Result<i64> {
        let skip = text.chars().count().saturating_sub(PLAIN);
        let text: String = text.chars().skip(skip).collect();
        let mut body = json!({ "chat_id": chat, "text": text, "entities": [{ "type": "pre", "offset": 0, "length": text.encode_utf16().count() }] });
        if let Some(rows) = buttons {
            body["reply_markup"] = json!({ "inline_keyboard": rows });
        }
        Ok(self.call::<Message>("sendMessage", &with_topic(body, topic))?.message_id)
    }

    /// What Claude writes is Markdown. When Telegram cannot read it, the words still arrive.
    pub fn write(&self, chat: i64, topic: i64, markdown: &str) -> Result<()> {
        for part in parts(markdown, RICH) {
            let body = with_topic(json!({ "chat_id": chat, "rich_message": { "markdown": part } }), topic);
            if let Err(error) = self.call::<Value>("sendRichMessage", &body) {
                if !error.refused {
                    return Err(error.into());
                }
                eprintln!("{error}");
                for piece in parts(part, PLAIN) {
                    self.send(chat, topic, piece, None)?;
                }
            }
        }
        Ok(())
    }

    /// Replaces a question by what became of it, which also takes its buttons away.
    pub fn settle(&self, chat: i64, message: i64, text: &str) -> Result<()> {
        self.call::<Value>("editMessageText", &json!({ "chat_id": chat, "message_id": message, "text": short(text, PLAIN) }))?;
        Ok(())
    }

    /// A file that was sent to the bot.
    pub fn file(&self, id: &str) -> Result<Vec<u8>> {
        #[derive(Deserialize)]
        struct File {
            file_path: String,
        }
        let File { file_path } = self.call("getFile", &json!({ "file_id": id }))?;
        let fetched = self.agent.get(format!("{}/file/bot{}/{file_path}", self.server, self.token)).call().ok().filter(|it| it.status().is_success());
        Ok(fetched
            .and_then(|mut it| it.body_mut().with_config().limit(PICTURE).read_to_vec().ok())
            .ok_or("Telegram: the file could not be fetched")?)
    }

    /// The picture as Claude takes it: base64.
    pub fn picture(&self, id: &str) -> Result<String> {
        Ok(BASE64_STANDARD.encode(self.file(id)?))
    }

    pub fn send_file(&self, chat: i64, topic: i64, name: &str, bytes: &[u8]) -> Result<()> {
        let (chat, topic_name) = (chat.to_string(), topic.to_string());
        let mut form = Form::new().text("chat_id", &chat).part("document", Part::bytes(bytes).file_name(name));
        if topic != 0 {
            form = form.text("message_thread_id", &topic_name);
        }
        // The address holds the token, so the error never carries it.
        let sent = self.agent.post(format!("{}/bot{}/sendDocument", self.server, self.token)).send(form);
        let answer: Option<Answer<Value>> = sent.ok().and_then(|mut it| it.body_mut().read_json().ok());
        match answer {
            Some(Answer { result: Some(_), .. }) => Ok(()),
            Some(Answer { description, .. }) => Err(format!("Telegram sendDocument: {}", description.unwrap_or_default()).into()),
            None => Err("Telegram sendDocument: no connection".into()),
        }
    }
}

pub fn short(text: &str, size: usize) -> &str {
    text.char_indices().nth(size).map_or(text, |(end, _)| &text[..end])
}

fn with_topic(mut body: Value, topic: i64) -> Value {
    if topic != 0 {
        body["message_thread_id"] = topic.into();
    }
    body
}
