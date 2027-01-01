use hera::{Result, files::Files, hera::Hera, setup, telegram::Telegram};
use std::sync::mpsc;

fn main() -> Result<()> {
    let command = std::env::args().nth(1);
    if matches!(command.as_deref(), Some("--version" | "-V")) {
        println!("hera {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    let files = Files::of_this_computer()?;
    match command.as_deref() {
        None => {
            let settings = files.settings()?.ok_or("Hera is not set up yet. Run: hera setup")?;
            let (events, inbox) = mpsc::channel();
            Hera::start(Telegram::new(&files.server, &settings.token), settings.owner, files, events)?.run(&inbox)
        }
        Some("setup") => setup::run(&files),
        Some(_) => Err("hera: run the service\nhera setup: set the token and the owner\nhera --version: the version".into()),
    }
}
