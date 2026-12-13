#!/usr/bin/env bash
# PostToolUse: after editing Rust or TOML, run ck and show Claude any failure.
set -uo pipefail
input="$(cat)"
proj="${CLAUDE_PROJECT_DIR:-$PWD}"
path="$(printf '%s' "$input" | jq -r '.tool_input.file_path // ""')"
case "$path" in *.rs|*.toml) ;; *) exit 0 ;; esac
[ -x "$proj/bin/ck" ] || exit 0
if ! out="$("$proj/bin/ck" 2>&1)"; then
  printf 'ck after editing %s:\n%s\n' "${path#"$proj"/}" "$out" >&2
  exit 2
fi
exit 0
