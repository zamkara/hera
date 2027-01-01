#!/bin/bash
# A Claude Code that only knows a few sentences. What it is told, it writes into `told` beside this file.
here=$(dirname "$0")
if [ "$1" = agents ]; then cat "$here/terminals"; exit; fi
echo "$*" >> "$here/started"
say() { echo "{\"type\":\"assistant\",\"parent_tool_use_id\":null,\"message\":{\"content\":[{\"type\":\"text\",\"text\":\"$1\"}]}}"; }
while read -r line; do
  echo "$line" >> "$here/told"
  case "$line" in
    *'"initialize"'*) continue ;;
    *'"user"'*) echo '{"type":"system","subtype":"init","session_id":"s-1"}' ;;
  esac
  case "$line" in
    *'edit it'*) echo '{"type":"control_request","request_id":"r-3","request":{"subtype":"can_use_tool","tool_name":"Bash","input":{"command":"ls"},"permission_suggestions":[{"type":"addRules","rules":[{"toolName":"Bash","ruleContent":"ls:*"}],"behavior":"allow","destination":"localSettings"}]}}'; continue ;;
    *'run it'*) echo '{"type":"control_request","request_id":"r-1","request":{"subtype":"can_use_tool","tool_name":"Bash","input":{"command":"rm -r pear"}}}'; continue ;;
    *'ask me'*) echo '{"type":"control_request","request_id":"r-2","request":{"subtype":"can_use_tool","tool_name":"AskUserQuestion","input":{"questions":[{"question":"Fruit?","options":[{"label":"Apple","description":"red"},{"label":"Mango","description":"sweet"}]},{"question":"How many?","options":[{"label":"One","description":"1"}]}]}}}'; continue ;;
    *'stay busy'*) sleep 60 & echo $! > "$here/child"; wait ;;
    *'fall over'*) echo 'out of pears' >&2; exit 3 ;;
    *'"allow"'*) say 'It is done.' ;;
    *'"deny"'*) say 'Then not.' ;;
    *) say 'Hello.' ;;
  esac
  echo '{"type":"result","subtype":"success","is_error":false}'
done
