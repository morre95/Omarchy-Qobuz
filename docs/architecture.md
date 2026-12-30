# Architecture

Omarchy-Qobuz is a third-party plugin for the Omarchy shell, one long-lived
Quickshell process. It adds no daemon, no systemd unit and no window of its own.
The optional [native player](native-player.md) runs separately and occupies
the same MPRIS position as ZBQ in this diagram. It also serves a local
library channel.

```
 ZBQ ──MPRIS──▶ ┌─────────────── Omarchy shell ───────────────┐
                │ Service.qml                                 │
 PipeWire ────▶ │  ├─ ConfigService      config.json          │
                │  ├─ MusicService       the player           │
 Rust ─socket─▶ │  ├─ LibraryService     catalogue and queue  │
                │  ├─ AudioService       the outputs          │
                │  └─ AutomationService  events ──▶ hooks,    │
                │        ▲                          history,  │
                │        │ reads                    notify    │
                │ BarWidget.qml, one per screen               │
                │  └─ MusicPanel, only while open             │
                └────────▲────────────────────────────────────┘
                         │ shell IPC
                  bin/omarchy-qobuz
```

## Where things are

| Path | Responsibility |
| --- | --- |
| `manifest.json` | Tells Omarchy what the plugin contains |
| `player/src/` | Native Rust player, local index, playback worker and socket |
| `plugin/Service.qml` | Puts the services together and answers IPC calls |
| `plugin/services/` | State and actions. The only code that talks to MPRIS and PipeWire |
| `plugin/lib/` | Decisions as plain JavaScript functions, tested in Node |
| `plugin/BarWidget.qml` | The widget, and the popup that holds the panel |
| `plugin/components/` | The panel's parts. They show state and call the services |
| `plugin/scripts/` | The hook runner and the history database |
| `plugin/i18n/` | English and Swedish |
| `bin/omarchy-qobuz` | The command line, a thin client of the service |
| `config/` | The default settings, the key binding and an example hook |
| `install.sh`, `uninstall.sh`, `update.sh`, `scripts/` | Installation and the doctor |

Dependencies point one way: components use services, services use `lib`. The
defaults exist only in `config/config.json`, and the rules for valid values only in
`plugin/lib/Config.js`.

## Decisions

**A plugin rather than Waybar or a separate Quickshell.** Omarchy 4's bar is its
own shell. A plugin gets its theme, popups, focus handling and monitor logic, and
needs no second process.

**Players are matched exactly.** `auto` compares whole bus names. A substring match
could take a browser tab about Qobuz for the player.

**The open panel asks for the position.** Quickshell counts on from the last position
it was told, and ZBQ sends no signal when streamed music is moved in its own window.
`checkPosition()` reads the real one every two seconds while the panel is open, and
never otherwise.

**Play and pause go straight to the bus.** ZBQ reports a pause up to 0.7 seconds
late, and Quickshell's `play()` does nothing when the last report already says
"playing". `MusicService` therefore remembers what was asked for until the player
confirms it, for at most two seconds.

**The track id is ignored.** ZBQ publishes a new `mpris:trackid` when a cover
arrives. Tracks are told apart by link, title, artist, album and length.

**The lock state comes from the widget.** The shell tells bar widgets when the
screen is locked, but not services.

**PipeWire nodes stay out of lists.** A node can disappear while a row still points
at it, so rows hold plain values and look the node up when clicked.

**Details from `pactl` are read on demand.** Connection type, port availability and
sample rate aren't available from Quickshell. They are read when the panel opens,
when an output changes while it is open, and when headphones may have gone.

**An update needs a restart of the shell.** Omarchy reloads plugins by creating them
again, but Qt 6.12 keeps the compiled QML. `runs_old_code` in `scripts/common.sh`
compares the last update with the shell's start, for the updater and the doctor.

## Native library

Only the selected native MPRIS player activates `LibraryService.qml`.
It connects once per shell to `$XDG_RUNTIME_DIR/omarchy-qobuz-player.sock`
(mode 0600). The [socket server](../player/src/socket.rs) sends newline-delimited
JSON snapshots on connect and change. A background scan reads metadata for
the supplied files or directories. The panel groups and searches these records
with [Library.js](../plugin/lib/Library.js). Playback and seeking stay on MPRIS.

The worker accepts `replace` and `append` with catalogue IDs, never paths from
the shell. It checks the queue revision and indices for `move`, `remove`,
`jump` and `clear`. This distinguishes duplicate entries and prevents a delayed
edit from changing the wrong row. A refresh updates the catalogue independently.
A missing ID keeps its row in the queue until removed or skipped.

## Untrusted data

Metadata comes from the player and, behind it, the network.

- Text is shown as plain text, without control or bidirectional characters.
- Covers load only from `file://` and `https://`, and only while the panel is open.
- Hooks get data as environment variables, and programs get it as arguments. It is
  never part of a command line that a shell reads.
- The history uses parameterized queries.

## IPC

The target is `omarchy-qobuz`. Every call returns JSON: `{"success": true}`, with
`data` for queries, or `{"success": false, "error": {"code", "message"}}`.

```bash
omarchy-shell omarchy-qobuz status
```

The panel opens through the shell's own `shell toggle morre95.qobuz`, which picks
the focused monitor.

## Tests

`tests/run.sh` runs everything side by side. The scenarios in
`tests/integration/scenarios` start the real Omarchy shell in a session of its own:
an empty home, its own D-Bus and PipeWire, Sway without a screen, and no way to
reach the system bus or your sound card. `mock_player.py` behaves like ZBQ,
including its quirks. A scenario fails if the plugin causes any QML warning.
