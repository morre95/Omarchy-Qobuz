# Troubleshooting

Run `omarchy-qobuz doctor` first. It checks the shell, the plugin, the player, the
sound and your settings, and prints a fix for each problem.

For more detail, set `logging.level` to `"info"` and read the shell's log:

```bash
qs log -p "$OMARCHY_PATH/shell" | grep -i qobuz
```

## An update changed nothing

The shell keeps a plugin's code until it is restarted: `omarchy restart shell`.
`omarchy-qobuz restart` is not enough, as it starts the same code again. The same
goes for uninstalling and then installing another version.

## The widget isn't in the bar

- `omarchy plugin enable morre95.qobuz --after omarchy.workspaces`
- If `bar.showWhenStopped` is `false`, the widget is hidden until something plays.

## "The player is not running", but its window is open

ZBQ announces itself once you have signed in or chosen its offline mode, not when
its window opens. Finish that step in its window.

For another player, check that it supports MPRIS and that `player.name` matches:

```bash
busctl --user list | grep MediaPlayer2
```

## "No player found"

The program in `player.command` isn't on the PATH of your desktop session. Install
ZBQ with `scripts/get-zbq.sh`, or give the program's full path.

## The player doesn't start

Run it in a terminal to see why: `zbq`. An AppImage needs FUSE; without it, set
`player.command` to `["zbq", "--appimage-extract-and-run"]`.

## The wrong player reacts to the media keys

Media keys are handled by Omarchy, for every player. This project only controls
your Qobuz player. ZBQ plays through a hidden Firefox, which can appear there as a
player of its own.

## I can't seek

ZBQ ignores seeking from outside while it streams, so the panel only shows the
progress, and `omarchy-qobuz seek` says that the player cannot. Seek in the player's
window: an open panel catches up within two seconds. `omarchy-qobuz status` may show
the old position until the panel is opened or the music is paused.

## There are no shuffle or repeat buttons

ZBQ reports both as off whatever they are set to, and ignores changes, so buttons
here would not work. Use the player's window.

## The panel shows no audio quality

The rate appears while the output is playing, and is the output's rate. The
player doesn't publish the quality of the track.

## No cover

The cover comes from the player. Only local files and `https` addresses are
loaded; anything else shows the note.

## The volume differs from the player's own slider

The panel shows the system volume. ZBQ doesn't publish its volume.

## `omarchy-qobuz: command not found`

`~/.local/bin` must be on your PATH, and `./install.sh` must have linked the
command there.

## Going back

`./uninstall.sh` removes everything the installer added. Your files from before are
in `~/.local/state/omarchy-qobuz/backups/`.
