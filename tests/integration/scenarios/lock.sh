#!/bin/bash
# Pausing when the screen locks, and resuming only what that paused.
# shellcheck source=tests/integration/lib.sh
source "$QOBUZ_TESTS/lib.sh"
cp -r "$QOBUZ_TESTS/lock-plugin" "$HOME/.config/omarchy/plugins/test.lock" 2>/dev/null ||
  { mkdir -p "$HOME/.config/omarchy/plugins" && cp -r "$QOBUZ_TESTS/lock-plugin" "$HOME/.config/omarchy/plugins/test.lock"; }
install_plugin
omarchy plugin enable test.lock >/dev/null
configure '.automations.pauseOnLock = true | .automations.resumeOnUnlock = true'
start_player --status Playing
is "plays" "playing" status_field .status
lock() { omarchy-shell test-lock set "$1"; sleep 0.5; }

lock true
is "locking pauses" "paused" status_field .status
lock false
is "unlocking resumes" "playing" status_field .status

omarchy-qobuz pause
is "is paused by hand" "paused" status_field .status
lock true
lock false
is "unlocking leaves music paused by hand alone" "paused" status_field .status

omarchy-qobuz play
is "plays again" "playing" status_field .status
lock true
is "locking pauses again" "paused" status_field .status
player_does org.mpris.MediaPlayer2.Player Next
sleep 0.4
lock false
is "unlocking does not start another track" "paused" status_field .status

omarchy-qobuz play
is "plays once more" "playing" status_field .status
lock true
stop_player
start_player --status Paused
is "has a restarted player" "paused" status_field .status
lock false
is "unlocking does not start a restarted player" "paused" status_field .status

configure '.automations.pauseOnLock = false'
omarchy-qobuz play
is "plays with the automation off" "playing" status_field .status
lock true
is "locking then leaves the music alone" "playing" status_field .status
finish
