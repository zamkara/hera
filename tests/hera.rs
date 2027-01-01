mod fake;

use fake::{Fake, OWNER, button};
use hera::{
    Result,
    files::{Settings, write},
    telegram::parts,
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
    write(&fake.files.settings, &Settings { token: "1:x".into(), owner: OWNER })?;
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

/// An agent in the pretended herdr.
fn agent(fake: &Fake, status: &str, seq: u64) -> Result<()> {
    let agent = json!({ "pane_id": "w1:p1", "agent": "codex", "name": "helper", "cwd": "/x/pear", "agent_status": status, "state_change_seq": seq });
    Ok(fs::write(fake.home.path().join("agents"), json!({ "result": { "agents": [agent] } }).to_string())?)
}

fn herdr_was_told(fake: &Fake) -> String {
    fs::read_to_string(fake.home.path().join("herdr-told")).unwrap_or_default()
}

const LOOK: Duration = Duration::from_secs(12);

#[test]
fn an_agent_of_herdr_is_shown_and_answered() -> Result<()> {
    let fake = Fake::pretended()?;
    agent(&fake, "idle", 1)?;
    fake.writes(0, "/agents");
    fake.presses_as(OWNER, 0, &button(&fake.sent(words::PICK_AGENT), "helper"));
    let topic = fake.sent("Showing")["message_thread_id"].as_i64().expect("a topic");
    fake.sent_within("the screen", LOOK);
    fake.writes(topic, "--help me");
    sleep(A_MOMENT);
    assert!(herdr_was_told(&fake).contains("agent prompt w1:p1  --help me"));

    fake.forget();
    agent(&fake, "blocked", 2)?;
    let two = button(&fake.sent_within("callback_data", LOOK), "2");
    fake.writes(topic, "yes please");
    fake.sent(words::AGENT_WAITS);
    fake.presses_as(OWNER, topic, &two);
    sleep(A_MOMENT);
    assert!(herdr_was_told(&fake).contains("agent send-keys w1:p1 2"));

    // It waits for something else now: the old button must not answer it.
    agent(&fake, "blocked", 3)?;
    fake.forget();
    fake.presses_as(OWNER, topic, &two);
    fake.sent(words::OLD);
    assert_eq!(herdr_was_told(&fake).matches("send-keys").count(), 1);

    // It was not opened by Hera, so it is not closed by Hera.
    fake.writes(topic, "/close");
    fake.sent(words::NOT_MINE);
    assert!(!herdr_was_told(&fake).contains("pane close"));
    Ok(())
}

#[test]
fn a_new_agent_is_started_in_a_pane_of_its_own_and_can_be_closed() -> Result<()> {
    let fake = Fake::pretended()?;
    agent(&fake, "working", 1)?;
    fake.writes(0, "/agent nonsense pear");
    fake.sent("does not know");
    fake.writes(0, "/agent codex ../secret");
    fake.sent("There is no folder");
    fake.writes(0, "/agent codex pear");
    let topic = fake.sent("Showing")["message_thread_id"].as_i64().expect("a topic");
    let told = herdr_was_told(&fake);
    assert!(told.contains("--no-focus") && told.contains("--kind codex --pane w1:p1"));
    // The first time the shell was not ready.
    sleep(Duration::from_secs(2));
    assert_eq!(herdr_was_told(&fake).matches("agent start").count(), 2);
    fake.writes(topic, "/close");
    fake.sent(words::CLOSED);
    assert!(herdr_was_told(&fake).contains("pane close w1:p1"));
    assert!(fake.files.memory()?.agents.is_empty());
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
