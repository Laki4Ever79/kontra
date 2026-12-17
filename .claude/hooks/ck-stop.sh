#!/usr/bin/env bash
# Stop: don't end a task while ck fails. needs_review alone does not block: only a human
# can clear it (ck approve), so the session must be able to stop and ask.
set -uo pipefail
input="$(cat)"
[ "$(printf '%s' "$input" | jq -r '.stop_hook_active // false')" = "true" ] && exit 0
proj="${CLAUDE_PROJECT_DIR:-$PWD}"
[ -x "$proj/bin/ck" ] || exit 0
json="$("$proj/bin/ck" --json 2>/dev/null)"
code=$?
[ "$code" -eq 0 ] && exit 0
blocking="$(printf '%s' "$json" | jq -r '[.diagnostics[]? | select(.status == "fail" or .status == "unknown")] | length' 2>/dev/null || echo tool_error)"
if [ "$code" -ne 3 ] && [ "$blocking" = "0" ]; then
  exit 0
fi
summary="$("$proj/bin/ck" 2>&1 | head -20)"
jq -cn --arg s "$summary" '{decision:"block",reason:("ck fails:\n" + $s + "\nFix it, or tell the user why it stays failing.")}'
exit 0
