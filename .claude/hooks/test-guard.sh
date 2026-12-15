#!/usr/bin/env bash
# Tests for guard.sh: feeds hook JSON and checks allow/deny.
set -uo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
export CLAUDE_PROJECT_DIR=/proj
pass=0; total=0; fail=0

decide() { # $1 = hook input JSON
  local out
  out="$(printf '%s' "$1" | "$here/guard.sh")"
  if printf '%s' "$out" | jq -e '.hookSpecificOutput.permissionDecision == "deny"' >/dev/null 2>&1; then echo deny; else echo allow; fi
}
edit() { printf '{"tool_name":"%s","tool_input":{"file_path":"%s"}}' "$1" "$2"; }
bash_cmd() { jq -cn --arg c "$1" '{tool_name:"Bash",tool_input:{command:$c}}'; }
expect() { # $1 want, $2 label, $3 json
  total=$((total+1)); got="$(decide "$3")"
  if [ "$got" = "$1" ]; then pass=$((pass+1)); else fail=1; echo "FAIL: $2: want $1, got $got"; fi
}

expect deny  "edit lock"            "$(edit Edit /proj/kontra.lock)"
expect deny  "write bug list"       "$(edit Write /proj/bugs/list/ringbuf.toml)"
expect deny  "multiedit control"    "$(edit MultiEdit /proj/control/ringbuf/tests.rs)"
expect deny  "relative lock path"   "$(edit Edit kontra.lock)"
expect allow "edit target"          "$(edit Edit /proj/targets/ringbuf/src/lib.rs)"
expect allow "edit bug patches"     "$(edit Write /proj/bugs/patches/rb-001.patch)"
expect allow "bash cat lock"        "$(bash_cmd 'cat kontra.lock')"
expect deny  "bash redirect lock"   "$(bash_cmd 'echo x > kontra.lock')"
expect deny  "bash append list"     "$(bash_cmd 'echo x >> bugs/list/sht40.toml')"
expect deny  "bash ck approve"      "$(bash_cmd 'bin/ck approve')"
expect deny  "ck flag then approve" "$(bash_cmd 'bin/ck --json approve')"
expect deny  "debug ck path approve" "$(bash_cmd 'target/debug/ck --path . approve')"
expect deny  "cargo run ck approve" "$(bash_cmd 'cargo run -q -p ck -- approve')"
expect deny  "python writes lock"   "$(bash_cmd "python3 -c \"open('kontra.lock','w').write('{}')\"")"
expect allow "ck check"             "$(bash_cmd 'bin/ck --json')"
expect allow "ck context"           "$(bash_cmd 'bin/ck context RingBuf::push')"
expect deny  "bash sed -i list"     "$(bash_cmd 'sed -i s/a/b/ bugs/list/sht40.toml')"
expect deny  "bash rm control"      "$(bash_cmd 'rm -rf control/ringbuf')"
expect deny  "bash git checkout"    "$(bash_cmd 'git checkout HEAD~1 -- kontra.lock')"
expect allow "bash git log list"    "$(bash_cmd 'git log bugs/list')"
expect allow "bash stderr redirect" "$(bash_cmd 'cat kontra.lock 2>/dev/null')"
expect allow "bash plain ck"        "$(bash_cmd 'bin/ck --json')"

# Stop hook: never loops.
total=$((total+1))
if [ -z "$(echo '{"stop_hook_active":true}' | "$here/ck-stop.sh")" ]; then pass=$((pass+1)); else fail=1; echo "FAIL: stop hook loops"; fi

echo "ok $pass/$total"
exit $fail
