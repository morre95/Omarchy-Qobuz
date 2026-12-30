# Changelog

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and the project follows [Semantic Versioning](https://semver.org).

## [Unreleased]

### Added

- Cast local music to Chromecast Audio and Google TV from the library panel.
- Gapless playback and optional track or album volume normalization for local files.
- Show cached Qobuz artwork for playlists in the optional ZBQ tab.
- Optional Rust player for local FLAC, PCM WAV and MP3 files with a playback
  queue, MPRIS controls and an isolated audio test.
- Optional Rust network audio input with bounded range reads, access renewal
  and tests for interrupted transfers using a local FLAC fixture.
- Local music library in the Omarchy panel with album artwork, track and
  artist search, keyboard navigation and a live, editable playback queue.
- Bar widget for the Omarchy shell with the current track, and mouse actions for
  the panel, playback, next track and volume.
- Music panel with cover, seeking, playback controls, system volume and output
  selection, usable with mouse or keyboard.
- `omarchy-qobuz` command with JSON output, and a `doctor` that suggests fixes.
- Optional automations: pause on lock or when headphones disconnect, track
  notifications, a local listening history and hooks.
- Installer with dry run, backup and rollback, an updater and an uninstaller.
- Helper that downloads the ZBQ player and checks its checksum.
- English and Swedish.
