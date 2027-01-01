#!/bin/bash
# A herdr that only knows what the tests ask. What it is told, it writes into `herdr-told` beside this file.
here=$(dirname "$0")
case "$1 $2" in
  'agent list') cat "$here/agents" ;;
  'agent read') echo 'the screen' ;;
  'agent start')
    echo "$*" >>"$here/herdr-told"
    # As herdr does while the shell of a new pane is not ready yet.
    if [ ! -e "$here/ready" ]; then
      touch "$here/ready"
      echo '{"error":{"message":"agent target pane w1:p1 is not an available shell"}}' >&2
      exit 1
    fi
    ;;
  *)
    echo "$*" >>"$here/herdr-told"
    if [ "$1 $2" = 'workspace create' ]; then echo '{"result":{"root_pane":{"pane_id":"w1:p1"}}}'; fi
    ;;
esac
