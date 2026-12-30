"""Only the selected local ZBQ playlist snapshot may be used."""

import json
import os
from pathlib import Path
import sqlite3
import subprocess
import sys
import tempfile
import unittest

SCRIPT = Path(__file__).parents[2] / "plugin/scripts/zbq_playlists.py"
sys.path.insert(0, str(SCRIPT.parent))
from daily_mixes import feedback, snapshot


class PlaylistTest(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.data = Path(directory.name)
        self.cache = self.data / "cache with spaces"
        self.base = self.data / "zbq"
        self.profile = self.base / "users/123"
        self.profile.mkdir(parents=True)
        self.selector = self.base / "last_user_id"
        self.selector.write_text("123\n")
        self.database = self.profile / "library.db"

    def read(self):
        return json.loads(subprocess.check_output(
            ["python3", SCRIPT], env={**os.environ, "XDG_DATA_HOME": str(self.data),
                                    "XDG_CACHE_HOME": str(self.cache)}
        ))

    def artwork_fixture(self):
        with sqlite3.connect(self.database) as db:
            db.execute("CREATE TABLE qobuz_playlist_snapshot(qobuz_playlist_id, name, track_count, is_owned, inactive)")
            db.executemany("INSERT INTO qobuz_playlist_snapshot VALUES(?, 'List', 4, 1, 0)", [(1,), (2,), (3,)])
        images = self.cache / "zbq/images"
        images.mkdir(parents=True)
        urls = [f"https://static.qobuz.com/images/covers/zz/aa/{n}_300.jpg" for n in range(5)]
        urls[0] = "https://static.qobuz.com/images/playlists/1_square.jpg"
        files = [images / (str(n) * 32 + ".img") for n in range(5)]
        with sqlite3.connect(images / "image_cache.db") as db:
            db.execute("CREATE TABLE cached_images(hash, url)")
            for path, url in zip(files, urls):
                path.write_bytes(b"\xff\xd8\xff")
                db.execute("INSERT INTO cached_images VALUES(?,?)", (path.stem, url))
        with sqlite3.connect(self.base / "playlist_play_history.db") as db:
            db.execute("CREATE TABLE playlist_meta(playlist_id TEXT, artwork_url, covers, own_image, source)")
            db.executemany("INSERT INTO playlist_meta VALUES(?,?,?,?,?)", [
                ("1", urls[0], json.dumps(urls[1:]), 1, "qobuz"),
                ("2", "", json.dumps([urls[2], urls[1], urls[3], urls[4]]), 0, "qobuz"),
                ("3", urls[0], "[]", 1, "other"),
                ("9", urls[0], "[]", 1, "qobuz")])
        return files

    def test_artwork_is_local_ordered_and_scoped_to_active_qobuz_ids(self):
        files = self.artwork_fixture()
        rows = {item["id"]: item.get("covers") for item in self.read()}
        self.assertEqual(rows, {"1": [files[0].as_uri()],
                                "2": [files[i].as_uri() for i in (2, 1, 3, 4)], "3": None})

    def test_bad_cache_entries_do_not_escape_or_hide_playlists(self):
        files = self.artwork_fixture()
        files[1].unlink()
        files[1].symlink_to(files[0])
        files[2].write_text("<svg/>")
        files[3].unlink()
        with sqlite3.connect(files[0].parent / "image_cache.db") as db:
            db.execute("UPDATE cached_images SET hash = '../outside' WHERE hash = ?", (files[4].stem,))
        with sqlite3.connect(self.base / "playlist_play_history.db") as db:
            db.execute("UPDATE playlist_meta SET covers = 'invalid', artwork_url = 'file:///tmp/x' WHERE playlist_id='1'")
        rows = self.read()
        self.assertEqual(len(rows), 3)
        self.assertFalse(any("covers" in row for row in rows))

    def test_saved_thumbnails_survive_a_missing_or_broken_zbq_cache(self):
        files = self.artwork_fixture()
        saved = self.cache / "omarchy-qobuz/playlist-covers/1"
        saved.mkdir(parents=True)
        for n in (1, 2, 5):
            (saved / f"{n}.jpg").write_bytes(b"\xff\xd8\xff")
        (saved / "3.jpg").symlink_to(files[0])
        def covers():
            return next(row["covers"] for row in self.read() if row["id"] == "1")
        self.assertEqual(covers(), [files[0].as_uri()])
        (files[0].parent / "image_cache.db").write_bytes(b"corrupt")
        self.assertEqual(covers(), [(saved / f"{n}.jpg").as_uri() for n in (1, 2)])
        (self.base / "playlist_play_history.db").unlink()
        self.assertEqual(len(covers()), 2)

    def test_only_active_playlist_headers(self):
        with sqlite3.connect(self.database) as db:
            db.execute("CREATE TABLE qobuz_playlist_snapshot(qobuz_playlist_id, name, track_count, is_owned, inactive)")
            db.executemany("INSERT INTO qobuz_playlist_snapshot VALUES(?,?,?,?,?)", [
                (8, "Sjö", 2, 1, 0), (3, "Shared", 6, 0, 0), (4, "Hidden", 1, 1, 1),
                ("-bad", "Bad", 1, 1, 0), (11, "", 3, 1, 0)])
        db.close()
        before = self.database.read_bytes()
        self.assertEqual(self.read(), [
            dict(id="8", title="Sjö", count=2, owned=True),
            dict(id="3", title="Shared", count=6, owned=False)])
        self.assertEqual(before, self.database.read_bytes())
        self.selector.write_text("124")
        self.assertEqual(self.read(), [])

    def test_does_not_create_or_repair_a_database(self):
        self.assertEqual(self.read(), [])
        self.assertFalse(self.database.exists())
        self.database.write_bytes(b"malformed")
        self.assertEqual(self.read(), [])
        self.assertEqual(self.database.read_bytes(), b"malformed")

    def test_mix_input_ignores_inactive_and_invalid_rows_and_keeps_first_position(self):
        with sqlite3.connect(self.database) as db:
            db.execute("CREATE TABLE qobuz_playlist_snapshot(qobuz_playlist_id, name, inactive)")
            db.executemany("INSERT INTO qobuz_playlist_snapshot VALUES(?,?,?)",
                           [(1, "Sjö", 0), (2, "Inactive", 1)])
            db.execute("CREATE TABLE qobuz_playlist_snapshot_tracks(qobuz_playlist_id, track_id, position)")
            db.executemany("INSERT INTO qobuz_playlist_snapshot_tracks VALUES(?,?,?)", [
                (1, 91, 4), (1, 91, 1), (2, 17, 0), (1, "invalid", 3), (1, 40, -1), (1, 0, 2)])
        db.close()
        before = self.database.read_bytes()
        self.assertEqual(snapshot(self.base), ({1: "Sjö"}, {1: {91: 2}}))
        self.assertEqual(before, self.database.read_bytes())
        self.selector.write_text("../123")
        self.assertEqual(snapshot(self.base), ({}, {}))

    def test_only_recent_plays_with_exact_qobuz_track_links_are_used(self):
        from datetime import datetime
        stamp = int(datetime(2026, 12, 30, 12).timestamp())
        self.assertEqual(feedback(self.database, "2026-12-30", {42}), ([], {}))
        self.assertFalse(self.database.exists())
        with sqlite3.connect(self.database) as db:
            db.execute("PRAGMA user_version=2")
            db.execute("""CREATE TABLE plays(id INTEGER PRIMARY KEY, track_url, started_at,
                        duration_ms, played_ms, skipped, title, artist)""")
            link = "https://open.qobuz.com/track/42"
            db.executemany("INSERT INTO plays VALUES(NULL,?,?,120000,?,?,?, 'Alva')", [
                (link, stamp - 100, 40000, 0, "Early"),
                (link + "?source=app", stamp, 120000, 0, "Latest"),
                (link, stamp - 5, 4000, 1, "Early"),
                (link, stamp - 95 * 86400, 120000, 0, "Old"),
                (link.replace("track", "album"), stamp, 120000, 0, "Album"),
                (link.replace("qobuz.com", "example.org"), stamp, 120000, 0, "Other"),
                (link + "1", stamp, 120000, 0, "Wrong ID"),
                ("", stamp, 120000, 0, "Local")])
        db.close()
        before = self.database.read_bytes()
        events, names = feedback(self.database, "2026-12-30", {42})
        self.assertEqual(events, [dict(id=42, age=0, kind=k) for k in ("complete", "skip", "play")])
        self.assertEqual(names, {42: dict(artist="Alva", trackTitle="Latest", plays=2, skips=1)})
        self.assertEqual(before, self.database.read_bytes())

    def test_import_only_fills_gaps_and_does_not_invent_play_counts(self):
        from datetime import datetime
        from history import connect
        from contextlib import closing

        stamp = int(datetime(2026, 12, 30, 12).timestamp())
        with closing(connect(self.database)) as db, db:
            db.execute("CREATE TABLE zbq_recent(position, track_id, title, artist, album, observed_at)")
            db.executemany("INSERT INTO zbq_recent VALUES(?,?,'Title','Artist','Album',?)",
                           [(1, 21, stamp), (2, 22, stamp), (3, 23, stamp), (4, 24, stamp)])
            for key, skipped in [(21, 0), (22, 1)]:
                db.execute("""INSERT INTO plays(started_at,artist,title,album,duration_ms,played_ms,track_url,skipped)
                              VALUES(?, 'New', ?, 'New', 100000, ?, ?, ?)""",
                           (stamp, str(key), 3000 if skipped else 45000, f"https://open.qobuz.com/track/{key}", skipped))
        events, names = feedback(self.database, "2026-12-30", {21, 22, 23})
        self.assertEqual(len(events), 3)
        self.assertEqual({e["id"]: e["kind"] for e in events}, {21: "play", 22: "skip", 23: "recent"})
        self.assertEqual(names[23], dict(trackTitle="Title", artist="Artist"))
        self.assertEqual(feedback(self.database, "2027-04-01", {23}), ([], {}))
