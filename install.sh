#!/bin/sh
# Installs Hera and sets it up: the binary, what it needs, your bot, and the background service.
# Running it again updates Hera. `HERA_VERSION=v1.2.3` picks a version, `HERA_BIN` another folder.
# `HERA_NO_SETUP=1` only installs the binary.
set -eu

fail() { echo "hera: $*" >&2; exit 1; }
say() { printf '\n%s\n' "$*"; }
has() { command -v "$1" >/dev/null 2>&1; }

# Piped into a shell, the questions are still asked on the terminal.
terminal() { [ -z "${HERA_NO_SETUP:-}" ] && (exec </dev/tty) 2>/dev/null; }

yes() {
  terminal || return 1
  printf '%s [y/N] ' "$1" >/dev/tty
  read -r answer </dev/tty || return 1
  case "$answer" in y | Y | yes) ;; *) return 1 ;; esac
}

# Runs the official installer of another project, only after you said so.
offer() {
  name=$1 url=$2 shell=$3
  has "$name" && return 0
  if yes "Install $name now, with its official installer ($url)?"; then
    curl -fsSL "$url" | "$shell" || fail "$name could not be installed"
  fi
}

download() {
  from=https://github.com/zamkara/hera/releases
  if [ -n "${HERA_VERSION:-}" ]; then from=$from/download/$HERA_VERSION; else from=$from/latest/download; fi
  name=hera-$arch-linux.tar.gz
  temp=$(mktemp -d)
  trap 'rm -rf "$temp"' EXIT
  curl -fsSL "$from/$name" -o "$temp/$name" || fail "could not download $from/$name"
  curl -fsSL "$from/SHA256SUMS" -o "$temp/SHA256SUMS" || fail "could not download the checksums"
  (cd "$temp" && grep " $name\$" SHA256SUMS | sha256sum -c - >/dev/null) || fail "the checksum does not match"
  tar -xzf "$temp/$name" -C "$temp" hera
  mkdir -p "$into"
  install -m 755 "$temp/hera" "$into/hera"
  say "Installed $("$into/hera" --version) in $into"
}

main() {
  [ "$(uname -s)" = Linux ] || fail "only Linux is supported"
  case "$(uname -m)" in
    x86_64 | amd64) arch=x86_64 ;;
    aarch64 | arm64) arch=aarch64 ;;
    *) fail "there is no binary for $(uname -m)" ;;
  esac
  for tool in curl tar sha256sum; do has "$tool" || fail "please install $tool first"; done
  has systemctl || fail "systemd is needed to run Hera in the background"
  into=${HERA_BIN:-$HOME/.local/bin}
  download

  # Hera opens sessions only inside this folder.
  mkdir -p "$HOME/Projects"
  PATH=$into:$HOME/.local/bin:$PATH
  export PATH
  offer claude https://claude.ai/install.sh bash
  offer herdr https://herdr.dev/install.sh sh

  if ! terminal; then
    say "Next: run hera setup"
  elif [ -f "$HOME/.config/hera/settings.json" ]; then
    systemctl --user daemon-reload
    systemctl --user try-restart hera
    say "Hera is updated. Your settings are kept."
  else
    say "Now your Telegram bot:
  1. Open @BotFather, send /newbot and follow it until you get a token.
  2. In BotFather, open the settings of that bot and turn on topics in private chats."
    "$into/hera" setup </dev/tty
    systemctl --user daemon-reload
    systemctl --user enable --now hera
    say "Hera is running. Send /help to your bot."
    if yes "Keep Hera running after you log out (loginctl enable-linger)?"; then loginctl enable-linger; fi
  fi

  if ! has claude && ! has herdr; then say "Hera needs Claude Code or herdr to have agents to talk to."; fi
  if has claude; then say "If you have not used Claude Code yet, run 'claude' once and log in."; fi
  case ":$PATH_BEFORE:" in *":$into:"*) ;; *) say "Add $into to your PATH." ;; esac
}

PATH_BEFORE=$PATH
main
