//! An agent draws for a wide desk. In a chat only what it had to say since the last message is of use.

/// A line that only draws: a border, or a picture in dots.
fn rule(line: &str) -> bool {
    let line = line.trim();
    let dots = !line.is_empty() && line.chars().all(|it| matches!(it, '\u{2800}'..='\u{28ff}' | ' '));
    dots || line.chars().count() >= 8 && line.chars().all(|it| matches!(it, '\u{2500}'..='\u{259f}' | ' '))
}

/// The longest a prompt before the echo of a message is, such as `› `.
const PROMPT: usize = 7;
/// From this length on a line was broken because the next word did not fit.
const FULL: usize = 40;

/// What an agent did on the way: its thoughts, the tools it used and what they printed. Only what it says is for a chat.
fn without_work(lines: Vec<&str>) -> Vec<&str> {
    let output = |line: &&str| line.trim_start().starts_with(['\u{2514}', '\u{23bf}']);
    let mut said = Vec::new();
    let mut at = 0;
    while let Some(&line) = lines.get(at) {
        at += 1;
        let start = line.trim_start();
        // opencode puts what a tool did beside a heavy bar, or behind an arrow.
        let aside = start.starts_with('\u{2503}')
            || start.starts_with("+ Thought")
            || start.starts_with("Thought:")
            || line.starts_with("  ") && start.starts_with(['\u{2192}', '\u{2190}', '\u{2731}', '\u{2699}']);
        // Under its last line opencode writes which model answered and how long it took.
        if start.starts_with('\u{25a3}') {
            let footer = |it: &&str| it.split_whitespace().count() == 1 || it.contains(" \u{b7} ") && it.ends_with('s');
            at += usize::from(lines.get(at).is_some_and(footer));
        }
        // Others write the tool and under it, set in, what came out.
        let under = lines[at..].iter().take_while(|it| it.starts_with(' ') || output(it)).count();
        if line.starts_with(['\u{2022}', '\u{25cf}']) && lines[at..at + under].iter().any(output) {
            at += under;
        } else if !aside {
            said.push(line);
        }
    }
    said
}

/// What the agent had to say, as a message: without borders, the input box and what stands under it, the echo of what
/// was asked and how long it took, and with the lines of a paragraph joined again.
pub fn tidy(screen: &str, said: &str) -> String {
    // The sides of a box say nothing.
    let mut lines: Vec<&str> =
        screen.lines().map(|it| it.trim_end_matches([' ', '\u{2502}', '\u{2551}']).trim_start_matches(['\u{2502}', '\u{2551}'])).collect();
    // opencode closes its box to type in with a half bar. What stands under it is about the program.
    if let Some(end) = lines.iter().rposition(|it| it.trim_start().starts_with('\u{2579}')) {
        lines.truncate(end);
    }
    let border = |line: &str| rule(line) && line.trim().starts_with(|it: char| !('\u{2800}'..='\u{28ff}').contains(&it));
    let rules: Vec<usize> = (0..lines.len()).filter(|&at| border(lines[at])).collect();
    // The box to type in is between the last two borders, close to the bottom.
    if let [.., top, _] = rules[..]
        && lines.len() - top <= 12
        && top > 0
    {
        lines.truncate(top);
    }
    let words = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ");
    let said = words(said);
    // Some draw the box to type in with a heavy bar at its side.
    let barred = |line: &&str| line.trim_start().starts_with('\u{2503}');
    if let Some(bottom) = lines.iter().rposition(&barred)
        && lines.len() - bottom <= 8
    {
        let top = lines[..bottom].iter().rposition(|it| !barred(it)).map_or(0, |at| at + 1);
        if top > 0 && !lines[top..=bottom].iter().any(|it| !said.is_empty() && it.contains(said.as_str())) {
            lines.truncate(top);
        }
    }
    let start: String = said.chars().take(20).collect();
    let echo = |line: &str| words(line).find(&start).is_some_and(|at| words(line)[..at].chars().count() <= PROMPT);
    if !start.is_empty()
        && let Some(at) = lines.iter().rposition(|it| echo(it))
    {
        lines.drain(..=at);
        let more = lines.iter().take_while(|it| !it.trim().is_empty() && said.contains(&words(it))).count();
        lines.drain(..more);
    }
    // A question may stand where the work is shown.
    if !dialog(screen) {
        lines = without_work(lines);
    }
    let took = |line: &str| line.trim_start_matches(|it: char| !it.is_alphanumeric()).starts_with("Worked for ");
    let mut all: Vec<String> = Vec::new();
    // Where the last line ended on the screen, as long as it can go on.
    let mut end = 0;
    for line in lines.into_iter().filter(|it| !rule(it) && !took(it) && !it.trim_start().starts_with('\u{25a3}')) {
        let first = line.split_whitespace().next().map_or(0, |it| it.chars().count());
        let goes_on = line.starts_with("  ") && line.trim_start().starts_with(|it: char| it.is_alphanumeric() || it == '(');
        match all.last_mut() {
            Some(last) if goes_on && end + 1 + first >= FULL => {
                last.push(' ');
                last.push_str(line.trim());
            }
            _ => {
                let plain = line.strip_prefix("\u{2022} ").or_else(|| line.strip_prefix("\u{25cf} ")).unwrap_or(line);
                all.push(plain.strip_prefix("  ").unwrap_or(plain).to_owned());
            }
        }
        end = line.chars().count();
    }
    all.join("\n").trim().to_owned()
}

