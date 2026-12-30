"""Verify real PCM at the isolated sink, independently of the plugin's status."""

import array
import json
import math
import os
from pathlib import Path
import re
import socket
import subprocess
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer


def fixture():
    def signal(hz):
        second = bytearray()
        for i in range(96000):
            value = round(500000 * math.sin(math.tau * hz * i / 96000))
            second.extend(value.to_bytes(3, "little", signed=True) * 2)
        return second * 6

    path = Path(os.environ["QOBUZ_TEST_SESSION"]) / "probe.flac"
    pcm = signal(440) + signal(880)
    subprocess.run([
        "flac", "--silent", "--force-raw-format", "--sign=signed", "--endian=little",
        "--channels=2", "--bps=24", "--sample-rate=96000", "--seekpoint=1s",
        "--tag=ARTIST=Test Artist", "--tag=ALBUM=Test Album",
        f"--input-size={len(pcm)}", "-o", path, "-"
    ], input=pcm, check=True)
    return path.read_bytes()


class FixtureServer(BaseHTTPRequestHandler):
    # Only a synthetic audio fixture. Simulate an expired grant and an
    # interrupted transfer at the first seek beyond the buffered range.
    def log_message(self, fmt, *args):
        pass

    def do_GET(self):
        data = self.server.flac
        grant = re.fullmatch(r"/probe.flac\?grant=(\d+)", self.path)
        span = re.fullmatch(r"bytes=(\d+)-(\d+)", self.headers.get("Range", ""))
        if not grant or not span or self.headers.get("Accept-Encoding") != "identity":
            return self.send_error(400)
        start = int(span[1])
        end = min(len(data), int(span[2]) + 1)
        if start >= end or end - start > 256 * 1024:
            return self.send_error(416)
        self.server.requests.append((int(grant[1]), start))
        if self.server.mode == "stall":
            self.server.done.wait(10)
            return
        if self.server.mode == "redirect":
            self.send_response(302)
            self.send_header("Location", "/probe.flac?grant=999")
            self.end_headers()
            return
        if self.server.mode == "denied":
            return self.send_error(403)
        if self.server.mode == "unauthorized":
            return self.send_error(401)
        if self.server.mode == "ignored":
            self.send_response(200)
            self.end_headers()
            return
        if start:
            if self.headers.get("If-Range") != '"fixture-1"':
                return self.send_error(412)
            if grant[1] == "0":
                return self.send_error(401)
            if grant[1] != "1":
                return self.send_error(403)
        self.send_response(206)
        claimed_start = start + 1 if self.server.mode == "misaligned" else start
        self.send_header("Content-Range", f"bytes {claimed_start}-{end-1}/{len(data)}")
        self.send_header("Content-Length", str(end - start))
        self.send_header("Content-Type", "audio/flac")
        self.send_header("ETag", '"fixture-1"')
        self.end_headers()
        if self.server.mode == "truncated":
            self.wfile.write(data[start:start + 64])
            return
        if start and not self.server.interrupted:
            self.server.interrupted = True
            self.wfile.write(data[start:start + 64])
            return
        self.wfile.write(data[start:end])


def run(*args):
    return subprocess.check_output(args, text=True, timeout=4).strip()


def expect_state(predicate):
    for _ in range(40):
        status = json.loads(run("omarchy-qobuz", "status", "--json"))
        if predicate(status):
            return status
        time.sleep(0.1)
    raise AssertionError(status)


def check_audio(expected_hz):
    # Let queued samples drain and skip the monitor's initial silent buffers.
    time.sleep(0.25)
    with subprocess.Popen([
        "parec", "--device=alsa_output.test_speakers.monitor", "--raw",
        "--rate=48000", "--channels=1", "--format=s16le", "--latency-msec=20"
    ], stdout=subprocess.PIPE) as monitor:
        monitor.stdout.read(9600)  # 100 ms of 48 kHz mono s16le
        pcm = array.array("h", monitor.stdout.read(48000))  # 500 ms
        monitor.terminate()
    assert len(pcm) == 24000
    peak = max(map(abs, pcm))
    hz = sum(a <= 0 < b for a, b in zip(pcm, pcm[1:])) * 2
    print(f"Virtual sink: {hz} Hz, peak {peak}", flush=True)
    if expected_hz:
        assert peak > 100 and abs(hz - expected_hz) <= 4
    else:
        assert peak < 5


