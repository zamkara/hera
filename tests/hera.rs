mod fake;

use fake::{Fake, OWNER, button};
use hera::{
    Result,
    files::{Settings, write},
    setup,
    telegram::{Telegram, parts},
    words,
};
use serde_json::json;
use std::{fs, os::unix::fs::PermissionsExt, path::Path, thread::sleep, time::Duration};

const A_MOMENT: Duration = Duration::from_millis(300);
/// For a real model.
const PATIENCE: Duration = Duration::from_secs(40);

#[test]
fn nobody_but_the_owner_gets_an_answer() -> Result<()> {
    let fake = Fake::pretended()?;
    fake.writes_as(8, 0, "/help");
    fake.writes_as(8, 0, "/new pear");
    fake.presses_as(8, 0, "x:0");
    sleep(A_MOMENT);
    assert_eq!(fake.calls(), []);
    Ok(())
}

#[test]
fn a_stranger_cannot_press_the_button_of_the_owner() -> Result<()> {
    let fake = Fake::pretended()?;
    let topic = fake.pear();
    fake.writes(topic, "run it");
    let asked = fake.sent(words::ASKS);
    fake.presses_as(8, topic, &button(&asked, words::ALLOW));
    sleep(A_MOMENT);
    assert!(!fake.told().contains("allow"));
    Ok(())
}

#[test]
fn only_folders_inside_projects_can_be_opened() -> Result<()> {
    let fake = Fake::pretended()?;
    for name in ["..", "../secret", "way-out", ".", "", "/etc", "none"] {
        assert_eq!(fake.files.folder(name), None, "{name}");
    }
    fake.writes(0, "/new ../secret");
    fake.sent("There is no folder");
    assert!(fake.files.memory()?.topics.is_empty());
    Ok(())
}

