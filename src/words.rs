//! Everything Hera says herself.
pub const HELP: &str = "One topic, one agent.\n\nClaude Code, with permission buttons:\n/new my-app: new session in ~/Projects/my-app\n/resume: take up an earlier session\n\nAny agent, in a terminal of Hera (codex, opencode, agy and more):\n/agent: pick the agent and the folder\n/agent codex my-app: start it at once\n/screen: see its screen\n/up: what stood above\n/key esc: press keys\n\nFiles:\nsend a photo or file to hand it to the agent\n/get notes.md: send me a file of the project\n/folder my-app: make a new project folder\n\n/list: sessions\n/stop: stop what runs in this topic\n/model, /effort, /mode: of a Claude session\n/login: log an agent in from here\n/update: install the newest Hera";
pub const COMMANDS: [(&str, &str); 17] = [
    ("new", "New Claude session"),
    ("resume", "Resume a Claude session"),
    ("agent", "Start any agent: codex my-app"),
    ("screen", "Screen of the agent"),
    ("up", "What stood above it"),
    ("key", "Press keys: esc, enter, ctrl+c"),
    ("get", "Send me a file of the project"),
    ("folder", "New project folder"),
    ("list", "Sessions"),
    ("model", "Model of this session"),
    ("effort", "Effort of this session"),
    ("mode", "Permission mode"),
    ("login", "Log an agent in from here"),
    ("stop", "Stop what runs in this topic"),
    ("update", "Install the newest Hera"),
    ("version", "Which version runs"),
    ("help", "How to use"),
];
pub const OWNER: &str = "Paired. Only this account is answered from now on. Send /help to begin.";
pub const AWAKE: &str = "Hera is up.";
pub const PICK_FOLDER: &str = "In which folder?";
pub const BELOW: &str = "Pick in the newer message below.";
pub const PICK_SESSION: &str = "Which session should go on?";
pub const NO_SESSIONS: &str = "There is no earlier session.";
pub const MORE: &str = "More";
pub const OLD: &str = "That choice has passed. Send the command again.";
pub const STOPPED: &str = "Session stopped. Write here again to go on with it.";
pub const NOTHING_TO_STOP: &str = "Nothing is running in this topic.";
pub const ELSEWHERE: &str = "This session is still open in a terminal on the computer. Close it there first, so the conversation does not split.";
pub const TEXT_AND_PICTURES: &str = "I can only take text and pictures.";
pub const WORKING: &str = "working";
pub const IDLE: &str = "waiting";
pub const ASLEEP: &str = "asleep";
pub const TERMINAL: &str = "in a terminal";
pub const NONE: &str = "No sessions.";
pub const ASKS: &str = "Claude asks for permission";
pub const ALLOW: &str = "Allow";
pub const DENY: &str = "Deny";
pub const ALLOWED: &str = "Allowed";
pub const DENIED: &str = "Denied";
pub const LATE: &str = "Not answered, so it was denied";
pub const OUTSIDE: &str = "The folder of this session is not in Projects any more.";
pub const GONE: &str = "No longer applies";
pub const SEVERAL: &str = "You may choose several: write your answer, separated by commas.";
pub const OWN: &str = "Pick one, or write your own answer.";
pub const PICK_AGENT: &str = "Which agent?";
pub const NO_AGENTS: &str = "None of the agents Hera knows is installed.";
pub const UNKNOWN_ASKER: &str = "Hera does not know you as an agent.";
pub const NO_SUCH_AGENT: &str = "There is no other agent with that number. See: hera agents";
pub const NOT_YET: &str = "The owner has to allow this in Telegram. Try again after that.";
pub const ENOUGH: &str = "Too many messages between agents. The owner has to write something first.";
pub const SENT: &str = "Sent.";
pub fn may_link(other: &str) -> String {
    format!("This agent wants to read and write to {other}.\nA message to another agent can also answer a question on its screen.")
}
pub fn passed(name: &str, topic: i64, text: &str) -> String {
    format!("[from {name}, agent {topic}] {text}")
}
pub const CONTINUE: &str = "Continue";
pub const FRESH: &str = "Start fresh";
pub const STARTED_AGAIN: &str = "The agent is starting again. Write your message once it is there.";
pub const UPDATE: &str = "Update";
pub const CANCEL: &str = "Cancel";
pub const UPDATING: &str = "Looking for a newer version...";
pub const NEWEST: &str = "This is the newest version already.";
pub const RESTARTING: &str = "Restarting into the new version.";
pub const FOLDER_FIRST: &str = "Pick a folder first: write something, or use /new.";
pub const GET_USAGE: &str = "Write which file of the project, for example: /get README.md";
pub const NO_FILE: &str = "There is no such file in the folder of this topic, or it is over 50 MB.";
pub const FOLDER_USAGE: &str = "Write one name, for example: /folder my-app";
pub fn agents_stop(count: usize) -> String {
    format!("{count} agent(s) in terminals will stop for the update. You can continue them afterwards.")
}
pub fn installed(version: &str) -> String {
    format!("Installed {version}. Restarting, back in about 10 seconds. If not: systemctl --user start hera")
}
pub fn up(version: &str) -> String {
    format!("Hera {version} is up.")
}
pub fn made(name: &str) -> String {
    format!("Folder {name} is made. /new {name} or /agent codex {name}")
}
pub fn attached(path: &str, text: &str) -> String {
    format!("{text} [file: {path}]").trim().to_owned()
}
pub const ALWAYS: &str = "Always allow";
pub const ALWAYS_MEANS: &str = "Always allow would add:";
pub const CLAUDE_ONLY: &str = "This works in the topic of a Claude session.";
pub const BYPASS: &str = "Claude now runs everything without asking you.";
pub fn current(what: &str, value: &str) -> String {
    format!("The {what} is {value}. Change it to:")
}
pub fn set(what: &str, value: &str) -> String {
    format!("The {what} is {value} from your next message.")
}
pub fn not_offered(value: &str, offered: &str) -> String {
    format!("\"{value}\" is not one of: {offered}")
}
pub const STOPPED_AGENT: &str = "Agent stopped.";
pub const NOT_AN_AGENT: &str = "No agent runs in this topic.";
pub const AGENT_ENDED: &str = "The agent is not running. Start it again?";
pub const UNKNOWN_KEY: &str = "Keys: enter, esc, tab, shift+tab, space, backspace, delete, home, end, pageup, pagedown, up, down, left, right, ctrl+a to ctrl+z, or one character.";
pub const EMPTY_SCREEN: &str = "(empty screen)";

