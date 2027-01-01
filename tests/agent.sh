#!/bin/bash
# An agent that only knows a few words.
while true; do
  printf 'ready> '
  IFS= read -r line || exit
  case "$line" in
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
