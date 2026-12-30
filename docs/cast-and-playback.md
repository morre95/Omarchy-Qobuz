# Google Cast, gapless playback and loudness

The [local player](native-player.md#gapless-playback-and-normalization) now
keeps a single output open across tracks and can apply
per-track gain in Rust. The [experiment](../player/examples/audio_study.rs)
checks both on synthetic audio. The [Cast sender](../player/src/cast/mod.rs) now
supports local files. The read-only discovery probe reached Chromecast
Audio and SHIELD Android TV. Actual audio on both receivers still needs
a listening test.

| Audio source and output | What the player can do | What still needs work |
| --- | --- | --- |
| Local files through Rust | Decode, buffer and adjust samples in the editable queue | Verify on physical DACs |
| Local files on Google Cast | Discover receivers, send local tracks, edit the queue and control playback | Verify format support and transitions on the physical receivers |
| Qobuz opened in ZBQ | Follow playback through MPRIS | ZBQ and the official player control audio processing and transitions |
| Direct Qobuz playback on Cast | Identify a playlist | Obtain a supported receiver playback method from Qobuz |

## What ZBQ tells us

Static inspection of the Linux ZBQ 0.1.2 executable with REA MCP found
references to Chromecast discovery, a Cast worker, a media server with byte
ranges, DLNA transport, successor preparation, ReplayGain, an EBU R128
analyzer and a loudness cache. The settings describe gapless playback for
matching formats, an adjustable loudness target and a clipping guard.
These strings identify components. They do not prove which paths run for
each provider. No ZBQ code or databases are needed by the experiment.

[ZBQ's documented Qobuz limitations](https://github.com/matthewprince/zbq#qobuz-in-zbq)
exclude casting subscription tracks. The current playlist link opens ZBQ.
Neither the playlist ID nor the MPRIS metadata supplies playable media for
a receiver. Ask Qobuz specifically about Cast sender and receiver support,
preloading, playback reporting and allowed audio processing. Even a catalog
API grant would leave those questions open. Qobuz also restricts
[Qobuz Connect control to its own apps](https://help.qobuz.com/en/articles/313603-can-qobuz-connect-be-used-via-a-third-party-app).

## Google Cast implementation

The [library chooser](../plugin/components/LibraryPanel.qml) sends
`{"op":"discover"}` through the private Unix socket. The worker uses
[Avahi](https://github.com/avahi/avahi) to resolve up to 16 distinct
`_googlecast._tcp.local` receivers with private IPv4 addresses on port 8009.
Each status probe opens a TLS control connection. The chooser receives
names, models, availability and opaque IDs. A selection sends
`{"op":"cast","id":"<receiver-id>"}`. The empty ID disconnects.

The [Linux sender](../player/src/cast/wire.rs) uses Cast v2 with
length-prefixed Protobuf envelopes. Device trust starts at discovery on
the local network. The TLS certificate for each selection is pinned to
the probe, with rustls verifying the handshake signatures. Discovery
does not authenticate a device through Google. Use a trusted network.
The [session](../player/src/cast/session.rs) checks receiver status and
refuses to take over another active app or an occupied media session.
It launches the [Default Media Receiver](https://developers.google.com/cast/docs/overview)
on playback if needed. Controls target the confirmed media session.
Only a natural end advances the queue.

The [HTTP server](../player/src/cast/http.rs) listens on the interface
address used for the TLS connection, TCP 27638, during playback. Each
track gets a random single-file URL limited to the selected receiver IP.
The server handles HEAD, GET, OPTIONS and single byte ranges. Track
replacement and disconnect revoke the URL and cancel its transfers.
The media is unencrypted on the LAN. Keep incoming firewall rules scoped
to each receiver address. The player itself never changes firewall rules.

### What to test

* `cargo test --locked -p omarchy-qobuz-player --lib cast::` exercises
  local discovery parsing, TLS pinning, a simulated receiver, controller
  commands, byte ranges, stale URLs and shutdown on loopback.
* `cargo test --locked -p omarchy-qobuz-player --lib cast::probe_receivers -- --ignored --nocapture`
  explicitly tests discovery on a real LAN. This only asks for status.
* To check byte-for-byte transfer and peer filtering, set `CAST_TEST_FLAC`
  to the path of a short local FLAC fixture under 16 MiB and run
  `cargo test --locked -p omarchy-qobuz-player --lib cast::http::tests::transfer_flac -- --ignored`.
  This test serves the file only on loopback.
* Test one receiver at a time at low volume. Choose a local test album,
  pause, seek and advance, then test automatic advance and disconnect.
  Verify that desktop speakers stay silent after disconnect. If discovery
  works but playback fails, check firewall rules, client isolation and
  [receiver format support](https://developers.google.com/cast/docs/media).

## Local playback measurements

Before gapless support, the original output waited 100 ms after the player
empties. The engine then opened the next decoder
and output. The installed release produced 61–136 ms of internal quiet in
the first virtual-sink run. Timing depends on device buffering and scheduling.
The table below compares the debug builds in a separate run.

| Synthetic stereo input | Original player | Experiment |
| --- | --- | --- |
| Three 48 kHz FLAC files | 147 ms, 147 ms | No silence ≥1 ms |
| Three 48 kHz MP3 files with delay and padding metadata | 179 ms, 179 ms | No silence ≥1 ms |
| 48 kHz WAV to 44.1 kHz FLAC | 94 ms | No silence ≥1 ms at 48 kHz output |
| Two FLAC files with precomputed gains | −23.05 and −6.85 LUFS | −13.95 and −13.95 LUFS |
| Gain tags of −6 dB and +12 dB with a declared peak of 0.8 on the last track | Both unchanged | −6.00 dB and +1.94 dB |

The experiment opens Rodio once and appends short decoded buffers.
Symphonia's gapless option lets the MP3 decoder trim encoder delay and
padding. Each fixture yielded exactly one second of decoded frames.
The monitor looks for runs of at least 48 samples below 30 counts in
16-bit mono at 48 kHz between audible tones. This cannot rule out smaller
discontinuities, clicks or resampling. The mixed-rate case keeps the
output at 48 kHz. A physical DAC switching rates may behave differently.

The [test harness](../tests/native/measure_transitions.py) uses
[FFmpeg loudnorm](https://ffmpeg.org/ffmpeg-all.html#loudnorm) to measure
the calibration pair, writes the required gain for a −14 LUFS target in
the test tags, and remeasures the middle of each output tone. The example
uses the tags directly and limits gain by the larger of measured sample
peak and declared peak. It does not analyze LUFS in Rust or measure true
peaks. The deliberate peak of 0.8 exercises the gain ceiling.

### Original integration plan

* **Gapless first.** Retain the output for compatible tracks. Prepare one
  successor on a worker with a bounded PCM buffer. Keep the 100 ms drain
  only for a final stop or a required output change. Enable gapless format
  options in [the decoder](../player/src/decode.rs). Never trim intentional
  silence or crossfade album tracks. Publish the new queue position, MPRIS
  generation and listening history when the first new frame is consumed.
  Invalidate stale lookahead on seek, skip, stop or queue revision. Test
  duplicates, short tracks, a deleted successor, edits while paused and
  format changes. Keep network sources out until prefetch is supported.
* **Optional normalization.** Keep off by default. Use track gain for
  mixed queues and album gain to preserve relative dynamics within albums.
  Honor the reference level of actual tags before adjusting the target.
  For untagged files, analyze in the background with
  [ebur128](https://docs.rs/ebur128/latest/ebur128/struct.EbuR128.html).
  Cache integrated LUFS and true peak by file identity and revision. Apply
  a fixed gain before user volume, capped by peak headroom. Keep the gain
  fixed during a play and leave unknown tracks unchanged until analyzed.
  Disable gain processing in any bit-perfect mode.

### Reproduce locally

Use the [native test prerequisites](native-player-feasibility.md#what-we-verified).
The experiment runs separately from the interactive player tests and uses
an isolated session with a virtual sink. No account or receiver is needed.

```bash
cargo build --locked -p omarchy-qobuz-player --bin omarchy-qobuz-player --example audio_study
tests/integration/with-session.sh timeout 65s python3 tests/native/measure_transitions.py --prototype
```