def rejected_sources(server):
    for mode, attempts in [("denied", 1), ("unauthorized", 2), ("ignored", 1),
                           ("misaligned", 1), ("truncated", 2), ("redirect", 1), ("stall", 1)]:
        server.mode = mode
        server.requests.clear()
        probe = subprocess.run(["native-probe", str(server.server_port)], capture_output=True, timeout=8)
        assert probe.returncode == 1, (mode, probe.returncode)
        assert b"grant=" not in probe.stderr and b"http://" not in probe.stderr
        assert len(server.requests) == attempts, (mode, server.requests)
        if mode == "stall":
            assert b"timed out" in probe.stderr
    print("ok    denied, expired, malformed, truncated, redirected and stalled responses rejected", flush=True)


def exercise(server):
    server.mode = "play"
    server.requests.clear()
    server.interrupted = False
    with subprocess.Popen(["native-probe", str(server.server_port)]) as player:
        try:
            expect_state(lambda s: s["status"] == "paused" and s["capabilities"]["seek"]
                         and s["track"]["title"] == "FLAC probe" and s["track"]["duration"] == 12)
            run("omarchy-qobuz", "open")
            run("omarchy-qobuz", "play")
            expect_state(lambda s: s["status"] == "playing" and s["track"]["position"] > 0.1)
            check_audio(440)
            print(run("pactl", "list", "short", "sinks"), flush=True)
            assert server.requests == [(0, 0)], "Playback required the rest of the response"
            run("wtype", "o")  # A headless player has no window to raise.
            run("wtype", " ")  # Pause through the open panel.
            expect_state(lambda s: s["status"] == "paused")
            check_audio(0)
            assert server.requests == [(0, 0)], "Unexpected range request before seek"
            run("omarchy-qobuz", "seek", "9")
            expect_state(lambda s: s["status"] == "paused" and abs(s["track"]["position"] - 9) < 0.1)
            run("omarchy-qobuz", "play-pause")
            check_audio(880)
            assert server.interrupted
            _, position = server.requests[1]
            assert position > 0
            assert server.requests[1:4] == [(0, position), (1, position), (1, position)], server.requests
            assert all(grant == 1 for grant, _ in server.requests[2:])
            print("ok    renewed once and retried the interrupted range at the same offset", flush=True)
            result = player.wait(timeout=5)
            assert result == 0, f"Player exited with {result}"
            expect_state(lambda s: s["status"] == "not-running")
            run("omarchy-qobuz", "close")
        finally:
            if player.poll() is None:
                player.terminate()


def bus(method, *args):
    root = "org.mpris.MediaPlayer2"
    return run("busctl", "--user", "call", root + ".OmarchyQobuz",
               "/org/mpris/MediaPlayer2", root if method == "Quit" else root + ".Player",
               method, *args)


