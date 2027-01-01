//! Asks for the token without showing it and for the owner, and writes the service.
use crate::{
    Result,
    files::{Files, Settings, write},
    telegram::Telegram,
    words,
};
use std::{
    env, fs,
    io::{self, Write},
    time::{SystemTime, UNIX_EPOCH},
};

pub fn run(files: &Files) -> Result<()> {
    let token = rpassword::prompt_password("Token from BotFather (not shown): ")?.trim().to_owned();
    let telegram = Telegram::new(&files.server, &token);
    let me = telegram.me()?;
    if !me.has_topics_enabled {
        return Err(
            format!("@{} does not use topics yet. Turn them on in the settings of the bot in BotFather, then run this again.", me.username).into()
        );
    }
    print!("Your Telegram username, like @name: ");
    io::stdout().flush()?;
    let mut typed = String::new();
    io::stdin().read_line(&mut typed)?;
    let (owner, username) = who(&typed)?;
    write(&files.settings, &Settings { token, owner, username })?;
    fs::create_dir_all(&files.services)?;
    fs::write(files.services.join("hera.service"), service()?)?;
    println!(
        "Saved. Open https://t.me/{} and press Start.\nNot running yet? systemctl --user daemon-reload && systemctl --user enable --now hera",
        me.username
    );
    Ok(())
}

/// A username, or the number of the account for one that has none.
fn who(typed: &str) -> Result<(i64, String)> {
    let name = typed.trim().trim_start_matches('@');
    if let Ok(number) = name.parse()
        && number > 0
    {
        return Ok((number, String::new()));
    }
    if name.len() < 4 || !name.chars().all(|it| it.is_ascii_alphanumeric() || it == '_') {
        return Err("That is not a Telegram username. It is in your Telegram settings; run this again.".into());
    }
    Ok((0, name.to_owned()))
}

/// Waits for the first message of the owner, known by username, and from then on by the number of the account, which
/// nobody else can take over. Nobody else is answered.
pub fn claim(files: &Files, telegram: &Telegram, settings: &mut Settings) -> Result<()> {
    let mut offset = 0;
    while settings.owner == 0 {
        for update in telegram.updates(offset)? {
            offset = update.update_id + 1;
            if let Some(message) = update.message
                && message.chat.kind == "private"
                && message.from.and_then(|it| it.username).is_some_and(|it| it.eq_ignore_ascii_case(&settings.username))
            {
                // Noted as read, or Hera would take this first message for a request.
                let mut memory = files.memory()?;
                (memory.offset, memory.heard) = (offset, SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs());
                write(&files.memory, &memory)?;
                settings.owner = message.chat.id;
                write(&files.settings, settings)?;
                telegram.send(settings.owner, 0, words::OWNER, None)?;
                break;
            }
        }
    }
    Ok(())
}

/// Claude Code and what it starts are found the way they are in this terminal.
fn service() -> Result<String> {
    let (program, path) = (env::current_exe()?, env::var("PATH")?);
    Ok(format!(
        "[Unit]\nDescription=Coding agents from Telegram\n\n[Service]\nExecStart={}\nEnvironment=\"PATH={path}\"\nRestart=on-failure\nRestartSec=10\n\n[Install]\nWantedBy=default.target\n",
        program.display()
    ))
}

#[cfg(test)]
mod tests {
    use super::who;

    #[test]
    fn the_owner_is_named_or_numbered() {
        assert_eq!(who(" @Some_name\n").ok(), Some((0, "Some_name".into())));
        assert_eq!(who("123456").ok(), Some((123456, String::new())));
        assert!(who("").is_err() && who("@a b c").is_err() && who("-100").is_err());
    }
}
