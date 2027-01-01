//! Asks for the token without showing it, finds out who the owner is, and writes the service.
use crate::{
    Result,
    files::{Files, Settings, write},
    telegram::Telegram,
    words,
};
use std::{
    env, fs,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const WAIT: Duration = Duration::from_secs(5 * 60);

pub fn run(files: &Files) -> Result<()> {
    let token = rpassword::prompt_password("Token from BotFather (not shown): ")?.trim().to_owned();
    let telegram = Telegram::new(&files.server, &token);
    let me = telegram.me()?;
    if !me.has_topics_enabled {
        return Err(
            format!("@{} does not use topics yet. Turn them on in the settings of the bot in BotFather, then run this again.", me.username).into()
        );
    }
    let code = format!("{:08}", getrandom::u64()? % 100_000_000);
    println!("Open this link and press Start:\nhttps://t.me/{}?start={code}\n\nOr send this code to the bot: {code}", me.username);
    let owner = claim(files, &telegram, &code)?;
    write(&files.settings, &Settings { token, owner })?;
    fs::create_dir_all(&files.services)?;
    fs::write(files.services.join("hera.service"), service()?)?;
    println!("Saved. Start it with:\nsystemctl --user daemon-reload && systemctl --user enable --now hera");
    Ok(())
}

/// The owner is whoever sends the code that only this screen shows. Telegram does not tell who made a bot.
pub fn claim(files: &Files, telegram: &Telegram, code: &str) -> Result<i64> {
    let started = format!("/start {code}");
    let (start, mut offset) = (Instant::now(), 0);
    while start.elapsed() < WAIT {
        for update in telegram.updates(offset)? {
            offset = update.update_id + 1;
            if let Some(message) = update.message
                && message.chat.kind == "private"
                && message.text.as_deref().map(str::trim).is_some_and(|it| it == code || it == started)
            {
                // Noted as read, or Hera would take the code for a first request.
                let mut memory = files.memory()?;
                (memory.offset, memory.heard) = (offset, SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs());
                write(&files.memory, &memory)?;
                telegram.send(message.chat.id, 0, words::OWNER, None)?;
                return Ok(message.chat.id);
            }
        }
    }
    Err("The code did not arrive. Run this again.".into())
}

/// Claude Code and what it starts are found the way they are in this terminal.
fn service() -> Result<String> {
    let (program, path) = (env::current_exe()?, env::var("PATH")?);
    Ok(format!(
        "[Unit]\nDescription=Coding agents from Telegram\n\n[Service]\nExecStart={}\nEnvironment=\"PATH={path}\"\nRestart=on-failure\nRestartSec=10\n\n[Install]\nWantedBy=default.target\n",
        program.display()
    ))
}
