#!/bin/bash
# An agent that only knows a few words.
if [ "$1" = login ]; then
  echo 'Open https://example.com/device to go on'
  printf 'code> '
  IFS= read -r code
  echo "got $code"
  exit
fi
if [ -e untrusted ]; then
  printf 'Do you trust this folder?\n> 1. Yes\n  2. No\n'
  IFS= read -r _
  printf '\033[2J\033[H'
  echo trusted >untrusted
fi
while true; do
  printf 'ready> '
  IFS= read -r line || exit
  case "$line" in
    locked) echo 'Error: not logged in' ;;
    menu) printf '1) yes\n2) no\n'; IFS= read -rsn1 key; echo "picked: $key" ;;
    long) for i in $(seq 1 120); do echo "line $i"; done ;;
    stay) sleep 60 & echo $! >child; wait ;;
    bye) exit 0 ;;
    peers) "$HERA" agents ;;
    tell\ *) read -r _ to words <<<"$line"; "$HERA" send "$to" "$words" ;;
    peek\ *) "$HERA" read "${line#peek }" ;;
    *) echo "you said: $line" ;;
  esac
done
