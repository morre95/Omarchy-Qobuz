"""Measure synthetic queue transitions at an isolated PipeWire monitor."""

import array
import itertools
import json
import math
import os
from pathlib import Path
import socket
import statistics
import sys
import subprocess
import time


RATE = 48000


def loudness(pcm):
    report = subprocess.run(["ffmpeg", "-hide_banner", "-nostats", "-f", "s16le", "-ar",
                             str(RATE), "-ac", "2", "-i", "pipe:0", "-af",
                             "loudnorm=I=-14:TP=-1:print_format=json", "-f", "null", "-"],
                            input=pcm.tobytes(), stderr=subprocess.PIPE, check=True)
    data = report.stderr.decode()
    return float(json.loads(data[data.rindex("{"):data.rindex("}") + 1])["input_i"])


def fixture(directory, ext, hz, gain, peak, rate=RATE, amplitude=8000):
    # No leading or trailing silence. Each tone has an exact number of cycles.
    path = directory / f"{hz}-{rate}-{amplitude}.{ext}"
    pcm = array.array("h", (round(amplitude * math.sin(math.tau * hz * i / rate))
                            for i in range(rate) for _ in range(2)))
    if gain is None:
        gain = -14.0 - loudness(pcm)
    subprocess.run(["ffmpeg", "-v", "error", "-f", "s16le", "-ar", str(rate), "-ac", "2",
                    "-i", "pipe:0", "-metadata", f"REPLAYGAIN_TRACK_GAIN={gain} dB",
                    "-metadata", f"REPLAYGAIN_TRACK_PEAK={peak}", "-y", path],
                   input=pcm.tobytes(), check=True)
    return path


def measure(binary, tracks, *, check=False, calibrated=False):
    with subprocess.Popen(["parec", "--device=alsa_output.test_speakers.monitor", "--raw",
                           "--rate=48000", "--channels=1", "--format=s16le", "--latency-msec=20"],
                          stdout=subprocess.PIPE) as monitor:
        try:
            time.sleep(0.2)
            with subprocess.Popen([binary, "--exit-after-queue", *tracks], stderr=subprocess.PIPE) as player:
                try:
                    samples = array.array("h", monitor.stdout.read(RATE * 2 * (len(tracks) + 1)))
                    status = player.wait(timeout=3)
                    log = player.stderr.read().decode()
                    assert status == 0, log
                finally:
                    if player.poll() is None:
                        player.terminate()
        finally:
            monitor.terminate()
    assess(samples, tracks, log, check=check, calibrated=calibrated)


