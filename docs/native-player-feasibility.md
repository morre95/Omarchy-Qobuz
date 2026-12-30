# Native Rust player feasibility

**Direct Qobuz subscription playback remains unverified.** The Rust engine
can read a seekable FLAC stream and drive the Omarchy panel independently.
The [optional network input](native-player.md#network-audio) has no Qobuz
sign-in, playback authorisation or usage reporting. A playlist ID from
the local ZBQ snapshot only identifies a playlist. It grants no audio access.

The project still needs a provider integration approved for this Linux player.
Ask Qobuz about the supported interface and permitted distribution model
before deciding how the player will obtain audio. Keep the existing desktop
configuration until a full track plays through that interface.

## What we verified

The [Rust probe](../tests/native/src/main.rs) passes a loopback-only test
provider to the [engine's range reader](../player/src/network.rs). It decodes FLAC
with [Rodio](https://docs.rs/rodio/0.23.0/rodio/) and Symphonia, and outputs
through the system's ALSA to PipeWire route. It advertises a separate
[MPRIS player](https://specifications.freedesktop.org/mpris/latest/Player_Interface.html)
originally named `NativeProbe`, now `OmarchyQobuz`. The plugin supports selecting it through
[`player.name`](configuration.md#player). The panel stays in QML. Python
generates the fixture, serves it on loopback and measures the virtual output.

On Omarchy 4.6.3 with Rust 1.100.1, the [isolated scenario](../tests/native/scenario.sh)
ran against the real shell and a virtual PipeWire sink. The [test server](../tests/native/probe.py)
held back the second half of a 12-second stereo FLAC generated from 24-bit,
96 kHz samples. No Qobuz account, credentials or music were used.

| Action | Observation |
| --- | --- |
| Select the probe and open the panel | The plugin reported the test title, 12-second duration and seek support. |
| Start from the CLI | The sink monitor measured 440 Hz after requesting just the first 256 KiB of a larger fixture. |
| Press Space in the panel | The plugin reported paused and the monitor measured silence. |
| Seek to 9 seconds while paused, then resume | The server received byte-range requests and returned HTTP 206. The monitor measured 880 Hz. |
| Expire access during a seek | The fixture rejected the initial URL. One fresh grant and a retry after an interrupted transfer delivered the expected 880 Hz signal. |
| Return an error, a redirect or a stalled response | The engine rejected the source without printing the test URL. The stalled request timed out. |
| Reach the end | The process exited successfully and the plugin detected its disappearance. |

The default application stream ran at 48 kHz. Requesting the source rate
opened a 96 kHz application stream, while the virtual sink still reported
48 kHz. We changed no PipeWire or DAC settings. A matching application rate
alone cannot establish bit-perfect playback.

### Reproduce the experiment

Use the [integration test prerequisites](../CONTRIBUTING.md#developing),
Rust and Cargo, ALSA development files, PipeWire's ALSA plugin, `pkg-config`,
`flac`, `ffmpeg` and `parec`. From the repository root, with Cargo's default target
directory, run

```bash
cargo build --workspace --locked
tests/integration/with-session.sh bash tests/native/scenario.sh
```

The experiment is included in `tests/run.sh --native`. The probe accepts
only a local test port. The test server simulates HTTP access changes,
range errors and stalls. Live Qobuz authorisation, TLS against a real
provider and physical DACs remain unverified. A separate
[Cast and audio study](cast-and-playback.md) measures local gapless
transitions and loudness with synthetic fixtures.

## Qobuz subscription access

As of December 2026, we found no public SDK or self-service registration
that lets a new open-source Linux player stream full subscription tracks
directly. Ask Qobuz to confirm access and distribution terms before building
the streaming integration.
Qobuz lists `api@qobuz.com` for manufacturer integrations. The page does
not say whether independent software projects qualify. [Qobuz partnerships](https://www.qobuz.com/gb-en/page/annonceurs-partenariats)

**Linux integration has a precedent.** Qobuz describes Audirvana Studio as a
player available on Linux that integrates Qobuz streaming, including Hi-Res.
[Qobuz on Audirvana](https://www.qobuz.com/gb-en/magazine/story/2025/08/11/audirvana-studio-the-hi-res-playback-software-with-qobuz-integration/)
Qobuz describes SDK integrations for receivers in its [Connect partner
announcement](https://community.qobuz.com/press-en/qobuz-connect-celebrates-over-100-partners).
Its [Connect support page](https://help.qobuz.com/en/articles/313603-can-qobuz-connect-be-used-via-a-third-party-app)
limits controller support to Qobuz apps. A receiver selected from a phone
would still require a supported receiver integration. It would leave the
Omarchy panel without independent control of catalogue playback.

**Subscriber and developer access are separate questions.** The Swedish
subscription terms cover personal listening and list Qobuz's own desktop
access options. [Qobuz terms, sections 3–4](https://www.qobuz.com/se-en/legal/terms)
The published API terms date from 2011. They require credentials issued by
Qobuz, prohibit sharing them and allow Qobuz to limit which content an app can
access. [Qobuz API terms, pages 1–2](https://static.qobuz.com/apps/api/QobuzAPI-TermsofUse.pdf#page=2)
Qobuz welcomed dedicated third-party apps in 2014. We could not verify that
the same policy applies today. [Qobuz app guidelines](https://static.qobuz.com/apps/api/Qobuz-AppsGuidelines-V1.0.pdf#page=5)

**What happened to QBZ.** In September 2026 the maintainer of QBZ
reported closing its repositories and distribution channels at Qobuz's request.
The statement concerns QBZ specifically. [QBZ maintainer's account](https://github.com/vicrodh/qbz#what-happens-to-qbz)

### Draft inquiry for Qobuz

**Subject** — Native Linux playback for an open-source Qobuz client

Hello Qobuz partnerships team,

I'm working on Omarchy-Qobuz, an open-source Linux desktop project with a
native Rust audio engine. I'd like subscribers to browse their Qobuz libraries
and play full tracks directly in the app. Could you help me identify the
right integration programme for an independent developer?

1. Can an independent project publish source and Linux packages for a Rust
   client that plays full subscription tracks locally, without another player,
   a browser or a WebView? Can users build working copies from source?
2. Which current agreement, API or SDK and sign-in flow support this? Can the
   client run without embedding shared credentials or a proprietary runtime?
3. Does the interface supply authorised audio ranges, decoded PCM, or a
   playback runtime with its own audio output? We have tested local FLAC
   range playback and seek recovery in our Rust engine.
4. Which formats, buffering rules, playback reports and certification checks
   apply? Can Qobuz provide test access and test media to verify playback
   and reporting before release?

Thank you for pointing me to the appropriate team or documentation.

### Decision after a reply

If Qobuz supports this distribution model, first verify sign-in, full-length
playback, a seek beyond the buffer, session renewal and required reporting
with approved test media. Confirm whether the integration supplies audio to
our decoder or requires its own playback runtime. Only then estimate the work
for search, queue management and library views. Keep ordinary controls on
MPRIS and keep account data inside the Rust process.

If only a browser, a separate app or an incompatible distribution agreement
is available, this would leave the standalone Qobuz goal unmet. The player
work would still apply to local files the user owns.
