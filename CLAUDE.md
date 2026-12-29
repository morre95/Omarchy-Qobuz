# CLAUDE.md

Guidance for AI assistants working in this repository.

## What this is

A plugin for the Omarchy 4 shell (Quickshell/QML) that shows and controls a Qobuz
player over MPRIS, with a Bash command line and installer. Read
`docs/architecture.md` before changing the plugin.

## Commands

- `tests/run.sh --quick`: syntax, lint and unit tests.
- `tests/run.sh`: everything, about ten seconds. Run it before each commit.
- `tests/integration/with-session.sh <script>`: run a script in an isolated Omarchy
  session, for example to take a screenshot with `grim`.

## Rules

- Never edit files under `/usr/share/omarchy`, and never kill the user's
  Quickshell. Try things in the isolated session first.
- The repository root is the plugin root: Omarchy clones it as it is. No symlinks.
- Each fact has one home. Defaults: `config/config.json`. Validation:
  `plugin/lib/Config.js`. Player names: `plugin/lib/Player.js`. Paths used by the
  scripts: `scripts/common.sh`.
- Decisions go in `plugin/lib` as plain functions with tests in `tests/unit`. QML
  files wire things together.
- Use Omarchy's `Style`, `Color` and `Ui` components. No fixed colours, fonts or
  sizes outside `Style.space()`.
- Metadata is untrusted. Use `Text.PlainText`, pass values as arguments or
  environment variables, never through a shell string.
- Show only what the player really reports. No invented quality or bit depth, no
  controls that do nothing.
- Never change PipeWire or DAC settings.
- Automations are off by default.
- Code, comments and documentation are in English. Texts in the interface are in
  `plugin/i18n`, in every language.
- Conventional Commits. No force pushes. No releases without the owner's approval.

## Easy to get wrong

- ZBQ reports play and pause up to 0.7 s late, always reports volume 1.0, shuffle
  off and loop none, and changes `mpris:trackid` for the same track. The mock
  player copies this; keep it that way.
- ZBQ drops seeks in streamed music while reporting `CanSeek`, and sends no `Seeked`
  when the user moves it in ZBQ's window. Quickshell shows the wanted position as if
  the seek had worked. Local files (no `xesam:url`) behave.
- Quickshell's `MprisPlayer.play()` does nothing if the last reported state is
  already "playing".
- Qt has a `Color` type of its own. Use `Commons.Color`.
- A property bound to an id of the same name (`strings: strings`) refers to itself.
- Don't keep PipeWire nodes in a Repeater's model; it can crash the shell.
- The shell caches a plugin's QML until it is restarted. `omarchy-qobuz restart` and
  Omarchy's own plugin reload run the old code again, and so do tests that update a
  plugin in place.
- `install.sh` installs what is committed, not the working tree.