def assess(samples, tracks, log, *, check, calibrated, album=False):
    # Find tones by their rate of positive zero crossings, and silence by level.
    blocks = [samples[i:i+480] for i in range(0, len(samples)-479, 480)]
    active = [i for i, block in enumerate(blocks) if max(map(abs, block)) > 500]
    assert active, "No audio at the monitor"
    signals = []
    for i in active:
        hz = sum(a <= 0 < b for a, b in zip(blocks[i], blocks[i][1:])) * 100
        signals.append(min((500, 1000, 1500), key=lambda x: abs(x-hz)))
    for hz in (500, 1000, 1500)[:len(tracks)]:
        assert signals.count(hz) >= 70, (hz, signals)
    peaks = [statistics.median(max(map(abs, blocks[i])) for i, f in zip(active, signals) if f == hz)
             for hz in (500, 1000, 1500)[:len(tracks)]]
    first = next(i for i, v in enumerate(samples) if abs(v) > 500)
    last = len(samples) - next(i for i, v in enumerate(reversed(samples)) if abs(v) > 500)
    quiet = [sum(1 for _ in run) for silent, run in
             itertools.groupby(samples[first:last], key=lambda v: abs(v) < 30) if silent]
    gaps = [round(n * 1000 / RATE, 2) for n in quiet if n >= RATE // 1000]
    gains = [round(20 * math.log10(value / peaks[0]), 2) for value in peaks]
    print(f"{[p.suffix for p in tracks]}  internal silence >= 1 ms: {gaps} ms, "
          f"peaks: {peaks}, relative dB: {gains}, output opens: {log.count('Application stream')}", flush=True)
    assert not gaps and log.count("Application stream") == 1, log
    if check:
        if len(tracks) == 3:
            assert abs(gains[1] + 6) < 0.1 and abs(gains[2] - 1.94) < 0.1, gains
    if calibrated:
        # Measure the middle of each steady tone. Recreate stereo from the
        # monitor's mono mix of identical channels for the same LUFS reference.
        levels = []
        for hz in (500, 1000):
            indices = [i for i, f in zip(active, signals) if f == hz]
            middle = indices[len(indices) // 2] * 480
            stereo = array.array("h", (s for s in samples[middle-16800:middle+16800] for _ in range(2)))
            levels.append(loudness(stereo))
        print(f"Measured levels in LUFS: {levels}", flush=True)
        if check:
            if album:
                assert abs(gains[1] - 15.56) < 0.1 and peaks[0] != 2500, peaks
            else:
                assert all(abs(v + 14.0) < 0.3 for v in levels), levels


def library(binary, directory):
    # No tags. The real library must measure both tracks in the background.
    root = directory / "untagged"
    root.mkdir()
    tracks = []
    for hz, amplitude in ((500, 2500), (1000, 15000)):
        path = fixture(root, "flac", hz, 0, 0.8, amplitude=amplitude)
        subprocess.run(["metaflac", "--remove-all-tags", path], check=True)
        tracks.append(path)

    with subprocess.Popen([binary, "--library", root], stderr=subprocess.PIPE) as player:
        try:
            path = Path(os.environ["XDG_RUNTIME_DIR"]) / "omarchy-qobuz-player.sock"
            with socket.socket(socket.AF_UNIX) as client:
                client.settimeout(6)
                for _ in range(100):
                    if path.exists():
                        break
                    time.sleep(0.02)
                client.connect(str(path))
                stream = client.makefile("rb")

                def send(**data):
                    client.sendall(json.dumps(data).encode() + b"\n")

                def read_until(predicate):
                    while line := stream.readline():
                        msg = json.loads(line)
                        assert "error" not in msg, msg
                        if predicate(msg):
                            return msg
                    raise AssertionError("player disconnected")

                songs = read_until(lambda m: "songs" in m)["songs"]
                ids = [row["id"] for row in sorted(songs, key=lambda row: row["title"], reverse=True)]
                assert len(ids) == 2, ids
                for mode in ("track", "album"):
                    send(op="sound", gapless=True, normalization=mode)
                    read_until(lambda m: m.get("sound", {}).get("normalization") == mode
                               and not m["analyzing"])
                    with subprocess.Popen(["parec", "--device=alsa_output.test_speakers.monitor", "--raw",
                                           "--rate=48000", "--channels=1", "--format=s16le", "--latency-msec=20"],
                                          stdout=subprocess.PIPE) as monitor:
                        try:
                            time.sleep(0.2)
                            # The second pass removes a duplicate while it is
                            # already prefetched. Its audio must never be heard.
                            queue = [ids[0], *ids] if mode == "album" else ids
                            send(op="replace", ids=queue, start=0)
                            if mode == "album":
                                first = read_until(lambda m: m.get("items") == queue)
                                assert first["current"] == 0
                                time.sleep(0.25)
                                send(op="remove", index=1, rev=first["rev"])
                            samples = array.array("h", monitor.stdout.read(RATE * 2 * 3))
                        finally:
                            monitor.terminate()
                    for index in (0, 1, None):
                        state = read_until(lambda m: "items" in m)
                        assert state["current"] == index and state["items"] == ids, state
                    print("Untagged", mode, flush=True)
                    log = player.stderr.readline().decode()
                    assess(samples, tracks, log, check=True, calibrated=True, album=mode == "album")
                stream.close()
        finally:
            player.terminate()


def main():
    directory = Path(os.environ["QOBUZ_TEST_SESSION"])
    target = Path(__file__).resolve().parents[2] / "target" / ("release" if "--release" in sys.argv else "debug")
    cases = []
    for ext in ("flac", "mp3"):
        # Deliberately conservative peak tag on the last tone caps +12 dB at +1.94.
        cases.append([fixture(directory, ext, 500, 0, 0.245),
                      fixture(directory, ext, 1000, -6.0, 0.245),
                      fixture(directory, ext, 1500, 12.0, 0.8)])
    cases.append([fixture(directory, "wav", 500, 0, 0.245),
                  fixture(directory, "flac", 1000, 0, 0.245, 44100)])
    calibrated = [fixture(directory, "flac", 500, None, 0.1, amplitude=2500),
                  fixture(directory, "flac", 1000, None, 0.5, amplitude=15000)]
    runs = [(target / "omarchy-qobuz-player", False)]
    if "--prototype" in sys.argv:
        runs.append((target / "examples/audio_study", True))
    for binary, check in runs:
        print(binary.name, flush=True)
        for tracks in cases:
            measure(binary, tracks, check=check)
        measure(binary, calibrated, check=check, calibrated=True)
    library(target / "omarchy-qobuz-player", directory)
    settings = Path.home() / ".local/state/omarchy-qobuz/playback.json"
    assert json.loads(settings.read_text()) == {"gapless": True, "normalization": "album"}


if __name__ == "__main__":
    main()
