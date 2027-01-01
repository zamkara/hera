use hera::{Result, files::Files, hera::Hera, link, setup, telegram::Telegram};
use std::{process::ExitCode, sync::mpsc};

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<()> {
    let arguments: Vec<_> = std::env::args().skip(1).collect();
    // What agents run. It needs nothing but the socket.
    if matches!(arguments.first().map(String::as_str), Some("agents" | "read" | "send")) {
        return link::ask(&arguments);
    }
    if matches!(arguments.first().map(String::as_str), Some("help" | "--help" | "-h")) {
        println!(
            "hera                    run the service\nhera setup              set the token and the owner\nhera --version\n\nFor agents:\n{}",
            link::USAGE
        );
        return Ok(());
    }
    let command = std::env::args().nth(1);
    if matches!(command.as_deref(), Some("--version" | "-V")) {
        println!("hera {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    let files = Files::of_this_computer()?;
    match command.as_deref() {
        None => {
            let mut settings = files.settings()?.ok_or("Hera is not set up yet. Run: hera setup")?;
            let (events, inbox) = mpsc::channel();
            let telegram = Telegram::new(&files.server, &settings.token);
            setup::claim(&files, &telegram, &mut settings)?;
            Hera::start(telegram, settings.owner, files, events)?.run(&inbox)
        }
        Some("setup") => setup::run(&files),
        Some(_) => Err("Unknown command. Try: hera help".into()),
    }
}
