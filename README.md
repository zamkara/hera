# Hera

Your coding agents from Telegram. One topic is one session. A single small binary, written in Rust.

> Whoever holds your bot token or your Telegram account can make agents work on your computer. Keep both safe and turn on two-step verification in Telegram.

Hera runs on your own computer as a background service. It connects out to Telegram, so no port is opened and nothing is deployed. The computer has to be on and online.

## Install

```sh
curl -fsSL https://raw.githubusercontent.com/zamkara/hera/main/install.sh | sh
```

The script downloads the [latest release](https://github.com/zamkara/hera/releases/latest), checks it against its checksum and puts it in `~/.local/bin`. It creates `~/Projects`, offers to install [Claude Code](https://code.claude.com/docs) and [herdr](https://herdr.dev) with their official installers if they are missing, walks you through creating the bot, and starts the service. Read [`install.sh`](install.sh) first if you like.

You need Linux (x86_64 or aarch64) with systemd, and a Telegram account.

Run the same command again to update. From source: `cargo install --git https://github.com/zamkara/hera`, then `hera setup`.

## Two ways to an agent

**Claude Code** is spoken to directly: you get its answers as formatted text, Allow and Deny buttons for permissions, and its questions as buttons.

**Any other agent** that [herdr](https://herdr.dev) knows (codex, opencode, agy, gemini, cursor, copilot and more), including agents started by an orchestrator in herdr, is reached through its terminal: Hera sends your text to it, shows its screen when it stops or waits, and gives you keys to answer with. It is the screen, not the conversation.

## Commands

| Command | |
| --- | --- |
| `/new my-app` | new Claude session in `~/Projects/my-app` |
| `/new` | pick the folder |
| `/resume` | take up an earlier Claude session |
| `/agents` | pick an agent that is running in herdr |
| `/agent codex my-app` | start an agent in a new herdr workspace |
| `/screen` | see the screen of the agent |
| `/key esc` | press keys, such as `esc`, `enter`, `ctrl+c` |
| `/close` | close an agent that Hera started |
| `/list` | sessions, also those open in a terminal |
| `/stop` | stop a Claude session, or detach an agent from the topic |

You can also create a topic yourself, write a message and pick its folder. Claude sessions take text and pictures, agents in herdr take text.

## What is guarded

- Only one account is answered. Others get nothing.
- Sessions that Hera opens are inside `~/Projects`. `/agents` shows every agent in herdr, wherever it is.
- Claude asks for permission with buttons, showing the whole input. No answer in 30 minutes means denied. What your Claude Code settings already allow is not asked again.
- Keys for a herdr agent only work while it still waits for the same thing.
- A session that is still open in a terminal is left alone.
- The token is in `~/.config/hera/settings.json`, readable by your account only.
- At most four Claude sessions work at once. One that is quiet for 30 minutes is put to sleep and wakes when you write.

## Logs and removal

```sh
journalctl --user -u hera -f

systemctl --user disable --now hera
rm ~/.local/bin/hera ~/.config/systemd/user/hera.service
rm -r ~/.config/hera ~/.local/share/hera
```

## Development

`cargo test` uses a pretended Telegram, Claude and herdr. `cargo test -- --ignored the_real` checks the link to the real Claude Code without using a model.

Permissions are answered the way the official Agent SDK does it (`--permission-prompt-tool stdio`). This was recorded from SDK 0.3.358 and Claude Code 2.1.358 and is not in their documentation. Should it change, permissions go unanswered and nothing runs.

Work on `develop`. Merging it into `main` checks, builds and publishes a release with its changelog. The version goes up by itself: `feat:` raises the middle number, everything else the last, and a higher version in `Cargo.toml` wins.
