# Configuration

Settings are read from `~/.config/omarchy-qobuz/config.json`, or
`$XDG_CONFIG_HOME/omarchy-qobuz/config.json` if that is set. Saving the file
applies it at once.

Leave out what you don't want to change. A missing setting uses its default, and
so does an invalid one, which is then reported by `omarchy-qobuz status` and
`omarchy-qobuz doctor`. The defaults are in
[config/config.json](../config/config.json).

## player

| Setting | Default | Meaning |
| --- | --- | --- |
| `name` | `"auto"` | Which player to follow. `auto` finds ZBQ, then the [native player](native-player.md), then QBZ. Anything else is matched exactly against a player's MPRIS bus name, identity or desktop entry |
| `command` | `["zbq"]` | How to start it: the program, then its arguments. No shell is involved, so `~` and `$HOME` are not expanded |
| `autostart` | `false` | Start the player once after you log in |
| `zbqPlaylists` | `false` | Show [cached Qobuz playlists](native-player.md#optional-zbq-playlist-links), offer [daily mix previews](native-player.md#daily-mix-previews) on demand and follow playback in ZBQ |

For the [local library](native-player.md#start-from-the-panel), use
`OmarchyQobuz` as the name and the native executable followed by `--library`
in the command array. Add absolute paths to scan custom music folders.
The native library keeps its bar entry while idle so you can select music.

To use another player, start it and look up its name:

```bash
busctl --user list | grep MediaPlayer2
```

For `org.mpris.MediaPlayer2.example`, the name is `example`:

```json
{ "player": { "name": "example", "command": ["example-player"] } }
```

## bar

| Setting | Default | Meaning |
| --- | --- | --- |
| `maxLength` | `45` | Longest text in the bar, 10 to 200 characters |
| `showArtist` | `true` | Show the artist |
| `showTitle` | `true` | Show the title |
| `showWhenStopped` | `true` | Keep the note in the bar when nothing plays |
| `scrollAction` | `"volume"` | What scrolling does: `volume`, `track` or `none` |

The widget's place is part of the bar's own layout. Move it with
`omarchy bar move morre95.qobuz`.

## panel

| Setting | Default | Meaning |
| --- | --- | --- |
| `width` | `380` | Width, 300 to 800 |
| `showAlbumArt` | `true` | Show the cover |
| `showAlbum` | `true` | Show the album title |
| `showAudioDevice` | `true` | Show the output and let you choose another |
| `showAudioQuality` | `true` | Show the output's current sample rate while it plays. This is not the quality of the track |

Colours, font, corners and animations come from Omarchy.

## audio

| Setting | Default | Meaning |
| --- | --- | --- |
| `volumeStep` | `5` | Percent per step, 1 to 25 |
| `maxVolume` | `100` | Highest volume this project sets, 10 to 150. Above 100 can distort |

## automations

All `false` by default. See [automations.md](automations.md).

| Setting | Meaning |
| --- | --- |
| `pauseOnLock` | Pause when the screen locks |
| `resumeOnUnlock` | Resume what `pauseOnLock` paused |
| `pauseOnDisconnect` | Pause when the headphones in use disappear |
| `trackNotifications` | Notify when the track changes |
| `listeningHistory` | Record [local plays and early skips](automations.md#listening-history) and use matching Qobuz IDs to personalise daily mixes |
| `hooks` | Run your own scripts on events |

## logging

| Setting | Default | Meaning |
| --- | --- | --- |
| `level` | `"warning"` | `off`, `warning` or `info`. `info` also logs every event |

Read the log with `qs log -p "$OMARCHY_PATH/shell"`.
