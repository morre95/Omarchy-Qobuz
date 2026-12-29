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
minute. Pauses don't count as listening. The track that is playing when you log
out is not stored.

```bash
omarchy-qobuz history
omarchy-qobuz history --limit 100 --json
```

Each entry has the time it started, artist, title, album, length, time played and
the track's Qobuz link. Delete the file to clear the history.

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