/// What only a dialog says. A message typed into one would answer it, so when in doubt it is taken for one.
const DIALOG: [&str; 14] = [
    "esc dismiss",
    "permission required",
    "(y/n)",
    "[y/n]",
    "press enter",
    "enter to confirm",
    "enter to continue",
    "enter to select",
    "enter confirm",
    "\u{2191}/\u{2193}",
    "to navigate",
    "do you trust",
    "trust this folder",
    "esc to cancel",
];

fn dialog(screen: &str) -> bool {
    let low = screen.to_lowercase();
    DIALOG.iter().any(|it| low.contains(it))
}

/// Whether the screen seems to wait for a key and not for a message.
pub fn asks(screen: &str) -> bool {
    let numbered = |line: &str| {
        let after = line.trim_start_matches(|it: char| it.is_ascii_digit());
        after.len() < line.len() && (after.starts_with(". ") || after.starts_with(") "))
    };
    let bare = |line: &str| line.trim_matches(|it: char| it.is_whitespace() || ('\u{2500}'..='\u{259f}').contains(&it)).to_owned();
    let chosen =
        |line: &str| bare(line).strip_prefix(['\u{276f}', '\u{203a}', '>', '\u{25b6}', '\u{25cf}']).is_some_and(|it| numbered(it.trim_start()));
    // A menu that marks nothing waits at the very end. A list in an answer has more under it.
    let last = screen.lines().rev().take(3).any(|it| numbered(&bare(it)));
    screen.lines().any(chosen) || last || dialog(screen)
}

/// Whether an agent says that nobody is logged in.
pub fn needs_login(screen: &str) -> bool {
    const SAYS: [&str; 11] = [
        "not logged in",
        "run /login",
        "login required",
        "log in to continue",
        "sign in to continue",
        "please log in",
        "please login",
        "please sign in",
        "authentication required",
        "press any key to log in",
        "sign in with",
    ];
    let screen = screen.to_lowercase();
    SAYS.iter().any(|it| screen.contains(it))
}

/// The key that answers yes, when an agent asks whether its folder is trusted. Only a yes that is already chosen,
/// or has a letter of its own, is taken: anything else is for the owner.
pub fn trust(screen: &str) -> Option<String> {
    const ASKS: [&str; 7] =
        ["do you trust", "trust this folder", "trust the files", "trust this workspace", "trust this directory", "folder trust", "workspace trust"];
    let screen = screen.to_lowercase();
    if !ASKS.iter().any(|it| screen.contains(it)) {
        return None;
    }
    let yes = |it: &str| {
        let it = it.trim_start_matches(|c: char| c.is_ascii_digit() || ".) ".contains(c));
        it.starts_with("yes") || it.starts_with("trust")
    };
    screen.lines().find_map(|line| {
        let line = line.trim_matches(|c: char| c.is_whitespace() || ('\u{2500}'..='\u{259f}').contains(&c));
        if let Some(chosen) = line.strip_prefix(['\u{276f}', '\u{203a}', '>', '\u{25b6}', '\u{25b8}', '\u{25cf}', '\u{2192}']) {
            return yes(chosen.trim_start()).then(|| "enter".to_owned());
        }
        let (key, what) = line.strip_prefix('[')?.split_once("] ")?;
        (key.len() == 1 && yes(what)).then(|| key.to_owned())
    })
}

