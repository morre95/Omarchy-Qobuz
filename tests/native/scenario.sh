#!/bin/bash
# Run only through tests/integration/with-session.sh, after building the probe.
# shellcheck source=tests/integration/lib.sh
source "${QOBUZ_TESTS:?run through with-session.sh}/lib.sh"
profile=${1:-debug}
for binary in native-probe omarchy-qobuz-player; do
  [[ -x $repository/target/$profile/$binary ]] || { echo "Build the workspace ($profile) first" >&2; exit 1; }
done
export PATH="$repository/target/$profile:$PATH"
install_plugin
configure '.player.command = ["omarchy-qobuz-player"]'
is "uses the native player" omarchy-qobuz-player status_field '.player.command[0]'
# Keep a virtual keyboard connected while the panel takes focus.
wtype -s 70000 &
timeout 50s python3 "$repository/tests/native/probe.py" || flunk "native playback"
# Exercise the optional header view with synthetic data. The session's zbq
# stub records the launch argument and never contacts a service.
# The shell was launched before this script added the build directory to
# PATH. Use the same binary for the separate mix process as for playback.
export QOBUZ_TEST_PLAYER="$repository/target/$profile/omarchy-qobuz-player"
configure '.player.name = "OmarchyQobuz" | .player.zbqPlaylists = true | .player.command = [env.QOBUZ_TEST_PLAYER,"--library"] | .automations.listeningHistory = true'
python3 - <<'PYDATA'
from pathlib import Path
import sqlite3

base = Path.home() / ".local/share/zbq"
profile = base / "users/123"
profile.mkdir(parents=True)
(base / "last_user_id").write_text("123")
with sqlite3.connect(profile / "library.db") as db:
    db.execute("CREATE TABLE qobuz_playlist_snapshot(qobuz_playlist_id, name, track_count, is_owned, inactive)")
    db.executemany("INSERT INTO qobuz_playlist_snapshot VALUES(?,?,?,?,?)",
                   [(1, "Drift", 8, 1, 0), (3, "Över fjärden", 12, 0, 0)])
    db.execute("CREATE TABLE qobuz_playlist_snapshot_tracks(qobuz_playlist_id, position, track_id)")
    db.executemany("INSERT INTO qobuz_playlist_snapshot_tracks VALUES(?,?,?)",
                   [(1, position, 120 + position) for position in range(8)])
PYDATA
art="$HOME/.cache/omarchy-qobuz/playlist-covers/1"
mkdir -p "$art"
cp "$repository/screenshots/library.png" "$art/1.jpg"
cp "$repository/screenshots/panel.png" "$art/2.jpg"
"$repository/plugin/scripts/history.py" add "$(jq -nc '{started_at:(now | floor), artist:"Sol", title:"Daybreak",
  track_url:"https://open.qobuz.com/track/121", album:"Test", duration_ms:120000, played_ms:115000}')"
omarchy-qobuz-player --library &
player_pid=$!
is "starts the Rust library" true status_field .library.connected
omarchy-qobuz open
is "reads the two local playlist headers" 2 status_field .library.zbqPlaylists
is "only the first playlist has cached artwork" 1 status_field .library.zbqPlaylistCovers
sleep 0.4
# This session has no system bus. Discovery must fail gracefully without
# selecting a receiver or disturbing transport / playlist navigation.
wtype c
is "reports missing system Avahi" castDiscovery status_field .library.cast.error
is "does not switch audio during discovery" false status_field .library.cast.selected
wtype -k Escape -s 150
wtype d
is "the daily mix used the matching history" true status_field .library.personalizedMixes
wtype -k Return -s 150 -k slash -s 100 daybreak -k Return -s 100 -k Return
is "a mix pick opens its source playlist" https://open.qobuz.com/playlist/1 cat "$QOBUZ_TEST_SESSION/playlist-link"
configure '.player.name = "OmarchyQobuz" | .player.zbqPlaylists = true | .player.command = [env.QOBUZ_TEST_PLAYER,"--library"]'
is "history can be turned off" false status_field .library.historyEnabled
is "turning off history discards personalized results" false status_field .library.personalizedMixes
# Let the dismissed panel finish its closing animation before reopening.
sleep 0.5
omarchy-qobuz open
sleep 0.4
wtype z -s 100 -k slash -s 100 fjard -k Return -s 100 -k Return
is "opens just the selected playlist in ZBQ" https://open.qobuz.com/playlist/3 cat "$QOBUZ_TEST_SESSION/playlist-link"
"$QOBUZ_TESTS/mock_player.py" --status Playing &
mock_pid=$!
is "follows ZBQ playback" ZBQ status_field .player.name
is "retains native library" true status_field .library.connected
kill "$mock_pid"
is "returns to the native player" "Omarchy Qobuz Player" status_field .player.name
finish
