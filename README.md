# Omarchy-Qobuz

Qobuz playback in the Omarchy desktop: the current track in the bar, a music
panel behind it, and a command line for the rest. It is a plugin for Omarchy's
own shell, so it follows your theme, font, corners and language by itself.

![The music panel in three Omarchy themes](screenshots/panel.png)

*Taken in the project's test session, with a stand-in player and a generated cover.*

> **Unofficial.** This project is not affiliated with, endorsed by or supported
> by Qobuz, Omarchy or ZBQ. "Qobuz" is a trademark of its owner. The project
> plays no music itself: it controls a player you install, and never sees your
> Qobuz account.

## Features

- **Bar widget** with artist and title, dimmed while paused.
- **Music panel** with cover, seeking, playback controls, system volume and a
  choice of audio output. Works with the mouse or the keyboard.
- **`omarchy-qobuz` command** with JSON output and useful exit codes.
- **Automations**, all off until you switch them on: pause when the screen locks
  or headphones disconnect, track notifications, a local listening history, and
  hooks that run your own scripts.
- **Only touches your Qobuz player.** Browsers, Spotify and other players are
  never shown or controlled.
- **Event-driven.** Nothing is polled while the panel is closed.

## Requirements

- Omarchy 4 or later, with its Quickshell-based shell.
- A Qobuz player that supports MPRIS. [ZBQ](https://github.com/matthewprince/zbq)
  is the default; see [Players](#players).
- `git`, `jq`, `libpulse`, `python` and `libnotify`, all part of a standard
  Omarchy.

## Install

```bash
git clone https://github.com/morre95/Omarchy-Qobuz.git
cd Omarchy-Qobuz
./install.sh --dry-run   # optional: see what it would do
./install.sh
```

The installer backs up the files it touches, asks before it adds a key binding,
and undoes its steps if one fails. [docs/installation.md](docs/installation.md)
lists exactly what it changes, and how to install by hand.

If you don't have a player yet, this downloads ZBQ (186 MB) from its own
releases and checks it against the published checksum:

```bash
scripts/get-zbq.sh
```

Start it once and sign in. ZBQ plays Qobuz through Firefox, and offers to
download a private copy if you have none.

## Using it

### Bar widget

![The current track in the bar](screenshots/bar.png)

| Action | Result |
| --- | --- |
| Left click | Open or close the panel; starts the player if it isn't running |
| Right click | Play or pause |
| Middle click | Next track |
| Scroll | System volume |

Move the widget like any other: `omarchy bar move morre95.qobuz --section right`.

### Panel

| Key | Result |
| --- | --- |
| `Space` or `Enter` | Play or pause |
| `Left` / `Right` | Seek 5 seconds, where the player supports it |
| `Up` / `Down` | Volume |
| `n` / `p` | Next or previous track |
| `m` | Mute |
| `o` | Show the player's window |
| `Escape` | Close |

The installer can bind `SUPER+CTRL+M` to the panel; `./install.sh --keybinding`
adds it later. The media keys on your keyboard already work through Omarchy.

### Command line

```bash
omarchy-qobuz toggle            # also: open, close
omarchy-qobuz launch            # start the player, or show its window
omarchy-qobuz play-pause        # also: play, pause, next, previous
omarchy-qobuz seek 1:30         # or 90, +10, -10; local files only with ZBQ
omarchy-qobuz volume up         # or down, 50, +5, -5; alone it prints the volume
omarchy-qobuz mute
omarchy-qobuz status --json     # also: metadata, devices, history
omarchy-qobuz doctor            # checks the installation and suggests fixes
omarchy-qobuz help
```

| Exit code | Meaning |
| --- | --- |
| 0 | Done |
| 1 | Failed |
| 2 | Wrong usage |
| 3 | The Omarchy shell or the plugin isn't running |
| 4 | The player isn't running or isn't installed |
| 5 | The player can't do that right now |

## Configuration

Settings live in `~/.config/omarchy-qobuz/config.json` and apply when you save
the file. Mistakes are reported by `omarchy-qobuz status` and `doctor`, and the
default is used instead. [docs/configuration.md](docs/configuration.md) describes
every setting.

Automations and hooks are covered in [docs/automations.md](docs/automations.md).

## Sound

The volume slider is the **system volume** of the output in use. ZBQ doesn't
report its own volume, so there is nothing reliable to show for it.

The panel can show the rate the output is running at, such as "Output at
96 kHz". That is what PipeWire sends the device. It is **not** the quality of
the track, which the player doesn't publish, and the panel makes no claim about
bit-perfect playback. Nothing here changes PipeWire or DAC settings.

## Players

| Player | Status |
| --- | --- |
| [ZBQ](https://github.com/matthewprince/zbq) 0.1.2 | Default. Tested with local files; see below |
| QBZ | Recognized, not tested. The project shut down in September 2026 |
| Others | Set `player.name` and `player.command` |

The integration was tested against the real ZBQ, both streaming from a Qobuz
account and playing local files.

What ZBQ's MPRIS support means in practice:

- **No seeking in streamed music.** ZBQ accepts the command and ignores it, so the
  panel shows the progress without a handle. Seek in ZBQ's own window; the panel
  follows. Local files can be seeked from here.
- **No shuffle or repeat buttons.** ZBQ always reports both as off and ignores
  attempts to change them. Use its own window.
- **It appears in the bar once you have signed in**, not when its window opens.
- **It shows track notifications of its own.** Switch off either those or
  `trackNotifications` here, or you get two.
- **It plays through a hidden Firefox**, which may show up as a second player in
  Omarchy's own media widget. This project ignores it.

## Troubleshooting

Start with `omarchy-qobuz doctor`. Then see
[docs/troubleshooting.md](docs/troubleshooting.md).

## Update and uninstall

```bash
./update.sh       # fast-forward only; stops if you have changed the plugin
./uninstall.sh    # removes only what was installed; asks about your settings
```

Both are also in `~/.config/omarchy/plugins/morre95.qobuz/`, so you don't need to
keep your checkout.

The uninstaller leaves ZBQ in place.
[docs/installation.md](docs/installation.md#the-player) lists the files to delete
if you want that gone too.

## Roadmap

- **0.1.0**: bar widget, panel, command line, installer.
- **0.2.0**: outputs and automations. Built, and part of 0.1.0; still to be
  tried with more Bluetooth and USB devices.
- **0.3.0**: favourites, queue and search, if a player offers a stable way to
  reach them. MPRIS doesn't.
- **Later**: accent colours from the cover, lyrics.

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md), and
[docs/architecture.md](docs/architecture.md) for how it fits together.

## Credits

- [Omarchy](https://omarchy.org), whose shell and components this is built on.
- [Quickshell](https://quickshell.org).
- [ZBQ](https://github.com/matthewprince/zbq), and QBZ before it.

## License

[MIT](LICENSE)