def local_files():
    folder = Path(os.environ["QOBUZ_TEST_SESSION"])
    flac = folder / "probe.flac"
    broken = folder / "broken.flac"
    broken.write_bytes(b"corrupt")
    wav = folder / "Second song.wav"
    mp3 = folder / "last.mp3"
    # Transcode the generated fixture, never a user's files.
    run("ffmpeg", "-v", "error", "-i", flac, "-t", "4", "-map_metadata", "-1",
        "-ar", "44100", "-ac", "1", wav)
    run("ffmpeg", "-v", "error", "-ss", "7", "-i", flac, "-t", "4",
        "-metadata", "title=Third track", "-ar", "48000", mp3)
    program = "omarchy-qobuz-player"
    invalid = subprocess.run([program, broken, folder], capture_output=True, timeout=4)
    assert invalid.returncode == 1 and b"no playable files" in invalid.stderr, invalid

    def track(title, status):
        return expect_state(lambda s: s["status"] == status and s["track"]
                            and s["track"]["title"] == title)

    with subprocess.Popen([program, "--paused", folder / "missing", flac, broken, wav, mp3]) as player:
        try:
            initial = track("probe", "paused")
            assert initial["track"]["artist"] == "Test Artist"
            assert initial["track"]["album"] == "Test Album"
            assert initial["capabilities"] == {"seek": True, "previous": False, "next": True}
            duplicate = subprocess.run([program, "--paused", wav], capture_output=True, timeout=3)
            assert duplicate.returncode == 1 and b"already running" in duplicate.stderr, duplicate
            run("omarchy-qobuz", "next")
            track("Second song", "paused")
            bus("SetPosition", "ox", "/OmarchyQobuz/track/1", "3000000")
            bus("Seek", "x", "1000000")
            expect_state(lambda s: s["track"]["position"] == 1)
            run("omarchy-qobuz", "seek", "4")
            expect_state(lambda s: s["status"] == "paused" and s["track"]["position"] == 4)
            run("omarchy-qobuz", "seek", "0")
            expect_state(lambda s: s["track"]["position"] == 0)
            check_audio(0)
            run("omarchy-qobuz", "previous")
            track("probe", "paused")
            for _ in range(3):
                bus("Play")
                bus("Pause")
            run("omarchy-qobuz", "seek", "11")
            expect_state(lambda s: s["status"] == "paused" and s["track"]["position"] == 11)
            run("omarchy-qobuz", "play")
            track("Second song", "playing")  # Natural advance after FLAC.
            check_audio(440)
            run("omarchy-qobuz", "next")
            last = track("Third track", "playing")
            assert not last["capabilities"]["next"] and last["capabilities"]["previous"]
            check_audio(880)
            bus("Stop")
            expect_state(lambda s: s["status"] == "stopped" and s["track"] is None)
            run("omarchy-qobuz", "play")
            track("Third track", "playing")
            run("omarchy-qobuz", "seek", "3")
            expect_state(lambda s: s["status"] == "stopped")
            run("omarchy-qobuz", "play")
            track("probe", "playing")
            bus("Quit")
            result = player.wait(timeout=4)
            assert result == 0
            expect_state(lambda s: s["status"] == "not-running")
            print("ok    files, tags, queue, controls, natural advance and replay")
        finally:
            if player.poll() is None:
                player.terminate()


