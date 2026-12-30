# Automations

Everything here is off until you set it to `true` under `automations` in
`~/.config/omarchy-qobuz/config.json`. Nothing polls: each automation reacts to
an event.

## Pausing

**`pauseOnLock`** pauses the music when the screen locks.

**`resumeOnUnlock`** starts it again, but only if `pauseOnLock` paused it and the
same player still has the same track. Music you paused yourself stays paused.

**`pauseOnDisconnect`** pauses when the headphones in use disappear: a Bluetooth
headset disconnects, or a plug is pulled. Choosing another output yourself, or
connecting a new device, does not pause. If you route sound through an effects
chain such as EasyEffects, the chain is the output in use, and a disconnect
behind it is not noticed.

## Notifications

**`trackNotifications`** shows the title, artist and album when a new track starts
playing. ZBQ has notifications of its own; switch one of them off.

## Listening history

**`listeningHistory`** stores the tracks you have listened to in
`~/.local/state/omarchy-qobuz/history.db`, a SQLite file that never leaves your
computer. A track counts after 30 seconds, or half of it if it is shorter than a
minute. Pauses don't count as listening. Sessions are saved when the track
changes or playback stops. The track still playing at logout can be lost.

An earlier change between two playing tracks on the same player is a
separate skip. A change within 1.5 seconds requires an explicit Next
request from the plugin. Unknown lengths, observed seeks, starting more
than three seconds into the track, stopping, and changing players do not
count as skips. MPRIS gives no reason for a change. Selecting another
track or a playback failure that advances the queue can look like a skip.
Consecutive repeats with identical metadata and no intervening stop
can look like one play.

```bash
omarchy-qobuz history
omarchy-qobuz history --limit 100 --json
omarchy-qobuz history --skips
omarchy-qobuz history --imported
```

The imported view lists the optional one-time ZBQ snapshot separately.
It preserves the source order. The snapshot time describes the file, not
the start of any track. An imported ID receives half the weight of an
ordinary play until a measured play or skip replaces its influence.
The plugin never refreshes this snapshot automatically.

Each entry has the time it started, artist, title, album, length, time played and
the track's Qobuz link where available. With this setting on, [daily
mixes](native-player.md#daily-mix-previews) use the latest 90 days of
matching history for the current desktop user. The database is local to
that user and shared across their players. Turning the setting off stops
recording and personalisation. It keeps existing records. To clear both
plays and skips, switch off history and delete the database. History has
no automatic deletion schedule.

## Hooks

**`hooks`** runs your own programs. Put an executable file in
`~/.config/omarchy-qobuz/hooks/<event>.d/`:

```bash
mkdir -p ~/.config/omarchy-qobuz/hooks/track-changed.d
cat > ~/.config/omarchy-qobuz/hooks/track-changed.d/log <<'HOOK'
#!/bin/bash
echo "$OMARCHY_QOBUZ_ARTIST: $OMARCHY_QOBUZ_TITLE" >> ~/tracks.txt
HOOK
chmod +x ~/.config/omarchy-qobuz/hooks/track-changed.d/log
```

| Event | When |
| --- | --- |
| `track-changed` | Another track is current |
| `playback-started`, `playback-paused`, `playback-stopped` | The playback state changed |
| `player-connected`, `player-disconnected` | The player started or quit |
| `audio-device-changed` | Sound goes to another output |
| `headphones-connected`, `headphones-disconnected` | Headphones came into use, or disappeared while in use |
| `screen-locked`, `screen-unlocked` | The lock screen came or went |
| `theme-changed` | You switched Omarchy theme |

The data is in environment variables:

| Variable | Content |
| --- | --- |
| `OMARCHY_QOBUZ_EVENT` | The event's name |
| `OMARCHY_QOBUZ_STATUS` | `playing`, `paused`, `stopped` or `not-running` |
| `OMARCHY_QOBUZ_TITLE`, `_ARTIST`, `_ALBUM` | The current track, or empty |
| `OMARCHY_QOBUZ_DURATION` | Its length in seconds |
| `OMARCHY_QOBUZ_ART_URL`, `_TRACK_URL` | Its cover and Qobuz link, if known |
| `OMARCHY_QOBUZ_OUTPUT` | The audio output's name |
| `OMARCHY_QOBUZ_THEME` | The Omarchy theme's name |

Titles and names are text from outside. Always quote the variables, and never pass
them to `eval` or `sh -c`.

Hooks for one event run in name order. One that takes more than 30 seconds is
stopped, and a failing one doesn't keep the next from running. Their output goes to
the journal: `journalctl --user -t omarchy-qobuz`, and
`-t 'omarchy-qobuz[<file name>]'` for a hook's own output.
