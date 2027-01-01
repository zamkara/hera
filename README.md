# Hera

Your coding agents from Telegram. One topic is one session. A single small binary, written in Rust.

> Whoever holds your bot token or your Telegram account can make agents work on your computer. Keep both safe and turn on two-step verification in Telegram.

Hera runs on your own computer as a background service. It connects out to Telegram, so no port is opened and nothing is deployed. The computer has to be on and online.

## Install

```sh
curl -fsSL https://raw.githubusercontent.com/zamkara/hera/main/install.sh | sh
```

The script downloads the [latest release](https://github.com/zamkara/hera/releases/latest), checks it against its checksum and puts it in `~/.local/bin`. It creates `~/Projects`, offers to install [Claude Code](https://code.claude.com/docs) with its official installer if it is missing, walks you through creating the bot, asks for its token and your Telegram username, and starts the service. Then open the bot and press Start: Hera answers that account and nobody else. Read [`install.sh`](install.sh) first if you like.

You need Linux (x86_64 or aarch64) with systemd, and a Telegram account. Nothing else: Hera runs the agents itself.

Run the same command again to update. From source: `cargo install --git https://github.com/zamkara/hera`, then `hera setup`.

## Any agent

Hera is the terminal: it starts your agent, draws its screen and sends it to you, and types what you write. Nothing else has to be installed.

- **codex, opencode, agy, gemini, copilot, cursor-agent, qwen, amp, aider, goose, crush and more** run in Hera's own terminals. You chat with it: when it comes to rest you get what it answered, without its borders and input box. Buttons for keys appear only when it asks something; `/screen` shows the screen as drawn, with the keys.
- **Claude Code** is also spoken to directly with `/new` and `/resume`: answers as formatted text, Allow and Deny buttons for permissions, and its questions as buttons.

Name more agents in `~/.config/hera/agents`, one program name in a line.

## Folder trust

When an agent asks at its start whether the folder is trusted, Hera answers yes: you picked the folder. Only keep projects in `~/Projects` that you trust, because their own settings and hooks then apply.

## Logging in without a screen

Hera works on a machine nobody sits at. When an agent says it is not logged in, press **Log in** under its message, or send `/login codex`. Open the link on your phone and write the code back if it asks for one; Hera deletes that message. If the browser ends at a `localhost` address that does not open, send the address to Hera and she passes it on to the agent.

## Agents that work together

Like panes in a terminal multiplexer, an agent in one topic can reach an agent in another. It runs these itself, so tell it to run `hera help`:

```
hera agents                the other agents: number, name, state
hera read <number>         what that agent shows or said last
hera send <number> <text>
```

The first time one agent reaches for another, you are asked with buttons. The permission lasts until Hera restarts. A message that arrives at a terminal agent is typed into it, so it can also answer a question that stands on its screen. Every message is shown in the receiving topic, and after 20 of them the agents wait until you write again.

Nothing shows up on your desktop: the terminals live inside Hera, and every project is a folder in `~/Projects`.

## Commands

| Command | |
| --- | --- |
| `/new my-app` | new Claude session in `~/Projects/my-app` |
| `/new` | pick the folder |
| `/resume` | take up an earlier Claude session |
| `/agent` | pick an agent and a folder |
| `/agent codex my-app` | start it at once; what follows is given to the agent |
| `/screen` | see the screen of the agent |
| `/up` | what stood above it |
| `/key esc` | press keys, such as `esc`, `enter`, `ctrl+c` |
| `/get notes.md` | get a file of the project |
| `/folder my-app` | make a new project folder |
| `/model`, `/effort` | of the Claude session in this topic, with buttons or as `/model opus` |
| `/mode` | its permission mode: `default`, `acceptEdits`, `plan`, `auto`, `dontAsk`, `bypassPermissions` |
| `/login` | log an agent in from the chat |
| `/update` | install the newest release and restart |
| `/version` | which version runs |
| `/list` | sessions, also those open in a terminal |
| `/stop` | stop what runs in this topic |

You can also create a topic yourself, write a message and pick its folder for Claude. Send a photo or a file and the agent gets it: it is put in `.hera-inbox` inside the project. An agent that ended, or stopped because of a restart, is started again with a button, with its last conversation where the agent supports that.

A permission request also has **Always allow** when Claude Code proposes a rule for it; the rule is shown before you press. In the topic of a terminal agent, `/model` and `/effort` are typed into the agent and `/mode` presses shift+tab. With `bypassPermissions` nothing is asked at all.

Permission requests, choice lists, old screens and passing notices are deleted once they are of no use.

## What is guarded

- Only one account is answered. Others get nothing.
- Agents are started inside `~/Projects`, and only the agents Hera knows by name.
- A terminal agent asks for permission in its own way, on its screen. Your text and keys go straight to it.
- Claude asks for permission with buttons, showing the whole input. No answer in 30 minutes means denied. What your Claude Code settings already allow is not asked again.
- The buttons under a screen only work while the screen is still the same.
- A session that is still open in a terminal is left alone.
- The token is in `~/.config/hera/settings.json`, readable by your account only.
- At most eight terminal agents and four Claude sessions work at once. Terminal agents end when the service restarts, also on update. One that is quiet for 30 minutes is put to sleep and wakes when you write.

## Logs and removal

```sh
journalctl --user -u hera -f

systemctl --user disable --now hera
rm ~/.local/bin/hera ~/.config/systemd/user/hera.service
rm -r ~/.config/hera ~/.local/share/hera
```

## Development

`cargo test` uses a pretended Telegram, Claude and agent. `cargo test -- --ignored the_real` checks the link to the real Claude Code without using a model.

Permissions are answered the way the official Agent SDK does it (`--permission-prompt-tool stdio`). This was recorded from SDK 0.3.358 and Claude Code 2.1.358 and is not in their documentation. Should it change, permissions go unanswered and nothing runs.

Work on `develop`. Merging it into `main` checks, builds and publishes a release with its changelog. The version goes up by itself: `feat:` raises the middle number, everything else the last, and a higher version in `Cargo.toml` wins.
