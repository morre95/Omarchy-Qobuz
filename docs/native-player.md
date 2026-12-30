# Native Rust player

`omarchy-qobuz-player` indexes local music and plays it through the default
Linux audio output. The library and queue live in the Omarchy panel. The
`omarchy-qobuz` command and other MPRIS controllers handle playback too.
The player runs without a browser, network service, Qobuz account or ZBQ.

## Run from a checkout

Use Rust and Cargo, a C toolchain, `pkg-config` and ALSA development files
(`alsa-lib` on Arch). The player expects a desktop session with a D-Bus
session bus and `XDG_RUNTIME_DIR`. On Omarchy, `pipewire-alsa` routes ALSA
clients through PipeWire. The shell plugin installer leaves the Rust player
and toolchain alone.

```bash
cargo build --locked --release
./target/release/omarchy-qobuz-player --library
```

Click the music note on the bar or run `omarchy-qobuz open` in another
terminal. Library mode starts with an empty queue and waits for your choice.
The panel needs [this version of the plugin](../CONTRIBUTING.md#developing).
The installer uses committed files. If ZBQ is also running, [select the
native player](#start-from-the-panel) in your settings.

## Library and queue

By default `--library` scans `~/Music` recursively. To specify folders,
start the player with e.g. `--library "$HOME/Albums" "/mnt/Audio Library"`.
The scanner skips symlinks inside those folders and ignores unrelated
extensions. The panel reports skipped files or directories. Press `R` after
adding music. The index lives in memory and is limited to 20,000 tracks
and a 16 MiB catalogue. The queue holds up to 20,000 entries.

The Albums tab groups by album artist and title, falling back to the track
artist or the folder for untagged albums. Open a cover to see tracks in
disc and track order. Play starts the album. The plus button appends the
album or an individual track without interrupting playback. Choosing a
track outside the queue replaces the queue with the displayed list and
starts at that track. In the queue, clicking a row jumps to it.

| Key | Action |
| --- | --- |
| `Tab` / `Shift+Tab` | Switch albums, tracks and queue |
| `/` | Search titles, artists, albums and years. Enter or Down returns to results |
| Arrows or `h j k l` | Navigate the album grid. Up and Down select tracks |
| `Enter` | Open the selected album or play the selected track |
| `A` | Append the selected album or track, allowing duplicates |
| `Q` | Open the queue at the playing track |
| `Ctrl+Up` / `Ctrl+Down` | Move a queue entry without restarting the current track |
| `Delete` or `X` | Remove the selected queue entry |
| `Space`, `N`, `P`, `M` | Toggle playback, skip ahead, go back or mute |
| `C` | Open or close the Cast chooser for local music |
| `G` | Toggle gapless playback on local tabs |
| `V` | Cycle local normalization through Off, Track and Album |
| `R` | Rescan the same folders |
| `B` | Switch between the library and the compact player with volume and outputs |
| `Escape` | Leave search, go back from an album, clear the filter or close |

Removing the current entry loads its successor and preserves pause. Removing
the last playing entry stops playback. Confirm **Clear queue** with a second
click within three seconds to empty it and stop. Edits affect only this
player session. They never delete music files.

The player reads embedded PNG or JPEG artwork up to 4 MiB and caches it
under `$XDG_CACHE_HOME/omarchy-qobuz/covers` (normally
`~/.cache/omarchy-qobuz/covers`). It also looks for folder art such as
`cover.jpg` or `folder.png` up to 8 MiB. The panel draws a themed design
when there is no image. It never requests missing artwork online.

## Chromecast Audio and Google TV

Open the library and press `C` or click the Cast icon. Pick an available
receiver with a click, a number key, or arrows and Enter. Press `R` to scan
again or Escape to cancel. The chooser uses `avahi-browse` and the local
Avahi service. It sends a read-only status request to each receiver.
Opening the chooser leaves playback alone.

Choose a local album and play a track. When switching during local playback,
the player hands off the current track at its current position. It stops
the desktop output during handoff. Pause, resume, seek, skip and queue edits
use the player’s existing controls. The receiver decodes the original FLAC,
MP3 or WAV file. Use the receiver to set its volume. Desktop normalization
and gapless processing apply only to the local output. Playback of Qobuz
links stays in ZBQ. Pause ZBQ separately to avoid hearing both players.

**Disconnect** (or `C`, then `0`) stops Cast and leaves the queue ready for
local playback. A connection error also stops playback. Select a receiver
again to retry. The selection lasts for this player process only.

Use a trusted private IPv4 network. The player checks the receiver
certificate against the one seen during discovery. Audio travels over
local HTTP. The computer needs to reach the receiver on TCP 8009, and the
receiver must be able to reach the computer on TCP 27638. A narrow firewall
rule can limit incoming traffic to the receiver address, the local address
and the LAN interface. Recheck the addresses after DHCP changes. See
[Cast implementation and testing](cast-and-playback.md#google-cast-implementation).

## Gapless playback and normalization

The Albums, Songs and Queue tabs have two local playback buttons. Their
settings persist in `$XDG_STATE_HOME/omarchy-qobuz/playback.json` (normally
`~/.local/state/omarchy-qobuz/playback.json`). They also apply to local
file queues started from the command line. ZBQ handles its own audio.

**Gapless** defaults to on. The player prepares one successor in a bounded
buffer and keeps the device open at the first track's output format. A
change in rate or channel count uses conversion. The decoder trims known
MP3 delay and padding. Silence in the recording is preserved. Manual skips,
seeks, unreadable files and slow storage can interrupt playback. Turn off
gapless to reopen the output at each track's requested sample rate.

**Normalization** defaults to Off. Track aims for −14 LUFS per song. Album
uses one gain for the album group in the library, preserving differences
between tracks. Both modes cap boost at 12 dB and allow 1 dB of headroom
against the available peak. The system volume and source files stay unchanged.

When enabled, the engine uses ReplayGain tags (−18 LUFS reference) and scans
local files in the background for integrated loudness and true peaks.
Measurements are cached by file path, size and modification time under
`$XDG_CACHE_HOME/omarchy-qobuz/loudness-v1` (normally `~/.cache` is the
cache root). An unmeasured song without tags plays unchanged. New measurements
apply on the next play. Changing mode explicitly adjusts the current song
with a short ramp. Hover over the normalization button for the applied gain.

For a reproducible test on a virtual output, run the following from the
repository root. The test checks transitions, background measurement and
removal of a prefetched queue entry using only generated test signals.

```bash
cargo build --locked --release -p omarchy-qobuz-player --bin omarchy-qobuz-player
tests/integration/with-session.sh timeout 65s python3 tests/native/measure_transitions.py --release
```

## Optional ZBQ playlist links

When `player.name` is `OmarchyQobuz`, set `player.zbqPlaylists` to `true`
to start the library on the **Qobuz** tab. This optional view reads the
last ZBQ profile's playlist names, IDs, ownership flags and track counts
from the local SQLite snapshot in read-only mode. It displays up to 5,000
active entries. ZBQ owns the snapshot and its format can change. No account
credentials, track URLs or audio are imported.

With `panel.showAlbumArt` enabled, a playlist shows its own cover or a
mosaic of up to four album covers in Qobuz order. The helper matches the
active playlist IDs to `playlist_meta` in ZBQ's `playlist_play_history.db`
and resolves the image URLs through its local image cache. It reads no
play events. If these images are unavailable, it checks for previously
saved thumbnails under `$XDG_CACHE_HOME/omarchy-qobuz/playlist-covers/<id>/`
(`1.jpg` through `4.jpg`, up to 8 MiB each). The cache root defaults to
`~/.cache`. Missing covers use a playlist symbol. The panel makes no
network requests for playlist art.

Press `Z` to return to this tab, `/` to filter by name, or `R` to reread
the local snapshot after updating it in ZBQ. Choose a row or press Enter
to open the playlist in ZBQ. Start playback there. The panel follows ZBQ
when it plays and the native player is idle. Local playback takes priority
if both apps are playing. The native queue remains for local files only.

### Daily mix previews

With the optional Qobuz tab enabled and the launch command set to
`omarchy-qobuz-player --library`, choose **Daily mixes** or press `D`.
This explicitly reads track IDs and positions from active ZBQ playlist
snapshots. Opening the normal playlist tab reads headers and artwork. The
[helper](../plugin/scripts/daily_mixes.py) sends IDs and the local calendar
date to a separate `--daily-mixes` process over stdin. Generating previews
requires no account credentials, network requests, audio or playlist writes.

Enter opens a mix. The snapshot lacks track titles and artist names, so
the panel uses titles and artists from matching history when available.
Other picks show the source playlist, position and track ID. Search by
playlist name, artist, title or ID. Enter on a pick opens **the source playlist**
in ZBQ. It does not start the mix or change the native queue. Escape goes
back. Press `R` or reopen the mix view after a date or snapshot change.

The [Rust selector](../player/src/mixes.rs) produces up to six lists of
25 tracks. It ranks candidates by available size, using shared tracks to
break ties for the first four lists. Two lists qualify as related if they
share at least two tracks and their binary membership vectors have cosine
similarity of at least 0.04. Each fourth slot can draw from either of the
two closest lists. Tracks saved in multiple lists get preference in the
first slot of each four when there are no personal favourites. This
cannot discover tracks outside the snapshot. No track ID is selected
twice across the day's mixes. A fixed date, snapshot, history and build
give the same selection regardless of database row order.

With [listening history](automations.md#listening-history) enabled,
the helper considers up to 20,000 recent linked events from the past
90 calendar days. It only uses exact Qobuz track IDs in the snapshot.
Local files and ambiguous titles do not affect the results. Only the ID,
age in days and event type go to Rust. The helper adds display names and
play and skip counts locally after ranking.

Plays earn two points, listens of at least 80% earn three instead, each
return earns a bonus point and an early skip subtracts four. Events in
the latest week have four times the weight of older events, those 7 to
29 days old have twice the weight. Scores are capped at ±48 per track.
The first four seeds favour lists with positive scores. The last two
seeds rotate without using scores as a tie-breaker. Each mix reserves
one slot in four for favourites when available. Negative scores put a
track behind the other choices on its own list. Open the view again
or press `R` to apply new feedback without changing the playback queue.

To print the preview as JSON without starting the desktop player, run
`python3 -B plugin/scripts/daily_mixes.py ./target/release/omarchy-qobuz-player`.
Append `--history` to explicitly use local listening history for that run.
The helper rejects snapshots over 100,000 valid entries. The selector
accepts up to 5,000 lists and 4 MiB of input.

#### Design evidence

Spotify describes grouping listening patterns and combining familiar
tracks with recommendations in [How Your Daily Mix “Just Gets You”](https://newsroom.spotify.com/2018-05-18/how-your-daily-mix-just-gets-you/).
For the Linux client package 1:1.3.12.2781-1, local static inspection with
[REA MCP](https://github.com/morluto/rea) 7.2.0 and a literal search of
`Apps/xpui.spa` found a playlist type check in `xpui-routes-playlist.js`,
URI handling in `vendor~pip-mini-player-snapshot.js` and a navigation
shortcut in `xpui-root-dialogs.js`. The archive contained 202 JavaScript
files and no source maps. These observations establish client presentation
and routing only. The examined code did not reveal the ranking model or
where each ranking step runs. The rules above are our own heuristic.

## Direct file playback

```bash
./target/release/omarchy-qobuz-player --paused "/path/to/one.flac" "/path/to/two.wav"
```

Replace the example paths with your files. The player runs in the foreground.
Omit `--paused` to play immediately. Use `--` before names beginning with a
dash. Supply individual files in the order you want, or let your shell expand
a wildcard. The queue lasts for one process. A second instance exits with a
diagnostic to keep the first one controllable.

| Action | Result |
| --- | --- |
| Play, pause or toggle | Resumes from the paused position |
| Next or previous | Loads the adjacent playable item and preserves pause |
| Seek | Jumps within a seekable track with known duration |
| MPRIS Stop, then Play | Reopens the current track at the beginning |
| End of the last track | Waits for Play to restart the queue, or exits with `--exit-after-queue` |
| Ctrl+C or MPRIS Quit | Ends the process |

With the plugin enabled, try these commands in a second terminal. Check the
selected player before sending commands if you have several running.

```bash
omarchy-qobuz status --json
omarchy-qobuz play
omarchy-qobuz seek +10
omarchy-qobuz next
```

To quit a player that was started by the plugin, use

```bash
busctl --user call org.mpris.MediaPlayer2.OmarchyQobuz /org/mpris/MediaPlayer2 org.mpris.MediaPlayer2 Quit
```

## Start from the panel

The current checkout recognizes the running player automatically when ZBQ
is absent. To select it explicitly and open the library from the bar,
merge the following into [your settings](configuration.md#player). Use real
absolute paths. The plugin passes arguments literally and does no expansion.

```json
{
  "player": {
    "name": "OmarchyQobuz",
    "command": [
      "/path/to/Omarchy-Qobuz/target/release/omarchy-qobuz-player",
      "--library",
      "/path/to/music"
    ]
  }
}
```

Omit the last argument to use `~/Music`. A left click on the bar then starts
the native player and opens the library. This setting changes which player
the plugin controls. Remove the two
overrides to restore automatic selection and the default ZBQ launch command.

## Playback and limits

- The player accepts mono and stereo FLAC, PCM WAV and MP3, with input rates
  from 8 to 384 kHz. Hardware and driver support varies. It reads embedded
  titles, artists and albums and falls back to the file stem for a title.
- Playback reopens files on demand. Missing files and files with no decodable first
  packet are skipped. A later decoder failure drains buffered audio before
  advancing. Diagnostics go to stderr. An initial file list with no playable item fails.
- The engine requests the source rate for its stream, with fallback on the
  same device. The device may still resample. No PipeWire or DAC settings
  change. The panel controls system volume. MPRIS volume adjusts player gain
  from zero to one independently.
- A failed seek or output error stops playback. Play retries the track from
  the beginning. An initial output failure or an error in automatic track
  setup can terminate the process. The player opens an output per track
  and allows time for the last buffer to drain. Transitions can have gaps.
  Bit-perfect output and physical device switching remain unverified.

## Testing

From the repository root, run `cargo test --locked` for hardware-independent
tests. For the plugin suite and the isolated playback tests, install the
[test prerequisites](../CONTRIBUTING.md#developing) and use `tests/run.sh --native`
with Cargo's default target directory.

The scenario generates tones, checks real PCM on a virtual PipeWire monitor
and exercises the installed test plugin with the compiled player. It drives
album selection, search, duplicate insertion, reordering and removal through
the keyboard, checks stale edits and rescans during playback. It also
uses a loopback HTTP fixture with range requests and simulated failures.
The native probe enables the network feature for these tests.

## Network audio

The `network-audio` Cargo feature exposes [`NetworkInput`](../player/src/network.rs)
to Rust integrations. It is off by default. There is no remote URL argument,
public streaming socket or Qobuz provider in the executable. The existing
Qobuz tab continues to hand playlist links to ZBQ.

A provider supplies a display title and a cancellable async callback that
authorises a URL for the same audio file on each invocation. The player
calls it on the playback worker when opening the track. It accepts HTTPS
and numeric loopback HTTP for tests. The reader needs HTTP 206 with an
exact byte range and a stable total size. It checks strong ETags when
provided, keeps a 256 KiB window and validates a new window before using it.
The reader does not follow redirects or store audio on disk.

Each refill has a five-second deadline, including one possible reauthorisation
after HTTP 401 and one retry for a connection failure or a truncated body.
HTTP 403 stops the request. Commands on the playback worker can wait for
an in-flight read. A provider returning decoded audio or controlling its
own output would need a different adapter. See the [access findings and
draft inquiry](native-player-feasibility.md#qobuz-subscription-access).

## Engine boundary

The [input interface](../player/src/lib.rs) opens a fresh byte stream on
demand. A [worker](../player/src/engine.rs) serializes commands, decodes
packets with Symphonia and feeds a bounded buffer. The [Rodio source](../player/src/output.rs)
reads only available PCM. Temporary underruns insert whole silent frames
without counting them as played samples. A seek replaces the buffer, and
the [MPRIS adapter](../player/src/mpris.rs) rejects position requests for a
previous track. Any future network source must bound reads and supply its
own cancellation and access handling. See the [feasibility study](native-player-feasibility.md).
