//! Logging an agent in from its topic, for a computer nobody sits at: the link comes to the chat, and the code or the
//! address the browser ended at goes back.
use super::{About, Choice, Hera, KEYS, MOST_TERMINALS, Running, SHOWN, keypad};
use crate::{Result, link, terminal::Terminal, tidy::asks, unique, words};

/// How each agent is told to log in. The others ask by themselves when they start.
fn command(kind: &str) -> &'static [&'static str] {
    match kind {
        "codex" | "grok" => &["login", "--device-auth"],
        "claude" => &["auth", "login"],
        "copilot" => &["login", "--device-code"],
        "cursor-agent" | "agy" => &["login"],
        "opencode" => &["auth", "login"],
        "hermes" => &["model"],
        _ => &[],
    }
}

/// The address a login sends the browser back to. Only this computer is ever asked.
fn callback(text: &str) -> bool {
    let Some(rest) = text.strip_prefix("http://") else { return false };
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let Some((name, port)) = host.rsplit_once(':') else { return false };
    ["localhost", "127.0.0.1", "[::1]"].contains(&name) && port.parse::<u16>().is_ok() && !text.contains(char::is_whitespace)
}

/// The screen without its frames and empty room.
fn readable(screen: &str) -> String {
    let lines = screen.lines().map(|it| it.trim_matches(|c: char| c.is_whitespace() || ('\u{2500}'..='\u{259f}').contains(&c)));
    lines.filter(|it| !it.is_empty()).collect::<Vec<_>>().join("\n")
}

impl Hera {
    /// The agent that `/login` without a name means here.
    pub(super) fn login_here(&mut self, topic: i64, kind: &str) -> Result<()> {
        let here = self.memory.started.get(&topic).map(|it| it.kind.clone());
        let here = here.or_else(|| self.memory.topics.contains_key(&topic).then(|| "claude".to_owned()));
        match (kind.is_empty(), here) {
            (false, _) => self.login(topic, kind),
            (true, Some(kind)) => self.login(topic, &kind),
            (true, None) => {
                let installed = self.files.kinds().into_iter().filter(|it| self.files.installed(it).is_some()).collect();
                self.pick(topic, words::PICK_AGENT, installed, About::LoginPick, 0)
            }
        }
    }

    pub(super) fn offer_login(&mut self, topic: i64, kind: &str) -> Result<()> {
        // One question is enough.
        if self.choices.iter().any(|it| it.topic == topic && matches!(it.about, About::Login(_))) {
            return Ok(());
        }
        let text = words::not_logged_in(kind);
        self.pick(topic, &text, vec![words::LOG_IN.into()], About::Login(kind.into()), 0)
    }

    /// Runs the login in this topic. An agent that ran here makes room and is offered again afterwards.
    pub(super) fn login(&mut self, topic: i64, kind: &str) -> Result<()> {
        if !self.terminals.contains_key(&topic) && self.terminals.len() >= MOST_TERMINALS {
            return self.tell(topic, &words::full(MOST_TERMINALS));
        }
        let program = match kind {
            "claude" => self.files.claude.clone(),
            _ => self.files.installed(kind).ok_or_else(|| words::no_kind(kind))?,
        };
        let cwd = self.folder_of(topic).unwrap_or_else(|| self.files.projects.clone());
        let surroundings = link::surroundings(&self.files.socket, &self.files.program, topic);
        self.terminals.remove(&topic);
        self.drop_keys(topic);
        // So wide that no link is cut in two.
        let terminal = Terminal::wide(&program, command(kind), &cwd, &surroundings)?;
        self.terminals.insert(topic, Running::new(terminal, format!("login · {kind}"), Some(kind.into())));
        self.flash(topic, words::LOGIN_HOW)
    }

    /// What is written during a login is a code, or where the browser ended. Neither stays in the chat.
    pub(super) fn login_input(&mut self, topic: i64, message: i64, text: &str) -> Result<()> {
        self.delete(message);
        if callback(text) {
            let note = match ureq::get(text).call() {
                Ok(_) => words::PASSED_ON.to_owned(),
                Err(error) => words::failed(&error.to_string()),
            };
            return self.flash(topic, &note);
        }
        let running = self.terminals.get_mut(&topic).ok_or(words::GONE)?;
        running.terminal.say(text)
    }

    pub(super) fn login_screen(&mut self, topic: i64, screen: String) -> Result<()> {
        let shown = readable(&screen);
        if shown.is_empty() {
            return Ok(());
        }
        let skip = shown.chars().count().saturating_sub(SHOWN);
        let shown: String = shown.chars().skip(skip).collect();
        // With a link there is nothing to press, unless it says so.
        let keys = asks(&screen) || !shown.contains("http");
        self.drop_keys(topic);
        let name = unique()?;
        let message = self.telegram.send(self.owner, topic, &shown, keys.then(|| keypad(&name)))?;
        if let Some(old) = self.terminals.get_mut(&topic).and_then(|it| it.shown.replace(message)) {
            self.delete(old);
        }
        if keys {
            let labels = KEYS.iter().flat_map(|row| row.iter()).map(|it| (*it).to_owned()).collect();
            self.choices.push(Choice { name, topic, message, text: screen, labels, about: About::Keys });
        }
        Ok(())
    }

    pub(super) fn login_ended(&mut self, topic: i64, last: &str) -> Result<()> {
        // A Claude that started before does not know about the login.
        self.sessions.remove(&topic);
        let last = readable(last);
        let skip = last.chars().count().saturating_sub(SHOWN);
        let last: String = last.chars().skip(skip).collect();
        self.tell(topic, &format!("{last}\n\n{}", words::LOGIN_ENDED))?;
        if self.memory.started.contains_key(&topic) { self.offer_restart(topic) } else { Ok(()) }
    }
}

#[cfg(test)]
mod tests {
    use super::callback;

    #[test]
    fn only_this_computer_is_asked() {
        assert!(callback("http://localhost:1455/auth/callback?code=a"));
        assert!(callback("http://127.0.0.1:8085/?code=a"));
        for other in
            ["http://localhost.example.com:80/", "http://localhost:1@example.com/", "https://example.com/", "http://example.com:80/?a=localhost:1"]
        {
            assert!(!callback(other), "{other}");
        }
    }
}
