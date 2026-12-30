#!/bin/bash

# Runs every check. The groups don't depend on each other and run side by side.
#
#   tests/run.sh           plugin unit tests and desktop scenarios
#   tests/run.sh --quick   without the scenarios that start a test session
#   tests/run.sh --native  include the Rust workspace and playback scenario

# shellcheck disable=SC2329 # group runs the checks by name

set -uo pipefail

cd "$(dirname "$(readlink -f "${BASH_SOURCE[0]}")")/.." || exit 1
export PYTHONDONTWRITEBYTECODE=1

shell_files() {
  git ls-files --cached --others --exclude-standard | while IFS= read -r file; do
    [[ -f $file ]] && head -n 1 "$file" | grep -qE '^#!/bin/bash|^# shellcheck shell=bash' && printf '%s\n' "$file"
  done
}

check_shell() {
  local files file
  mapfile -t files < <(shell_files)
  for file in "${files[@]}"; do bash -n "$file" || return 1; done
  if ! command -v shellcheck >/dev/null; then
    echo "SKIPPED shellcheck: not installed (omarchy pkg add shellcheck)"
    return
  fi
  shellcheck -x "${files[@]}"
}

check_json() {
  local file
  for file in manifest.json config/config.json plugin/i18n/*.json tests/integration/shell.json; do
    jq empty "$file" || return 1
  done
  omarchy plugin validate .
}

# Omarchy's own modules can't be resolved outside its shell, so qmllint only
# judges the syntax here. The scenarios fail on any warning at run time.
check_qml() {
  local file
  for file in plugin/*.qml plugin/*/*.qml; do
    qmlformat "$file" >/dev/null || return 1
    ! qmllint "$file" 2>&1 | grep -A3 '\[syntax' || return 1
  done
}

check_javascript() { node --test tests/unit/*.test.mjs; }
check_python() { /usr/bin/python3 -m unittest discover -s tests/unit; }
scenario() { tests/integration/with-session.sh "tests/integration/scenarios/$1.sh"; }

check_native() {
  cargo test --workspace --locked &&
    cargo build --workspace --locked &&
    tests/integration/with-session.sh bash tests/native/scenario.sh
}

results=$(mktemp -d)
trap 'rm -rf "$results"' EXIT
names=()
group() {
  local name=$1
  shift
  names+=("$name")
  { "$@" >"$results/$name.log" 2>&1; echo $? >"$results/$name.status"; } &
}

group shell check_shell
group json check_json
group qml check_qml
group javascript check_javascript
group python check_python
if [[ ${1:-} == "--native" ]]; then
  group native check_native
fi
if [[ ${1:-} != "--quick" ]]; then
  for file in tests/integration/scenarios/*.sh; do
    file=${file##*/}
    group "scenario-${file%.sh}" scenario "${file%.sh}"
  done
fi
wait

failed=0
for name in "${names[@]}"; do
  case $(<"$results/$name.status") in
    0) printf 'PASS  %s\n' "$name"; grep -h '^SKIPPED' "$results/$name.log" ;;
    77) printf 'SKIP  %s\n' "$name"; tail -n 1 "$results/$name.log" ;;
    *) printf 'FAIL  %s\n' "$name"; grep -v 'dbus-daemon\[' "$results/$name.log" | sed 's/^/      /'; failed=1 ;;
  esac
done
exit "$failed"
