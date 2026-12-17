#!/usr/bin/env bash
# PreToolUse guard: kontra.lock, bugs/list/ and control/ are human-approved only.
set -uo pipefail
input="$(cat)"
tool="$(printf '%s' "$input" | jq -r '.tool_name // ""')"
proj="${CLAUDE_PROJECT_DIR:-$PWD}"
names='(kontra\.lock|bugs/list/|control/)'
# A protected path as a word inside a shell command.
protected="(^|[[:space:]/=\"'])$names"

deny() {
  jq -cn --arg r "$1" '{hookSpecificOutput:{hookEventName:"PreToolUse",permissionDecision:"deny",permissionDecisionReason:$r}}'
  exit 0
}

case "$tool" in
  Edit|Write|MultiEdit|NotebookEdit)
    path="$(printf '%s' "$input" | jq -r '.tool_input.file_path // .tool_input.notebook_path // ""')"
    rel="${path#"$proj"/}"
    if printf '%s' "$rel" | grep -qE "^(kontra\.lock$|bugs/list/|control/)"; then
      deny "$rel is human-approved only (kontra.lock, bugs/list/, control/); ask the user"
    fi
    ;;
  Bash)
    cmd="$(printf '%s' "$input" | jq -r '.tool_input.command // ""')"
    if printf '%s' "$cmd" | grep -qE '(^|[^[:alnum:]_-])ck([^[:alnum:]_-]|$)' &&
       printf '%s' "$cmd" | grep -qE '(^|[^[:alnum:]_-])approve([^[:alnum:]_-]|$)'; then
      deny "ck approve is for a human: ask the user to run it (they can type: ! bin/ck approve)"
    fi
    if printf '%s' "$cmd" | grep -qE "$protected" &&
       printf '%s' "$cmd" | grep -qE '(^|[[:space:];&|/])(python[0-9.]*|perl|ruby|node|awk|dd)([[:space:]]|$)'; then
      deny "a script touching a human-approved path (kontra.lock, bugs/list/, control/); ask the user"
    fi
    if printf '%s' "$cmd" | grep -qE ">>?[[:space:]]*([^[:space:]]*/)?$names"; then
      deny "writing to a human-approved path (kontra.lock, bugs/list/, control/); ask the user"
    fi
    if printf '%s' "$cmd" | grep -qE "$protected" &&
       printf '%s' "$cmd" | grep -qE '(^|[[:space:];&|])(tee|rm|mv|cp|truncate|sed[[:space:]]+(-[a-zA-Z]+[[:space:]]+)*-i|git[[:space:]]+(checkout|restore|rm|mv))([[:space:]]|$)'; then
      deny "modifying a human-approved path (kontra.lock, bugs/list/, control/); ask the user"
    fi
    ;;
esac
exit 0