def library_panel():
    folder = Path(os.environ["QOBUZ_TEST_SESSION"])
    root = Path.home() / "Music"
    record = root / "One album"
    record.mkdir(parents=True)
    (root / "loop").symlink_to(root)
    (root / "broken.flac").write_bytes(b"corrupt")
    # Give the first track the alphabetically last name. Opening the album
    # should follow the tags, not the file or title order.
    for number, name in enumerate(["Över havet", "Drift"], 1):
        run("ffmpeg", "-v", "error", "-i", folder / "probe.flac", "-c", "copy",
            "-metadata", f"track={number}/2", "-metadata", f"title={name}",
            "-metadata", "date=2026", record / f"{name}.FLAC")
    run("ffmpeg", "-v", "error", "-f", "lavfi", "-i", "color=size=48x48",
        "-frames:v", "1", record / "cover.png")
    path = Path(os.environ["XDG_RUNTIME_DIR"]) / "omarchy-qobuz-player.sock"

    with subprocess.Popen(["omarchy-qobuz-player", "--library"]) as player:
        try:
            expect_state(lambda s: s["status"] == "stopped")
            assert path.stat().st_mode & 0o777 == 0o600
            with socket.socket(socket.AF_UNIX) as monitor:
                monitor.settimeout(4)
                monitor.connect(str(path))
                stream = monitor.makefile("rb")

                def send(**msg):
                    monitor.sendall(json.dumps(msg).encode() + b"\n")

                def receive(key):
                    while True:
                        message = json.loads(stream.readline())
                        if key in message:
                            return message
                        assert "error" not in message, message

                def snapshot(items, current):
                    state = receive("items")
                    assert state["items"] == items and state["current"] == current, state
                    return state["rev"]

                data = receive("songs")
                assert data["browse"] and data["skipped"] == 1, data
                songs = sorted(data["songs"], key=lambda song: song["number"])
                assert [s["number"] for s in songs] == [1, 2]
                assert songs[0]["year"] == "2026"
                assert songs[0]["cover"] == (record / "cover.png").as_uri()
                first, second = [s["id"] for s in songs]
                run("omarchy-qobuz", "open")
                time.sleep(0.55)
                run("wtype", "-k", "Return", "-s", "150", "-k", "Return")
                expect_state(lambda s: s["status"] == "playing" and s["track"]
                             and s["track"]["title"] == "Över havet"
                             and s["track"]["artUrl"] == songs[0]["cover"])
                state = receive("items")
                while not state["items"]:
                    state = receive("items")
                assert state["items"] == [first, second] and state["current"] == 0, state
                run("wtype", " ")
                expect_state(lambda s: s["status"] == "paused")
                bus("Seek", "x", "2000000")
                pos = expect_state(lambda s: s["track"]["position"] >= 2)["track"]["position"]
                run("wtype", "-k", "slash", "-s", "100", "drif", "-k", "Return", "-s", "100", "a")
                rev = snapshot([first, second, second], 0)
                run("wtype", "q", "-s", "150", "-M", "ctrl", "-k", "Down", "-m", "ctrl")
                updated = snapshot([second, first, second], 1)
                assert updated > rev
                send(op="remove", index=0, rev=rev)
                assert receive("error")["error"]
                send(op="append", ids=[str(folder / "probe.flac")])
                assert receive("error")["error"]
                run("wtype", "-k", "Up", "-k", "Delete")
                snapshot([first, second], 0)
                expect_state(lambda s: s["status"] == "paused" and s["track"]["position"] == pos)
                run("wtype", "-k", "Delete")
                snapshot([second], 0)
                expect_state(lambda s: s["status"] == "paused" and s["track"]["title"] == "Drift")
                (root / "Added.wav").write_bytes((folder / "Second song.wav").read_bytes())
                embedded = root / "Art.flac"
                embedded.write_bytes((folder / "probe.flac").read_bytes())
                run("metaflac", "--import-picture-from=" + str(record / "cover.png"), embedded)
                run("wtype", "r")
                refreshed = receive("songs")["songs"]
                assert len(refreshed) == 4
                cover = next(t["cover"] for t in refreshed if t["title"] == "Art")
                cache = Path.home() / ".cache/omarchy-qobuz/covers"
                assert cover.startswith(cache.as_uri() + "/"), cover
                assert (cache / cover.split("/")[-1]).read_bytes() == (record / "cover.png").read_bytes()
                run("wtype", "-k", "Return")
                rev = snapshot([second], 0)
                expect_state(lambda s: s["status"] == "playing")
                send(op="clear", rev=rev)
                snapshot([], None)
                expect_state(lambda s: s["status"] == "stopped")
                def sound(gapless, mode):
                    return expect_state(lambda s: s["library"]["sound"] == {
                        "gapless": gapless, "normalization": mode})

                sound(True, "off")
                run("wtype", "g")
                sound(False, "off")
                run("wtype", "v")
                sound(False, "track")
                run("wtype", "v")
                sound(False, "album")
                run("wtype", "v")
                sound(False, "off")
                run("wtype", "g")
                sound(True, "off")
                run("omarchy-qobuz", "close")
                stream.close()
            bus("Quit")
            assert player.wait(timeout=4) == 0
            assert not path.exists()
            print("ok    library, art, search, album playback, queue edits and rescan")
        finally:
            if player.poll() is None:
                player.terminate()


if __name__ == "__main__":
    with ThreadingHTTPServer(("127.0.0.1", 0), FixtureServer) as server:
        server.flac = fixture()
        server.requests = []
        server.done = threading.Event()
        threading.Thread(target=server.serve_forever, daemon=True).start()
        try:
            exercise(server)
            rejected_sources(server)
        finally:
            server.done.set()
            server.shutdown()
    local_files()
    library_panel()
