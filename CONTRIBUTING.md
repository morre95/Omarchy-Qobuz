# Contributing

Bug reports and pull requests are welcome. For a larger change, open an issue
first.

## Reporting a bug

Include the output of `omarchy-qobuz doctor` and `omarchy version`, your player and
its version, and what you expected. Read the output through before you post it.

## Developing

```bash
git clone https://github.com/morre95/Omarchy-Qobuz.git
cd Omarchy-Qobuz
tests/run.sh --quick   # syntax, lint and unit tests
tests/run.sh           # also the scenarios; about ten seconds
tests/run.sh --native  # also the Rust workspace and real audio playback tests
```

The scenarios need `sway`, `grim` and `wtype` besides Omarchy, and the unit tests
need Node. ShellCheck is used if it is installed. They run in a session of their own
and can't change your desktop.

The optional [native player tests](docs/native-player.md#testing) need Cargo,
the ALSA development files, PipeWire's ALSA plugin, `pkg-config`, `flac`,
`metaflac`, `ffmpeg` and `parec`. The test workspace also builds the
optional TLS dependencies using a C toolchain and CMake.

To look at a change, run a command of your own in that session:

```bash
SESSION_THEME=gruvbox SESSION_SCALE=2 tests/integration/with-session.sh <script>
```

To try it for real, commit, then install from your checkout. If the plugin is
already installed, pull the commit into it and restart the shell, which keeps the
old code until then:

```bash
git -C ~/.config/omarchy/plugins/morre95.qobuz pull --ff-only "$PWD" HEAD
omarchy restart shell
```

## Guidelines

- Read [docs/architecture.md](docs/architecture.md) first.
- Use Omarchy's components, colours and sizes. No fixed colours or fonts.
- Put decisions in `plugin/lib` and test them there.
- Treat metadata as untrusted: plain text, no shell, no `eval`.
- Don't show anything the player doesn't actually report.
- New behaviour that acts on its own is off by default.
- Every new text goes in all files in `plugin/i18n`.
- Bash passes ShellCheck and quotes its variables.

Commits follow [Conventional Commits](https://www.conventionalcommits.org), one
logical change each. User-visible changes get a line in
[CHANGELOG.md](CHANGELOG.md).
