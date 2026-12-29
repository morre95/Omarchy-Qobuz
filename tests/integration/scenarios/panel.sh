#!/bin/bash
# The widget and the panel under the mouse and the keyboard, and with a second
# screen.
# shellcheck disable=SC2329 # the helpers call these functions by name
# shellcheck source=tests/integration/lib.sh
source "$QOBUZ_TESTS/lib.sh"
SWAYSOCK=$(ls "$XDG_RUNTIME_DIR"/sway-ipc.*)
export SWAYSOCK
install_plugin

# The session has no input devices until these two bring one each.
wtype -s 100000 &
exec {mouse}> >("$QOBUZ_TESTS/pointer.py" 1920 1080)
sleep 0.5
key() { wtype "$@"; sleep 0.15; }
mouse() { printf '%s\n' "$*" >&"$mouse"; sleep 0.15; }

# Whether a point just below the bar shows the panel's background.
panel_at() {
  [[ $(grim -g "$1,40 1x1" -t ppm - | tail -c 3 | od -An -tx1 | tr -d ' \n') == "1a1b26" ]] && echo open || echo closed
}
widget_x=155

is "starts closed" closed panel_at 200
omarchy-qobuz toggle
is "opens without a player" open panel_at 200
omarchy-qobuz toggle
is "the same command closes it" closed panel_at 200
mouse move "$widget_x" 13
mouse click left
is "a click on the widget starts the player" "ZBQ" status_field .player.name

mouse click right
is "a right click plays" "playing" status_field .status
mouse click middle
is "a middle click skips" "Blue in Green" status_field .track.title
omarchy-qobuz volume 50
is "has a known volume" "50" omarchy-qobuz volume
mouse scroll -2
is "scrolling up raises the volume" "60" omarchy-qobuz volume
mouse scroll 1
is "scrolling down lowers it" "55" omarchy-qobuz volume

mouse click left
is "a left click opens the panel" open panel_at 200
sleep 0.4
key " "
is "Space pauses" "paused" status_field .status
key p
is "p goes back" "So What" status_field .track.title
key n
is "n skips" "Blue in Green" status_field .track.title
player_does org.omarchyqobuz.Mock Jump u 200
is "follows a jump made in the player's window" "200" status_field '.track.position | round'
key -k Down
is "Down lowers the volume" "50" omarchy-qobuz volume
key m
is "m mutes" "true" status_field .audio.muted
key m
key -k Escape
is "Escape closes" closed panel_at 200

omarchy-qobuz open
is "opens again" open panel_at 200
omarchy-qobuz open
is "opening twice keeps it open" open panel_at 200
sleep 0.4
mouse move 1500 900
mouse click left
is "a click outside closes" closed panel_at 200

swaymsg create_output >/dev/null
sleep 1
omarchy-qobuz open
is "opens on the first screen" open panel_at 200
is "and only there" closed panel_at 2120
omarchy-qobuz close
is "closes with two screens" closed panel_at 200

omarchy-qobuz open
is "is open before a restart" open panel_at 200
omarchy-qobuz restart
is "a restart closes the panel" closed panel_at 200
is "and the plugin comes back" "ZBQ" status_field .player.name
omarchy-qobuz open
is "with a panel that opens" open panel_at 200

player_does org.mpris.MediaPlayer2 Quit
start_player --local --status Paused
is "takes over a player with local files" "true" status_field .capabilities.seek
key -k Right
is "Right seeks" "5" status_field '.track.position | round'
finish
