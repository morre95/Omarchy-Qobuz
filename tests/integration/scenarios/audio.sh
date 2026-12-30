#!/bin/bash
# Volume, outputs, and the automations that follow outputs, hooks and history.
# shellcheck disable=SC2016,SC2329 # literal shell syntax; helpers call functions by name
# shellcheck source=tests/integration/lib.sh
source "$QOBUZ_TESTS/lib.sh"
install_plugin
configure '.automations = {pauseOnDisconnect: true, hooks: true, listeningHistory: true, trackNotifications: true, pauseOnLock: false, resumeOnUnlock: false}'

hooks=$HOME/.config/omarchy-qobuz/hooks
events=$QOBUZ_TEST_SESSION/events
for event in track-changed playback-started playback-paused playback-stopped player-connected player-disconnected \
  audio-device-changed headphones-connected headphones-disconnected theme-changed; do
  mkdir -p "$hooks/$event.d"
  # shellcheck disable=SC2016 # the hook expands these, not this script
  printf '#!/bin/bash\nprintf "%%s|%%s\\n" "$OMARCHY_QOBUZ_EVENT" "$OMARCHY_QOBUZ_TITLE" >>%q\n' "$events" >"$hooks/$event.d/record"
  chmod +x "$hooks/$event.d/record"
done
printf '#!/bin/bash\ntouch %q\n' "$QOBUZ_TEST_SESSION/not-executable-ran" >"$hooks/track-changed.d/disabled"
touch "$events"
happened() { grep -cF "$1" "$events"; }
add_sink() { pactl load-module module-null-sink "sink_name=$1" "sink_properties=device.description=$2"; }
output() { status_field .audio.output; }

omarchy-qobuz volume 50
is "sets the volume" "50" omarchy-qobuz volume
omarchy-qobuz volume up
is "steps the volume" "55" omarchy-qobuz volume
omarchy-qobuz volume 250
is "never goes past the maximum" "100" omarchy-qobuz volume
omarchy-qobuz volume -100
is "goes down to zero" "0" omarchy-qobuz volume
omarchy-qobuz mute
is "mutes" "true" status_field .audio.muted
omarchy-qobuz volume 40
is "raising the volume unmutes" "false" status_field .audio.muted

start_player --status Playing
is "announces the player" "1" happened "player-connected|So What"
is "announces the track once" "1" happened "track-changed|So What"
is "announces playback" "1" happened "playback-started|So What"
player_does org.omarchyqobuz.Mock Republish
sleep 0.6
is "a late cover is not a new track" "1" happened "track-changed|"

headphones=$(add_sink bluez_output.test_headphones Headphones)
sleep 0.5
is "a new device alone changes nothing" "0" happened "audio-device-changed"
pactl set-default-sink bluez_output.test_headphones
is "follows the default output" "Headphones" output
is "announces headphones" "1" happened "headphones-connected"
is "lists every output" "2" bash -c 'omarchy-qobuz devices --json | jq length'

pactl set-default-sink alsa_output.test_speakers
is "follows a manual switch" "Speakers" output
sleep 0.6
is "does not pause on a manual switch" "playing" status_field .status
is "a manual switch is not a disconnect" "0" happened "headphones-disconnected"

pactl set-default-sink bluez_output.test_headphones
is "is back on headphones" "Headphones" output
sleep 0.4
pactl unload-module "$headphones"
is "falls back to the speakers" "Speakers" output
is "pauses when headphones disappear" "paused" status_field .status
is "announces the disconnect" "1" happened "headphones-disconnected"

omarchy-qobuz next
sleep 0.6
is "a skipped track is not in the history" "[]" omarchy-qobuz history --json
is "changing tracks while paused is not a skip" "[]" omarchy-qobuz history --skips --json
stop_player
is "the paused player disconnected" "1" happened "player-disconnected"
start_player --status Playing
is "starts the first track again" playing status_field .status
sleep 0.8
omarchy-qobuz next
is "an explicit early Next records a skip" "https://open.qobuz.com/track/1" \
  bash -c 'omarchy-qobuz history --skips --json | jq -r ".[].track_url"'
is "a skip never counts as a play" "[]" omarchy-qobuz history --json
omarchy-qobuz pause
sleep 0.4
is "records only the explicit skip" "1" bash -c 'omarchy-qobuz history --skips --json | jq length'
exits "history checks its limit" 2 omarchy-qobuz history --limit 0

echo gruvbox >"$HOME/.local/state/omarchy/current/theme.name"
is "announces a new theme" "1" happened "theme-changed"
stop_player
is "announces that the player quit" "2" happened "player-disconnected"

# Half of a two-second track is enough to have listened to it.
start_player --status Playing --length 2
sleep 1.8
omarchy-qobuz next
is "a track listened to is in the history" "So What" bash -c 'omarchy-qobuz history --json | jq -r ".[].title"'
is "with the time it played" "true" bash -c 'omarchy-qobuz history --json | jq ".[0].played_ms >= 1000 and .[0].played_ms <= 2000"'
omarchy-qobuz next
is "sends a notification for each track, markup escaped" "1" \
  grep -cF '0|A Title So Long That No Bar Anywhere Could Hold It Without Cutting It Short Ett band med åäö &amp; &lt;b&gt;markup&lt;/b&gt; · $(touch /tmp/pwned)' "$QOBUZ_TEST_SESSION/notifications"
check "runs only executable hooks" test ! -e "$QOBUZ_TEST_SESSION/not-executable-ran"
check "never runs metadata as code" test ! -e /tmp/pwned
finish
