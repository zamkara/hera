//! Asks for the token without showing it, finds out who the owner is, and writes the service.
use crate::{
    Result,
    files::{Files, Settings, write},
    telegram::Telegram,
};
use std::{
    env, fs,
    time::{Duration, Instant},
};

const WAIT: Duration = Duration::from_secs(5 * 60);

pub fn run(files: &Files) -> Result<()> {
    let token = rpassword::prompt_password("Token dari BotFather (tidak ditampilkan): ")?.trim().to_owned();
    let telegram = Telegram::new(&files.server, &token);
    let me = telegram.me()?;
    if !me.has_topics_enabled {
        return Err(format!("@{} belum memakai topik. Nyalakan dulu di pengaturan bot di BotFather, lalu jalankan ini lagi.", me.username).into());
    }
    let code = format!("{:08}", getrandom::u64()? % 100_000_000);
    println!("Kirim kode ini ke @{} di Telegram: {code}", me.username);
    let owner = owner(&telegram, &code)?;
    write(&files.settings, &Settings { token, owner })?;
    fs::create_dir_all(&files.services)?;
    fs::write(files.services.join("hera.service"), service()?)?;
    println!("Selesai. Nyalakan dengan:\nsystemctl --user daemon-reload && systemctl --user enable --now hera");
    Ok(())
}

/// Whoever writes the code that only this screen shows.
fn owner(telegram: &Telegram, code: &str) -> Result<i64> {
    let (start, mut offset) = (Instant::now(), 0);
    while start.elapsed() < WAIT {
        for update in telegram.updates(offset)? {
            offset = update.update_id + 1;
            if let Some(message) = update.message
                && message.chat.kind == "private"
                && message.text.as_deref().map(str::trim) == Some(code)
            {
                return Ok(message.chat.id);
            }
        }
    }
    Err("Kodenya tidak datang. Jalankan lagi.".into())
}

/// Claude Code and what it starts are found the way they are in this terminal.
fn service() -> Result<String> {
    let (program, path) = (env::current_exe()?, env::var("PATH")?);
    Ok(format!(
        "[Unit]\nDescription=Claude Code sessions in Telegram\n\n[Service]\nExecStart={}\nEnvironment=\"PATH={path}\"\nRestart=on-failure\nRestartSec=10\n\n[Install]\nWantedBy=default.target\n",
        program.display()
    ))
}
