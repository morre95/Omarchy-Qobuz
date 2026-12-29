#!/bin/bash
# The player's states, and the command line's control of it.
# shellcheck disable=SC2016 # shell syntax in metadata is meant literally
# shellcheck source=tests/integration/lib.sh
source "$QOBUZ_TESTS/lib.sh"
install_plugin

is "reports a player that is not running" "not-running" status_field .status
exits "play needs a running player" 4 omarchy-qobuz play
exits "a missing command is refused" 2 omarchy-qobuz fly
exits "extra arguments are refused" 2 omarchy-qobuz play now
exits "a bad volume is refused" 2 omarchy-qobuz volume loud
check "help works" omarchy-qobuz help
is "prints the version" "omarchy-qobuz $(jq -r .version "$repository/manifest.json")" omarchy-qobuz version

# Another player must be neither shown nor touched.
"$QOBUZ_TESTS/mock_player.py" --bus firefox.instance1 --identity Firefox --desktop-entry firefox --status Playing &
other=$!
sleep 0.5
is "ignores another player" "not-running" status_field .status
exits "does not control another player" 4 omarchy-qobuz pause

omarchy-qobuz launch
is "launch starts the player" "ZBQ" status_field .player.name
is "a stopped player has no track" "null" status_field .track
omarchy-qobuz launch
is "launch raises a running player" "Raise" player_calls

omarchy-qobuz play
is "play starts the music" "playing" status_field .status
is "shows the title" "So What" status_field .track.title
is "links to the track" "https://open.qobuz.com/track/1" status_field .track.url
omarchy-qobuz play-pause
is "play-pause pauses" "paused" status_field .status
is "offers no seeking in streamed music" "false" status_field .capabilities.seek
exits "refuses to seek in streamed music" 5 omarchy-qobuz seek 1:30
exits "a bad position is refused" 2 omarchy-qobuz seek '$(reboot)'
omarchy-qobuz next
is "next changes the track" "Blue in Green" status_field .track.title
omarchy-qobuz next
is "keeps markup as text" 'Ett band med åäö & <b>markup</b>' status_field .track.artist
is "keeps shell syntax as text" '$(touch /tmp/pwned)' status_field .track.album
omarchy-qobuz previous
is "previous goes back" "Blue in Green" status_field .track.title
check "status is readable text" grep -q "Miles Davis" <(omarchy-qobuz status)
check "metadata is valid JSON" jq -e .title <(omarchy-qobuz metadata --json)
check "never sets shuffle, loop or volume on the player" bash -c "! grep -q Set[SLV][hoe] <<<'$(player_calls | sed 's/SetPosition//g')'"

busctl --user call org.mpris.MediaPlayer2.lol.zbq.ZBQ /org/mpris/MediaPlayer2 org.mpris.MediaPlayer2 Quit >/dev/null
is "notices that the player quit" "not-running" status_field .status
start_player --status Paused
is "picks up a restarted player" "paused" status_field .status
kill "$other"

stop_player
start_player --local --status Paused
is "offers seeking in local files" "true" status_field .capabilities.seek
omarchy-qobuz seek 1:30
is "seeks to a position" "90" status_field '.track.position | round'
omarchy-qobuz seek -30
is "seeks by an offset" "60" status_field '.track.position | round'
omarchy-qobuz seek 99:59
is "does not seek past the end" "545" status_field '.track.position | round'

# ZBQ takes up to 0.7 seconds to report a pause; nobody should have to wait.
stop_player
start_player --status Playing --lag 1500
is "sees the slow player" "playing" status_field .status
omarchy-qobuz play-pause
check "shows a pause at once" test "$(status_field .status)" = paused
omarchy-qobuz play-pause
check "shows playing at once" test "$(status_field .status)" = playing
omarchy-qobuz play-pause
is "sends every press, whatever the player last reported" "Pause Play Pause" player_calls
sleep 1.8
is "ends up where the player is" "paused" status_field .status

configure '.player.name = "qobine" | .player.command = ["no-such-player"]'
is "a configured name replaces the known players" "not-running" status_field .status
exits "launch explains a missing player" 4 omarchy-qobuz launch
configure '.bar.maxLength = "wide" | .bar.color = "red"'
is "reports configuration errors" "2" status_field '.configErrors | length'
finish