pub fn no_folder(name: &str) -> String {
    format!("There is no folder \"{name}\" in Projects.")
}
pub fn opened(folder: &str) -> String {
    format!("New session in {folder}. Write your request.")
}
pub fn continued(name: &str) -> String {
    format!("Resuming: {name}")
}
pub fn open_topic(link: &str) -> String {
    format!("The topic is ready: {link}")
}
pub fn full(most: usize) -> String {
    format!("{most} sessions are working already. Stop one of them with /stop first.")
}
pub fn failed(why: &str) -> String {
    format!("Something failed: {why}")
}
pub fn answered(answer: &str) -> String {
    format!("Answer: {answer}")
}
pub fn no_kind(kind: &str) -> String {
    format!("\"{kind}\" is not an installed agent that Hera knows.")
}
pub fn ready(name: &str) -> String {
    format!("{name} is ready.")
}
pub fn started(name: &str) -> String {
    format!("{name} is starting. Write here to send it a message.")
}
pub const LOG_IN: &str = "Log in";
pub const LOGIN_HOW: &str = "Open the link on your phone. Write the code here if it asks for one. If the browser ends at a localhost address that does not open, send me that address. /stop ends the login.";
pub const LOGIN_ENDED: &str = "The login has ended.";
pub const LOGIN_STOPPED: &str = "Login stopped.";
pub const PASSED_ON: &str = "Passed on to the agent.";
pub fn not_logged_in(kind: &str) -> String {
    format!("{kind} is not logged in.")
}