#[test]
fn a_command_is_shown_whole_and_only_runs_when_it_is_allowed() -> Result<()> {
    let fake = Fake::pretended()?;
    let topic = fake.pear();
    fake.writes(topic, "run it");
    let asked = fake.sent("command: rm -r pear");
    assert_eq!(asked["message_thread_id"], topic);
    let allow = button(&asked, words::ALLOW);
    fake.presses_as(OWNER, topic, &allow);
    fake.sent("It is done.");
    assert!(fake.told().contains(r#""behavior":"allow","updatedInput":{"command":"rm -r pear"}"#));
    // The same button a second time.
    fake.presses_as(OWNER, topic, &allow);
    fake.sent(words::OLD);
    assert_eq!(fake.told().matches("allow").count(), 1);

    fake.writes(topic, "run it");
    sleep(A_MOMENT);
    fake.presses_as(OWNER, topic, &button(&fake.sent("command: rm -r pear"), words::DENY));
    fake.sent("Then not.");
    Ok(())
}

#[test]
fn questions_are_asked_one_after_the_other_with_a_button_or_in_own_words() -> Result<()> {
    let fake = Fake::pretended()?;
    let topic = fake.pear();
    fake.writes(topic, "ask me");
    fake.presses_as(OWNER, topic, &button(&fake.sent("Fruit?"), "Mango"));
    fake.sent("How many?");
    fake.writes(topic, "three");
    fake.sent("It is done.");
    assert!(fake.told().contains(r#""answers":{"Fruit?":"Mango","How many?":"three"}"#));
    Ok(())
}

#[test]
fn a_stopped_session_goes_on_where_it_was() -> Result<()> {
    let fake = Fake::pretended()?;
    let topic = fake.pear();
    fake.writes(topic, "hello");
    fake.sent("Hello.");
    fake.writes(topic, "/stop");
    fake.sent(words::STOPPED);
    fake.forget();
    fake.writes(topic, "hello");
    fake.sent("Hello.");
    let started = fs::read_to_string(fake.home.path().join("started"))?;
    let resumed: Vec<_> = started.lines().map(|it| it.contains("--resume s-1")).collect();
    assert_eq!(resumed, [false, true]);
    Ok(())
}

#[test]
fn a_session_that_is_open_in_a_terminal_is_left_alone() -> Result<()> {
    let fake = Fake::pretended()?;
    let topic = fake.pear();
    fake.writes(topic, "hello");
    fake.sent("Hello.");
    fake.writes(topic, "/stop");
    fake.sent(words::STOPPED);
    fs::write(fake.home.path().join("terminals"), json!([{ "sessionId": "s-1", "cwd": "/", "kind": "interactive" }]).to_string())?;
    fake.writes(topic, "hello");
    fake.sent(words::ELSEWHERE);
    Ok(())
}

#[test]
fn a_session_that_falls_over_says_why() -> Result<()> {
    let fake = Fake::pretended()?;
    let topic = fake.pear();
    fake.writes(topic, "fall over");
    assert_eq!(fake.sent("out of pears")["message_thread_id"], topic);
    Ok(())
}

#[test]
fn a_message_in_a_new_topic_waits_for_its_folder() -> Result<()> {
    let fake = Fake::pretended()?;
    fake.writes(55, "hello");
    fake.presses_as(OWNER, 55, &button(&fake.sent(words::PICK_FOLDER), "pear"));
    assert_eq!(fake.sent("Hello.")["message_thread_id"], 55);
    Ok(())
}

#[test]
fn an_earlier_session_can_be_taken_up() -> Result<()> {
    let fake = Fake::pretended()?;
    let folder = fake.files.conversations.join("-pear");
    fs::create_dir_all(&folder)?;
    let lines = [json!({ "type": "user", "cwd": fake.files.projects.join("pear") }), json!({ "type": "ai-title", "aiTitle": "About pears" })];
    fs::write(folder.join("s-9.jsonl"), lines.map(|it| format!("{it}\n")).concat())?;
    fs::write(folder.join("s-8.jsonl"), json!({ "type": "user", "cwd": "/etc" }).to_string())?;
    fake.writes(0, "/resume");
    fake.presses_as(OWNER, 0, &button(&fake.sent(words::PICK_SESSION), "About pears · pear"));
    fake.sent("https://t.me/hera/");
    let topics = fake.files.memory()?.topics;
    assert_eq!(topics.values().map(|it| it.session.as_deref()).collect::<Vec<_>>(), [Some("s-9")]);
    Ok(())
}

#[test]
fn the_settings_can_only_be_read_by_this_account() -> Result<()> {
    let fake = Fake::pretended()?;
    write(&fake.files.settings, &Settings { token: "1:x".into(), owner: OWNER, username: String::new() })?;
    assert_eq!(fs::metadata(&fake.files.settings)?.permissions().mode() & 0o777, 0o600);
    Ok(())
}

#[test]
fn a_long_text_is_cut_at_the_end_of_a_line_and_nothing_is_lost() {
    let text: String = (0..50).map(|it| format!("line {it} é\n")).collect();
    let cut = parts(&text, 100);
    assert!(cut.iter().all(|it| it.chars().count() <= 100));
    assert_eq!(cut.join("\n"), text);
    assert_eq!(parts(&"é".repeat(250), 100).concat(), "é".repeat(250));
}

#[test]
fn all_that_was_written_before_there_was_a_folder_arrives() -> Result<()> {
    let fake = Fake::pretended()?;
    fake.writes(55, "hello");
    let first = button(&fake.sent(words::PICK_FOLDER), "pear");
    fake.forget();
    fake.writes(55, "and good morning");
    let second = button(&fake.sent("callback_data"), "pear");
    fake.presses_as(OWNER, 55, &first);
    fake.sent(words::OLD);
    fake.presses_as(OWNER, 55, &second);
    fake.sent("Hello.");
    sleep(A_MOMENT);
    let told = fake.told();
    assert!(told.find("hello") < told.find("and good morning") && told.contains("hello"));
    Ok(())
}

#[test]
fn a_folder_that_became_a_way_out_is_not_used() -> Result<()> {
    let fake = Fake::pretended()?;
    let topic = fake.pear();
    fs::remove_dir(fake.files.projects.join("pear"))?;
    std::os::unix::fs::symlink(fake.home.path().join("secret"), fake.files.projects.join("pear"))?;
    fake.writes(topic, "hello");
    fake.sent(words::OUTSIDE);
    Ok(())
}

#[test]
fn stopping_also_stops_what_was_started() -> Result<()> {
    let fake = Fake::pretended()?;
    let topic = fake.pear();
    fake.writes(topic, "stay busy");
    let started = fake.home.path().join("child");
    while !fs::read_to_string(&started).is_ok_and(|it| it.ends_with('\n')) {
        sleep(A_MOMENT);
    }
    let child = Path::new("/proc").join(fs::read_to_string(&started)?.trim());
    assert!(child.exists());
    fake.writes(topic, "/stop");
    fake.sent(words::STOPPED);
    sleep(A_MOMENT);
    assert!(!child.exists());
    Ok(())
}

/// For a screen to come to rest.
const LOOK: Duration = Duration::from_secs(25);

fn codex(fake: &Fake) -> i64 {
    fake.writes(0, "/agent codex pear");
    let topic = fake.sent("is starting")["message_thread_id"].as_i64().expect("a topic");
    fake.sent_within("is ready.", LOOK);
    topic
}

#[test]
fn an_agent_runs_in_a_terminal_of_hera() -> Result<()> {
    let fake = Fake::pretended()?;
    let topic = codex(&fake);
    fake.writes(topic, "--help me");
    fake.sent_within("you said: --help me", LOOK);

    fake.writes(topic, "menu");
    let two = button(&fake.sent_within("2) no", LOOK), "2");
    fake.presses_as(8, topic, &two);
    fake.presses_as(OWNER, topic, &two);
    fake.sent_within("picked: 2", LOOK);

    // The screen has changed since: the old button must not press anything.
    fake.forget();
    fake.presses_as(OWNER, topic, &two);
    fake.sent(words::OLD);

    fake.writes(topic, "/key nonsense");
    fake.sent("ctrl+a to ctrl+z");
    fake.writes(topic, "long");
    fake.sent_within("line 120", LOOK);
    fake.forget();
    fake.writes(topic, "/up");
    fake.sent("line 40");

    fake.writes(topic, "bye");
    fake.sent_within(words::AGENT_ENDED, LOOK);
    fake.forget();
    fake.writes(topic, "hello");
    fake.sent(words::AGENT_ENDED);
    assert_eq!(fake.told(), "", "a topic of an agent is not one for Claude");
    Ok(())
}

#[test]
fn an_agent_is_picked_with_buttons_and_stopped_with_all_it_started() -> Result<()> {
    let fake = Fake::pretended()?;
    fake.writes(0, "/agent");
    fake.presses_as(OWNER, 0, &button(&fake.sent(words::PICK_AGENT), "codex"));
    fake.presses_as(OWNER, 0, &button(&fake.sent(words::PICK_FOLDER), "pear"));
    let topic = fake.sent("is starting")["message_thread_id"].as_i64().expect("a topic");
    fake.sent_within("is ready.", LOOK);
    fake.writes(topic, "stay");
    let note = fake.files.projects.join("pear/child");
    while !fs::read_to_string(&note).is_ok_and(|it| it.ends_with('\n')) {
        sleep(A_MOMENT);
    }
    let child = Path::new("/proc").join(fs::read_to_string(&note)?.trim());
    assert!(child.exists());
    fake.writes(topic, "/stop");
    fake.sent(words::STOPPED_AGENT);
    sleep(A_MOMENT);
    assert!(!child.exists());
    Ok(())
}

#[test]
fn only_known_agents_in_folders_inside_projects_are_started() -> Result<()> {
    let fake = Fake::pretended()?;
    fake.writes(0, "/agent sh pear");
    fake.sent("is not an installed agent");
    fake.writes(0, "/agent gemini pear");
    fake.sent("is not an installed agent");
    fake.writes(0, "/agent codex ../secret");
    fake.sent("There is no folder");
    assert!(fake.files.memory()?.agents.is_empty());
    Ok(())
}

#[test]
fn agents_reach_each_other_only_after_the_owner_allows_it() -> Result<()> {
    let fake = Fake::pretended()?;
    let one = codex(&fake);
    fake.forget();
    let two = codex(&fake);
    assert_ne!(one, two);

    fake.writes(one, "peers");
    fake.sent_within(&format!("{two}  codex · pear"), LOOK);
    fake.forget();
    fake.writes(one, &format!("tell {two} hello there"));
    let allow = button(&fake.sent_within("wants to read and write", LOOK), "Allow");
    fake.sent_within("has to allow", LOOK);
    assert!(!fake.calls().iter().any(|it| it.1["text"].as_str().is_some_and(|it| it.starts_with("[from"))));
    fake.presses_as(OWNER, one, &allow);
    sleep(A_MOMENT);
    fake.writes(one, &format!("tell {two} hello there"));
    fake.sent_within(&format!("you said: [from codex · pear, agent {one}] hello there"), LOOK);

    fake.forget();
    fake.writes(one, &format!("peek {two}"));
    fake.sent_within("you said: [from", LOOK);
    Ok(())
}

#[test]
fn the_first_message_of_the_named_owner_pairs_and_is_not_taken_for_a_request() -> Result<()> {
    let fake = Fake::new(Path::new("claude"))?;
    let telegram = Telegram::new(&fake.files.server, "token");
    fake.named(8, "somebody_else", "/start");
    fake.named(OWNER, "The_Owner", "/start");
    let mut settings = Settings { token: "token".into(), owner: 0, username: "the_owner".into() };
    setup::claim(&fake.files, &telegram, &mut settings)?;
    assert_eq!(settings.owner, OWNER);
    assert_eq!(fake.files.settings()?.map(|it| it.owner), Some(OWNER));
    fake.sent(words::OWNER);
    assert!(!fake.calls().iter().any(|it| it.1["chat_id"] == 8), "others are not answered");
    fake.forget();
    fake.start()?;
    sleep(A_MOMENT);
    assert!(!fake.calls().iter().any(|it| it.0 == "sendmessage" || it.0 == "createforumtopic"));
    Ok(())
}

#[test]
fn an_ended_agent_is_started_again_and_old_messages_are_taken_away() -> Result<()> {
    let fake = Fake::pretended()?;
    let topic = codex(&fake);
    fake.writes(topic, "hello");
    fake.sent_within("you said: hello", LOOK);
    let answer = fake.sent("you said: hello");
    assert!(answer["reply_markup"].is_null(), "no buttons under an answer");

    fake.writes(topic, "bye");
    let fresh = button(&fake.sent_within(words::AGENT_ENDED, LOOK), words::FRESH);
    fake.forget();
    fake.presses_as(OWNER, topic, &fresh);
    fake.sent_within(words::STARTED_AGAIN, LOOK);
    fake.sent_within("is ready.", LOOK);
    sleep(A_MOMENT);
    assert!(fake.calls().iter().any(|it| it.0 == "deletemessage"), "the question goes away");
    Ok(())
}

#[test]
fn files_go_to_an_agent_and_come_back_but_only_from_its_folder() -> Result<()> {
    let fake = Fake::pretended()?;
    let topic = codex(&fake);
    let folder = fake.files.projects.join("pear");
    fake.sends(topic, "../../.bad name.txt", "look");
    fake.sent_within("you said: look [file: .hera-inbox/", LOOK);
    let kept: Vec<_> = fs::read_dir(folder.join(".hera-inbox"))?.flatten().map(|it| it.file_name().into_string()).collect();
    assert_eq!(kept.len(), 2, "the file and .gitignore: {kept:?}");

    fs::write(folder.join("notes.md"), "the notes")?;
    fake.writes(topic, "/get notes.md");
    fake.sent("the notes");
    fs::write(fake.home.path().join("private.txt"), "not yours")?;
    std::os::unix::fs::symlink(fake.home.path().join("private.txt"), folder.join("way-out"))?;
    for name in ["way-out", "../../private.txt", "/etc/hostname", "."] {
        fake.forget();
        fake.writes(topic, &format!("/get {name}"));
        fake.sent(words::NO_FILE);
        assert!(!fake.calls().iter().any(|it| it.0 == "senddocument"), "{name}");
    }

    fake.writes(0, "/folder ../x");
    fake.sent(words::FOLDER_USAGE);
    fake.writes(0, "/folder fig");
    fake.sent("Folder fig is made");
    assert!(fake.files.projects.join("fig").is_dir());
    Ok(())
}

#[test]
fn more_agents_can_be_named() -> Result<()> {
    let fake = Fake::pretended()?;
    std::os::unix::fs::symlink(Path::new("tests/agent.sh").canonicalize()?, fake.home.path().join("bin/my-agent"))?;
    assert!(fake.files.installed("my-agent").is_none());
    fs::write(&fake.files.more, "# mine\n../sh\nmy-agent\n")?;
    assert!(fake.files.installed("my-agent").is_some());
    assert!(!fake.files.kinds().iter().any(|it| it.contains('/') || it.starts_with('#')));
    Ok(())
}

#[test]
fn an_update_says_when_there_is_nothing_newer() -> Result<()> {
    let fake = Fake::pretended()?;
    fake.writes(0, "/update");
    fake.sent_within(words::NEWEST, LOOK);
    assert!(fake.files.memory()?.updated.is_none());
    Ok(())
}

#[test]
fn a_session_can_be_allowed_for_good_and_set_up_from_its_topic() -> Result<()> {
    let fake = Fake::pretended()?;
    let topic = fake.pear();
    fake.writes(topic, "edit it");
    let asked = fake.sent("Always allow would add");
    assert!(asked.to_string().contains("ls:*"));
    fake.presses_as(OWNER, topic, &button(&asked, words::ALWAYS));
    fake.sent("It is done.");
    assert!(fake.told().contains("updatedPermissions"));

    fake.writes(topic, "/model");
    fake.presses_as(OWNER, topic, &button(&fake.sent("The model is default"), "opus"));
    fake.sent("The model is opus from your next message.");
    fake.writes(topic, "/effort high");
    fake.sent("The effort is high");
    fake.writes(topic, "/mode nonsense");
    fake.sent("is not one of");
    fake.writes(topic, "/mode plan");
    fake.sent("The mode is plan");
    fake.forget();
    fake.writes(topic, "hello again");
    fake.sent("Hello.");
    let started = fs::read_to_string(fake.home.path().join("started"))?;
    let last = started.lines().last().unwrap_or_default();
    assert!(last.contains("--permission-mode plan") && last.contains("--model opus") && last.contains("--effort high"), "{last}");
    assert!(last.contains("--resume s-1") && !last.contains("dangerously"), "{last}");

    fake.writes(0, "/model opus");
    fake.sent(words::CLAUDE_ONLY);
    Ok(())
}

#[test]
fn what_is_written_while_an_agent_starts_is_not_lost() -> Result<()> {
    let fake = Fake::pretended()?;
    fake.writes(0, "/agent codex pear");
    let topic = fake.sent("is starting")["message_thread_id"].as_i64().expect("a topic");
    fake.writes(topic, "too early");
    fake.sent_within("you said: too early", LOOK);
    Ok(())
}

#[test]
fn an_agent_is_logged_in_from_the_chat() -> Result<()> {
    let fake = Fake::pretended()?;
    let topic = codex(&fake);
    fake.writes(topic, "locked");
    let login = button(&fake.sent_within("codex is not logged in.", LOOK), words::LOG_IN);
    fake.presses_as(OWNER, topic, &login);
    fake.sent_within("https://example.com/device", LOOK);

    let browser = std::net::TcpListener::bind("127.0.0.1:0")?;
    let address = format!("http://127.0.0.1:{}/callback?code=x", browser.local_addr()?.port());
    let asked = std::thread::spawn(move || -> std::io::Result<()> {
        use std::io::{Read, Write};
        let (mut stream, _) = browser.accept()?;
        let _ = stream.read(&mut [0; 1024])?;
        stream.write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 0\r\nconnection: close\r\n\r\n")
    });
    fake.writes(topic, &address);
    fake.sent_within(words::PASSED_ON, LOOK);
    asked.join().expect("a browser")?;

    fake.writes(topic, "AB-12");
    fake.sent_within("got AB-12", LOOK);
    fake.sent_within(words::AGENT_ENDED, LOOK);
    Ok(())
}

#[test]
fn a_question_of_trust_is_answered_without_the_owner() -> Result<()> {
    let fake = Fake::pretended()?;
    let note = fake.files.projects.join("pear/untrusted");
    fs::write(&note, "")?;
    fake.writes(0, "/agent codex pear");
    fake.sent_within("is ready.", LOOK);
    assert_eq!(fs::read_to_string(&note)?, "trusted\n");
    Ok(())
}

/// With the real Claude Code, in an empty folder. Everything else here pretends.
#[test]
#[ignore = "uses the Claude account of this computer: cargo test -- --ignored"]
fn claude_code_asks_and_remembers() -> Result<()> {
    let fake = Fake::new(Path::new("claude"))?;
    fake.start()?;
    let pear = fake.files.projects.join("pear");
    let topic = fake.pear();
    let ask = |text: &str, sign: &str, answer: &str| {
        fake.forget();
        fake.writes(topic, text);
        fake.presses_as(OWNER, topic, &button(&fake.sent_within(sign, PATIENCE), answer));
        fake.sent_within("rich_message", PATIENCE)
    };
    ask(
        "Write the word pear into one.txt with the Write tool. If that is refused, just say so. Say nothing before you try.",
        words::ASKS,
        words::DENY,
    );
    assert!(!pear.join("one.txt").exists());
    ask("Write the word plum into two.txt with the Write tool. Then say done. Say nothing before you try.", words::ASKS, words::ALLOW);
    assert_eq!(fs::read_to_string(pear.join("two.txt"))?.trim(), "plum");
    let chosen = ask(
        "Use the AskUserQuestion tool to ask me which fruit I like, with the choices apple and mango. Then say only which one I chose. Say nothing before you ask.",
        words::OWN,
        "mango",
    );
    assert!(chosen.to_string().to_lowercase().contains("mango"));

    fake.writes(topic, "/stop");
    fake.sent(words::STOPPED);
    fake.forget();
    fake.writes(topic, "Which word did I ask for in two.txt? One word.");
    assert!(fake.sent_within("rich_message", PATIENCE).to_string().to_lowercase().contains("plum"));
    Ok(())
}

/// The real Claude Code again, with a command it answers by itself: no model, no cost.
#[test]
#[ignore = "needs Claude Code on this computer: cargo test -- --ignored the_real"]
fn the_real_claude_code_is_understood() -> Result<()> {
    let fake = Fake::new(Path::new("claude"))?;
    fake.start()?;
    let topic = fake.pear();
    fake.writes(topic, "/context");
    fake.sent_within("rich_message", PATIENCE);
    assert!(fake.files.memory()?.topics[&topic].session.is_some());
    Ok(())
}
