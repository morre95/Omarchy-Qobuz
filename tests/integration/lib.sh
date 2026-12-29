# shellcheck shell=bash
# Helpers for the scenarios. Sourced inside the session with-session.sh makes.

set -uo pipefail

repository=$(cd "$QOBUZ_TESTS/../.." && pwd)
source_copy=$QOBUZ_TEST_SESSION/source
player_pid=""
failures=0

export GIT_AUTHOR_NAME=test GIT_AUTHOR_EMAIL=test@example.invalid
export GIT_COMMITTER_NAME=test GIT_COMMITTER_EMAIL=test@example.invalid
export GIT_CONFIG_NOSYSTEM=1

pass() { printf 'ok    %s\n' "$1"; }
flunk() {
  printf 'FAIL  %s\n' "$1"
  shift
  printf '      %s\n' "$@"
  (( ++failures ))
}

# is <name> <expected> <command...>: the output, once it stops changing towards it.
is() {
  local name=$1 expected=$2 actual
  shift 2
  for _ in {1..40}; do
    actual=$("$@" 2>&1)
    [[ $actual == "$expected" ]] && { pass "$name"; return; }
    sleep 0.1
  done
  flunk "$name" "expected: $expected" "actual:   $actual"
}

# exits <name> <status> <command...>
exits() {
  local name=$1 expected=$2 output status
  shift 2
  output=$("$@" 2>&1)
  status=$?
  if (( status == expected )); then pass "$name"; else flunk "$name" "expected exit $expected, got $status" "$output"; fi
}

check() {
  local name=$1
  shift
  if "$@" >/dev/null 2>&1; then pass "$name"; else flunk "$name" "failed: $*"; fi
}

finish() {
  [[ -z $player_pid ]] || stop_player
  # Anything the shell logged about this project's own files is a failure.
  local complaints
  complaints=$(sed 's/\x1b\[[0-9;]*m//g' "$QOBUZ_TEST_SESSION/shell.log" |
    grep -E 'WARN|ERROR' | grep "morre95.qobuz/plugin" | grep -v 'outside of the config folder' | sort -u)
  if [[ -z $complaints ]]; then pass "the shell logged no QML warnings"; else flunk "the shell logged no QML warnings" "$complaints"; fi
  exit $(( failures > 0 ))
}

# A clean clone of the working tree, to install from.
make_source() {
  mkdir -p "$source_copy"
  git -C "$repository" ls-files -z --cached --others --exclude-standard |
    while IFS= read -r -d '' file; do [[ ! -e $repository/$file ]] || printf '%s\0' "$file"; done |
    (cd "$repository" && xargs -0 cp --parents -t "$source_copy")
  git -C "$source_copy" init -q -b main
  git -C "$source_copy" add -A
  git -C "$source_copy" commit -qm "Test source"
}

install_plugin() {
  make_source
  "$source_copy/install.sh" --unattended --no-keybinding >/dev/null || exit 1
}

configure() {
  jq "$1" "$source_copy/config/config.json" >"$HOME/.config/omarchy-qobuz/config.json"
}

# Only the session's own shell can be seen from inside its process namespace.
restart_shell() {
  pkill -x quickshell
  while pgrep -x quickshell >/dev/null; do sleep 0.1; done
  quickshell -n -p "$OMARCHY_PATH/shell" >>"$QOBUZ_TEST_SESSION/shell.log" 2>&1 &
  for _ in {1..50}; do omarchy-shell omarchy-qobuz status >/dev/null 2>&1 && return; sleep 0.1; done
}

start_player() {
  "$QOBUZ_TESTS/mock_player.py" "$@" &
  player_pid=$!
}

stop_player() {
  kill "$player_pid" 2>/dev/null
  wait "$player_pid" 2>/dev/null
  player_pid=""
}

status_field() {
  omarchy-qobuz status --json | jq -r "$1"
}

player_calls() {
  busctl --user -j call org.mpris.MediaPlayer2.lol.zbq.ZBQ /org/mpris/MediaPlayer2 org.omarchyqobuz.Mock Calls | jq -r '.data[0]'
}

player_does() {
  busctl --user call org.mpris.MediaPlayer2.lol.zbq.ZBQ /org/mpris/MediaPlayer2 "$1" "$2" >/dev/null
}
