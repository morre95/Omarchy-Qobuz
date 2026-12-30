"""Tests for plugin/scripts/history.py, run as the plugin runs it."""

import json
import os
import sqlite3
import subprocess
import tempfile
import unittest
from pathlib import Path

SCRIPT = Path(__file__).parents[2] / "plugin/scripts/history.py"
PLAY = {
    "started_at": 1700000000,
    "artist": "Miles Davis",
    "title": "So What",
    "album": "Kind of Blue",
    "duration_ms": 545000,
    "played_ms": 540000,
    "track_url": "",
}


class HistoryTest(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.state = Path(directory.name)
        self.database = self.state / "omarchy-qobuz/history.db"

    def run_history(self, *arguments):
        return subprocess.run(
            ["/usr/bin/python3", SCRIPT, *arguments],
            env=os.environ | {"XDG_STATE_HOME": str(self.state)},
            capture_output=True,
            text=True,
            check=False,
        )

    def add(self, **changes):
        return self.run_history("add", json.dumps(PLAY | changes))

    def plays(self, *arguments):
        return json.loads(self.run_history("list", "--json", *arguments).stdout)

    def test_stores_a_play(self):
        self.assertEqual(self.add().returncode, 0)
        self.assertEqual(self.plays(), [PLAY])

    def test_skips_are_separate_and_require_a_boolean(self):
        self.assertEqual(self.add(skipped=True).returncode, 0)
        self.assertEqual(self.plays(), [])
        self.assertEqual(self.plays("--skips"), [PLAY])
        self.assertNotEqual(self.add(skipped="yes").returncode, 0)

    def test_upgrades_a_version_one_database_without_losing_plays(self):
        self.add()
        with sqlite3.connect(self.database) as db:
            db.execute("ALTER TABLE plays DROP COLUMN skipped")
            db.execute("PRAGMA user_version=1")
        db.close()
        self.assertEqual(self.add(title="Next", skipped=True).returncode, 0)
        self.assertEqual(self.plays(), [PLAY])
        self.assertEqual(self.plays("--skips")[0]["title"], "Next")

    def test_lists_newest_first_up_to_the_limit(self):
        for offset in range(3):
            self.add(started_at=PLAY["started_at"] + offset)
        self.assertEqual([play["started_at"] - PLAY["started_at"] for play in self.plays("--limit", "2")], [2, 1])

    def test_ignores_the_same_play_twice(self):
        self.add()
        self.add()
        self.assertEqual(len(self.plays()), 1)

    def test_treats_metadata_as_data(self):
        title = "'); DROP TABLE plays; --"
        self.add(title=title)
        self.assertEqual(self.plays()[0]["title"], title)

    def test_listing_creates_no_database(self):
        self.assertEqual(self.plays(), [])
        self.assertFalse(self.database.exists())

    def test_keeps_the_directory_private(self):
        self.add()
        self.assertEqual(self.database.parent.stat().st_mode & 0o777, 0o700)

    def test_rejects_malformed_plays(self):
        for text in ("nope", "[]", json.dumps(PLAY | {"played_ms": "1"}), json.dumps(PLAY | {"title": None})):
            with self.subTest(text=text):
                self.assertNotEqual(self.run_history("add", text).returncode, 0)

    def test_rejects_a_limit_out_of_range(self):
        for limit in ("0", "-1", "1001", "all"):
            with self.subTest(limit=limit):
                self.assertEqual(self.run_history("list", "--limit", limit).returncode, 2)

    def test_leaves_a_newer_database_alone(self):
        self.add()
        with sqlite3.connect(self.database) as connection:
            connection.execute("PRAGMA user_version = 99")
        self.assertIn("newer version", self.add().stderr)


if __name__ == "__main__":
    unittest.main()
