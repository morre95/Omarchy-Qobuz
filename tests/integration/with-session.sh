#!/bin/bash

# Runs a command inside a throwaway desktop: its own home, session bus, audio
# server, compositor without a screen, and Omarchy shell. Nothing in it can
# reach the real desktop, its audio devices or the system bus.
#
#   tests/integration/with-session.sh <command> [args...]
#
# SESSION_SCALE sets the screen's scale, 1 by default. KEEP_SESSION_LOG names
# a file to copy the shell's log to.

set -euo pipefail

if [[ -z ${QOBUZ_TEST_SESSION:-} ]]; then
  (( $# )) || { echo "Usage: with-session.sh <command> [args...]" >&2; exit 2; }
  for program in sway quickshell pipewire pipewire-pulse wireplumber pactl dbus-run-session; do
    command -v "$program" >/dev/null || { echo "with-session: $program is not installed" >&2; exit 77; }
  done
  tests=$(cd "$(dirname "$0")" && pwd)
  session=$(mktemp -d "${TMPDIR:-/tmp}/oq.XXXXXX")
  trap 'rm -rf "$session"' EXIT
  mkdir -p "$session"/home/.config/omarchy "$session"/home/.local/{bin,state/omarchy/current}
  mkdir -m 700 "$session/run"
  omarchy=${OMARCHY_PATH:-/usr/share/omarchy}
  # Start from an empty environment, so nothing of the real session leaks in,
  # and in a process namespace, so nothing started here outlives the session.
  env -i \
    HOME="$session/home" \
    XDG_RUNTIME_DIR="$session/run" \
    DBUS_SYSTEM_BUS_ADDRESS="unix:path=$session/no-system-bus" \
    OMARCHY_PATH="$omarchy" \
    PATH="$tests/stubs:$session/home/.local/bin:$omarchy/bin:/usr/bin" \
    GVFS_DISABLE_FUSE=1 USER="${USER:-test}" SHELL=/bin/bash TERM=dumb LANG=C.UTF-8 \
    QOBUZ_TESTS="$tests" QOBUZ_TEST_SESSION="$session" \
    SESSION_SCALE="${SESSION_SCALE:-1}" SESSION_THEME="${SESSION_THEME:-tokyo-night}" \
    unshare --user --map-current-user --pid --fork --kill-child --mount-proc \
    dbus-run-session -- "$0" "$@" || status=$?
  [[ -z ${KEEP_SESSION_LOG:-} ]] || cp "$session/shell.log" "$KEEP_SESSION_LOG"
  exit "${status:-0}"
fi

session=$QOBUZ_TEST_SESSION

started=()
stop_all() {
  for ((i = ${#started[@]} - 1; i >= 0; i--)); do
    kill "${started[i]}" 2>/dev/null || true
    wait "${started[i]}" 2>/dev/null || true
  done
}
trap stop_all EXIT

start() {
  local log=$1
  shift
  "$@" >"$session/$log.log" 2>&1 &
  started+=($!)
}

wait_for() {
  local what=$1
  shift
  for _ in {1..100}; do
    "$@" >/dev/null 2>&1 && return
    sleep 0.1
  done
  echo "with-session: $what did not start" >&2
  tail -n 20 "$session"/*.log >&2
  exit 1
}

# The policy profile manages streams and defaults without opening hardware.
start pipewire pipewire
wait_for "PipeWire" test -S "$XDG_RUNTIME_DIR/pipewire-0"
start wireplumber wireplumber -p policy
start pulse pipewire-pulse
wait_for "the PulseAudio server" pactl info
pactl load-module module-null-sink sink_name=alsa_output.test_speakers sink_properties=device.description=Speakers >/dev/null
wait_for "WirePlumber" pactl set-default-sink alsa_output.test_speakers

printf 'output HEADLESS-1 resolution 1920x1080 scale %s\n' "$SESSION_SCALE" >"$session/sway.cfg"
start sway env WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 LIBSEAT_BACKEND=none sway -c "$session/sway.cfg"
wait_for "sway" test -S "$XDG_RUNTIME_DIR/wayland-1"
export WAYLAND_DISPLAY=wayland-1

cp -r "$OMARCHY_PATH/themes/$SESSION_THEME" "$HOME/.local/state/omarchy/current/theme"
echo "$SESSION_THEME" >"$HOME/.local/state/omarchy/current/theme.name"
cp "$QOBUZ_TESTS/shell.json" "$HOME/.config/omarchy/shell.json"
start shell quickshell -n -p "$OMARCHY_PATH/shell"
wait_for "the Omarchy shell" omarchy-shell shell ping

"$@"
