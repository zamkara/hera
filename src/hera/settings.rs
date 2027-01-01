//! Model, effort and permission mode of a Claude session, changed from its topic. An agent in a terminal has its own
//! ways for this, so there the wish is typed into it.
use super::{About, Hera};
use crate::{Result, words};

#[derive(Clone, Copy)]
pub(super) enum Setting {
    Model,
    Effort,
    Mode,
}

impl Setting {
    fn name(self) -> &'static str {
        match self {
            Self::Model => "model",
            Self::Effort => "effort",
            Self::Mode => "mode",
        }
    }

    /// What is offered with buttons. `default` is what Claude Code does when nothing is said.
    fn offered(self) -> &'static [&'static str] {
        match self {
            Self::Model => &["default", "fable", "opus", "sonnet", "haiku"],
            Self::Effort => &["default", "low", "medium", "high", "xhigh", "max"],
            Self::Mode => &["default", "acceptEdits", "plan", "auto", "dontAsk", "bypassPermissions"],
        }
    }

    fn takes(self, value: &str) -> bool {
        match self {
            // A model can also be given by its full name.
            Self::Model => !value.starts_with('-') && !value.is_empty() && value.chars().all(|it| it.is_ascii_alphanumeric() || "-._[]".contains(it)),
            _ => self.offered().contains(&value),
        }
    }
}

impl Hera {
    pub(super) fn setting(&mut self, topic: i64, which: Setting, value: &str) -> Result<()> {
        if self.memory.agents.contains_key(&topic) {
            let Some(running) = self.terminals.get(&topic) else { return self.offer_restart(topic) };
            return match which {
                Setting::Mode => running.terminal.press(&["shift+tab"]),
                _ => running.terminal.say(format!("/{} {value}", which.name()).trim()),
            };
        }
        let Some(about) = self.memory.topics.get(&topic) else { return self.flash(topic, words::CLAUDE_ONLY) };
        if value.is_empty() {
            let current = match which {
                Setting::Model => &about.model,
                Setting::Effort => &about.effort,
                Setting::Mode => &about.mode,
            };
            let text = words::current(which.name(), current.as_deref().unwrap_or("default"));
            let labels = which.offered().iter().map(|it| (*it).to_owned()).collect();
            return self.pick(topic, &text, labels, About::Setting(which), 0);
        }
        self.set(topic, which, value)
    }

    pub(super) fn set(&mut self, topic: i64, which: Setting, value: &str) -> Result<()> {
        if !which.takes(value) {
            return self.flash(topic, &words::not_offered(value, &which.offered().join(", ")));
        }
        let about = self.memory.topics.get_mut(&topic).ok_or(words::CLAUDE_ONLY)?;
        let value_kept = (value != "default").then(|| value.to_owned());
        match which {
            Setting::Model => about.model = value_kept,
            Setting::Effort => about.effort = value_kept,
            Setting::Mode => about.mode = value_kept,
        }
        self.remember()?;
        // Claude Code takes these when it starts. A quiet session starts again with the next message, a busy one first
        // finishes what it does.
        match self.sessions.get_mut(&topic) {
            Some(session) if session.idle.is_none() => session.stale = true,
            _ => drop(self.sessions.remove(&topic)),
        }
        let mut text = words::set(which.name(), value);
        if value == "bypassPermissions" {
            text = format!("{text}\n{}", words::BYPASS);
        }
        self.tell(topic, &text)
    }
}