#[cfg(test)]
mod tests {
    use super::{asks, tidy};

    #[test]
    fn only_the_answer_is_left() {
        let screen = "banner\n› old\n• before\n› hello there\n• Hi, this line is as long as the screen\n  goes on.\n  Worked for 3s\n────────────\n› Ask anything\n────────────\n  model · folder";
        assert_eq!(tidy(screen, "hello there"), "Hi, this line is as long as the screen goes on.");
        assert_eq!(tidy("ready> hi\nyou said: hi", "hi"), "you said: hi");
        let barred = "  \u{2503}  hi\n     mango\n     \u{25a3}  Build\n  \u{2503}\n  \u{2503}  model\n   /folder  commands";
        assert_eq!(tidy(barred, "hi"), "mango");
        assert_eq!(tidy("\u{2502} Trust?  \u{2502}", ""), "Trust?");
        assert_eq!(tidy("just text", ""), "just text");
    }

    #[test]
    fn the_work_on_the_way_is_left_out() {
        let opencode = "  \u{2503}  pull it\n   + Thought: 1.4s\n  \u{2503}  $ git pull\n  \u{2503}  Click to expand\n   \u{2192} Read docs\n   Pulled, nothing changed.\n     \u{25a3}  Build \u{b7} a model\n   Free \u{b7} 42.9s\n  \u{2503}\n  \u{2503}  model";
        assert_eq!(tidy(opencode, "pull it"), "Pulled, nothing changed.");
        let codex = "\u{203a} pull it\n\u{2022} Ran git pull\n  \u{2514} Already up to date.\n    ## main\n\u{2022} Pulled, nothing changed.";
        assert_eq!(tidy(codex, "pull it"), "Pulled, nothing changed.");
        let asking =
            "  \u{2503}  Permission required\n  \u{2503}  $ rm pear\n  \u{2503}  Allow once   enter confirm\n more\n 1\n 2\n 3\n 4\n 5\n 6\n 7\n 8";
        assert!(tidy(asking, "").contains("rm pear"));
    }

    #[test]
    fn opencode_as_it_draws_leaves_only_its_answer() {
        let working = "  \u{2503}  Run it\n     + Thought: 1s\n  \u{2503}  1.1M a\n     \u{25a3}  Build \u{b7} Model 1214\n     Free\n  \u{2503}\n  \u{2503}  Buil \u{b7}Model\n  \u{2579}\u{2580}\u{2580}\u{2580}\u{2580}\u{2580}\u{2580}\u{2580}\u{2580}\n   /tmp/.   22.2K commands\n   x\n   y\n   z\n   a\n   b\n   c\n   d\n   e";
        assert_eq!(tidy(working, "Run it"), "");
        assert!(!asks(working));
        let done = working.replace("     \u{25a3}", "     It printed two lines.\n     \u{25a3}");
        assert_eq!(tidy(&done, "Run it"), "It printed two lines.");
    }

    #[test]
    fn a_question_is_seen() {
        assert!(asks("Trust this folder?\n› 1. Yes\n  2. No") && asks("Go on? [y/N]"));
        assert!(asks("Do you trust the contents of this project?\n> Yes, I trust this folder\n  No, exit\n  ↑/↓ navigate · enter confirm"));
        assert!(!asks("• Done in 1.5s\n› Ask anything"));
    }

    #[test]
    fn only_a_chosen_yes_answers_the_question_of_trust() {
        use super::trust;
        assert_eq!(trust("Do you trust this folder?\n\u{2502} \u{276f} 1. Yes, I trust it \u{2502}\n  2. No").as_deref(), Some("enter"));
        assert_eq!(trust("Workspace Trust Required\n  [a] Trust this workspace\n  [q] Quit").as_deref(), Some("a"));
        assert_eq!(trust("Do you trust this folder?\n  1. Yes\n> 2. No"), None);
        assert_eq!(trust("Delete it all?\n> 1. Yes"), None);
    }
}
