//! Everything Hera says herself.
pub const HELP: &str = "One topic, one agent session.\n\nClaude Code, with permission buttons:\n/new my-app: new session in ~/Projects/my-app\n/resume: take up an earlier session\n\nAny agent through herdr (codex, opencode, agy and more):\n/agents: pick a running agent\n/agent codex my-app: start a new one\n/screen: see its screen\n/key esc: press keys\n/close: close an agent that Hera started\n\n/list: sessions\n/stop: stop a Claude session, or detach an agent from this topic";
pub const COMMANDS: [(&str, &str); 9] = [
    ("new", "New Claude session"),
    ("resume", "Resume a Claude session"),
    ("agents", "Agents in herdr"),
    ("agent", "Start an agent: codex my-app"),
    ("screen", "Screen of the agent"),
    ("close", "Close an agent Hera started"),
    ("list", "Sessions"),
    ("stop", "Stop or detach this topic"),
    ("help", "How to use"),
];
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
pub const NO_AGENTS: &str = "No agent is running in herdr.";
pub const AGENT_USAGE: &str = "Write the kind of agent and the folder, for example: /agent codex my-app";
pub const NOT_AN_AGENT: &str = "This topic does not show a herdr agent.";
pub const NOT_MINE: &str = "Hera did not start this agent, so I do not close it. /stop detaches it from this topic.";
pub const DETACHED: &str = "Topic detached. The agent keeps running in herdr.";
pub const CLOSED: &str = "Agent closed.";
pub const AGENT_GONE: &str = "This agent is no longer in herdr.";
pub const AGENT_WAITS: &str = "The agent is waiting for a choice. Use the buttons under its screen, or /key.";
pub const NO_PICTURES_HERE: &str = "Agents in herdr can only take text.";
pub const STARTING: &str = "Starting the agent, one moment...";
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
    format!("herdr does not know an agent \"{kind}\".")
}
pub fn watching(name: &str) -> String {
    format!("Showing {name}. Write here to send it a message.")
}
